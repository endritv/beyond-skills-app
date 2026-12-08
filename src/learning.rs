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
        .route(
            "/learning/credentials",
            get(credentials).post(create_credential),
        )
        .route(
            "/learning/credentials/{id}",
            put(update_credential)
                .patch(edit_credential)
                .delete(remove_credential),
        )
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

pub(crate) async fn missed_check_practice(
    connection: &mut sqlx::PgConnection,
    owner_id: Uuid,
    skill_id: u32,
) -> Result<Option<crate::coach::CheckPractice>, sqlx::Error> {
    let practice = sqlx::query_as::<_, (String, String, String)>(
        "SELECT COALESCE(c.topic, p.topic),
                COALESCE(c.exercise, p.exercise),
                COALESCE(c.success_check, p.success_check)
         FROM learning_evidence e
         JOIN learning_lessons l USING (skill_id)
         LEFT JOIN learning_check_practice p USING (skill_id)
         LEFT JOIN learning_choice_practice c
           ON c.skill_id = e.skill_id AND c.choice_key = e.last_wrong_choice_key
           AND c.question_prompt = l.question_prompt
           AND c.choice_text = l.choices[c.choice_index + 1]
           AND c.choice_index <> l.correct_choice
         WHERE e.account_id = $1 AND e.skill_id = $2
         AND e.attempts > 0 AND e.passed_at IS NULL AND l.question_prompt IS NOT NULL
         AND (c.skill_id IS NOT NULL OR p.skill_id IS NOT NULL)",
    )
    .bind(owner_id)
    .bind(i64::from(skill_id))
    .fetch_optional(connection)
    .await?;
    Ok(
        practice.map(|(topic, exercise, check)| crate::coach::CheckPractice {
            topic,
            exercise,
            check,
        }),
    )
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

#[derive(sqlx::FromRow)]
struct GradedQuestion {
    choice_count: i32,
    correct_choice: i16,
    explanation: String,
    wrong_choice_feedback: Option<Vec<Option<String>>>,
    choice_key: Option<String>,
}

async fn attempt(
    State(state): State<LearningState>,
    user: User,
    Path(path): Path<String>,
    body: Result<Json<Answer>, JsonRejection>,
) -> Result<Response, LearningError> {
    let id = skill_id(&path)?;
    let Json(answer) = body?;
    let choice_index = i16::try_from(answer.choice)
        .map_err(|_| LearningError(StatusCode::BAD_REQUEST, "Invalid answer choice."))?;
    let question = sqlx::query_as::<_, GradedQuestion>(
        "SELECT cardinality(l.choices) AS choice_count, l.correct_choice, l.explanation,
                    l.wrong_choice_feedback, p.choice_key
             FROM learning_lessons l
             LEFT JOIN learning_choice_practice p
               ON p.skill_id = l.skill_id AND p.choice_index = $2
               AND p.question_prompt = l.question_prompt
               AND p.choice_text = l.choices[p.choice_index + 1]
               AND p.choice_index <> l.correct_choice
             WHERE l.skill_id = $1 AND l.question_prompt IS NOT NULL",
    )
    .bind(i64::from(id))
    .bind(choice_index)
    .fetch_optional(&state.pool)
    .await?
    .ok_or(LearningError(
        StatusCode::NOT_FOUND,
        "No knowledge check is available.",
    ))?;
    if answer.choice >= question.choice_count as usize {
        return Err(LearningError(
            StatusCode::BAD_REQUEST,
            "Invalid answer choice.",
        ));
    }
    let correct = choice_index == question.correct_choice;
    let feedback = if correct {
        question.explanation
    } else {
        question
            .wrong_choice_feedback
            .and_then(|choices| choices.into_iter().nth(answer.choice).flatten())
            .filter(|hint| !hint.trim().is_empty())
            .unwrap_or_else(|| "Review the resource and try another answer.".into())
    };
    let evidence = sqlx::query_as::<_, (i64, bool)>(
        "INSERT INTO learning_evidence (account_id, skill_id, attempts, passed_at, last_wrong_choice_key)
         VALUES ($1, $2, 1, CASE WHEN $3 THEN CURRENT_TIMESTAMP END, $4)
         ON CONFLICT (account_id, skill_id) DO UPDATE SET
           attempts = learning_evidence.attempts + 1,
           passed_at = COALESCE(learning_evidence.passed_at, EXCLUDED.passed_at),
           last_wrong_choice_key = CASE
               WHEN learning_evidence.passed_at IS NULL AND EXCLUDED.passed_at IS NULL
               THEN EXCLUDED.last_wrong_choice_key
           END
         RETURNING attempts, passed_at IS NOT NULL",
    )
    .bind(user.id)
    .bind(i64::from(id))
    .bind(correct)
    .bind(question.choice_key)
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
const PERSONAL_PREFIX: &str = "personal-";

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
    skill_ids: Vec<i64>,
    milestones: DbJson<Vec<Milestone>>,
    #[serde(skip_serializing_if = "is_false")]
    personal: bool,
}

fn is_false(value: &bool) -> bool {
    !value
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
        "SELECT id, name, issuer, url, goal_ids, skill_ids, milestones, personal FROM (
           SELECT id, name, issuer, url, goal_ids, skill_ids, milestones, FALSE AS personal,
                  sort_order, NULL::TIMESTAMPTZ AS created_at
           FROM learning_credentials
           UNION ALL
           SELECT 'personal-' || id::TEXT, name, issuer, url, ARRAY[]::TEXT[], ARRAY[]::BIGINT[],
                  milestones, TRUE, 0, created_at
           FROM learning_personal_credentials WHERE account_id = $1
         ) AS tracks ORDER BY personal, sort_order, created_at, id",
    )
    .bind(user)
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
struct CredentialDetails {
    name: String,
    issuer: String,
    url: String,
}

fn credential_label(value: &str) -> Result<&str, LearningError> {
    let value = value.trim();
    if !(1..=120).contains(&value.chars().count()) || value.chars().any(char::is_control) {
        return Err(LearningError(
            StatusCode::BAD_REQUEST,
            "Enter a credential name and issuer of 1 to 120 characters each.",
        ));
    }
    Ok(value)
}

fn credential_url(value: &str) -> Result<String, LearningError> {
    let invalid = || {
        LearningError(
            StatusCode::BAD_REQUEST,
            "Enter an external HTTPS page without embedded credentials.",
        )
    };
    let value = value.trim();
    let (scheme, remainder) = value.split_once("://").ok_or_else(invalid)?;
    if !scheme.eq_ignore_ascii_case("https")
        || value.len() > 2048
        || value.chars().any(char::is_control)
        || value.contains('\\')
        || remainder
            .split(['/', '?', '#'])
            .next()
            .is_none_or(|host| host.is_empty() || host.contains('@'))
    {
        return Err(invalid());
    }
    let parsed = reqwest::Url::parse(value).map_err(|_| invalid())?;
    let Some(domain) = parsed.domain() else {
        return Err(invalid());
    };
    let domain = domain.trim_end_matches('.');
    if !domain.contains('.') || domain.ends_with(".localhost") {
        return Err(invalid());
    }
    let url = parsed.to_string();
    if url.len() > 2048 {
        return Err(invalid());
    }
    Ok(url)
}

async fn create_credential(
    State(state): State<LearningState>,
    user: User,
    body: Result<Json<CredentialDetails>, JsonRejection>,
) -> Result<impl IntoResponse, LearningError> {
    let Json(credential) = body?;
    let name = credential_label(&credential.name)?;
    let issuer = credential_label(&credential.issuer)?;
    let url = credential_url(&credential.url)?;
    let credential = sqlx::query_as::<_, Credential>(
        "INSERT INTO learning_personal_credentials (id, account_id, name, issuer, url)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING 'personal-' || id::TEXT AS id, name, issuer, url,
                   ARRAY[]::TEXT[] AS goal_ids, ARRAY[]::BIGINT[] AS skill_ids, milestones, TRUE AS personal",
    )
    .bind(Uuid::new_v4())
    .bind(user.id)
    .bind(name)
    .bind(issuer)
    .bind(url)
    .fetch_one(&state.pool)
    .await?;
    let progress = CredentialProgress {
        credential,
        completed_items: Vec::new(),
        self_reported_earned: false,
    };
    Ok((
        StatusCode::CREATED,
        private(json!({ "credential": progress })),
    ))
}

fn missing_credential() -> LearningError {
    LearningError(StatusCode::NOT_FOUND, "No credential track has that ID.")
}

fn personal_credential_id(path: &str) -> Result<Uuid, LearningError> {
    let raw = path
        .strip_prefix(PERSONAL_PREFIX)
        .ok_or_else(missing_credential)?;
    Uuid::parse_str(raw)
        .ok()
        .filter(|uuid| uuid.to_string() == raw)
        .ok_or_else(missing_credential)
}

async fn edit_credential(
    State(state): State<LearningState>,
    user: User,
    Path(id): Path<String>,
    body: Result<Json<CredentialDetails>, JsonRejection>,
) -> Result<Response, LearningError> {
    let personal_id = personal_credential_id(&id)?;
    let Json(credential) = body?;
    let name = credential_label(&credential.name)?;
    let issuer = credential_label(&credential.issuer)?;
    let url = credential_url(&credential.url)?;
    let updated = sqlx::query_as::<_, Credential>(
        "UPDATE learning_personal_credentials SET name = $3, issuer = $4, url = $5
         WHERE id = $1 AND account_id = $2
         RETURNING 'personal-' || id::TEXT AS id, name, issuer, url,
                   ARRAY[]::TEXT[] AS goal_ids, ARRAY[]::BIGINT[] AS skill_ids, milestones, TRUE AS personal",
    )
    .bind(personal_id)
    .bind(user.id)
    .bind(name)
    .bind(issuer)
    .bind(url)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(missing_credential)?;
    Ok(private(json!({ "credential": updated })))
}

async fn remove_credential(
    State(state): State<LearningState>,
    user: User,
    Path(id): Path<String>,
) -> Result<Response, LearningError> {
    let personal_id = personal_credential_id(&id)?;
    let mut transaction = state.pool.begin().await?;
    let result =
        sqlx::query("DELETE FROM learning_personal_credentials WHERE id = $1 AND account_id = $2")
            .bind(personal_id)
            .bind(user.id)
            .execute(&mut *transaction)
            .await?;
    if result.rows_affected() == 0 {
        return Err(missing_credential());
    }
    sqlx::query(
        "DELETE FROM learning_credential_progress WHERE account_id = $1 AND credential_id = $2",
    )
    .bind(user.id)
    .bind(id)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(private(json!({ "removed": true })))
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
    let mut transaction = state.pool.begin().await?;
    let milestones = if id.starts_with(PERSONAL_PREFIX) {
        sqlx::query_scalar::<_, DbJson<Vec<Milestone>>>(
            "SELECT milestones FROM learning_personal_credentials
             WHERE id = $1 AND account_id = $2 FOR UPDATE",
        )
        .bind(personal_credential_id(&id)?)
        .bind(user.id)
        .fetch_optional(&mut *transaction)
        .await?
    } else {
        sqlx::query_scalar::<_, DbJson<Vec<Milestone>>>(
            "SELECT milestones FROM learning_credentials WHERE id = $1",
        )
        .bind(&id)
        .fetch_optional(&mut *transaction)
        .await?
    };
    let DbJson(milestones) = milestones.ok_or_else(missing_credential)?;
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
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(private(json!({
        "credentials": list_credentials(&state.pool, Some(user.id)).await?
    })))
}
