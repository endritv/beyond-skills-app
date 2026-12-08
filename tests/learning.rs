use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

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

fn credential<'a>(catalog: &'a Value, id: &str) -> &'a Value {
    catalog["credentials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|track| track["id"] == id)
        .unwrap()
}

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
            "password": "a unique learning test password",
            "password_confirmation": "a unique learning test password"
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

    let quizzes = sqlx::query_as::<_, (i64, i16, i32, Vec<Option<String>>)>(
        "SELECT skill_id, correct_choice, cardinality(choices), wrong_choice_feedback
         FROM learning_lessons JOIN learning_check_practice USING (skill_id)",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(quizzes.len(), 24);
    for (skill_id, correct, count, feedback) in quizzes {
        assert_eq!(feedback.len(), count as usize, "skill {skill_id}");
        assert!(feedback[correct as usize].is_none(), "skill {skill_id}");
        let wrong = feedback.into_iter().flatten().collect::<BTreeSet<_>>();
        assert_eq!(wrong.len(), count as usize - 1, "skill {skill_id}");
        assert!(wrong.iter().all(|hint| !hint.trim().is_empty()));
    }
}

#[tokio::test]
async fn six_core_checks_grade_and_follow_the_account_across_maps() {
    let Ok(database) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL is unset; skipping PostgreSQL core checks exercise");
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
    let (owner_id, owner) = register(&app).await;
    let (other_id, other) = register(&app).await;
    let mut routes = Vec::new();
    for goal in [
        "inventory-api",
        "go-service",
        "backend-developer",
        "python-data-stack",
        "frontend-developer",
        "node-express",
    ] {
        let created = send(
            &app,
            "POST",
            "/api/profiles",
            Some(&owner),
            json!({
                "goal_id": goal, "experience_years": 0, "skills": [],
                "added": [], "excluded": []
            }),
        )
        .await;
        assert_eq!(created.0, StatusCode::CREATED, "{goal}: {}", created.2);
        routes.push(created.2);
    }
    for (id, correct, source) in [
        (7, 1, "Array/filter"),
        (13, 2, "port-publishing"),
        (75, 0, "library/csv.html"),
        (92, 1, "tutorial-join.html"),
        (221, 2, "HTTP/Guides/Overview"),
        (377, 0, "HTTP/Reference/Methods"),
    ] {
        let skill_path = format!("/api/learning/skills/{id}");
        let attempt_path = format!("{skill_path}/attempt");
        let shared_routes: Vec<_> = routes
            .iter()
            .filter(|route| {
                route["steps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|step| step["id"] == id)
            })
            .collect();
        assert!(shared_routes.len() >= 2, "Expected skill {id} on two maps");

        let preview = send(&app, "GET", &skill_path, Some(&owner), Value::Null)
            .await
            .2;
        let question = preview["lesson"]["question"].as_object().unwrap();
        assert_eq!(question.len(), 2, "A seed leaked private grading metadata");
        assert_eq!(question["choices"].as_array().unwrap().len(), 3);
        assert!(
            preview["lesson"]["resource"]["url"]
                .as_str()
                .unwrap()
                .contains(source)
        );

        let wrong = send(
            &app,
            "POST",
            &attempt_path,
            Some(&owner),
            json!({ "choice": (correct + 1) % 3 }),
        )
        .await;
        assert_eq!(wrong.0, StatusCode::OK, "{}", wrong.2);
        assert_eq!(wrong.2["correct"], false);
        assert_eq!(
            wrong.2["evidence"],
            json!({ "attempts": 1, "passed": false })
        );
        let right = send(
            &app,
            "POST",
            &attempt_path,
            Some(&owner),
            json!({ "choice": correct }),
        )
        .await;
        assert_eq!(right.0, StatusCode::OK, "{}", right.2);
        assert_eq!(right.2["correct"], true);
        assert_eq!(
            right.2["evidence"],
            json!({ "attempts": 2, "passed": true })
        );

        for route in shared_routes {
            let route_id = route["id"].as_str().unwrap();
            let reopened = send(
                &app,
                "GET",
                &format!("/api/profiles/{route_id}"),
                Some(&owner),
                Value::Null,
            )
            .await;
            assert_eq!(reopened.0, StatusCode::OK);
            let station = reopened.2["steps"]
                .as_array()
                .unwrap()
                .iter()
                .find(|step| step["id"] == id)
                .unwrap();
            assert_eq!(
                station["done"], false,
                "Passing a check must not complete practice"
            );
            let existing = send(&app, "GET", &skill_path, Some(&owner), Value::Null)
                .await
                .2;
            assert_eq!(
                existing["evidence"],
                json!({ "attempts": 2, "passed": true })
            );
        }
        let isolated = send(&app, "GET", &skill_path, Some(&other), Value::Null)
            .await
            .2;
        assert_eq!(
            isolated["evidence"],
            json!({ "attempts": 0, "passed": false })
        );
        let has_practice: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM learning_check_practice WHERE skill_id = $1)",
        )
        .bind(i64::from(id))
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(has_practice, "Missing follow-up practice for skill {id}");
    }

    let resource_only = send(
        &app,
        "GET",
        "/api/learning/skills/22",
        Some(&owner),
        Value::Null,
    )
    .await;
    assert_eq!(resource_only.0, StatusCode::OK);
    assert!(resource_only.2["lesson"]["resource"]["title"].is_string());
    assert!(resource_only.2["lesson"]["question"].is_null());
    assert!(resource_only.2["evidence"].is_null());
    let absent_check = send(
        &app,
        "POST",
        "/api/learning/skills/22/attempt",
        Some(&owner),
        json!({"choice": 0}),
    )
    .await;
    assert_eq!(absent_check.0, StatusCode::NOT_FOUND);

    sqlx::query("DELETE FROM accounts WHERE id IN ($1, $2)")
        .bind(owner_id)
        .bind(other_id)
        .execute(&pool)
        .await
        .unwrap();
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
    let question = guest.2["lesson"]["question"].as_object().unwrap();
    assert_eq!(
        question.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        BTreeSet::from(["prompt", "choices"])
    );
    for (choice, feedback) in [
        (
            0,
            "The method describes what the client asks the server to do. The result comes back in the response.",
        ),
        (
            1,
            "Content-Type describes how to interpret the response body. A JSON response can carry either a found item or an error.",
        ),
    ] {
        let (status, _, attempt) = send(
            &app,
            "POST",
            "/api/learning/skills/221/attempt",
            Some(&first),
            json!({ "choice": choice }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            attempt,
            json!({
                "correct": false,
                "feedback": feedback,
                "evidence": { "attempts": choice + 1, "passed": false }
            })
        );
    }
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
    assert_eq!(
        wrong.2["feedback"],
        "A placeholder can disappear when someone types. Look for a label that stays associated with the field."
    );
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
    let first_cka = credential(&first_tracks, "cka");
    assert_eq!(first_cka["completed_items"], json!(["review"]));
    assert_eq!(first_cka["self_reported_earned"], true);
    let other_tracks = send(&app, "GET", CREDENTIALS, Some(&second), Value::Null)
        .await
        .2;
    let public_tracks = send(&app, "GET", CREDENTIALS, None, Value::Null).await.2;
    assert_eq!(public_tracks, other_tracks);
    let catalog = send(&app, "GET", "/api/catalog", None, Value::Null).await.2;
    let skills: BTreeSet<_> = catalog["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|skill| skill["id"].as_i64().unwrap())
        .collect();
    let mut track_ids = BTreeSet::new();
    for track in public_tracks["credentials"].as_array().unwrap() {
        assert!(track_ids.insert(track["id"].as_str().unwrap().to_owned()));
        let mut skill_ids = BTreeSet::new();
        for id in track["skill_ids"].as_array().unwrap() {
            let id = id.as_i64().unwrap();
            assert!(skills.contains(&id));
            assert!(skill_ids.insert(id));
        }
        assert_eq!(track["completed_items"], json!([]));
        assert_eq!(track["self_reported_earned"], false);
    }
    let stored_ids: Vec<String> = sqlx::query_scalar("SELECT id FROM learning_credentials")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(track_ids, stored_ids.into_iter().collect());
    let public_cka = credential(&public_tracks, "cka");
    assert!(!public_cka["skill_ids"].as_array().unwrap().is_empty());
    assert_eq!(public_cka["skill_ids"], first_cka["skill_ids"]);
    assert_eq!(public_cka["milestones"], first_cka["milestones"]);
    let updated = send(
        &app,
        "PUT",
        CKA,
        Some(&first),
        json!({ "item_id": "earned", "done": false }),
    )
    .await;
    assert_eq!(updated.0, StatusCode::OK);
    assert_eq!(credential(&updated.2, "cka")["self_reported_earned"], false);
    assert_eq!(
        credential(&updated.2, "cka")["skill_ids"],
        public_cka["skill_ids"]
    );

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
    let (status, _, wrong) = send(
        &restarted,
        "POST",
        &format!("{fixture_path}/attempt"),
        Some(&first),
        json!({ "choice": 0 }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        wrong,
        json!({
            "correct": false,
            "feedback": "Review the resource and try another answer.",
            "evidence": { "attempts": 1, "passed": false }
        })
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

#[tokio::test]
async fn personal_credential_survives_a_new_session_and_stays_private() {
    let Ok(database) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("TEST_DATABASE_URL is unset; skipping personal credential exercise");
        return;
    };
    let pool = PgPool::connect(&database).await.unwrap();
    let coach = || Coach::new("http://127.0.0.1:1", "test".into(), Duration::from_secs(1));
    let app = hosted_app(pool.clone(), coach(), ORIGIN.into())
        .await
        .unwrap();
    let (owner_id, owner) = register(&app).await;
    let (other_id, other) = register(&app).await;
    let me = send(&app, "GET", "/api/auth/me", Some(&owner), Value::Null)
        .await
        .2;
    let email = me["user"]["email"].as_str().unwrap();
    let make_track = |url| {
        json!({
            "name": "  Personal test credential  ",
            "issuer": "  Test issuer  ",
            "url": url
        })
    };

    for invalid in [
        "http://certificate.example/award",
        "javascript:alert(1)",
        "data:text/html,credential",
        "//certificate.example/award",
        "https://credential.example@other.example/",
        "https:///certificate.example",
        "https://localhost/",
    ] {
        let bad = send(&app, "POST", CREDENTIALS, Some(&owner), make_track(invalid)).await;
        assert_eq!(bad.0, StatusCode::BAD_REQUEST, "{invalid}");
    }
    let body = make_track("https://certificate.example/award");
    assert_eq!(
        send(&app, "POST", CREDENTIALS, None, body.clone()).await.0,
        StatusCode::UNAUTHORIZED
    );
    let created = send(&app, "POST", CREDENTIALS, Some(&owner), body).await;
    assert_eq!(created.0, StatusCode::CREATED, "{}", created.2);
    let track = &created.2["credential"];
    let id = track["id"].as_str().unwrap();
    assert!(id.starts_with("personal-"));
    let path = format!("{CREDENTIALS}/{id}");
    assert_eq!(track["personal"], true);
    assert_eq!(track["skill_ids"], json!([]));
    assert_eq!(track["name"], "Personal test credential");
    assert_eq!(track["issuer"], "Test issuer");
    assert_eq!(track["url"], "https://certificate.example/award");
    assert_eq!(track["milestones"].as_array().unwrap().len(), 3);
    assert_eq!(track["completed_items"], json!([]));
    assert_eq!(track["self_reported_earned"], false);
    for cookie in [None, Some(other.as_str())] {
        let catalog = send(&app, "GET", CREDENTIALS, cookie, Value::Null).await.2;
        assert!(
            catalog["credentials"]
                .as_array()
                .unwrap()
                .iter()
                .all(|track| track["id"] != id)
        );
    }
    let change = |item_id| json!({ "item_id": item_id, "done": true });
    assert_eq!(
        send(&app, "PUT", &path, Some(&other), change("review"))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    for milestone in ["review", "earned"] {
        let updated = send(&app, "PUT", &path, Some(&owner), change(milestone)).await;
        assert_eq!(updated.0, StatusCode::OK);
        assert_eq!(credential(&updated.2, id)["skill_ids"], json!([]));
    }
    let correction = json!({
        "name": "Corrected credential",
        "issuer": "Corrected issuer",
        "url": "https://certificate.example/corrected"
    });
    for (method, payload) in [("PATCH", correction.clone()), ("DELETE", Value::Null)] {
        assert_eq!(
            send(&app, method, &path, Some(&other), payload.clone())
                .await
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            send(&app, method, CKA, Some(&owner), payload).await.0,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        send(
            &app,
            "PATCH",
            &path,
            Some(&owner),
            make_track("javascript:alert(1)")
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let edited = send(&app, "PATCH", &path, Some(&owner), correction).await;
    assert_eq!(edited.0, StatusCode::OK, "{}", edited.2);
    assert_eq!(edited.2["credential"]["id"], id);
    assert_eq!(edited.2["credential"]["skill_ids"], json!([]));
    assert_eq!(
        send(&app, "POST", "/api/auth/logout", Some(&owner), Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    let restarted = hosted_app(pool.clone(), coach(), ORIGIN.into())
        .await
        .unwrap();
    let login = send(
        &restarted,
        "POST",
        "/api/auth/login",
        None,
        json!({ "email": email, "password": "a unique learning test password" }),
    )
    .await;
    assert_eq!(login.0, StatusCode::OK);
    let catalog = send(
        &restarted,
        "GET",
        CREDENTIALS,
        login.1.as_deref(),
        Value::Null,
    )
    .await
    .2;
    let track = catalog["credentials"]
        .as_array()
        .unwrap()
        .iter()
        .find(|track| track["id"] == id)
        .unwrap();
    assert_eq!(track["completed_items"], json!(["review"]));
    assert_eq!(track["skill_ids"], json!([]));
    assert_eq!(track["self_reported_earned"], true);
    assert_eq!(track["name"], "Corrected credential");
    assert_eq!(track["issuer"], "Corrected issuer");
    assert_eq!(track["url"], "https://certificate.example/corrected");

    let (removed, late_write) = tokio::join!(
        send(&restarted, "DELETE", &path, login.1.as_deref(), Value::Null),
        send(
            &restarted,
            "PUT",
            &path,
            login.1.as_deref(),
            change("practice")
        ),
    );
    assert_eq!(removed.0, StatusCode::OK);
    assert_eq!(removed.2["removed"], true);
    assert!([StatusCode::OK, StatusCode::NOT_FOUND].contains(&late_write.0));
    let catalog = send(
        &restarted,
        "GET",
        CREDENTIALS,
        login.1.as_deref(),
        Value::Null,
    )
    .await
    .2;
    let tracks = catalog["credentials"].as_array().unwrap();
    assert!(tracks.iter().all(|track| track["id"] != id));
    assert!(tracks.iter().any(|track| track["id"] == "cka"));
    let remaining: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM learning_credential_progress WHERE account_id = $1 AND credential_id = $2",
    )
    .bind(owner_id)
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(remaining, 0);

    sqlx::query("DELETE FROM accounts WHERE id IN ($1, $2)")
        .bind(owner_id)
        .bind(other_id)
        .execute(&pool)
        .await
        .unwrap();
}
