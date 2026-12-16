//! Admin-only server settings persisted in SQLite (e.g., free USDA FoodData Central API key).

use axum::extract::State;
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::auth::AuthUser;
use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::AppState;

const KEY_USDA_API_KEY: &str = "usda_api_key";

#[derive(Debug, Serialize)]
pub struct AdminSettingsDto {
    pub has_custom_usda_key: bool,
    pub usda_key_preview: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAdminSettingsRequest {
    pub usda_api_key: Option<String>,
}

/// Returns masked admin server settings (Admin only).
pub async fn get_admin_settings(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<AdminSettingsDto>> {
    if !auth.is_admin {
        return Err(AppError::Forbidden("admin access required".to_string()));
    }

    let stored: Option<String> =
        sqlx::query_scalar("SELECT value FROM server_settings WHERE key = ?")
            .bind(KEY_USDA_API_KEY)
            .fetch_optional(&state.pool)
            .await?;

    Ok(Json(build_dto(stored.as_deref())))
}

/// Updates or clears the server's USDA FoodData Central API key (Admin only).
pub async fn put_admin_settings(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<UpdateAdminSettingsRequest>,
) -> AppResult<Json<AdminSettingsDto>> {
    if !auth.is_admin {
        return Err(AppError::Forbidden("admin access required".to_string()));
    }

    let cleaned = req
        .usda_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(key) = cleaned {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO server_settings (key, value, updated_at)
            VALUES (?, ?, ?)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at
            "#,
        )
        .bind(KEY_USDA_API_KEY)
        .bind(key)
        .bind(&now)
        .execute(&state.pool)
        .await?;
        Ok(Json(build_dto(Some(key))))
    } else {
        sqlx::query("DELETE FROM server_settings WHERE key = ?")
            .bind(KEY_USDA_API_KEY)
            .execute(&state.pool)
            .await?;
        Ok(Json(build_dto(None)))
    }
}

/// Resolves the active USDA API key (DB setting overrides env `DEMO_KEY` fallback).
pub async fn get_effective_usda_key(pool: &SqlitePool, config: &Config) -> String {
    let stored: Option<String> =
        sqlx::query_scalar("SELECT value FROM server_settings WHERE key = ?")
            .bind(KEY_USDA_API_KEY)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();

    stored
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| config.usda_api_key.clone())
}

fn build_dto(key: Option<&str>) -> AdminSettingsDto {
    match key.map(str::trim).filter(|s| !s.is_empty()) {
        Some(k) => {
            let suffix: String = k
                .chars()
                .rev()
                .take(4)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            AdminSettingsDto {
                has_custom_usda_key: true,
                usda_key_preview: Some(format!("••••{suffix}")),
            }
        }
        None => AdminSettingsDto {
            has_custom_usda_key: false,
            usda_key_preview: None,
        },
    }
}
