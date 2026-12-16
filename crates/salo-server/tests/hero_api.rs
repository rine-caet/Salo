//! Hero tab: tapestry, weekly boss and evening recap through the real routes.

mod common;

use axum::http::{Method, StatusCode};
use common::TestServer;
use salo_server::ledger;
use serde_json::{json, Value};

const DATE: &str = "2026-12-16";
const WEEK: &str = "2026-12-14";

fn grid(rows: usize, cols: usize) -> Value {
    let row: Vec<Value> = (0..cols)
        .map(|i| {
            if i % 2 == 0 {
                json!("#AABBCC")
            } else {
                Value::Null
            }
        })
        .collect();
    Value::Array((0..rows).map(|_| Value::Array(row.clone())).collect())
}

async fn create_task(srv: &TestServer, token: &str, kind: &str) -> String {
    let body = srv
        .json(
            Method::POST,
            "/api/v1/tasks",
            Some(token),
            Some(json!({ "kind": kind, "title": "Tend the garden" })),
        )
        .await;
    body["id"].as_str().unwrap().to_string()
}

async fn toggle(srv: &TestServer, token: &str, id: &str) {
    srv.json(
        Method::POST,
        &format!("/api/v1/tasks/{id}/toggle"),
        Some(token),
        Some(json!({ "date": DATE, "completed": true })),
    )
    .await;
}

async fn boss(srv: &TestServer, token: &str) -> Value {
    srv.json(
        Method::GET,
        &format!("/api/v1/hero/boss?date={DATE}"),
        Some(token),
        None,
    )
    .await
}

async fn create_habit(srv: &TestServer, token: &str, polarity: &str) -> String {
    let body = srv
        .json(
            Method::POST,
            "/api/v1/habits",
            Some(token),
            Some(json!({ "title": "Habit", "polarity": polarity })),
        )
        .await;
    body["id"].as_str().unwrap().to_string()
}

async fn score(srv: &TestServer, token: &str, id: &str, direction: &str, log: &str) {
    srv.json(
        Method::POST,
        &format!("/api/v1/habits/{id}/score"),
        Some(token),
        Some(json!({ "direction": direction, "date": DATE, "client_log_id": log })),
    )
    .await;
}

#[tokio::test]
async fn tapestry_roundtrip_and_validation() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    let before = srv
        .json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await;
    assert!(before["profile"]["tapestry"].is_null());

    srv.json(
        Method::PUT,
        "/api/v1/hero/tapestry",
        Some(&token),
        Some(json!({ "grid": grid(12, 12) })),
    )
    .await;
    let after = srv
        .json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await;
    let t = &after["profile"]["tapestry"];
    assert_eq!(t.as_array().unwrap().len(), 12);
    assert_eq!(t[0][0], "#aabbcc");
    assert!(t[0][1].is_null());

    let (status, _) = srv
        .req(
            Method::PUT,
            "/api/v1/hero/tapestry",
            Some(&token),
            Some(json!({ "grid": grid(11, 12) })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = srv
        .req(
            Method::PUT,
            "/api/v1/hero/tapestry",
            Some(&token),
            Some(json!({ "grid": grid(12, 16) })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    srv.json(
        Method::PUT,
        "/api/v1/hero/tapestry",
        Some(&token),
        Some(json!({ "grid": null })),
    )
    .await;
    let cleared = srv
        .json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await;
    assert!(cleared["profile"]["tapestry"].is_null());
}

#[tokio::test]
async fn boss_takes_damage_and_is_defeated_once() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    for _ in 0..34 {
        let id = create_task(&srv, &token, "todo").await;
        toggle(&srv, &token, &id).await;
    }
    let b = boss(&srv, &token).await;
    assert_eq!(b["week_start"], WEEK);
    assert!(!b["defeated_at"].is_null(), "{b}");
    assert_eq!(b["hp_remaining"], 0);
    assert_eq!(b["damage"], 500);
    assert_eq!(b["badges"].as_array().unwrap().len(), 1);
    assert_eq!(b["badges"][0]["badge_key"], b["badge_key"]);
    assert_eq!(b["reward_coins"], 120);

    let reward_sql =
        "FROM reward_events WHERE event_key = 'boss_reward:2026-12-14' AND reversed_at IS NULL";
    assert_eq!(
        srv.sql_i64(&format!("SELECT COUNT(*) {reward_sql}")).await,
        1
    );
    assert_eq!(
        srv.sql_i64(&format!("SELECT coins {reward_sql}")).await,
        120
    );

    let id = create_task(&srv, &token, "todo").await;
    toggle(&srv, &token, &id).await;
    let again = boss(&srv, &token).await;
    assert_eq!(again["damage"], b["damage"]);
    assert_eq!(again["badges"].as_array().unwrap().len(), 1);
    assert_eq!(
        srv.sql_i64(&format!("SELECT COUNT(*) {reward_sql}")).await,
        1
    );
}

#[tokio::test]
async fn recap_summarises_day_and_hearth_once() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    srv.json(
        Method::PUT,
        "/api/v1/hero/settings",
        Some(&token),
        Some(json!({ "enable_hp_penalty": true })),
    )
    .await;
    srv.sql_exec("UPDATE rpg_profiles SET hp = 50").await;

    for _ in 0..2 {
        srv.json(
            Method::POST,
            "/api/v1/diary/quick-add",
            Some(&token),
            Some(json!({ "logged_date": DATE, "meal_slot": "lunch", "kcal": 300.0 })),
        )
        .await;
    }
    let daily = create_task(&srv, &token, "daily").await;
    toggle(&srv, &token, &daily).await;
    let good = create_habit(&srv, &token, "positive").await;
    score(&srv, &token, &good, "up", "up-1").await;
    let bad = create_habit(&srv, &token, "negative").await;
    score(&srv, &token, &bad, "down", "down-1").await;
    assert_eq!(srv.sql_i64("SELECT hp FROM rpg_profiles").await, 45);

    let recap = srv
        .json(
            Method::GET,
            &format!("/api/v1/hero/recap/{DATE}?today={DATE}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(recap["date"], DATE);
    assert_eq!(recap["kcal"], 600.0);
    assert_eq!(recap["quests_completed"], 2);
    let xp = srv
        .sql_i64(&format!(
            "SELECT SUM(xp) FROM reward_events WHERE occurred_on = '{DATE}' AND reversed_at IS NULL"
        ))
        .await;
    assert_eq!(recap["xp_earned"], xp);
    assert_eq!(recap["boss_damage"], 22);
    assert_eq!(recap["workout_status"], "none");
    assert_eq!(recap["hearth_claimed"], false);
    assert!(recap["note"].is_null());

    let claim = srv
        .json(
            Method::POST,
            &format!("/api/v1/hero/recap/{DATE}/hearth"),
            Some(&token),
            Some(json!({ "today": DATE })),
        )
        .await;
    assert_eq!(claim["rpg"]["xp_delta"], 20);
    assert_eq!(claim["rpg"]["hp_delta"], 4);
    assert_eq!(claim["recap"]["hearth_claimed"], true);
    assert_eq!(claim["recap"]["xp_earned"], xp + 20);

    let second = srv
        .json(
            Method::POST,
            &format!("/api/v1/hero/recap/{DATE}/hearth"),
            Some(&token),
            Some(json!({ "today": DATE })),
        )
        .await;
    assert!(second["rpg"].is_null(), "{second}");
    assert_eq!(srv.sql_i64("SELECT hp FROM rpg_profiles").await, 49);

    srv.json(
        Method::PUT,
        &format!("/api/v1/hero/recap/{DATE}"),
        Some(&token),
        Some(json!({ "note": "  A quiet, good day.  " })),
    )
    .await;
    let after = srv
        .json(
            Method::GET,
            &format!("/api/v1/hero/recap/{DATE}?today={DATE}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(after["note"], "A quiet, good day.");
    assert_eq!(after["hearth_claimed"], true);
}

#[tokio::test]
async fn hearth_only_today_or_yesterday_and_note_limit() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    let (status, _) = srv
        .req(
            Method::POST,
            "/api/v1/hero/recap/2026-12-13/hearth",
            Some(&token),
            Some(json!({ "today": DATE })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = srv
        .req(
            Method::POST,
            "/api/v1/hero/recap/2026-12-17/hearth",
            Some(&token),
            Some(json!({ "today": DATE })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = srv
        .req(
            Method::POST,
            "/api/v1/hero/recap/2026-12-15/hearth",
            Some(&token),
            Some(json!({ "today": DATE })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let ok = "é".repeat(280);
    let (status, _) = srv
        .req(
            Method::PUT,
            &format!("/api/v1/hero/recap/{DATE}"),
            Some(&token),
            Some(json!({ "note": ok })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = srv
        .req(
            Method::PUT,
            &format!("/api/v1/hero/recap/{DATE}"),
            Some(&token),
            Some(json!({ "note": "x".repeat(281) })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn ensure_week_boss_normalises_to_monday() {
    let srv = TestServer::new().await;
    let (_token, _) = srv.register_admin("rine", "supersecurepass").await;
    let uid = srv.user_id("rine").await;

    let sunday = ledger::ensure_week_boss(&srv.pool, &uid, "2026-12-20")
        .await
        .unwrap();
    let monday = ledger::ensure_week_boss(&srv.pool, &uid, WEEK)
        .await
        .unwrap();
    assert_eq!(sunday, monday);
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM weekly_bosses").await, 1);
    assert_eq!(
        srv.sql_text("SELECT week_start FROM weekly_bosses").await,
        WEEK
    );
}

#[tokio::test]
async fn recap_budget_matches_diary_summary_with_exercise() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    srv.json(
        Method::PUT,
        "/api/v1/profile",
        Some(&token),
        Some(json!({
            "sex": "male",
            "age_years": 26,
            "height_cm": 172.0,
            "current_weight_kg": 80.0,
            "activity_level": "moderately_active",
            "goal_type": "lose",
            "weekly_rate_kg": 0.4,
            "macro_preset": "evidence_based",
            "custom_macros": null,
            "include_exercise_in_budget": true,
            "unit_system": "metric"
        })),
    )
    .await;
    srv.json(
        Method::POST,
        "/api/v1/diary/quick-add",
        Some(&token),
        Some(json!({ "logged_date": DATE, "meal_slot": "lunch", "kcal": 700.0 })),
    )
    .await;
    srv.json(
        Method::POST,
        "/api/v1/exercise/entries",
        Some(&token),
        Some(json!({
            "logged_date": DATE,
            "activity_name": "Walk",
            "duration_min": 30.0,
            "calories_burned": 250.0
        })),
    )
    .await;

    let day = srv
        .json(
            Method::GET,
            &format!("/api/v1/diary/{DATE}"),
            Some(&token),
            None,
        )
        .await;
    let summary = &day["summary"];
    assert_eq!(summary["exercise_kcal"], 250.0);
    let recap = srv
        .json(
            Method::GET,
            &format!("/api/v1/hero/recap/{DATE}?today={DATE}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(recap["kcal"], summary["food_kcal"]);
    assert_eq!(recap["kcal"], 700.0);
    assert_eq!(recap["target_kcal"], summary["effective_goal_kcal"]);
    assert!(recap["target_kcal"].as_f64().unwrap() > 250.0);
}

#[tokio::test]
async fn blank_today_means_the_server_date() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    for uri in [
        format!("/api/v1/hero/recap/{DATE}?today="),
        "/api/v1/hero/boss?date=".to_string(),
    ] {
        let (status, body) = srv.req(Method::GET, &uri, Some(&token), None).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    }
}

#[tokio::test]
async fn defeated_boss_stays_defeated_after_a_reversal() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let mut ids = Vec::new();
    for _ in 0..34 {
        let id = create_task(&srv, &token, "todo").await;
        toggle(&srv, &token, &id).await;
        ids.push(id);
    }
    assert!(!boss(&srv, &token).await["defeated_at"].is_null());

    // Undoing two to-dos lowers the week's summed damage below the boss's HP.
    for id in &ids[..2] {
        srv.json(
            Method::POST,
            &format!("/api/v1/tasks/{id}/toggle"),
            Some(&token),
            Some(json!({ "date": DATE, "completed": false })),
        )
        .await;
    }
    let b = boss(&srv, &token).await;
    assert!(!b["defeated_at"].is_null(), "{b}");
    assert_eq!(b["damage"], b["max_hp"], "{b}");
    assert_eq!(b["hp_remaining"], 0, "{b}");
}

async fn buy(srv: &TestServer, token: &str, item_id: &str, equip: bool) -> (StatusCode, Value) {
    srv.req(
        Method::POST,
        "/api/v1/hero/shop/buy",
        Some(token),
        Some(json!({ "item_id": item_id, "equip": equip })),
    )
    .await
}

#[tokio::test]
async fn shop_buy_spends_and_unlocks_once() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    srv.json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await;
    let uid = srv.user_id("rine").await;
    srv.sql_exec(&format!(
        "UPDATE rpg_profiles SET coins = 100 WHERE user_id = '{uid}'"
    ))
    .await;

    let (status, body) = buy(&srv, &token, "salakot", true).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["coins"], 80, "{body}");
    assert_eq!(body["hat"], "salakot", "{body}");
    assert!(
        body["unlocked_items"]
            .as_array()
            .unwrap()
            .contains(&json!("salakot")),
        "{body}"
    );

    let (status, body) = buy(&srv, &token, "salakot", true).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        srv.sql_i64(&format!(
            "SELECT coins FROM rpg_profiles WHERE user_id = '{uid}'"
        ))
        .await,
        80
    );

    srv.sql_exec(&format!(
        "UPDATE rpg_profiles SET coins = 5 WHERE user_id = '{uid}'"
    ))
    .await;
    let (status, body) = buy(&srv, &token, "straw_hat", false).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .starts_with("not enough coins"),
        "{body}"
    );
    let (status, body) = buy(&srv, &token, "no_such_item", false).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shop_buy_keeps_rewards_landing_concurrently() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    srv.json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await;
    let uid = srv.user_id("rine").await;
    // Level 50 needs 2550 xp, so six habit rewards (60 xp) cannot level up and add bonus coins.
    srv.sql_exec(&format!(
        "UPDATE rpg_profiles SET level = 50, xp = 0, coins = 1000 WHERE user_id = '{uid}'"
    ))
    .await;
    let habit = create_habit(&srv, &token, "positive").await;

    let scores = async {
        for n in 0..6 {
            score(&srv, &token, &habit, "up", &format!("log-{n}")).await;
        }
    };
    let ((hat_status, hat_body), (straw_status, straw_body), ()) = tokio::join!(
        buy(&srv, &token, "salakot", false),
        buy(&srv, &token, "straw_hat", false),
        scores,
    );
    assert_eq!(hat_status, StatusCode::OK, "{hat_body}");
    assert_eq!(straw_status, StatusCode::OK, "{straw_body}");

    let profile = srv
        .json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await["profile"]
        .clone();
    assert_eq!(profile["coins"], 1000 - 20 - 25 + 6 * 4, "{profile}");
    let unlocked = profile["unlocked_items"].as_array().unwrap();
    assert!(unlocked.contains(&json!("salakot")), "{profile}");
    assert!(unlocked.contains(&json!("straw_hat")), "{profile}");
}

#[tokio::test]
async fn hero_name_limit_counts_characters_not_bytes() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    srv.json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await;

    // 40 CJK characters are 120 bytes: still within the 40-character limit.
    let cjk: String = "勇".repeat(40);
    for path in ["/api/v1/hero/avatar", "/api/v1/hero/settings"] {
        let (status, body) = srv
            .req(
                Method::PUT,
                path,
                Some(&token),
                Some(json!({ "hero_name": cjk })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        assert_eq!(body["hero_name"], cjk.as_str(), "{path}: {body}");

        let (status, body) = srv
            .req(
                Method::PUT,
                path,
                Some(&token),
                Some(json!({ "hero_name": "勇".repeat(41) })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {body}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shop_concurrent_double_buy_of_one_item_charges_once() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    srv.json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await;
    let uid = srv.user_id("rine").await;
    srv.sql_exec(&format!(
        "UPDATE rpg_profiles SET coins = 100 WHERE user_id = '{uid}'"
    ))
    .await;

    let ((a, a_body), (b, b_body)) = tokio::join!(
        buy(&srv, &token, "salakot", false),
        buy(&srv, &token, "salakot", false),
    );
    let mut statuses = [a, b];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::CONFLICT],
        "{a_body} {b_body}"
    );
    assert_eq!(
        srv.sql_i64(&format!(
            "SELECT coins FROM rpg_profiles WHERE user_id = '{uid}'"
        ))
        .await,
        80
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shop_concurrent_buys_never_overspend() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    srv.json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await;
    let uid = srv.user_id("rine").await;
    // Enough for either hat (20 and 25 gold), not for both.
    srv.sql_exec(&format!(
        "UPDATE rpg_profiles SET coins = 30 WHERE user_id = '{uid}'"
    ))
    .await;

    let ((a, a_body), (b, b_body)) = tokio::join!(
        buy(&srv, &token, "salakot", false),
        buy(&srv, &token, "straw_hat", false),
    );
    let ok = [a, b].iter().filter(|s| **s == StatusCode::OK).count();
    assert_eq!(ok, 1, "{a_body} {b_body}");
    assert!(
        [a, b].contains(&StatusCode::BAD_REQUEST),
        "{a_body} {b_body}"
    );
    let coins = srv
        .sql_i64(&format!(
            "SELECT coins FROM rpg_profiles WHERE user_id = '{uid}'"
        ))
        .await;
    assert!(coins == 10 || coins == 5, "coins {coins}");
    let unlocked = srv
        .json(Method::GET, "/api/v1/hero", Some(&token), None)
        .await["profile"]["unlocked_items"]
        .clone();
    let bought = ["salakot", "straw_hat"]
        .iter()
        .filter(|id| unlocked.as_array().unwrap().contains(&json!(id)))
        .count();
    assert_eq!(bought, 1, "{unlocked}");
}
