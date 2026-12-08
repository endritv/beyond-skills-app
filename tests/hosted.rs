use std::{env, time::Duration};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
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
    request_as(app, method, uri, cookie, None, body).await
}

async fn request_as(
    app: &Router,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    expected_account: Option<&str>,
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
    if let Some(account) = expected_account {
        request = request.header("X-Switchyard-Account", account);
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

#[tokio::test]
async fn account_settings_check_ownership_and_invalidate_resets_only_on_email_change() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let old_email = "original@example.invalid";
    let new_email = "updated@example.invalid";
    let occupied = "occupied@example.invalid";
    let owner = authenticate(&app, "register", old_email).await;
    let other = authenticate(&app, "register", occupied).await;
    let original = request(&app, Method::GET, "/api/auth/me", Some(&owner), None)
        .await
        .2;
    let owner_id = original["user"]["id"].as_str().unwrap();
    let owner_uuid = Uuid::parse_str(owner_id).unwrap();
    let patch = |cookie, body| request(&app, Method::PATCH, "/api/auth/me", cookie, Some(body));
    let payload = json!({"name":"Renamed learner","email":new_email});
    assert_eq!(
        patch(None, payload.clone()).await.0,
        StatusCode::UNAUTHORIZED
    );
    let forbidden = Request::builder()
        .uri("/api/auth/me")
        .method(Method::PATCH)
        .header(header::ORIGIN, "https://foreign.example")
        .header("X-Switchyard-Request", "1")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, &owner)
        .body(Body::from(payload.to_string()))
        .unwrap();
    assert_eq!(
        app.clone().oneshot(forbidden).await.unwrap().status(),
        StatusCode::FORBIDDEN
    );
    let stale = request_as(
        &app,
        Method::PATCH,
        "/api/auth/me",
        Some(&other),
        Some(owner_id),
        Some(payload.clone()),
    )
    .await;
    assert_eq!(stale.0, StatusCode::CONFLICT);
    assert_eq!(stale.2["code"], "account_changed");

    let invalid = patch(Some(&owner), json!({"name":" ", "email":"bad"})).await;
    assert_eq!(invalid.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(invalid.2["errors"]["name"][0].is_string());
    assert!(invalid.2["errors"]["email"][0].is_string());
    let missing = patch(Some(&owner), payload).await;
    assert_eq!(missing.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(missing.2["errors"]["current_password"][0].is_string());
    let wrong = patch(
        Some(&owner),
        json!({"name":"Renamed learner","email":new_email,"current_password":"wrong"}),
    )
    .await;
    assert_eq!(wrong.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(wrong.2["errors"]["current_password"][0].is_string());
    let occupied_result = patch(
        Some(&owner),
        json!({"name":"Wrong name","email":occupied,"current_password":PASSWORD}),
    )
    .await;
    assert_eq!(occupied_result.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(occupied_result.2["errors"]["email"][0].is_string());
    assert_eq!(
        request(&app, Method::GET, "/api/auth/me", Some(&owner), None)
            .await
            .2,
        original
    );

    let token = "a".repeat(64);
    store_reset(&pool, owner_uuid, &token).await;
    let renamed = patch(
        Some(&owner),
        json!({"name":"  Renamed learner  ","email":" ORIGINAL@EXAMPLE.INVALID "}),
    )
    .await;
    assert_eq!(renamed.0, StatusCode::OK);
    assert_eq!(
        renamed.2["user"],
        json!({"id":owner_id, "name":"Renamed learner","email":old_email})
    );
    assert!(has_reset(&pool, owner_uuid).await);
    let updated = patch(Some(&owner), json!({"name":"Renamed learner","email":" UPDATED@EXAMPLE.INVALID ","current_password":PASSWORD})).await;
    assert_eq!(updated.0, StatusCode::OK);
    assert_eq!(updated.2["user"]["email"], new_email);
    assert!(!updated.1.contains_key(header::SET_COOKIE));
    assert!(!has_reset(&pool, owner_uuid).await);
    assert_eq!(
        request(
            &app,
            Method::POST,
            "/api/auth/reset-password",
            None,
            Some(reset_form(&token))
        )
        .await
        .0,
        StatusCode::UNPROCESSABLE_ENTITY,
    );
    assert_eq!(
        request(&app, Method::GET, "/api/auth/me", Some(&owner), None)
            .await
            .2,
        updated.2
    );
    assert_eq!(
        request(&app, Method::GET, "/api/auth/me", Some(&other), None)
            .await
            .2["user"]["email"],
        occupied
    );
    let old_login = request(
        &app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email":old_email, "password":PASSWORD})),
    )
    .await;
    assert_eq!(old_login.0, StatusCode::UNAUTHORIZED);
    authenticate(&app, "login", new_email).await;
    drop(app);
    close_database(administrator, pool, &schema).await;
}

async fn store_reset(pool: &PgPool, id: Uuid, token: &str) {
    sqlx::query(
        "INSERT INTO auth_password_resets (account_id, digest, expires_at)
        VALUES ($1, $2, now() + interval '1 hour')",
    )
    .bind(id)
    .bind(Sha256::digest(token).to_vec())
    .execute(pool)
    .await
    .unwrap();
}

async fn has_reset(pool: &PgPool, id: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM auth_password_resets WHERE account_id = $1)")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn reset_form(token: &str) -> Value {
    json!({"token":token, "password":"replacement password", "password_confirmation":"replacement password"})
}

#[tokio::test]
async fn password_reset_and_email_change_cannot_both_commit() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let before_email = "before@example.invalid";
    let after_email = "after@example.invalid";
    let owner = authenticate(&app, "register", before_email).await;
    let id = sqlx::query_scalar("SELECT id FROM accounts WHERE email = $1")
        .bind(before_email)
        .fetch_one(&pool)
        .await
        .unwrap();
    let token = "b".repeat(64);
    store_reset(&pool, id, &token).await;
    let (change, reset) = tokio::join!(
        request(
            &app,
            Method::PATCH,
            "/api/auth/me",
            Some(&owner),
            Some(json!({
                "name": "Edited account", "email": after_email, "current_password": PASSWORD
            }))
        ),
        request(
            &app,
            Method::POST,
            "/api/auth/reset-password",
            None,
            Some(reset_form(&token))
        )
    );
    let persisted: String = sqlx::query_scalar("SELECT email FROM accounts WHERE id = $1")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    if change.0 == StatusCode::OK {
        assert_eq!(reset.0, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(persisted, after_email);
    } else {
        assert!(matches!(
            change.0,
            StatusCode::UNAUTHORIZED | StatusCode::UNPROCESSABLE_ENTITY
        ));
        assert_eq!(reset.0, StatusCode::OK);
        assert_eq!(persisted, before_email);
    }
    assert!(!has_reset(&pool, id).await);
    drop(app);
    close_database(administrator, pool, &schema).await;
}

#[tokio::test]
async fn switching_accounts_rotates_only_the_current_session_and_rejects_stale_writes() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let mut accounts = Vec::new();
    for (email, name) in [
        ("ari@example.invalid", "Ari"),
        ("beck@example.invalid", "Beck"),
    ] {
        let (status, headers, response) = request(
            &app,
            Method::POST,
            "/api/auth/register",
            None,
            Some(json!({"name": name, "email": email, "password": PASSWORD, "password_confirmation": PASSWORD})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(response["user"]["name"], name);
        accounts.push((
            session_cookie(&headers),
            response["user"]["id"].as_str().unwrap().to_owned(),
        ));
    }
    let (ari_cookie, ari_id) = &accounts[0];
    let (beck_device, beck_id) = &accounts[1];
    let ari_device = authenticate(&app, "login", "ari@example.invalid").await;
    let (ari_route, ari_profile) = create_profile(&app, ari_cookie).await;
    assert_eq!(ari_profile["profile"]["name"], "Ari");
    let (beck_route, beck_profile) = create_profile(&app, beck_device).await;
    assert_eq!(beck_profile["profile"]["name"], "Beck");
    sqlx::query("UPDATE profiles SET profile = profile - 'name' WHERE id = $1")
        .bind(Uuid::parse_str(beck_profile["id"].as_str().unwrap()).unwrap())
        .execute(&pool)
        .await
        .unwrap();

    let (status, headers, _) = request(
        &app,
        Method::POST,
        "/api/auth/login",
        Some(ari_cookie),
        Some(json!({"email": "beck@example.invalid", "password": "Incorrect test password"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!headers.contains_key(header::SET_COOKIE));
    let (_, _, me) = request(&app, Method::GET, "/api/auth/me", Some(ari_cookie), None).await;
    assert_eq!(me["user"]["name"], "Ari");
    assert_eq!(
        request(&app, Method::GET, &ari_route, Some(ari_cookie), None)
            .await
            .0,
        StatusCode::OK
    );

    let (status, headers, switched) = request(
        &app,
        Method::POST,
        "/api/auth/login",
        Some(ari_cookie),
        Some(json!({"email": "beck@example.invalid", "password": PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(switched["user"]["name"], "Beck");
    assert_eq!(switched["user"]["id"], *beck_id);
    let switched_cookie = session_cookie(&headers);
    assert!(switched_cookie != *ari_cookie);
    assert_eq!(
        request(&app, Method::GET, "/api/auth/me", Some(ari_cookie), None)
            .await
            .2,
        json!({"user": null})
    );
    assert_eq!(
        request(&app, Method::GET, &ari_route, Some(&ari_device), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&app, Method::GET, &beck_route, Some(beck_device), None)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        request(&app, Method::GET, &ari_route, Some(&switched_cookie), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );

    let (_, _, roster) = request(
        &app,
        Method::GET,
        "/api/profiles",
        Some(&switched_cookie),
        None,
    )
    .await;
    assert_eq!(
        roster["profiles"],
        json!([{
            "id": beck_profile["id"], "name": "Beck", "goal_id": "frontend-developer"
        }])
    );
    let (_, _, legacy) =
        request(&app, Method::GET, &beck_route, Some(&switched_cookie), None).await;
    assert_eq!(legacy["profile"]["name"], "Beck");
    for uri in ["/api/profiles", "/api/learning/credentials", STANDING] {
        let (status, _, rejected) = request_as(
            &app,
            Method::GET,
            uri,
            Some(&switched_cookie),
            Some(ari_id),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(rejected["code"], "account_changed");
    }

    let portfolio = "/api/learning/credentials";
    let credential = json!({"name": "Example Award", "issuer": "Example Academy", "url": "https://certs.example.invalid/award"});
    let prior_credentials = request(&app, Method::GET, portfolio, Some(&switched_cookie), None)
        .await
        .2;
    for (method, uri, data) in [
        (
            Method::POST,
            "/api/profiles",
            Some(profile("frontend-developer")),
        ),
        (Method::POST, portfolio, Some(credential.clone())),
        (Method::PUT, STANDING, Some(json!({"participating": true}))),
        (Method::POST, "/api/auth/logout", None),
    ] {
        let (status, headers, rejected) = request_as(
            &app,
            method,
            uri,
            Some(&switched_cookie),
            Some(ari_id),
            data,
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(rejected["code"], "account_changed");
        assert!(!headers.contains_key(header::SET_COOKIE));
    }
    for cookie in [None, Some(ari_cookie.as_str())] {
        assert_eq!(
            request_as(
                &app,
                Method::POST,
                "/api/profiles",
                cookie,
                Some(ari_id),
                Some(profile("frontend-developer"))
            )
            .await
            .2["code"],
            "account_changed"
        );
    }
    assert_eq!(
        request(&app, Method::GET, portfolio, Some(&switched_cookie), None)
            .await
            .2,
        prior_credentials
    );
    assert_eq!(
        request(
            &app,
            Method::GET,
            "/api/profiles",
            Some(&switched_cookie),
            None
        )
        .await
        .2,
        roster
    );
    assert_eq!(
        request(&app, Method::GET, STANDING, Some(&switched_cookie), None)
            .await
            .2["participating"],
        false
    );
    assert_eq!(
        request_as(
            &app,
            Method::POST,
            portfolio,
            Some(&switched_cookie),
            Some(beck_id),
            Some(credential)
        )
        .await
        .0,
        StatusCode::CREATED
    );

    let explicit = json!({"version": legacy["version"], "profile": {"name":"Beck's route", "goal_id":"frontend-developer", "experience_years":5, "skills":[], "added":[], "excluded":[]}});
    let (status, _, updated) = request_as(
        &app,
        Method::PUT,
        &beck_route,
        Some(&switched_cookie),
        Some(beck_id),
        Some(explicit),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["profile"]["name"], "Beck's route");
    let (_, _, me) = request(
        &app,
        Method::GET,
        "/api/auth/me",
        Some(&switched_cookie),
        None,
    )
    .await;
    assert_eq!(me["user"]["name"], "Beck");
    let (status, headers, signed_out) = request_as(
        &app,
        Method::POST,
        "/api/auth/logout",
        Some(&switched_cookie),
        Some(beck_id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers.contains_key(header::SET_COOKIE));
    assert_eq!(signed_out, json!({"user": null}));
    assert_eq!(
        request(&app, Method::GET, &beck_route, Some(beck_device), None)
            .await
            .0,
        StatusCode::OK
    );

    drop(app);
    close_database(administrator, pool, &schema).await;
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
        body["password_confirmation"] = json!(PASSWORD);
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
    save_profile(app, cookie, profile("frontend-developer")).await
}

async fn save_profile(app: &Router, cookie: &str, input: Value) -> (String, Value) {
    let (status, _, snapshot) = request(
        app,
        Method::POST,
        "/api/profiles",
        Some(cookie),
        Some(input),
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

async fn isolated_database() -> Option<(PgPool, PgPool, String)> {
    let Ok(database_url) = env::var("TEST_DATABASE_URL") else {
        eprintln!("Set TEST_DATABASE_URL to run the hosted PostgreSQL integration test.");
        return None;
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
    Some((administrator, pool, schema))
}

async fn close_database(administrator: PgPool, pool: PgPool, schema: &str) {
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&administrator)
        .await
        .unwrap();
}

async fn router(pool: &PgPool) -> Router {
    hosted_app(
        pool.clone(),
        Coach::new("127.0.0.1:1", "test".into(), Duration::from_millis(100)),
        ORIGIN.into(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn hosted_accounts_own_their_profiles_and_public_counts_follow_distinct_accounts() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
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
    close_database(administrator, pool, &schema).await;
}

const STANDING: &str = "/api/maps/frontend-developer/standing";
const CHARACTER: &str = "/api/character";

async fn expire_character_cooldown(pool: &PgPool, email: &str) {
    sqlx::query("UPDATE accounts SET character_changed_at = clock_timestamp() - interval '48 hours' WHERE email = $1")
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn character_changes_require_a_forty_eight_hour_cooldown() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let owner_email = "cooldown@example.invalid";
    let other_email = "legacy-character@example.invalid";
    let owner = authenticate(&app, "register", owner_email).await;
    let other = authenticate(&app, "register", other_email).await;
    let initial = request(&app, Method::GET, CHARACTER, Some(&owner), None)
        .await
        .2;
    assert_eq!(initial.get("change_available_at"), Some(&Value::Null));
    let selection = |character_id| Some(json!({"character_id":character_id}));
    let (status, _, first) = request(
        &app,
        Method::PUT,
        CHARACTER,
        Some(&owner),
        selection("cartographer-male"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let deadline = first["change_available_at"].as_str().unwrap();
    assert!(deadline.ends_with('Z'));
    let exact_wait: bool = sqlx::query_scalar(
        "SELECT $1::TEXT::TIMESTAMPTZ = character_changed_at + interval '48 hours' FROM accounts WHERE email = $2",
    ).bind(deadline).bind(owner_email).fetch_one(&pool).await.unwrap();
    assert!(exact_wait);
    let (status, _, rejected) = request(
        &app,
        Method::PUT,
        CHARACTER,
        Some(&owner),
        selection("archivist-female"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(rejected["change_available_at"], deadline);
    let (status, _, retry) = request(
        &app,
        Method::PUT,
        CHARACTER,
        Some(&owner),
        selection("cartographer-male"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(retry, first);

    sqlx::query("UPDATE accounts SET character_id = 'signal-keeper-male' WHERE email = $1")
        .bind(other_email)
        .execute(&pool)
        .await
        .unwrap();
    let legacy = request(&app, Method::GET, CHARACTER, Some(&other), None)
        .await
        .2;
    assert_eq!(legacy["selected_id"], "signal-keeper-male");
    assert_eq!(legacy.get("change_available_at"), Some(&Value::Null));
    let (status, _, unchanged) = request(
        &app,
        Method::PUT,
        CHARACTER,
        Some(&other),
        selection("signal-keeper-male"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unchanged, legacy);
    let (status, _, changed) = request(
        &app,
        Method::PUT,
        CHARACTER,
        Some(&other),
        selection("mechanist-female"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["selected_id"], "mechanist-female");
    assert!(changed["change_available_at"].is_string());
    assert_eq!(
        request(&app, Method::GET, CHARACTER, Some(&owner), None)
            .await
            .2,
        first
    );

    sqlx::query("UPDATE accounts SET character_changed_at = clock_timestamp() - interval '47 hours 59 minutes' WHERE email = $1")
        .bind(owner_email).execute(&pool).await.unwrap();
    assert_eq!(
        request(
            &app,
            Method::PUT,
            CHARACTER,
            Some(&owner),
            selection("archivist-female")
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    expire_character_cooldown(&pool, owner_email).await;
    let (left, right) = tokio::join!(
        request(
            &app,
            Method::PUT,
            CHARACTER,
            Some(&owner),
            selection("archivist-female")
        ),
        request(
            &app,
            Method::PUT,
            CHARACTER,
            Some(&owner),
            selection("signal-keeper-female")
        ),
    );
    let (success, loser) = if left.0 == StatusCode::OK {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!((success.0, loser.0), (StatusCode::OK, StatusCode::CONFLICT));
    assert_eq!(
        success.2["change_available_at"],
        loser.2["change_available_at"]
    );
    assert_eq!(
        request(&app, Method::GET, CHARACTER, Some(&owner), None)
            .await
            .2,
        success.2
    );
    assert_eq!(
        request(&app, Method::GET, CHARACTER, Some(&other), None)
            .await
            .2,
        changed
    );
    drop(app);
    close_database(administrator, pool, &schema).await;
}

#[tokio::test]
async fn hosted_journal_preserves_account_passes_across_destinations() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let owner = authenticate(&app, "register", "journal-owner@example.invalid").await;
    let other = authenticate(&app, "register", "journal-other@example.invalid").await;
    let (path, initial) = save_profile(&app, &owner, profile("inventory-api")).await;
    let (other_path, _) = save_profile(&app, &other, profile("inventory-api")).await;
    let journal = format!("{path}/journal");
    assert_eq!(
        request(&app, Method::GET, &journal, Some(&owner), None)
            .await
            .2["passed_checks"],
        json!([])
    );

    for (cookie, skill_id, choice, correct) in [
        (&owner, 430, 1, false),
        (&owner, 430, 0, true),
        (&owner, 14, 1, true),
        (&owner, 21, 1, true),
        (&owner, 26, 1, false),
        (&other, 26, 0, true),
    ] {
        let (status, _, grade) = request(
            &app,
            Method::POST,
            &format!("/api/learning/skills/{skill_id}/attempt"),
            Some(cookie),
            Some(json!({"choice":choice})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(grade["correct"], correct);
    }

    sqlx::query("UPDATE learning_evidence SET passed_at = CASE WHEN skill_id = 21 THEN TIMESTAMPTZ '2026-12-07 10:30:00.123456+00' ELSE TIMESTAMPTZ '2026-12-07 17:00:00.654321+00' END WHERE account_id = (SELECT id FROM accounts WHERE email = 'journal-owner@example.invalid') AND passed_at IS NOT NULL").execute(&pool).await.unwrap();
    let expected = json!([
        {"skill_id":14,"attempts":1,"passed_at":"2026-12-07T17:00:00.654321Z"},
        {"skill_id":430,"attempts":2,"passed_at":"2026-12-07T17:00:00.654321Z"},
        {"skill_id":21,"attempts":1,"passed_at":"2026-12-07T10:30:00.123456Z"}
    ]);
    let (status, _, before) = request(&app, Method::GET, &journal, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(before["passed_checks"], expected);
    assert_eq!(before["version"], initial["version"]);
    assert_eq!(before["completed_ids"], json!([]));

    assert_eq!(
        request(&app, Method::GET, &journal, Some(&other), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let other_journal = request(
        &app,
        Method::GET,
        &format!("{other_path}/journal"),
        Some(&other),
        None,
    )
    .await
    .2;
    assert_eq!(other_journal["passed_checks"].as_array().unwrap().len(), 1);
    assert_eq!(other_journal["passed_checks"][0]["skill_id"], 26);

    let (status, _, updated) = request(
        &app,
        Method::PUT,
        &path,
        Some(&owner),
        Some(json!({"version":initial["version"], "profile":profile("go-service")})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert!(
        updated["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|step| step["id"] != 430)
    );
    let reopened = authenticate(&app, "login", "journal-owner@example.invalid").await;
    let (_, _, after) = request(&app, Method::GET, &journal, Some(&reopened), None).await;
    assert_eq!(after["passed_checks"], expected);
    assert_eq!(after["version"], updated["version"]);

    drop(app);
    close_database(administrator, pool, &schema).await;
}

#[tokio::test]
async fn missed_coaching_uses_the_owned_station_and_persisted_unpassed_check() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let owner = authenticate(&app, "register", "coach-owner@example.invalid").await;
    let other = authenticate(&app, "register", "coach-other@example.invalid").await;
    let (path, initial) = save_profile(&app, &owner, profile("inventory-api")).await;
    let (other_path, _) = save_profile(&app, &other, profile("inventory-api")).await;
    assert_ne!(initial["next_id"], 430);
    let coach = format!("{path}/coach");
    let missed = format!("{coach}?skill_id=430");
    let learning = "/api/learning/skills/430";
    let attempt = format!("{learning}/attempt");

    for (url, expected) in [
        (missed.clone(), StatusCode::CONFLICT),
        (format!("{coach}?skill_id=0"), StatusCode::BAD_REQUEST),
        (
            format!("{coach}?skill_id=430&skill_id=430"),
            StatusCode::BAD_REQUEST,
        ),
        (format!("{coach}?skill_id=21"), StatusCode::NOT_FOUND),
    ] {
        let (status, _, error) = request(&app, Method::POST, &url, Some(&owner), None).await;
        assert_eq!(status, expected);
        assert!(error["error"].is_string());
    }
    let (status, _, legacy) = request(&app, Method::POST, &coach, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(legacy["exercise"], initial["steps"][0]["exercise"]);

    let (status, _, grade) = request(
        &app,
        Method::POST,
        &attempt,
        Some(&owner),
        Some(json!({"choice":1})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(grade["correct"], false);
    assert_eq!(
        request(&app, Method::POST, &missed, Some(&other), None)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        request(
            &app,
            Method::POST,
            &format!("{other_path}/coach?skill_id=430"),
            Some(&other),
            None
        )
        .await
        .0,
        StatusCode::CONFLICT
    );

    sqlx::query("UPDATE learning_evidence SET last_wrong_choice_key = NULL WHERE skill_id = 430")
        .execute(&pool)
        .await
        .unwrap();
    let (status, _, practice) = request(&app, Method::POST, &missed, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(practice["source"], "fallback");
    for term in ["FastAPI", "valid JSON request", "quantity -1"] {
        assert!(practice["exercise"].as_str().unwrap().contains(term));
    }
    assert!(practice["check"].as_str().unwrap().contains("HTTP 422"));
    assert_eq!(
        request(&app, Method::GET, &path, Some(&owner), None)
            .await
            .2,
        initial
    );
    assert_eq!(
        request(&app, Method::GET, learning, Some(&owner), None)
            .await
            .2["evidence"],
        grade["evidence"]
    );

    let (status, _, grade) = request(
        &app,
        Method::POST,
        &attempt,
        Some(&owner),
        Some(json!({"choice":0})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(grade["correct"], true);
    assert_eq!(
        request(&app, Method::POST, &missed, Some(&owner), None)
            .await
            .0,
        StatusCode::CONFLICT
    );

    let without_practice: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM learning_lessons l LEFT JOIN learning_check_practice p USING (skill_id) WHERE l.question_prompt IS NOT NULL AND p.skill_id IS NULL").fetch_one(&pool).await.unwrap();
    assert_eq!(
        without_practice, 0,
        "every published knowledge check has a curated exercise"
    );

    drop(app);
    close_database(administrator, pool, &schema).await;
}

#[tokio::test]
async fn missed_coach_uses_latest_choice_per_account_and_ignores_changed_questions() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let published_choices: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT count(*), count(p.skill_id), count(DISTINCT p.exercise), count(DISTINCT p.success_check)
         FROM learning_lessons l
         CROSS JOIN LATERAL unnest(l.choices) WITH ORDINALITY AS answer(choice_text, position)
         LEFT JOIN learning_choice_practice p
           ON p.skill_id = l.skill_id AND p.choice_index = answer.position - 1
           AND p.question_prompt = l.question_prompt AND p.choice_text = answer.choice_text
         WHERE l.question_prompt IS NOT NULL AND answer.position - 1 <> l.correct_choice",
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(published_choices, (48, 48, 48, 48));
    let first = authenticate(&app, "register", "first-misconception@example.invalid").await;
    let other = authenticate(&app, "register", "other-misconception@example.invalid").await;
    let (path, initial) = save_profile(&app, &first, profile("inventory-api")).await;
    let (other_path, _) = save_profile(&app, &other, profile("inventory-api")).await;
    let lesson = "/api/learning/skills/221";
    let attempt = format!("{lesson}/attempt");
    let coach = format!("{path}/coach?skill_id=221");
    let other_coach = format!("{other_path}/coach?skill_id=221");

    for (account, choice) in [(&first, 0), (&other, 0), (&first, 1)] {
        let (status, _, grade) = request(
            &app,
            Method::POST,
            &attempt,
            Some(account),
            Some(json!({"choice": choice})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(grade["correct"], false);
        assert!(grade.get("last_wrong_choice_key").is_none());
    }

    let (status, _, content_type) = request(&app, Method::POST, &coach, Some(&first), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type["source"], "fallback");
    assert!(
        content_type["exercise"]
            .as_str()
            .unwrap()
            .contains("Content-Type")
    );
    assert!(
        content_type["check"]
            .as_str()
            .unwrap()
            .contains("application/json")
    );
    let (status, _, request_method) =
        request(&app, Method::POST, &other_coach, Some(&other), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(request_method["source"], "fallback");
    assert!(
        request_method["exercise"]
            .as_str()
            .unwrap()
            .contains("GET request method")
    );
    assert!(
        request_method["check"]
            .as_str()
            .unwrap()
            .contains("Both requests use GET")
    );
    assert_ne!(request_method["check"], content_type["check"]);
    assert_eq!(
        request(&app, Method::GET, &path, Some(&first), None)
            .await
            .2,
        initial
    );
    let evidence = request(&app, Method::GET, lesson, Some(&first), None)
        .await
        .2;
    assert_eq!(
        evidence["evidence"],
        json!({"attempts": 2, "passed": false})
    );

    let model = Router::new().route(
        "/api/generate",
        axum::routing::post(|axum::Json(body): axum::Json<Value>| async move {
            let prompt = body["prompt"].as_str().unwrap();
            for private in [
                "Which part of the response",
                "The response status code",
                "example.invalid",
            ] {
                assert!(!prompt.contains(private));
            }
            let (_, context) = prompt.split_once("\nLearner and step context: ").unwrap();
            let context: Value = serde_json::from_str(context).unwrap();
            let practice = &context["check_practice"];
            axum::Json(json!({"response": json!({
                "exercise": practice["topic"],
                "check": practice["reference_success_check"],
            }).to_string()}))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let model_server = tokio::spawn(async move { axum::serve(listener, model).await.unwrap() });
    let modeled_app = hosted_app(
        pool.clone(),
        Coach::new(&address, "test".into(), Duration::from_secs(2)),
        ORIGIN.into(),
    )
    .await
    .unwrap();
    for (account, url, topic, built_in) in [
        (
            &first,
            &coach,
            "Content-Type and response status",
            &content_type,
        ),
        (
            &other,
            &other_coach,
            "Request method and response outcome",
            &request_method,
        ),
    ] {
        let (status, _, advice) =
            request(&modeled_app, Method::POST, url, Some(account), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            advice,
            json!({"source":"model", "exercise":topic, "check":built_in["check"]})
        );
    }
    model_server.abort();
    drop(modeled_app);

    for (account, choice, correct) in [(&other, 2, true), (&other, 0, false)] {
        let (status, _, grade) = request(
            &app,
            Method::POST,
            &attempt,
            Some(account),
            Some(json!({"choice": choice})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(grade["correct"], correct);
        assert_eq!(grade["evidence"]["passed"], true);
    }
    assert_eq!(
        request(&app, Method::POST, &other_coach, Some(&other), None)
            .await
            .0,
        StatusCode::CONFLICT
    );

    sqlx::query("UPDATE learning_lessons SET question_prompt = question_prompt || ' Updated.' WHERE skill_id = 221")
        .execute(&pool).await.unwrap();
    let (status, _, fallback) = request(&app, Method::POST, &coach, Some(&first), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        fallback["exercise"]
            .as_str()
            .unwrap()
            .contains("known SKU and then a missing SKU")
    );
    assert_ne!(fallback["exercise"], content_type["exercise"]);

    drop(app);
    close_database(administrator, pool, &schema).await;
}

#[tokio::test]
async fn character_rank_tracks_exact_boundaries_in_both_directions_and_after_undo() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let owner = authenticate(&app, "register", "veteran@example.invalid").await;
    let (route, initial) = create_profile(&app, &owner).await;
    let steps = initial["steps"].as_array().unwrap();
    let catalog = request(&app, Method::GET, "/api/catalog", None, None)
        .await
        .2;
    let known_ids: Vec<_> = catalog["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skill| &skill["id"])
        .filter(|id| steps.iter().all(|step| &step["id"] != *id))
        .take(26)
        .collect();
    let with_skill_points = |points: usize| {
        let mut input = profile("frontend-developer");
        input["skills"] = json!(
            known_ids
                .iter()
                .take(points.div_ceil(3))
                .enumerate()
                .map(|(index, id)| json!({"id": id, "level": (points - index * 3).min(3)}))
                .collect::<Vec<_>>()
        );
        input
    };

    let (status, _, mut current) = request(
        &app,
        Method::PUT,
        &route,
        Some(&owner),
        Some(json!({
            "version": initial["version"], "profile": with_skill_points(26)
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let skill = &initial["next_id"];
    let progress = format!("{route}/progress");
    for (done, points, tier, veteran) in [(true, 30, "Epic", true), (false, 26, "Rare", false)] {
        let (status, _, snapshot) = request(
            &app,
            Method::PUT,
            &progress,
            Some(&owner),
            Some(json!({
                "version": current["version"], "skill_id": skill, "done": done
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let rank = &request(&app, Method::GET, CHARACTER, Some(&owner), None)
            .await
            .2["rank"];
        assert_eq!(rank["points"], points);
        assert_eq!(rank["tier"], tier);
        assert_eq!(rank["veteran_uniform"], veteran);
        current = snapshot;
    }

    let boundaries = [
        (0, "Common", Some("Uncommon"), Some(6), false),
        (1, "Common", Some("Uncommon"), Some(6), false),
        (5, "Common", Some("Uncommon"), Some(6), false),
        (6, "Uncommon", Some("Rare"), Some(15), false),
        (7, "Uncommon", Some("Rare"), Some(15), false),
        (14, "Uncommon", Some("Rare"), Some(15), false),
        (15, "Rare", Some("Epic"), Some(30), false),
        (16, "Rare", Some("Epic"), Some(30), false),
        (29, "Rare", Some("Epic"), Some(30), false),
        (30, "Epic", Some("Legendary"), Some(50), true),
        (31, "Epic", Some("Legendary"), Some(50), true),
        (49, "Epic", Some("Legendary"), Some(50), true),
        (50, "Legendary", Some("Mythic"), Some(75), true),
        (51, "Legendary", Some("Mythic"), Some(75), true),
        (74, "Legendary", Some("Mythic"), Some(75), true),
        (75, "Mythic", None, None, true),
        (76, "Mythic", None, None, true),
    ];
    for (points, tier, next_tier, next_at, veteran) in boundaries
        .into_iter()
        .chain(boundaries.into_iter().rev().skip(1))
    {
        let (status, _, snapshot) = request(
            &app,
            Method::PUT,
            &route,
            Some(&owner),
            Some(json!({
                "version": current["version"], "profile": with_skill_points(points)
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let rank = &request(&app, Method::GET, CHARACTER, Some(&owner), None)
            .await
            .2["rank"];
        assert_eq!(
            rank,
            &json!({"tier":tier, "points":points, "next_tier":next_tier, "next_at":next_at, "veteran_uniform":veteran})
        );
        current = snapshot;
    }

    drop(app);
    close_database(administrator, pool, &schema).await;
}

#[tokio::test]
async fn hosted_character_selection_is_private_and_reflects_the_best_route() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    assert_eq!(
        request(&app, Method::GET, CHARACTER, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &app,
            Method::PUT,
            CHARACTER,
            None,
            Some(json!({"character_id":"archivist-male"}))
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let owner = authenticate(&app, "register", "character@example.invalid").await;
    let other = authenticate(&app, "register", "other-character@example.invalid").await;

    let (status, headers, unselected) =
        request(&app, Method::GET, CHARACTER, Some(&owner), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(unselected["selected_id"].is_null());
    let common = json!({"tier":"Common", "points":0, "next_tier":"Uncommon", "next_at":6, "veteran_uniform":false});
    assert_eq!(unselected["rank"], common);
    assert_eq!(
        unselected["progress"],
        json!({"saved_routes":0,"practiced_skills":0})
    );
    let mut expected = Vec::new();
    for (slug, archetype) in [
        ("cartographer", "Stack Tracer"),
        ("mechanist", "Bug Wrangler"),
        ("signal-keeper", "Pager Tamer"),
        ("archivist", "Git Archaeologist"),
    ] {
        for variant in ["Male", "Female"] {
            let id = format!("{slug}-{}", variant.to_ascii_lowercase());
            expected.push(json!({"id": id, "archetype": archetype, "variant": variant, "portrait": format!("/characters/{id}.webp"), "veteran_portrait":format!("/characters/{id}-veteran.webp")}));
        }
    }
    assert_eq!(unselected["choices"], json!(expected));

    let mut chosen = unselected.clone();
    for choice in &expected {
        if !chosen["selected_id"].is_null() {
            expire_character_cooldown(&pool, "character@example.invalid").await;
        }
        let selection = json!({"character_id": choice["id"]});
        let (status, _, saved) =
            request(&app, Method::PUT, CHARACTER, Some(&owner), Some(selection)).await;
        assert_eq!(status, StatusCode::OK);
        chosen["selected_id"] = choice["id"].clone();
        chosen["change_available_at"] = saved["change_available_at"].clone();
        assert_eq!(saved, chosen);
        assert_eq!(
            request(&app, Method::GET, CHARACTER, Some(&owner), None)
                .await
                .2,
            chosen
        );
    }
    let (_, _, other_identity) =
        request(&app, Method::GET, "/api/auth/me", Some(&other), None).await;
    for invalid in [
        json!({"character_id":"pilot"}),
        json!({"character_id":"archivist-male", "account_id": other_identity["user"]["id"]}),
    ] {
        assert_eq!(
            request(&app, Method::PUT, CHARACTER, Some(&owner), Some(invalid))
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
    }
    assert_eq!(
        request(&app, Method::GET, CHARACTER, Some(&owner), None)
            .await
            .2,
        chosen
    );

    let (_, _, me) = request(&app, Method::GET, "/api/auth/me", Some(&owner), None).await;
    let expected_owner = me["user"]["id"].as_str().unwrap();
    for (method, body) in [
        (Method::GET, None),
        (Method::PUT, Some(json!({"character_id":"archivist-male"}))),
    ] {
        let (status, _, error) = request_as(
            &app,
            method,
            CHARACTER,
            Some(&other),
            Some(expected_owner),
            body,
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(error["code"], "account_changed");
    }
    assert_eq!(
        request(&app, Method::GET, CHARACTER, Some(&other), None)
            .await
            .2,
        unselected
    );
    let (foreign_route, foreign_snapshot) =
        save_profile(&app, &other, scored_profile(&[3, 3, 3])).await;
    assert_eq!(request(&app, Method::PUT, &format!("{foreign_route}/progress"), Some(&other), Some(json!({
        "version": foreign_snapshot["version"], "skill_id": foreign_snapshot["next_id"], "done": true
    }))).await.0, StatusCode::OK);
    let (_, _, still_chosen) = request(&app, Method::GET, CHARACTER, Some(&owner), None).await;
    assert_eq!(still_chosen, chosen);

    let (route, snapshot) = save_profile(&app, &owner, scored_profile(&[2])).await;
    let mut lower = scored_profile(&[1]);
    lower["goal_id"] = json!("inventory-api");
    lower["added"] = json!([snapshot["next_id"]]);
    let (lower_route, mut lower_snapshot) = save_profile(&app, &owner, lower).await;
    assert_eq!(
        request(&app, Method::GET, CHARACTER, Some(&owner), None)
            .await
            .2["rank"]["points"],
        2
    );
    let progress =
        json!({"version": snapshot["version"], "skill_id": snapshot["next_id"], "done": true});
    assert_eq!(
        request(
            &app,
            Method::PUT,
            &format!("{route}/progress"),
            Some(&owner),
            Some(progress)
        )
        .await
        .0,
        StatusCode::OK
    );
    let promoted = json!({"tier":"Uncommon", "points":6, "next_tier":"Rare", "next_at":15, "veteran_uniform":false});
    let (_, _, current) = request(&app, Method::GET, CHARACTER, Some(&owner), None).await;
    assert_eq!(current["rank"], promoted);
    assert_eq!(
        current["progress"],
        json!({"saved_routes":2,"practiced_skills":1})
    );
    let lower_skill = snapshot["next_id"].clone();
    for done in [true, false] {
        let change =
            json!({"version":lower_snapshot["version"], "skill_id":lower_skill, "done":done});
        let (status, _, saved) = request(
            &app,
            Method::PUT,
            &format!("{lower_route}/progress"),
            Some(&owner),
            Some(change),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        lower_snapshot = saved;
        assert_eq!(
            request(&app, Method::GET, CHARACTER, Some(&owner), None)
                .await
                .2,
            current
        );
    }

    let second_device = authenticate(&app, "login", "character@example.invalid").await;
    assert_eq!(
        request(&app, Method::GET, CHARACTER, Some(&second_device), None)
            .await
            .2,
        current
    );
    expire_character_cooldown(&pool, "character@example.invalid").await;
    let (status, _, changed) = request_as(
        &app,
        Method::PUT,
        CHARACTER,
        Some(&second_device),
        Some(expected_owner),
        Some(json!({"character_id":"archivist-male"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(changed["selected_id"], "archivist-male");
    assert_eq!(changed["rank"], promoted);
    let (status, _, retried) = request_as(
        &app,
        Method::PUT,
        CHARACTER,
        Some(&second_device),
        Some(expected_owner),
        Some(json!({"character_id":"archivist-male"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(retried, changed);
    assert_eq!(
        request(&app, Method::GET, CHARACTER, Some(&owner), None)
            .await
            .2,
        changed
    );

    drop(app);
    let reopened = router(&pool).await;
    assert_eq!(
        request(&reopened, Method::GET, CHARACTER, Some(&owner), None)
            .await
            .2,
        changed
    );
    drop(reopened);
    close_database(administrator, pool, &schema).await;
}

async fn participate(app: &Router, cookie: &str, participating: bool) -> (StatusCode, Value) {
    let (status, _, body) = request(
        app,
        Method::PUT,
        STANDING,
        Some(cookie),
        Some(json!({"participating": participating})),
    )
    .await;
    (status, body)
}

fn scored_profile(levels: &[u8]) -> Value {
    let mut input = profile("frontend-developer");
    input["skills"] = json!(
        [75, 92, 14]
            .into_iter()
            .zip(levels)
            .map(|(id, level)| json!({"id": id, "level": level}))
            .collect::<Vec<_>>()
    );
    input
}

#[tokio::test]
async fn hosted_map_standings_are_opt_in_and_compare_distinct_accounts() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    assert_eq!(
        request(&app, Method::GET, STANDING, None, None).await.0,
        StatusCode::UNAUTHORIZED
    );
    let learner = authenticate(&app, "register", "learner@example.invalid").await;
    assert_eq!(
        request(&app, Method::GET, STANDING, Some(&learner), None)
            .await
            .2,
        json!({
            "participating": false, "peer_count": 0, "ahead_percent": null, "points": null
        })
    );
    assert_eq!(
        participate(&app, &learner, true).await.0,
        StatusCode::CONFLICT
    );
    let (original_route, original) = save_profile(&app, &learner, scored_profile(&[2])).await;
    let progress =
        json!({"version": original["version"], "skill_id": original["next_id"], "done": true});
    assert_eq!(
        request(
            &app,
            Method::PUT,
            &format!("{original_route}/progress"),
            Some(&learner),
            Some(progress)
        )
        .await
        .0,
        StatusCode::OK
    );
    let (other_route, _) = save_profile(&app, &learner, scored_profile(&[1])).await;
    assert_eq!(
        request(&app, Method::GET, STANDING, Some(&learner), None)
            .await
            .2,
        json!({
            "participating": false, "peer_count": 0, "ahead_percent": null, "points": 6
        })
    );
    assert_eq!(participate(&app, &learner, true).await.0, StatusCode::OK);

    let mut peers = Vec::new();
    for (index, levels) in [
        &[][..],
        &[3, 2],
        &[3, 3],
        &[3, 3, 1],
        &[3, 3, 2],
        &[3, 3, 3],
    ]
    .into_iter()
    .enumerate()
    {
        let peer = authenticate(&app, "register", &format!("peer-{index}@example.invalid")).await;
        save_profile(&app, &peer, scored_profile(levels)).await;
        if index == 4 {
            save_profile(&app, &peer, scored_profile(&[])).await;
        }
        assert_eq!(participate(&app, &peer, true).await.0, StatusCode::OK);
        peers.push(peer);
    }
    let nonparticipant = authenticate(&app, "register", "nonparticipant@example.invalid").await;
    create_profile(&app, &nonparticipant).await;
    assert_eq!(map_count(&app, "frontend-developer").await, 8);

    let rank = request(&app, Method::GET, STANDING, Some(&learner), None)
        .await
        .2;
    assert_eq!(
        rank,
        json!({"participating": true, "peer_count": 6, "ahead_percent": 33, "points": 6})
    );
    let other_device = authenticate(&app, "login", "learner@example.invalid").await;
    assert_eq!(
        request(&app, Method::GET, STANDING, Some(&other_device), None)
            .await
            .2,
        rank
    );

    assert_eq!(participate(&app, &peers[0], false).await.0, StatusCode::OK);
    let rank = request(&app, Method::GET, STANDING, Some(&learner), None)
        .await
        .2;
    assert_eq!(rank["ahead_percent"], 20);
    assert_eq!(rank["peer_count"], 5);
    assert_eq!(participate(&app, &peers[1], false).await.0, StatusCode::OK);
    let rank = request(&app, Method::GET, STANDING, Some(&learner), None)
        .await
        .2;
    assert_eq!(rank["ahead_percent"], Value::Null);
    assert_eq!(rank["peer_count"], 4);
    assert_eq!(map_count(&app, "frontend-developer").await, 8);

    let original = request(&app, Method::GET, &original_route, Some(&learner), None)
        .await
        .2;
    let replan = json!({"version": original["version"], "profile": profile("inventory-api")});
    assert_eq!(
        request(
            &app,
            Method::PUT,
            &original_route,
            Some(&learner),
            Some(replan)
        )
        .await
        .0,
        StatusCode::OK
    );
    let rank = request(&app, Method::GET, STANDING, Some(&learner), None)
        .await
        .2;
    assert_eq!(rank["participating"], true);
    assert_eq!(rank["points"], 1);

    for concurrent in [false, true] {
        let other = request(&app, Method::GET, &other_route, Some(&learner), None)
            .await
            .2;
        let replan = json!({"version": other["version"], "profile": profile("inventory-api")});
        let move_route = request(
            &app,
            Method::PUT,
            &other_route,
            Some(&other_device),
            Some(replan),
        );
        let moved = if concurrent {
            let (joined, moved) = tokio::join!(participate(&app, &learner, true), move_route);
            assert!(matches!(joined.0, StatusCode::OK | StatusCode::CONFLICT));
            moved
        } else {
            move_route.await
        };
        assert_eq!(moved.0, StatusCode::OK);
        let return_to_map = json!({"version": moved.2["version"], "profile": scored_profile(&[1])});
        assert_eq!(
            request(
                &app,
                Method::PUT,
                &other_route,
                Some(&learner),
                Some(return_to_map)
            )
            .await
            .0,
            StatusCode::OK
        );
        assert_eq!(
            request(&app, Method::GET, STANDING, Some(&learner), None)
                .await
                .2,
            json!({
                "participating": false, "peer_count": 0, "ahead_percent": null, "points": 1
            })
        );
    }

    drop(app);
    close_database(administrator, pool, &schema).await;
}

#[tokio::test]
async fn hosted_route_preview_is_owner_scoped_and_matches_save() {
    let Some((administrator, pool, schema)) = isolated_database().await else {
        return;
    };
    let app = router(&pool).await;
    let owner = authenticate(&app, "register", "preview-owner@example.invalid").await;
    let other = authenticate(&app, "register", "preview-other@example.invalid").await;
    let profile = json!({
        "goal_id":"inventory-api", "experience_years":0, "skills":[], "added":[], "excluded":[]
    });
    let (status, _, created) = request(
        &app,
        Method::POST,
        "/api/profiles",
        Some(&owner),
        Some(profile.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let path = format!("/api/profiles/{}", created["id"].as_str().unwrap());
    let preview = format!("{path}/preview");
    let journal = format!("{path}/journal");
    let (status, _, current) = request(
        &app,
        Method::PUT,
        &format!("{path}/progress"),
        Some(&owner),
        Some(json!({"version":created["version"],"skill_id":221,"done":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let baseline = request(&app, Method::GET, &journal, Some(&owner), None)
        .await
        .2;
    let mut draft = profile;
    draft["excluded"] = json!([221]);
    let update = json!({"version":current["version"],"profile":draft});
    for (cookie, expected) in [
        (None, StatusCode::UNAUTHORIZED),
        (Some(other.as_str()), StatusCode::NOT_FOUND),
    ] {
        assert_eq!(
            request(&app, Method::POST, &preview, cookie, Some(update.clone()))
                .await
                .0,
            expected
        );
    }
    let (status, _, mut proposed) = request(
        &app,
        Method::POST,
        &preview,
        Some(&owner),
        Some(update.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(proposed["version"], current["version"]);
    assert_eq!(proposed["profile"]["name"], current["profile"]["name"]);
    assert!(
        proposed["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["id"] != 221)
    );
    assert_eq!(
        request(&app, Method::GET, &path, Some(&owner), None)
            .await
            .2,
        current
    );
    assert_eq!(
        request(&app, Method::GET, &journal, Some(&owner), None)
            .await
            .2,
        baseline
    );
    let (status, _, saved) =
        request(&app, Method::PUT, &path, Some(&owner), Some(update.clone())).await;
    assert_eq!(status, StatusCode::OK);
    proposed["version"] = saved["version"].clone();
    assert_eq!(proposed, saved);
    assert_eq!(
        request(&app, Method::POST, &preview, Some(&owner), Some(update))
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        request(&app, Method::GET, &journal, Some(&owner), None)
            .await
            .2["completed_ids"],
        json!([221])
    );
    drop(app);
    close_database(administrator, pool, &schema).await;
}
