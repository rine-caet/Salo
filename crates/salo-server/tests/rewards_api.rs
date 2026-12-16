//! Reward ledger: idempotent awards, reversals, caps and boss damage through the real routes.

mod common;

use axum::http::{Method, StatusCode};
use common::TestServer;
use salo_core::{boss_for_week, RewardKind};
use salo_server::ledger;
use serde_json::{json, Value};

const DATE: &str = "2026-12-16";

async fn hero(srv: &TestServer, token: &str) -> (i64, i64) {
    let body = srv
        .json(Method::GET, "/api/v1/hero", Some(token), None)
        .await;
    (
        body["profile"]["xp"].as_i64().unwrap(),
        body["profile"]["coins"].as_i64().unwrap(),
    )
}

async fn create_task(srv: &TestServer, token: &str, kind: &str) -> String {
    let body = srv
        .json(
            Method::POST,
            "/api/v1/tasks",
            Some(token),
            Some(json!({ "kind": kind, "title": "Sweep the cottage" })),
        )
        .await;
    body["id"].as_str().unwrap().to_string()
}

async fn toggle(srv: &TestServer, token: &str, id: &str, date: &str, completed: bool) -> Value {
    srv.json(
        Method::POST,
        &format!("/api/v1/tasks/{id}/toggle"),
        Some(token),
        Some(json!({ "date": date, "completed": completed })),
    )
    .await
}

async fn quick_add(srv: &TestServer, token: &str, date: &str) -> String {
    let body = srv
        .json(
            Method::POST,
            "/api/v1/diary/quick-add",
            Some(token),
            Some(json!({ "logged_date": date, "meal_slot": "lunch", "kcal": 300.0 })),
        )
        .await;
    body["id"].as_str().unwrap().to_string()
}

async fn score(
    srv: &TestServer,
    token: &str,
    habit_id: &str,
    direction: &str,
    log_id: &str,
) -> Value {
    srv.json(
        Method::POST,
        &format!("/api/v1/habits/{habit_id}/score"),
        Some(token),
        Some(json!({ "direction": direction, "date": DATE, "client_log_id": log_id })),
    )
    .await
}

async fn active_boss_damage(srv: &TestServer) -> i64 {
    srv.sql_i64("SELECT COALESCE(SUM(boss_damage),0) FROM reward_events WHERE reversed_at IS NULL")
        .await
}

#[tokio::test]
async fn todo_toggle_cannot_farm_xp() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let (xp0, coins0) = hero(&srv, &token).await;

    let id = create_task(&srv, &token, "todo").await;
    for done in [true, false, true] {
        toggle(&srv, &token, &id, DATE, done).await;
    }

    let (xp, coins) = hero(&srv, &token).await;
    assert_eq!((xp - xp0, coins - coins0), (20, 8));
}

#[tokio::test]
async fn daily_toggle_same_date_once() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let (xp0, _) = hero(&srv, &token).await;

    let id = create_task(&srv, &token, "daily").await;
    for done in [true, false, true] {
        toggle(&srv, &token, &id, DATE, done).await;
    }
    assert_eq!(hero(&srv, &token).await.0 - xp0, 15);

    toggle(&srv, &token, &id, "2026-12-17", true).await;
    assert_eq!(hero(&srv, &token).await.0 - xp0, 30);
}

#[tokio::test]
async fn meal_cap_and_delete_reverses() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let (xp0, _) = hero(&srv, &token).await;

    let mut ids = Vec::new();
    for _ in 0..5 {
        ids.push(quick_add(&srv, &token, DATE).await);
    }
    assert_eq!(hero(&srv, &token).await.0 - xp0, 20);

    srv.json(
        Method::DELETE,
        &format!("/api/v1/diary/entries/{}", ids[0]),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(hero(&srv, &token).await.0 - xp0, 15);

    quick_add(&srv, &token, DATE).await;
    assert_eq!(hero(&srv, &token).await.0 - xp0, 20);
}

#[tokio::test]
async fn boss_damage_accumulates_and_reverses() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    let id = create_task(&srv, &token, "todo").await;
    toggle(&srv, &token, &id, DATE, true).await;
    assert_eq!(active_boss_damage(&srv).await, 15);

    toggle(&srv, &token, &id, DATE, false).await;
    assert_eq!(active_boss_damage(&srv).await, 0);
}

#[tokio::test]
async fn uncompleting_an_unrewarded_todo_is_harmless() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let (xp0, _) = hero(&srv, &token).await;

    let id = create_task(&srv, &token, "todo").await;
    let res = toggle(&srv, &token, &id, DATE, false).await;
    assert!(res["rpg"].is_null(), "nothing to reverse: {res}");

    // A to-do completed before the ledger existed has no event to reverse.
    srv.sql_exec(&format!("UPDATE tasks SET completed = 1 WHERE id = '{id}'"))
        .await;
    let (status, res) = srv
        .req(
            Method::POST,
            &format!("/api/v1/tasks/{id}/toggle"),
            Some(&token),
            Some(json!({ "date": DATE, "completed": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    assert!(res["rpg"].is_null(), "nothing to reverse: {res}");
    assert_eq!(hero(&srv, &token).await.0, xp0);
}

#[tokio::test]
async fn habit_scores_award_once_per_log_and_penalise_down() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let (xp0, _) = hero(&srv, &token).await;

    let habit = srv
        .json(
            Method::POST,
            "/api/v1/habits",
            Some(&token),
            Some(json!({ "title": "Stretch" })),
        )
        .await;
    let habit_id = habit["id"].as_str().unwrap();

    let first = score(&srv, &token, habit_id, "up", "log-up-1").await;
    assert_eq!(first["rpg"]["xp_delta"], 10);
    let replay = score(&srv, &token, habit_id, "up", "log-up-1").await;
    assert_eq!(replay["rpg"]["xp_delta"], 0);
    assert_eq!(hero(&srv, &token).await.0 - xp0, 10);

    let down = score(&srv, &token, habit_id, "down", "log-down-1").await;
    assert_eq!(down["rpg"]["hp_delta"], -5);
    assert_eq!(
        srv.sql_i64("SELECT hp_delta FROM habit_logs WHERE id = 'log-down-1'")
            .await,
        -5
    );
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM reward_events WHERE event_key IN ('habit_up:log-up-1', 'habit_down:log-down-1')")
            .await,
        2
    );
}

#[tokio::test]
async fn sync_replays_award_once_and_deletes_reverse() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let (xp0, _) = hero(&srv, &token).await;
    let habit = srv
        .json(
            Method::POST,
            "/api/v1/habits",
            Some(&token),
            Some(json!({ "title": "Drink water" })),
        )
        .await;

    let exercise = |cid: &str| {
        json!({
            "op": "upsert_exercise", "client_uuid": cid, "logged_date": DATE,
            "activity_name": "Brisk Walking", "duration_min": 30.0, "calories_burned": 120.0
        })
    };
    let logs = json!({ "operations": [
        { "op": "quick_add_diary", "client_uuid": "qa-1", "logged_date": DATE,
          "meal_slot": "snack", "kcal": 200.0 },
        exercise("ex-1"), exercise("ex-2"), exercise("ex-3"),
        { "op": "score_habit", "id": habit["id"], "direction": "up", "date": DATE,
          "client_log_id": "hl-1" }
    ]});
    for _ in 0..2 {
        let res = srv
            .json(
                Method::POST,
                "/api/v1/sync/batch",
                Some(&token),
                Some(logs.clone()),
            )
            .await;
        assert_eq!(res["errors"], json!([]), "{res}");
    }
    // One meal (5) + cardio capped at two (2 × 15) + one habit (10).
    assert_eq!(hero(&srv, &token).await.0 - xp0, 45);

    let deletes = json!({ "operations": [
        { "op": "delete_diary", "id": "qa-1" },
        { "op": "delete_exercise", "id": "ex-1" }
    ]});
    for _ in 0..2 {
        srv.json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&token),
            Some(deletes.clone()),
        )
        .await;
    }
    assert_eq!(hero(&srv, &token).await.0 - xp0, 25);

    // The HTTP exercise delete reverses too.
    let ex2: String = srv
        .sql_text("SELECT id FROM exercise_entries WHERE client_uuid = 'ex-2'")
        .await;
    srv.json(
        Method::DELETE,
        &format!("/api/v1/exercise/entries/{ex2}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(hero(&srv, &token).await.0 - xp0, 10);
}

#[tokio::test]
async fn boss_defeated_once_per_week() {
    let srv = TestServer::new().await;
    srv.register_admin("rine", "supersecurepass").await;
    let uid = srv.user_id("rine").await;
    let week = "2026-12-14";

    // 34 to-dos × 15 damage = 510 ≥ 500: the 34th blow defeats the boss.
    let mut last = None;
    for i in 0..34 {
        last = ledger::award(&srv.pool, &uid, RewardKind::Todo, &format!("t{i}"), DATE)
            .await
            .unwrap();
    }
    let killing_blow = last.expect("34th to-do awarded");
    assert!(killing_blow.coins_delta >= 8 + 120, "{killing_blow:?}");
    assert_eq!(
        ledger::week_damage(&srv.pool, &uid, week).await.unwrap(),
        510
    );
    let (boss_key, max_hp, defeated_at) = ledger::ensure_week_boss(&srv.pool, &uid, week)
        .await
        .unwrap();
    assert_eq!(boss_key, boss_for_week(week).key);
    assert_eq!(max_hp, 500);
    assert!(defeated_at.is_some());
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM boss_badges").await, 1);
    let boss_rewards = "SELECT COUNT(*) FROM reward_events \
        WHERE event_key = 'boss_reward:2026-12-14' AND coins = 120 AND reversed_at IS NULL";
    assert_eq!(srv.sql_i64(boss_rewards).await, 1);

    // Damage after the defeat does not count; reversing earlier damage keeps the defeat.
    ledger::award(&srv.pool, &uid, RewardKind::Todo, "t34", DATE)
        .await
        .unwrap();
    assert_eq!(
        ledger::week_damage(&srv.pool, &uid, week).await.unwrap(),
        510
    );
    ledger::reverse(&srv.pool, &uid, RewardKind::Todo, "t0")
        .await
        .unwrap();
    assert_eq!(
        ledger::week_damage(&srv.pool, &uid, week).await.unwrap(),
        495
    );
    ledger::award(&srv.pool, &uid, RewardKind::Todo, "t35", DATE)
        .await
        .unwrap();
    assert_eq!(
        ledger::week_damage(&srv.pool, &uid, week).await.unwrap(),
        495
    );
    assert!(ledger::ensure_week_boss(&srv.pool, &uid, week)
        .await
        .unwrap()
        .2
        .is_some());
    assert_eq!(srv.sql_i64(boss_rewards).await, 1);
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM boss_badges").await, 1);

    // 35 to-dos active (t1..t35), 33 of them before the defeat dealt damage.
    assert_eq!(
        ledger::day_totals(&srv.pool, &uid, DATE).await.unwrap(),
        (35 * 20, 33 * 15)
    );

    // Next week brings a fresh, undefeated boss.
    ledger::award(&srv.pool, &uid, RewardKind::Todo, "t36", "2026-12-21")
        .await
        .unwrap();
    assert_eq!(
        ledger::week_damage(&srv.pool, &uid, "2026-12-21")
            .await
            .unwrap(),
        15
    );
    let (next_key, _, next_defeated) = ledger::ensure_week_boss(&srv.pool, &uid, "2026-12-21")
        .await
        .unwrap();
    assert_ne!(next_key, boss_key);
    assert!(next_defeated.is_none());
}

#[tokio::test]
async fn hp_events_store_and_reverse_the_applied_hp() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let uid = srv.user_id("rine").await;
    hero(&srv, &token).await; // creates the profile row
    let hp = || srv.sql_i64("SELECT hp FROM rpg_profiles");

    // A heal capped at max HP stores (and later takes back) only what it healed.
    srv.sql_exec("UPDATE rpg_profiles SET hp = 48").await;
    ledger::award(&srv.pool, &uid, RewardKind::Hearth, DATE, DATE)
        .await
        .unwrap();
    assert_eq!(hp().await, 50);
    assert_eq!(
        srv.sql_i64("SELECT hp FROM reward_events WHERE event_key = 'hearth:2026-12-16'")
            .await,
        2
    );
    ledger::reverse(&srv.pool, &uid, RewardKind::Hearth, DATE)
        .await
        .unwrap();
    assert_eq!(hp().await, 48);

    // Damage clamped at 0 is restored exactly.
    srv.sql_exec("UPDATE rpg_profiles SET hp = 3").await;
    ledger::award(&srv.pool, &uid, RewardKind::HabitDown, "d1", DATE)
        .await
        .unwrap();
    assert_eq!(hp().await, 0);
    ledger::reverse(&srv.pool, &uid, RewardKind::HabitDown, "d1")
        .await
        .unwrap();
    assert_eq!(hp().await, 3);

    // With the HP penalty off, a habit `−` costs nothing.
    srv.sql_exec("UPDATE rpg_profiles SET hp = 30, enable_hp_penalty = 0")
        .await;
    let off = ledger::award(&srv.pool, &uid, RewardKind::HabitDown, "d2", DATE)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((off.hp, off.hp_delta), (30, 0));

    // A level-up's full heal, like its bonus coins, is not part of the event.
    srv.sql_exec("UPDATE rpg_profiles SET level = 1, xp = 95, hp = 30")
        .await;
    let up = ledger::award(&srv.pool, &uid, RewardKind::Todo, "lvl", DATE)
        .await
        .unwrap()
        .unwrap();
    assert!(up.leveled_up);
    assert_eq!(up.hp, 50);
    assert_eq!(
        srv.sql_i64("SELECT hp FROM reward_events WHERE event_key = 'todo:lvl'")
            .await,
        0
    );
    let back = ledger::reverse(&srv.pool, &uid, RewardKind::Todo, "lvl")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((back.level, back.hp, back.xp), (2, 50, 0));
}

#[tokio::test]
async fn replayed_create_of_a_deleted_entry_stays_reversed() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let (xp0, _) = hero(&srv, &token).await;
    let create = json!({ "operations": [
        { "op": "quick_add_diary", "client_uuid": "qa-1", "logged_date": DATE,
          "meal_slot": "snack", "kcal": 200.0 }
    ]});
    let sync = |body: Value| srv.json(Method::POST, "/api/v1/sync/batch", Some(&token), Some(body));
    sync(create.clone()).await;
    assert_eq!(hero(&srv, &token).await.0 - xp0, 5);
    sync(json!({ "operations": [{ "op": "delete_diary", "id": "qa-1" }] })).await;
    assert_eq!(hero(&srv, &token).await.0 - xp0, 0);

    let res = sync(create).await;
    assert_eq!(res["skipped_duplicates"], 1, "{res}");
    assert_eq!(hero(&srv, &token).await.0 - xp0, 0);
    assert_eq!(
        srv.sql_i64(
            "SELECT COUNT(*) FROM reward_events WHERE kind = 'meal' AND reversed_at IS NULL"
        )
        .await,
        0
    );
}

/// Each write below committed but its reward call did not run; the client's retry settles it.
#[tokio::test]
async fn diary_retries_settle_lost_rewards() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let uid = srv.user_id("rine").await;
    let (xp0, _) = hero(&srv, &token).await;

    // A create whose insert committed: the retry, a duplicate, awards it.
    srv.sql_exec(&format!(
        "INSERT INTO diary_entries (id, client_uuid, user_id, logged_date, meal_slot, food_name_snapshot, \
         food_source_snapshot, portion_label, amount, gram_weight, snapshot_kcal, snapshot_protein, \
         snapshot_carbs, snapshot_fat, snapshot_fiber, snapshot_sugar, snapshot_sodium_mg, created_at) \
         VALUES ('d-lost', 'qa-lost', '{uid}', '{DATE}', 'lunch', 'Quick Add', 'quick_add', 'Quick Add', \
         1, 0, 300, 0, 0, 0, 0, 0, 0, '2026-12-16T08:00:00+00:00')"
    ))
    .await;
    let retried = srv
        .json(
            Method::POST,
            "/api/v1/diary/quick-add",
            Some(&token),
            Some(
                json!({ "client_uuid": "qa-lost", "logged_date": DATE, "meal_slot": "lunch",
                         "kcal": 300.0 }),
            ),
        )
        .await;
    assert_eq!(retried["id"], "d-lost");
    assert_eq!(hero(&srv, &token).await.0 - xp0, 5);

    // A delete whose soft-delete committed: the retry still answers 404 and reverses.
    srv.sql_exec(
        "UPDATE diary_entries SET deleted_at = '2026-12-16T09:00:00+00:00' WHERE id = 'd-lost'",
    )
    .await;
    let (status, _) = srv
        .req(
            Method::DELETE,
            "/api/v1/diary/entries/qa-lost",
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(hero(&srv, &token).await.0 - xp0, 0);

    // The same for cardio.
    let walk = srv
        .json(
            Method::POST,
            "/api/v1/exercise/entries",
            Some(&token),
            Some(
                json!({ "logged_date": DATE, "activity_name": "Walk", "duration_min": 30.0,
                         "calories_burned": 120.0 }),
            ),
        )
        .await;
    assert_eq!(hero(&srv, &token).await.0 - xp0, 15);
    let walk_id = walk["id"].as_str().unwrap();
    srv.sql_exec(&format!(
        "UPDATE exercise_entries SET deleted_at = '2026-12-16T09:00:00+00:00' WHERE id = '{walk_id}'"
    ))
    .await;
    let (status, _) = srv
        .req(
            Method::DELETE,
            &format!("/api/v1/exercise/entries/{walk_id}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(hero(&srv, &token).await.0 - xp0, 0);
}
