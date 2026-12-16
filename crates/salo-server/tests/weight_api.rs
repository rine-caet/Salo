//! Weight: one entry per date, edit/delete, milestones and the weigh-in reward.

mod common;

use axum::http::{Method, StatusCode};
use common::TestServer;
use serde_json::{json, Value};

const DATE: &str = "2026-12-16";

async fn post_weight(srv: &TestServer, token: &str, date: &str, kg: f64, cuid: &str) -> Value {
    srv.json(
        Method::POST,
        "/api/v1/weight",
        Some(token),
        Some(json!({ "client_uuid": cuid, "logged_date": date, "weight_kg": kg })),
    )
    .await
}

async fn rows_for(srv: &TestServer, date: &str) -> i64 {
    srv.sql_i64(&format!(
        "SELECT COUNT(*) FROM weight_logs WHERE logged_date = '{date}'"
    ))
    .await
}

async fn xp(srv: &TestServer, token: &str) -> i64 {
    let body = srv
        .json(Method::GET, "/api/v1/hero", Some(token), None)
        .await;
    body["profile"]["xp"].as_i64().unwrap()
}

async fn tenths(srv: &TestServer, id: &str) -> i64 {
    srv.sql_i64(&format!(
        "SELECT CAST(ROUND(weight_kg * 10) AS INTEGER) FROM weight_logs WHERE id = '{id}'"
    ))
    .await
}

/// Creates the profile row the weight route updates.
async fn setup_profile(srv: &TestServer, token: &str) {
    srv.json(
        Method::PUT,
        "/api/v1/profile",
        Some(token),
        Some(json!({
            "sex": "male", "age_years": 26, "height_cm": 172.0, "current_weight_kg": 80.0,
            "activity_level": "moderately_active", "goal_type": "lose", "weekly_rate_kg": 0.4,
            "macro_preset": "evidence_based", "custom_macros": null,
            "include_exercise_in_budget": false, "unit_system": "metric"
        })),
    )
    .await;
}

#[tokio::test]
async fn second_log_same_date_updates() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "password123").await;
    setup_profile(&srv, &token).await;

    let first = post_weight(&srv, &token, DATE, 76.6, "c-1").await;
    let second = post_weight(&srv, &token, DATE, 76.4, "c-2").await;
    assert_eq!(second["id"], first["id"], "same stored row");
    assert_eq!(
        second["client_uuid"], "c-2",
        "echoes the request's client_uuid"
    );

    let body = srv
        .json(Method::GET, "/api/v1/weight?days=3650", Some(&token), None)
        .await;
    let logs: Vec<&Value> = body["logs"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["logged_date"] == DATE)
        .collect();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0]["weight_kg"], 76.4);
    assert_eq!(
        srv.sql_text("SELECT client_uuid FROM weight_logs").await,
        "c-1",
        "stored row keeps its own client_uuid"
    );
    // Replaying the first request is still idempotent and does not revert the value.
    post_weight(&srv, &token, DATE, 76.6, "c-1").await;
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM weight_logs WHERE weight_kg = 76.4")
            .await,
        1
    );
}

#[tokio::test]
async fn upgraded_duplicates_survive() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "password123").await;
    setup_profile(&srv, &token).await;
    let uid = srv.user_id("rine").await;
    for (i, kg) in [78.0, 77.5, 77.0].iter().enumerate() {
        srv.sql_exec(&format!(
            "INSERT INTO weight_logs (id, client_uuid, user_id, logged_date, weight_kg, note, created_at) \
             VALUES ('d{i}', NULL, '{uid}', '{DATE}', {kg}, NULL, '2026-12-16T0{i}:00:00+00:00')"
        ))
        .await;
    }

    let res = post_weight(&srv, &token, DATE, 76.0, "c-new").await;
    assert_eq!(res["id"], "d2", "the latest duplicate is updated");
    assert_eq!(rows_for(&srv, DATE).await, 3);
    assert_eq!(tenths(&srv, "d2").await, 760);
    assert_eq!(tenths(&srv, "d0").await, 780);
    assert_eq!(tenths(&srv, "d1").await, 775);
}

#[tokio::test]
async fn weigh_in_reward_once_per_day() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "password123").await;
    setup_profile(&srv, &token).await;
    let before = xp(&srv, &token).await;

    let first = post_weight(&srv, &token, DATE, 76.6, "c-1").await;
    post_weight(&srv, &token, DATE, 76.4, "c-2").await;
    assert_eq!(xp(&srv, &token).await, before + 5);

    let id = first["id"].as_str().unwrap();
    srv.json(
        Method::DELETE,
        &format!("/api/v1/weight/{id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(xp(&srv, &token).await, before);
    assert_eq!(rows_for(&srv, DATE).await, 0);

    // Edit moving the only entry to another date moves the reward with it.
    let again = post_weight(&srv, &token, DATE, 76.0, "c-3").await;
    assert_eq!(xp(&srv, &token).await, before + 5);
    let id = again["id"].as_str().unwrap();
    srv.json(
        Method::PUT,
        &format!("/api/v1/weight/{id}"),
        Some(&token),
        Some(json!({ "logged_date": "2026-12-17" })),
    )
    .await;
    assert_eq!(
        xp(&srv, &token).await,
        before + 5,
        "reversed old date, awarded new date"
    );
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM reward_events WHERE reversed_at IS NULL AND occurred_on = '2026-12-17'")
            .await,
        1
    );

    // Moving onto an occupied date is refused.
    let other = post_weight(&srv, &token, DATE, 75.0, "c-4").await;
    let (status, _) = srv
        .req(
            Method::PUT,
            &format!("/api/v1/weight/{}", other["id"].as_str().unwrap()),
            Some(&token),
            Some(json!({ "logged_date": "2026-12-17" })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = srv
        .req(Method::DELETE, "/api/v1/weight/nope", Some(&token), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn milestones_crud_and_reached() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "password123").await;
    setup_profile(&srv, &token).await;
    post_weight(&srv, &token, "2026-12-15", 77.0, "c-1").await;

    let m = srv
        .json(
            Method::POST,
            "/api/v1/weight/milestones",
            Some(&token),
            Some(json!({ "id": "m-1", "label": "First flag", "target_kg": 76.0, "today": DATE })),
        )
        .await;
    assert_eq!(m["start_kg"], 77.0);
    assert!(m["reached_on"].is_null());

    // Re-creating with the same id returns the existing row.
    let again = srv
        .json(
            Method::POST,
            "/api/v1/weight/milestones",
            Some(&token),
            Some(json!({ "id": "m-1", "label": "Other", "target_kg": 70.0, "today": DATE })),
        )
        .await;
    assert_eq!(again["label"], "First flag");

    // A weigh-in before the start date does not count; one after the target does.
    post_weight(&srv, &token, "2026-12-14", 75.0, "c-0").await;
    let list = srv
        .json(Method::GET, "/api/v1/weight/milestones", Some(&token), None)
        .await;
    assert!(
        list[0]["reached_on"].is_null(),
        "weigh-in before start_date ignored"
    );

    post_weight(&srv, &token, "2026-12-18", 75.9, "c-2").await;
    let list = srv
        .json(Method::GET, "/api/v1/weight/milestones", Some(&token), None)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["reached_on"], "2026-12-18");

    let upd = srv
        .json(
            Method::PUT,
            "/api/v1/weight/milestones/m-1",
            Some(&token),
            Some(json!({ "label": "Renamed" })),
        )
        .await;
    assert_eq!(upd["label"], "Renamed");
    assert_eq!(upd["start_kg"], 77.0);
    assert_eq!(upd["reached_on"], "2026-12-18");

    let (status, _) = srv
        .req(
            Method::POST,
            "/api/v1/weight/milestones",
            Some(&token),
            Some(json!({ "label": "   ", "target_kg": 70.0 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    srv.json(
        Method::DELETE,
        "/api/v1/weight/milestones/m-1",
        Some(&token),
        None,
    )
    .await;
    let (status, _) = srv
        .req(
            Method::DELETE,
            "/api/v1/weight/milestones/m-1",
            Some(&token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn merged_client_id_reaches_its_row() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "password123").await;
    setup_profile(&srv, &token).await;
    let before = xp(&srv, &token).await;

    let first = post_weight(&srv, &token, DATE, 76.6, "c-1").await;
    let row_id = first["id"].as_str().unwrap().to_string();
    // A second device's weigh-in on the same date merges into the first row.
    post_weight(&srv, &token, DATE, 76.4, "c-2").await;

    // Its edit, addressed to its own client id, lands on the row it merged into.
    let edited = srv
        .json(
            Method::PUT,
            "/api/v1/weight/c-2",
            Some(&token),
            Some(json!({ "weight_kg": 76.0 })),
        )
        .await;
    assert_eq!(edited["id"], row_id.as_str());
    assert_eq!(tenths(&srv, &row_id).await, 760);
    assert_eq!(rows_for(&srv, DATE).await, 1);

    // Replaying the merged POST changes nothing.
    let replay = post_weight(&srv, &token, DATE, 76.4, "c-2").await;
    assert_eq!(replay["id"], row_id.as_str());
    assert_eq!(tenths(&srv, &row_id).await, 760);

    // So does its delete, through offline sync.
    let res = srv
        .json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&token),
            Some(json!({ "operations": [{ "op": "delete_weight", "id": "c-2" }] })),
        )
        .await;
    assert_eq!(res["errors"], json!([]), "{res}");
    assert_eq!(res["processed"], 1, "{res}");
    assert_eq!(rows_for(&srv, DATE).await, 0);
    assert_eq!(xp(&srv, &token).await, before);
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM weight_log_aliases").await,
        0,
        "the alias goes with its row"
    );
}

#[tokio::test]
async fn put_through_alias_echoes_callers_id() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "password123").await;
    setup_profile(&srv, &token).await;

    let first = post_weight(&srv, &token, DATE, 75.0, "w-a").await;
    // Merges into the first entry: `w-b` is now an alias of that row.
    post_weight(&srv, &token, DATE, 74.0, "w-b").await;

    let through_alias = srv
        .json(
            Method::PUT,
            "/api/v1/weight/w-b",
            Some(&token),
            Some(json!({ "weight_kg": 73.5 })),
        )
        .await;
    assert_eq!(through_alias["client_uuid"], "w-b", "{through_alias}");
    assert_eq!(through_alias["id"], first["id"]);

    let own = srv
        .json(
            Method::PUT,
            "/api/v1/weight/w-a",
            Some(&token),
            Some(json!({ "weight_kg": 73.4 })),
        )
        .await;
    assert_eq!(own["client_uuid"], "w-a", "{own}");
}

#[tokio::test]
async fn dates_must_be_exact() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "password123").await;
    for bad in [" 2026-12-16", "2026-1-5", "+2026-12-16", "9999-12-31"] {
        let (status, body) = srv
            .req(
                Method::POST,
                "/api/v1/weight",
                Some(&token),
                Some(json!({ "logged_date": bad, "weight_kg": 80.0 })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad:?}: {body}");
    }
    assert_eq!(srv.sql_i64("SELECT COUNT(*) FROM weight_logs").await, 0);
}

#[tokio::test]
async fn milestone_target_date_can_be_cleared() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "password123").await;
    setup_profile(&srv, &token).await;
    srv.json(
        Method::POST,
        "/api/v1/weight/milestones",
        Some(&token),
        Some(json!({ "id": "m-1", "label": "Spring", "target_kg": 76.0,
                     "target_date": "2027-03-01", "today": DATE })),
    )
    .await;
    let put = |body: Value| {
        srv.json(
            Method::PUT,
            "/api/v1/weight/milestones/m-1",
            Some(&token),
            Some(body),
        )
    };

    let kept = put(json!({ "label": "Spring flag" })).await;
    assert_eq!(kept["target_date"], "2027-03-01", "omitted keeps it");
    let cleared = put(json!({ "target_date": null })).await;
    assert!(
        cleared["target_date"].is_null(),
        "null clears it: {cleared}"
    );
    assert_eq!(cleared["label"], "Spring flag");
    let set = put(json!({ "target_date": "2027-04-01" })).await;
    assert_eq!(set["target_date"], "2027-04-01");
}
