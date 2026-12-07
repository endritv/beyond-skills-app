use std::time::Duration;

use axum::{
    Json, Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    routing::post,
};
use serde_json::{Value, json};
use switchyard::{app, coach::Coach};
use tempfile::tempdir;
use tokio::net::TcpListener;
use tower::ServiceExt;

fn profile() -> Value {
    json!({
        "goal_id": "frontend-developer",
        "experience_years": 4,
        "skills": [],
        "added": [],
        "excluded": []
    })
}

fn coach(host: &str) -> Coach {
    Coach::new(host, "test-model".into(), Duration::from_secs(1))
}

async fn request(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.map_or(Body::empty(), |body| Body::from(body.to_string())))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/json");
    let bytes = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

async fn create(app: &Router, profile: Value) -> (String, Value) {
    let (status, snapshot) = request(app, "POST", "/api/profiles", Some(profile)).await;
    assert_eq!(status, StatusCode::CREATED);
    let path = format!("/api/profiles/{}", snapshot["id"].as_str().unwrap());
    (path, snapshot)
}

#[tokio::test]
async fn completion_survives_replanning_restart_and_competing_updates() {
    let directory = tempdir().unwrap();
    let database = directory.path().join("switchyard.sqlite3");
    let router = app(&database, coach("http://127.0.0.1:1")).unwrap();
    let concurrent_router = app(&database, coach("http://127.0.0.1:1")).unwrap();
    let (path, initial) = create(&router, profile()).await;
    let (other_path, other) = create(&router, profile()).await;
    let progress = format!("{path}/progress");
    let skill = &initial["next_id"];

    let first = request(
        &router,
        "PUT",
        &progress,
        Some(json!({
            "version": initial["version"], "skill_id": skill, "done": true
        })),
    );
    let concurrent = request(
        &concurrent_router,
        "PUT",
        &progress,
        Some(json!({
            "version": initial["version"], "skill_id": skill, "done": true
        })),
    );
    let (left, right) = tokio::join!(first, concurrent);
    let (saved, rejected) = if left.0 == StatusCode::OK {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!(saved.0, StatusCode::OK);
    assert_eq!(rejected.0, StatusCode::CONFLICT);
    assert!(rejected.1["error"].is_string());
    assert_ne!(saved.1["next_id"], *skill);

    let mut excluded = profile();
    excluded["excluded"] = json!([skill]);
    let (status, _) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": initial["version"], "profile": excluded
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, hidden) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": saved.1["version"], "profile": excluded
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        hidden["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|step| step["id"] != *skill)
    );
    drop(router);
    drop(concurrent_router);

    let router = app(&database, coach("http://127.0.0.1:1")).unwrap();
    assert_eq!(
        request(&router, "GET", &path, None).await,
        (StatusCode::OK, hidden.clone())
    );
    assert_eq!(
        request(&router, "GET", &other_path, None).await,
        (StatusCode::OK, other)
    );
    let (status, reappeared) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": hidden["version"], "profile": profile()
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        reappeared["steps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|step| { step["id"] == *skill && step["done"] == true })
    );
}

#[tokio::test]
async fn validates_inputs_and_returns_json_errors() {
    let router = app(":memory:", coach("http://127.0.0.1:1")).unwrap();
    let (status, catalog) = request(&router, "GET", "/api/catalog", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(catalog["goals"].as_array().unwrap().len(), 3);
    assert!(
        catalog["skills"]
            .as_array()
            .unwrap()
            .iter()
            .all(|skill| skill.get("parent_id").is_some())
    );
    let mut invalid = profile();
    invalid["skills"] = json!([{ "id": 21, "level": 4 }]);
    let mut oversized = profile();
    oversized["goal_id"] = json!("a".repeat(33 * 1024));
    let (path, current) = create(&router, profile()).await;
    for (method, route, body, expected) in [
        (
            "POST",
            "/api/profiles",
            Some(invalid),
            StatusCode::BAD_REQUEST,
        ),
        (
            "POST",
            "/api/profiles",
            Some(oversized),
            StatusCode::PAYLOAD_TOO_LARGE,
        ),
        ("POST", "/api/profiles", None, StatusCode::BAD_REQUEST),
        (
            "GET",
            "/api/profiles/no-such-id",
            None,
            StatusCode::NOT_FOUND,
        ),
        ("GET", "/api/no-such-route", None, StatusCode::NOT_FOUND),
        (
            "DELETE",
            path.as_str(),
            None,
            StatusCode::METHOD_NOT_ALLOWED,
        ),
    ] {
        let (status, error) = request(&router, method, route, body).await;
        assert_eq!(status, expected);
        assert!(error["error"].is_string());
    }
    let (status, _) = request(
        &router,
        "PUT",
        &format!("{path}/progress"),
        Some(json!({
            "version": current["version"], "skill_id": 99999, "done": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        request(&router, "GET", &path, None).await,
        (StatusCode::OK, current)
    );
}

#[tokio::test]
async fn coaching_uses_the_current_next_step_without_mutating_progress() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", listener.local_addr().unwrap());
    let model = Router::new().route(
        "/api/generate",
        post(|Json(input): Json<Value>| async move {
            let prompt = input["prompt"].as_str().unwrap();
            assert!(prompt.contains("HTML"));
            assert_eq!(input["model"], "test-model");
            Json(json!({"response": json!({
            "exercise": "Build a keyboard-accessible search form.",
            "check": "Submit the form using Enter."
        }).to_string()}))
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, model).await.unwrap() });
    let router = app(":memory:", coach(&host)).unwrap();
    let (path, snapshot) = create(&router, profile()).await;
    let coach_path = format!("{path}/coach");
    let (status, advice) = request(&router, "POST", &coach_path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        advice,
        json!({
            "source": "model",
            "exercise": "Build a keyboard-accessible search form.",
            "check": "Submit the form using Enter."
        })
    );
    assert_eq!(
        request(&router, "GET", &path, None).await,
        (StatusCode::OK, snapshot.clone())
    );

    server.abort();
    let _ = server.await;
    let (status, fallback) = request(&router, "POST", &coach_path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fallback["source"], "fallback");

    let mut excluded = profile();
    excluded["excluded"] = Value::Array(
        snapshot["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|step| step["id"].clone())
            .collect(),
    );
    let (status, completed) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": snapshot["version"], "profile": excluded
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(completed["next_id"].is_null());
    let (status, error) = request(&router, "POST", &coach_path, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(error["error"].is_string());
}
