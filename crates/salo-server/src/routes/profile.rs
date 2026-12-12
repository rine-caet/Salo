//! User profile, biometric goal setup, and daily snapshot helpers.

use axum::extract::State;
use axum::Json;
use chrono::{Local, Utc};
use salo_core::{
    calculate_targets, ActivityLevel, BiometricsInput, CustomMacroTargets, GoalType, MacroPreset,
    NutritionTargets, Sex, UnitSystem,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileDto {
    pub sex: Sex,
    pub age_years: u8,
    pub height_cm: f64,
    pub current_weight_kg: f64,
    pub activity_level: ActivityLevel,
    pub goal_type: GoalType,
    pub weekly_rate_kg: f64,
    pub macro_preset: MacroPreset,
    pub custom_macros: Option<CustomMacroTargets>,
    pub include_exercise_in_budget: bool,
    pub unit_system: UnitSystem,
}

#[derive(Debug, Serialize)]
pub struct ProfileResponse {
    pub profile: Option<ProfileDto>,
    pub targets: Option<NutritionTargets>,
}

/// Fetches the signed-in user's profile and calculated targets.
pub async fn get_profile(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<ProfileResponse>> {
    let profile = load_profile(&state.pool, &auth.user_id).await?;
    let targets = match &profile {
        Some(p) => Some(calculate_targets(&profile_to_biometrics(p))?),
        None => None,
    };

    Ok(Json(ProfileResponse { profile, targets }))
}

/// Validates and updates biometrics/goals, recalculating today's calorie & nutrient targets.
pub async fn put_profile(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<ProfileDto>,
) -> AppResult<Json<ProfileResponse>> {
    let bio = profile_to_biometrics(&req);
    let targets = calculate_targets(&bio)?;
    let now = Utc::now().to_rfc3339();
    let custom_json = req
        .custom_macros
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| AppError::Internal(format!("serialize custom_macros failed: {e}")))?;

    sqlx::query(
        r#"
        INSERT INTO user_profiles (
            user_id, sex, age_years, height_cm, current_weight_kg, activity_level,
            goal_type, weekly_rate_kg, macro_preset, custom_macros_json,
            include_exercise_in_budget, unit_system, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(user_id) DO UPDATE SET
            sex = excluded.sex,
            age_years = excluded.age_years,
            height_cm = excluded.height_cm,
            current_weight_kg = excluded.current_weight_kg,
            activity_level = excluded.activity_level,
            goal_type = excluded.goal_type,
            weekly_rate_kg = excluded.weekly_rate_kg,
            macro_preset = excluded.macro_preset,
            custom_macros_json = excluded.custom_macros_json,
            include_exercise_in_budget = excluded.include_exercise_in_budget,
            unit_system = excluded.unit_system,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(&auth.user_id)
    .bind(enum_to_str(&req.sex))
    .bind(i64::from(req.age_years))
    .bind(req.height_cm)
    .bind(req.current_weight_kg)
    .bind(enum_to_str(&req.activity_level))
    .bind(enum_to_str(&req.goal_type))
    .bind(req.weekly_rate_kg)
    .bind(enum_to_str(&req.macro_preset))
    .bind(&custom_json)
    .bind(i32::from(req.include_exercise_in_budget))
    .bind(enum_to_str(&req.unit_system))
    .bind(&now)
    .execute(&state.pool)
    .await?;

    let today = Local::now().format("%Y-%m-%d").to_string();
    upsert_daily_goal_snapshot(&state.pool, &auth.user_id, &today, &targets).await?;

    Ok(Json(ProfileResponse {
        profile: Some(req),
        targets: Some(targets),
    }))
}

/// Loads a user's profile row into a [`ProfileDto`].
pub async fn load_profile(pool: &SqlitePool, user_id: &str) -> AppResult<Option<ProfileDto>> {
    let row = sqlx::query(
        r#"
        SELECT sex, age_years, height_cm, current_weight_kg, activity_level,
               goal_type, weekly_rate_kg, macro_preset, custom_macros_json,
               include_exercise_in_budget, unit_system
        FROM user_profiles
        WHERE user_id = ?
        "#,
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(r) = row else {
        return Ok(None);
    };

    let custom_json: Option<String> = r.get("custom_macros_json");
    let custom_macros = custom_json
        .as_deref()
        .map(serde_json::from_str::<CustomMacroTargets>)
        .transpose()
        .map_err(|e| AppError::Internal(format!("corrupt custom_macros_json: {e}")))?;

    Ok(Some(ProfileDto {
        sex: str_to_enum(r.get("sex"))?,
        age_years: r.get::<i64, _>("age_years") as u8,
        height_cm: r.get("height_cm"),
        current_weight_kg: r.get("current_weight_kg"),
        activity_level: str_to_enum(r.get("activity_level"))?,
        goal_type: str_to_enum(r.get("goal_type"))?,
        weekly_rate_kg: r.get("weekly_rate_kg"),
        macro_preset: str_to_enum(r.get("macro_preset"))?,
        custom_macros,
        include_exercise_in_budget: r.get::<i64, _>("include_exercise_in_budget") != 0,
        unit_system: str_to_enum(r.get("unit_system"))?,
    }))
}

/// Converts a [`ProfileDto`] to [`BiometricsInput`].
pub fn profile_to_biometrics(p: &ProfileDto) -> BiometricsInput {
    BiometricsInput {
        sex: p.sex,
        age_years: p.age_years,
        height_cm: p.height_cm,
        weight_kg: p.current_weight_kg,
        activity_level: p.activity_level,
        goal_type: p.goal_type,
        weekly_rate_kg: p.weekly_rate_kg,
        macro_preset: p.macro_preset,
        custom_macros: p.custom_macros,
    }
}

/// Upserts the target snapshot for `logged_date` (overwriting today when biometrics/weight change).
pub async fn upsert_daily_goal_snapshot(
    pool: &SqlitePool,
    user_id: &str,
    logged_date: &str,
    targets: &NutritionTargets,
) -> AppResult<()> {
    sqlx::query(
        r#"
        INSERT INTO daily_goal_snapshots (
            user_id, logged_date, target_kcal, target_protein, target_carbs,
            target_fat, target_fiber, target_sugar, target_sodium_mg
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
        ON CONFLICT(user_id, logged_date) DO UPDATE SET
            target_kcal = excluded.target_kcal,
            target_protein = excluded.target_protein,
            target_carbs = excluded.target_carbs,
            target_fat = excluded.target_fat,
            target_fiber = excluded.target_fiber,
            target_sugar = excluded.target_sugar,
            target_sodium_mg = excluded.target_sodium_mg
        "#,
    )
    .bind(user_id)
    .bind(logged_date)
    .bind(targets.target_kcal)
    .bind(targets.protein_g)
    .bind(targets.carbs_g)
    .bind(targets.fat_g)
    .bind(targets.fiber_g)
    .bind(targets.sugar_g)
    .bind(targets.sodium_mg)
    .execute(pool)
    .await?;
    Ok(())
}

/// Inserts a daily snapshot only if one does not already exist (preserves historical days).
pub async fn ensure_daily_goal_snapshot(
    pool: &SqlitePool,
    user_id: &str,
    logged_date: &str,
) -> AppResult<()> {
    let exists: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM daily_goal_snapshots WHERE user_id = ? AND logged_date = ?",
    )
    .bind(user_id)
    .bind(logged_date)
    .fetch_optional(pool)
    .await?;

    if exists.is_some() {
        return Ok(());
    }

    if let Some(profile) = load_profile(pool, user_id).await? {
        let targets = calculate_targets(&profile_to_biometrics(&profile))?;
        sqlx::query(
            r#"
            INSERT OR IGNORE INTO daily_goal_snapshots (
                user_id, logged_date, target_kcal, target_protein, target_carbs,
                target_fat, target_fiber, target_sugar, target_sodium_mg
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(user_id)
        .bind(logged_date)
        .bind(targets.target_kcal)
        .bind(targets.protein_g)
        .bind(targets.carbs_g)
        .bind(targets.fat_g)
        .bind(targets.fiber_g)
        .bind(targets.sugar_g)
        .bind(targets.sodium_mg)
        .execute(pool)
        .await?;
    }
    Ok(())
}

fn enum_to_str<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|val| val.as_str().map(ToString::to_string))
        .unwrap_or_default()
}

fn str_to_enum<T: for<'de> Deserialize<'de>>(s: &str) -> AppResult<T> {
    serde_json::from_value(serde_json::Value::String(s.to_string()))
        .map_err(|e| AppError::Internal(format!("invalid enum value '{s}': {e}")))
}
