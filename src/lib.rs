mod auth;
pub mod coach;
mod hosted;
mod learning;
mod mail;
pub mod planner;
mod rank;
mod store;

use std::{collections::BTreeSet, path::Path, sync::Arc};

use axum::{
    Json, Router,
    extract::{
        DefaultBodyLimit, Path as RoutePath, State,
        rejection::{JsonRejection, PathRejection},
    },
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    coach::Coach,
    planner::{Catalog, Profile, Step},
    store::{Journal, ProfileSummary, Record, Store},
};

pub use auth::browser_origin;
pub use hosted::hosted_app;

const MAX_JSON_BYTES: usize = 32 * 1024;

#[derive(Clone)]
struct AppState {
    catalog: Arc<Catalog>,
    store: Store,
    coach: Arc<Coach>,
}

pub fn app(database: impl AsRef<Path>, coach: Coach) -> Result<Router, String> {
    let state = AppState {
        catalog: Arc::new(Catalog::load()?),
        store: Store::open(database.as_ref())
            .map_err(|error| format!("Could not open SQLite: {error}"))?,
        coach: Arc::new(coach),
    };

    let api = Router::new()
        .route("/catalog", get(catalog))
        .route("/profiles", get(list_profiles).post(create_profile))
        .route("/profiles/{id}", get(get_profile).put(update_profile))
        .route("/profiles/{id}/preview", post(preview_profile))
        .route("/profiles/{id}/journal", get(get_journal))
        .route("/profiles/{id}/progress", put(update_progress))
        .route("/profiles/{id}/coach", post(get_advice))
        .with_state(state);

    Ok(with_assets(api_defaults(api)))
}

fn api_defaults(api: Router) -> Router {
    api.fallback(|| async { ApiError::not_found("API route not found.") })
        .method_not_allowed_fallback(|| async {
            ApiError(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.".into())
        })
        .layer(DefaultBodyLimit::max(MAX_JSON_BYTES))
}

fn with_assets(api: Router) -> Router {
    const SCRIPT: &str = "text/javascript; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    let mut router = Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route(
            "/images/night-yard.webp",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/webp")],
                    include_bytes!("../web/images/night-yard.webp").as_slice(),
                )
            }),
        )
        .nest("/api", api);

    for (path, content_type, content) in [
        ("/app.js", SCRIPT, include_str!("../web/app.js")),
        ("/account.js", SCRIPT, include_str!("../web/account.js")),
        ("/character.js", SCRIPT, include_str!("../web/character.js")),
        ("/landing.js", SCRIPT, include_str!("../web/landing.js")),
        ("/learning.js", SCRIPT, include_str!("../web/learning.js")),
        (
            "/starting-skills.js",
            SCRIPT,
            include_str!("../web/starting-skills.js"),
        ),
        ("/style.css", CSS, include_str!("../web/style.css")),
        ("/auth.css", CSS, include_str!("../web/auth.css")),
        ("/icons.css", CSS, include_str!("../web/icons.css")),
        (
            "/icons-LICENSE.txt",
            "text/plain; charset=utf-8",
            include_str!("../web/icons-LICENSE.txt"),
        ),
    ] {
        router = router.route(
            path,
            get(move || async move { ([(header::CONTENT_TYPE, content_type)], content) }),
        );
    }

    for &(path, bytes) in CHARACTER_ART {
        router = router.route(
            path,
            get(move || async move { ([(header::CONTENT_TYPE, "image/webp")], bytes) }),
        );
    }
    router
}

macro_rules! webp {
    ($name:expr) => {
        (
            concat!("/characters/", $name, ".webp"),
            include_bytes!(concat!("../web/characters/", $name, ".webp")).as_slice(),
        )
    };
}

macro_rules! character_art {
    (portraits: [$($id:literal),+], scenes: [$($tier:literal),+]) => {
        &[
            $(webp!($id), webp!(concat!($id, "-veteran")),)+
            $(webp!(concat!("rank-", $tier)),)+
        ]
    };
}

const CHARACTER_ART: &[(&str, &[u8])] = character_art!(
    portraits: [
        "cartographer-male", "cartographer-female", "mechanist-male", "mechanist-female",
        "signal-keeper-male", "signal-keeper-female", "archivist-male", "archivist-female"
    ],
    scenes: ["common", "uncommon", "rare", "epic", "legendary", "mythic"]
);

async fn catalog(State(state): State<AppState>) -> Response {
    Json(&*state.catalog).into_response()
}

#[derive(Serialize)]
struct Snapshot {
    id: String,
    version: i64,
    profile: Profile,
    steps: Vec<Step>,
    next_id: Option<u32>,
}

impl Snapshot {
    fn new(record: &Record, steps: Vec<Step>) -> Self {
        Self {
            id: record.id.clone(),
            version: record.version,
            profile: record.profile.clone(),
            next_id: steps.iter().find(|step| !step.done).map(|step| step.id),
            steps,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileUpdate {
    version: i64,
    profile: Profile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressUpdate {
    version: i64,
    skill_id: u32,
    done: bool,
}

async fn create_profile(
    State(state): State<AppState>,
    body: Result<Json<Profile>, JsonRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let (profile, steps) = plan_new_profile(&state.catalog, body?.0)?;
    let record = state.store.create(profile).await?;
    Ok((StatusCode::CREATED, Json(Snapshot::new(&record, steps))))
}

fn plan_new_profile(
    catalog: &Catalog,
    mut profile: Profile,
) -> Result<(Profile, Vec<Step>), ApiError> {
    profile.normalize_name().map_err(ApiError::bad_request)?;
    let steps = catalog
        .plan(&profile, &BTreeSet::new())
        .map_err(ApiError::bad_request)?;
    Ok((profile, steps))
}

#[derive(Serialize)]
struct ProfileDirectory {
    profiles: Vec<ProfileSummary>,
}

async fn list_profiles(State(state): State<AppState>) -> Result<Json<ProfileDirectory>, ApiError> {
    let profiles = state.store.list().await?;
    Ok(Json(ProfileDirectory { profiles }))
}

async fn get_journal(
    State(state): State<AppState>,
    path: Result<RoutePath<String>, PathRejection>,
) -> Result<Json<Journal>, ApiError> {
    Ok(Json(state.store.journal(profile_id(path)?).await?))
}

async fn get_profile(
    State(state): State<AppState>,
    path: Result<RoutePath<String>, PathRejection>,
) -> Result<Json<Snapshot>, ApiError> {
    let record = state.store.get(profile_id(path)?).await?;
    let steps = plan_record(&state.catalog, &record)?;
    Ok(Json(Snapshot::new(&record, steps)))
}

async fn preview_profile(
    State(state): State<AppState>,
    path: Result<RoutePath<String>, PathRejection>,
    body: Result<Json<ProfileUpdate>, JsonRejection>,
) -> Result<Json<Snapshot>, ApiError> {
    let Json(update) = body?;
    let id = profile_id(path)?;
    let version = expected_version(update.version)?;
    let record = state.store.get(id).await?;
    Ok(Json(preview_snapshot(
        &state.catalog,
        record,
        version,
        update.profile,
    )?))
}

fn preview_snapshot(
    catalog: &Catalog,
    mut record: Record,
    version: i64,
    profile: Profile,
) -> Result<Snapshot, ApiError> {
    record.check_version(version)?;
    apply_profile(catalog, &mut record, profile)
}

async fn update_profile(
    State(state): State<AppState>,
    path: Result<RoutePath<String>, PathRejection>,
    body: Result<Json<ProfileUpdate>, JsonRejection>,
) -> Result<Json<Snapshot>, ApiError> {
    let Json(update) = body?;
    let catalog = state.catalog;
    state
        .store
        .update(
            profile_id(path)?,
            expected_version(update.version)?,
            move |record| Ok(Json(apply_profile(&catalog, record, update.profile)?)),
        )
        .await
}

fn apply_profile(
    catalog: &Catalog,
    record: &mut Record,
    mut profile: Profile,
) -> Result<Snapshot, ApiError> {
    if profile.name.is_none() {
        profile.name.clone_from(&record.profile.name);
    }
    profile.normalize_name().map_err(ApiError::bad_request)?;
    let steps = catalog
        .plan(&profile, &record.completed)
        .map_err(ApiError::bad_request)?;
    record.profile = profile;
    Ok(Snapshot::new(record, steps))
}

async fn update_progress(
    State(state): State<AppState>,
    path: Result<RoutePath<String>, PathRejection>,
    body: Result<Json<ProgressUpdate>, JsonRejection>,
) -> Result<Json<Snapshot>, ApiError> {
    let Json(update) = body?;
    let catalog = state.catalog;
    state
        .store
        .update(
            profile_id(path)?,
            expected_version(update.version)?,
            move |record| Ok(Json(apply_progress(&catalog, record, update)?)),
        )
        .await
}

fn plan_record(catalog: &Catalog, record: &Record) -> Result<Vec<Step>, ApiError> {
    catalog
        .plan(&record.profile, &record.completed)
        .map_err(|_| ApiError::internal())
}

fn apply_progress(
    catalog: &Catalog,
    record: &mut Record,
    update: ProgressUpdate,
) -> Result<Snapshot, ApiError> {
    let mut steps = plan_record(catalog, record)?;
    let step = steps
        .iter_mut()
        .find(|step| step.id == update.skill_id)
        .ok_or_else(|| ApiError::bad_request("Skill is not on the current path."))?;
    step.done = update.done;
    if update.done {
        record.completed.insert(update.skill_id);
    } else {
        record.completed.remove(&update.skill_id);
    }
    Ok(Snapshot::new(record, steps))
}

async fn get_advice(
    State(state): State<AppState>,
    path: Result<RoutePath<String>, PathRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let record = state.store.get(profile_id(path)?).await?;
    Ok(Json(
        advise_record(&state.catalog, &state.coach, &record).await?,
    ))
}

async fn advise_record(
    catalog: &Catalog,
    coach: &Coach,
    record: &Record,
) -> Result<coach::Advice, ApiError> {
    let next = next_step(catalog, record)?;
    Ok(coach.advise(catalog, &record.profile, &next).await)
}

fn next_step(catalog: &Catalog, record: &Record) -> Result<Step, ApiError> {
    plan_record(catalog, record)?
        .into_iter()
        .find(|step| !step.done)
        .ok_or_else(|| ApiError::conflict("The path has no unfinished steps."))
}

fn profile_id(path: Result<RoutePath<String>, PathRejection>) -> Result<String, ApiError> {
    let RoutePath(input) = path.map_err(|_| ApiError::bad_request("Invalid profile ID."))?;
    Uuid::parse_str(&input)
        .ok()
        .filter(|id| id.to_string() == input)
        .map(|_| input)
        .ok_or_else(|| ApiError::not_found("Profile not found."))
}

fn expected_version(version: i64) -> Result<i64, ApiError> {
    if version < 1 {
        return Err(ApiError::bad_request("Version must be positive."));
    }
    Ok(version)
}

struct ApiError(StatusCode, String);

impl ApiError {
    fn bad_request(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }

    fn not_found(message: &str) -> Self {
        Self(StatusCode::NOT_FOUND, message.into())
    }

    fn conflict(message: &str) -> Self {
        Self(StatusCode::CONFLICT, message.into())
    }

    fn internal() -> Self {
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not load or save the profile.".into(),
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        let (status, message) = match rejection.status() {
            StatusCode::PAYLOAD_TOO_LARGE => {
                (StatusCode::PAYLOAD_TOO_LARGE, "Request exceeds 32 KiB.")
            }
            StatusCode::UNSUPPORTED_MEDIA_TYPE => (
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "Send an application/json request body.",
            ),
            _ => (
                StatusCode::BAD_REQUEST,
                "Request body does not match the expected JSON shape.",
            ),
        };
        Self(status, message.into())
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(_: rusqlite::Error) -> Self {
        Self::internal()
    }
}

impl From<serde_json::Error> for ApiError {
    fn from(_: serde_json::Error) -> Self {
        Self::internal()
    }
}
