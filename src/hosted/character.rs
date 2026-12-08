use std::collections::BTreeSet;

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, types::Json as PgJson};
use uuid::Uuid;

use crate::{
    ApiError,
    auth::User,
    planner::KnownSkill,
    rank::{Rank, RankScore},
};

use super::{HostedState, standings::lock_account};

#[derive(Serialize)]
struct Character {
    choices: Vec<Choice>,
    selected_id: Option<String>,
    change_available_at: Option<String>,
    rank: CharacterRank,
    progress: AccountProgress,
}

#[derive(Serialize, sqlx::FromRow)]
struct Choice {
    id: String,
    archetype: String,
    variant: String,
    portrait: String,
    veteran_portrait: String,
}

#[derive(Serialize)]
struct CharacterRank {
    tier: &'static str,
    points: usize,
    next_tier: Option<&'static str>,
    next_at: Option<usize>,
    veteran_uniform: bool,
}

#[derive(Serialize)]
struct AccountProgress {
    saved_routes: usize,
    practiced_skills: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    character_id: String,
}

pub(super) fn routes() -> Router<HostedState> {
    Router::new().route("/character", get(get_character).put(select_character))
}

async fn get_character(
    State(state): State<HostedState>,
    owner: User,
) -> Result<Json<Character>, ApiError> {
    let mut connection = state.pool.acquire().await?;
    Ok(Json(read_character(&mut connection, owner.id).await?))
}

async fn select_character(
    State(state): State<HostedState>,
    owner: User,
    body: Result<Json<Selection>, JsonRejection>,
) -> Result<Response, ApiError> {
    let Json(selection) = body?;
    let known = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM character_choices WHERE id = $1)",
    )
    .bind(&selection.character_id)
    .fetch_one(&state.pool)
    .await?;
    if !known {
        return Err(ApiError::bad_request(
            "Choose a character from the catalog.",
        ));
    }

    let mut transaction = state.pool.begin().await?;
    lock_account(&mut transaction, owner.id).await?;
    sqlx::query(
        "UPDATE accounts SET character_id = $2, character_changed_at = clock_timestamp()
         WHERE id = $1 AND character_id IS DISTINCT FROM $2
         AND (character_changed_at IS NULL OR character_changed_at + interval '48 hours' <= clock_timestamp())",
    )
    .bind(owner.id)
    .bind(&selection.character_id)
    .execute(&mut *transaction)
    .await?;
    let character = read_character(&mut transaction, owner.id).await?;
    transaction.commit().await?;
    if character.selected_id.as_deref() != Some(selection.character_id.as_str()) {
        return Ok((
            StatusCode::CONFLICT,
            Json(json!({
                "error": "You can change characters again 48 hours after your last choice.",
                "change_available_at": character.change_available_at,
            })),
        )
            .into_response());
    }
    Ok(Json(character).into_response())
}

async fn read_character(
    connection: &mut PgConnection,
    owner_id: Uuid,
) -> Result<Character, ApiError> {
    let rows = sqlx::query_as::<
        _,
        (
            Option<String>,
            Option<String>,
            Option<PgJson<Vec<KnownSkill>>>,
            Option<PgJson<BTreeSet<u32>>>,
        ),
    >(
        "SELECT a.character_id,
                to_char((a.character_changed_at + interval '48 hours') AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"'),
                p.profile -> 'skills', p.completed
         FROM accounts a LEFT JOIN profiles p ON p.owner_id = a.id WHERE a.id = $1",
    )
    .bind(owner_id)
    .fetch_all(&mut *connection)
    .await?;
    let (selected_id, change_available_at, _, _) = rows
        .first()
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Sign in to continue.".into()))?;
    let selected_id = selected_id.clone();
    let change_available_at = change_available_at.clone();
    let mut best = RankScore::new(0, &[]);
    let mut saved_routes = 0;
    let mut practiced = BTreeSet::new();
    for (PgJson(skills), PgJson(completed)) in rows
        .into_iter()
        .filter_map(|(_, _, skills, completed)| skills.zip(completed))
    {
        let score = RankScore::new(completed.len(), &skills);
        if score.points() > best.points() {
            best = score;
        }
        saved_routes += 1;
        practiced.extend(completed);
    }
    let rank = Rank::calculate(best, []);
    let choices = sqlx::query_as::<_, Choice>(
        "SELECT id, archetype, variant, portrait, veteran_portrait FROM character_choices ORDER BY position",
    )
    .fetch_all(connection)
    .await?;
    Ok(Character {
        choices,
        selected_id,
        change_available_at,
        progress: AccountProgress {
            saved_routes,
            practiced_skills: practiced.len(),
        },
        rank: CharacterRank {
            tier: rank.tier,
            points: rank.points,
            next_tier: rank.next_tier,
            next_at: rank.next_at,
            veteran_uniform: matches!(rank.tier, "Epic" | "Legendary" | "Mythic"),
        },
    })
}
