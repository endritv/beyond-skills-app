mod character;
mod coach_limit;
mod standings;
mod starting_skills;

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use axum::{
    Json, Router,
    extract::{
        FromRef, Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, types::Json as PgJson};
use uuid::Uuid;

use crate::{
    ApiError, ProfileDirectory, ProfileUpdate, ProgressUpdate, Snapshot, api_defaults,
    apply_profile, apply_progress,
    auth::{self, Auth, User},
    coach::{Advice, Coach},
    expected_version, learning, next_step, plan_new_profile, plan_record,
    planner::{Catalog, KnownSkill, Profile, Step},
    profile_id,
    rank::{Rank, RankScore},
    store::{Activity, Event, Journal, ProfileSummary, Record, initial_events, update_events},
    with_assets,
};
use coach_limit::CoachLimit;

#[derive(Clone)]
struct HostedState {
    pool: PgPool,
    catalog: Arc<Catalog>,
    coach: Arc<Coach>,
    coach_limit: Arc<CoachLimit>,
    auth: Auth,
}

impl FromRef<HostedState> for Auth {
    fn from_ref(state: &HostedState) -> Self {
        state.auth.clone()
    }
}

pub async fn hosted_app(
    pool: PgPool,
    coach: Coach,
    browser_origin: String,
) -> Result<Router, String> {
    let auth = Auth::new(pool.clone(), browser_origin)
        .map_err(|_| "Invalid SWITCHYARD_ORIGIN.".to_owned())?;
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|error| format!("Database migrations failed: {error}"))?;
    let catalog = Arc::new(Catalog::from_postgres(&pool).await?);

    let profiles = Router::new()
        .route("/catalog", get(catalog_handler))
        .route("/maps", get(maps))
        .route("/maps/{id}/preview", post(preview_map))
        .route("/profiles", get(list_profiles).post(create_profile))
        .route("/profiles/{id}", get(get_profile).put(update_profile))
        .route("/profiles/{id}/preview", post(preview_profile))
        .route(
            "/profiles/{id}/starting-skills",
            post(starting_skills::preview),
        )
        .route("/profiles/{id}/journal", get(get_journal))
        .route("/profiles/{id}/progress", put(update_progress))
        .route("/profiles/{id}/coach", post(get_advice))
        .merge(standings::routes())
        .merge(character::routes())
        .with_state(HostedState {
            pool: pool.clone(),
            catalog,
            coach: Arc::new(coach),
            coach_limit: Arc::new(CoachLimit::default()),
            auth: auth.clone(),
        });
    let api = api_defaults(
        profiles
            .nest("/auth", auth::router().with_state(auth.clone()))
            .merge(learning::router(pool, auth.clone())),
    )
    .layer(middleware::from_fn_with_state(
        auth,
        auth::require_browser_mutation,
    ))
    .layer(middleware::map_response(|mut response: Response| async {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        response
    }));
    Ok(with_assets(api).layer(middleware::map_response(security_headers)))
}

async fn security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; object-src 'none'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'",
    ));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

async fn catalog_handler(State(state): State<HostedState>) -> Response {
    Json(&*state.catalog).into_response()
}

#[derive(Serialize)]
struct MapCounts {
    maps: Vec<MapCount>,
}

#[derive(Serialize)]
struct MapCount {
    goal_id: String,
    developer_count: i64,
}

async fn maps(State(state): State<HostedState>) -> Result<Json<MapCounts>, ApiError> {
    let counts: HashMap<_, _> = sqlx::query_as::<_, (String, i64)>(
        "SELECT profile ->> 'goal_id' AS goal_id, COUNT(DISTINCT owner_id)
         FROM profiles GROUP BY goal_id",
    )
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .collect();
    let maps = state
        .catalog
        .goals
        .iter()
        .map(|goal| {
            let goal_id = goal.id.to_string();
            let developer_count = counts.get(&goal_id).copied().unwrap_or(0);
            MapCount {
                goal_id,
                developer_count,
            }
        })
        .collect();
    Ok(Json(MapCounts { maps }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MapPreviewRequest {
    skills: Vec<KnownSkill>,
}

#[derive(Serialize)]
struct MapPreview {
    steps: Vec<Step>,
    total_minutes: u64,
}

async fn preview_map(
    State(state): State<HostedState>,
    Path(goal_id): Path<String>,
    body: Result<Json<MapPreviewRequest>, JsonRejection>,
) -> Result<Json<MapPreview>, ApiError> {
    if !state.catalog.goals.iter().any(|goal| goal.id == goal_id) {
        return Err(ApiError::not_found("Map not found."));
    }
    let Json(request) = body?;
    let profile = Profile {
        name: None,
        goal_id,
        experience_years: 0,
        skills: request.skills,
        added: Vec::new(),
        excluded: Vec::new(),
    };
    let steps = state
        .catalog
        .plan(&profile, &BTreeSet::new())
        .map_err(ApiError::bad_request)?;
    let total_minutes = steps.iter().map(|step| u64::from(step.minutes)).sum();
    Ok(Json(MapPreview {
        steps,
        total_minutes,
    }))
}

async fn list_profiles(
    State(state): State<HostedState>,
    owner: User,
) -> Result<Json<ProfileDirectory>, ApiError> {
    let mut profiles: Vec<_> = sqlx::query_as::<_, (Uuid, PgJson<Profile>)>(
        "SELECT id, profile FROM profiles WHERE owner_id = $1",
    )
    .bind(owner.id)
    .fetch_all(&state.pool)
    .await?
    .into_iter()
    .map(|(id, PgJson(profile))| ProfileSummary::new(id.to_string(), profile, &owner.name))
    .collect();
    ProfileSummary::sort(&mut profiles);
    Ok(Json(ProfileDirectory { profiles }))
}

async fn create_profile(
    State(state): State<HostedState>,
    owner: User,
    body: Result<Json<Profile>, JsonRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let (profile, steps) = plan_new_profile(&state.catalog, body?.0)?;
    let id = Uuid::new_v4();
    let record = Record {
        id: id.to_string(),
        version: 1,
        profile,
        completed: BTreeSet::new(),
    };
    let mut transaction = state.pool.begin().await?;
    standings::lock_account(&mut transaction, owner.id).await?;
    sqlx::query("INSERT INTO profiles (id, owner_id, version, profile, completed) VALUES ($1, $2, $3, $4, $5)")
        .bind(id).bind(owner.id).bind(record.version).bind(PgJson(&record.profile)).bind(PgJson(&record.completed))
        .execute(&mut *transaction).await?;
    write_events(
        &mut transaction,
        id,
        owner.id,
        initial_events(&record.profile),
    )
    .await?;
    transaction.commit().await?;
    Ok((
        StatusCode::CREATED,
        named_snapshot(Snapshot::new(&record, steps), &owner),
    ))
}

async fn get_profile(
    State(state): State<HostedState>,
    owner: User,
    path: ProfilePath,
) -> Result<Json<Snapshot>, ApiError> {
    let record = read_profile(
        &mut *state.pool.acquire().await?,
        owned_profile_id(path)?,
        owner.id,
        false,
    )
    .await?;
    let steps = plan_record(&state.catalog, &record)?;
    Ok(named_snapshot(Snapshot::new(&record, steps), &owner))
}

#[derive(Serialize)]
struct HostedJournal {
    #[serde(flatten)]
    route: Journal,
    passed_checks: Vec<PassedCheck>,
}

#[derive(Serialize, sqlx::FromRow)]
struct PassedCheck {
    skill_id: i64,
    attempts: i64,
    passed_at: String,
}

async fn get_journal(
    State(state): State<HostedState>,
    owner: User,
    path: ProfilePath,
) -> Result<Json<HostedJournal>, ApiError> {
    let id = owned_profile_id(path)?;
    let mut transaction = state.pool.begin().await?;
    // The profile, activity, comparison, and account evidence share one snapshot.
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *transaction)
        .await?;
    let record = read_profile(&mut transaction, id, owner.id, false).await?;
    let activity = sqlx::query_as::<_, (String, PgJson<Event>)>(
        "SELECT to_char(at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"'), event
         FROM profile_activity WHERE profile_id = $1 AND owner_id = $2 ORDER BY id DESC LIMIT 30",
    )
    .bind(id)
    .bind(owner.id)
    .fetch_all(&mut *transaction)
    .await?
    .into_iter()
    .map(|(at, PgJson(event))| Activity { at, event })
    .collect();
    let peer_scores = sqlx::query_as::<_, (PgJson<Profile>, PgJson<BTreeSet<u32>>)>(
        "SELECT profile, completed FROM profiles WHERE owner_id = $1 AND id <> $2",
    )
    .bind(owner.id)
    .bind(id)
    .fetch_all(&mut *transaction)
    .await?;
    let rank = Rank::calculate(
        RankScore::new(record.completed.len(), &record.profile.skills),
        peer_scores
            .into_iter()
            .map(|(PgJson(profile), PgJson(completed))| {
                RankScore::new(completed.len(), &profile.skills).points()
            }),
    );
    let passed_checks = sqlx::query_as::<_, PassedCheck>(
        "SELECT skill_id, attempts,
                to_char(passed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS passed_at
         FROM learning_evidence AS evidence
         WHERE account_id = $1 AND evidence.passed_at IS NOT NULL
         ORDER BY evidence.passed_at DESC, skill_id ASC",
    )
    .bind(owner.id)
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(Json(HostedJournal {
        route: Journal {
            version: record.version,
            completed_ids: record.completed,
            activity,
            rank,
        },
        passed_checks,
    }))
}

async fn preview_profile(
    State(state): State<HostedState>,
    owner: User,
    path: ProfilePath,
    body: Result<Json<ProfileUpdate>, JsonRejection>,
) -> Result<Json<Snapshot>, ApiError> {
    let Json(update) = body?;
    let id = owned_profile_id(path)?;
    let version = expected_version(update.version)?;
    let record = read_profile(&mut *state.pool.acquire().await?, id, owner.id, false).await?;
    let snapshot = super::preview_snapshot(&state.catalog, record, version, update.profile)?;
    Ok(named_snapshot(snapshot, &owner))
}

async fn update_profile(
    State(state): State<HostedState>,
    owner: User,
    path: ProfilePath,
    body: Result<Json<ProfileUpdate>, JsonRejection>,
) -> Result<Json<Snapshot>, ApiError> {
    let Json(update) = body?;
    let id = owned_profile_id(path)?;
    let version = expected_version(update.version)?;
    update_record(&state.pool, id, owner.id, version, |record| {
        apply_profile(&state.catalog, record, update.profile)
    })
    .await
    .map(|snapshot| named_snapshot(snapshot, &owner))
}

async fn update_progress(
    State(state): State<HostedState>,
    owner: User,
    path: ProfilePath,
    body: Result<Json<ProgressUpdate>, JsonRejection>,
) -> Result<Json<Snapshot>, ApiError> {
    let Json(update) = body?;
    let id = owned_profile_id(path)?;
    let version = expected_version(update.version)?;
    update_record(&state.pool, id, owner.id, version, |record| {
        apply_progress(&state.catalog, record, update)
    })
    .await
    .map(|snapshot| named_snapshot(snapshot, &owner))
}

fn named_snapshot(mut snapshot: Snapshot, owner: &User) -> Json<Snapshot> {
    snapshot
        .profile
        .name
        .get_or_insert_with(|| owner.name.clone());
    Json(snapshot)
}

async fn get_advice(
    State(state): State<HostedState>,
    owner: User,
    path: ProfilePath,
    context: Result<Query<CoachContext>, QueryRejection>,
) -> Result<Json<Advice>, ApiError> {
    let Query(context) = context
        .map_err(|_| ApiError::bad_request("Coach skill_id must be a positive skill ID."))?;
    let id = owned_profile_id(path)?;
    let (record, step, practice) = if let Some(skill_id) = context.skill_id {
        if skill_id == 0 {
            return Err(ApiError::bad_request(
                "Coach skill_id must be a positive skill ID.",
            ));
        }
        let mut transaction = state.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *transaction)
            .await?;
        let record = read_profile(&mut transaction, id, owner.id, false).await?;
        let step = plan_record(&state.catalog, &record)?
            .into_iter()
            .find(|step| step.id == skill_id)
            .ok_or_else(|| ApiError::not_found("Skill is not on the current path."))?;
        let practice = learning::missed_check_practice(&mut transaction, owner.id, skill_id)
            .await?
            .ok_or_else(|| {
                ApiError::conflict(
                    "Miss the station’s knowledge check before requesting this practice.",
                )
            })?;
        transaction.commit().await?;
        (record, step, Some(practice))
    } else {
        let record = read_profile(&mut *state.pool.acquire().await?, id, owner.id, false).await?;
        let step = next_step(&state.catalog, &record)?;
        (record, step, None)
    };
    let _permit = state.coach_limit.acquire(owner.id)?;
    Ok(Json(
        state
            .coach
            .advise_for(&state.catalog, &record.profile, &step, practice.as_ref())
            .await,
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CoachContext {
    skill_id: Option<u32>,
}

type ProfilePath = Result<Path<String>, PathRejection>;

fn owned_profile_id(path: ProfilePath) -> Result<Uuid, ApiError> {
    Uuid::parse_str(&profile_id(path)?).map_err(|_| ApiError::not_found("Profile not found."))
}

async fn read_profile(
    connection: &mut PgConnection,
    id: Uuid,
    owner_id: Uuid,
    lock: bool,
) -> Result<Record, ApiError> {
    let sql = if lock {
        "SELECT version, profile, completed FROM profiles WHERE id = $1 AND owner_id = $2 FOR UPDATE"
    } else {
        "SELECT version, profile, completed FROM profiles WHERE id = $1 AND owner_id = $2"
    };
    let (version, PgJson(profile), PgJson(completed)) =
        sqlx::query_as::<_, (i64, PgJson<Profile>, PgJson<BTreeSet<u32>>)>(sql)
            .bind(id)
            .bind(owner_id)
            .fetch_optional(connection)
            .await?
            .ok_or_else(|| ApiError::not_found("Profile not found."))?;
    Ok(Record {
        id: id.to_string(),
        version,
        profile,
        completed,
    })
}

async fn update_record(
    pool: &PgPool,
    id: Uuid,
    owner_id: Uuid,
    version: i64,
    change: impl FnOnce(&mut Record) -> Result<Snapshot, ApiError>,
) -> Result<Snapshot, ApiError> {
    let mut transaction = pool.begin().await?;
    standings::lock_account(&mut transaction, owner_id).await?;
    let mut record = read_profile(&mut transaction, id, owner_id, true).await?;
    record.check_version(version)?;
    let previous = record.clone();
    record.version = record
        .version
        .checked_add(1)
        .ok_or_else(ApiError::internal)?;
    let snapshot = change(&mut record)?;
    sqlx::query("UPDATE profiles SET version = $3, profile = $4, completed = $5 WHERE id = $1 AND owner_id = $2")
        .bind(id).bind(owner_id).bind(record.version).bind(PgJson(&record.profile)).bind(PgJson(&record.completed))
        .execute(&mut *transaction).await?;
    if previous.profile.goal_id != record.profile.goal_id {
        standings::clear_if_no_route(&mut transaction, owner_id, &previous.profile.goal_id).await?;
    }
    write_events(
        &mut transaction,
        id,
        owner_id,
        update_events(&previous, &record),
    )
    .await?;
    transaction.commit().await?;
    Ok(snapshot)
}

async fn write_events(
    connection: &mut PgConnection,
    id: Uuid,
    owner_id: Uuid,
    events: Vec<Event>,
) -> Result<(), ApiError> {
    if !events.is_empty() {
        sqlx::query(
            "INSERT INTO profile_activity (profile_id, owner_id, event)
             SELECT $1, $2, entry.event
             FROM jsonb_array_elements($3) WITH ORDINALITY AS entry(event, position)
             ORDER BY entry.position",
        )
        .bind(id)
        .bind(owner_id)
        .bind(PgJson(events))
        .execute(connection)
        .await?;
    }
    Ok(())
}

impl From<sqlx::Error> for ApiError {
    fn from(_: sqlx::Error) -> Self {
        Self::internal()
    }
}
