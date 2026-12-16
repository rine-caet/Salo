//! Diet API: diary edits, portion units, fuel goal reward, pantry, editable foods and recipes.

mod common;

use axum::http::{Method, StatusCode};
use common::TestServer;
use serde_json::{json, Value};

const DATE: &str = "2026-12-16";
const RICE: &str = "seed_ph_white_rice";
const RICE_KCAL_PER_100: f64 = 130.0;

async fn setup() -> (TestServer, String, f64) {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let prof = srv
        .json(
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
    let target = prof["targets"]["target_kcal"].as_f64().unwrap();
    (srv, token, target)
}

async fn log_rice(srv: &TestServer, token: &str) -> Value {
    srv.json(
        Method::POST,
        "/api/v1/diary/entries",
        Some(token),
        Some(json!({
            "logged_date": DATE,
            "meal_slot": "lunch",
            "food_id": RICE,
            "portion_label": "1 cup (158g)",
            "amount": 1.0,
            "unit": { "type": "portion", "gram_weight": 158.0 }
        })),
    )
    .await
}

async fn patch(srv: &TestServer, token: &str, id: &str, body: Value) -> (StatusCode, Value) {
    srv.req(
        Method::PATCH,
        &format!("/api/v1/diary/entries/{id}"),
        Some(token),
        Some(body),
    )
    .await
}

async fn quick_add(srv: &TestServer, token: &str, kcal: f64) -> String {
    let body = srv
        .json(
            Method::POST,
            "/api/v1/diary/quick-add",
            Some(token),
            Some(json!({ "logged_date": DATE, "meal_slot": "dinner", "kcal": kcal })),
        )
        .await;
    body["id"].as_str().unwrap().to_string()
}

async fn fuel_active(srv: &TestServer) -> i64 {
    srv.sql_i64(
        "SELECT COUNT(*) FROM reward_events WHERE event_key='fuel_goal:2026-12-16' AND reversed_at IS NULL",
    )
    .await
}

fn custom_food_body(name: &str, kcal: f64) -> Value {
    json!({
        "name": name,
        "brand": "Home",
        "base_unit": "gram",
        "nutrients_per_100": {
            "kcal": kcal, "protein_g": 5.0, "carbs_g": 20.0, "fat_g": 3.0,
            "fiber_g": 1.0, "sugar_g": 1.0, "sodium_mg": 10.0
        },
        "portions": [{ "label": "1 bowl (200g)", "gram_weight": 200.0 }]
    })
}

#[tokio::test]
async fn patch_unit_recomputes_from_food() {
    let (srv, token, _) = setup().await;
    let entry = log_rice(&srv, &token).await;
    assert_eq!(entry["portion_unit"], "serv");
    assert_eq!(entry["macros_overridden"], false);
    assert!(entry["created_at"].as_str().is_some());

    let (st, body) = patch(
        &srv,
        &token,
        entry["id"].as_str().unwrap(),
        json!({ "unit": { "type": "gram" }, "amount": 100.0, "portion_unit": "g" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["gram_weight"].as_f64().unwrap(), 100.0);
    assert!((body["kcal"].as_f64().unwrap() - RICE_KCAL_PER_100).abs() < 1e-9);
    assert_eq!(body["portion_unit"], "g");

    // A unit with no amount keeps the current amount.
    let (_, body) = patch(
        &srv,
        &token,
        entry["id"].as_str().unwrap(),
        json!({ "unit": { "type": "kilogram" } }),
    )
    .await;
    assert_eq!(body["amount"].as_f64().unwrap(), 100.0);
    assert_eq!(body["portion_unit"], "kg");
}

#[tokio::test]
async fn patch_unit_on_quick_add_is_rejected() {
    let (srv, token, _) = setup().await;
    let id = quick_add(&srv, &token, 300.0).await;
    let (st, _) = patch(&srv, &token, &id, json!({ "unit": { "type": "gram" } })).await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn patch_macros_override_entry_only() {
    let (srv, token, _) = setup().await;
    let entry = log_rice(&srv, &token).await;
    let id = entry["id"].as_str().unwrap();
    let protein_before = entry["protein_g"].as_f64().unwrap();

    let (st, body) = patch(&srv, &token, id, json!({ "kcal": 500.0 })).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["kcal"].as_f64().unwrap(), 500.0);
    assert_eq!(body["protein_g"].as_f64().unwrap(), protein_before);
    assert_eq!(body["macros_overridden"], true);

    let food = srv
        .sql_text("SELECT CAST(kcal_per_100 AS TEXT) FROM foods WHERE id = 'seed_ph_white_rice'")
        .await;
    assert_eq!(food.parse::<f64>().unwrap(), RICE_KCAL_PER_100);

    // An amount change on an overridden entry recomputes from the food and clears the flag.
    let (_, body) = patch(&srv, &token, id, json!({ "amount": 2.0 })).await;
    assert_eq!(body["macros_overridden"], false);
    assert!((body["kcal"].as_f64().unwrap() - 2.0 * 158.0 * 1.3).abs() < 1e-6);
}

#[tokio::test]
async fn patch_with_unchanged_amount_keeps_overrides() {
    let (srv, token, _) = setup().await;
    let entry = log_rice(&srv, &token).await;
    let id = entry["id"].as_str().unwrap();

    let (st, body) = patch(&srv, &token, id, json!({ "kcal": 300.0 })).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["macros_overridden"], true);

    // Moving the entry to another meal resends the same amount: the hand-edited macros stay.
    let (st, body) = patch(
        &srv,
        &token,
        id,
        json!({ "amount": 1.0, "meal_slot": "dinner" }),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["macros_overridden"], true, "{body}");
    assert_eq!(body["kcal"].as_f64().unwrap(), 300.0);
    assert_eq!(body["meal_slot"], "dinner");

    // A real amount change still goes back to the food.
    let (st, body) = patch(&srv, &token, id, json!({ "amount": 2.0 })).await;
    assert_eq!(st, StatusCode::OK, "{body}");
    assert_eq!(body["macros_overridden"], false);
    let expected = RICE_KCAL_PER_100 * 158.0 * 2.0 / 100.0;
    assert!(
        (body["kcal"].as_f64().unwrap() - expected).abs() < 0.01,
        "{body}"
    );
}

#[tokio::test]
async fn old_client_amount_only_patch_still_scales() {
    let (srv, token, _) = setup().await;
    let entry = log_rice(&srv, &token).await;
    let kcal = entry["kcal"].as_f64().unwrap();
    let (st, body) = patch(
        &srv,
        &token,
        entry["id"].as_str().unwrap(),
        json!({ "amount": 2.0 }),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!((body["kcal"].as_f64().unwrap() - 2.0 * kcal).abs() < 1e-9);

    // Quick-add entries scale by ratio too, and the diary lists entries with the new fields.
    let id = quick_add(&srv, &token, 300.0).await;
    let (_, body) = patch(&srv, &token, &id, json!({ "amount": 2.0 })).await;
    assert_eq!(body["kcal"].as_f64().unwrap(), 600.0);
    assert!(body["portion_unit"].is_null());
    let day = srv
        .json(
            Method::GET,
            &format!("/api/v1/diary/{DATE}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(day["entries"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn fuel_goal_awarded_and_reversed() {
    let (srv, token, target) = setup().await;
    quick_add(&srv, &token, 0.95 * target).await;
    assert_eq!(fuel_active(&srv).await, 1);

    let second = quick_add(&srv, &token, 0.2 * target).await;
    assert_eq!(fuel_active(&srv).await, 0);

    srv.json(
        Method::DELETE,
        &format!("/api/v1/diary/entries/{second}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(fuel_active(&srv).await, 1);

    // Patching the entry out of the band reverses it again.
    let first = srv
        .sql_text("SELECT id FROM diary_entries WHERE deleted_at IS NULL")
        .await;
    patch(&srv, &token, &first, json!({ "kcal": 0.5 * target })).await;
    assert_eq!(fuel_active(&srv).await, 0);
}

#[tokio::test]
async fn fuel_goal_without_profile_does_nothing() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    quick_add(&srv, &token, 2000.0).await;
    assert_eq!(fuel_active(&srv).await, 0);
}

#[tokio::test]
async fn deleting_custom_food_keeps_diary_entries() {
    let (srv, token, _) = setup().await;
    let food = srv
        .json(
            Method::POST,
            "/api/v1/foods/custom",
            Some(&token),
            Some(custom_food_body("Adobo Mix", 150.0)),
        )
        .await;
    let food_id = food["id"].as_str().unwrap();
    srv.json(
        Method::POST,
        "/api/v1/diary/entries",
        Some(&token),
        Some(json!({
            "logged_date": DATE, "meal_slot": "lunch", "food_id": food_id,
            "portion_label": "1 bowl (200g)", "amount": 1.0,
            "unit": { "type": "portion", "gram_weight": 200.0 }
        })),
    )
    .await;
    srv.json(
        Method::DELETE,
        &format!("/api/v1/foods/custom/{food_id}"),
        Some(&token),
        None,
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
    let entries = day["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["food_name"], "Adobo Mix");
    assert_eq!(entries[0]["kcal"].as_f64().unwrap(), 300.0);
}

#[tokio::test]
async fn pantry_saves_custom_and_recipes() {
    let (srv, token, _) = setup().await;
    let food = srv
        .json(
            Method::POST,
            "/api/v1/foods/custom",
            Some(&token),
            Some(custom_food_body("Adobo Sauce", 80.0)),
        )
        .await;
    srv.json(
        Method::POST,
        "/api/v1/pantry/items",
        Some(&token),
        Some(json!({ "food_id": RICE })),
    )
    .await;
    // Saving twice is a no-op.
    srv.json(
        Method::POST,
        "/api/v1/pantry/items",
        Some(&token),
        Some(json!({ "food_id": RICE })),
    )
    .await;
    let (st, _) = srv
        .req(
            Method::POST,
            "/api/v1/pantry/items",
            Some(&token),
            Some(json!({ "food_id": "nope" })),
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    let recipe = srv
        .json(
            Method::POST,
            "/api/v1/recipes",
            Some(&token),
            Some(json!({
                "name": "Chicken Adobo", "servings_count": 2.0,
                "ingredients": [{ "food_id": food["id"], "amount": 200.0, "portion_label": "g", "unit": { "type": "gram" } }]
            })),
        )
        .await;

    let all = srv
        .json(Method::GET, "/api/v1/pantry", Some(&token), None)
        .await;
    let kinds: Vec<&str> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["custom", "recipe", "saved"]);
    assert_eq!(all[1]["recipe_id"], recipe["id"]);
    assert_eq!(all[1]["food"]["id"], recipe["food_id"]);

    let q = srv
        .json(Method::GET, "/api/v1/pantry?q=ADOBO", Some(&token), None)
        .await;
    let names: Vec<&str> = q
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["food"]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Adobo Sauce", "Chicken Adobo"]);

    srv.json(
        Method::DELETE,
        &format!("/api/v1/pantry/items/{RICE}"),
        Some(&token),
        None,
    )
    .await;
    srv.json(
        Method::DELETE,
        &format!("/api/v1/pantry/items/{RICE}"),
        Some(&token),
        None,
    )
    .await;
    let after = srv
        .json(Method::GET, "/api/v1/pantry", Some(&token), None)
        .await;
    assert_eq!(after.as_array().unwrap().len(), 2);
    assert_eq!(
        srv.sql_i64(&format!("SELECT COUNT(*) FROM foods WHERE id = '{RICE}'"))
            .await,
        1
    );
}

#[tokio::test]
async fn edit_shared_food_requires_copy() {
    let (srv, token, _) = setup().await;
    let (st, _) = srv
        .req(
            Method::PUT,
            &format!("/api/v1/foods/custom/{RICE}"),
            Some(&token),
            Some(custom_food_body("Rice", 1.0)),
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    let (st, _) = srv
        .req(
            Method::PUT,
            "/api/v1/foods/custom/missing",
            Some(&token),
            Some(custom_food_body("Rice", 1.0)),
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    let copy = srv
        .json(
            Method::POST,
            &format!("/api/v1/foods/{RICE}/copy"),
            Some(&token),
            None,
        )
        .await;
    let uid = srv.user_id("rine").await;
    assert_eq!(copy["owner_user_id"], uid);
    assert_ne!(copy["id"], RICE);
    assert!(copy["barcode"].is_null());
    assert_eq!(copy["portions"].as_array().unwrap().len(), 2);

    let updated = srv
        .json(
            Method::PUT,
            &format!("/api/v1/foods/custom/{}", copy["id"].as_str().unwrap()),
            Some(&token),
            Some(custom_food_body("Garlic Rice", 175.0)),
        )
        .await;
    assert_eq!(
        updated["nutrients_per_100"]["kcal"].as_f64().unwrap(),
        175.0
    );
    assert_eq!(updated["name"], "Garlic Rice");
    assert_eq!(updated["portions"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn recipe_update_changes_food_nutrients() {
    let (srv, token, _) = setup().await;
    let body = |servings: f64| {
        json!({
            "name": "Rice Bowl", "servings_count": servings,
            "ingredients": [{ "food_id": RICE, "amount": 200.0, "portion_label": "g", "unit": { "type": "gram" } }]
        })
    };
    let recipe = srv
        .json(
            Method::POST,
            "/api/v1/recipes",
            Some(&token),
            Some(body(2.0)),
        )
        .await;
    let food_id = recipe["food_id"].as_str().unwrap();
    let entry = srv
        .json(
            Method::POST,
            "/api/v1/diary/entries",
            Some(&token),
            Some(json!({
                "logged_date": DATE, "meal_slot": "lunch", "food_id": food_id,
                "portion_label": "1 serving (100g)", "amount": 1.0,
                "unit": { "type": "portion", "gram_weight": 100.0 }
            })),
        )
        .await;

    // Cooked weight changes the per-100 values: 200 g of rice in 400 g cooked.
    let mut update = body(4.0);
    update["total_cooked_weight_g"] = json!(400.0);
    let rid = recipe["id"].as_str().unwrap();
    let updated = srv
        .json(
            Method::PUT,
            &format!("/api/v1/recipes/{rid}"),
            Some(&token),
            Some(update),
        )
        .await;
    assert_eq!(updated["servings_count"].as_f64().unwrap(), 4.0);
    let per_100 = updated["nutrients_per_100"]["kcal"].as_f64().unwrap();
    assert!((per_100 - 65.0).abs() < 1e-6, "{per_100}");

    let food = srv
        .json(
            Method::GET,
            "/api/v1/foods/search?q=Rice%20Bowl",
            Some(&token),
            None,
        )
        .await;
    assert_eq!(
        food[0]["nutrients_per_100"]["kcal"].as_f64().unwrap(),
        per_100
    );
    assert_eq!(
        food[0]["portions"][0]["gram_weight"].as_f64().unwrap(),
        100.0
    );
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM recipe_ingredients").await,
        1
    );

    let day = srv
        .json(
            Method::GET,
            &format!("/api/v1/diary/{DATE}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(day["entries"][0]["kcal"], entry["kcal"]);

    let (st, _) = srv
        .req(
            Method::PUT,
            "/api/v1/recipes/missing",
            Some(&token),
            Some(body(1.0)),
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn fuel_goal_follows_sync_ops_and_copy_day() {
    let (srv, token, target) = setup().await;
    let res = srv
        .json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&token),
            Some(json!({ "operations": [{
                "op": "quick_add_diary", "client_uuid": "q1", "logged_date": DATE,
                "meal_slot": "lunch", "kcal": 0.95 * target
            }]})),
        )
        .await;
    assert!(res["errors"].as_array().unwrap().is_empty(), "{res}");
    assert_eq!(fuel_active(&srv).await, 1);

    let res = srv
        .json(
            Method::POST,
            "/api/v1/sync/batch",
            Some(&token),
            Some(json!({ "operations": [{ "op": "delete_diary", "id": "q1" }] })),
        )
        .await;
    assert!(res["errors"].as_array().unwrap().is_empty(), "{res}");
    assert_eq!(fuel_active(&srv).await, 0);

    quick_add(&srv, &token, 0.95 * target).await;
    srv.json(
        Method::POST,
        "/api/v1/diary/copy-day",
        Some(&token),
        Some(json!({ "from_date": DATE, "to_date": "2026-12-17" })),
    )
    .await;
    assert_eq!(
        srv.sql_i64("SELECT COUNT(*) FROM reward_events WHERE event_key='fuel_goal:2026-12-17' AND reversed_at IS NULL")
            .await,
        1
    );
}
