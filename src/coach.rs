use crate::planner::{Catalog, Profile, Step};
use reqwest::{Client, Url, redirect::Policy};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{env, time::Duration};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RESPONSE_BYTES: usize = 16 * 1024;

#[derive(Clone)]
pub struct Coach {
    client: Option<Client>,
    endpoint: Option<Url>,
    model: String,
}

#[derive(Debug, Serialize)]
pub struct Advice {
    pub source: &'static str,
    pub exercise: String,
    pub check: String,
}

pub(crate) struct CheckPractice {
    pub topic: String,
    pub exercise: String,
    pub check: String,
}

#[derive(Deserialize)]
struct ModelResponse {
    response: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ModelAdvice {
    exercise: String,
    check: String,
}

impl Coach {
    pub fn from_env() -> Self {
        let host = env::var("OLLAMA_HOST").unwrap_or_else(|_| "http://localhost:11434".into());
        let model = env::var("OLLAMA_MODEL").unwrap_or_else(|_| "qwen2.5:3b".into());
        Self::new(&host, model, REQUEST_TIMEOUT)
    }

    pub fn new(host: &str, model: String, timeout: Duration) -> Self {
        let host = host.trim();
        let origin = if host.contains("://") {
            host.to_owned()
        } else {
            format!("http://{host}")
        };
        let endpoint = Url::parse(&origin)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .and_then(|url| url.join("/api/generate").ok());
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .timeout(timeout)
            .build()
            .ok();
        Self {
            client,
            endpoint,
            model,
        }
    }

    pub async fn advise(&self, catalog: &Catalog, profile: &Profile, step: &Step) -> Advice {
        self.advise_for(catalog, profile, step, None).await
    }

    pub(crate) async fn advise_for(
        &self,
        catalog: &Catalog,
        profile: &Profile,
        step: &Step,
        practice: Option<&CheckPractice>,
    ) -> Advice {
        if let Some(advice) = self.model_advice(catalog, profile, step, practice).await {
            return advice;
        }
        if let Some(practice) = practice {
            return Advice {
                source: "fallback",
                exercise: practice.exercise.clone(),
                check: practice.check.clone(),
            };
        }
        Advice {
            source: "fallback",
            exercise: step.exercise.clone(),
            check: format!(
                "Run or demonstrate your {} exercise from scratch. Save an output, test result, or short recording that shows it works, and explain one choice you made.",
                step.name
            ),
        }
    }

    async fn model_advice(
        &self,
        catalog: &Catalog,
        profile: &Profile,
        step: &Step,
        practice: Option<&CheckPractice>,
    ) -> Option<Advice> {
        let client = self.client.as_ref()?;
        let endpoint = self.endpoint.clone()?;
        let current_level = profile
            .skills
            .iter()
            .find(|skill| skill.id == step.id)
            .map(|skill| skill.level)
            .unwrap_or(0);
        let destination = catalog
            .goals
            .iter()
            .find(|goal| goal.id == profile.goal_id)
            .map_or(profile.goal_id.as_str(), |goal| goal.name.as_str());
        let known_skills: Vec<_> = profile
            .skills
            .iter()
            .filter(|known| known.id != step.id)
            .filter_map(|known| {
                let skill = catalog.skills.iter().find(|skill| skill.id == known.id)?;
                Some(json!({"skill": skill.name, "level": known.level}))
            })
            .take(20)
            .collect();
        let mut context = json!({
            "destination": destination,
            "experience_years": profile.experience_years,
            "current_skill_level": current_level,
            "other_known_skills": known_skills,
            "step": {
                "skill": step.name,
                "reason": step.reason,
                "built_in_exercise": step.exercise,
                "practice_minutes": step.minutes,
            },
        });
        let focus = if let Some(practice) = practice {
            context["check_practice"] = json!({
                "topic": practice.topic,
                "reference_exercise": practice.exercise,
                "reference_success_check": practice.check,
            });
            " The learner missed a knowledge check on the practice topic. Use the mechanism and expected behavior in the reference practice, with different concrete inputs. Do not mention the quiz or its answer. For valid and invalid cases, name both input values and give the outcome for each. Keep exact HTTP statuses and field names from the reference success check. Avoid vague checks like 'works as expected'."
        } else {
            ""
        };
        let prompt = format!(
            "Design a new hands-on exercise for the current skill. Use the built-in exercise only as a learning objective. \
             Pick a concrete example with a tiny input and an observable result. If the learner has a related skill, make it part of the task. \
             Match the learner's level (0 new, 1 familiar, 2 working, 3 confident) and available practice minutes. \
             In exercise, address the learner directly and give the action to take. In check, specify an expected output or behavior they can verify. \
             Use one or two short sentences per field.{focus}\nLearner and step context: {context}"
        );
        let mut response = client
            .post(endpoint)
            .json(&json!({
                "model": self.model,
                "prompt": prompt,
                "stream": false,
                "format": {
                    "type": "object",
                    "properties": {
                        "exercise": { "type": "string", "minLength": 1, "maxLength": 600 },
                        "check": { "type": "string", "minLength": 1, "maxLength": 600 },
                    },
                    "required": ["exercise", "check"],
                    "additionalProperties": false,
                },
                "options": { "temperature": 0.2, "num_predict": 384 },
            }))
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }

        let mut body = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if chunk.len() > MAX_RESPONSE_BYTES - body.len() {
                return None;
            }
            body.extend_from_slice(&chunk);
        }
        let response: ModelResponse = serde_json::from_slice(&body).ok()?;
        let advice: ModelAdvice = serde_json::from_str(&response.response).ok()?;
        let exercise = advice.exercise.trim();
        let check = advice.check.trim();
        if [exercise, check].iter().any(|text| {
            text.is_empty() || text.chars().count() > 600 || text.chars().any(char::is_control)
        }) {
            return None;
        }
        Some(Advice {
            source: "model",
            exercise: exercise.into(),
            check: check.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, http::StatusCode, routing::post};
    use serde_json::Value;
    use tokio::{net::TcpListener, task::JoinHandle, time::sleep};

    fn sample() -> (Catalog, Profile, Step) {
        let catalog = Catalog::load().unwrap();
        let profile = serde_json::from_value(json!({
            "name": "Example Learner",
            "goal_id": "inventory-api",
            "experience_years": 3,
            "skills": [{"id": 14, "level": 1}, {"id": 92, "level": 3}],
            "added": [],
            "excluded": [],
        }))
        .unwrap();
        let step = Step {
            id: 14,
            name: "PostgreSQL".into(),
            reason: "Required by the destination".into(),
            exercise: "Join two tables of sample data.".into(),
            minutes: 25,
            done: false,
        };
        (catalog, profile, step)
    }

    async fn test_coach(router: Router, timeout: Duration) -> (Coach, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let coach = Coach::new(
            &listener.local_addr().unwrap().to_string(),
            "test-model".into(),
            timeout,
        );
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (coach, server)
    }

    #[tokio::test]
    async fn uses_model_advice_and_sends_context() {
        let router = Router::new().route(
            "/api/generate",
            post(|Json(request): Json<Value>| async move {
                assert_eq!(request["model"], "test-model");
                assert_eq!(request["stream"], false);
                assert_eq!(request["format"]["required"], json!(["exercise", "check"]));
                let prompt = request["prompt"].as_str().unwrap();
                assert!(!prompt.contains("Example Learner"));
                let (_, context) = prompt.split_once("\nLearner and step context: ").unwrap();
                let context: Value = serde_json::from_str(context).unwrap();
                assert_eq!(context["experience_years"], 3);
                assert_eq!(context["current_skill_level"], 1);
                assert_eq!(context["step"]["practice_minutes"], 25);
                assert_eq!(context["step"]["skill"], "PostgreSQL");
                assert_eq!(context["destination"], "Inventory API");
                assert_eq!(context["other_known_skills"], json!([{"level": 3, "skill": "SQL"}]));
                Json(json!({
                    "response": r#"{"exercise":"Join customers and orders.","check":"The result has a row per order."}"#
                }))
            }),
        );
        let (coach, server) = test_coach(router, Duration::from_secs(2)).await;
        let (catalog, profile, step) = sample();
        let advice = coach.advise(&catalog, &profile, &step).await;
        assert_eq!(advice.source, "model");
        assert_eq!(advice.exercise, "Join customers and orders.");
        assert_eq!(advice.check, "The result has a row per order.");
        server.abort();
    }

    #[tokio::test]
    async fn missed_check_model_gets_curated_practice_without_quiz_data() {
        let router = Router::new().route(
            "/api/generate",
            post(|Json(request): Json<Value>| async move {
                let prompt = request["prompt"].as_str().unwrap();
                let (_, context) = prompt.split_once("\nLearner and step context: ").unwrap();
                let context: Value = serde_json::from_str(context).unwrap();
                assert_eq!(context["check_practice"], json!({"topic":"Transaction rollback", "reference_exercise":"fallback exercise", "reference_success_check":"fallback check"}));
                assert!(prompt.contains("learner missed a knowledge check"));
                for private in ["Example Learner", "choices", "correct_choice", "explanation", "question_prompt"] {
                    assert!(!prompt.contains(private));
                }
                Json(json!({"response": r#"{"exercise":"Start from a stock of six and abandon an edit to two.","check":"The stock is still six."}"#}))
            }),
        );
        let (coach, server) = test_coach(router, Duration::from_secs(2)).await;
        let (catalog, profile, step) = sample();
        let practice = CheckPractice {
            topic: "Transaction rollback".into(),
            exercise: "fallback exercise".into(),
            check: "fallback check".into(),
        };
        assert_eq!(
            coach
                .advise_for(&catalog, &profile, &step, Some(&practice))
                .await
                .source,
            "model"
        );
        server.abort();
    }

    #[tokio::test]
    async fn uses_fallback_when_model_is_unavailable() {
        let router = Router::new().route(
            "/api/generate",
            post(|| async { StatusCode::SERVICE_UNAVAILABLE }),
        );
        let (coach, server) = test_coach(router, Duration::from_secs(2)).await;
        let (catalog, profile, step) = sample();
        let advice = coach.advise(&catalog, &profile, &step).await;
        assert_eq!(advice.source, "fallback");
        assert_eq!(advice.exercise, step.exercise);
        assert!(advice.check.contains("PostgreSQL"));
        server.abort();
    }

    #[tokio::test]
    async fn uses_fallback_when_connection_is_refused() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        drop(listener);

        let coach = Coach::new(&host, "test-model".into(), Duration::from_secs(2));
        let (catalog, profile, step) = sample();
        assert_eq!(
            coach.advise(&catalog, &profile, &step).await.source,
            "fallback"
        );
    }

    #[tokio::test]
    async fn uses_fallback_for_invalid_model_output() {
        let router = Router::new().route(
            "/api/generate",
            post(|| async { Json(json!({"response": r#"{"exercise":" ","check":"Run it."}"#})) }),
        );
        let (coach, server) = test_coach(router, Duration::from_secs(2)).await;
        let (catalog, profile, step) = sample();
        assert_eq!(
            coach.advise(&catalog, &profile, &step).await.source,
            "fallback"
        );
        server.abort();
    }

    #[tokio::test]
    async fn rejects_oversized_responses_even_when_the_advice_is_valid() {
        let router = Router::new().route(
            "/api/generate",
            post(|| async {
                Json(json!({
                    "response": r#"{"exercise":"Join two tables.","check":"Return one row."}"#,
                    "padding": "x".repeat(MAX_RESPONSE_BYTES),
                }))
            }),
        );
        let (coach, server) = test_coach(router, Duration::from_secs(2)).await;
        let (catalog, profile, step) = sample();
        let advice = coach.advise(&catalog, &profile, &step).await;
        assert_eq!(advice.source, "fallback");
        assert_eq!(advice.exercise, step.exercise);
        server.abort();
    }

    #[tokio::test]
    async fn uses_fallback_on_timeout() {
        let router = Router::new().route(
            "/api/generate",
            post(|| async {
                sleep(Duration::from_secs(2)).await;
                Json(json!({
                    "response": r#"{"exercise":"Join two tables.","check":"Inspect the matched rows."}"#
                }))
            }),
        );
        let (coach, server) = test_coach(router, Duration::from_millis(100)).await;
        let (catalog, profile, step) = sample();
        assert_eq!(
            coach.advise(&catalog, &profile, &step).await.source,
            "fallback"
        );
        server.abort();
    }
}
