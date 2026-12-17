mod common;

use axum::http::Method;
use chrono::{Duration, Utc};
use common::TestServer;
use serde_json::{json, Value};

/// A Tuesday.
const DATE: &str = "2026-12-15";

async fn sync(srv: &TestServer, tok: &str, batch: &Value) -> Value {
    srv.json(
        Method::POST,
        "/api/v1/sync/batch",
        Some(tok),
        Some(batch.clone()),
    )
    .await
}

async fn xp(srv: &TestServer, tok: &str) -> i64 {
    srv.json(Method::GET, "/api/v1/hero", Some(tok), None).await["profile"]["xp"]
        .as_i64()
        .unwrap()
}

async fn day(srv: &TestServer, tok: &str, date: &str) -> Value {
    srv.json(
        Method::GET,
        &format!("/api/v1/workouts/day/{date}"),
        Some(tok),
        None,
    )
    .await
}

fn exercise(id: &str, name: &str) -> Value {
    json!({ "id": id, "name": name, "target_sets": 3, "target_reps": 5,
            "weight_kg": 100.0, "rest_sec": 180 })
}

/// A whole offline workout: routine, session, two sets, done.
fn workout_batch() -> Value {
    let mut session_exercise = exercise("se-dl", "Deadlift");
    session_exercise["source_routine_exercise_id"] = json!("rx-dl");
    json!({ "operations": [
        { "op": "create_routine", "id": "r-pull", "name": "Pull Day", "weekdays": [2],
          "today": "2026-12-01", "exercises": [exercise("rx-dl", "Deadlift")] },
        { "op": "start_session", "id": "s-1", "date": DATE, "routine_id": "r-pull",
          "exercises": [session_exercise] },
        { "op": "log_set", "session_exercise_id": "se-dl", "id": "set-1",
          "weight_kg": 100.0, "reps": 5 },
        { "op": "log_set", "session_exercise_id": "se-dl", "id": "set-2",
          "weight_kg": 105.0, "reps": 5 },
        { "op": "complete_session", "id": "s-1" }
    ]})
}

fn assert_clean(res: &Value, ops: u64) {
    assert_eq!(res["errors"], json!([]), "{res}");
    let total = res["processed"].as_u64().unwrap() + res["skipped_duplicates"].as_u64().unwrap();
    assert_eq!(total, ops, "{res}");
}

#[tokio::test]
async fn workout_flow_syncs_offline() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let base = xp(&srv, &tok).await;

    let res = sync(&srv, &tok, &workout_batch()).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 5, "{res}");

    let day = day(&srv, &tok, DATE).await;
    assert_eq!(day["status"], "done", "{day}");
    assert_eq!(day["session"]["id"], "s-1");
    assert_eq!(day["session"]["routine_name"], "Pull Day");
    let exercises = day["session"]["exercises"].as_array().unwrap();
    assert_eq!(exercises.len(), 1);
    assert_eq!(exercises[0]["id"], "se-dl");
    assert_eq!(exercises[0]["sets"].as_array().unwrap().len(), 2);
    // Two sets (2 × 3) and the finished session (40).
    assert_eq!(xp(&srv, &tok).await - base, 46);
}

#[tokio::test]
async fn replayed_batch_is_harmless() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let batch = workout_batch();
    sync(&srv, &tok, &batch).await;
    let after_first = xp(&srv, &tok).await;

    let res = sync(&srv, &tok, &batch).await;
    assert_clean(&res, 5);
    assert_eq!(xp(&srv, &tok).await, after_first);
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM workout_sets").await, 2);
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_session_exercises")
            .await,
        1
    );
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_routines").await,
        1
    );
    let day = day(&srv, &tok, DATE).await;
    assert_eq!(day["status"], "done");
    assert_eq!(
        day["session"]["exercises"][0]["sets"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn op_on_deleted_entity_is_skipped() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let routine = srv
        .json(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(
                json!({ "name": "Leg Day", "weekdays": [1], "today": "2026-12-01",
                         "exercises": [exercise("rx-sq", "Squat")] }),
            ),
        )
        .await;
    let id = routine["id"].as_str().unwrap();
    srv.json(
        Method::DELETE,
        &format!("/api/v1/workouts/routines/{id}?today=2026-12-16"),
        Some(&tok),
        None,
    )
    .await;

    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            { "op": "update_routine", "id": id, "name": "Renamed offline" },
            { "op": "put_preferences", "light_mode": "golden" }
        ]}),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["skipped_duplicates"], 1, "{res}");
    assert_eq!(res["processed"], 1, "{res}");

    let prefs = srv
        .json(Method::GET, "/api/v1/preferences", Some(&tok), None)
        .await;
    assert_eq!(prefs["light_mode"], "golden");
    assert_eq!(
        srv.sql_text(&format!(
            "SELECT name FROM workout_routines WHERE id = '{id}'"
        ))
        .await,
        "Leg Day"
    );
}

#[tokio::test]
async fn replayed_swap_days_keeps_the_swap() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    srv.json(
        Method::POST,
        "/api/v1/workouts/routines",
        Some(&tok),
        Some(
            json!({ "name": "Push Day", "weekdays": [1], "today": "2026-12-01",
                     "exercises": [exercise("rx-bp", "Bench")] }),
        ),
    )
    .await;
    let batch = json!({ "operations": [
        { "op": "swap_days", "date_a": "2026-12-21", "date_b": "2026-12-23" }
    ]});

    let first = sync(&srv, &tok, &batch).await;
    assert_eq!(first["processed"], 1, "{first}");
    let second = sync(&srv, &tok, &batch).await;
    assert_eq!(second["errors"], json!([]), "{second}");
    assert_eq!(second["skipped_duplicates"], 1, "{second}");

    let mon = day(&srv, &tok, "2026-12-21").await;
    assert_eq!(mon["plan"]["kind"], "rest", "{mon}");
    assert_eq!(mon["plan"]["swapped_with_date"], "2026-12-23");
    let wed = day(&srv, &tok, "2026-12-23").await;
    assert_eq!(wed["plan"]["kind"], "routine", "{wed}");
    assert_eq!(wed["plan"]["routine_name"], "Push Day");
    assert_eq!(wed["plan"]["swapped_with_date"], "2026-12-21");
}

#[tokio::test]
async fn offline_session_joins_one_started_elsewhere() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    srv.json(
        Method::POST,
        "/api/v1/workouts/routines",
        Some(&tok),
        Some(
            json!({ "name": "Pull Day", "weekdays": [2], "today": "2026-12-01",
                     "exercises": [exercise("rx-dl", "Deadlift")] }),
        ),
    )
    .await;
    // Another device starts the day's session from the routine.
    let online = srv
        .json(
            Method::POST,
            "/api/v1/workouts/sessions",
            Some(&tok),
            Some(json!({ "date": DATE })),
        )
        .await;
    let online_id = online["id"].as_str().unwrap();

    let batch = json!({ "operations": [
        { "op": "start_session", "id": "s-offline", "date": DATE,
          "exercises": [exercise("se-curl", "Curl")] },
        { "op": "log_set", "session_exercise_id": "se-curl", "id": "set-curl",
          "weight_kg": 20.0, "reps": 10 }
    ]});
    let res = sync(&srv, &tok, &batch).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 2, "{res}");
    assert_clean(&sync(&srv, &tok, &batch).await, 2);

    let day = day(&srv, &tok, DATE).await;
    assert_eq!(day["session"]["id"], online_id);
    let exercises = day["session"]["exercises"].as_array().unwrap();
    assert_eq!(exercises.len(), 2, "{day}");
    assert_eq!(exercises[0]["name"], "Deadlift");
    assert_eq!(exercises[1]["id"], "se-curl");
    assert_eq!(exercises[1]["position"], 1);
    let sets = exercises[1]["sets"].as_array().unwrap();
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0]["id"], "set-curl");
}

#[tokio::test]
async fn merged_offline_session_follows_its_client_id() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    srv.json(
        Method::POST,
        "/api/v1/workouts/routines",
        Some(&tok),
        Some(
            json!({ "name": "Pull Day", "weekdays": [2], "today": "2026-12-01",
                     "exercises": [exercise("rx-dl", "Deadlift")] }),
        ),
    )
    .await;
    // Another device starts the day's session from the routine.
    let online = srv
        .json(
            Method::POST,
            "/api/v1/workouts/sessions",
            Some(&tok),
            Some(json!({ "date": DATE })),
        )
        .await;
    let online_id = online["id"].as_str().unwrap().to_string();
    let base = xp(&srv, &tok).await;

    let mut row = exercise("se-row", "Row");
    row["op"] = json!("add_session_exercise");
    row["session_id"] = json!("s-offline");
    let batch = json!({ "operations": [
        { "op": "start_session", "id": "s-offline", "date": DATE,
          "exercises": [exercise("se-curl", "Curl")] },
        { "op": "log_set", "session_exercise_id": "se-curl", "id": "set-curl",
          "weight_kg": 20.0, "reps": 10 },
        row,
        { "op": "save_routine_weights", "id": "s-offline",
          "changes": [{ "routine_exercise_id": "rx-dl", "weight_kg": 102.5 }] },
        { "op": "complete_session", "id": "s-offline" }
    ]});
    let res = sync(&srv, &tok, &batch).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 5, "{res}");

    let trained = day(&srv, &tok, DATE).await;
    assert_eq!(trained["status"], "done", "{trained}");
    assert_eq!(trained["session"]["id"], online_id.as_str());
    let names: Vec<&str> = trained["session"]["exercises"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Deadlift", "Curl", "Row"]);
    assert_eq!(
        srv.sql_i64("SELECT CAST(weight_kg * 10 AS INTEGER) FROM workout_routine_exercises WHERE id = 'rx-dl'")
            .await,
        1025
    );
    // One set (3) and the finished session (40), once even when both devices complete it.
    assert_eq!(xp(&srv, &tok).await - base, 43);
    srv.json(
        Method::POST,
        &format!("/api/v1/workouts/sessions/{online_id}/done"),
        Some(&tok),
        None,
    )
    .await;
    assert_clean(&sync(&srv, &tok, &batch).await, 5);
    assert_eq!(xp(&srv, &tok).await - base, 43);

    // A delete sent with the client id never reaches the other device's session.
    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [{ "op": "delete_session", "id": "s-offline" }] }),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["skipped_duplicates"], 1, "{res}");
    let (status, _) = srv
        .req(
            Method::DELETE,
            "/api/v1/workouts/sessions/s-offline",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_sessions").await,
        1
    );
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM workout_sets").await, 1);
    assert_eq!(day(&srv, &tok, DATE).await["status"], "done");

    // REST resolves the client id too.
    let reopened = srv
        .json(
            Method::POST,
            "/api/v1/workouts/sessions/s-offline/reopen",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(reopened["id"], online_id.as_str());
    assert_eq!(reopened["status"], "in_progress");
    assert_eq!(xp(&srv, &tok).await - base, 3);
}

#[tokio::test]
async fn offline_start_aliases_exercises_from_the_same_routine_exercise() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let routine = srv
        .json(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(
                json!({ "name": "Pull Day", "weekdays": [2], "today": "2026-12-01",
                         "exercises": [exercise("rx-dl", "Deadlift")] }),
            ),
        )
        .await;
    let routine_id = routine["id"].as_str().unwrap();
    // Another device starts the day's session from the routine.
    let online = srv
        .json(
            Method::POST,
            "/api/v1/workouts/sessions",
            Some(&tok),
            Some(json!({ "date": DATE })),
        )
        .await;
    let online_dl = online["exercises"][0]["id"].as_str().unwrap().to_string();

    // This device started the same routine offline, so its Deadlift has the same source.
    let mut deadlift = exercise("se-b-dl", "Deadlift");
    deadlift["source_routine_exercise_id"] = json!("rx-dl");
    let batch = json!({ "operations": [
        { "op": "start_session", "id": "s-b", "date": DATE, "routine_id": routine_id,
          "exercises": [deadlift, exercise("se-b-curl", "Curl")] },
        { "op": "log_set", "session_exercise_id": "se-b-dl", "id": "set-b1",
          "weight_kg": 102.5, "reps": 5 },
        { "op": "update_session_exercise", "id": "se-b-dl", "target_sets": 4 }
    ]});
    let res = sync(&srv, &tok, &batch).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 3, "{res}");

    let trained = day(&srv, &tok, DATE).await;
    let exercises = trained["session"]["exercises"].as_array().unwrap();
    let names: Vec<&str> = exercises
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Deadlift", "Curl"], "{trained}");
    assert_eq!(exercises[0]["id"], online_dl.as_str());
    assert_eq!(exercises[0]["target_sets"], 4);
    let sets = exercises[0]["sets"].as_array().unwrap();
    assert_eq!(sets[0]["id"], "set-b1");
    assert_eq!(sets[0]["weight_kg"], 102.5);

    assert_clean(&sync(&srv, &tok, &batch).await, 3);
    let trained = day(&srv, &tok, DATE).await;
    let exercises = trained["session"]["exercises"].as_array().unwrap();
    assert_eq!(exercises.len(), 2, "{trained}");
    assert_eq!(exercises[0]["sets"].as_array().unwrap().len(), 1);

    // A delete sent with the client id never reaches the other device's row.
    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [{ "op": "delete_session_exercise", "id": "se-b-dl" }] }),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["skipped_duplicates"], 1, "{res}");
    let trained = day(&srv, &tok, DATE).await;
    assert_eq!(
        trained["session"]["exercises"][0]["id"],
        online_dl.as_str(),
        "{trained}"
    );
    assert_eq!(trained["session"]["exercises"][0]["name"], "Deadlift");
}

#[tokio::test]
async fn one_bad_op_does_not_reject_the_batch() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;

    let (status, res) = srv
        .req(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&tok),
            Some(json!({ "operations": [
                { "op": "put_preferences", "light_mode": "golden" },
                { "op": "from_a_newer_client", "id": "op-x", "anything": [1, 2] },
                { "op": "put_preferences", "default_rest_sec": 120 }
            ]})),
        )
        .await;
    assert_eq!(status, axum::http::StatusCode::OK, "{res}");
    assert_eq!(res["processed"], 2, "{res}");
    let errors = res["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{res}");
    // Per-op errors name the op's position, even when it carries an id.
    assert!(
        errors[0]
            .as_str()
            .unwrap()
            .starts_with("op[1]: invalid operation: "),
        "{res}"
    );
    let prefs = srv
        .json(Method::GET, "/api/v1/preferences", Some(&tok), None)
        .await;
    assert_eq!(prefs["light_mode"], "golden");
    assert_eq!(prefs["default_rest_sec"], 120);

    // Without an id the error names the op's position.
    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [{ "op": "log_weight", "weight_kg": "heavy" }] }),
    )
    .await;
    assert_eq!(res["processed"], 0, "{res}");
    assert!(
        res["errors"][0].as_str().unwrap().starts_with("op[0]: "),
        "{res}"
    );
}

/// A malformed op that shares its id with an applied one is named by position, so the client
/// can tell which of the two the server refused.
#[tokio::test]
async fn a_malformed_op_is_named_by_position_not_id() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;

    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            { "op": "create_habit", "id": "h1", "title": "Read" },
            { "op": "update_habit", "id": "h1", "title": 42 }
        ]}),
    )
    .await;
    assert_eq!(res["processed"], 1, "{res}");
    let errors = res["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{res}");
    assert!(
        errors[0]
            .as_str()
            .unwrap()
            .starts_with("op[1]: invalid operation: "),
        "{res}"
    );
}

/// Two weigh-ins on `2026-12-14` (as an upgraded 0.1.x database can hold), the first of which
/// another device deletes. Returns the id of the one left.
async fn one_of_two_weigh_ins_deleted_elsewhere(srv: &TestServer, tok: &str) -> String {
    let uid = srv.user_id("alice").await;
    for (i, kg) in [80.0, 79.5].iter().enumerate() {
        srv.sql_exec(&format!(
            "INSERT INTO weight_logs (id, client_uuid, user_id, logged_date, weight_kg, note, created_at) \
             VALUES ('w{i}', 'w-{i}', '{uid}', '2026-12-14', {kg}, NULL, '2026-12-14T0{i}:00:00+00:00')"
        ))
        .await;
    }
    srv.json(Method::DELETE, "/api/v1/weight/w-0", Some(tok), None)
        .await;
    "w1".to_string()
}

// The ops carry `original_date` as a client built against the dropped date fallback would:
// it is ignored, so a stale op never lands on another entry of that date.

#[tokio::test]
async fn stale_weight_delete_keeps_the_other_entry() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let left = one_of_two_weigh_ins_deleted_elsewhere(&srv, &tok).await;

    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            { "op": "delete_weight", "id": "w-0", "original_date": "2026-12-14" }
        ]}),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["skipped_duplicates"], 1, "{res}");
    assert_eq!(
        srv.sql_text("SELECT id FROM weight_logs WHERE logged_date = '2026-12-14'")
            .await,
        left
    );
}

#[tokio::test]
async fn stale_weight_update_leaves_other_entries_alone() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let left = one_of_two_weigh_ins_deleted_elsewhere(&srv, &tok).await;

    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            { "op": "update_weight", "id": "w-0", "original_date": "2026-12-14", "weight_kg": 90.0 }
        ]}),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["skipped_duplicates"], 1, "{res}");
    assert_eq!(
        srv.sql_i64(&format!(
            "SELECT CAST(weight_kg * 10 AS INTEGER) FROM weight_logs WHERE id = '{left}'"
        ))
        .await,
        795
    );
}

#[tokio::test]
async fn offline_hearth_claim_counts_days_later() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let base = xp(&srv, &tok).await;
    // The server falls back to its UTC date; the claim was queued three days before it.
    let claimed_on = (Utc::now().date_naive() - Duration::days(3))
        .format("%Y-%m-%d")
        .to_string();

    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            { "op": "claim_hearth", "date": claimed_on, "today": claimed_on }
        ]}),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 1, "{res}");
    assert_eq!(xp(&srv, &tok).await - base, 20);
    assert_eq!(
        srv.sql_i64(&format!(
            "SELECT COUNT(*) FROM reward_events WHERE event_key = 'hearth:{claimed_on}' AND reversed_at IS NULL"
        ))
        .await,
        1
    );
}

/// Every v0.2 op once, in an order where each one has something to act on; then the replay.
#[tokio::test]
async fn every_new_op_applies_and_replays_cleanly() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let food = srv
        .json(
            Method::POST,
            "/api/v1/foods/custom",
            Some(&tok),
            Some(json!({ "name": "Adobo Mix", "base_unit": "gram",
                         "nutrients_per_100": { "kcal": 150.0, "protein_g": 5.0, "carbs_g": 20.0,
                                                "fat_g": 3.0, "fiber_g": 1.0, "sugar_g": 1.0,
                                                "sodium_mg": 10.0 } })),
        )
        .await;
    let food_id = food["id"].as_str().unwrap();
    let mut session_exercise = exercise("se-1", "Deadlift");
    session_exercise["source_routine_exercise_id"] = json!("rx-1");
    let mut curl = exercise("se-2", "Curl");
    curl["op"] = json!("add_session_exercise");
    curl["session_id"] = json!("s-1");
    let batch = json!({ "operations": [
        { "op": "create_routine", "id": "r-1", "name": "Pull Day", "weekdays": [1],
          "today": "2026-12-01", "exercises": [exercise("rx-1", "Deadlift")] },
        { "op": "update_routine", "id": "r-1", "name": "Pull Day+", "today": "2026-12-01" },
        { "op": "reorder_routines", "ids": ["r-1"] },
        { "op": "set_day_override", "date": "2026-12-17", "kind": "rest" },
        { "op": "swap_days", "date_a": "2026-12-21", "date_b": "2026-12-23" },
        { "op": "reset_day_override", "date": "2026-12-17" },
        { "op": "start_session", "id": "s-1", "date": "2026-12-14", "routine_id": "r-1",
          "exercises": [session_exercise] },
        curl,
        { "op": "update_session_exercise", "id": "se-2", "target_reps": 12 },
        { "op": "log_set", "session_exercise_id": "se-1", "id": "set-1",
          "weight_kg": 102.5, "reps": 5 },
        { "op": "update_set", "id": "set-1", "reps": 6 },
        { "op": "log_set", "session_exercise_id": "se-2", "id": "set-2",
          "weight_kg": 20.0, "reps": 10 },
        { "op": "delete_set", "id": "set-2" },
        { "op": "delete_session_exercise", "id": "se-2" },
        { "op": "complete_session", "id": "s-1" },
        { "op": "save_routine_weights", "id": "s-1",
          "changes": [{ "routine_exercise_id": "rx-1", "weight_kg": 102.5 }] },
        { "op": "reopen_session", "id": "s-1" },
        { "op": "delete_session", "id": "s-1" },
        { "op": "delete_routine", "id": "r-1", "today": "2026-12-16" },
        { "op": "log_weight", "client_uuid": "w-1", "logged_date": "2026-12-14",
          "weight_kg": 80.0 },
        { "op": "update_weight", "id": "w-1", "weight_kg": 79.5 },
        { "op": "create_milestone", "id": "m-1", "label": "First flag", "target_kg": 75.0,
          "today": "2026-12-14" },
        { "op": "update_milestone", "id": "m-1", "label": "Flag" },
        { "op": "delete_milestone", "id": "m-1" },
        { "op": "delete_weight", "id": "w-1" },
        { "op": "update_custom_food", "id": food_id, "name": "Adobo Mix II",
          "base_unit": "gram",
          "nutrients_per_100": { "kcal": 160.0, "protein_g": 5.0, "carbs_g": 20.0,
                                 "fat_g": 3.0, "fiber_g": 1.0, "sugar_g": 1.0,
                                 "sodium_mg": 10.0 } },
        { "op": "save_pantry_item", "food_id": food_id },
        { "op": "unsave_pantry_item", "food_id": food_id },
        { "op": "save_recap_note", "date": "2026-12-14", "note": "Good day" },
        { "op": "claim_hearth", "date": "2026-12-14", "today": "2026-12-14" },
        { "op": "put_preferences", "default_rest_sec": 120 },
        { "op": "update_tapestry", "grid": null }
    ]});
    let ops = batch["operations"].as_array().unwrap().len() as u64;

    let res = sync(&srv, &tok, &batch).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"].as_u64().unwrap(), ops, "{res}");
    assert_eq!(
        srv.sql_text("SELECT name FROM workout_routines WHERE id = 'r-1' AND archived = 1")
            .await,
        "Pull Day+"
    );
    assert_eq!(
        srv.sql_i64("SELECT CAST(weight_kg * 10 AS INTEGER) FROM workout_routine_exercises WHERE id = 'rx-1'")
            .await,
        1025
    );
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_sessions").await,
        0
    );
    assert_eq!(
        srv.sql_i64(
            "SELECT COUNT(*) FROM workout_day_overrides WHERE swapped_with_date IS NOT NULL"
        )
        .await,
        2
    );
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM weight_logs").await, 0);
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM weight_milestones").await,
        0
    );
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM pantry_items").await, 0);
    assert_eq!(
        srv.sql_text(&format!("SELECT name FROM foods WHERE id = '{food_id}'"))
            .await,
        "Adobo Mix II"
    );
    let recap = srv
        .json(
            Method::GET,
            "/api/v1/hero/recap/2026-12-14?today=2026-12-14",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(recap["note"], "Good day");
    assert_eq!(recap["hearth_claimed"], true);
    let prefs = srv
        .json(Method::GET, "/api/v1/preferences", Some(&tok), None)
        .await;
    assert_eq!(prefs["default_rest_sec"], 120);
    let xp_after = xp(&srv, &tok).await;

    assert_clean(&sync(&srv, &tok, &batch).await, ops);
    assert_eq!(xp(&srv, &tok).await, xp_after);
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM workout_sessions").await,
        0
    );
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM weight_logs").await, 0);
    assert_eq!(
        srv.sql_i64(
            "SELECT COUNT(*) FROM workout_day_overrides WHERE swapped_with_date IS NOT NULL"
        )
        .await,
        2
    );
}

#[tokio::test]
async fn old_ops_on_deleted_targets_are_skipped() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let habit = srv
        .json(
            Method::POST,
            "/api/v1/habits",
            Some(&tok),
            Some(json!({ "title": "Walk" })),
        )
        .await;
    let task = srv
        .json(
            Method::POST,
            "/api/v1/tasks",
            Some(&tok),
            Some(json!({ "kind": "todo", "title": "Call mum" })),
        )
        .await;
    let (habit_id, task_id) = (habit["id"].as_str().unwrap(), task["id"].as_str().unwrap());
    // Another device deletes both while this one is offline.
    srv.json(
        Method::DELETE,
        &format!("/api/v1/habits/{habit_id}"),
        Some(&tok),
        None,
    )
    .await;
    srv.json(
        Method::DELETE,
        &format!("/api/v1/tasks/{task_id}"),
        Some(&tok),
        None,
    )
    .await;

    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            { "op": "update_habit", "id": habit_id, "title": "Walk far" },
            { "op": "score_habit", "id": habit_id, "direction": "up", "date": DATE,
              "client_log_id": "hl-1" },
            { "op": "update_task", "id": task_id, "title": "Call mum today" },
            { "op": "toggle_task", "id": task_id, "date": DATE, "completed": true },
            { "op": "patch_diary", "id": "never-synced", "amount": 2.0 }
        ]}),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["skipped_duplicates"], 5, "{res}");
    assert_eq!(res["processed"], 0, "{res}");
}

#[tokio::test]
async fn offline_session_on_routine_archived_elsewhere_keeps_its_sets() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    srv.json(
        Method::POST,
        "/api/v1/workouts/routines",
        Some(&tok),
        Some(json!({ "id": "r-pull", "name": "Pull Day", "weekdays": [2],
                     "today": "2026-12-01", "exercises": [exercise("rx-dl", "Deadlift")] })),
    )
    .await;
    let base = xp(&srv, &tok).await;
    // Another device deletes (archives) the routine while this one trains offline.
    srv.json(
        Method::DELETE,
        "/api/v1/workouts/routines/r-pull?today=2026-12-14",
        Some(&tok),
        None,
    )
    .await;

    let mut session_exercise = exercise("se-dl", "Deadlift");
    session_exercise["source_routine_exercise_id"] = json!("rx-dl");
    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            { "op": "start_session", "id": "s-1", "date": DATE, "routine_id": "r-pull",
              "exercises": [session_exercise] },
            { "op": "log_set", "session_exercise_id": "se-dl", "id": "set-1",
              "weight_kg": 100.0, "reps": 5 },
            { "op": "complete_session", "id": "s-1" }
        ]}),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 3, "{res}");

    let trained = day(&srv, &tok, DATE).await;
    assert_eq!(trained["status"], "done", "{trained}");
    assert_eq!(trained["session"]["id"], "s-1");
    assert_eq!(trained["session"]["routine_id"], "r-pull");
    assert_eq!(trained["session"]["routine_name"], "Pull Day");
    let sets = trained["session"]["exercises"][0]["sets"]
        .as_array()
        .unwrap();
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0]["id"], "set-1");
    // One set (3) and the finished session (40).
    assert_eq!(xp(&srv, &tok).await - base, 43);

    // A routine id that never existed leaves a quick workout.
    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            { "op": "start_session", "id": "s-2", "date": "2026-12-16", "routine_id": "r-unknown",
              "exercises": [exercise("se-sq", "Squat")] }
        ]}),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    let quick = day(&srv, &tok, "2026-12-16").await;
    assert_eq!(quick["session"]["id"], "s-2");
    assert!(quick["session"]["routine_id"].is_null(), "{quick}");
    assert_eq!(quick["session"]["routine_name"], "Quick workout");
}

/// Whole numbers, as the web client's `JSON.stringify` sends them.
fn nutrients(kcal: u32) -> Value {
    json!({ "kcal": kcal, "protein_g": 5, "carbs_g": 20, "fat_g": 3,
            "fiber_g": 1, "sugar_g": 1, "sodium_mg": 10 })
}

fn create_food_op(id: &str) -> Value {
    json!({ "op": "create_custom_food", "id": id, "name": "Lola's Adobo", "base_unit": "gram",
            "nutrients_per_100": nutrients(200),
            "portions": [{ "label": "1 bowl (300g)", "gram_weight": 300 }] })
}

/// `create_recipe` (with its food id) or `update_recipe` of the rice bowl made from `cust_bbbbbbbb2222`.
fn recipe_op(op: &str, servings: u32) -> Value {
    let mut body = json!({
        "op": op, "id": "rec_cccccccc3333", "name": "Rice bowl", "servings_count": servings,
        "total_cooked_weight_g": null, "notes": null,
        "ingredients": [{ "food_id": "cust_bbbbbbbb2222", "amount": 200,
                          "portion_label": "200g", "unit": { "type": "gram" } }]
    });
    if op == "create_recipe" {
        body["food_id"] = json!("rfood_cccccccc3333");
    }
    body
}

async fn diet_counts(srv: &TestServer) -> [i64; 3] {
    [
        srv.sql_i64("SELECT COUNT(*) FROM foods").await,
        srv.sql_i64("SELECT COUNT(*) FROM recipes").await,
        srv.sql_i64("SELECT COUNT(*) FROM diary_entries").await,
    ]
}

#[tokio::test]
async fn diet_ops_apply_and_replay_cleanly() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    // Made offline: a new food logged before it ever synced, a copy edited, a recipe edited.
    let batch = json!({ "operations": [
        create_food_op("cust_aaaaaaaa1111"),
        { "op": "upsert_diary", "client_uuid": "d-1", "logged_date": DATE, "meal_slot": "lunch",
          "food_id": "cust_aaaaaaaa1111", "portion_label": "1 bowl (300g)", "amount": 1,
          "unit": { "type": "portion", "gram_weight": 300 }, "portion_unit": "serv" },
        { "op": "copy_food", "id": "seed_ph_white_rice", "new_id": "cust_bbbbbbbb2222" },
        { "op": "update_custom_food", "id": "cust_bbbbbbbb2222", "name": "My rice",
          "base_unit": "gram", "nutrients_per_100": nutrients(120), "portions": [] },
        recipe_op("create_recipe", 2),
        recipe_op("update_recipe", 4)
    ]});

    let res = sync(&srv, &tok, &batch).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 6, "{res}");
    assert_eq!(
        srv.sql_i64(
            "SELECT CAST(ROUND(snapshot_kcal) AS INTEGER) FROM diary_entries WHERE client_uuid = 'd-1'"
        )
        .await,
        600
    );
    assert_eq!(
        srv.sql_text("SELECT name FROM foods WHERE id = 'cust_bbbbbbbb2222'")
            .await,
        "My rice"
    );
    assert_eq!(
        srv.sql_i64(
            "SELECT CAST(servings_count AS INTEGER) FROM recipes WHERE id = 'rec_cccccccc3333'"
        )
        .await,
        4
    );
    let counts = diet_counts(&srv).await;

    assert_clean(&sync(&srv, &tok, &batch).await, 6);
    assert_eq!(diet_counts(&srv).await, counts);
}

#[tokio::test]
async fn diet_deletes_are_idempotent() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [
            create_food_op("cust_bbbbbbbb2222"),
            recipe_op("create_recipe", 2)
        ]}),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");

    let deletes = json!({ "operations": [
        { "op": "delete_recipe", "id": "rec_cccccccc3333" },
        { "op": "delete_custom_food", "id": "cust_bbbbbbbb2222" }
    ]});
    let res = sync(&srv, &tok, &deletes).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 2, "{res}");
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM recipes").await, 0);
    assert_eq!(
        srv.sql_i64(
            "SELECT COUNT(*) FROM foods WHERE id IN ('cust_bbbbbbbb2222', 'rfood_cccccccc3333')"
        )
        .await,
        0
    );

    let res = sync(&srv, &tok, &deletes).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["skipped_duplicates"], 2, "{res}");
}

#[tokio::test]
async fn foreign_client_id_conflicts() {
    let srv = TestServer::new().await;
    let (alice, _) = srv.register_admin("alice", "password123").await;
    let res = sync(
        &srv,
        &alice,
        &json!({ "operations": [create_food_op("cust_aaaaaaaa1111")] }),
    )
    .await;
    assert_eq!(res["errors"], json!([]), "{res}");

    let invite = srv
        .json(Method::POST, "/api/v1/auth/invites", Some(&alice), None)
        .await;
    let bob = srv
        .json(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "username": "bob", "password": "password123",
                         "invite_code": invite["code"] })),
        )
        .await;
    let bob = bob["access_token"].as_str().unwrap();
    let mut op = create_food_op("cust_aaaaaaaa1111");
    op["name"] = json!("Bob's Adobo");
    op["nutrients_per_100"] = nutrients(90);
    let res = sync(&srv, bob, &json!({ "operations": [op] })).await;
    assert_eq!(res["errors"].as_array().unwrap().len(), 1, "{res}");

    let alice_id = srv.user_id("alice").await;
    assert_eq!(
        srv.sql_text(
            "SELECT name || '|' || owner_user_id || '|' || CAST(kcal_per_100 AS INTEGER) \
             FROM foods WHERE id = 'cust_aaaaaaaa1111'"
        )
        .await,
        format!("Lola's Adobo|{alice_id}|200")
    );
}

#[tokio::test]
async fn bad_client_id_rejected() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let res = sync(
        &srv,
        &tok,
        &json!({ "operations": [create_food_op("cust_!!")] }),
    )
    .await;
    let errors = res["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{res}");
    assert!(
        errors[0].as_str().unwrap().contains("invalid client id"),
        "{res}"
    );
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM foods WHERE owner_user_id IS NOT NULL")
            .await,
        0
    );
}

/// Registers `name` through an invite from the admin `admin_tok`; returns their access token.
async fn register_invited(srv: &TestServer, admin_tok: &str, name: &str) -> String {
    let invite = srv
        .json(Method::POST, "/api/v1/auth/invites", Some(admin_tok), None)
        .await;
    let user = srv
        .json(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "username": name, "password": "password123",
                         "invite_code": invite["code"] })),
        )
        .await;
    user["access_token"].as_str().unwrap().to_string()
}

/// Barcodes are unique across users, but a lookup only shows a user their own foods, so a second
/// user can scan a taken code. Their synced food lands without it, and so does what they logged on it.
#[tokio::test]
async fn synced_food_with_a_taken_barcode_lands_without_it() {
    const CODE: &str = "4800016000017";
    let srv = TestServer::new().await;
    let (alice, _) = srv.register_admin("alice", "password123").await;
    let mut op = create_food_op("cust_aaaaaaaa1111");
    op["barcode"] = json!(CODE);
    let res = sync(&srv, &alice, &json!({ "operations": [op] })).await;
    assert_eq!(res["errors"], json!([]), "{res}");

    let bob = register_invited(&srv, &alice, "bob").await;
    // The REST route stays strict: the person creating the food is there to see the 409.
    let body = json!({ "name": "Bob's Adobo", "barcode": CODE, "base_unit": "gram",
                       "nutrients_per_100": nutrients(90), "portions": [] });
    let (status, res) = srv
        .req(Method::POST, "/api/v1/foods/custom", Some(&bob), Some(body))
        .await;
    assert_eq!(status, axum::http::StatusCode::CONFLICT, "{res}");

    let mut op = create_food_op("cust_bbbbbbbb2222");
    op["name"] = json!("Bob's Adobo");
    op["barcode"] = json!(CODE);
    let batch = json!({ "operations": [
        op,
        { "op": "upsert_diary", "client_uuid": "d-bob", "logged_date": DATE, "meal_slot": "dinner",
          "food_id": "cust_bbbbbbbb2222", "portion_label": "1 bowl (300g)", "amount": 1,
          "unit": { "type": "portion", "gram_weight": 300 }, "portion_unit": "serv" }
    ]});
    let res = sync(&srv, &bob, &batch).await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 2, "{res}");

    let bob_id = srv.user_id("bob").await;
    assert_eq!(
        srv.sql_text(
            "SELECT name || '|' || owner_user_id || '|' || IFNULL(barcode, 'null') \
             FROM foods WHERE id = 'cust_bbbbbbbb2222'"
        )
        .await,
        format!("Bob's Adobo|{bob_id}|null")
    );
    assert_eq!(
        srv.sql_text("SELECT barcode FROM foods WHERE id = 'cust_aaaaaaaa1111'")
            .await,
        CODE
    );
    assert_eq!(
        srv.sql_i64(
            "SELECT COUNT(*) FROM diary_entries \
             WHERE client_uuid = 'd-bob' AND food_id = 'cust_bbbbbbbb2222'"
        )
        .await,
        1
    );

    // A replay finds bob's food by its id: still one food, one entry.
    let counts = diet_counts(&srv).await;
    assert_clean(&sync(&srv, &bob, &batch).await, 2);
    assert_eq!(diet_counts(&srv).await, counts);
}
