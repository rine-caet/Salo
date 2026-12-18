mod common;

use axum::http::{Method, StatusCode};
use common::TestServer;
use serde_json::{json, Value};

/// A Tuesday.
const DATE: &str = "2026-12-15";

async fn setup() -> (TestServer, String) {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("drinker", "water-pass-123").await;
    (srv, tok)
}

async fn add(srv: &TestServer, tok: &str, body: Value) -> (StatusCode, Value) {
    srv.req(Method::POST, "/api/v1/water", Some(tok), Some(body))
        .await
}

async fn day(srv: &TestServer, tok: &str, date: &str) -> Value {
    srv.json(
        Method::GET,
        &format!("/api/v1/water/{date}"),
        Some(tok),
        None,
    )
    .await
}

async fn xp(srv: &TestServer, tok: &str) -> i64 {
    srv.json(Method::GET, "/api/v1/hero", Some(tok), None).await["profile"]["xp"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn water_add_list_delete() {
    let (srv, tok) = setup().await;
    let (st, a) = add(&srv, &tok, json!({"date": DATE, "ml": 250})).await;
    assert_eq!(st, StatusCode::OK, "{a}");
    let (st, _) = add(&srv, &tok, json!({"date": DATE, "ml": 500})).await;
    assert_eq!(st, StatusCode::OK);
    let d = day(&srv, &tok, DATE).await;
    assert_eq!(d["date"], DATE);
    assert_eq!(d["total_ml"], 750);
    assert_eq!(d["goal_ml"], 2000);
    let entries = d["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["ml"], 250, "oldest first");

    let id = a["entry"]["id"].as_str().unwrap();
    let (st, _) = srv
        .req(Method::DELETE, &format!("/api/v1/water/{id}"), Some(&tok), None)
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert_eq!(day(&srv, &tok, DATE).await["total_ml"], 500);

    let (st, _) = srv
        .req(Method::DELETE, "/api/v1/water/nope", Some(&tok), None)
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    // Another day stays empty.
    assert_eq!(day(&srv, &tok, "2026-12-16").await["total_ml"], 0);
}

#[tokio::test]
async fn water_add_is_idempotent_on_client_uuid() {
    let (srv, tok) = setup().await;
    let body = json!({"client_uuid": "c-1", "date": DATE, "ml": 250});
    let (_, first) = add(&srv, &tok, body.clone()).await;
    let (st, again) = add(&srv, &tok, body).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(first["entry"]["id"], again["entry"]["id"]);
    assert!(again["rpg_delta"].is_null());
    assert_eq!(day(&srv, &tok, DATE).await["entries"].as_array().unwrap().len(), 1);
    // Delete by client id.
    let (st, _) = srv
        .req(Method::DELETE, "/api/v1/water/c-1", Some(&tok), None)
        .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
    assert_eq!(day(&srv, &tok, DATE).await["total_ml"], 0);
}

#[tokio::test]
async fn water_rejects_bad_amounts_and_dates() {
    let (srv, tok) = setup().await;
    for body in [
        json!({"date": DATE, "ml": 0}),
        json!({"date": DATE, "ml": 2001}),
        json!({"date": "2026-13-01", "ml": 250}),
    ] {
        let (st, _) = add(&srv, &tok, body.clone()).await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{body}");
    }
    let (st, _) = srv
        .req(Method::GET, "/api/v1/water/2026-13-01", Some(&tok), None)
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn water_goal_rewards_once_per_day() {
    let (srv, tok) = setup().await;
    srv.json(
        Method::PUT,
        "/api/v1/preferences",
        Some(&tok),
        Some(json!({"water_goal_ml": 500})),
    )
    .await;
    let before = xp(&srv, &tok).await;
    let (_, a) = add(&srv, &tok, json!({"date": DATE, "ml": 250})).await;
    assert!(a["rpg_delta"].is_null(), "under the goal: {a}");
    let (_, b) = add(&srv, &tok, json!({"date": DATE, "ml": 250})).await;
    assert!(!b["rpg_delta"].is_null(), "goal reached: {b}");
    let id = a["entry"]["id"].as_str().unwrap();
    srv.req(Method::DELETE, &format!("/api/v1/water/{id}"), Some(&tok), None)
        .await;
    let (_, c) = add(&srv, &tok, json!({"date": DATE, "ml": 250})).await;
    assert!(c["rpg_delta"].is_null(), "already rewarded today: {c}");
    assert_eq!(xp(&srv, &tok).await - before, 10);
}

#[tokio::test]
async fn sync_replays_water_add_then_delete() {
    let (srv, tok) = setup().await;
    let batch = json!({ "operations": [
        {"op": "add_water", "client_uuid": "u1", "date": DATE, "ml": 250},
        {"op": "delete_water", "id": "u1"},
        {"op": "add_water", "client_uuid": "u2", "date": DATE, "ml": 300},
    ]});
    let r = srv
        .json(Method::POST, "/api/v1/sync/batch", Some(&tok), Some(batch.clone()))
        .await;
    assert_eq!(r["errors"], json!([]), "{r}");
    let d = day(&srv, &tok, DATE).await;
    assert_eq!(d["entries"].as_array().unwrap().len(), 1);
    assert_eq!(d["total_ml"], 300);

    let r = srv
        .json(Method::POST, "/api/v1/sync/batch", Some(&tok), Some(batch))
        .await;
    assert_eq!(r["errors"], json!([]), "{r}");
    let d = day(&srv, &tok, DATE).await;
    assert_eq!(d["entries"].as_array().unwrap().len(), 1);
    assert_eq!(d["total_ml"], 300);
}

#[tokio::test]
async fn export_includes_water_entries() {
    let (srv, tok) = setup().await;
    add(&srv, &tok, json!({"date": DATE, "ml": 250})).await;
    let (_, gone) = add(&srv, &tok, json!({"date": DATE, "ml": 400})).await;
    let id = gone["entry"]["id"].as_str().unwrap();
    srv.req(Method::DELETE, &format!("/api/v1/water/{id}"), Some(&tok), None)
        .await;
    let exported = srv
        .json(Method::GET, "/api/v1/export/json", Some(&tok), None)
        .await;
    let rows = exported["water_entries"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "live rows only");
    assert_eq!(rows[0]["date"], DATE);
    assert_eq!(rows[0]["ml"], 250);
}

async fn quick_food(srv: &TestServer, tok: &str, date: &str) {
    srv.json(
        Method::POST,
        "/api/v1/diary/quick-add",
        Some(tok),
        Some(json!({"logged_date": date, "meal_slot": "lunch", "label": "Soup", "kcal": 300.0})),
    )
    .await;
}

#[tokio::test]
async fn calendar_month_has_water_and_food_counts() {
    let (srv, tok) = setup().await;
    quick_food(&srv, &tok, "2026-12-03").await;
    quick_food(&srv, &tok, "2026-12-03").await;
    add(&srv, &tok, json!({"date": "2026-12-03", "ml": 250})).await;
    add(&srv, &tok, json!({"date": "2026-12-03", "ml": 500})).await;
    let (_, gone) = add(&srv, &tok, json!({"date": "2026-12-03", "ml": 900})).await;
    let id = gone["entry"]["id"].as_str().unwrap();
    srv.req(Method::DELETE, &format!("/api/v1/water/{id}"), Some(&tok), None)
        .await;
    let month = srv
        .json(Method::GET, "/api/v1/calendar/2026/12", Some(&tok), None)
        .await;
    assert_eq!(month["days"][2]["food_entries"], 2);
    assert_eq!(month["days"][2]["water_ml"], 750);
    assert_eq!(month["days"][3]["food_entries"], 0);
    assert_eq!(month["days"][3]["water_ml"], 0);
}

#[tokio::test]
async fn calendar_day_has_water_total() {
    let (srv, tok) = setup().await;
    add(&srv, &tok, json!({"date": DATE, "ml": 400})).await;
    let d = srv
        .json(Method::GET, &format!("/api/v1/calendar/day/{DATE}"), Some(&tok), None)
        .await;
    assert_eq!(d["water_ml"], 400);
}

#[tokio::test]
async fn recap_reports_water() {
    let (srv, tok) = setup().await;
    add(&srv, &tok, json!({"date": DATE, "ml": 600})).await;
    let r = srv
        .json(
            Method::GET,
            &format!("/api/v1/hero/recap/{DATE}?today={DATE}"),
            Some(&tok),
            None,
        )
        .await;
    assert_eq!(r["water_ml"], 600);
    assert_eq!(r["water_goal_ml"], 2000);
}

/// A glass logged offline keeps the time it was logged, not the time it synced.
#[tokio::test]
async fn water_keeps_the_time_it_was_logged() {
    let (srv, tok) = setup().await;
    let batch = json!({ "operations": [
        {"op": "add_water", "client_uuid": "t1", "date": DATE, "ml": 250,
         "created_at": "2026-12-15T08:00:00+11:00"},
    ]});
    let r = srv
        .json(Method::POST, "/api/v1/sync/batch", Some(&tok), Some(batch))
        .await;
    assert_eq!(r["errors"], json!([]), "{r}");
    let d = day(&srv, &tok, DATE).await;
    assert_eq!(d["entries"][0]["created_at"], "2026-12-14T21:00:00+00:00");

    // Without one, the server's time is used, as before.
    let (s, b) = add(&srv, &tok, json!({"client_uuid": "t2", "date": DATE, "ml": 100})).await;
    assert_eq!(s, StatusCode::OK, "{b}");

    // Not a time, or a day and more ahead of the server's clock: refused.
    for bad in ["yesterday", "2999-01-01T00:00:00Z"] {
        let (s, b) = add(
            &srv,
            &tok,
            json!({"client_uuid": format!("bad-{bad}"), "date": DATE, "ml": 100, "created_at": bad}),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}: {b}");
    }
}

/// Spec 8: migration 0008 on a copy of a 0.3.3 database fills the new preference columns of
/// rows that already exist, and adds an empty water table.
#[tokio::test]
async fn migration_0008_upgrades_a_v033_database() {
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use sqlx::Row;
    use std::str::FromStr;

    let dir = tempfile::TempDir::new().unwrap();
    let old = dir.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    for e in std::fs::read_dir(&src).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        if name.as_str() < "0008" {
            std::fs::copy(src.join(&name), old.join(&name)).unwrap();
        }
    }
    let db_path = dir.path().join("v033.db");
    {
        let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path.display()))
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new().connect_with(opts).await.unwrap();
        sqlx::migrate::Migrator::new(old.as_path())
            .await
            .unwrap()
            .run(&pool)
            .await
            .unwrap();
        let now = "2026-12-17T08:00:00+00:00";
        for sql in [
            format!("INSERT INTO users (id, username, password_hash, is_admin, created_at) VALUES ('u1','old','x',1,'{now}')"),
            format!("INSERT INTO user_preferences (user_id, theme, updated_at) VALUES ('u1','meadow','{now}')"),
        ] {
            sqlx::query(&sql).execute(&pool).await.unwrap();
        }
        pool.close().await;
    }

    let pool = salo_server::db::init_db(&db_path).await.unwrap();
    let row = sqlx::query(
        "SELECT theme, water_goal_ml, glass_ml, home_layout, home_used FROM user_preferences WHERE user_id = 'u1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.get::<String, _>("theme"), "meadow");
    assert_eq!(row.get::<i64, _>("water_goal_ml"), 2000);
    assert_eq!(row.get::<i64, _>("glass_ml"), 250);
    assert_eq!(row.get::<Option<String>, _>("home_layout"), None);
    assert_eq!(row.get::<Option<String>, _>("home_used"), None);
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM water_entries")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 0);
}
