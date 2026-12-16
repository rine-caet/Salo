//! Health-check endpoint.

use axum::extract::State;
use axum::Json;
use serde::Serialize;

use crate::error::AppResult;
use crate::AppState;

/// Feature level of this server's API; clients compare it to know what is available.
pub const API_LEVEL: u32 = 2;

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
    pub has_users: bool,
    pub api_level: u32,
    pub schema_version: i64,
}

/// Returns server health, version, and whether initial admin setup has occurred.
pub async fn get_health(State(state): State<AppState>) -> AppResult<Json<HealthResponse>> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&state.pool)
        .await?;

    let schema_version: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(version), 0) FROM _sqlx_migrations WHERE success = 1")
            .fetch_one(&state.pool)
            .await?;

    Ok(Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        has_users: count > 0,
        api_level: API_LEVEL,
        schema_version,
    }))
}
