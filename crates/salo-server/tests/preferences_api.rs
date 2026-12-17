mod common;

use axum::http::{Method, StatusCode};
use common::TestServer;
use serde_json::json;

#[tokio::test]
async fn preferences_defaults_and_update() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    // Defaults are what an account with no preferences row reads (registration now writes one).
    let id = srv.user_id("rine").await;
    srv.sql_exec(&format!(
        "DELETE FROM user_preferences WHERE user_id = '{id}'"
    ))
    .await;

    let d = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(d["light_mode"], "auto");
    assert_eq!(d["window_light"], true);
    assert_eq!(d["default_rest_sec"], 90);
    assert!(d["goal_weight_kg"].is_null());
    assert_eq!(d["updated_at"], "1970-01-01T00:00:00+00:00");

    srv.json(
        Method::PUT,
        "/api/v1/preferences",
        Some(&token),
        Some(json!({"light_mode":"golden","window_light":false,"default_rest_sec":120,"goal_weight_kg":74})),
    )
    .await;
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(g["light_mode"], "golden");
    assert_eq!(g["window_light"], false);
    assert_eq!(g["default_rest_sec"], 120);
    assert_eq!(g["goal_weight_kg"], 74.0);
    assert_ne!(g["updated_at"], "1970-01-01T00:00:00+00:00");

    // Omitted fields keep their stored values.
    let p = srv
        .json(
            Method::PUT,
            "/api/v1/preferences",
            Some(&token),
            Some(json!({"light_mode":"night"})),
        )
        .await;
    assert_eq!(p["light_mode"], "night");
    assert_eq!(p["window_light"], false);
    assert_eq!(p["default_rest_sec"], 120);
    assert_eq!(p["goal_weight_kg"], 74.0);

    // Explicit null clears the goal.
    let p = srv
        .json(
            Method::PUT,
            "/api/v1/preferences",
            Some(&token),
            Some(json!({"goal_weight_kg":null})),
        )
        .await;
    assert!(p["goal_weight_kg"].is_null());
    assert_eq!(p["light_mode"], "night");
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert!(g["goal_weight_kg"].is_null());

    // Validation.
    for body in [
        json!({"light_mode":"noon"}),
        json!({"light_mode":"Dusk"}),
        json!({"default_rest_sec":10}),
        json!({"default_rest_sec":601}),
        json!({"goal_weight_kg":24}),
        json!({"goal_weight_kg":351}),
    ] {
        let (st, _) = srv
            .req(
                Method::PUT,
                "/api/v1/preferences",
                Some(&token),
                Some(body.clone()),
            )
            .await;
        assert_eq!(st, StatusCode::BAD_REQUEST, "{body}");
    }
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(g["light_mode"], "night");
    assert_eq!(g["default_rest_sec"], 120);

    // A second user sees their own defaults.
    let invite = srv
        .json(Method::POST, "/api/v1/auth/invites", Some(&token), None)
        .await;
    let fam = srv
        .json(
            Method::POST,
            "/api/v1/auth/register",
            None,
            Some(json!({"username":"family1","password":"familypass123","invite_code":invite["code"]})),
        )
        .await;
    let ftoken = fam["access_token"].as_str().unwrap();
    let f = srv
        .json(Method::GET, "/api/v1/preferences", Some(ftoken), None)
        .await;
    assert_eq!(f["light_mode"], "auto");
    assert_eq!(f["default_rest_sec"], 90);
    assert!(f["goal_weight_kg"].is_null());
    assert_eq!(f["theme"], "meadow"); // a new account's own row, not the admin's
}
