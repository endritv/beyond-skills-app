use super::{ApiError, HostedState, ProfilePath, User, owned_profile_id, read_profile};
use crate::planner::Profile;
use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Destination {
    goal_id: String,
    added: Vec<u32>,
    excluded: Vec<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Coverage {
    Met,
    NeedsPractice,
    OutsideRoute,
}

#[derive(Serialize)]
struct Rating {
    id: u32,
    level: u8,
    coverage: Coverage,
}

#[derive(Serialize)]
pub(super) struct Preview {
    skills: Vec<Rating>,
}

pub(super) async fn preview(
    State(state): State<HostedState>,
    owner: User,
    path: ProfilePath,
    body: Result<Json<Destination>, JsonRejection>,
) -> Result<Json<Preview>, ApiError> {
    let destination = body?.0;
    let source = read_profile(
        &mut *state.pool.acquire().await?,
        owned_profile_id(path)?,
        owner.id,
        false,
    )
    .await?;
    let mut draft = Profile {
        goal_id: destination.goal_id,
        added: destination.added,
        excluded: destination.excluded,
        experience_years: 0,
        name: None,
        skills: Vec::new(),
    };
    let gaps = |profile: &Profile| -> Result<BTreeSet<u32>, ApiError> {
        Ok(state
            .catalog
            .plan(profile, &BTreeSet::new())
            .map_err(ApiError::bad_request)?
            .into_iter()
            .map(|step| step.id)
            .collect())
    };
    let required = gaps(&draft)?;
    draft.skills = source.profile.skills;
    let outstanding = gaps(&draft)?;
    let skills = draft
        .skills
        .into_iter()
        .map(|skill| Rating {
            id: skill.id,
            level: skill.level,
            coverage: if outstanding.contains(&skill.id) {
                Coverage::NeedsPractice
            } else if required.contains(&skill.id) {
                Coverage::Met
            } else {
                Coverage::OutsideRoute
            },
        })
        .collect();
    Ok(Json(Preview { skills }))
}
