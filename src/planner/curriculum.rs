use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction, types::Json};

use super::{Catalog, Goal, Skill, WORKING};

#[derive(Deserialize)]
struct Seed {
    version: i32,
    additional_skills: Vec<Skill>,
    goals: Vec<Goal>,
    practices: Vec<Practice>,
}

#[derive(Deserialize)]
struct DescriptionRelease {
    version: i32,
    goals: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct DescriptionUpdate {
    id: String,
    previous: String,
    description: String,
}

#[derive(Deserialize)]
pub(super) struct CatalogRows {
    pub(super) skills: Vec<Skill>,
    pub(super) goals: Vec<Goal>,
    pub(super) practices: Vec<Practice>,
}

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Practice {
    pub(super) skill_id: u32,
    pub(super) exercise: String,
    pub(super) minutes: u32,
}

impl Seed {
    fn read() -> Result<Self, String> {
        serde_json::from_str(include_str!("../../seeds/catalog-v1.json"))
            .map_err(|error| format!("Invalid catalog seed: {error}"))
    }

    fn into_rows(self) -> Result<CatalogRows, String> {
        let mut skills: Vec<Skill> = serde_json::from_str(include_str!("../../skills.json"))
            .map_err(|error| format!("Invalid skill graph: {error}"))?;
        skills.extend(self.additional_skills);
        Ok(CatalogRows {
            skills,
            goals: self.goals,
            practices: self.practices,
        })
    }
}

impl DescriptionRelease {
    fn apply(seed: &mut Seed) -> Result<Vec<DescriptionUpdate>, String> {
        let release: Self =
            serde_json::from_str(include_str!("../../seeds/catalog-v2-descriptions.json"))
                .map_err(|error| format!("Invalid catalog description release: {error}"))?;
        let mut updates = Vec::new();
        for (id, description) in release.goals {
            if description.trim().is_empty() {
                return Err(format!("Empty description for destination {id}"));
            }
            let goal = seed
                .goals
                .iter_mut()
                .find(|goal| goal.id == id)
                .ok_or_else(|| {
                    format!("Unknown destination {id} in the catalog description release")
                })?;
            let previous = std::mem::replace(&mut goal.description, description);
            updates.push(DescriptionUpdate {
                id,
                previous,
                description: goal.description.clone(),
            });
        }
        seed.version = release.version;
        Ok(updates)
    }
}

pub(super) fn embedded_catalog() -> Result<CatalogRows, String> {
    let mut seed = Seed::read()?;
    DescriptionRelease::apply(&mut seed)?;
    seed.into_rows()
}

pub(super) async fn database_catalog(pool: &PgPool) -> Result<Catalog, String> {
    let mut seed = Seed::read()?;
    let base_version = seed.version;
    let descriptions = DescriptionRelease::apply(&mut seed)?;
    let mut transaction = pool.begin().await.map_err(database_error)?;
    sqlx::query("LOCK TABLE catalog_seed_releases IN EXCLUSIVE MODE")
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
    let installed: Option<i32> =
        sqlx::query_scalar("SELECT max(version) FROM catalog_seed_releases")
            .fetch_one(&mut *transaction)
            .await
            .map_err(database_error)?;
    match installed {
        Some(version) if seed.version == version => {}
        Some(version) if base_version == version => {
            upgrade_descriptions(&mut transaction, seed.version, descriptions)
                .await
                .map_err(database_error)?;
        }
        Some(version) => return Err(format!("Unsupported database catalog release {version}")),
        None => {
            let version = seed.version;
            install(&mut transaction, version, seed.into_rows()?)
                .await
                .map_err(database_error)?;
        }
    }
    let Json(rows) = sqlx::query_scalar::<_, Json<CatalogRows>>(
        "SELECT jsonb_build_object(
            'skills', COALESCE((
                SELECT jsonb_agg(to_jsonb(s) - 'position' ORDER BY s.position)
                FROM catalog_skills s
            ), '[]'::jsonb),
            'goals', COALESCE((
                SELECT jsonb_agg(
                    (to_jsonb(g) - 'position') || jsonb_build_object(
                        'targets', COALESCE((
                            SELECT jsonb_agg(t.skill_id ORDER BY t.position)
                            FROM catalog_goal_targets t WHERE t.goal_id = g.id
                        ), '[]'::jsonb)
                    ) ORDER BY g.position)
                FROM catalog_goals g
            ), '[]'::jsonb),
            'practices', COALESCE((
                SELECT jsonb_agg(to_jsonb(p)) FROM catalog_practice p
            ), '[]'::jsonb)
        )",
    )
    .fetch_one(&mut *transaction)
    .await
    .map_err(database_error)?;
    let catalog = Catalog::from_rows(rows)?;
    transaction.commit().await.map_err(database_error)?;
    Ok(catalog)
}

async fn upgrade_descriptions(
    transaction: &mut Transaction<'_, Postgres>,
    version: i32,
    updates: Vec<DescriptionUpdate>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE catalog_goals AS goal SET description = patch.description
         FROM jsonb_to_recordset($1) AS patch(id text, previous text, description text)
         WHERE goal.id = patch.id AND goal.description = patch.previous",
    )
    .bind(Json(updates))
    .execute(&mut **transaction)
    .await?;
    sqlx::query("INSERT INTO catalog_seed_releases (version) VALUES ($1)")
        .bind(version)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

async fn install(
    transaction: &mut Transaction<'_, Postgres>,
    version: i32,
    rows: CatalogRows,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO catalog_skills (id, name, parent_id, position)
         SELECT (item->>'id')::bigint, item->>'name', (item->>'parent_id')::bigint, position
         FROM jsonb_array_elements($1) WITH ORDINALITY AS skills(item, position)",
    )
    .bind(Json(rows.skills))
    .execute(&mut **transaction)
    .await?;
    sqlx::query(
        "INSERT INTO catalog_goals (id, name, category, description, position)
         SELECT item->>'id', item->>'name', item->>'category', item->>'description', position
         FROM jsonb_array_elements($1) WITH ORDINALITY AS goals(item, position)",
    )
    .bind(Json(&rows.goals))
    .execute(&mut **transaction)
    .await?;
    sqlx::query(
        "INSERT INTO catalog_goal_targets (goal_id, skill_id, position)
         SELECT goal->>'id', skill::bigint, position
         FROM jsonb_array_elements($1) AS goals(goal)
         CROSS JOIN LATERAL jsonb_array_elements_text(goal->'targets') WITH ORDINALITY
            AS targets(skill, position)",
    )
    .bind(Json(rows.goals))
    .execute(&mut **transaction)
    .await?;
    sqlx::query(
        "INSERT INTO catalog_practice (skill_id, exercise, minutes)
         SELECT skill_id, exercise, minutes
         FROM jsonb_to_recordset($1) AS practices(skill_id bigint, exercise text, minutes bigint)",
    )
    .bind(Json(rows.practices))
    .execute(&mut **transaction)
    .await?;
    sqlx::query("INSERT INTO catalog_seed_releases (version) VALUES ($1)")
        .bind(version)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

fn database_error(error: sqlx::Error) -> String {
    format!("Could not load the database catalog: {error}")
}

pub(super) fn default_practice(skill: &Skill, required: u8) -> (String, u32) {
    (
        format!(
            "Use a documented {} example to build a small demo. Change one input, predict the result and record how the actual result compares.",
            skill.name
        ),
        if required == WORKING { 40 } else { 25 },
    )
}
