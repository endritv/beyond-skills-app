use std::{env, time::Duration};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use serde_json::{Value, json};
use sqlx::postgres::{PgPool, PgPoolOptions};
use switchyard::{coach::Coach, hosted_app};
use tower::ServiceExt;
use uuid::Uuid;

const ORIGIN: &str = "http://127.0.0.1:3000";
const PASSWORD: &str = "test account password 2026";

async fn request(
    app: &Router,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, HeaderMap, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::ORIGIN, ORIGIN)
        .header("X-Switchyard-Request", "1")
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    let response = app
        .clone()
        .oneshot(
            request
                .body(body.map_or(Body::empty(), |body| Body::from(body.to_string())))
                .unwrap(),
        )
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, 256 * 1024).await.unwrap();
    let payload = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (parts.status, parts.headers, payload)
}

fn session_cookie(headers: &HeaderMap) -> String {
    let cookie = headers[header::SET_COOKIE].to_str().unwrap();
    assert!(cookie.to_ascii_lowercase().contains("httponly"));
    cookie.split(';').next().unwrap().to_owned()
}

async fn authenticate(app: &Router, command: &str, email: &str) -> String {
    let mut body = json!({"email": email, "password": PASSWORD});
    if command == "register" {
        body["name"] = json!("Test developer");
    }
    let (status, headers, response) = request(
        app,
        Method::POST,
        &format!("/api/auth/{command}"),
        None,
        Some(body),
    )
    .await;
    assert!(status.is_success(), "{status}: {response}");
    assert_eq!(response["user"]["email"], email);
    session_cookie(&headers)
}

fn profile(goal_id: &str) -> Value {
    json!({"goal_id": goal_id, "experience_years": 5, "skills": [], "added": [], "excluded": []})
}

async fn create_profile(app: &Router, cookie: &str) -> (String, Value) {
    let (status, _, snapshot) = request(
        app,
        Method::POST,
        "/api/profiles",
        Some(cookie),
        Some(profile("frontend-developer")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    (
        format!("/api/profiles/{}", snapshot["id"].as_str().unwrap()),
        snapshot,
    )
}

async fn map_count(app: &Router, goal_id: &str) -> i64 {
    let (status, _, maps) = request(app, Method::GET, "/api/maps", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let selected = maps["maps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|map| map["goal_id"] == goal_id)
        .unwrap();
    assert_eq!(selected.as_object().unwrap().len(), 2);
    selected["developer_count"].as_i64().unwrap()
}

#[tokio::test]
async fn hosted_accounts_own_their_profiles_and_public_counts_follow_distinct_accounts() {
    let Ok(database_url) = env::var("TEST_DATABASE_URL") else {
        eprintln!("Set TEST_DATABASE_URL to run the hosted PostgreSQL integration test.");
        return;
    };
    let administrator = PgPool::connect(&database_url).await.unwrap();
    let schema = format!("test_{}", Uuid::new_v4().simple());
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&administrator)
        .await
        .unwrap();
    let selected_schema = schema.clone();
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .after_connect(move |connection, _| {
            let selected_schema = selected_schema.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('search_path', $1, false)")
                    .bind(selected_schema)
                    .execute(connection)
                    .await?;
                Ok(())
            })
        })
        .connect(&database_url)
        .await
        .unwrap();
    let app = hosted_app(
        pool.clone(),
        Coach::new("127.0.0.1:1", "test".into(), Duration::from_millis(100)),
        ORIGIN.into(),
    )
    .await
    .unwrap();

    let document = app
        .clone()
        .oneshot(Request::get("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(document.status(), StatusCode::OK);
    let headers = document.headers();
    let policy = headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
    for directive in [
        "script-src 'self'",
        "style-src 'self' 'unsafe-inline'",
        "frame-ancestors 'none'",
        "form-action 'self'",
        "base-uri 'none'",
    ] {
        assert!(policy.contains(directive));
    }
    assert_eq!(headers[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");

    let (status, _, catalog) = request(&app, Method::GET, "/api/catalog", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, directory) = request(&app, Method::GET, "/api/maps", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let goals = catalog["goals"].as_array().unwrap();
    let maps = directory["maps"].as_array().unwrap();
    assert_eq!(goals.len(), maps.len());
    assert!(
        goals
            .iter()
            .zip(maps)
            .all(|(goal, map)| { goal["id"] == map["goal_id"] && map["developer_count"] == 0 })
    );
    assert_eq!(
        request(&app, Method::GET, "/api/profiles", None, None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let owner = authenticate(&app, "register", "owner@example.invalid").await;
    let foreign = authenticate(&app, "register", "other@example.invalid").await;
    let (path, initial) = create_profile(&app, &owner).await;
    let (second_path, second) = create_profile(&app, &owner).await;
    assert_eq!(map_count(&app, "frontend-developer").await, 1);
    let (foreign_path, _) = create_profile(&app, &foreign).await;
    assert_eq!(map_count(&app, "frontend-developer").await, 2);

    let second_device = authenticate(&app, "login", "owner@example.invalid").await;
    assert_ne!(owner, second_device);
    let (status, headers, saved) =
        request(&app, Method::GET, &path, Some(&second_device), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(saved, initial);
    let roster = request(&app, Method::GET, "/api/profiles", Some(&foreign), None)
        .await
        .2;
    assert_eq!(roster["profiles"].as_array().unwrap().len(), 1);
    assert_ne!(roster["profiles"][0]["id"], initial["id"]);

    let journal = format!("{path}/journal");
    let progress = format!("{path}/progress");
    let skill = &initial["next_id"];
    let mark_done = json!({"version": initial["version"], "skill_id": skill, "done": true});
    for (method, route, body) in [
        (Method::GET, path.clone(), None),
        (Method::GET, journal.clone(), None),
        (
            Method::PUT,
            path.clone(),
            Some(json!({"version": initial["version"], "profile": profile("inventory-api")})),
        ),
        (Method::PUT, progress.clone(), Some(mark_done.clone())),
        (Method::POST, format!("{path}/coach"), None),
    ] {
        let (status, _, error) = request(&app, method, &route, Some(&foreign), body).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert!(error["error"].is_string());
    }
    let invalid_mutation = Request::builder()
        .method(Method::PUT)
        .uri(&progress)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, &owner)
        .header(header::ORIGIN, "https://other.example.invalid")
        .body(Body::from(mark_done.to_string()))
        .unwrap();
    assert_eq!(
        app.clone()
            .oneshot(invalid_mutation)
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let (written, competing) = tokio::join!(
        request(
            &app,
            Method::PUT,
            &progress,
            Some(&owner),
            Some(mark_done.clone())
        ),
        request(
            &app,
            Method::PUT,
            &progress,
            Some(&second_device),
            Some(mark_done)
        ),
    );
    let (saved, rejected) = if written.0 == StatusCode::OK {
        (written, competing)
    } else {
        (competing, written)
    };
    assert_eq!(
        (saved.0, rejected.0),
        (StatusCode::OK, StatusCode::CONFLICT)
    );
    let (_, _, activity) = request(&app, Method::GET, &journal, Some(&owner), None).await;
    assert_eq!(activity["version"], saved.2["version"]);
    assert_eq!(activity["completed_ids"], json!([skill]));
    assert_eq!(activity["activity"].as_array().unwrap().len(), 1);
    assert_eq!(activity["activity"][0]["kind"], "completed");
    assert_eq!(activity["rank"]["practice_points"], 4);
    assert_eq!(activity["rank"]["peer_count"], 1);

    for (route, version) in [
        (&path, &saved.2["version"]),
        (&second_path, &second["version"]),
    ] {
        let (status, _, _) = request(
            &app,
            Method::PUT,
            route,
            Some(&owner),
            Some(json!({
                "version": version, "profile": profile("inventory-api")
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }
    assert_eq!(map_count(&app, "frontend-developer").await, 1);
    assert_eq!(map_count(&app, "inventory-api").await, 1);
    let (_, _, activity) = request(&app, Method::GET, &journal, Some(&owner), None).await;
    assert_eq!(activity["completed_ids"], json!([skill]));
    assert_eq!(activity["activity"][0]["kind"], "goal_changed");

    let (status, _, advice) = request(
        &app,
        Method::POST,
        &format!("{path}/coach"),
        Some(&owner),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(advice["source"], "fallback");
    let coach_path = format!("{path}/coach");
    for _ in 0..4 {
        assert_eq!(
            request(&app, Method::POST, &coach_path, Some(&second_device), None)
                .await
                .0,
            StatusCode::OK
        );
    }
    assert_eq!(
        request(&app, Method::POST, &coach_path, Some(&owner), None)
            .await
            .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        request(&app, Method::POST, &coach_path, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &app,
            Method::POST,
            &format!("{foreign_path}/coach"),
            Some(&foreign),
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&app, Method::GET, &journal, Some(&owner), None)
            .await
            .2,
        activity
    );

    assert!(
        request(
            &app,
            Method::POST,
            "/api/auth/logout",
            Some(&second_device),
            None
        )
        .await
        .0
        .is_success()
    );
    assert_eq!(
        request(&app, Method::GET, &path, Some(&second_device), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&app, Method::GET, &path, Some(&owner), None)
            .await
            .0,
        StatusCode::OK
    );
    drop(app);
    let reopened = hosted_app(
        pool.clone(),
        Coach::new("127.0.0.1:1", "test".into(), Duration::from_millis(100)),
        ORIGIN.into(),
    )
    .await
    .unwrap();
    assert_eq!(
        request(&reopened, Method::GET, &journal, Some(&owner), None)
            .await
            .2,
        activity
    );
    assert_eq!(
        request(&reopened, Method::GET, &path, Some(&second_device), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(map_count(&reopened, "inventory-api").await, 1);
    drop(reopened);
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&administrator)
        .await
        .unwrap();
}
