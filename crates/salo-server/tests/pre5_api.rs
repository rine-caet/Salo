//! 0.4.0-pre5: password change and reset, a complete export, sync 503s, character limits.

mod common;

use std::collections::BTreeSet;
use std::process::Command;

use axum::http::{Method, StatusCode};
use common::TestServer;
use serde_json::{json, Value};

const PASS: &str = "supersecurepass";

async fn login(srv: &TestServer, username: &str, password: &str) -> (StatusCode, Value) {
    srv.req(
        Method::POST,
        "/api/v1/auth/login",
        None,
        Some(json!({ "username": username, "password": password })),
    )
    .await
}

async fn refresh(srv: &TestServer, token: &str) -> StatusCode {
    srv.req(
        Method::POST,
        "/api/v1/auth/refresh",
        None,
        Some(json!({ "refresh_token": token })),
    )
    .await
    .0
}

/// Admin `alice` plus invited member `bob`: (admin access, bob access, bob refresh).
async fn household(srv: &TestServer) -> (String, String, String) {
    let (admin, _) = srv.register_admin("alice", PASS).await;
    let invite = srv
        .json(Method::POST, "/api/v1/auth/invites", Some(&admin), None)
        .await;
    let bob = srv
        .json(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({
                "username": "bob", "password": "bobpassword",
                "invite_code": invite["code"]
            })),
        )
        .await;
    (
        admin,
        bob["access_token"].as_str().unwrap().to_string(),
        bob["refresh_token"].as_str().unwrap().to_string(),
    )
}

#[tokio::test]
async fn change_password_rotates_every_refresh_token() {
    let srv = TestServer::new().await;
    let (access, refresh_a) = srv.register_admin("alice", PASS).await;
    let (_, other_device) = login(&srv, "alice", PASS).await;
    let refresh_b = other_device["refresh_token"].as_str().unwrap().to_string();

    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/auth/password",
            None,
            Some(json!({ "current_password": PASS, "new_password": "brandnewpass" })),
        )
        .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED, "signed-in only");

    let (st, body) = srv
        .req(
            Method::POST,
            "/api/v1/auth/password",
            Some(&access),
            Some(json!({ "current_password": "wrong-password", "new_password": "brandnewpass" })),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "wrong current is 400: {body}");

    let (st, body) = srv
        .req(
            Method::POST,
            "/api/v1/auth/password",
            Some(&access),
            Some(json!({ "current_password": PASS, "new_password": "short" })),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "registration rules: {body}");

    let fresh = srv
        .json(
            Method::POST,
            "/api/v1/auth/password",
            Some(&access),
            Some(json!({ "current_password": PASS, "new_password": "brandnewpass" })),
        )
        .await;
    assert!(fresh["access_token"].as_str().is_some(), "{fresh}");
    assert_eq!(fresh["user"]["username"], "alice");
    assert_eq!(fresh["user"]["is_admin"], true);
    let new_refresh = fresh["refresh_token"].as_str().unwrap();

    assert_eq!(refresh(&srv, &refresh_a).await, StatusCode::UNAUTHORIZED);
    assert_eq!(refresh(&srv, &refresh_b).await, StatusCode::UNAUTHORIZED);
    assert_eq!(refresh(&srv, new_refresh).await, StatusCode::OK);
    assert_eq!(login(&srv, "alice", PASS).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(login(&srv, "alice", "brandnewpass").await.0, StatusCode::OK);
}

#[tokio::test]
async fn change_password_is_rate_limited() {
    let srv = TestServer::new().await;
    let (access, _) = srv.register_admin("alice", PASS).await;
    let mut statuses = Vec::new();
    for _ in 0..16 {
        let (st, _) = srv
            .req(
                Method::POST,
                "/api/v1/auth/password",
                Some(&access),
                Some(json!({ "current_password": "guess-guess", "new_password": "brandnewpass" })),
            )
            .await;
        statuses.push(st);
    }
    assert_eq!(statuses[0], StatusCode::BAD_REQUEST);
    assert_eq!(*statuses.last().unwrap(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn admin_lists_members_and_resets_a_password() {
    let srv = TestServer::new().await;
    let (admin, bob, bob_refresh) = household(&srv).await;
    let alice_id = srv.user_id("alice").await;
    let bob_id = srv.user_id("bob").await;

    let (st, _) = srv
        .req(Method::GET, "/api/v1/admin/users", Some(&bob), None)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    let users = srv
        .json(Method::GET, "/api/v1/admin/users", Some(&admin), None)
        .await;
    let users = users.as_array().unwrap();
    assert_eq!(users.len(), 2);
    for u in users {
        let keys: BTreeSet<&str> = u.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            BTreeSet::from(["id", "username", "is_admin", "created_at"])
        );
    }
    let bob_row = users.iter().find(|u| u["username"] == "bob").unwrap();
    assert_eq!(bob_row["id"], bob_id.as_str());
    assert_eq!(bob_row["is_admin"], false);

    let reset = |id: String, token: String| {
        let srv = &srv;
        async move {
            srv.req(
                Method::POST,
                &format!("/api/v1/admin/users/{id}/reset-password"),
                Some(&token),
                None,
            )
            .await
        }
    };
    assert_eq!(
        reset(alice_id.clone(), bob.clone()).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        reset(alice_id.clone(), admin.clone()).await.0,
        StatusCode::BAD_REQUEST,
        "not the admin's own id"
    );
    assert_eq!(
        reset("no-such-user".to_string(), admin.clone()).await.0,
        StatusCode::NOT_FOUND
    );

    let (st, body) = reset(bob_id.clone(), admin.clone()).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    let temp = body["temporary_password"].as_str().unwrap();
    assert!(temp.chars().count() >= 8);
    assert_eq!(refresh(&srv, &bob_refresh).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        login(&srv, "bob", "bobpassword").await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(login(&srv, "bob", temp).await.0, StatusCode::OK);
}

#[tokio::test]
async fn cli_reset_password_prints_only_the_password() {
    let srv = TestServer::new().await;
    let (_, _, bob_refresh) = household(&srv).await;
    let bin = env!("CARGO_BIN_EXE_salo-server");

    let out = Command::new(bin)
        .args(["reset-password", "BOB"])
        .env("SALO_DB_PATH", &srv.db_path)
        .env_remove("RUST_LOG")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "only the password: {stdout:?}");
    let temp = stdout.trim();
    assert!(temp.chars().count() >= 8);
    assert_eq!(login(&srv, "bob", temp).await.0, StatusCode::OK);
    assert_eq!(refresh(&srv, &bob_refresh).await, StatusCode::UNAUTHORIZED);

    let out = Command::new(bin)
        .args(["reset-password", "nobody"])
        .env("SALO_DB_PATH", &srv.db_path)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    assert!(!out.stderr.is_empty());

    let missing = srv._dir.path().join("missing").join("salo.db");
    let out = Command::new(bin)
        .args(["reset-password", "bob"])
        .env("SALO_DB_PATH", &missing)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(!missing.exists(), "never creates a database");
}

/// Every table is either exported or listed as not user data, so a new table can't be missed.
#[tokio::test]
async fn every_table_is_classified_for_export() {
    use salo_server::routes::export::{EXPORTED_TABLES, NOT_EXPORTED_TABLES};

    let srv = TestServer::new().await;
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(&srv.pool)
    .await
    .unwrap();
    let exported: BTreeSet<&str> = EXPORTED_TABLES.iter().map(|(t, _)| *t).collect();
    let skipped: BTreeSet<&str> = NOT_EXPORTED_TABLES.iter().map(|(t, _)| *t).collect();
    assert!(exported.is_disjoint(&skipped));
    for t in &tables {
        assert!(
            exported.contains(t.as_str()) || skipped.contains(t.as_str()),
            "table `{t}` is neither exported nor listed in NOT_EXPORTED_TABLES"
        );
    }
    for t in exported.iter().chain(skipped.iter()) {
        assert!(
            tables.iter().any(|x| x == t),
            "classified table `{t}` does not exist"
        );
    }
    for secret in ["refresh_tokens", "invite_codes", "server_settings"] {
        assert!(skipped.contains(secret), "{secret} must never be exported");
    }
}

#[tokio::test]
async fn export_holds_quests_foods_hero_and_settings_but_no_secrets() {
    let srv = TestServer::new().await;
    let (tok, bob, _) = household(&srv).await;

    let tag = srv
        .json(
            Method::POST,
            "/api/v1/tags",
            Some(&tok),
            Some(json!({ "name": "garden" })),
        )
        .await;
    srv.json(
        Method::POST,
        "/api/v1/habits",
        Some(&tok),
        Some(json!({ "title": "Stretch", "polarity": "positive", "tag_ids": [tag["id"]] })),
    )
    .await;
    srv.json(
        Method::POST,
        "/api/v1/tasks",
        Some(&tok),
        Some(json!({ "kind": "daily", "title": "Water plants" })),
    )
    .await;
    srv.json(
        Method::POST,
        "/api/v1/tasks",
        Some(&tok),
        Some(json!({ "kind": "todo", "title": "Buy seeds", "due_date": "2026-12-30" })),
    )
    .await;
    srv.json(
        Method::POST,
        "/api/v1/habits",
        Some(&bob),
        Some(json!({ "title": "Bob's secret habit", "polarity": "positive" })),
    )
    .await;
    let food = srv
        .json(
            Method::POST,
            "/api/v1/foods/custom",
            Some(&tok),
            Some(json!({
                "name": "Garden soup", "base_unit": "gram",
                "nutrients_per_100": { "kcal": 50.0, "protein_g": 2.0, "carbs_g": 8.0, "fat_g": 1.0,
                                       "fiber_g": 1.0, "sugar_g": 1.0, "sodium_mg": 10.0 },
                "portions": [{ "label": "1 bowl (250g)", "gram_weight": 250.0 }]
            })),
        )
        .await;
    srv.json(
        Method::POST,
        "/api/v1/recipes",
        Some(&tok),
        Some(json!({
            "name": "Soup supper", "servings_count": 2.0,
            "ingredients": [{ "food_id": food["id"], "amount": 200.0, "portion_label": "g", "unit": { "type": "gram" } }]
        })),
    )
    .await;
    srv.json(
        Method::PUT,
        "/api/v1/workouts/overrides/2026-12-14",
        Some(&tok),
        Some(json!({ "kind": "rest" })),
    )
    .await;
    srv.json(
        Method::PUT,
        "/api/v1/notifications/settings",
        Some(&tok),
        Some(json!({ "lead_days": 3 })),
    )
    .await;
    srv.json(
        Method::PUT,
        "/api/v1/hero/settings",
        Some(&tok),
        Some(json!({ "hero_name": "Lamplighter" })),
    )
    .await;

    let (st, raw) = srv
        .req_raw(Method::GET, "/api/v1/export/json", Some(&tok), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    let text = String::from_utf8(raw).unwrap();
    for secret in [
        "password_hash",
        "$argon2",
        "token_hash",
        "Bob's secret habit",
    ] {
        assert!(!text.contains(secret), "export leaks {secret}");
    }
    let ex: Value = serde_json::from_str(&text).unwrap();

    assert_eq!(ex["account"]["username"], "alice");
    assert!(ex["tags"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "garden"));
    let habits = ex["habits"].as_array().unwrap();
    assert_eq!(habits.len(), 1, "{habits:?}");
    assert_eq!(habits[0]["tag_ids"], json!([tag["id"]]));
    let tasks = ex["tasks"].as_array().unwrap();
    let kinds: BTreeSet<&str> = tasks.iter().map(|t| t["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, BTreeSet::from(["daily", "todo"]));
    let foods = ex["custom_foods"].as_array().unwrap();
    let soup = foods.iter().find(|f| f["name"] == "Garden soup").unwrap();
    assert_eq!(soup["portions"].as_array().unwrap().len(), 1);
    let recipes = ex["recipes"].as_array().unwrap();
    assert_eq!(recipes.len(), 1);
    assert_eq!(recipes[0]["ingredients"].as_array().unwrap().len(), 1);
    assert_eq!(ex["hero"]["hero_name"], "Lamplighter");
    assert_eq!(ex["workout_day_overrides"].as_array().unwrap().len(), 1);
    assert_eq!(ex["notification_settings"]["lead_days"], 3);
    for key in [
        "habit_logs",
        "daily_goal_snapshots",
        "reward_events",
        "hero_daily_rewards",
        "weekly_bosses",
        "boss_badges",
    ] {
        assert!(ex[key].is_array(), "missing {key}");
    }

    // Every exported table names a top-level key that is present.
    for (table, key) in salo_server::routes::export::EXPORTED_TABLES {
        let top = key.split(['.', '[', ' ']).next().unwrap();
        assert!(ex.get(top).is_some(), "{table} -> {key}: `{top}` missing");
    }
}

#[tokio::test]
async fn sync_batch_answers_503_on_a_database_error() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", PASS).await;

    // A refused op is still reported per op.
    let r = srv
        .json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&tok),
            Some(json!({ "operations": [{ "op": "add_water", "client_uuid": "w0", "date": "2026-12-20", "ml": 0 }] })),
        )
        .await;
    assert_eq!(r["errors"].as_array().unwrap().len(), 1, "{r}");

    // An error the same op hits every time is reported for that op, so it can't hold the queue.
    srv.sql_exec(
        "CREATE TRIGGER no_water BEFORE INSERT ON water_entries BEGIN SELECT RAISE(ABORT, 'nope'); END",
    )
    .await;
    let add = json!({ "operations": [{ "op": "add_water", "client_uuid": "w1", "date": "2026-12-20", "ml": 250 }] });
    let (st, body) = srv
        .req(Method::POST, "/api/v1/sync/batch", Some(&tok), Some(add.clone()))
        .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["errors"].as_array().unwrap().len(), 1, "{body}");
    srv.sql_exec("DROP TRIGGER no_water").await;

    // A passing fault (another writer holds the database) keeps the whole queue for a retry.
    let mut writer = srv.pool.acquire().await.unwrap();
    sqlx::query("BEGIN IMMEDIATE").execute(&mut *writer).await.unwrap();
    let (st, body) = srv
        .req(Method::POST, "/api/v1/sync/batch", Some(&tok), Some(add))
        .await;
    sqlx::query("ROLLBACK").execute(&mut *writer).await.unwrap();
    assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE, "{body}");
}

#[tokio::test]
async fn length_limits_count_characters() {
    let srv = TestServer::new().await;
    let (admin, _) = srv.register_admin("alice", PASS).await;

    let tag: String = "庭".repeat(30);
    let (st, body) = srv
        .req(
            Method::POST,
            "/api/v1/tags",
            Some(&admin),
            Some(json!({ "name": tag })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "30-character tag: {body}");
    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/tags",
            Some(&admin),
            Some(json!({ "name": "庭".repeat(33) })),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);

    let (st, body) = srv
        .req(
            Method::POST,
            "/api/v1/tasks",
            Some(&admin),
            Some(json!({ "kind": "todo", "title": "買い物".repeat(60) })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "180-character title: {body}");

    let invite = srv
        .json(Method::POST, "/api/v1/auth/invites", Some(&admin), None)
        .await;
    let (st, body) = srv
        .req(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "username": "ゆきこ".repeat(10), "password": "パスワード12", "invite_code": invite["code"] })),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "7-character password: {body}");
    let (st, body) = srv
        .req(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "username": "ゆきこ".repeat(10), "password": "パスワード123", "invite_code": invite["code"] })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "30-character username: {body}");
}

#[tokio::test]
async fn url_guard_refuses_disguised_private_addresses() {
    let srv = TestServer::new().await;
    let (admin, bob, _) = household(&srv).await;
    // A LAN service that answers anything: a URL that reaches it gets a 404 (no nutrition), not 400.
    let lan = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = lan.local_addr().unwrap().port();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        while let Ok((mut sock, _)) = lan.accept().await {
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello",
                )
                .await;
        }
    });
    for url in [
        format!("http://localhost.:{port}/api/v1/health"),
        format!("http://[::ffff:127.0.0.1]:{port}/api/v1/health"),
        format!("http://[::ffff:7f00:1]:{port}/"),
        format!("http://0.0.0.0:{port}/"),
        "http://100.100.100.100/".to_string(),
        "http://169.254.169.254/latest/meta-data/".to_string(),
        "http://[fd7a:115c:a1e0::1]/".to_string(),
        "http://[64:ff9b::a00:1]/".to_string(),
    ] {
        let (st, body) = srv
            .req(
                Method::POST,
                "/api/v1/foods/import-url",
                Some(&admin),
                Some(json!({ "url": url })),
            )
            .await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{url}: {body}");
        let (st, body) = srv
            .req(
                Method::PUT,
                "/api/v1/notifications/settings",
                Some(&bob),
                Some(json!({ "ntfy_url": url })),
            )
            .await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "ntfy {url}: {body}");
    }
    // Admins may still point ntfy at their own LAN.
    srv.json(
        Method::PUT,
        "/api/v1/notifications/settings",
        Some(&admin),
        Some(json!({ "ntfy_url": "http://192.168.1.20/salo" })),
    )
    .await;
}
