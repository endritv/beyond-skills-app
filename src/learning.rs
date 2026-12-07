use axum::{
    Json, Router,
    extract::{FromRef, Path, State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, types::Json as DbJson};
use uuid::Uuid;

use crate::auth::{Auth, User};

#[derive(Clone)]
struct LearningState {
    pool: PgPool,
    auth: Auth,
}

impl FromRef<LearningState> for Auth {
    fn from_ref(state: &LearningState) -> Self {
        state.auth.clone()
    }
}

pub(crate) fn router(pool: PgPool, auth: Auth) -> Router {
    Router::new()
        .route("/learning/skills/{skill_id}", get(skill))
        .route("/learning/skills/{skill_id}/attempt", post(attempt))
        .route("/learning/credentials", get(credentials))
        .route("/learning/credentials/{id}", put(update_credential))
        .with_state(LearningState { pool, auth })
}

#[derive(Debug)]
struct LearningError(StatusCode, &'static str);

impl IntoResponse for LearningError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<sqlx::Error> for LearningError {
    fn from(_: sqlx::Error) -> Self {
        Self(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Learning progress is unavailable.",
        )
    }
}

impl From<JsonRejection> for LearningError {
    fn from(rejection: JsonRejection) -> Self {
        Self(
            rejection.status(),
            "Request body does not match the expected JSON shape.",
        )
    }
}

fn private(value: impl Serialize) -> Response {
    ([(header::CACHE_CONTROL, "private, no-store")], Json(value)).into_response()
}

fn skill_id(path: &str) -> Result<u32, LearningError> {
    path.parse()
        .ok()
        .filter(|id| *id > 0)
        .ok_or(LearningError(StatusCode::BAD_REQUEST, "Invalid skill ID."))
}

#[derive(Default, Serialize)]
struct Evidence {
    attempts: i64,
    passed: bool,
}

impl From<(i64, bool)> for Evidence {
    fn from((attempts, passed): (i64, bool)) -> Self {
        Self { attempts, passed }
    }
}

#[derive(Serialize)]
struct SkillLearning {
    lesson: Option<PublicLesson>,
    evidence: Option<Evidence>,
}

#[derive(Serialize)]
struct PublicLesson {
    resource: Resource,
    question: Option<PublicQuestion>,
}

#[derive(Serialize)]
struct Resource {
    publisher: String,
    title: String,
    url: String,
}

#[derive(Serialize)]
struct PublicQuestion {
    prompt: String,
    choices: Vec<String>,
}

#[derive(sqlx::FromRow)]
struct LessonPreview {
    publisher: String,
    title: String,
    url: String,
    question_prompt: Option<String>,
    choices: Option<Vec<String>>,
}

impl From<LessonPreview> for PublicLesson {
    fn from(lesson: LessonPreview) -> Self {
        Self {
            resource: Resource {
                publisher: lesson.publisher,
                title: lesson.title,
                url: lesson.url,
            },
            question: lesson
                .question_prompt
                .zip(lesson.choices)
                .map(|(prompt, choices)| PublicQuestion { prompt, choices }),
        }
    }
}

async fn skill(
    State(state): State<LearningState>,
    user: Option<User>,
    Path(path): Path<String>,
) -> Result<Response, LearningError> {
    let id = skill_id(&path)?;
    let lesson = sqlx::query_as::<_, LessonPreview>(
        "SELECT publisher, title, url, question_prompt, choices
         FROM learning_lessons WHERE skill_id = $1",
    )
    .bind(i64::from(id))
    .fetch_optional(&state.pool)
    .await?
    .map(PublicLesson::from);
    let evidence = match (
        user,
        lesson.as_ref().and_then(|lesson| lesson.question.as_ref()),
    ) {
        (Some(user), Some(_)) => Some(
            sqlx::query_as::<_, (i64, bool)>(
                "SELECT attempts, passed_at IS NOT NULL FROM learning_evidence
                 WHERE account_id = $1 AND skill_id = $2",
            )
            .bind(user.id)
            .bind(i64::from(id))
            .fetch_optional(&state.pool)
            .await?
            .map(Evidence::from)
            .unwrap_or_default(),
        ),
        _ => None,
    };
    Ok(private(SkillLearning { lesson, evidence }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    choice: usize,
}

#[derive(Serialize)]
struct AttemptResult {
    correct: bool,
    feedback: String,
    evidence: Evidence,
}

async fn attempt(
    State(state): State<LearningState>,
    user: User,
    Path(path): Path<String>,
    body: Result<Json<Answer>, JsonRejection>,
) -> Result<Response, LearningError> {
    let id = skill_id(&path)?;
    let Json(answer) = body?;
    let (choice_count, correct_choice, explanation) = sqlx::query_as::<_, (i32, i16, String)>(
        "SELECT cardinality(choices), correct_choice, explanation
         FROM learning_lessons WHERE skill_id = $1 AND question_prompt IS NOT NULL",
    )
    .bind(i64::from(id))
    .fetch_optional(&state.pool)
    .await?
    .ok_or(LearningError(
        StatusCode::NOT_FOUND,
        "No knowledge check is available.",
    ))?;
    if answer.choice >= choice_count as usize {
        return Err(LearningError(
            StatusCode::BAD_REQUEST,
            "Invalid answer choice.",
        ));
    }
    let correct = answer.choice == correct_choice as usize;
    let feedback = if correct {
        explanation
    } else {
        "Review the resource and try another answer.".into()
    };
    let evidence = sqlx::query_as::<_, (i64, bool)>(
        "INSERT INTO learning_evidence (account_id, skill_id, attempts, passed_at)
         VALUES ($1, $2, 1, CASE WHEN $3 THEN CURRENT_TIMESTAMP END)
         ON CONFLICT (account_id, skill_id) DO UPDATE SET
           attempts = learning_evidence.attempts + 1,
           passed_at = COALESCE(learning_evidence.passed_at, EXCLUDED.passed_at)
         RETURNING attempts, passed_at IS NOT NULL",
    )
    .bind(user.id)
    .bind(i64::from(id))
    .bind(correct)
    .fetch_one(&state.pool)
    .await?
    .into();
    Ok(private(AttemptResult {
        correct,
        feedback,
        evidence,
    }))
}

const EARNED: &str = "earned";

#[derive(Deserialize, Serialize)]
struct Milestone {
    id: String,
    label: String,
}

#[derive(sqlx::FromRow, Serialize)]
struct Credential {
    id: String,
    name: String,
    issuer: String,
    url: String,
    goal_ids: Vec<String>,
    milestones: DbJson<Vec<Milestone>>,
}

#[derive(Serialize)]
struct CredentialProgress {
    #[serde(flatten)]
    credential: Credential,
    completed_items: Vec<String>,
    self_reported_earned: bool,
}

async fn list_credentials(
    pool: &PgPool,
    user: Option<Uuid>,
) -> Result<Vec<CredentialProgress>, LearningError> {
    let credentials = sqlx::query_as::<_, Credential>(
        "SELECT id, name, issuer, url, goal_ids, milestones
         FROM learning_credentials ORDER BY sort_order",
    )
    .fetch_all(pool)
    .await?;
    let rows = if let Some(user) = user {
        sqlx::query_as::<_, (String, String)>(
            "SELECT credential_id, item_id FROM learning_credential_progress
             WHERE account_id = $1 ORDER BY credential_id, item_id",
        )
        .bind(user)
        .fetch_all(pool)
        .await?
    } else {
        Vec::new()
    };
    Ok(credentials
        .into_iter()
        .map(|credential| {
            let mut completed_items = Vec::new();
            let mut self_reported_earned = false;
            for (credential_id, item_id) in &rows {
                if credential.id == *credential_id {
                    if item_id == EARNED {
                        self_reported_earned = true;
                    } else {
                        completed_items.push(item_id.clone());
                    }
                }
            }
            CredentialProgress {
                credential,
                completed_items,
                self_reported_earned,
            }
        })
        .collect())
}

async fn credentials(
    State(state): State<LearningState>,
    user: Option<User>,
) -> Result<Response, LearningError> {
    Ok(private(json!({
        "credentials": list_credentials(&state.pool, user.map(|user| user.id)).await?
    })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CredentialUpdate {
    item_id: String,
    done: bool,
}

async fn update_credential(
    State(state): State<LearningState>,
    user: User,
    Path(id): Path<String>,
    body: Result<Json<CredentialUpdate>, JsonRejection>,
) -> Result<Response, LearningError> {
    let DbJson(milestones) = sqlx::query_scalar::<_, DbJson<Vec<Milestone>>>(
        "SELECT milestones FROM learning_credentials WHERE id = $1",
    )
    .bind(&id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(LearningError(
        StatusCode::NOT_FOUND,
        "No credential track has that ID.",
    ))?;
    let Json(update) = body?;
    if update.item_id != EARNED && !milestones.iter().any(|item| item.id == update.item_id) {
        return Err(LearningError(
            StatusCode::BAD_REQUEST,
            "Invalid credential milestone.",
        ));
    }
    let query = if update.done {
        "INSERT INTO learning_credential_progress (account_id, credential_id, item_id)
         VALUES ($1, $2, $3) ON CONFLICT DO NOTHING"
    } else {
        "DELETE FROM learning_credential_progress
         WHERE account_id = $1 AND credential_id = $2 AND item_id = $3"
    };
    sqlx::query(query)
        .bind(user.id)
        .bind(id)
        .bind(update.item_id)
        .execute(&state.pool)
        .await?;
    Ok(private(json!({
        "credentials": list_credentials(&state.pool, Some(user.id)).await?
    })))
}
