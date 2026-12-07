use std::{collections::BTreeMap, time::Duration};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use switchyard::{coach::Coach, hosted_app};
use tower::ServiceExt;
use uuid::Uuid;

const ORIGIN: &str = "https://learning.switchyard.example";
const HTML: &str = "/api/learning/skills/21";
const ATTEMPT: &str = "/api/learning/skills/21/attempt";
const CREDENTIALS: &str = "/api/learning/credentials";
const CKA: &str = "/api/learning/credentials/cka";

async fn send(
    app: &Router,
    method: &str,
    path: &str,
    cookie: Option<&str>,
    body: Value,
) -> (StatusCode, Option<String>, Value) {
    let mut request = Request::builder().uri(path).method(method);
    if method != "GET" {
        request = request
            .header(header::ORIGIN, ORIGIN)
            .header("X-Switchyard-Request", "1")
            .header(header::CONTENT_TYPE, "application/json");
    }
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let cookie = response.headers().get(header::SET_COOKIE).map(|cookie| {
        cookie
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned()
    });
    let body: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 64 * 1024).await.unwrap()).unwrap();
    (status, cookie, body)
}

async fn register(app: &Router) -> (Uuid, String) {
    let (status, cookie, result) = send(
        app,
        "POST",
        "/api/auth/register",
        None,
        json!({
            "name": "Learning journey",
            "email": format!("learning-{}@example.com", Uuid::new_v4()),
            "password": "a unique learning test password"
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{result}");
    (
        Uuid::parse_str(result["user"]["id"].as_str().unwrap()).unwrap(),
        cookie.unwrap(),
    )
}

async fn verify_catalog_materials(app: &Router, pool: &PgPool) {
    let catalog = send(app, "GET", "/api/catalog", None, Value::Null).await.2;
    let parents: BTreeMap<_, _> = catalog["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skill| (skill["id"].as_i64().unwrap(), skill["parent_id"].as_i64()))
        .collect();
    let lessons: BTreeMap<_, _> = sqlx::query_as::<_, (i64, bool)>(
        "SELECT skill_id, question_prompt IS NOT NULL FROM learning_lessons",
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .collect();
    for goal in catalog["goals"].as_array().unwrap() {
        let mut has_check = false;
        for target in goal["targets"].as_array().unwrap() {
            let mut station = target.as_i64();
            while let Some(id) = station {
                has_check |= lessons.get(&id).copied().unwrap_or_else(|| {
                    panic!("No learning resource for skill {id} on {}", goal["id"])
                });
                station = parents[&id];
            }
        }
        assert!(has_check, "Missing a knowledge check on {}", goal["id"]);
    }
}

#[tokio::test]
async fn hosted_learning_is_graded_persisted_and_account_scoped() {
    let Ok(database) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL is unset; skipping PostgreSQL learning exercise");
        return;
    };
    let pool = PgPool::connect(&database).await.unwrap();
    let app = hosted_app(
        pool.clone(),
        Coach::new("http://127.0.0.1:1", "test".into(), Duration::from_secs(1)),
        ORIGIN.into(),
    )
    .await
    .unwrap();
    verify_catalog_materials(&app, &pool).await;
    let (first_id, first) = register(&app).await;
    let (second_id, second) = register(&app).await;
    let guest = send(&app, "GET", HTML, None, Value::Null).await;
    assert_eq!(guest.0, StatusCode::OK);
    assert_eq!(guest.2["lesson"]["resource"]["publisher"], "MDN");
    assert!(guest.2["evidence"].is_null());
    assert!(guest.2["lesson"]["question"].get("correct").is_none());
    assert_eq!(
        send(&app, "POST", ATTEMPT, None, json!({ "choice": 1 }))
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&app, "POST", ATTEMPT, Some(&first), json!({ "choice": 3 }))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (wrong, right) = tokio::join!(
        send(&app, "POST", ATTEMPT, Some(&first), json!({ "choice": 0 })),
        send(&app, "POST", ATTEMPT, Some(&first), json!({ "choice": 1 })),
    );
    assert_eq!(wrong.0, StatusCode::OK, "{}", wrong.2);
    assert_eq!(right.0, StatusCode::OK, "{}", right.2);
    assert_eq!(wrong.2["correct"], false);
    assert_eq!(right.2["correct"], true);
    let persisted = send(&app, "GET", HTML, Some(&first), Value::Null).await.2;
    assert_eq!(
        persisted["evidence"],
        json!({ "attempts": 2, "passed": true })
    );
    let other = send(&app, "GET", HTML, Some(&second), Value::Null).await.2;
    assert_eq!(other["evidence"], json!({ "attempts": 0, "passed": false }));

    for item_id in ["review", "review", "earned"] {
        let result = send(
            &app,
            "PUT",
            CKA,
            Some(&first),
            json!({ "item_id": item_id, "done": true }),
        )
        .await;
        assert_eq!(result.0, StatusCode::OK, "{}", result.2);
    }
    let first_tracks = send(&app, "GET", CREDENTIALS, Some(&first), Value::Null)
        .await
        .2;
    assert_eq!(
        first_tracks["credentials"][0]["completed_items"],
        json!(["review"])
    );
    assert_eq!(first_tracks["credentials"][0]["self_reported_earned"], true);
    let other_tracks = send(&app, "GET", CREDENTIALS, Some(&second), Value::Null)
        .await
        .2;
    assert_eq!(other_tracks["credentials"][0]["completed_items"], json!([]));
    assert_eq!(
        other_tracks["credentials"][0]["self_reported_earned"],
        false
    );
    let updated = send(
        &app,
        "PUT",
        CKA,
        Some(&first),
        json!({ "item_id": "earned", "done": false }),
    )
    .await;
    assert_eq!(updated.0, StatusCode::OK);
    assert_eq!(updated.2["credentials"][0]["self_reported_earned"], false);

    const FIXTURE_SKILL: i64 = 4_000_000_021;
    sqlx::query(
        "INSERT INTO learning_lessons (
             skill_id, publisher, title, url, question_prompt, choices, correct_choice, explanation
         )
         VALUES ($1, 'Test publisher', 'First title', 'https://example.com',
                 'First prompt', ARRAY['First', 'Second'], 0, 'First explanation')
         ON CONFLICT (skill_id) DO NOTHING",
    )
    .bind(FIXTURE_SKILL)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE learning_lessons
         SET title = 'Updated title', correct_choice = 1, explanation = 'Updated explanation'
         WHERE skill_id = $1",
    )
    .bind(FIXTURE_SKILL)
    .execute(&pool)
    .await
    .unwrap();
    let restarted = hosted_app(
        pool.clone(),
        Coach::new("http://127.0.0.1:1", "test".into(), Duration::from_secs(1)),
        ORIGIN.into(),
    )
    .await
    .unwrap();
    let fixture_path = format!("/api/learning/skills/{FIXTURE_SKILL}");
    let after_restart = send(&restarted, "GET", &fixture_path, None, Value::Null).await;
    assert_eq!(
        after_restart.2["lesson"]["resource"]["title"],
        "Updated title"
    );
    let grade = send(
        &restarted,
        "POST",
        &format!("{fixture_path}/attempt"),
        Some(&first),
        json!({ "choice": 1 }),
    )
    .await;
    assert_eq!(grade.0, StatusCode::OK);
    assert_eq!(grade.2["correct"], true);
    assert_eq!(grade.2["feedback"], "Updated explanation");
    let saved = send(&restarted, "GET", HTML, Some(&first), Value::Null)
        .await
        .2;
    assert_eq!(saved["evidence"], json!({ "attempts": 2, "passed": true }));
    sqlx::query("DELETE FROM learning_lessons WHERE skill_id = $1")
        .bind(FIXTURE_SKILL)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM accounts WHERE id IN ($1, $2)")
        .bind(first_id)
        .bind(second_id)
        .execute(&pool)
        .await
        .unwrap();
}
