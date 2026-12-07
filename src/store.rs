use std::{
    collections::BTreeSet,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use uuid::Uuid;

use crate::{ApiError, planner::Profile};

pub(crate) struct Record {
    pub id: String,
    pub version: i64,
    pub profile: Profile,
    pub completed: BTreeSet<u32>,
}

#[derive(Clone)]
pub(crate) struct Store(Arc<Mutex<Connection>>);

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(3))?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS profiles (
                id TEXT PRIMARY KEY NOT NULL,
                version INTEGER NOT NULL,
                profile TEXT NOT NULL,
                completed TEXT NOT NULL
            );",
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
            connection.execute(
                "INSERT INTO profiles (id, version, profile, completed) VALUES (?1, ?2, ?3, ?4)",
                params![
                    record.id,
                    record.version,
                    serde_json::to_string(&record.profile)?,
                    "[]"
                ],
            )?;
            Ok(record)
        })
        .await
    }

    pub async fn get(&self, id: String) -> Result<Record, ApiError> {
        self.run(move |connection| load(connection, id)).await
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
            if record.version != version {
                return Err(ApiError::conflict(
                    "Profile changed. Reload it and try again.",
                ));
            }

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
