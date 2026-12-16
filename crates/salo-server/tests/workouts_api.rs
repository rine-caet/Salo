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
    let list = srv.json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None).await;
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
    let list = srv.json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None).await;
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
        srv.sql_i64(&format!("SELECT COUNT(*) FROM workout_routine_exercises WHERE id = '{}'", ids[1])).await,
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
    let list = srv.json(Method::GET, "/api/v1/workouts/routines", Some(&tok), None).await;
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
    assert_eq!(p("2026-12-14").await.routine_name.as_deref(), Some("Push Day"));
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
        srv.sql_i64("SELECT COUNT(*) FROM workout_routine_schedules").await,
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
    let mon = resolve_day_plan(&srv.pool, &uid, "2026-12-14").await.unwrap();
    assert_eq!((mon.kind.as_str(), mon.source.as_str()), ("rest", "override"));

    srv.json(
        Method::POST,
        "/api/v1/workouts/overrides/swap",
        Some(&tok),
        Some(json!({ "date_a": "2026-12-21", "date_b": "2026-12-23" })),
    )
    .await;
    let mon = resolve_day_plan(&srv.pool, &uid, "2026-12-21").await.unwrap();
    assert_eq!(mon.kind, "rest");
    assert_eq!(mon.swapped_with_date.as_deref(), Some("2026-12-23"));
    let wed = resolve_day_plan(&srv.pool, &uid, "2026-12-23").await.unwrap();
    assert_eq!(wed.kind, "routine");
    assert_eq!(wed.routine_name.as_deref(), Some("Push Day"));
    assert_eq!(wed.swapped_with_date.as_deref(), Some("2026-12-21"));

    srv.json(Method::DELETE, "/api/v1/workouts/overrides/2026-12-23", Some(&tok), None).await;
    let wed = resolve_day_plan(&srv.pool, &uid, "2026-12-23").await.unwrap();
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
    let plan = resolve_day_plan(&srv.pool, &uid, "2026-12-14").await.unwrap();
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
    let past = resolve_day_plan(&srv.pool, &uid, "2026-12-14").await.unwrap();
    assert_eq!(past.routine_name.as_deref(), Some("Push Day"));
    assert_eq!(resolve_day_plan(&srv.pool, &uid, "2026-12-21").await.unwrap().kind, "none");
    // Override pointing at the archived routine still names it.
    let ov = resolve_day_plan(&srv.pool, &uid, "2026-12-28").await.unwrap();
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
        async move { srv_ref.json(Method::PUT, &uri, Some(&tok), Some(body)).await }
    };
    // Update with a later-dated row, then an earlier-dated change wins.
    put(json!({ "weekdays": [2], "today": "2026-12-17" })).await;
    put(json!({ "weekdays": [3], "today": "2026-12-16" })).await;
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_routine_schedules WHERE effective_from > '2026-12-16'").await,
        0
    );
    assert_eq!(resolve_day_plan(&srv.pool, &uid, "2026-12-23").await.unwrap().kind, "routine");
    assert_eq!(resolve_day_plan(&srv.pool, &uid, "2026-12-22").await.unwrap().kind, "none");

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
        assert_eq!(resolve_day_plan(&srv.pool, &uid, d).await.unwrap().kind, "none", "{d}");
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
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM workout_routines WHERE id = 'r-new'").await, 0);
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_routine_schedules WHERE routine_id = 'r-new'").await,
        0
    );
}
