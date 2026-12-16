//! Quests: habit and task fields, dated recurrence history, computed streaks, priority reminders.

mod common;

use axum::http::{Method, StatusCode};
use chrono::{Duration, Utc};
use common::TestServer;
use salo_server::routes::quests::{daily_due, load_recurrence_history};
use serde_json::{json, Value};

async fn tag_id(srv: &TestServer, tok: &str, name: &str) -> String {
    let tags = srv.json(Method::GET, "/api/v1/tags", Some(tok), None).await;
    tags.as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("tag {name} missing: {tags}"))["id"]
        .as_str()
        .unwrap()
        .to_string()
}

async fn create_habit(srv: &TestServer, tok: &str, body: Value) -> Value {
    srv.json(Method::POST, "/api/v1/habits", Some(tok), Some(body))
        .await
}

async fn score(srv: &TestServer, tok: &str, id: &str, direction: &str, date: &str) {
    srv.json(
        Method::POST,
        &format!("/api/v1/habits/{id}/score"),
        Some(tok),
        Some(json!({ "direction": direction, "date": date })),
    )
    .await;
}

async fn habit_on(srv: &TestServer, tok: &str, id: &str, date: &str) -> Value {
    let list = srv
        .json(
            Method::GET,
            &format!("/api/v1/habits?date={date}"),
            Some(tok),
            None,
        )
        .await;
    list.as_array()
        .unwrap()
        .iter()
        .find(|h| h["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("habit {id} missing: {list}"))
}

async fn create_task(srv: &TestServer, tok: &str, body: Value) -> Value {
    srv.json(Method::POST, "/api/v1/tasks", Some(tok), Some(body))
        .await
}

async fn update_task(srv: &TestServer, tok: &str, id: &str, body: Value) -> Value {
    srv.json(
        Method::PUT,
        &format!("/api/v1/tasks/{id}"),
        Some(tok),
        Some(body),
    )
    .await
}

async fn task_on(srv: &TestServer, tok: &str, id: &str, date: &str) -> Value {
    let list = srv
        .json(
            Method::GET,
            &format!("/api/v1/tasks?date={date}"),
            Some(tok),
            None,
        )
        .await;
    list.as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("task {id} missing: {list}"))
}

async fn complete(srv: &TestServer, tok: &str, id: &str, date: &str) {
    srv.json(
        Method::POST,
        &format!("/api/v1/tasks/{id}/toggle"),
        Some(tok),
        Some(json!({ "date": date, "completed": true })),
    )
    .await;
}

fn calendar_day<'a>(month: &'a Value, date: &str) -> &'a Value {
    month["days"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["date"] == date)
        .unwrap_or_else(|| panic!("day {date} missing"))
}

async fn reminder_ids(srv: &TestServer, tok: &str) -> Vec<Value> {
    let body = srv
        .json(
            Method::GET,
            "/api/v1/notifications/upcoming",
            Some(tok),
            None,
        )
        .await;
    body["reminders"].as_array().unwrap().clone()
}

#[tokio::test]
async fn habit_fields_tags_and_period_counts() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let health = tag_id(&srv, &tok, "health").await;

    let habit = create_habit(
        &srv,
        &tok,
        json!({
            "title": "Stretch", "polarity": "positive",
            "reset_frequency": "weekly", "tag_ids": [health]
        }),
    )
    .await;
    assert_eq!(habit["reset_frequency"], "weekly");
    assert_eq!(habit["streak_protection"], false);
    assert_eq!(habit["tags"][0]["name"], "health");
    let id = habit["id"].as_str().unwrap();

    for date in ["2026-12-14", "2026-12-14", "2026-12-16"] {
        score(&srv, &tok, id, "up", date).await;
    }

    let wed = habit_on(&srv, &tok, id, "2026-12-16").await;
    assert_eq!(wed["period_up"], 3);
    assert_eq!(wed["period_down"], 0);
    assert_eq!(wed["positive_count"], 3);
    assert_eq!(wed["streak"], 1);
    assert_eq!(wed["tags"].as_array().unwrap().len(), 1);

    let next_week = habit_on(&srv, &tok, id, "2026-12-21").await;
    assert_eq!(next_week["period_up"], 0);
    assert_eq!(
        next_week["streak"], 1,
        "last week counts; this week is pending"
    );

    // Omitting tag_ids keeps the tags; tag_ids replaces them, skipping unknown ids.
    let renamed = srv
        .json(
            Method::PUT,
            &format!("/api/v1/habits/{id}"),
            Some(&tok),
            Some(json!({ "title": "Stretch more", "streak_protection": true })),
        )
        .await;
    assert_eq!(renamed["tags"][0]["name"], "health");
    assert_eq!(renamed["streak_protection"], true);
    let home = tag_id(&srv, &tok, "home").await;
    let retagged = srv
        .json(
            Method::PUT,
            &format!("/api/v1/habits/{id}"),
            Some(&tok),
            Some(json!({ "tag_ids": [home, "no-such-tag"] })),
        )
        .await;
    assert_eq!(retagged["tags"].as_array().unwrap().len(), 1);
    assert_eq!(retagged["tags"][0]["name"], "home");
    let (status, _) = srv
        .req(
            Method::POST,
            "/api/v1/habits",
            Some(&tok),
            Some(json!({ "title": "Read", "reset_frequency": "yearly" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn habit_tags_skip_unknown_and_foreign_ids() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let health = tag_id(&srv, &tok, "health").await;
    srv.sql_exec(
        "INSERT INTO users (id, username, password_hash, is_admin, created_at)
         VALUES ('u-bob', 'bob', 'x', 0, '2026-12-01T08:00:00+00:00')",
    )
    .await;
    srv.sql_exec(
        "INSERT INTO user_tags (id, user_id, name, color_hex, created_at)
         VALUES ('bob-tag', 'u-bob', 'garden', '#22c55e', '2026-12-01T08:00:00+00:00')",
    )
    .await;

    let habit = create_habit(
        &srv,
        &tok,
        json!({ "title": "Walk", "tag_ids": [health, "deleted-elsewhere", "bob-tag"] }),
    )
    .await;
    assert_eq!(habit["tags"].as_array().unwrap().len(), 1, "{habit}");
    assert_eq!(habit["tags"][0]["name"], "health");

    // An offline create whose tag was deleted on another device still lands through sync.
    let res = srv
        .json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&tok),
            Some(json!({ "operations": [
                { "op": "create_habit", "id": "h-offline", "title": "Read",
                  "tag_ids": [health, "deleted-elsewhere"] }
            ]})),
        )
        .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    let synced = habit_on(&srv, &tok, "h-offline", "2026-12-16").await;
    assert_eq!(synced["tags"].as_array().unwrap().len(), 1);
    assert_eq!(synced["tags"][0]["name"], "health");
}

#[tokio::test]
async fn negative_habit_streak() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let habit = create_habit(
        &srv,
        &tok,
        json!({ "title": "No sugar", "polarity": "negative" }),
    )
    .await;
    assert_eq!(habit["reset_frequency"], "daily");
    let id = habit["id"].as_str().unwrap();

    score(&srv, &tok, id, "down", "2026-12-12").await;

    let wed = habit_on(&srv, &tok, id, "2026-12-16").await;
    assert_eq!(wed["streak"], 3, "13, 14 and 15 succeed; 16 is pending");
    assert_eq!(wed["period_down"], 0);
    let sat = habit_on(&srv, &tok, id, "2026-12-12").await;
    assert_eq!(sat["period_down"], 1);
    assert_eq!(sat["streak"], 0, "a down today breaks the streak at once");
}

/// Created at 09:00 local on the 16th at UTC+11: the stored UTC time is the evening before.
#[tokio::test]
async fn habit_starts_on_the_client_date() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let negative = create_habit(
        &srv,
        &tok,
        json!({ "title": "No sugar", "polarity": "negative", "today": "2026-12-16" }),
    )
    .await;
    let positive = create_habit(
        &srv,
        &tok,
        json!({ "title": "Walk", "polarity": "positive", "streak_protection": true,
                "today": "2026-12-16" }),
    )
    .await;
    srv.sql_exec("UPDATE habits SET created_at = '2026-12-15T22:00:00+00:00'")
        .await;
    let (neg_id, pos_id) = (
        negative["id"].as_str().unwrap(),
        positive["id"].as_str().unwrap(),
    );

    let neg = habit_on(&srv, &tok, neg_id, "2026-12-16").await;
    assert_eq!(neg["streak"], 0, "the first day is still pending: {neg}");

    // Ups on the 16th and 17th, a real miss on the 18th, an up on the 19th: the one
    // protection charge covers the real miss, not a day before the habit existed.
    for date in ["2026-12-16", "2026-12-17", "2026-12-19"] {
        score(&srv, &tok, pos_id, "up", date).await;
    }
    let pos = habit_on(&srv, &tok, pos_id, "2026-12-19").await;
    assert_eq!(pos["streak"], 3, "{pos}");

    // `today` on an update and on the snapshot picks the reported day.
    let updated = srv
        .json(
            Method::PUT,
            &format!("/api/v1/habits/{pos_id}"),
            Some(&tok),
            Some(json!({ "title": "Walk far", "today": "2026-12-19" })),
        )
        .await;
    assert_eq!(updated["streak"], 3, "{updated}");
    assert_eq!(updated["period_up"], 1);
    let snapshot = srv
        .json(
            Method::GET,
            "/api/v1/quests/snapshot?today=2026-12-19",
            Some(&tok),
            None,
        )
        .await;
    let snap = snapshot["habits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["id"] == pos_id)
        .unwrap();
    assert_eq!(snap["streak"], 3, "{snap}");

    // Offline sync carries `today` too.
    let res = srv
        .json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&tok),
            Some(json!({ "operations": [
                { "op": "create_habit", "id": "h-offline", "title": "Stretch",
                  "today": "2026-12-16" }
            ]})),
        )
        .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(
        srv.sql_text("SELECT start_date FROM habits WHERE id = 'h-offline'")
            .await,
        "2026-12-16"
    );
}

#[tokio::test]
async fn recurrence_change_keeps_past() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Water the herbs",
            "recurrence": { "type": "daily" }, "today": "2026-12-01"
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    assert_eq!(
        daily["recurrence_history"],
        json!([{ "effective_from": "2026-12-01", "value": { "type": "daily" } }])
    );

    let weekdays = json!({ "type": "weekdays", "days": [1, 2, 3, 4, 5] });
    let updated = update_task(
        &srv,
        &tok,
        id,
        json!({ "recurrence": weekdays, "today": "2026-12-16" }),
    )
    .await;
    assert_eq!(
        updated["recurrence"], weekdays,
        "0.1.x clients read the current rule"
    );
    assert_eq!(updated["recurrence_history"].as_array().unwrap().len(), 2);
    assert_eq!(
        updated["recurrence_history"][1]["effective_from"],
        "2026-12-16"
    );

    // Sending the same rule again writes no history row.
    update_task(
        &srv,
        &tok,
        id,
        json!({ "recurrence": weekdays, "today": "2026-12-17" }),
    )
    .await;
    assert_eq!(
        srv.sql_i64(&format!(
            "SELECT COUNT(*) FROM task_recurrence_history WHERE task_id = '{id}'"
        ))
        .await,
        2
    );

    let month = srv
        .json(Method::GET, "/api/v1/calendar/2026/12", Some(&tok), None)
        .await;
    assert_eq!(calendar_day(&month, "2026-12-13")["daily_due_count"], 1);
    assert_eq!(calendar_day(&month, "2026-12-20")["daily_due_count"], 0);
    assert_eq!(calendar_day(&month, "2026-12-21")["daily_due_count"], 1);

    let sunday = srv
        .json(
            Method::GET,
            "/api/v1/calendar/day/2026-12-13",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(sunday["dailies_due"].as_array().unwrap().len(), 1);
    assert!(!task_on(&srv, &tok, id, "2026-12-20").await["due_on_date"]
        .as_bool()
        .unwrap());
    assert!(task_on(&srv, &tok, id, "2026-12-13").await["due_on_date"]
        .as_bool()
        .unwrap());
    assert!(!task_on(&srv, &tok, id, "2026-11-30").await["due_on_date"]
        .as_bool()
        .unwrap());

    let history = load_recurrence_history(&srv.pool, id).await.unwrap();
    assert_eq!(history.len(), 2);
    assert!(daily_due(&history, "2026-12-13"));
    assert!(!daily_due(&history, "2026-12-20"));
    assert!(!daily_due(&history, "2026-11-30"));

    // A change dated earlier than an existing row drops that later row.
    update_task(
        &srv,
        &tok,
        id,
        json!({ "recurrence": { "type": "weekly", "weekday": 1 }, "today": "2026-12-28" }),
    )
    .await;
    update_task(
        &srv,
        &tok,
        id,
        json!({ "recurrence": { "type": "daily" }, "today": "2026-12-22" }),
    )
    .await;
    let history = load_recurrence_history(&srv.pool, id).await.unwrap();
    let dates: Vec<&str> = history.iter().map(|h| h.effective_from.as_str()).collect();
    assert_eq!(dates, ["2026-12-01", "2026-12-16", "2026-12-22"]);
    assert!(
        daily_due(&history, "2026-12-29"),
        "the dropped weekly rule is gone"
    );
}

#[tokio::test]
async fn priority_and_urgent_reminders() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let urgent_tag = tag_id(&srv, &tok, "urgent").await;
    // GET /notifications/upcoming counts days from the server's UTC date.
    let due = (Utc::now().date_naive() + Duration::days(2))
        .format("%Y-%m-%d")
        .to_string();

    let urgent = create_task(
        &srv,
        &tok,
        json!({ "kind": "todo", "title": "Renew passport", "due_date": due, "priority": "urgent" }),
    )
    .await;
    assert_eq!(urgent["priority"], "urgent");
    assert_eq!(urgent["streak"], 0);
    let normal = create_task(
        &srv,
        &tok,
        json!({ "kind": "todo", "title": "Buy flour", "due_date": due }),
    )
    .await;
    assert_eq!(normal["priority"], "normal");
    let both = create_task(
        &srv,
        &tok,
        json!({
            "kind": "todo", "title": "Pay rent", "due_date": due,
            "priority": "urgent", "tag_ids": [urgent_tag]
        }),
    )
    .await;

    let reminders = reminder_ids(&srv, &tok).await;
    assert_eq!(reminders.len(), 2, "{reminders:?}");
    let passport = reminders
        .iter()
        .find(|r| r["task_id"] == urgent["id"])
        .expect("untagged urgent to-do is reminded");
    assert_eq!(passport["priority"], "urgent");
    assert_eq!(passport["matched_tags"], json!([]));
    let rent = reminders
        .iter()
        .find(|r| r["task_id"] == both["id"])
        .unwrap();
    assert_eq!(rent["matched_tags"], json!(["urgent"]));

    // Urgent to-dos are reminded even with no remind tags, but not with reminders off.
    srv.json(
        Method::PUT,
        "/api/v1/notifications/settings",
        Some(&tok),
        Some(json!({ "remind_tags": [] })),
    )
    .await;
    assert_eq!(reminder_ids(&srv, &tok).await.len(), 2);
    srv.json(
        Method::PUT,
        "/api/v1/notifications/settings",
        Some(&tok),
        Some(json!({ "enabled": false })),
    )
    .await;
    assert!(reminder_ids(&srv, &tok).await.is_empty());

    let (status, _) = srv
        .req(
            Method::POST,
            "/api/v1/tasks",
            Some(&tok),
            Some(json!({ "kind": "todo", "title": "Nap", "priority": "someday" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn daily_rule_cannot_be_removed() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Sweep the porch",
            "recurrence": { "type": "daily" }, "today": "2026-12-01"
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();

    let (status, body) = srv
        .req(
            Method::PUT,
            &format!("/api/v1/tasks/{id}"),
            Some(&tok),
            Some(json!({ "recurrence": null, "today": "2026-12-16" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "a daily needs a repeat rule");

    let history = load_recurrence_history(&srv.pool, id).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].effective_from, "2026-12-01");
    let past = task_on(&srv, &tok, id, "2026-12-10").await;
    assert_eq!(past["due_on_date"], true);
    assert_eq!(past["recurrence"], json!({ "type": "daily" }));
}

#[tokio::test]
async fn daily_streak_with_protection() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Feed the cat", "recurrence": { "type": "daily" },
            "streak_protection": true, "today": "2026-12-14"
        }),
    )
    .await;
    assert_eq!(daily["streak_protection"], true);
    let id = daily["id"].as_str().unwrap();
    complete(&srv, &tok, id, "2026-12-14").await;
    complete(&srv, &tok, id, "2026-12-16").await;

    assert_eq!(task_on(&srv, &tok, id, "2026-12-16").await["streak"], 2);

    update_task(&srv, &tok, id, json!({ "streak_protection": false })).await;
    assert_eq!(task_on(&srv, &tok, id, "2026-12-16").await["streak"], 1);
    assert_eq!(
        task_on(&srv, &tok, id, "2026-12-17").await["streak"],
        1,
        "today unfinished is pending"
    );
}

#[tokio::test]
async fn recurrence_interval_out_of_bounds_is_rejected() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    for every_n in [0, 366] {
        let rule =
            json!({ "type": "interval_days", "every_n": every_n, "anchor_date": "2026-12-01" });
        let (status, _) = srv
            .req(
                Method::POST,
                "/api/v1/tasks",
                Some(&tok),
                Some(json!({ "kind": "daily", "title": "Mop", "recurrence": rule })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "every_n {every_n}");
    }

    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Mop", "today": "2026-12-01",
            "recurrence": { "type": "interval_days", "every_n": 365, "anchor_date": "2026-12-01" }
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    let (status, _) = srv
        .req(
            Method::PUT,
            &format!("/api/v1/tasks/{id}"),
            Some(&tok),
            Some(json!({
                "recurrence": { "type": "interval_days", "every_n": 0, "anchor_date": "2026-12-01" }
            })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        srv.sql_i64(&format!(
            "SELECT COUNT(*) FROM task_recurrence_history WHERE task_id = '{id}'"
        ))
        .await,
        1
    );
}

#[tokio::test]
async fn recurrence_invalid_month_day_is_rejected() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let bad_rules = [
        json!({ "type": "monthly", "day_of_month": 0 }),
        json!({ "type": "monthly", "day_of_month": 32 }),
        json!({ "type": "interval_days", "every_n": 2, "anchor_date": "2026-02-30" }),
    ];
    for rule in &bad_rules {
        let (status, _) = srv
            .req(
                Method::POST,
                "/api/v1/tasks",
                Some(&tok),
                Some(json!({ "kind": "daily", "title": "Pay bills", "recurrence": rule })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{rule}");
    }

    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Pay bills", "today": "2026-12-01",
            "recurrence": { "type": "monthly", "day_of_month": 31 }
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    for rule in &bad_rules {
        let (status, _) = srv
            .req(
                Method::PUT,
                &format!("/api/v1/tasks/{id}"),
                Some(&tok),
                Some(json!({ "recurrence": rule, "today": "2026-12-16" })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{rule}");
    }
}

async fn push_routine(srv: &TestServer, tok: &str, weekdays: Value, today: &str) {
    srv.json(
        Method::POST,
        "/api/v1/workouts/routines",
        Some(tok),
        Some(json!({
            "name": "Push Day", "weekdays": weekdays, "today": today,
            "exercises": [{ "name": "Bench", "target_sets": 3, "target_reps": 8, "weight_kg": 40.0, "rest_sec": 90 }]
        })),
    )
    .await;
}

async fn finish_session(srv: &TestServer, tok: &str, date: &str) {
    let session = srv
        .json(
            Method::POST,
            "/api/v1/workouts/sessions",
            Some(tok),
            Some(json!({ "date": date })),
        )
        .await;
    let sid = session["id"].as_str().unwrap();
    srv.json(
        Method::POST,
        &format!("/api/v1/workouts/sessions/{sid}/done"),
        Some(tok),
        None,
    )
    .await;
}

#[tokio::test]
async fn month_shows_workout_and_urgent() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    push_routine(&srv, &tok, json!([1]), "2026-12-01").await;
    finish_session(&srv, &tok, "2026-12-07").await;
    create_task(
        &srv,
        &tok,
        json!({ "kind": "todo", "title": "Pay rent", "due_date": "2026-12-09", "priority": "urgent" }),
    )
    .await;

    let month = srv
        .json(
            Method::GET,
            "/api/v1/calendar/2026/12?today=2026-12-16",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(calendar_day(&month, "2026-12-07")["workout_status"], "done");
    assert_eq!(
        calendar_day(&month, "2026-12-14")["workout_status"],
        "missed"
    );
    assert_eq!(
        calendar_day(&month, "2026-12-21")["workout_status"],
        "scheduled"
    );
    assert_eq!(calendar_day(&month, "2026-12-09")["urgent_count"], 1);
    assert!(calendar_day(&month, "2026-12-08")["workout_status"].is_null());

    let day = srv
        .json(
            Method::GET,
            "/api/v1/calendar/day/2026-12-07?today=2026-12-16",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(day["workout"]["session"]["status"], "done");
}

#[tokio::test]
async fn month_status_agrees_with_resolve_day_plan() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let uid = srv.user_id("alice").await;
    push_routine(&srv, &tok, json!([1, 4]), "2026-12-01").await;
    srv.json(
        Method::PUT,
        "/api/v1/workouts/overrides/2026-12-14",
        Some(&tok),
        Some(json!({ "kind": "rest" })),
    )
    .await;
    srv.json(
        Method::POST,
        "/api/v1/workouts/overrides/swap",
        Some(&tok),
        Some(json!({ "date_a": "2026-12-21", "date_b": "2026-12-23" })),
    )
    .await;

    let month = srv
        .json(
            Method::GET,
            "/api/v1/calendar/2026/12?today=2026-12-01",
            Some(&tok),
            None,
        )
        .await;
    let plans = salo_server::routes::workouts::resolve_day_plans(
        &srv.pool,
        &uid,
        "2026-12-01",
        "2026-12-31",
    )
    .await
    .unwrap();
    assert_eq!(plans.len(), 31);
    for plan in &plans {
        let single = salo_server::routes::workouts::resolve_day_plan(&srv.pool, &uid, &plan.date)
            .await
            .unwrap();
        assert_eq!(
            serde_json::to_value(plan).unwrap(),
            serde_json::to_value(&single).unwrap(),
            "range and single plan differ on {}",
            plan.date
        );
        let expected = match plan.kind.as_str() {
            "rest" => json!("rest"),
            "routine" => json!("scheduled"),
            _ => Value::Null,
        };
        assert_eq!(
            calendar_day(&month, &plan.date)["workout_status"],
            expected,
            "status on {}",
            plan.date
        );
    }
    assert_eq!(calendar_day(&month, "2026-12-14")["workout_status"], "rest");
    assert_eq!(calendar_day(&month, "2026-12-21")["workout_status"], "rest");
    assert_eq!(
        calendar_day(&month, "2026-12-23")["workout_status"],
        "scheduled"
    );
}

#[tokio::test]
async fn consistency_levels_and_summary() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Water the herbs",
            "recurrence": { "type": "daily" }, "today": "2026-12-01"
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    for date in ["2026-12-14", "2026-12-16"] {
        srv.json(
            Method::POST,
            &format!("/api/v1/tasks/{id}/toggle"),
            Some(&tok),
            Some(json!({ "date": date })),
        )
        .await;
    }

    let res = srv
        .json(
            Method::GET,
            "/api/v1/consistency?end=2026-12-16&weeks=1",
            Some(&tok),
            None,
        )
        .await;
    let days = res["days"].as_array().unwrap();
    assert_eq!(days.len(), 7);
    assert_eq!(days[0]["date"], "2026-12-14");
    assert_eq!(days[6]["date"], "2026-12-20");
    let levels: Vec<Value> = days.iter().map(|d| d["level"].clone()).collect();
    assert_eq!(
        levels,
        vec![
            json!(4),
            json!(0),
            json!(4),
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null
        ]
    );
    assert_eq!(res["summary"]["active_days"], 2);
    assert_eq!(res["summary"]["current_streak"], 1);
    assert_eq!(res["summary"]["best_streak"], 1);
    assert_eq!(res["summary"]["completion_pct"], 66.7);

    let (status, _) = srv
        .req(Method::GET, "/api/v1/consistency?weeks=0", Some(&tok), None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn year_view_has_every_day() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let year = srv
        .json(
            Method::GET,
            "/api/v1/calendar/year/2026?today=2026-12-16",
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(year["year"], 2026);
    assert_eq!(year["days"].as_array().unwrap().len(), 365);
    let leap = srv
        .json(Method::GET, "/api/v1/calendar/year/2028", Some(&tok), None)
        .await;
    assert_eq!(leap["days"].as_array().unwrap().len(), 366);
}

async fn consistency(srv: &TestServer, tok: &str, end: &str) -> Value {
    srv.json(
        Method::GET,
        &format!("/api/v1/consistency?end={end}&weeks=1"),
        Some(tok),
        None,
    )
    .await
}

fn levels(res: &Value) -> Vec<Value> {
    res["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["level"].clone())
        .collect()
}

#[tokio::test]
async fn archiving_a_daily_keeps_past_squares() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Water the herbs",
            "recurrence": { "type": "daily" }, "today": "2026-12-01"
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    for date in ["2026-12-14", "2026-12-15", "2026-12-16"] {
        srv.json(
            Method::POST,
            &format!("/api/v1/tasks/{id}/toggle"),
            Some(&tok),
            Some(json!({ "date": date })),
        )
        .await;
    }
    let n = Value::Null;
    let before = consistency(&srv, &tok, "2026-12-20").await;
    assert_eq!(
        levels(&before),
        vec![
            json!(4),
            json!(4),
            json!(4),
            json!(0),
            json!(0),
            json!(0),
            json!(0)
        ]
    );

    // The calendar's past squares count the daily, before and after archiving.
    let past_counts = || async {
        let month = srv
            .json(
                Method::GET,
                "/api/v1/calendar/2026/12?today=2026-12-20",
                Some(&tok),
                None,
            )
            .await;
        let day = srv
            .json(
                Method::GET,
                "/api/v1/calendar/day/2026-12-15?today=2026-12-20",
                Some(&tok),
                None,
            )
            .await;
        let past = calendar_day(&month, "2026-12-15");
        let later = calendar_day(&month, "2026-12-18");
        (
            past["daily_due_count"].as_i64().unwrap(),
            past["daily_completed_count"].as_i64().unwrap(),
            later["daily_due_count"].as_i64().unwrap(),
            day["dailies_due"].as_array().unwrap().len(),
        )
    };
    assert_eq!(past_counts().await, (1, 1, 1, 1));

    let archived = update_task(
        &srv,
        &tok,
        id,
        json!({ "archived": true, "today": "2026-12-17" }),
    )
    .await;
    assert_eq!(archived["recurrence"], json!({ "type": "daily" }));
    assert_eq!(
        past_counts().await,
        (1, 1, 0, 1),
        "past days keep the daily; from the archive date on it is not due"
    );
    let after = consistency(&srv, &tok, "2026-12-20").await;
    assert_eq!(
        levels(&after),
        vec![
            json!(4),
            json!(4),
            json!(4),
            n.clone(),
            n.clone(),
            n.clone(),
            n.clone()
        ]
    );
    assert_eq!(after["summary"]["best_streak"], 3);

    update_task(
        &srv,
        &tok,
        id,
        json!({ "archived": false, "today": "2026-12-19" }),
    )
    .await;
    let back = consistency(&srv, &tok, "2026-12-20").await;
    assert_eq!(
        levels(&back),
        vec![
            json!(4),
            json!(4),
            json!(4),
            n.clone(),
            n,
            json!(0),
            json!(0)
        ]
    );
}

async fn month_dec_2026(srv: &TestServer, tok: &str) -> Value {
    srv.json(
        Method::GET,
        "/api/v1/calendar/2026/12?today=2026-12-17",
        Some(tok),
        None,
    )
    .await
}

fn daily_counts(month: &Value, date: &str) -> (i64, i64) {
    let day = calendar_day(month, date);
    (
        day["daily_due_count"].as_i64().unwrap(),
        day["daily_completed_count"].as_i64().unwrap(),
    )
}

#[tokio::test]
async fn archiving_a_daily_ticked_today_keeps_today() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Water the herbs",
            "recurrence": { "type": "daily" }, "today": "2026-12-01"
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    complete(&srv, &tok, id, "2026-12-17").await;

    update_task(
        &srv,
        &tok,
        id,
        json!({ "archived": true, "today": "2026-12-17" }),
    )
    .await;
    let month = month_dec_2026(&srv, &tok).await;
    assert_eq!(
        daily_counts(&month, "2026-12-17"),
        (1, 1),
        "today's tick keeps today's square"
    );
    assert_eq!(
        daily_counts(&month, "2026-12-18").0,
        0,
        "the never-due rule starts tomorrow"
    );
    // 2026-12-17 is a Thursday.
    assert_eq!(
        levels(&consistency(&srv, &tok, "2026-12-17").await)[3],
        json!(4)
    );

    // Undo on the same day brings tomorrow's schedule back and leaves today's tick alone.
    update_task(
        &srv,
        &tok,
        id,
        json!({ "archived": false, "today": "2026-12-17" }),
    )
    .await;
    let month = month_dec_2026(&srv, &tok).await;
    assert_eq!(daily_counts(&month, "2026-12-18").0, 1);
    assert_eq!(daily_counts(&month, "2026-12-17").1, 1);
}

#[tokio::test]
async fn archiving_an_unticked_daily_hides_today() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Water the herbs",
            "recurrence": { "type": "daily" }, "today": "2026-12-01"
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    complete(&srv, &tok, id, "2026-12-16").await;

    // Through the offline sync path, as the app archives.
    let res = srv
        .json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&tok),
            Some(json!({ "operations": [{
                "op": "update_task", "id": id, "archived": true, "today": "2026-12-17"
            }]})),
        )
        .await;
    assert!(res["errors"].as_array().unwrap().is_empty(), "{res}");

    let month = month_dec_2026(&srv, &tok).await;
    assert_eq!(daily_counts(&month, "2026-12-16"), (1, 1));
    assert_eq!(
        daily_counts(&month, "2026-12-17").0,
        0,
        "an unticked daily is not due from the archive date on"
    );
}

#[tokio::test]
async fn archived_habit_logs_still_count() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let habit = create_habit(
        &srv,
        &tok,
        json!({ "title": "Stretch", "polarity": "positive", "today": "2026-12-01" }),
    )
    .await;
    let id = habit["id"].as_str().unwrap();
    score(&srv, &tok, id, "up", "2026-12-15").await;
    srv.json(
        Method::PUT,
        &format!("/api/v1/habits/{id}"),
        Some(&tok),
        Some(json!({ "archived": true })),
    )
    .await;
    let res = consistency(&srv, &tok, "2026-12-16").await;
    assert_eq!(res["days"][1]["date"], "2026-12-15");
    assert_eq!(res["days"][1]["level"], 4);
}

#[tokio::test]
async fn completion_pct_stays_within_100_with_unplanned_sessions() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Water the herbs",
            "recurrence": { "type": "daily" }, "today": "2026-12-01"
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    for date in ["2026-12-14", "2026-12-15"] {
        srv.json(
            Method::POST,
            &format!("/api/v1/tasks/{id}/toggle"),
            Some(&tok),
            Some(json!({ "date": date })),
        )
        .await;
        finish_session(&srv, &tok, date).await;
    }
    let res = consistency(&srv, &tok, "2026-12-15").await;
    assert_eq!(res["summary"]["completion_pct"], 100.0);

    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    finish_session(&srv, &tok, "2026-12-14").await;
    let res = consistency(&srv, &tok, "2026-12-16").await;
    assert_eq!(res["days"][0]["level"], 4);
    assert_eq!(res["summary"]["completion_pct"], 100.0);
}

#[tokio::test]
async fn rule_edit_on_archived_daily_stays_hidden() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let daily = create_task(
        &srv,
        &tok,
        json!({
            "kind": "daily", "title": "Water the herbs",
            "recurrence": { "type": "daily" }, "today": "2026-12-01"
        }),
    )
    .await;
    let id = daily["id"].as_str().unwrap();
    update_task(
        &srv,
        &tok,
        id,
        json!({ "archived": true, "today": "2026-12-10" }),
    )
    .await;

    let weekly = json!({ "type": "weekly", "weekday": 1 });
    for body in [
        json!({ "recurrence": weekly, "today": "2026-12-12" }),
        json!({ "recurrence": weekly, "archived": true, "today": "2026-12-12" }),
    ] {
        let edited = update_task(&srv, &tok, id, body).await;
        assert_eq!(edited["recurrence"], weekly);
        let last = edited["recurrence_history"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        assert_eq!(last["value"], json!({ "type": "weekdays", "days": [] }));
        assert_eq!(last["effective_from"], "2026-12-10");
    }
    let day = srv
        .json(
            Method::GET,
            "/api/v1/tasks?date=2026-12-14",
            Some(&tok),
            None,
        )
        .await;
    let task = day
        .as_array()
        .and_then(|l| l.iter().find(|t| t["id"] == id));
    assert!(task.is_none_or(|t| t["due_on_date"] == false), "{day}");
    let res = consistency(&srv, &tok, "2026-12-16").await;
    assert_eq!(res["days"][0]["level"], Value::Null);

    let back = update_task(
        &srv,
        &tok,
        id,
        json!({ "archived": false, "today": "2026-12-15" }),
    )
    .await;
    assert_eq!(back["recurrence"], weekly);
    let last = back["recurrence_history"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(last["value"], weekly);
    assert_eq!(last["effective_from"], "2026-12-15");
}
