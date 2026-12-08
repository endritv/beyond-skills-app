use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    ApiError,
    planner::Profile,
    rank::{Rank, RankScore},
};

#[derive(Clone)]
pub(crate) struct Record {
    pub id: String,
    pub version: i64,
    pub profile: Profile,
    pub completed: BTreeSet<u32>,
}

impl Record {
    pub(crate) fn check_version(&self, version: i64) -> Result<(), ApiError> {
        if self.version != version {
            return Err(ApiError::conflict(
                "Profile changed. Reload it and try again.",
            ));
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub(crate) struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub goal_id: String,
}

#[derive(Serialize)]
pub(crate) struct Journal {
    pub version: i64,
    pub completed_ids: BTreeSet<u32>,
    pub activity: Vec<Activity>,
    pub rank: Rank,
}

#[derive(Serialize)]
pub(crate) struct Activity {
    pub at: String,
    #[serde(flatten)]
    pub event: Event,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Event {
    Completed {
        skill_id: u32,
    },
    Reopened {
        skill_id: u32,
    },
    LevelChanged {
        skill_id: u32,
        #[serde(skip_serializing_if = "Option::is_none")]
        from_level: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        to_level: Option<u8>,
    },
    GoalChanged {
        from_goal: String,
        to_goal: String,
    },
}

#[derive(Clone)]
pub(crate) struct Store(Arc<Mutex<Connection>>);

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(3))?;
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS profiles (
                id TEXT PRIMARY KEY NOT NULL,
                version INTEGER NOT NULL,
                profile TEXT NOT NULL,
                completed TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS profile_activity (
                id INTEGER PRIMARY KEY,
                profile_id TEXT NOT NULL REFERENCES profiles(id),
                at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
                event TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS profile_activity_recent
                ON profile_activity (profile_id, id DESC);",
        )?;
        Ok(Self(Arc::new(Mutex::new(connection))))
    }

    pub async fn create(&self, profile: Profile) -> Result<Record, ApiError> {
        self.run(move |connection| {
            let record = Record {
                id: Uuid::new_v4().to_string(),
                version: 1,
                profile,
                completed: BTreeSet::new(),
            };
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            transaction.execute(
                "INSERT INTO profiles (id, version, profile, completed) VALUES (?1, ?2, ?3, ?4)",
                params![
                    record.id,
                    record.version,
                    serde_json::to_string(&record.profile)?,
                    "[]"
                ],
            )?;
            write_events(&transaction, &record.id, initial_events(&record.profile))?;
            transaction.commit()?;
            Ok(record)
        })
        .await
    }

    pub async fn get(&self, id: String) -> Result<Record, ApiError> {
        self.run(move |connection| load(connection, id)).await
    }

    pub async fn list(&self) -> Result<Vec<ProfileSummary>, ApiError> {
        self.run(|connection| {
            let mut query = connection.prepare("SELECT id, profile FROM profiles")?;
            let mut rows = query.query([])?;
            let mut profiles = Vec::new();
            while let Some(row) = rows.next()? {
                let id: String = row.get(0)?;
                let profile: Profile = serde_json::from_str(&row.get::<_, String>(1)?)?;
                profiles.push(ProfileSummary::new(id, profile, "Unnamed profile"));
            }
            ProfileSummary::sort(&mut profiles);
            Ok(profiles)
        })
        .await
    }

    pub async fn journal(&self, id: String) -> Result<Journal, ApiError> {
        self.run(move |connection| {
            let transaction = connection.transaction()?;
            let record = load(&transaction, id)?;
            let rank = rank(&transaction, &record)?;
            let activity = {
                let mut query = transaction.prepare(
                    "SELECT at, event FROM profile_activity
                     WHERE profile_id = ?1 ORDER BY id DESC LIMIT 30",
                )?;
                let mut rows = query.query([&record.id])?;
                let mut activity = Vec::new();
                while let Some(row) = rows.next()? {
                    activity.push(Activity {
                        at: row.get(0)?,
                        event: serde_json::from_str(&row.get::<_, String>(1)?)?,
                    });
                }
                activity
            };
            transaction.commit()?;
            Ok(Journal {
                version: record.version,
                completed_ids: record.completed,
                activity,
                rank,
            })
        })
        .await
    }

    pub async fn update<T: Send + 'static>(
        &self,
        id: String,
        version: i64,
        change: impl FnOnce(&mut Record) -> Result<T, ApiError> + Send + 'static,
    ) -> Result<T, ApiError> {
        self.run(move |connection| {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut record = load(&transaction, id)?;
            record.check_version(version)?;

            let previous = record.clone();

            record.version = record
                .version
                .checked_add(1)
                .ok_or_else(ApiError::internal)?;
            let result = change(&mut record)?;
            transaction.execute(
                "UPDATE profiles SET version = ?2, profile = ?3, completed = ?4 WHERE id = ?1",
                params![
                    record.id,
                    record.version,
                    serde_json::to_string(&record.profile)?,
                    serde_json::to_string(&record.completed)?
                ],
            )?;
            write_events(&transaction, &record.id, update_events(&previous, &record))?;
            transaction.commit()?;
            Ok(result)
        })
        .await
    }

    async fn run<T: Send + 'static>(
        &self,
        action: impl FnOnce(&mut Connection) -> Result<T, ApiError> + Send + 'static,
    ) -> Result<T, ApiError> {
        let connection = Arc::clone(&self.0);
        tokio::task::spawn_blocking(move || {
            let mut connection = connection.lock().map_err(|_| ApiError::internal())?;
            action(&mut connection)
        })
        .await
        .map_err(|_| ApiError::internal())?
    }
}

impl ProfileSummary {
    pub fn new(id: String, profile: Profile, fallback_name: &str) -> Self {
        let name = profile.name.unwrap_or_else(|| fallback_name.to_owned());
        Self {
            id,
            name,
            goal_id: profile.goal_id,
        }
    }

    pub fn sort(profiles: &mut [Self]) {
        profiles.sort_by(|left, right| {
            left.name
                .cmp(&right.name)
                .then_with(|| left.id.cmp(&right.id))
        });
    }
}

pub(crate) fn initial_events(profile: &Profile) -> Vec<Event> {
    level_changes(&BTreeMap::new(), &skill_levels(profile))
}

pub(crate) fn update_events(before: &Record, after: &Record) -> Vec<Event> {
    let mut events = level_changes(
        &skill_levels(&before.profile),
        &skill_levels(&after.profile),
    );
    if before.profile.goal_id != after.profile.goal_id {
        events.push(Event::GoalChanged {
            from_goal: before.profile.goal_id.clone(),
            to_goal: after.profile.goal_id.clone(),
        });
    }
    events.extend(
        after
            .completed
            .difference(&before.completed)
            .map(|&skill_id| Event::Completed { skill_id }),
    );
    events.extend(
        before
            .completed
            .difference(&after.completed)
            .map(|&skill_id| Event::Reopened { skill_id }),
    );
    events
}

fn rank(connection: &Connection, record: &Record) -> Result<Rank, ApiError> {
    let score = RankScore::new(record.completed.len(), &record.profile.skills);
    let mut query = connection.prepare("SELECT profile, completed FROM profiles WHERE id <> ?1")?;
    let mut rows = query.query([&record.id])?;
    let mut peer_scores = Vec::new();
    while let Some(row) = rows.next()? {
        let profile: Profile = serde_json::from_str(&row.get::<_, String>(0)?)?;
        let completed: BTreeSet<u32> = serde_json::from_str(&row.get::<_, String>(1)?)?;
        peer_scores.push(RankScore::new(completed.len(), &profile.skills).points());
    }
    Ok(Rank::calculate(score, peer_scores))
}

fn skill_levels(profile: &Profile) -> BTreeMap<u32, u8> {
    profile
        .skills
        .iter()
        .map(|skill| (skill.id, skill.level))
        .collect()
}

fn level_changes(before: &BTreeMap<u32, u8>, after: &BTreeMap<u32, u8>) -> Vec<Event> {
    let ids: BTreeSet<_> = before.keys().chain(after.keys()).copied().collect();
    ids.into_iter()
        .filter_map(|skill_id| {
            let from_level = before.get(&skill_id).copied();
            let to_level = after.get(&skill_id).copied();
            (from_level != to_level).then_some(Event::LevelChanged {
                skill_id,
                from_level,
                to_level,
            })
        })
        .collect()
}

fn write_events(connection: &Connection, id: &str, events: Vec<Event>) -> Result<(), ApiError> {
    if events.is_empty() {
        return Ok(());
    }
    let mut insert =
        connection.prepare("INSERT INTO profile_activity (profile_id, event) VALUES (?1, ?2)")?;
    for event in events {
        insert.execute(params![id, serde_json::to_string(&event)?])?;
    }
    Ok(())
}

fn load(connection: &Connection, id: String) -> Result<Record, ApiError> {
    let (version, profile, completed): (i64, String, String) = connection
        .query_row(
            "SELECT version, profile, completed FROM profiles WHERE id = ?1",
            [&id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?
        .ok_or_else(|| ApiError::not_found("Profile not found."))?;

    Ok(Record {
        id,
        version,
        profile: serde_json::from_str(&profile)?,
        completed: serde_json::from_str(&completed)?,
    })
}
