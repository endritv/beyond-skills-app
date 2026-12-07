use std::collections::BTreeSet;

use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, types::Json as PgJson};
use uuid::Uuid;

use crate::{
    ApiError,
    auth::User,
    planner::KnownSkill,
    rank::{Rank, RankScore},
};

use super::HostedState;

#[derive(Serialize)]
struct Character {
    choices: Vec<Choice>,
    selected_id: Option<String>,
    rank: CharacterRank,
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
) -> Result<Json<Character>, ApiError> {
    let Json(selection) = body?;
    let mut transaction = state.pool.begin().await?;
    let updated = sqlx::query(
        "UPDATE accounts SET character_id = $2 WHERE id = $1
         AND EXISTS (SELECT 1 FROM character_choices WHERE id = $2)",
    )
    .bind(owner.id)
    .bind(selection.character_id)
    .execute(&mut *transaction)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(ApiError::bad_request(
            "Choose a character from the catalog.",
        ));
    }
    let selection = read_character(&mut transaction, owner.id).await?;
    transaction.commit().await?;
    Ok(Json(selection))
}

async fn read_character(
    connection: &mut PgConnection,
    owner_id: Uuid,
) -> Result<Character, ApiError> {
    let rows = sqlx::query_as::<
        _,
        (
            Option<String>,
            Option<PgJson<Vec<KnownSkill>>>,
            Option<PgJson<BTreeSet<u32>>>,
        ),
    >(
        "SELECT a.character_id, p.profile -> 'skills', p.completed
         FROM accounts a LEFT JOIN profiles p ON p.owner_id = a.id WHERE a.id = $1",
    )
    .bind(owner_id)
    .fetch_all(&mut *connection)
    .await?;
    let selected_id = rows
        .first()
        .ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Sign in to continue.".into()))?
        .0
        .clone();
    let best = rows
        .into_iter()
        .filter_map(|(_, skills, completed)| Some(RankScore::new(completed?.0.len(), &skills?.0)))
        .max_by_key(|score| score.points())
        .unwrap_or_else(|| RankScore::new(0, &[]));
    let rank = Rank::calculate(best, []);
    let choices = sqlx::query_as::<_, Choice>(
        "SELECT id, archetype, variant, portrait, veteran_portrait FROM character_choices ORDER BY position",
    )
    .fetch_all(connection)
    .await?;
    Ok(Character {
        choices,
        selected_id,
        rank: CharacterRank {
            tier: rank.tier,
            points: rank.points,
            next_tier: rank.next_tier,
            next_at: rank.next_at,
            veteran_uniform: matches!(rank.tier, "Epic" | "Legendary" | "Mythic"),
        },
    })
}
