mod curriculum;

use curriculum::{CatalogRows, Practice, default_practice};
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sqlx::PgPool;

const FAMILIAR: u8 = 1;
const WORKING: u8 = 2;
const CONFIDENT: u8 = 3;

#[derive(Debug, Serialize)]
pub struct Catalog {
    pub skills: Vec<Skill>,
    pub goals: Vec<Goal>,
    #[serde(skip)]
    practices: BTreeMap<u32, Practice>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Skill {
    pub id: u32,
    pub name: String,
    pub parent_id: Option<u32>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct Goal {
    pub id: String,
    pub name: String,
    pub category: GoalCategory,
    pub description: String,
    pub targets: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum GoalCategory {
    Role,
    Project,
    Stack,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub goal_id: String,
    pub experience_years: u8,
    pub skills: Vec<KnownSkill>,
    pub added: Vec<u32>,
    pub excluded: Vec<u32>,
}

impl Profile {
    pub fn normalize_name(&mut self) -> Result<(), String> {
        self.name = self.validated_name()?.map(str::to_owned);
        Ok(())
    }

    fn validated_name(&self) -> Result<Option<&str>, String> {
        let name = self.name.as_deref().map(str::trim);
        if name.is_some_and(|name| !(1..=60).contains(&name.chars().count())) {
            return Err("Profile name must have 1 to 60 characters".into());
        }
        Ok(name)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct KnownSkill {
    pub id: u32,
    pub level: u8,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Step {
    pub id: u32,
    pub name: String,
    pub reason: String,
    pub exercise: String,
    pub minutes: u32,
    pub done: bool,
}

impl Catalog {
    pub fn load() -> Result<Self, String> {
        Self::from_rows(curriculum::embedded_catalog()?)
    }

    pub async fn from_postgres(pool: &PgPool) -> Result<Self, String> {
        curriculum::database_catalog(pool).await
    }

    fn from_rows(rows: CatalogRows) -> Result<Self, String> {
        if rows.skills.is_empty() || rows.goals.is_empty() {
            return Err("Catalog needs skills and goals".into());
        }
        let mut practices = BTreeMap::new();
        for practice in rows.practices {
            let id = practice.skill_id;
            if practice.minutes == 0 || practice.exercise.trim().is_empty() {
                return Err(format!("Invalid practice for skill {id}"));
            }
            if practices.insert(id, practice).is_some() {
                return Err(format!("Duplicate practice for skill {id}"));
            }
        }
        let catalog = Self {
            skills: rows.skills,
            goals: rows.goals,
            practices,
        };
        let skills = catalog.skill_index();
        if skills.len() != catalog.skills.len() {
            return Err("Duplicate skill ID in graph".into());
        }
        for skill in &catalog.skills {
            if skill.id == 0 || skill.name.trim().is_empty() {
                return Err(format!("Invalid skill {}", skill.id));
            }
            let mut visited = BTreeSet::new();
            let mut current = Some(skill.id);
            while let Some(id) = current {
                if !visited.insert(id) {
                    return Err(format!("Skill graph contains a cycle at {id}"));
                }
                current = skills
                    .get(&id)
                    .ok_or_else(|| format!("Skill graph is missing skill {id}"))?
                    .parent_id;
            }
        }
        let mut goal_ids = BTreeSet::new();
        for goal in &catalog.goals {
            if !goal_ids.insert(goal.id.as_str()) {
                return Err(format!("Duplicate goal ID {}", goal.id));
            }
            if goal.id.split('-').any(|part| {
                part.is_empty()
                    || !part
                        .bytes()
                        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            }) || goal.name.trim().is_empty()
                || goal.description.trim().is_empty()
                || goal.targets.is_empty()
            {
                return Err(format!("Invalid catalog goal {}", goal.id));
            }
            validate_ids(goal.targets.iter().copied(), &skills, "goal targets")?;
        }
        validate_ids(
            catalog.practices.keys().copied(),
            &skills,
            "skill practices",
        )?;
        Ok(catalog)
    }

    pub fn plan(&self, profile: &Profile, completed: &BTreeSet<u32>) -> Result<Vec<Step>, String> {
        profile.validated_name()?;
        let goal = self
            .goals
            .iter()
            .find(|goal| goal.id == profile.goal_id.as_str())
            .ok_or_else(|| format!("Unknown goal ID {}", profile.goal_id))?;
        let skills = self.skill_index();
        validate_ids(
            profile.skills.iter().map(|skill| skill.id),
            &skills,
            "known skills",
        )?;
        let added = validate_ids(profile.added.iter().copied(), &skills, "added skills")?;
        let excluded = validate_ids(profile.excluded.iter().copied(), &skills, "excluded skills")?;
        if let Some(id) = added.intersection(&excluded).next() {
            return Err(format!("Skill {id} is both added and excluded"));
        }
        let mut levels = BTreeMap::new();
        for skill in &profile.skills {
            if !(FAMILIAR..=CONFIDENT).contains(&skill.level) {
                return Err(format!("Skill {} must have a level from 1 to 3", skill.id));
            }
            levels.insert(skill.id, skill.level);
        }

        let mut path = Path::default();
        for &id in goal.targets.iter().chain(&added) {
            if excluded.contains(&id) {
                continue;
            }
            path.visit(id, &skills);
        }

        let mut steps = Vec::new();
        for id in path.ordered {
            let is_target = goal.targets.contains(&id);
            let is_added = added.contains(&id);
            let (required, label) = if is_target || is_added {
                (WORKING, "Working level")
            } else {
                (FAMILIAR, "Familiar level")
            };
            if excluded.contains(&id) || levels.get(&id).is_some_and(|level| *level >= required) {
                continue;
            }

            let mut reasons = Vec::new();
            if is_target {
                reasons.push(format!("{label} target for {}.", goal.name));
            }
            if is_added {
                reasons.push(format!("You added this skill at {}.", label.to_lowercase()));
            }
            if let Some(children) = path.prepares_for.get(&id) {
                let names: Vec<_> = children
                    .iter()
                    .map(|child| skills[child].name.as_str())
                    .collect();
                reasons.push(format!("{label} prerequisite for {}.", names.join(", ")));
            }
            let skill = skills[&id];
            let mut parent_id = skill.parent_id;
            while let Some(parent) = parent_id {
                let parent_skill = skills[&parent];
                let parent_required = if goal.targets.contains(&parent) || added.contains(&parent) {
                    WORKING
                } else {
                    FAMILIAR
                };
                if levels
                    .get(&parent)
                    .is_some_and(|level| *level >= parent_required)
                {
                    reasons.push(format!(
                        "You already meet the {} prerequisite.",
                        parent_skill.name
                    ));
                }
                parent_id = parent_skill.parent_id;
            }
            let (exercise, minutes) = self
                .practices
                .get(&id)
                .map(|practice| (practice.exercise.clone(), practice.minutes))
                .unwrap_or_else(|| default_practice(skill, required));
            steps.push(Step {
                id,
                name: skill.name.clone(),
                reason: reasons.join(" "),
                exercise,
                minutes,
                done: completed.contains(&id),
            });
        }
        Ok(steps)
    }

    fn skill_index(&self) -> BTreeMap<u32, &Skill> {
        self.skills.iter().map(|skill| (skill.id, skill)).collect()
    }
}

fn validate_ids(
    ids: impl IntoIterator<Item = u32>,
    skills: &BTreeMap<u32, &Skill>,
    field: &str,
) -> Result<BTreeSet<u32>, String> {
    let mut unique = BTreeSet::new();
    for id in ids {
        if !skills.contains_key(&id) {
            return Err(format!("Unknown skill ID {id} in {field}"));
        }
        if !unique.insert(id) {
            return Err(format!("Duplicate skill ID {id} in {field}"));
        }
    }
    Ok(unique)
}

#[derive(Default)]
struct Path {
    visited: BTreeSet<u32>,
    ordered: Vec<u32>,
    prepares_for: BTreeMap<u32, Vec<u32>>,
}

impl Path {
    fn visit(&mut self, id: u32, skills: &BTreeMap<u32, &Skill>) {
        if !self.visited.insert(id) {
            return;
        }
        if let Some(parent) = skills[&id].parent_id {
            self.visit(parent, skills);
            self.prepares_for.entry(parent).or_default().push(id);
        }
        self.ordered.push(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(goal_id: &str) -> Profile {
        Profile {
            name: None,
            goal_id: goal_id.into(),
            experience_years: 20,
            skills: Vec::new(),
            added: Vec::new(),
            excluded: Vec::new(),
        }
    }

    #[test]
    fn expands_each_goal_in_stable_prerequisite_order() {
        let catalog = Catalog::load().unwrap();
        let expected_routes = [
            ("frontend-developer", vec![21, 22, 7, 26, 9, 386, 414, 521]),
            ("inventory-api", vec![221, 377, 75, 430, 92, 14, 13]),
            ("python-data-stack", vec![75, 92, 277, 167, 173, 315]),
            ("react-typescript", vec![7, 26, 9, 1159, 452]),
            ("node-express", vec![7, 33, 221, 377, 49, 256]),
            ("nextjs", vec![7, 26, 9, 33, 113]),
            ("vue", vec![7, 10, 22, 129, 1159]),
            ("python-django", vec![75, 92, 277, 221, 377, 57]),
            ("java-spring", vec![56, 221, 377, 80, 92, 14]),
            ("php-laravel", vec![1, 92, 5, 4]),
            ("go-service", vec![52, 221, 377, 7, 256, 13]),
            ("csharp-dotnet", vec![104, 91, 221, 377, 156, 92, 68]),
            ("flutter-dart", vec![388, 186, 42]),
            ("kotlin-android", vec![388, 110, 124]),
            ("platform-engineer", vec![204, 13, 1183, 177, 88, 152]),
            (
                "rust-web-api",
                vec![1_000_000, 221, 377, 1_000_001, 92, 277],
            ),
            ("quality-engineer", vec![386, 74, 414, 521, 1183]),
            (
                "backend-developer",
                vec![75, 221, 377, 430, 92, 14, 386, 74],
            ),
            (
                "full-stack-developer",
                vec![7, 26, 9, 221, 377, 33, 49, 92, 14],
            ),
            ("data-analyst", vec![92, 75, 173, 315]),
            ("data-engineer", vec![75, 92, 14, 13, 1183]),
            (
                "test-automation-engineer",
                vec![7, 26, 386, 414, 452, 521, 1183],
            ),
            ("site-reliability-engineer", vec![204, 177, 13, 88, 386, 74]),
        ];
        assert_eq!(catalog.goals.len(), expected_routes.len());
        for (goal_id, expected) in expected_routes {
            let steps = catalog.plan(&profile(goal_id), &BTreeSet::new()).unwrap();
            assert_eq!(
                steps.iter().map(|step| step.id).collect::<Vec<_>>(),
                expected,
                "{goal_id}"
            );
            assert!(
                steps
                    .iter()
                    .all(|step| step.minutes > 0 && !step.exercise.starts_with("Use a documented")),
                "{goal_id} must have customized exercises"
            );
        }
    }

    #[test]
    fn serializes_goal_previews_and_normalizes_optional_names() {
        let catalog = Catalog::load().unwrap();
        let json = serde_json::to_value(&catalog).unwrap();
        let goals = json["goals"].as_array().unwrap();
        let categories: BTreeSet<_> = goals
            .iter()
            .map(|goal| goal["category"].as_str().unwrap())
            .collect();
        assert_eq!(categories, BTreeSet::from(["Project", "Role", "Stack"]));
        assert!(goals.iter().all(|goal| {
            !goal["description"].as_str().unwrap().is_empty()
                && !goal["targets"].as_array().unwrap().is_empty()
        }));

        let mut legacy: Profile = serde_json::from_value(serde_json::json!({
            "goal_id": "inventory-api", "experience_years": 5, "skills": [], "added": [], "excluded": []
        }))
        .unwrap();
        assert!(legacy.name.is_none());
        legacy.normalize_name().unwrap();
        legacy.name = Some("  Zoë  ".into());
        legacy.normalize_name().unwrap();
        assert_eq!(legacy.name.as_deref(), Some("Zoë"));
        legacy.name = Some("é".repeat(60));
        legacy.normalize_name().unwrap();
        legacy.name = Some("é".repeat(61));
        assert!(legacy.normalize_name().is_err());
        legacy.name = Some("  ".into());
        assert!(legacy.normalize_name().is_err());
    }

    #[test]
    fn applies_levels_and_keeps_completion_by_skill_id() {
        let catalog = Catalog::load().unwrap();
        let mut profile = profile("frontend-developer");
        profile.skills = vec![
            KnownSkill { id: 7, level: 1 },
            KnownSkill { id: 26, level: 1 },
        ];
        profile.added = vec![10];
        profile.excluded = vec![9];
        let completed = BTreeSet::from([9, 10]);
        let steps = catalog.plan(&profile, &completed).unwrap();
        assert!(!steps.iter().any(|step| step.id == 7 || step.id == 9));
        assert!(steps.iter().any(|step| step.id == 26 && !step.done));
        assert!(steps.iter().any(|step| {
            step.id == 26
                && step
                    .reason
                    .contains("You already meet the JavaScript prerequisite.")
        }));
        assert!(steps.iter().any(|step| step.id == 10 && step.done));
        profile.excluded.clear();
        assert!(
            catalog
                .plan(&profile, &completed)
                .unwrap()
                .iter()
                .any(|step| step.id == 9 && step.done)
        );
    }

    #[test]
    fn rejects_invalid_profile_values() {
        let catalog = Catalog::load().unwrap();
        let mut profile = profile("inventory-api");
        let completed = BTreeSet::new();
        profile.excluded = vec![99999];
        assert!(
            catalog
                .plan(&profile, &completed)
                .unwrap_err()
                .contains("Unknown skill ID")
        );
        profile.added = vec![221];
        profile.excluded = vec![221];
        assert!(
            catalog
                .plan(&profile, &completed)
                .unwrap_err()
                .contains("both added and excluded")
        );
        profile.excluded.clear();
        profile.skills = vec![KnownSkill { id: 221, level: 4 }];
        assert!(
            catalog
                .plan(&profile, &completed)
                .unwrap_err()
                .contains("level from 1 to 3")
        );
    }

    #[test]
    fn omits_ancestors_needed_only_by_an_excluded_target() {
        let catalog = Catalog::load().unwrap();
        let mut profile = profile("frontend-developer");
        profile.excluded = vec![521];
        let steps = catalog.plan(&profile, &BTreeSet::new()).unwrap();
        assert!(!steps.iter().any(|step| matches!(step.id, 386 | 414 | 521)));

        profile.excluded = vec![414];
        let steps = catalog.plan(&profile, &BTreeSet::new()).unwrap();
        assert!(steps.iter().any(|step| step.id == 386));
        assert!(steps.iter().any(|step| step.id == 521));
        assert!(!steps.iter().any(|step| step.id == 414));
    }

    #[tokio::test]
    async fn hosted_catalog_seeds_once_and_loads_validated_database_rows() {
        let Ok(database) = std::env::var("TEST_DATABASE_URL") else {
            eprintln!("TEST_DATABASE_URL is unset; skipping PostgreSQL catalog exercise");
            return;
        };
        let admin = PgPool::connect(&database).await.unwrap();
        let schema = format!("catalog_test_{}", uuid::Uuid::new_v4().simple());
        sqlx::QueryBuilder::new("CREATE SCHEMA ")
            .push(&schema)
            .build()
            .execute(&admin)
            .await
            .unwrap();
        let test_schema = schema.clone();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .after_connect(move |connection, _| {
                let test_schema = test_schema.clone();
                Box::pin(async move {
                    sqlx::query("SELECT set_config('search_path', $1, false)")
                        .bind(test_schema)
                        .execute(connection)
                        .await?;
                    Ok(())
                })
            })
            .connect(&database)
            .await
            .unwrap();
        sqlx::raw_sql(include_str!("../migrations/0004_catalog.sql"))
            .execute(&pool)
            .await
            .unwrap();
        let (first, second) =
            tokio::join!(Catalog::from_postgres(&pool), Catalog::from_postgres(&pool));
        let first = serde_json::to_value(first.unwrap()).unwrap();
        assert_eq!(first, serde_json::to_value(second.unwrap()).unwrap());
        assert_eq!(
            first,
            serde_json::to_value(Catalog::load().unwrap()).unwrap()
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM catalog_seed_releases")
                .fetch_one(&pool)
                .await
                .unwrap(),
            1
        );

        // Restore v1 descriptions for two destinations and simulate an operator edit on one.
        sqlx::raw_sql(
            "DELETE FROM catalog_seed_releases;
             INSERT INTO catalog_seed_releases (version) VALUES (1);
             UPDATE catalog_goals SET description =
                CASE id
                    WHEN 'frontend-developer' THEN 'Build accessible interfaces and verify key interactions in the browser.'
                    ELSE 'Our team uses Vue to organize supplier prototypes.'
                END
             WHERE id IN ('frontend-developer', 'vue');",
        )
        .execute(&pool)
        .await
        .unwrap();
        let upgraded = Catalog::from_postgres(&pool).await.unwrap();
        let descriptions: BTreeMap<_, _> = upgraded
            .goals
            .iter()
            .map(|goal| (goal.id.as_str(), goal.description.as_str()))
            .collect();
        assert_eq!(
            descriptions["frontend-developer"],
            "Build a searchable product list that works on a phone and with a keyboard. Test the search with Playwright."
        );
        assert_eq!(
            descriptions["vue"],
            "Our team uses Vue to organize supplier prototypes."
        );
        let versions = sqlx::query_scalar::<_, i32>(
            "SELECT version FROM catalog_seed_releases ORDER BY version",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(versions, [1, 2]);
        assert_eq!(
            serde_json::to_value(Catalog::from_postgres(&pool).await.unwrap()).unwrap(),
            serde_json::to_value(&upgraded).unwrap()
        );

        let edited_exercise = "Verify the SQL exercise loaded from PostgreSQL.";
        sqlx::query("UPDATE catalog_practice SET exercise = $1 WHERE skill_id = 92")
            .bind(edited_exercise)
            .execute(&pool)
            .await
            .unwrap();
        let database_catalog = Catalog::from_postgres(&pool).await.unwrap();
        let steps = database_catalog
            .plan(&profile("data-analyst"), &BTreeSet::new())
            .unwrap();
        assert_eq!(steps[0].exercise, edited_exercise);

        sqlx::query("UPDATE catalog_skills SET parent_id = id WHERE id = 7")
            .execute(&pool)
            .await
            .unwrap();
        assert!(
            Catalog::from_postgres(&pool)
                .await
                .unwrap_err()
                .contains("cycle")
        );
        pool.close().await;
        sqlx::QueryBuilder::new("DROP SCHEMA ")
            .push(&schema)
            .push(" CASCADE")
            .build()
            .execute(&admin)
            .await
            .unwrap();
    }
}
