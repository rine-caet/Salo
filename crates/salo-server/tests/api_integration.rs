//! End-to-end API integration tests for `salo-server` using an isolated temp SQLite database.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use salo_server::config::Config;
use salo_server::db::init_db;
use salo_server::{build_app, AppState};
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;

struct TestServer {
    _dir: TempDir,
    app: axum::Router,
}

impl TestServer {
    async fn new() -> Self {
        let dir = TempDir::new().expect("tempdir");
        let db_path = dir.path().join("test_salo.db");
        let config = Config {
            host: "127.0.0.1".to_string(),
            port: 0,
            db_path: db_path.clone(),
            jwt_secret: "test_secret_at_least_32_bytes_long_12345".to_string(),
            usda_api_key: "DEMO_KEY".to_string(),
            external_lookups: false,
        };
        let pool = init_db(&db_path).await.expect("init_db");
        let state = AppState::new(pool, config);
        let app = build_app(state);
        Self { _dir: dir, app }
    }

    async fn req(&self, method: Method, uri: &str, token: Option<&str>, body: Option<Value>) -> (StatusCode, Value) {
        let (status, bytes) = self.req_raw(method, uri, token, body).await;
        let json: Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            json!({ "_raw": String::from_utf8_lossy(&bytes).to_string() })
        });
        (status, json)
    }

    async fn req_raw(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Vec<u8>) {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(t) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        let req = if let Some(b) = body {
            builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(b.to_string()))
                .unwrap()
        } else {
            builder.body(Body::empty()).unwrap()
        };

        let resp = self.app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes().to_vec();
        (status, bytes)
    }

    async fn register_admin(&self, username: &str, password: &str) -> (String, String) {
        let (status, body) = self
            .req(
                Method::POST,
                "/api/v1/auth/register",
                None,
                Some(json!({ "username": username, "password": password })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "admin register failed: {body}");
        (
            body["access_token"].as_str().unwrap().to_string(),
            body["refresh_token"].as_str().unwrap().to_string(),
        )
    }
}

#[tokio::test]
async fn auth_invite_and_refresh_flow() {
    let srv = TestServer::new().await;

    let (st, health) = srv.req(Method::GET, "/api/v1/health", None, None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(health["has_users"], false);

    // First user registers as admin without an invite code
    let (admin_token, admin_refresh) = srv.register_admin("rine", "supersecurepass").await;

    // Second user without invite code is blocked
    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({ "username": "family1", "password": "familypass123" })),
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Admin creates invite code
    let (st, invite) = srv
        .req(Method::POST, "/api/v1/auth/invites", Some(&admin_token), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    let code = invite["code"].as_str().unwrap();

    // Family member registers with invite code
    let (st, fam) = srv
        .req(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({
                "username": "family1",
                "password": "familypass123",
                "invite_code": code
            })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "family register failed: {fam}");
    assert_eq!(fam["user"]["is_admin"], false);

    // Non-admin cannot generate invite codes
    let fam_token = fam["access_token"].as_str().unwrap();
    let (st, _) = srv
        .req(Method::POST, "/api/v1/auth/invites", Some(fam_token), None)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Refresh token rotation invalidates old refresh token
    let (st, refreshed) = srv
        .req(
            Method::POST,
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refresh_token": admin_refresh })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    assert!(refreshed["access_token"].as_str().is_some());

    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/auth/refresh",
            None,
            Some(json!({ "refresh_token": admin_refresh })),
        )
        .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn seed_search_covers_filipino_and_japanese_dishes() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    for (term, expected_substr) in [
        ("sinigang", "Sinigang"),
        ("adobo", "Adobo"),
        ("gyudon", "Gyudon"),
        ("miso", "Miso"),
        ("karaage", "Karaage"),
        ("curry", "Japanese Curry"),
    ] {
        let url = format!("/api/v1/foods/search?q={term}&include_external=false");
        let (st, results) = srv.req(Method::GET, &url, Some(&token), None).await;
        assert_eq!(st, StatusCode::OK);
        let arr = results.as_array().expect("array of foods");
        assert!(
            arr.iter()
                .any(|f| f["name"].as_str().unwrap_or("").contains(expected_substr)),
            "expected '{expected_substr}' when searching '{term}', got {arr:?}"
        );
    }
}

#[tokio::test]
async fn profile_weight_recalculation_preserves_history() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    // Set initial profile at 80 kg
    let (st, prof) = srv
        .req(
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
                "include_exercise_in_budget": false,
                "unit_system": "metric"
            })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "put profile failed: {prof}");
    let initial_target = prof["targets"]["target_kcal"].as_f64().unwrap();

    // Log a historical food entry on 2026-12-01 (locks that day's snapshot at 80kg target)
    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/diary/entries",
            Some(&token),
            Some(json!({
                "logged_date": "2026-12-01",
                "meal_slot": "lunch",
                "food_id": "seed_jp_gyudon",
                "portion_label": "1 regular bowl (400g)",
                "amount": 1.0,
                "unit": { "type": "portion", "gram_weight": 400.0 }
            })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);

    // Log a lower weight today -> recalculates today's target
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/weight",
            Some(&token),
            Some(json!({
                "logged_date": today,
                "weight_kg": 72.0,
                "note": "Morning check-in"
            })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);

    // Today's diary target should be lower than initial_target
    let (st, today_diary) = srv
        .req(
            Method::GET,
            &format!("/api/v1/diary/{today}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    let new_target = today_diary["targets"]["target_kcal"].as_f64().unwrap();
    assert!(
        new_target < initial_target,
        "expected target to drop from {initial_target}, got {new_target}"
    );

    // Historical 2026-12-01 diary snapshot must remain equal to initial_target
    let (st, old_diary) = srv
        .req(Method::GET, "/api/v1/diary/2026-12-01", Some(&token), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        old_diary["targets"]["target_kcal"].as_f64().unwrap(),
        initial_target
    );
}

#[tokio::test]
async fn recipe_builder_and_snapshot_isolation() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    // Build a homemade Teriyaki Chicken pot (600g chicken thigh + 60ml soy sauce, cooked to 550g, 3 servings)
    let (st, rec) = srv
        .req(
            Method::POST,
            "/api/v1/recipes",
            Some(&token),
            Some(json!({
                "name": "Homemade Chicken Teriyaki",
                "servings_count": 3.0,
                "total_cooked_weight_g": 550.0,
                "notes": "Pan seared",
                "ingredients": [
                    {
                        "food_id": "seed_st_chicken_thigh_raw",
                        "amount": 600.0,
                        "portion_label": "600g",
                        "unit": { "type": "gram" }
                    },
                    {
                        "food_id": "seed_st_soy_sauce",
                        "amount": 4.0,
                        "portion_label": "4 tbsp",
                        "unit": { "type": "tablespoon" }
                    }
                ]
            })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "create recipe failed: {rec}");
    let recipe_id = rec["id"].as_str().unwrap().to_string();
    let recipe_food_id = rec["food_id"].as_str().unwrap().to_string();
    let serving_g = 550.0 / 3.0;

    // Log 1 serving to 2026-12-11
    let (st, entry) = srv
        .req(
            Method::POST,
            "/api/v1/diary/entries",
            Some(&token),
            Some(json!({
                "logged_date": "2026-12-11",
                "meal_slot": "dinner",
                "food_id": recipe_food_id,
                "portion_label": "1 serving",
                "amount": 1.0,
                "unit": { "type": "portion", "gram_weight": serving_g }
            })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "log recipe failed: {entry}");
    let logged_kcal = entry["kcal"].as_f64().unwrap();
    assert!(logged_kcal > 300.0);

    // Delete the recipe; past logged diary entry snapshot must stay intact
    let (st, _) = srv
        .req(
            Method::DELETE,
            &format!("/api/v1/recipes/{recipe_id}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(st, StatusCode::OK);

    let (st, day) = srv
        .req(Method::GET, "/api/v1/diary/2026-12-11", Some(&token), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    let entries = day["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert!((entries[0]["kcal"].as_f64().unwrap() - logged_kcal).abs() < 1e-4);
}

#[tokio::test]
async fn offline_batch_sync_is_idempotent() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    let batch = json!({
        "operations": [
            {
                "op": "upsert_diary",
                "client_uuid": "offline-food-1",
                "logged_date": "2026-12-11",
                "meal_slot": "lunch",
                "food_id": "seed_ph_pork_sinigang",
                "portion_label": "1 bowl (350g)",
                "amount": 1.0,
                "unit": { "type": "portion", "gram_weight": 350.0 }
            },
            {
                "op": "upsert_exercise",
                "client_uuid": "offline-ex-1",
                "logged_date": "2026-12-11",
                "activity_name": "Brisk Walking",
                "met_value": 4.3,
                "duration_min": 30.0,
                "calories_burned": null
            },
            {
                "op": "log_weight",
                "client_uuid": "offline-wt-1",
                "logged_date": "2026-12-11",
                "weight_kg": 74.0,
                "note": "Offline weigh-in"
            }
        ]
    });

    // First sync processes all 3
    let (st, res1) = srv
        .req(Method::POST, "/api/v1/sync/batch", Some(&token), Some(batch.clone()))
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res1["processed"], 3);
    assert_eq!(res1["skipped_duplicates"], 0);

    // Replaying identical batch skips all 3 without duplicates
    let (st, res2) = srv
        .req(Method::POST, "/api/v1/sync/batch", Some(&token), Some(batch))
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(res2["processed"], 0);
    assert_eq!(res2["skipped_duplicates"], 3);

    let (st, day) = srv
        .req(Method::GET, "/api/v1/diary/2026-12-11", Some(&token), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(day["entries"].as_array().unwrap().len(), 1);
    assert_eq!(day["exercises"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn export_json_and_csv() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/diary/entries",
            Some(&token),
            Some(json!({
                "logged_date": "2026-12-11",
                "meal_slot": "breakfast",
                "food_id": "seed_jp_tamagoyaki",
                "portion_label": "2 slices (60g)",
                "amount": 1.0,
                "unit": { "type": "portion", "gram_weight": 60.0 }
            })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);

    let (st, exported) = srv
        .req(Method::GET, "/api/v1/export/json", Some(&token), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(exported["app"], "Salo");
    assert_eq!(exported["diary_entries"].as_array().unwrap().len(), 1);

    let (st, csv_bytes) = srv
        .req_raw(Method::GET, "/api/v1/export/csv", Some(&token), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    let csv = String::from_utf8(csv_bytes).unwrap();
    assert!(csv.starts_with("date,meal_slot,food_name"));
    assert!(csv.contains("Tamagoyaki"));
}

#[tokio::test]
async fn embedded_pwa_serves_index_and_manifest() {
    let srv = TestServer::new().await;

    let (st, html_bytes) = srv.req_raw(Method::GET, "/", None, None).await;
    assert_eq!(st, StatusCode::OK);
    let html = String::from_utf8(html_bytes).unwrap();
    assert!(html.contains("<title>Salo</title>"));

    let (st, manifest) = srv
        .req(Method::GET, "/manifest.webmanifest", None, None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(manifest["short_name"], "Salo");

    let (st, err_body) = srv
        .req(Method::GET, "/api/v1/nonexistent", None, None)
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    assert!(err_body["error"].as_str().is_some());
}

#[tokio::test]
async fn quick_add_diary_and_offline_sync() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;

    let (st, entry) = srv
        .req(
            Method::POST,
            "/api/v1/diary/quick-add",
            Some(&token),
            Some(json!({
                "client_uuid": "qa-1",
                "logged_date": "2026-12-11",
                "meal_slot": "lunch",
                "label": "Quick Takeout",
                "kcal": 620.0,
                "protein_g": 32.0,
                "carbs_g": null,
                "fat_g": null
            })),
        )
        .await;
    assert_eq!(st, StatusCode::OK, "quick-add failed: {entry}");
    assert_eq!(entry["kcal"], 620.0);
    assert_eq!(entry["food_source"], "quick_add");

    // Offline batch sync with quick_add_diary must also be idempotent
    let batch = json!({
        "operations": [
            {
                "op": "quick_add_diary",
                "client_uuid": "qa-offline-1",
                "logged_date": "2026-12-11",
                "meal_slot": "snack",
                "label": "Coffee & Pastry",
                "kcal": 280.0,
                "protein_g": 5.0,
                "carbs_g": 38.0,
                "fat_g": 11.0
            }
        ]
    });

    let (st, sync1) = srv
        .req(Method::POST, "/api/v1/sync/batch", Some(&token), Some(batch.clone()))
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sync1["processed"], 1);

    let (st, sync2) = srv
        .req(Method::POST, "/api/v1/sync/batch", Some(&token), Some(batch))
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(sync2["skipped_duplicates"], 1);

    let (st, day) = srv
        .req(Method::GET, "/api/v1/diary/2026-12-11", Some(&token), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(day["entries"].as_array().unwrap().len(), 2);
    assert_eq!(day["summary"]["food_kcal"], 900.0);
}

#[tokio::test]
async fn admin_settings_and_import_url_ssrf_guard() {
    let srv = TestServer::new().await;
    let (admin_token, _) = srv.register_admin("rine", "supersecurepass").await;

    // Create invite and register non-admin user
    let (_, inv) = srv
        .req(Method::POST, "/api/v1/auth/invites", Some(&admin_token), None)
        .await;
    let (_, fam) = srv
        .req(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({
                "username": "family1",
                "password": "familypass123",
                "invite_code": inv["code"].as_str().unwrap()
            })),
        )
        .await;
    let fam_token = fam["access_token"].as_str().unwrap();

    // Non-admin blocked from settings
    let (st, _) = srv
        .req(Method::GET, "/api/v1/admin/settings", Some(fam_token), None)
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);

    // Admin sets and clears custom USDA API key
    let (st, saved) = srv
        .req(
            Method::PUT,
            "/api/v1/admin/settings",
            Some(&admin_token),
            Some(json!({ "usda_api_key": "my_secret_usda_key_9876" })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(saved["has_custom_usda_key"], true);
    assert_eq!(saved["usda_key_preview"], "••••9876");

    let (st, cleared) = srv
        .req(
            Method::PUT,
            "/api/v1/admin/settings",
            Some(&admin_token),
            Some(json!({ "usda_api_key": "" })),
        )
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(cleared["has_custom_usda_key"], false);

    // SSRF guard blocks localhost/private URLs
    let (st, err) = srv
        .req(
            Method::POST,
            "/api/v1/foods/import-url",
            Some(&admin_token),
            Some(json!({ "url": "http://127.0.0.1:8080/secret" })),
        )
        .await;
    assert_eq!(st, StatusCode::BAD_REQUEST, "expected 400, got {err}");
}
