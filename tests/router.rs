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
async fn preview_matches_save_and_preserves_route_and_journal() {
    let directory = tempdir().unwrap();
    let router = app(
        directory.path().join("preview.sqlite3"),
        coach("http://127.0.0.1:1"),
    )
    .unwrap();
    let mut source = profile();
    source["goal_id"] = json!("inventory-api");
    source["name"] = json!("Inventory route");
    let (path, created) = create(&router, source.clone()).await;
    let preview = format!("{path}/preview");
    let progress = format!("{path}/progress");
    let journal = format!("{path}/journal");
    let (status, current) = request(
        &router,
        "PUT",
        &progress,
        Some(json!({"version":created["version"],"skill_id":221,"done":true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let baseline = request(&router, "GET", &journal, None).await;

    source.as_object_mut().unwrap().remove("name");
    source["excluded"] = json!([221]);
    let update = json!({"version":current["version"],"profile":source});
    let (status, mut proposed) = request(&router, "POST", &preview, Some(update.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(proposed["version"], current["version"]);
    assert_eq!(proposed["profile"]["name"], "Inventory route");
    assert!(
        proposed["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["id"] != 221)
    );
    assert_eq!(
        request(&router, "GET", &path, None).await,
        (StatusCode::OK, current)
    );
    assert_eq!(request(&router, "GET", &journal, None).await, baseline);

    let mut invalid = update.clone();
    invalid["profile"]["excluded"] = json!([999999]);
    let rejection = request(&router, "POST", &preview, Some(invalid.clone())).await;
    assert_eq!(rejection.0, StatusCode::BAD_REQUEST);
    assert_eq!(
        request(&router, "PUT", &path, Some(invalid)).await,
        rejection
    );

    let (status, saved) = request(&router, "PUT", &path, Some(update.clone())).await;
    assert_eq!(status, StatusCode::OK);
    proposed["version"] = saved["version"].clone();
    assert_eq!(proposed, saved);
    assert_eq!(
        request(&router, "POST", &preview, Some(update.clone()))
            .await
            .0,
        StatusCode::CONFLICT
    );
    let missing = "/api/profiles/00000000-0000-4000-8000-000000000000/preview";
    assert_eq!(
        request(&router, "POST", missing, Some(update)).await.0,
        StatusCode::NOT_FOUND
    );

    source["excluded"] = json!([]);
    let (status, restored) = request(
        &router,
        "POST",
        &preview,
        Some(json!({"version":saved["version"],"profile":source})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        restored["steps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == 221 && s["done"] == true)
    );
}

#[tokio::test]
async fn legacy_profiles_keep_their_completion_baseline_and_can_be_renamed() {
    let directory = tempdir().unwrap();
    let database = directory.path().join("switchyard.sqlite3");
    let id = "a1234567-1234-4123-a123-123456789abc";
    let path = format!("/api/profiles/{id}");
    let legacy = rusqlite::Connection::open(&database).unwrap();
    legacy
        .execute_batch(
            "CREATE TABLE profiles (id TEXT PRIMARY KEY NOT NULL, version INTEGER NOT NULL,
         profile TEXT NOT NULL, completed TEXT NOT NULL);",
        )
        .unwrap();
    legacy
        .execute(
            "INSERT INTO profiles VALUES (?1, 8, ?2, '[21]')",
            rusqlite::params![id, profile().to_string()],
        )
        .unwrap();
    drop(legacy);

    let router = app(&database, coach("http://127.0.0.1:1")).unwrap();
    let (status, roster) = request(&router, "GET", "/api/profiles", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        roster,
        json!({"profiles": [
            {"id": id, "name": "Unnamed profile", "goal_id": "frontend-developer"}
        ]})
    );
    let (status, snapshot) = request(&router, "GET", &path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(snapshot["version"], 8);
    assert!(
        snapshot["steps"]
            .as_array()
            .unwrap()
            .iter()
            .any(|step| step["id"] == 21 && step["done"] == true)
    );
    let journal = format!("{path}/journal");
    let (status, journal_snapshot) = request(&router, "GET", &journal, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(journal_snapshot["version"], 8);
    assert_eq!(journal_snapshot["completed_ids"], json!([21]));
    assert_eq!(journal_snapshot["activity"], json!([]));
    assert_eq!(journal_snapshot["rank"]["practice_points"], 4);

    let mut renamed = profile();
    renamed["name"] = json!("  Alex 🧩  ");
    let (status, saved) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": 8, "profile": renamed
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["profile"]["name"], "Alex 🧩");
    let (status, saved) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": saved["version"], "profile": profile()
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved["profile"]["name"], "Alex 🧩");
    drop(router);

    let router = app(&database, coach("http://127.0.0.1:1")).unwrap();
    let (_, roster) = request(&router, "GET", "/api/profiles", None).await;
    assert_eq!(roster["profiles"][0]["name"], "Alex 🧩");
    assert_eq!(
        request(&router, "GET", &journal, None).await.1["activity"],
        json!([])
    );
}

#[tokio::test]
async fn journal_records_committed_changes_once_and_keeps_the_latest_thirty() {
    let router = app(":memory:", coach("http://127.0.0.1:1")).unwrap();
    let mut original = profile();
    original["name"] = json!("Alex");
    original["skills"] = json!([{"id": 21, "level": 1}, {"id": 22, "level": 1}]);
    let (path, initial) = create(&router, original.clone()).await;
    let (other, _) = create(&router, profile()).await;
    let progress = format!("{path}/progress");
    let journal = format!("{path}/journal");
    let (_, baseline) = request(&router, "GET", &journal, None).await;
    assert_eq!(baseline["activity"].as_array().unwrap().len(), 2);
    assert_eq!(baseline["activity"][0]["kind"], "level_changed");
    assert!(baseline["activity"][0].get("from_level").is_none());

    let mut version = initial["version"].clone();
    for done in [true, true, false] {
        let (status, saved) = request(
            &router,
            "PUT",
            &progress,
            Some(json!({
                "version": version, "skill_id": 21, "done": done
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        version = saved["version"].clone();
    }
    let (_, practice) = request(&router, "GET", &journal, None).await;
    assert_eq!(practice["completed_ids"], json!([]));
    assert_eq!(practice["activity"].as_array().unwrap().len(), 4);
    assert_eq!(practice["activity"][0]["kind"], "reopened");
    assert_eq!(practice["activity"][1]["kind"], "completed");

    let mut revised = original;
    revised["goal_id"] = json!("inventory-api");
    revised["skills"] = json!([{"id": 21, "level": 3}]);
    let mut invalid = revised.clone();
    invalid["name"] = json!("\u{2003}   ");
    for (attempt, expected) in [
        (
            json!({"version": initial["version"], "profile": revised}),
            StatusCode::CONFLICT,
        ),
        (
            json!({"version": version, "profile": invalid}),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        assert_eq!(
            request(&router, "PUT", &path, Some(attempt)).await.0,
            expected
        );
    }
    assert_eq!(request(&router, "GET", &journal, None).await.1, practice);

    let (status, saved) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": version, "profile": revised
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, changed) = request(&router, "GET", &journal, None).await;
    assert_eq!(changed["version"], saved["version"]);
    let entries = changed["activity"].as_array().unwrap();
    assert_eq!(entries.len(), 7);
    assert_eq!(entries[0]["kind"], "goal_changed");
    assert_eq!(entries[0]["from_goal"], "frontend-developer");
    assert_eq!(entries[0]["to_goal"], "inventory-api");
    assert_eq!(entries[1]["skill_id"], 22);
    assert_eq!(entries[1]["from_level"], 1);
    assert!(entries[1].get("to_level").is_none());
    assert_eq!(entries[2]["skill_id"], 21);
    assert_eq!(entries[2]["to_level"], 3);
    assert!(
        entries
            .iter()
            .all(|entry| entry["at"].as_str().is_some_and(|at| at.ends_with('Z')))
    );
    let (_, other_journal) = request(&router, "GET", &format!("{other}/journal"), None).await;
    assert_eq!(other_journal["version"], 1);
    assert_eq!(other_journal["completed_ids"], json!([]));
    assert_eq!(other_journal["activity"], json!([]));
    assert_eq!(other_journal["rank"]["points"], 0);

    let skill = saved["next_id"].clone();
    let mut version = saved["version"].clone();
    for index in 0..31 {
        let (status, saved) = request(
            &router,
            "PUT",
            &progress,
            Some(json!({
                "version": version, "skill_id": skill, "done": index % 2 == 0
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        version = saved["version"].clone();
    }
    let (_, recent) = request(&router, "GET", &journal, None).await;
    assert_eq!(recent["completed_ids"], json!([skill]));
    assert_eq!(recent["activity"].as_array().unwrap().len(), 30);
    assert_eq!(recent["activity"][0]["kind"], "completed");
    assert_eq!(recent["activity"][29]["kind"], "reopened");
}

#[tokio::test]
async fn an_activity_insert_failure_rolls_back_the_profile_write() {
    let directory = tempdir().unwrap();
    let database = directory.path().join("switchyard.sqlite3");
    let router = app(&database, coach("http://127.0.0.1:1")).unwrap();
    let (path, current) = create(&router, profile()).await;
    let failure = rusqlite::Connection::open(&database).unwrap();
    failure
        .execute_batch(
            "CREATE TRIGGER fail_activity BEFORE INSERT ON profile_activity
         BEGIN SELECT RAISE(ABORT, 'activity write failed'); END;",
        )
        .unwrap();

    let (status, _) = request(
        &router,
        "PUT",
        &format!("{path}/progress"),
        Some(json!({
            "version": current["version"], "skill_id": current["next_id"], "done": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        request(&router, "GET", &path, None).await,
        (StatusCode::OK, current)
    );
    let (_, journal) = request(&router, "GET", &format!("{path}/journal"), None).await;
    assert_eq!(journal["version"], 1);
    assert_eq!(journal["completed_ids"], json!([]));
    assert_eq!(journal["activity"], json!([]));
    assert_eq!(journal["rank"]["points"], 0);
}

#[tokio::test]
async fn journal_rank_meets_thresholds_and_compares_only_strictly_lower_peers() {
    let directory = tempdir().unwrap();
    let database = directory.path().join("switchyard.sqlite3");
    let router = app(&database, coach("http://127.0.0.1:1")).unwrap();
    let mut learner = profile();
    learner["skills"] = json!([{"id": 75, "level": 2}]);
    let (path, initial) = create(&router, learner.clone()).await;
    let journal = format!("{path}/journal");
    let progress = format!("{path}/progress");
    let skill = &initial["next_id"];
    let (status, done) = request(
        &router,
        "PUT",
        &progress,
        Some(json!({
            "version": initial["version"], "skill_id": skill, "done": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, initial_rank) = request(&router, "GET", &journal, None).await;
    assert_eq!(
        initial_rank["rank"],
        json!({
            "tier": "Uncommon", "points": 6, "practice_points": 4, "skill_points": 2,
            "next_tier": "Rare", "next_at": 15, "peer_count": 0, "ahead_percent": null
        })
    );

    for (index, levels) in [
        vec![],
        vec![3, 2],
        vec![3, 3],
        vec![3, 3, 1],
        vec![3, 3, 2],
        vec![3, 3, 3],
    ]
    .into_iter()
    .enumerate()
    {
        let mut peer = profile();
        peer["skills"] = Value::Array(
            [75, 92, 14]
                .into_iter()
                .zip(levels)
                .map(|(id, level)| json!({"id": id, "level": level}))
                .collect(),
        );
        create(&router, peer).await;
        let (_, comparison) = request(&router, "GET", &journal, None).await;
        assert_eq!(comparison["rank"]["peer_count"], index + 1);
        assert_eq!(
            comparison["rank"]["ahead_percent"],
            match index {
                4 => json!(40),
                5 => json!(33),
                _ => Value::Null,
            }
        );
    }

    let mut other_goal = learner.clone();
    other_goal["goal_id"] = json!("inventory-api");
    let (status, replanned) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": done["version"], "profile": other_goal
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        replanned["steps"]
            .as_array()
            .unwrap()
            .iter()
            .all(|step| step["id"] != *skill)
    );
    drop(router);

    let router = app(&database, coach("http://127.0.0.1:1")).unwrap();
    let (_, persisted) = request(&router, "GET", &journal, None).await;
    assert_eq!(persisted["version"], replanned["version"]);
    assert_eq!(persisted["completed_ids"], json!([skill]));
    assert_eq!(persisted["rank"]["points"], 6);
    assert_eq!(persisted["rank"]["ahead_percent"], 33);

    let (status, returned) = request(
        &router,
        "PUT",
        &path,
        Some(json!({
            "version": replanned["version"], "profile": learner
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, undone) = request(
        &router,
        "PUT",
        &progress,
        Some(json!({
            "version": returned["version"], "skill_id": skill, "done": false
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, journal_snapshot) = request(&router, "GET", &journal, None).await;
    assert_eq!(journal_snapshot["version"], undone["version"]);
    assert_eq!(
        journal_snapshot["rank"],
        json!({
            "tier": "Common", "points": 2, "practice_points": 0, "skill_points": 2,
            "next_tier": "Uncommon", "next_at": 6, "peer_count": 6, "ahead_percent": 16
        })
    );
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
    let goals = catalog["goals"].as_array().unwrap();
    assert!(goals.len() >= 12);
    for category in ["Role", "Project", "Stack"] {
        assert!(goals.iter().any(|goal| goal["category"] == category));
    }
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
