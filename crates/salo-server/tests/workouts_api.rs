mod common;

use axum::http::Method;
use common::TestServer;
use salo_server::routes::workouts::resolve_day_plan;
use serde_json::{json, Value};

fn ex(name: &str) -> Value {
    json!({ "name": name, "target_sets": 3, "target_reps": 8, "weight_kg": 40.0, "rest_sec": 90 })
}

async fn create(srv: &TestServer, tok: &str, name: &str, weekdays: Value, today: &str) -> Value {
    srv.json(
        Method::POST,
        "/api/v1/workouts/routines",
        Some(tok),
        Some(json!({ "name": name, "weekdays": weekdays, "exercises": [ex("Squat")], "today": today })),
    )
    .await
}

#[tokio::test]
async fn routine_crud_and_order() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let push = srv
        .json(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(json!({
                "name": "Push Day", "weekdays": [4, 1, 1],
                "exercises": [ex("Bench"), ex("OHP"), ex("Dips")],
                "today": "2026-12-01"
            })),
        )
        .await;
    assert_eq!(push["weekdays"], json!([1, 4]));
    assert_eq!(push["exercises"].as_array().unwrap().len(), 3);
    assert_eq!(push["exercises"][2]["position"], 2);
    let pull = create(&srv, &tok, "Pull Day", json!([2, 5]), "2026-12-01").await;
    let push_id = push["id"].as_str().unwrap();
    let pull_id = pull["id"].as_str().unwrap();

    // Order follows PUT order.
    srv.json(
        Method::PUT,
        "/api/v1/workouts/routines/order",
        Some(&tok),
        Some(json!({ "ids": [pull_id, push_id] })),
    )
    .await;
    let list = srv
        .json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None)
        .await;
    assert_eq!(list[0]["id"], pull_id);
    assert_eq!(list[1]["id"], push_id);

    // Unknown id in order -> 404, nothing changes.
    let (st, _) = srv
        .req(
            Method::PUT,
            "/api/v1/workouts/routines/order",
            Some(&tok),
            Some(json!({ "ids": [push_id, "nope"] })),
        )
        .await;
    assert_eq!(st.as_u16(), 404);
    let list = srv
        .json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None)
        .await;
    assert_eq!(list[0]["id"], pull_id);

    // Update keeps ids passed, drops missing, inserts new.
    let ids: Vec<String> = push["exercises"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_string())
        .collect();
    let updated = srv
        .json(
            Method::PUT,
            &format!("/api/v1/workouts/routines/{push_id}"),
            Some(&tok),
            Some(json!({
                "exercises": [
                    { "id": ids[2], "name": "Dips+", "target_sets": 4, "target_reps": 10, "weight_kg": 0.0, "rest_sec": 60 },
                    ex("Flyes"),
                    { "id": ids[0], "name": "Bench", "target_sets": 5, "target_reps": 5, "weight_kg": 60.0, "rest_sec": 120 }
                ]
            })),
        )
        .await;
    let exs = updated["exercises"].as_array().unwrap();
    assert_eq!(exs.len(), 3);
    assert_eq!(exs[0]["id"], ids[2]);
    assert_eq!(exs[0]["name"], "Dips+");
    assert_eq!(exs[0]["position"], 0);
    assert_eq!(exs[2]["id"], ids[0]);
    assert_eq!(exs[2]["target_sets"], 5);
    assert!(!ids.contains(&exs[1]["id"].as_str().unwrap().to_string()));
    assert_eq!(
        srv.sql_i64(&format!(
            "SELECT COUNT(*) FROM workout_routine_exercises WHERE id = '{}'",
            ids[1]
        ))
        .await,
        0
    );

    // Validation.
    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(json!({ "name": "", "weekdays": [], "exercises": [] })),
        )
        .await;
    assert_eq!(st.as_u16(), 400);

    // Idempotent create by id.
    let again = srv
        .json(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(json!({ "id": push_id, "name": "Other", "weekdays": [], "exercises": [] })),
        )
        .await;
    assert_eq!(again["name"], "Push Day");

    // Delete hides from list.
    srv.json(
        Method::DELETE,
        &format!("/api/v1/workouts/routines/{push_id}?today=2026-12-16"),
        Some(&tok),
        None,
    )
    .await;
    let list = srv
        .json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let (st, _) = srv
        .req(
            Method::PUT,
            &format!("/api/v1/workouts/routines/{push_id}"),
            Some(&tok),
            Some(json!({ "name": "x" })),
        )
        .await;
    assert_eq!(st.as_u16(), 404);
}

#[tokio::test]
async fn schedule_change_keeps_past_days() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let uid = srv.user_id("alice").await;
    let push = create(&srv, &tok, "Push Day", json!([1]), "2026-12-01").await;
    let id = push["id"].as_str().unwrap();
    let updated = srv
        .json(
            Method::PUT,
            &format!("/api/v1/workouts/routines/{id}"),
            Some(&tok),
            Some(json!({ "weekdays": [2], "today": "2026-12-16" })),
        )
        .await;
    assert_eq!(updated["weekdays"], json!([2]));
    assert_eq!(updated["schedule_history"].as_array().unwrap().len(), 2);

    let p = |d: &'static str| {
        let pool = srv.pool.clone();
        let uid = uid.clone();
        async move { resolve_day_plan(&pool, &uid, d).await.unwrap() }
    };
    assert_eq!(
        p("2026-12-14").await.routine_name.as_deref(),
        Some("Push Day")
    );
    assert_eq!(p("2026-12-15").await.kind, "none");
    assert_eq!(p("2026-12-22").await.kind, "routine");
    assert_eq!(p("2026-12-21").await.kind, "none");
    assert_eq!(p("2026-12-21").await.source, "none");

    // A second change the same day replaces the row.
    srv.json(
        Method::PUT,
        &format!("/api/v1/workouts/routines/{id}"),
        Some(&tok),
        Some(json!({ "weekdays": [3], "today": "2026-12-16" })),
    )
    .await;
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_routine_schedules")
            .await,
        2
    );
}

#[tokio::test]
async fn override_rest_swap_reset() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let uid = srv.user_id("alice").await;
    create(&srv, &tok, "Push Day", json!([1]), "2026-12-01").await;

    srv.json(
        Method::PUT,
        "/api/v1/workouts/overrides/2026-12-14",
        Some(&tok),
        Some(json!({ "kind": "rest" })),
    )
    .await;
    let mon = resolve_day_plan(&srv.pool, &uid, "2026-12-14")
        .await
        .unwrap();
    assert_eq!(
        (mon.kind.as_str(), mon.source.as_str()),
        ("rest", "override")
    );

    srv.json(
        Method::POST,
        "/api/v1/workouts/overrides/swap",
        Some(&tok),
        Some(json!({ "date_a": "2026-12-21", "date_b": "2026-12-23" })),
    )
    .await;
    let mon = resolve_day_plan(&srv.pool, &uid, "2026-12-21")
        .await
        .unwrap();
    assert_eq!(mon.kind, "rest");
    assert_eq!(mon.swapped_with_date.as_deref(), Some("2026-12-23"));
    let wed = resolve_day_plan(&srv.pool, &uid, "2026-12-23")
        .await
        .unwrap();
    assert_eq!(wed.kind, "routine");
    assert_eq!(wed.routine_name.as_deref(), Some("Push Day"));
    assert_eq!(wed.swapped_with_date.as_deref(), Some("2026-12-21"));

    srv.json(
        Method::DELETE,
        "/api/v1/workouts/overrides/2026-12-23",
        Some(&tok),
        None,
    )
    .await;
    let wed = resolve_day_plan(&srv.pool, &uid, "2026-12-23")
        .await
        .unwrap();
    assert_eq!(wed.kind, "none");

    let (st, _) = srv
        .req(
            Method::PUT,
            "/api/v1/workouts/overrides/not-a-date",
            Some(&tok),
            Some(json!({ "kind": "rest" })),
        )
        .await;
    assert_eq!(st.as_u16(), 400);
}

#[tokio::test]
async fn clash_flags_second_routine() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let uid = srv.user_id("alice").await;
    create(&srv, &tok, "A", json!([1]), "2026-12-01").await;
    create(&srv, &tok, "B", json!([1]), "2026-12-01").await;
    let plan = resolve_day_plan(&srv.pool, &uid, "2026-12-14")
        .await
        .unwrap();
    assert_eq!(plan.routine_name.as_deref(), Some("A"));
    assert!(plan.clash);
    assert_eq!(plan.source, "schedule");
}

#[tokio::test]
async fn deleted_routine_still_names_past_days() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let uid = srv.user_id("alice").await;
    let push = create(&srv, &tok, "Push Day", json!([1]), "2026-12-01").await;
    let id = push["id"].as_str().unwrap();
    srv.json(
        Method::PUT,
        "/api/v1/workouts/overrides/2026-12-28",
        Some(&tok),
        Some(json!({ "kind": "routine", "routine_id": id })),
    )
    .await;
    srv.json(
        Method::DELETE,
        &format!("/api/v1/workouts/routines/{id}?today=2026-12-16"),
        Some(&tok),
        None,
    )
    .await;
    let past = resolve_day_plan(&srv.pool, &uid, "2026-12-14")
        .await
        .unwrap();
    assert_eq!(past.routine_name.as_deref(), Some("Push Day"));
    assert_eq!(
        resolve_day_plan(&srv.pool, &uid, "2026-12-21")
            .await
            .unwrap()
            .kind,
        "none"
    );
    // Override pointing at the archived routine still names it.
    let ov = resolve_day_plan(&srv.pool, &uid, "2026-12-28")
        .await
        .unwrap();
    assert_eq!(ov.routine_name.as_deref(), Some("Push Day"));
    // New overrides on archived routines are 404.
    let (st, _) = srv
        .req(
            Method::PUT,
            "/api/v1/workouts/overrides/2027-01-04",
            Some(&tok),
            Some(json!({ "kind": "routine", "routine_id": id })),
        )
        .await;
    assert_eq!(st.as_u16(), 404);
}

#[tokio::test]
async fn later_dated_schedule_rows_do_not_survive_delete_or_update() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let uid = srv.user_id("alice").await;
    let push = create(&srv, &tok, "Push Day", json!([1]), "2026-12-01").await;
    let id = push["id"].as_str().unwrap();
    let srv_ref = &srv;
    let put = |body: Value| {
        let uri = format!("/api/v1/workouts/routines/{id}");
        let tok = tok.clone();
        async move {
            srv_ref
                .json(Method::PUT, &uri, Some(&tok), Some(body))
                .await
        }
    };
    // Update with a later-dated row, then an earlier-dated change wins.
    put(json!({ "weekdays": [2], "today": "2026-12-17" })).await;
    put(json!({ "weekdays": [3], "today": "2026-12-16" })).await;
    assert_eq!(
        srv.sql_i64(
            "SELECT COUNT(*) FROM workout_routine_schedules WHERE effective_from > '2026-12-16'"
        )
        .await,
        0
    );
    assert_eq!(
        resolve_day_plan(&srv.pool, &uid, "2026-12-23")
            .await
            .unwrap()
            .kind,
        "routine"
    );
    assert_eq!(
        resolve_day_plan(&srv.pool, &uid, "2026-12-22")
            .await
            .unwrap()
            .kind,
        "none"
    );

    // Delete with an earlier date than a later-dated row.
    put(json!({ "weekdays": [1], "today": "2026-12-17" })).await;
    srv.json(
        Method::DELETE,
        &format!("/api/v1/workouts/routines/{id}?today=2026-12-16"),
        Some(&tok),
        None,
    )
    .await;
    for d in ["2026-12-21", "2026-12-28", "2027-01-04"] {
        assert_eq!(
            resolve_day_plan(&srv.pool, &uid, d).await.unwrap().kind,
            "none",
            "{d}"
        );
    }
}

#[tokio::test]
async fn failed_create_leaves_no_routine_behind() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let other = create(&srv, &tok, "Mine", json!([1]), "2026-12-01").await;
    let taken = other["exercises"][0]["id"].as_str().unwrap();
    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(json!({
                "id": "r-new", "name": "Dup", "weekdays": [2],
                "exercises": [{ "id": taken, "name": "X", "target_sets": 3, "target_reps": 8, "weight_kg": 0.0, "rest_sec": 0 }],
                "today": "2026-12-01"
            })),
        )
        .await;
    assert_eq!(st.as_u16(), 409);
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_routines WHERE id = 'r-new'")
            .await,
        0
    );
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_routine_schedules WHERE routine_id = 'r-new'")
            .await,
        0
    );
}

// ---- Sessions, sets, starting weights, history ----

const TUESDAY: &str = "2026-12-15";
const NEXT_TUESDAY: &str = "2026-12-22";

/// Pull Day on Tuesdays with a 122.5 kg deadlift and a row.
async fn pull_day(srv: &TestServer, tok: &str) -> Value {
    srv.json(
        Method::POST,
        "/api/v1/workouts/routines",
        Some(tok),
        Some(json!({
            "name": "Pull Day", "weekdays": [2], "today": "2026-12-01",
            "exercises": [
                { "name": "Barbell Deadlift", "target_sets": 3, "target_reps": 5, "weight_kg": 122.5, "rest_sec": 180 },
                { "name": "Row", "target_sets": 3, "target_reps": 8, "weight_kg": 60.0, "rest_sec": 90 }
            ]
        })),
    )
    .await
}

async fn start(srv: &TestServer, tok: &str, date: &str) -> Value {
    srv.json(
        Method::POST,
        "/api/v1/workouts/sessions",
        Some(tok),
        Some(json!({ "date": date })),
    )
    .await
}

async fn log_set(
    srv: &TestServer,
    tok: &str,
    ex_id: &str,
    id: Option<&str>,
    kg: f64,
    reps: i64,
) -> Value {
    srv.json(
        Method::POST,
        &format!("/api/v1/workouts/session-exercises/{ex_id}/sets"),
        Some(tok),
        Some(json!({ "id": id, "weight_kg": kg, "reps": reps })),
    )
    .await
}

async fn xp(srv: &TestServer, tok: &str) -> i64 {
    srv.json(Method::GET, "/api/v1/hero", Some(tok), None).await["profile"]["xp"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn session_snapshot_and_preview() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let routine = pull_day(&srv, &tok).await;

    let day = srv
        .json(
            Method::GET,
            &format!("/api/v1/workouts/day/{TUESDAY}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(day["status"], "scheduled");
    assert_eq!(day["preview"][0]["weight_kg"], 122.5);
    assert!(day["session"].is_null());

    let session = start(&srv, &tok, TUESDAY).await;
    assert_eq!(session["status"], "in_progress");
    assert_eq!(session["routine_name"], "Pull Day");
    assert_eq!(session["exercises"][0]["weight_kg"], 122.5);

    // Editing the routine afterwards does not touch the session.
    let rid = routine["id"].as_str().unwrap();
    let ex_id = routine["exercises"][0]["id"].clone();
    srv.json(
        Method::PUT,
        &format!("/api/v1/workouts/routines/{rid}"),
        Some(&tok),
        Some(json!({ "exercises": [
            { "id": ex_id, "name": "Deadlift", "target_sets": 5, "target_reps": 3, "weight_kg": 140.0, "rest_sec": 60 }
        ], "today": "2026-12-14" })),
    )
    .await;
    let day = srv
        .json(
            Method::GET,
            &format!("/api/v1/workouts/day/{TUESDAY}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(day["status"], "in_progress");
    assert_eq!(day["session"]["exercises"].as_array().unwrap().len(), 2);
    assert_eq!(day["session"]["exercises"][0]["name"], "Barbell Deadlift");
    assert_eq!(day["session"]["exercises"][0]["weight_kg"], 122.5);
    assert!(day["preview"].as_array().unwrap().is_empty());

    // Starting again returns the same session, whatever id is sent.
    let again = srv
        .json(
            Method::POST,
            "/api/v1/workouts/sessions",
            Some(&tok),
            Some(json!({ "date": TUESDAY, "id": "other" })),
        )
        .await;
    assert_eq!(again["id"], session["id"]);

    // No plan -> "none"; rest plan -> "rest".
    let day = srv
        .json(
            Method::GET,
            "/api/v1/workouts/day/2026-12-16",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(day["status"], "none");
    srv.json(
        Method::PUT,
        "/api/v1/workouts/overrides/2026-12-17",
        Some(&tok),
        Some(json!({ "kind": "rest" })),
    )
    .await;
    let day = srv
        .json(
            Method::GET,
            "/api/v1/workouts/day/2026-12-17",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(day["status"], "rest");

    // A quick workout on a day without a plan is empty.
    let quick = start(&srv, &tok, "2026-12-16").await;
    assert_eq!(quick["routine_name"], "Quick workout");
    assert!(quick["exercises"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn starts_from_last_time() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let routine = pull_day(&srv, &tok).await;
    let rid = routine["id"].as_str().unwrap();
    let dead_id = routine["exercises"][0]["id"].as_str().unwrap().to_string();

    let session = start(&srv, &tok, TUESDAY).await;
    let ex = session["exercises"][0]["id"].as_str().unwrap();
    log_set(&srv, &tok, ex, None, 125.0, 5).await;
    log_set(&srv, &tok, ex, None, 125.0, 5).await;
    let sid = session["id"].as_str().unwrap();
    let done = srv
        .json(
            Method::POST,
            &format!("/api/v1/workouts/sessions/{sid}/done"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(
        done["weight_changes"],
        json!([{ "routine_exercise_id": dead_id, "name": "Barbell Deadlift", "old_kg": 122.5, "new_kg": 125.0 }])
    );

    let day = srv
        .json(
            Method::GET,
            &format!("/api/v1/workouts/day/{NEXT_TUESDAY}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(day["preview"][0]["weight_kg"], 125.0);
    // The row was never logged: it keeps the routine weight.
    assert_eq!(day["preview"][1]["weight_kg"], 60.0);

    srv.json(
        Method::POST,
        &format!("/api/v1/workouts/sessions/{sid}/save-weights"),
        Some(&tok),
        Some(json!({ "changes": [{ "routine_exercise_id": dead_id, "weight_kg": 125.0 }] })),
    )
    .await;
    let list = srv
        .json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None)
        .await;
    assert_eq!(list[0]["id"], rid);
    assert_eq!(list[0]["exercises"][0]["weight_kg"], 125.0);

    // Done again: idempotent, no reward, and no more changes to offer.
    let again = srv
        .json(
            Method::POST,
            &format!("/api/v1/workouts/sessions/{sid}/done"),
            Some(&tok),
            None,
        )
        .await;
    assert!(again["rpg"].is_null());
    assert!(again["weight_changes"].as_array().unwrap().is_empty());

    // save-weights with a foreign id fails as a whole.
    let (st, _) = srv
        .req(
            Method::POST,
            &format!("/api/v1/workouts/sessions/{sid}/save-weights"),
            Some(&tok),
            Some(json!({ "changes": [
                { "routine_exercise_id": dead_id, "weight_kg": 130.0 },
                { "routine_exercise_id": "nope", "weight_kg": 1.0 }
            ] })),
        )
        .await;
    assert_eq!(st.as_u16(), 404);
    let list = srv
        .json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None)
        .await;
    assert_eq!(list[0]["exercises"][0]["weight_kg"], 125.0);
}

#[tokio::test]
async fn set_and_session_rewards_cannot_farm() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    pull_day(&srv, &tok).await;
    let base = xp(&srv, &tok).await;
    let session = start(&srv, &tok, TUESDAY).await;
    let sid = session["id"].as_str().unwrap();
    let ex = session["exercises"][0]["id"].as_str().unwrap();

    let first = log_set(&srv, &tok, ex, Some("set-a"), 100.0, 5).await;
    assert_eq!(first["rpg"]["xp_delta"], 3);
    // Same id again is a no-op.
    let dup = log_set(&srv, &tok, ex, Some("set-a"), 100.0, 5).await;
    assert!(dup["rpg"].is_null());
    assert_eq!(dup["set"]["id"], "set-a");
    assert_eq!(xp(&srv, &tok).await, base + 3);

    srv.json(
        Method::DELETE,
        "/api/v1/workouts/sets/set-a",
        Some(&tok),
        None,
    )
    .await;
    assert_eq!(xp(&srv, &tok).await, base);
    let again = log_set(&srv, &tok, ex, Some("set-a"), 100.0, 5).await;
    assert_eq!(again["rpg"]["xp_delta"], 3);

    let done_uri = format!("/api/v1/workouts/sessions/{sid}/done");
    let done = srv.json(Method::POST, &done_uri, Some(&tok), None).await;
    assert_eq!(done["rpg"]["xp_delta"], 40);
    srv.json(
        Method::POST,
        &format!("/api/v1/workouts/sessions/{sid}/reopen"),
        Some(&tok),
        None,
    )
    .await;
    assert_eq!(xp(&srv, &tok).await, base + 3);
    srv.json(Method::POST, &done_uri, Some(&tok), None).await;
    assert_eq!(xp(&srv, &tok).await, base + 43);
    assert_eq!(
        srv.sql_i64(
            "SELECT COALESCE(SUM(boss_damage), 0) FROM reward_events WHERE reversed_at IS NULL"
        )
        .await,
        8 + 25
    );
}

#[tokio::test]
async fn start_with_client_snapshot() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let session = srv
        .json(
            Method::POST,
            "/api/v1/workouts/sessions",
            Some(&tok),
            Some(json!({
                "date": TUESDAY,
                "exercises": [{ "id": "se-1", "name": "Goblet Squat", "target_sets": 3,
                                "target_reps": 10, "weight_kg": 24, "rest_sec": 90 }]
            })),
        )
        .await;
    assert_eq!(session["exercises"][0]["id"], "se-1");
    let set = log_set(&srv, &tok, "se-1", None, 24.0, 10).await;
    assert_eq!(set["set"]["set_index"], 0);
    assert_eq!(set["set"]["reps"], 10);

    // Invalid snapshot values are rejected.
    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/workouts/sessions",
            Some(&tok),
            Some(json!({ "date": "2026-12-16", "exercises": [
                { "id": "x", "name": "", "target_sets": 3, "target_reps": 10, "weight_kg": 24, "rest_sec": 90 }
            ] })),
        )
        .await;
    assert_eq!(st.as_u16(), 400);
}

#[tokio::test]
async fn delete_session_reverses_rewards() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    pull_day(&srv, &tok).await;
    let base = xp(&srv, &tok).await;
    let session = start(&srv, &tok, TUESDAY).await;
    let sid = session["id"].as_str().unwrap();
    let ex = session["exercises"][0]["id"].as_str().unwrap();
    log_set(&srv, &tok, ex, None, 100.0, 5).await;
    log_set(&srv, &tok, ex, None, 100.0, 5).await;
    srv.json(
        Method::POST,
        &format!("/api/v1/workouts/sessions/{sid}/done"),
        Some(&tok),
        None,
    )
    .await;
    assert_eq!(xp(&srv, &tok).await, base + 46);

    srv.json(
        Method::DELETE,
        &format!("/api/v1/workouts/sessions/{sid}"),
        Some(&tok),
        None,
    )
    .await;
    assert_eq!(xp(&srv, &tok).await, base);
    let hist = srv
        .json(
            Method::GET,
            "/api/v1/workouts/history?today=2026-12-16",
            Some(&tok),
            None,
        )
        .await;
    assert!(hist["sessions"].as_array().unwrap().is_empty());
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM workout_sets").await, 0);
}

#[tokio::test]
async fn delete_exercise_and_edit_set() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    pull_day(&srv, &tok).await;
    let base = xp(&srv, &tok).await;
    let session = start(&srv, &tok, TUESDAY).await;
    let sid = session["id"].as_str().unwrap();
    let ex = session["exercises"][0]["id"].as_str().unwrap();
    let set = log_set(&srv, &tok, ex, None, 100.0, 5).await;
    let set_id = set["set"]["id"].as_str().unwrap();
    let edited = srv
        .json(
            Method::PUT,
            &format!("/api/v1/workouts/sets/{set_id}"),
            Some(&tok),
            Some(json!({ "reps": 6 })),
        )
        .await;
    assert_eq!(edited["reps"], 6);
    assert_eq!(edited["weight_kg"], 100.0);

    let added = srv
        .json(
            Method::POST,
            &format!("/api/v1/workouts/sessions/{sid}/exercises"),
            Some(&tok),
            Some(json!({ "name": "Curl", "target_sets": 3, "target_reps": 12, "weight_kg": 15, "rest_sec": 60 })),
        )
        .await;
    assert_eq!(added["position"], 2);
    let updated = srv
        .json(
            Method::PUT,
            &format!(
                "/api/v1/workouts/session-exercises/{}",
                added["id"].as_str().unwrap()
            ),
            Some(&tok),
            Some(json!({ "weight_kg": 17.5 })),
        )
        .await;
    assert_eq!(updated["weight_kg"], 17.5);
    assert_eq!(updated["name"], "Curl");

    srv.json(
        Method::DELETE,
        &format!("/api/v1/workouts/session-exercises/{ex}"),
        Some(&tok),
        None,
    )
    .await;
    assert_eq!(xp(&srv, &tok).await, base);
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM workout_sets").await, 0);
}

#[tokio::test]
async fn history_lists_sessions_and_cardio() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    pull_day(&srv, &tok).await;
    let uid = srv.user_id("alice").await;
    let session = start(&srv, &tok, TUESDAY).await;
    let ex = session["exercises"][0]["id"].as_str().unwrap();
    log_set(&srv, &tok, ex, None, 100.0, 5).await;
    log_set(&srv, &tok, ex, None, 100.0, 5).await;
    for (id, date, deleted) in [
        ("c1", "2026-12-14", "NULL"),
        ("c2", "2026-12-14", "'2026-12-14'"),
        ("c3", "2026-01-01", "NULL"),
    ] {
        srv.sql_exec(&format!(
            "INSERT INTO exercise_entries (id, user_id, logged_date, activity_name, duration_min, calories_burned, created_at, deleted_at)
             VALUES ('{id}', '{uid}', '{date}', 'Run', 30, 300, '2026-12-14T08:00:00Z', {deleted})"
        ))
        .await;
    }
    let hist = srv
        .json(
            Method::GET,
            "/api/v1/workouts/history?today=2026-12-16",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(hist["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(hist["sessions"][0]["volume_kg"], 1000.0);
    assert_eq!(hist["sessions"][0]["set_count"], 2);
    assert_eq!(hist["cardio"].as_array().unwrap().len(), 1);
    assert_eq!(hist["cardio"][0]["id"], "c1");

    let wide = srv
        .json(
            Method::GET,
            "/api/v1/workouts/history?from=2026-01-01&to=2026-12-31",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(wide["cardio"].as_array().unwrap().len(), 2);
    assert_eq!(wide["cardio"][0]["id"], "c1");

    // Only `to`: the 90 days ending there, whatever today is.
    let back = srv
        .json(
            Method::GET,
            "/api/v1/workouts/history?to=2026-01-30&today=2026-12-16",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(back["sessions"], json!([]));
    assert_eq!(back["cardio"].as_array().unwrap().len(), 1, "{back}");
    assert_eq!(back["cardio"][0]["id"], "c3");
}

#[tokio::test]
async fn reorder_uses_today_and_sync_skips_archived_ids() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let push = create(&srv, &tok, "Push Day", json!([1]), "2020-01-01").await;
    let pull = create(&srv, &tok, "Pull Day", json!([2]), "2020-01-01").await;
    let legs = create(&srv, &tok, "Leg Day", json!([3]), "2020-01-01").await;
    let (push_id, pull_id, legs_id) = (
        push["id"].as_str().unwrap(),
        pull["id"].as_str().unwrap(),
        legs["id"].as_str().unwrap(),
    );
    // Push Day moves to Fridays from 2020-06-01.
    srv.json(
        Method::PUT,
        &format!("/api/v1/workouts/routines/{push_id}"),
        Some(&tok),
        Some(json!({ "weekdays": [5], "today": "2020-06-01" })),
    )
    .await;

    // The reorder response reports the weekdays in effect on the client's date.
    let list = srv
        .json(
            Method::PUT,
            "/api/v1/workouts/routines/order",
            Some(&tok),
            Some(json!({ "ids": [pull_id, push_id, legs_id], "today": "2020-03-01" })),
        )
        .await;
    assert_eq!(list[1]["id"], push_id);
    assert_eq!(list[1]["weekdays"], json!([1]), "{list}");

    // Another device archives Leg Day; an offline reorder naming it still orders the rest.
    srv.json(
        Method::DELETE,
        &format!("/api/v1/workouts/routines/{legs_id}?today=2020-03-01"),
        Some(&tok),
        None,
    )
    .await;
    let res = srv
        .json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&tok),
            Some(json!({ "operations": [
                { "op": "reorder_routines", "ids": [legs_id, push_id, pull_id] }
            ]})),
        )
        .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 1, "{res}");
    let list = srv
        .json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None)
        .await;
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [push_id, pull_id]);
}

#[tokio::test]
async fn swap_never_copies_an_archived_routine() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let push = create(&srv, &tok, "Push Day", json!([1]), "2026-12-01").await;
    let push_id = push["id"].as_str().unwrap();
    // Wednesday the 23rd was set to Push Day, which is archived afterwards.
    srv.json(
        Method::PUT,
        "/api/v1/workouts/overrides/2026-12-23",
        Some(&tok),
        Some(json!({ "kind": "routine", "routine_id": push_id })),
    )
    .await;
    srv.json(
        Method::DELETE,
        &format!("/api/v1/workouts/routines/{push_id}?today=2026-12-16"),
        Some(&tok),
        None,
    )
    .await;

    let plans = srv
        .json(
            Method::POST,
            "/api/v1/workouts/overrides/swap",
            Some(&tok),
            Some(json!({ "date_a": "2026-12-21", "date_b": "2026-12-23" })),
        )
        .await;
    assert_eq!(plans[0]["kind"], "rest", "{plans}");
    assert_eq!(plans[0]["swapped_with_date"], "2026-12-23");
    assert_eq!(
        srv.sql_i64(
            "SELECT COUNT(*) FROM workout_day_overrides WHERE routine_id IS NOT NULL AND date = '2026-12-21'"
        )
        .await,
        0
    );
}

/// Each write below committed but its reward call did not run; the client's retry settles it.
#[tokio::test]
async fn workout_retries_settle_lost_rewards() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    pull_day(&srv, &tok).await;
    let session = start(&srv, &tok, TUESDAY).await;
    let sid = session["id"].as_str().unwrap();
    let ex = session["exercises"][0]["id"].as_str().unwrap();
    let base = xp(&srv, &tok).await;

    // A set whose insert committed: the replay awards it.
    srv.sql_exec(&format!(
        "INSERT INTO workout_sets (id, session_exercise_id, set_index, weight_kg, reps, logged_at)
         VALUES ('set-lost', '{ex}', 0, 100.0, 5, '2026-12-15T08:00:00+00:00')"
    ))
    .await;
    let replay = log_set(&srv, &tok, ex, Some("set-lost"), 100.0, 5).await;
    assert_eq!(replay["set"]["id"], "set-lost");
    assert_eq!(xp(&srv, &tok).await - base, 3);

    // A completion whose status update committed: completing again awards it.
    srv.sql_exec(&format!(
        "UPDATE workout_sessions SET status = 'done' WHERE id = '{sid}'"
    ))
    .await;
    srv.json(
        Method::POST,
        &format!("/api/v1/workouts/sessions/{sid}/done"),
        Some(&tok),
        None,
    )
    .await;
    assert_eq!(xp(&srv, &tok).await - base, 43);

    // Deletes whose rows are already gone still answer 404, and reverse what they can name.
    srv.sql_exec("DELETE FROM workout_sets WHERE id = 'set-lost'")
        .await;
    let (status, _) = srv
        .req(
            Method::DELETE,
            "/api/v1/workouts/sets/set-lost",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(status.as_u16(), 404);
    assert_eq!(xp(&srv, &tok).await - base, 40);
    srv.sql_exec(&format!("DELETE FROM workout_sessions WHERE id = '{sid}'"))
        .await;
    let (status, _) = srv
        .req(
            Method::DELETE,
            &format!("/api/v1/workouts/sessions/{sid}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(status.as_u16(), 404);
    assert_eq!(xp(&srv, &tok).await - base, 0);
}
