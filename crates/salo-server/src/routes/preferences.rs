//! Per-user preferences (Settings › Appearance and Body), synced across devices.

use axum::extract::State;
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::hero::deserialize_double_option;
use crate::AppState;

const LIGHT_MODES: [&str; 5] = ["auto", "morning", "midday", "golden", "night"];
const THEMES: [&str; 9] = [
    "walnut",
    "mossy",
    "sandstone",
    "meadow",
    "honey",
    "terracotta",
    "driftwood",
    "rainy",
    "heather",
];

/// v0.2.0 clients still send the old light modes while they upgrade: map them to
/// (light_mode, theme to set). "sandstone" was a light mode then and is a theme now.
fn legacy_light_mode(mode: &str) -> Option<(&'static str, Option<&'static str>)> {
    match mode {
        "dawn" => Some(("morning", None)),
        "day" => Some(("midday", None)),
        "dusk" => Some(("golden", None)),
        "sandstone" => Some(("auto", Some("sandstone"))),
        _ => None,
    }
}
const EPOCH: &str = "1970-01-01T00:00:00+00:00";

#[derive(Debug, Clone, Serialize)]
pub struct PreferencesDto {
    pub theme: String,
    pub light_mode: String,
    pub window_light: bool,
    pub default_rest_sec: i64,
    pub goal_weight_kg: Option<f64>,
    pub updated_at: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdatePreferencesRequest {
    pub theme: Option<String>,
    pub light_mode: Option<String>,
    pub window_light: Option<bool>,
    pub default_rest_sec: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub goal_weight_kg: Option<Option<f64>>,
}

fn defaults() -> PreferencesDto {
    PreferencesDto {
        theme: "walnut".to_string(),
        light_mode: "auto".to_string(),
        window_light: true,
        default_rest_sec: 90,
        goal_weight_kg: None,
        updated_at: EPOCH.to_string(),
    }
}

pub async fn get_preferences(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<PreferencesDto>> {
    Ok(Json(
        get_preferences_internal(&state.pool, &auth.user_id).await?,
    ))
}

pub async fn put_preferences(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<UpdatePreferencesRequest>,
) -> AppResult<Json<PreferencesDto>> {
    Ok(Json(
        update_preferences_internal(&state.pool, &auth.user_id, req).await?,
    ))
}

pub(crate) async fn get_preferences_internal(
    pool: &SqlitePool,
    user_id: &str,
) -> AppResult<PreferencesDto> {
    let row = sqlx::query(
        "SELECT theme, light_mode, window_light, default_rest_sec, goal_weight_kg, updated_at \
         FROM user_preferences WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some(r) => PreferencesDto {
            theme: r.get("theme"),
            light_mode: r.get("light_mode"),
            window_light: r.get::<i64, _>("window_light") != 0,
            default_rest_sec: r.get("default_rest_sec"),
            goal_weight_kg: r.get("goal_weight_kg"),
            updated_at: r.get("updated_at"),
        },
        None => defaults(),
    })
}

pub(crate) async fn update_preferences_internal(
    pool: &SqlitePool,
    user_id: &str,
    mut req: UpdatePreferencesRequest,
) -> AppResult<PreferencesDto> {
    if let Some((mode, theme)) = req.light_mode.as_deref().and_then(legacy_light_mode) {
        req.light_mode = Some(mode.to_string());
        if let Some(t) = theme {
            req.theme.get_or_insert_with(|| t.to_string());
        }
    }
    if let Some(theme) = &req.theme {
        if !THEMES.contains(&theme.as_str()) {
            return Err(AppError::BadRequest(format!(
                "theme must be one of {}",
                THEMES.join(", ")
            )));
        }
    }
    if let Some(mode) = &req.light_mode {
        if !LIGHT_MODES.contains(&mode.as_str()) {
            return Err(AppError::BadRequest(format!(
                "light_mode must be one of {}",
                LIGHT_MODES.join(", ")
            )));
        }
    }
    if let Some(rest) = req.default_rest_sec {
        if !(15..=600).contains(&rest) {
            return Err(AppError::BadRequest(
                "default_rest_sec must be between 15 and 600".to_string(),
            ));
        }
    }
    if let Some(Some(goal)) = req.goal_weight_kg {
        if !goal.is_finite() || !(25.0..=350.0).contains(&goal) {
            return Err(AppError::BadRequest(
                "goal_weight_kg must be between 25 and 350 kg, or null".to_string(),
            ));
        }
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let row = sqlx::query(
        "SELECT theme, light_mode, window_light, default_rest_sec, goal_weight_kg \
         FROM user_preferences WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let mut cur = defaults();
    if let Some(r) = row {
        cur.theme = r.get("theme");
        cur.light_mode = r.get("light_mode");
        cur.window_light = r.get::<i64, _>("window_light") != 0;
        cur.default_rest_sec = r.get("default_rest_sec");
        cur.goal_weight_kg = r.get("goal_weight_kg");
    }
    if let Some(v) = req.theme {
        cur.theme = v;
    }
    if let Some(v) = req.light_mode {
        cur.light_mode = v;
    }
    if let Some(v) = req.window_light {
        cur.window_light = v;
    }
    if let Some(v) = req.default_rest_sec {
        cur.default_rest_sec = v;
    }
    if let Some(v) = req.goal_weight_kg {
        cur.goal_weight_kg = v;
    }
    cur.updated_at = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO user_preferences \
         (user_id, theme, light_mode, window_light, default_rest_sec, goal_weight_kg, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(user_id) DO UPDATE SET theme = excluded.theme, light_mode = excluded.light_mode, \
         window_light = excluded.window_light, default_rest_sec = excluded.default_rest_sec, \
         goal_weight_kg = excluded.goal_weight_kg, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(&cur.theme)
    .bind(&cur.light_mode)
    .bind(cur.window_light as i64)
    .bind(cur.default_rest_sec)
    .bind(cur.goal_weight_kg)
    .bind(&cur.updated_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(cur)
}
