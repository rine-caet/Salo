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
const WATER_GOAL_RANGE: std::ops::RangeInclusive<i64> = 500..=6000;
const GLASS_RANGE: std::ops::RangeInclusive<i64> = 50..=1000;
const MAX_HOME_IDS: usize = 20;
const COLUMNS: &str = "theme, light_mode, window_light, default_rest_sec, goal_weight_kg, \
     water_goal_ml, glass_ml, home_layout, home_used, updated_at";

/// One card on the Home tab, in the order the person chose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeCardSetting {
    pub id: String,
    pub shown: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreferencesDto {
    pub theme: String,
    pub light_mode: String,
    pub window_light: bool,
    pub default_rest_sec: i64,
    pub goal_weight_kg: Option<f64>,
    pub water_goal_ml: i64,
    pub glass_ml: i64,
    /// None means the default layout.
    pub home_layout: Option<Vec<HomeCardSetting>>,
    /// Areas the person has used, sorted; Home stops teaching them.
    pub home_used: Vec<String>,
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
    pub water_goal_ml: Option<i64>,
    pub glass_ml: Option<i64>,
    /// Explicit null resets to the default layout.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub home_layout: Option<Option<Vec<HomeCardSetting>>>,
    /// Added to the stored list, never replacing it.
    pub home_used: Option<Vec<String>>,
}

fn defaults() -> PreferencesDto {
    PreferencesDto {
        theme: "walnut".to_string(),
        light_mode: "auto".to_string(),
        window_light: true,
        default_rest_sec: 90,
        goal_weight_kg: None,
        water_goal_ml: 2000,
        glass_ml: 250,
        home_layout: None,
        home_used: Vec::new(),
        updated_at: EPOCH.to_string(),
    }
}

/// Stored layout text that is not valid JSON reads as the default layout.
fn parse_layout(text: Option<String>) -> Option<Vec<HomeCardSetting>> {
    text.and_then(|t| serde_json::from_str(&t).ok())
}

/// Stored teaching text that is not valid JSON reads as nothing used yet.
fn parse_used(text: Option<String>) -> Vec<String> {
    text.and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn valid_home_id(id: &str) -> bool {
    (1..=24).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

fn check_home_ids<'a>(field: &str, ids: impl ExactSizeIterator<Item = &'a str>) -> AppResult<()> {
    if ids.len() > MAX_HOME_IDS {
        return Err(AppError::BadRequest(format!(
            "{field} may hold at most {MAX_HOME_IDS} items"
        )));
    }
    let mut ids = ids;
    if ids.any(|id| !valid_home_id(id)) {
        return Err(AppError::BadRequest(format!(
            "{field} ids must be 1 to 24 lowercase letters or underscores"
        )));
    }
    Ok(())
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> PreferencesDto {
    PreferencesDto {
        theme: r.get("theme"),
        light_mode: r.get("light_mode"),
        window_light: r.get::<i64, _>("window_light") != 0,
        default_rest_sec: r.get("default_rest_sec"),
        goal_weight_kg: r.get("goal_weight_kg"),
        water_goal_ml: r.get("water_goal_ml"),
        glass_ml: r.get("glass_ml"),
        home_layout: parse_layout(r.get("home_layout")),
        home_used: parse_used(r.get("home_used")),
        updated_at: r.get("updated_at"),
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
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM user_preferences WHERE user_id = ?"
    ))
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(from_row).unwrap_or_else(defaults))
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
    if let Some(goal) = req.water_goal_ml {
        if !WATER_GOAL_RANGE.contains(&goal) {
            return Err(AppError::BadRequest(
                "water_goal_ml must be between 500 and 6000".to_string(),
            ));
        }
    }
    if let Some(glass) = req.glass_ml {
        if !GLASS_RANGE.contains(&glass) {
            return Err(AppError::BadRequest(
                "glass_ml must be between 50 and 1000".to_string(),
            ));
        }
    }
    if let Some(Some(layout)) = &req.home_layout {
        check_home_ids("home_layout", layout.iter().map(|c| c.id.as_str()))?;
    }
    if let Some(used) = &req.home_used {
        check_home_ids("home_used", used.iter().map(String::as_str))?;
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM user_preferences WHERE user_id = ?"
    ))
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let mut cur = row.as_ref().map(from_row).unwrap_or_else(defaults);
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
    if let Some(v) = req.water_goal_ml {
        cur.water_goal_ml = v;
    }
    if let Some(v) = req.glass_ml {
        cur.glass_ml = v;
    }
    if let Some(v) = req.home_layout {
        cur.home_layout = v;
    }
    if let Some(v) = req.home_used {
        // A device with stale preferences must never un-mark an area.
        cur.home_used.extend(v);
        cur.home_used.sort();
        cur.home_used.dedup();
        cur.home_used.truncate(MAX_HOME_IDS);
    }
    cur.updated_at = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO user_preferences \
         (user_id, theme, light_mode, window_light, default_rest_sec, goal_weight_kg, \
          water_goal_ml, glass_ml, home_layout, home_used, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
         ON CONFLICT(user_id) DO UPDATE SET theme = excluded.theme, light_mode = excluded.light_mode, \
         window_light = excluded.window_light, default_rest_sec = excluded.default_rest_sec, \
         goal_weight_kg = excluded.goal_weight_kg, water_goal_ml = excluded.water_goal_ml, \
         glass_ml = excluded.glass_ml, home_layout = excluded.home_layout, \
         home_used = excluded.home_used, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(&cur.theme)
    .bind(&cur.light_mode)
    .bind(cur.window_light as i64)
    .bind(cur.default_rest_sec)
    .bind(cur.goal_weight_kg)
    .bind(cur.water_goal_ml)
    .bind(cur.glass_ml)
    .bind(
        cur.home_layout
            .as_ref()
            .map(|l| serde_json::to_string(l).expect("layout serializes")),
    )
    .bind(serde_json::to_string(&cur.home_used).expect("ids serialize"))
    .bind(&cur.updated_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(cur)
}
