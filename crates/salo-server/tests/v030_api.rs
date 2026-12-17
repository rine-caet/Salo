mod common;

use std::path::Path;
use std::str::FromStr;

use axum::http::{Method, StatusCode};
use common::TestServer;
use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::Row;
use tempfile::TempDir;

async fn exec(pool: &sqlx::SqlitePool, sql: &str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

#[tokio::test]
async fn migration_0006_maps_light_modes_and_backfills_short_names() {
    let dir = TempDir::new().unwrap();
    let mig_dir = dir.path().join("old");
    std::fs::create_dir_all(&mig_dir).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");
    for e in std::fs::read_dir(&src).unwrap() {
        let name = e.unwrap().file_name().into_string().unwrap();
        if name.as_str() < "0006" {
            std::fs::copy(src.join(&name), mig_dir.join(&name)).unwrap();
        }
    }
    let db_path = dir.path().join("old.db");
    {
        let opts = SqliteConnectOptions::from_str(&format!("sqlite://{}", db_path.display()))
            .unwrap()
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new().connect_with(opts).await.unwrap();
        sqlx::migrate::Migrator::new(mig_dir.as_path())
            .await
            .unwrap()
            .run(&pool)
            .await
            .unwrap();
        let now = "2026-12-01T08:00:00+00:00";
        for (i, mode) in ["sandstone", "dawn", "day", "dusk", "night"]
            .iter()
            .enumerate()
        {
            exec(&pool, &format!("INSERT INTO users (id, username, password_hash, is_admin, created_at) VALUES ('u{i}','user{i}','x',0,'{now}')")).await;
            exec(&pool, &format!("INSERT INTO user_preferences (user_id, light_mode, updated_at) VALUES ('u{i}','{mode}','{now}')")).await;
        }
        for (id, name) in [
            ("r1", "Upper body A"),
            ("r2", "Upper body B"),
            ("r3", "Lower + core"),
        ] {
            exec(&pool, &format!("INSERT INTO workout_routines (id, user_id, name, created_at, updated_at) VALUES ('{id}','u0','{name}','{now}','{now}')")).await;
        }
        pool.close().await;
    }
    let pool = salo_server::db::init_db(&db_path).await.unwrap();
    let rows =
        sqlx::query("SELECT user_id, theme, light_mode FROM user_preferences ORDER BY user_id")
            .fetch_all(&pool)
            .await
            .unwrap();
    let got: Vec<(String, String)> = rows
        .iter()
        .map(|r| (r.get("theme"), r.get("light_mode")))
        .collect();
    let want = [
        ("sandstone", "auto"),
        ("walnut", "morning"),
        ("walnut", "midday"),
        ("walnut", "golden"),
        ("walnut", "night"),
    ];
    assert_eq!(
        got,
        want.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect::<Vec<_>>()
    );
    let shorts: Vec<String> = sqlx::query("SELECT short_name FROM workout_routines ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get("short_name"))
        .collect();
    assert_eq!(shorts, ["Upper", "Uppe2", "Lower"]);
}

#[tokio::test]
async fn preferences_theme_and_legacy_light_modes() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("rine", "supersecurepass").await;
    let d = srv
        .json(Method::GET, "/api/v1/preferences", Some(&tok), None)
        .await;
    assert_eq!(d["theme"], "meadow"); // new accounts start on Meadow linen (0.3.2)

    let p = srv
        .json(
            Method::PUT,
            "/api/v1/preferences",
            Some(&tok),
            Some(json!({"light_mode":"dusk"})),
        )
        .await;
    assert_eq!(p["light_mode"], "golden");
    let p = srv
        .json(
            Method::PUT,
            "/api/v1/preferences",
            Some(&tok),
            Some(json!({"light_mode":"sandstone"})),
        )
        .await;
    assert_eq!(p["light_mode"], "auto");
    assert_eq!(p["theme"], "sandstone");
    let p = srv
        .json(
            Method::PUT,
            "/api/v1/preferences",
            Some(&tok),
            Some(json!({"theme":"mossy","light_mode":"midday"})),
        )
        .await;
    assert_eq!(p["theme"], "mossy");
    assert_eq!(p["light_mode"], "midday");

    let (st, _) = srv
        .req(
            Method::PUT,
            "/api/v1/preferences",
            Some(&tok),
            Some(json!({"theme":"neon"})),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn routine_short_name_rules() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("alice", "password123").await;
    let ex = json!({ "name": "Squat", "target_sets": 3, "target_reps": 8, "weight_kg": 40.0, "rest_sec": 90 });
    let body = |name: &str, short: Option<&str>| {
        let mut b = json!({ "name": name, "weekdays": [1], "exercises": [ex.clone()], "today": "2026-12-01" });
        if let Some(s) = short {
            b["short_name"] = json!(s);
        }
        b
    };
    let a = srv
        .json(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(body("Upper body A", None)),
        )
        .await;
    assert_eq!(a["short_name"], "Upper");
    let b = srv
        .json(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(body("Upper body B", Some("  "))),
        )
        .await;
    assert_eq!(b["short_name"], "Uppe2");

    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(body("Legs", Some("Legday"))),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    // A clashing short name (e.g. two offline devices) never drops the routine: it is made
    // unique instead.
    let legs = srv
        .json(
            Method::POST,
            "/api/v1/workouts/routines",
            Some(&tok),
            Some(body("Legs", Some("Upper"))),
        )
        .await;
    assert_eq!(legs["short_name"], "Uppe3");

    let id = a["id"].as_str().unwrap();
    let p = srv
        .json(
            Method::PUT,
            &format!("/api/v1/workouts/routines/{id}"),
            Some(&tok),
            Some(json!({"short_name":"UbA"})),
        )
        .await;
    assert_eq!(p["short_name"], "UbA");
}
