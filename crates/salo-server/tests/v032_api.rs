mod common;

use axum::http::{Method, StatusCode};
use common::TestServer;
use serde_json::json;

const NEW_THEMES: [&str; 6] = [
    "meadow",
    "honey",
    "terracotta",
    "driftwood",
    "rainy",
    "heather",
];

#[tokio::test]
async fn new_themes_are_accepted() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("painter", "colour-pass-123").await;
    for theme in NEW_THEMES {
        let (status, body) = srv
            .req(
                Method::PUT,
                "/api/v1/preferences",
                Some(&tok),
                Some(json!({ "theme": theme })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{theme}: {body}");
        let got = srv
            .json(Method::GET, "/api/v1/preferences", Some(&tok), None)
            .await;
        assert_eq!(got["theme"], theme);
    }
    let (status, _) = srv
        .req(
            Method::PUT,
            "/api/v1/preferences",
            Some(&tok),
            Some(json!({ "theme": "sunset" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn new_users_start_on_meadow_linen() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("newcomer", "colour-pass-123").await;
    let got = srv
        .json(Method::GET, "/api/v1/preferences", Some(&tok), None)
        .await;
    assert_eq!(got["theme"], "meadow");
    assert_eq!(got["light_mode"], "auto");
}

#[tokio::test]
async fn users_without_a_preferences_row_stay_on_walnut() {
    let srv = TestServer::new().await;
    let (tok, _) = srv.register_admin("oldtimer", "colour-pass-123").await;
    let id = srv.user_id("oldtimer").await;
    srv.sql_exec(&format!(
        "DELETE FROM user_preferences WHERE user_id = '{id}'"
    ))
    .await;
    let got = srv
        .json(Method::GET, "/api/v1/preferences", Some(&tok), None)
        .await;
    assert_eq!(got["theme"], "walnut");
}
