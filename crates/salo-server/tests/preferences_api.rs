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

async fn put_prefs(srv: &TestServer, token: &str, body: serde_json::Value) -> StatusCode {
    srv.req(Method::PUT, "/api/v1/preferences", Some(token), Some(body))
        .await
        .0
}

#[tokio::test]
async fn preferences_include_water_and_home_defaults() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(g["water_goal_ml"], 2000);
    assert_eq!(g["glass_ml"], 250);
    assert!(g["home_layout"].is_null());
    assert_eq!(g["home_used"], json!([]));
}

#[tokio::test]
async fn preferences_reject_out_of_range_water() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    assert_eq!(
        put_prefs(&srv, &token, json!({"water_goal_ml": 400})).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        put_prefs(&srv, &token, json!({"glass_ml": 1001})).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        put_prefs(&srv, &token, json!({"home_used": ["Not-An-Id"]})).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        put_prefs(&srv, &token, json!({"water_goal_ml": 6000, "glass_ml": 50})).await,
        StatusCode::OK
    );
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(g["water_goal_ml"], 6000);
    assert_eq!(g["glass_ml"], 50);
}

#[tokio::test]
async fn home_used_is_additive() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    assert_eq!(
        put_prefs(&srv, &token, json!({"home_used": ["food"]})).await,
        StatusCode::OK
    );
    assert_eq!(
        put_prefs(&srv, &token, json!({"home_used": ["water"]})).await,
        StatusCode::OK
    );
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(g["home_used"], json!(["food", "water"]));
}

#[tokio::test]
async fn home_layout_round_trips_and_resets() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    let layout = json!([{"id": "food", "shown": true}, {"id": "water", "shown": false}]);
    assert_eq!(
        put_prefs(&srv, &token, json!({ "home_layout": layout })).await,
        StatusCode::OK
    );
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(g["home_layout"], layout);
    // Other fields do not disturb the layout.
    assert_eq!(
        put_prefs(&srv, &token, json!({"glass_ml": 300})).await,
        StatusCode::OK
    );
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(g["home_layout"], layout);
    assert_eq!(
        put_prefs(&srv, &token, json!({"home_layout": null})).await,
        StatusCode::OK
    );
    let g = srv
        .json(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert!(g["home_layout"].is_null());
}

#[tokio::test]
async fn bad_home_layout_text_reads_as_default() {
    let srv = TestServer::new().await;
    let (token, _) = srv.register_admin("rine", "supersecurepass").await;
    srv.sql_exec("UPDATE user_preferences SET home_layout = 'not json', home_used = 'nope'")
        .await;
    let (st, g) = srv
        .req(Method::GET, "/api/v1/preferences", Some(&token), None)
        .await;
    assert_eq!(st, StatusCode::OK);
    assert!(g["home_layout"].is_null());
    assert_eq!(g["home_used"], json!([]));
    // A later save still works on top of the bad text.
    assert_eq!(
        put_prefs(&srv, &token, json!({"home_used": ["water"]})).await,
        StatusCode::OK
    );
}
