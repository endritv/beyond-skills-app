use std::collections::{BTreeSet, HashMap};

use axum::{
    Json, Router,
    extract::{
        Path, State,
        rejection::{JsonRejection, PathRejection},
    },
    routing::get,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, types::Json as PgJson};
use uuid::Uuid;

use crate::{
    ApiError,
    auth::User,
    planner::{Catalog, KnownSkill},
    rank::{Rank, RankScore},
};

use super::HostedState;

type GoalPath = Result<Path<String>, PathRejection>;

#[derive(Serialize, Default)]
struct Standing {
    participating: bool,
    peer_count: usize,
    ahead_percent: Option<usize>,
    points: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Participation {
    participating: bool,
}

pub(super) fn routes() -> Router<HostedState> {
    Router::new().route(
        "/maps/{goal_id}/standing",
        get(get_standing).put(set_participation),
    )
}

async fn get_standing(
    State(state): State<HostedState>,
    owner: User,
    path: GoalPath,
) -> Result<Json<Standing>, ApiError> {
    let goal = goal_id(&state.catalog, path)?;
    let mut connection = state.pool.acquire().await?;
    Ok(Json(read(&mut connection, owner.id, &goal).await?))
}

async fn set_participation(
    State(state): State<HostedState>,
    owner: User,
    path: GoalPath,
    body: Result<Json<Participation>, JsonRejection>,
) -> Result<Json<Standing>, ApiError> {
    let goal = goal_id(&state.catalog, path)?;
    let Json(change) = body?;
    let mut transaction = state.pool.begin().await?;
    lock_account(&mut transaction, owner.id).await?;
    if change.participating {
        sqlx::query(
            "INSERT INTO map_standings (owner_id, goal_id)
             SELECT $1, $2 WHERE EXISTS (
                 SELECT 1 FROM profiles WHERE owner_id = $1 AND profile ->> 'goal_id' = $2
             ) ON CONFLICT DO NOTHING",
        )
        .bind(owner.id)
        .bind(&goal)
        .execute(&mut *transaction)
        .await?;
    } else {
        sqlx::query("DELETE FROM map_standings WHERE owner_id = $1 AND goal_id = $2")
            .bind(owner.id)
            .bind(&goal)
            .execute(&mut *transaction)
            .await?;
    }
    let standing = read(&mut transaction, owner.id, &goal).await?;
    if change.participating && !standing.participating {
        return Err(ApiError::conflict(
            "Save a route on this map before joining its comparison.",
        ));
    }
    transaction.commit().await?;
    Ok(Json(standing))
}

fn goal_id(catalog: &Catalog, path: GoalPath) -> Result<String, ApiError> {
    let Path(goal) = path.map_err(|_| ApiError::bad_request("Invalid map ID."))?;
    if !catalog.goals.iter().any(|entry| entry.id == goal) {
        return Err(ApiError::not_found("Map not found."));
    }
    Ok(goal)
}

async fn read(
    connection: &mut PgConnection,
    owner: Uuid,
    goal: &str,
) -> Result<Standing, ApiError> {
    // A single statement uses one snapshot for consent, eligibility, and every score.
    let rows = sqlx::query_as::<_, (Uuid, bool, PgJson<Vec<KnownSkill>>, PgJson<BTreeSet<u32>>)>(
        "WITH learner AS (
             SELECT EXISTS (
                 SELECT 1 FROM map_standings WHERE owner_id = $1 AND goal_id = $2
             ) AND EXISTS (
                 SELECT 1 FROM profiles WHERE owner_id = $1 AND profile ->> 'goal_id' = $2
             ) AS participating
         )
         SELECT p.owner_id, learner.participating, p.profile -> 'skills', p.completed
         FROM profiles p CROSS JOIN learner
         WHERE p.profile ->> 'goal_id' = $2 AND (
             p.owner_id = $1 OR (learner.participating AND EXISTS (
                 SELECT 1 FROM map_standings s WHERE s.owner_id = p.owner_id AND s.goal_id = $2
             ))
         )",
    )
    .bind(owner)
    .bind(goal)
    .fetch_all(connection)
    .await?;

    let mut participating = false;
    let mut best = HashMap::<Uuid, RankScore>::new();
    for (account, participates, PgJson(skills), PgJson(completed)) in rows {
        participating = participates;
        let score = RankScore::new(completed.len(), &skills);
        let current = best.entry(account).or_insert(score);
        if score.points() > current.points() {
            *current = score;
        }
    }
    let Some(score) = best.remove(&owner) else {
        return Ok(Standing::default());
    };
    let rank = Rank::calculate(score, best.into_values().map(RankScore::points));
    Ok(Standing {
        participating,
        points: Some(rank.points),
        peer_count: rank.peer_count,
        ahead_percent: rank.ahead_percent,
    })
}

pub(super) async fn lock_account(
    connection: &mut PgConnection,
    owner: Uuid,
) -> Result<(), ApiError> {
    sqlx::query("SELECT id FROM accounts WHERE id = $1 FOR NO KEY UPDATE")
        .bind(owner)
        .fetch_optional(connection)
        .await?
        .ok_or_else(|| {
            ApiError(
                axum::http::StatusCode::UNAUTHORIZED,
                "Sign in to continue.".into(),
            )
        })?;
    Ok(())
}

pub(super) async fn clear_if_no_route(
    connection: &mut PgConnection,
    owner: Uuid,
    goal: &str,
) -> Result<(), ApiError> {
    sqlx::query(
        "DELETE FROM map_standings WHERE owner_id = $1 AND goal_id = $2 AND NOT EXISTS (
            SELECT 1 FROM profiles WHERE owner_id = $1 AND profile ->> 'goal_id' = $2
        )",
    )
    .bind(owner)
    .bind(goal)
    .execute(connection)
    .await?;
    Ok(())
}
