use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

const FAMILIAR: u8 = 1;
const WORKING: u8 = 2;
const CONFIDENT: u8 = 3;

#[derive(Debug, Serialize)]
pub struct Catalog {
    pub skills: Vec<Skill>,
    pub goals: Vec<Goal>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Skill {
    pub id: u32,
    pub name: String,
    pub parent_id: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct Goal {
    pub id: &'static str,
    pub name: &'static str,
    #[serde(skip)]
    targets: &'static [u32],
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Profile {
    pub goal_id: String,
    pub experience_years: u8,
    pub skills: Vec<KnownSkill>,
    pub added: Vec<u32>,
    pub excluded: Vec<u32>,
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
        let skills: Vec<Skill> = serde_json::from_str(include_str!("../skills.json"))
            .map_err(|error| format!("Invalid skill graph: {error}"))?;
        let goals = vec![
            Goal {
                id: "frontend-developer",
                name: "Frontend Developer",
                targets: &[21, 22, 26, 9, 521],
            },
            Goal {
                id: "inventory-api",
                name: "Inventory API",
                targets: &[377, 430, 14, 13],
            },
            Goal {
                id: "python-data-stack",
                name: "Python Data Stack",
                targets: &[75, 277, 167, 173, 315],
            },
        ];
        let catalog = Self { skills, goals };
        let skills = catalog.skill_index();
        if skills.len() != catalog.skills.len() {
            return Err("Duplicate skill ID in graph".into());
        }
        for skill in &catalog.skills {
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
        for goal in &catalog.goals {
            validate_ids(goal.targets.iter().copied(), &skills, "goal targets")?;
        }
        Ok(catalog)
    }

    pub fn plan(&self, profile: &Profile, completed: &BTreeSet<u32>) -> Result<Vec<Step>, String> {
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
            let (exercise, minutes) = practice(skill, required);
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

fn practice(skill: &Skill, required: u8) -> (String, u32) {
    let (exercise, minutes) = match skill.id {
        5 => (
            "Create a products table and load five rows into MySQL. Add an index on the SKU column and use EXPLAIN to check a SKU lookup.",
            45,
        ),
        7 => (
            "Filter an array of product objects by stock count. Verify that an empty array returns no results.",
            25,
        ),
        9 => (
            "Build a React product list with a search input and an empty-results state. Verify that changing the query updates the list.",
            55,
        ),
        10 => (
            "Build a Vue product filter using a computed property. Check that the count updates when the query changes.",
            45,
        ),
        13 => (
            "Package a small API in a Docker image. Run a fresh container and verify that its health endpoint responds through a mapped port.",
            50,
        ),
        14 => (
            "Create PostgreSQL product and stock tables with a foreign key. Roll back a stock update and verify that the original quantity survives.",
            55,
        ),
        21 => (
            "Build a product filter form with a visible label, a search field and a submit button. Verify that every control works by keyboard.",
            35,
        ),
        22 => (
            "Style a product list as a responsive grid. Check that it fits a narrow phone viewport without horizontal scrolling.",
            40,
        ),
        26 => (
            "Type an inventory record and a function that updates its quantity. Run the type checker against valid input and an invalid string quantity.",
            45,
        ),
        33 => (
            "Write a Node.js script that loads a stock file asynchronously and prints a total. Run it against a valid file and a missing file.",
            35,
        ),
        49 => (
            "Build an Express route that looks up a product by SKU. Check that the route returns distinct responses for known and missing SKUs.",
            45,
        ),
        70 => (
            "Define a GraphQL product type and add a query to look up a product by SKU. Run the query requesting a subset of its fields.",
            45,
        ),
        74 => (
            "Create a Postman collection for inventory lookup. Add an assertion for a product response and a second assertion for a missing SKU.",
            35,
        ),
        75 => (
            "Read inventory counts from a CSV file and total them by product. Add a test for a row with a missing quantity.",
            35,
        ),
        92 => (
            "Create two small related tables and join them to find inventory totals. Verify that a product with no stock rows still appears.",
            30,
        ),
        113 => (
            "Build a Next.js route that renders a product by SKU. Verify that an unknown SKU shows the page's missing-product state.",
            55,
        ),
        129 => (
            "Build a responsive product grid with Tailwind utilities. Verify the number of columns at two breakpoints and the keyboard focus style.",
            40,
        ),
        167 => (
            "Represent seven days of stock changes in a NumPy array. Compute running totals and verify the result against a hand-calculated example.",
            40,
        ),
        173 => (
            "Load a CSV into pandas, clean missing quantities and group sales by product. Compare the three highest totals with a manual calculation.",
            50,
        ),
        177 => (
            "Write a repeatable build checklist for a small service. Include a health check and verify your recovery steps after a simulated failed deployment.",
            30,
        ),
        221 => (
            "Describe a stock lookup request and its expected response in JSON. Include an example with a missing product and check both examples against the contract.",
            25,
        ),
        233 => (
            "Create a branch and make two focused commits. Merge the branch and inspect the resulting history to verify the changes landed.",
            30,
        ),
        256 => (
            "Write a JSON example of an inventory response with nested products. Parse it, change a quantity and verify that the serialized result parses again.",
            25,
        ),
        277 => (
            "Import sample inventory rows into a SQLite database and write a query that reports products below a reorder threshold. Check the boundary case.",
            45,
        ),
        315 => (
            "Write a stockout metric, calculate it for two sample weeks and explain which products contributed most to the change.",
            45,
        ),
        377 => (
            "Design GET and POST endpoints for an inventory API. Write example responses for a created record, an invalid quantity and a missing product.",
            45,
        ),
        386 => (
            "Write a test checklist for a product search form. Include no matches, inconsistent casing and whitespace, then record expected and actual results.",
            25,
        ),
        414 => (
            "Automate repeatable tests for a product search, including a query with no matches. Confirm the suite detects an intentionally incorrect result.",
            35,
        ),
        430 => (
            "Build a FastAPI endpoint with typed stock input. Test that valid input creates a record and that malformed input returns a validation error.",
            60,
        ),
        452 => (
            "Write Jest tests for a stock adjustment function. Cover a valid change and a change that would reduce stock below zero.",
            35,
        ),
        521 => (
            "Write a Playwright test that filters a product list by typing into its labeled search field. Assert on the result count and the no-results message.",
            50,
        ),
        1159 => (
            "Create a Vite app with a product list and run its production build. Preview the build and verify that the product list renders.",
            35,
        ),
        1183 => (
            "Set up a GitHub Actions workflow to run a sample app's tests on push. Verify a passing run and a run with a deliberately failing test.",
            45,
        ),
        _ => {
            let exercise = format!(
                "Use a documented {} example to build a small demo. Change one input, predict the result and record how the actual result compares.",
                skill.name
            );
            return (exercise, if required == WORKING { 40 } else { 25 });
        }
    };
    (exercise.into(), minutes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(goal_id: &str) -> Profile {
        Profile {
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
        for (goal_id, expected) in [
            ("frontend-developer", vec![21, 22, 7, 26, 9, 386, 414, 521]),
            ("inventory-api", vec![221, 377, 75, 430, 92, 14, 13]),
            ("python-data-stack", vec![75, 92, 277, 167, 173, 315]),
        ] {
            let steps = catalog.plan(&profile(goal_id), &BTreeSet::new()).unwrap();
            assert_eq!(
                steps.iter().map(|step| step.id).collect::<Vec<_>>(),
                expected
            );
            assert!(
                steps
                    .iter()
                    .all(|step| step.minutes > 0 && !step.exercise.is_empty())
            );
        }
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
}
