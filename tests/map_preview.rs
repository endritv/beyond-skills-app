use std::time::Duration;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use switchyard::{coach::Coach, hosted_app};
use tower::ServiceExt;

const ORIGIN: &str = "https://preview.switchyard.invalid";

async fn preview(app: &Router, goal: &str, body: Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .uri(format!("/api/maps/{goal}/preview"))
        .method("POST")
        .header(header::ORIGIN, ORIGIN)
        .header("X-Switchyard-Request", "1")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let value =
        serde_json::from_slice(&to_bytes(response.into_body(), 65_536).await.unwrap()).unwrap();
    (status, value)
}

#[tokio::test]
async fn public_preview_uses_planner_ratings_and_minutes() {
    let Ok(database) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL is unset; skipping public map preview test");
        return;
    };
    let pool = PgPool::connect(&database).await.unwrap();
    let app = hosted_app(
        pool,
        Coach::new("http://127.0.0.1:1", "test".into(), Duration::from_secs(1)),
        ORIGIN.into(),
    )
    .await
    .unwrap();
    let baseline = preview(&app, "inventory-api", json!({"skills": []})).await;
    assert_eq!(baseline.0, StatusCode::OK);
    let steps = baseline.1["steps"].as_array().unwrap();
    assert!(steps.iter().all(|step| step["done"] == false));
    assert_eq!(
        steps
            .iter()
            .map(|step| step["id"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [221, 377, 75, 430, 92, 14, 13]
    );
    let total: u64 = steps
        .iter()
        .map(|step| step["minutes"].as_u64().unwrap())
        .sum();
    assert_eq!(baseline.1["total_minutes"], total);
    let rated = preview(
        &app,
        "inventory-api",
        json!({"skills": [{"id": 92, "level": 1}]}),
    )
    .await;
    assert_eq!(rated.0, StatusCode::OK);
    assert_eq!(
        rated.1["steps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|step| step["id"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [221, 377, 75, 430, 14, 13]
    );
    let sql_minutes = steps.iter().find(|step| step["id"] == 92).unwrap()["minutes"]
        .as_u64()
        .unwrap();
    assert_eq!(rated.1["total_minutes"], total - sql_minutes);
    assert_eq!(
        preview(&app, "inventory-api", json!({"skills": []}))
            .await
            .1,
        baseline.1
    );
    assert_eq!(
        preview(&app, "missing", json!({"skills": []})).await.0,
        StatusCode::NOT_FOUND
    );
    for skills in [
        json!([{"id": 92, "level": 4}]),
        json!([{"id": 4000000000_u32, "level": 1}]),
        json!([{"id": 92, "level": 1}, {"id": 92, "level": 2}]),
    ] {
        assert_eq!(
            preview(&app, "inventory-api", json!({"skills": skills}))
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
    }
}
