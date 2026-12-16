//! Daily diary, exercise logging, day copying, and idempotent offline batch sync.

use axum::extract::{Path, State};
use axum::Json;
use chrono::{NaiveDate, Utc};
use salo_core::{
    calculate_exercise_kcal, calculate_targets, portion_unit_for, scale_nutrients, PortionUnit, validate_positive_finite,
    MealSlot, MeasureUnit, MetActivity, RewardKind, BUILT_IN_ACTIVITIES,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::ledger;
use crate::routes::foods::find_food_by_id;
use crate::routes::hero::{
    award_nutrition_reward, update_avatar_internal, update_hero_settings_internal,
    NutritionRewardKind, UpdateAvatarRequest, UpdateHeroSettingsRequest,
};
use crate::routes::profile::{
    ensure_daily_goal_snapshot, load_profile, profile_to_biometrics,
};
use crate::routes::quests::{
    create_habit_internal, create_tag_internal, create_task_internal, delete_habit_internal,
    delete_tag_internal, delete_task_internal, score_habit_internal, toggle_task_internal,
    update_habit_internal, update_task_internal, CreateHabitRequest, CreateTagRequest,
    CreateTaskRequest, ScoreHabitRequest, ToggleTaskRequest, UpdateHabitRequest,
    UpdateTaskRequest,
};
use crate::routes::weight::{record_weight_internal, LogWeightRequest};
use crate::AppState;

/// Column list of `diary_entries` read into a [`DiaryEntryDto`]; `$tail` starts at `FROM`.
macro_rules! entry_sql {
    ($tail:expr) => {
        concat!(
            "SELECT id, client_uuid, logged_date, meal_slot, food_id, food_name_snapshot, ",
            "food_source_snapshot, portion_label, amount, gram_weight, ",
            "snapshot_kcal, snapshot_protein, snapshot_carbs, snapshot_fat, ",
            "snapshot_fiber, snapshot_sugar, snapshot_sodium_mg, created_at, ",
            "portion_unit, macros_overridden ",
            $tail
        )
    };
}

#[derive(Debug, Serialize)]
pub struct DiaryTargetDto {
    pub target_kcal: f64,
    pub target_protein: f64,
    pub target_carbs: f64,
    pub target_fat: f64,
    pub target_fiber: f64,
    pub target_sugar: f64,
    pub target_sodium_mg: f64,
}

#[derive(Debug, Serialize)]
pub struct DiaryEntryDto {
    pub id: String,
    pub client_uuid: Option<String>,
    pub logged_date: String,
    pub meal_slot: String,
    pub food_id: Option<String>,
    pub food_name: String,
    pub food_source: String,
    pub portion_label: String,
    pub amount: f64,
    pub gram_weight: f64,
    pub kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
    pub fiber_g: f64,
    pub sugar_g: f64,
    pub sodium_mg: f64,
    pub portion_unit: Option<String>,
    pub macros_overridden: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct ExerciseEntryDto {
    pub id: String,
    pub client_uuid: Option<String>,
    pub logged_date: String,
    pub activity_name: String,
    pub met_value: Option<f64>,
    pub duration_min: f64,
    pub calories_burned: f64,
}

#[derive(Debug, Serialize)]
pub struct DiarySummaryDto {
    pub food_kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
    pub fiber_g: f64,
    pub sugar_g: f64,
    pub sodium_mg: f64,
    pub exercise_kcal: f64,
    pub include_exercise_in_budget: bool,
    pub effective_goal_kcal: f64,
    pub remaining_kcal: f64,
}

#[derive(Debug, Serialize)]
pub struct DiaryDayResponse {
    pub date: String,
    pub targets: Option<DiaryTargetDto>,
    pub entries: Vec<DiaryEntryDto>,
    pub exercises: Vec<ExerciseEntryDto>,
    pub summary: DiarySummaryDto,
}

#[derive(Debug, Deserialize)]
pub struct CreateDiaryEntryRequest {
    pub client_uuid: Option<String>,
    pub logged_date: String,
    pub meal_slot: MealSlot,
    pub food_id: String,
    pub portion_label: String,
    pub amount: f64,
    pub unit: MeasureUnit,
    pub portion_unit: Option<PortionUnit>,
}

#[derive(Debug, Deserialize)]
pub struct QuickAddDiaryRequest {
    pub client_uuid: Option<String>,
    pub logged_date: String,
    pub meal_slot: MealSlot,
    pub label: Option<String>,
    pub kcal: f64,
    pub protein_g: Option<f64>,
    pub carbs_g: Option<f64>,
    pub fat_g: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct PatchDiaryEntryRequest {
    pub meal_slot: Option<MealSlot>,
    pub amount: Option<f64>,
    pub unit: Option<MeasureUnit>,
    pub portion_label: Option<String>,
    pub portion_unit: Option<PortionUnit>,
    pub kcal: Option<f64>,
    pub protein_g: Option<f64>,
    pub carbs_g: Option<f64>,
    pub fat_g: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct CopyDayRequest {
    pub from_date: String,
    pub to_date: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateExerciseRequest {
    pub client_uuid: Option<String>,
    pub logged_date: String,
    pub activity_name: String,
    pub met_value: Option<f64>,
    pub duration_min: f64,
    pub calories_burned: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SyncOperation {
    UpsertDiary(CreateDiaryEntryRequest),
    QuickAddDiary(QuickAddDiaryRequest),
    PatchDiary {
        id: String,
        #[serde(flatten)]
        req: PatchDiaryEntryRequest,
    },
    DeleteDiary { id: String },
    UpsertExercise(CreateExerciseRequest),
    DeleteExercise { id: String },
    LogWeight(LogWeightRequest),
    CreateTag(CreateTagRequest),
    DeleteTag { id: String },
    CreateHabit(CreateHabitRequest),
    UpdateHabit {
        id: String,
        #[serde(flatten)]
        req: UpdateHabitRequest,
    },
    DeleteHabit { id: String },
    ScoreHabit {
        id: String,
        #[serde(flatten)]
        req: ScoreHabitRequest,
    },
    CreateTask(CreateTaskRequest),
    UpdateTask {
        id: String,
        #[serde(flatten)]
        req: UpdateTaskRequest,
    },
    DeleteTask { id: String },
    ToggleTask {
        id: String,
        #[serde(flatten)]
        req: ToggleTaskRequest,
    },
    UpdateHeroAvatar(UpdateAvatarRequest),
    UpdateHeroSettings(UpdateHeroSettingsRequest),
}

#[derive(Debug, Deserialize)]
pub struct SyncBatchRequest {
    pub operations: Vec<SyncOperation>,
}

#[derive(Debug, Serialize)]
pub struct SyncBatchResponse {
    pub processed: usize,
    pub skipped_duplicates: usize,
    pub errors: Vec<String>,
}

/// Returns a complete day's diary: entries, exercises, targets, and summary totals.
pub async fn get_diary_day(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(date): Path<String>,
) -> AppResult<Json<DiaryDayResponse>> {
    validate_iso_date(&date)?;
    let profile = load_profile(&state.pool, &auth.user_id).await?;
    let include_exercise = profile
        .as_ref()
        .map(|p| p.include_exercise_in_budget)
        .unwrap_or(false);

    let targets = load_targets_for_date(&state.pool, &auth.user_id, &date, profile.as_ref()).await?;

    let entry_rows = sqlx::query(
        entry_sql!(r#"
        FROM diary_entries
        WHERE user_id = ? AND logged_date = ? AND deleted_at IS NULL
        ORDER BY created_at ASC
        "#),
    )
    .bind(&auth.user_id)
    .bind(&date)
    .fetch_all(&state.pool)
    .await?;

    let mut entries = Vec::with_capacity(entry_rows.len());
    let (mut food_kcal, mut protein_g, mut carbs_g, mut fat_g, mut fiber_g, mut sugar_g, mut sodium_mg) =
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);

    for r in entry_rows {
        let dto = row_to_diary_dto(r);
        food_kcal += dto.kcal;
        protein_g += dto.protein_g;
        carbs_g += dto.carbs_g;
        fat_g += dto.fat_g;
        fiber_g += dto.fiber_g;
        sugar_g += dto.sugar_g;
        sodium_mg += dto.sodium_mg;
        entries.push(dto);
    }

    let ex_rows = sqlx::query(
        r#"
        SELECT id, client_uuid, logged_date, activity_name, met_value, duration_min, calories_burned
        FROM exercise_entries
        WHERE user_id = ? AND logged_date = ? AND deleted_at IS NULL
        ORDER BY created_at ASC
        "#,
    )
    .bind(&auth.user_id)
    .bind(&date)
    .fetch_all(&state.pool)
    .await?;

    let mut exercises = Vec::with_capacity(ex_rows.len());
    let mut exercise_kcal = 0.0;
    for r in ex_rows {
        let dto = ExerciseEntryDto {
            id: r.get("id"),
            client_uuid: r.get("client_uuid"),
            logged_date: r.get("logged_date"),
            activity_name: r.get("activity_name"),
            met_value: r.get("met_value"),
            duration_min: r.get("duration_min"),
            calories_burned: r.get("calories_burned"),
        };
        exercise_kcal += dto.calories_burned;
        exercises.push(dto);
    }

    let effective_goal_kcal = effective_goal(targets.as_ref(), include_exercise, exercise_kcal);

    Ok(Json(DiaryDayResponse {
        date,
        targets,
        entries,
        exercises,
        summary: DiarySummaryDto {
            food_kcal,
            protein_g,
            carbs_g,
            fat_g,
            fiber_g,
            sugar_g,
            sodium_mg,
            exercise_kcal,
            include_exercise_in_budget: include_exercise,
            effective_goal_kcal,
            remaining_kcal: effective_goal_kcal - food_kcal,
        },
    }))
}

/// Logs a food entry idempotently (by `client_uuid`) and freezes nutrient snapshots.
pub async fn create_diary_entry(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<CreateDiaryEntryRequest>,
) -> AppResult<Json<DiaryEntryDto>> {
    let (dto, is_dup) = insert_diary_entry_internal(&state.pool, &auth.user_id, req).await?;
    if !is_dup {
        award_nutrition_reward(
            &state.pool,
            &auth.user_id,
            &dto.id,
            &dto.logged_date,
            NutritionRewardKind::Meal,
        )
        .await?;
        evaluate_fuel_goal(&state.pool, &auth.user_id, &dto.logged_date).await?;
    }
    Ok(Json(dto))
}

/// Logs a quick calorie/macro entry without linking to a food item (lazy-day mode).
pub async fn quick_add_diary_entry(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<QuickAddDiaryRequest>,
) -> AppResult<Json<DiaryEntryDto>> {
    let (dto, is_dup) = insert_quick_add_internal(&state.pool, &auth.user_id, req).await?;
    if !is_dup {
        award_nutrition_reward(
            &state.pool,
            &auth.user_id,
            &dto.id,
            &dto.logged_date,
            NutritionRewardKind::Meal,
        )
        .await?;
        evaluate_fuel_goal(&state.pool, &auth.user_id, &dto.logged_date).await?;
    }
    Ok(Json(dto))
}

/// Edits a diary entry: meal slot, amount, unit (recomputed from the food) or macro overrides.
pub async fn patch_diary_entry(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<PatchDiaryEntryRequest>,
) -> AppResult<Json<DiaryEntryDto>> {
    let dto = patch_diary_entry_internal(&state.pool, &auth.user_id, &id, req).await?;
    evaluate_fuel_goal(&state.pool, &auth.user_id, &dto.logged_date).await?;
    Ok(Json(dto))
}

async fn patch_diary_entry_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: PatchDiaryEntryRequest,
) -> AppResult<DiaryEntryDto> {
    let row = sqlx::query(entry_sql!(
        r#"
        FROM diary_entries
        WHERE (id = ? OR client_uuid = ?) AND user_id = ? AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("diary entry not found".to_string()))?;

    let mut current = row_to_diary_dto(row);

    if req.unit.is_some() && current.food_id.is_none() {
        return Err(AppError::BadRequest(
            "changing the unit needs an entry linked to a food".to_string(),
        ));
    }
    let new_amount = req.amount.map(validate_positive_finite).transpose()?;
    let macro_fields = [
        ("kcal", req.kcal),
        ("protein_g", req.protein_g),
        ("carbs_g", req.carbs_g),
        ("fat_g", req.fat_g),
    ];
    for (name, value) in macro_fields {
        if let Some(v) = value {
            if !v.is_finite() || v < 0.0 {
                return Err(AppError::BadRequest(format!(
                    "{name} must be a non-negative finite number"
                )));
            }
        }
    }

    if let Some(slot) = req.meal_slot {
        current.meal_slot = meal_slot_str(slot).to_string();
    }

    // Unit change, or an amount change on an entry whose macros were hand-edited, goes back to
    // the food; a plain amount change keeps the 0.1.x proportional scaling.
    let food = match current.food_id.as_deref() {
        Some(food_id) if req.unit.is_some() || (new_amount.is_some() && current.macros_overridden) => {
            find_food_by_id(pool, user_id, food_id).await?
        }
        _ => None,
    };
    if let Some(food) = food {
        let amount = new_amount.unwrap_or(current.amount);
        // Without a new unit, the entry's own grams-per-amount stands in for it.
        let unit = req.unit.unwrap_or(MeasureUnit::Portion {
            gram_weight: current.gram_weight / current.amount,
        });
        let scaled = scale_nutrients(&food.nutrients_per_100, amount, unit)?;
        current.amount = amount;
        current.gram_weight = scaled.canonical_amount;
        current.kcal = scaled.kcal;
        current.protein_g = scaled.protein_g;
        current.carbs_g = scaled.carbs_g;
        current.fat_g = scaled.fat_g;
        current.fiber_g = scaled.fiber_g;
        current.sugar_g = scaled.sugar_g;
        current.sodium_mg = scaled.sodium_mg;
        current.macros_overridden = false;
        if let Some(unit) = req.unit {
            current.portion_unit = Some(portion_unit_str(req.portion_unit.unwrap_or_else(|| portion_unit_for(&unit))));
        }
    } else if let Some(valid_amount) = new_amount {
        let ratio = valid_amount / current.amount;
        current.amount = valid_amount;
        current.gram_weight *= ratio;
        current.kcal *= ratio;
        current.protein_g *= ratio;
        current.carbs_g *= ratio;
        current.fat_g *= ratio;
        current.fiber_g *= ratio;
        current.sugar_g *= ratio;
        current.sodium_mg *= ratio;
    }

    if let Some(label) = req.portion_label.as_deref() {
        current.portion_label = label.trim().to_string();
    }
    if req.unit.is_none() {
        if let Some(pu) = req.portion_unit {
            current.portion_unit = Some(portion_unit_str(pu));
        }
    }
    if macro_fields.iter().any(|(_, v)| v.is_some()) {
        current.kcal = req.kcal.unwrap_or(current.kcal);
        current.protein_g = req.protein_g.unwrap_or(current.protein_g);
        current.carbs_g = req.carbs_g.unwrap_or(current.carbs_g);
        current.fat_g = req.fat_g.unwrap_or(current.fat_g);
        current.macros_overridden = true;
    }

    sqlx::query(
        r#"
        UPDATE diary_entries
        SET meal_slot = ?, amount = ?, gram_weight = ?,
            snapshot_kcal = ?, snapshot_protein = ?, snapshot_carbs = ?, snapshot_fat = ?,
            snapshot_fiber = ?, snapshot_sugar = ?, snapshot_sodium_mg = ?,
            portion_label = ?, portion_unit = ?, macros_overridden = ?
        WHERE id = ? AND user_id = ?
        "#,
    )
    .bind(&current.meal_slot)
    .bind(current.amount)
    .bind(current.gram_weight)
    .bind(current.kcal)
    .bind(current.protein_g)
    .bind(current.carbs_g)
    .bind(current.fat_g)
    .bind(current.fiber_g)
    .bind(current.sugar_g)
    .bind(current.sodium_mg)
    .bind(&current.portion_label)
    .bind(&current.portion_unit)
    .bind(i64::from(current.macros_overridden))
    .bind(&current.id)
    .bind(user_id)
    .execute(pool)
    .await?;

    Ok(current)
}

/// Soft-deletes a food diary entry and reverses its logging reward.
pub async fn delete_diary_entry(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let deleted: Vec<(String, String)> = sqlx::query_as(
        "UPDATE diary_entries SET deleted_at = ? WHERE (id = ? OR client_uuid = ?) AND user_id = ? AND deleted_at IS NULL RETURNING id, logged_date",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(&id)
    .bind(&id)
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;

    if deleted.is_empty() {
        return Err(AppError::NotFound("diary entry not found".to_string()));
    }
    finish_diary_delete(&state.pool, &auth.user_id, &deleted).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

/// Copies all non-deleted food entries from one date to another.
pub async fn copy_day(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<CopyDayRequest>,
) -> AppResult<Json<serde_json::Value>> {
    validate_iso_date(&req.from_date)?;
    validate_iso_date(&req.to_date)?;

    let rows = sqlx::query(
        r#"
        SELECT meal_slot, food_id, food_name_snapshot, food_source_snapshot,
               portion_label, amount, gram_weight,
               snapshot_kcal, snapshot_protein, snapshot_carbs, snapshot_fat,
               snapshot_fiber, snapshot_sugar, snapshot_sodium_mg,
               portion_unit, macros_overridden
        FROM diary_entries
        WHERE user_id = ? AND logged_date = ? AND deleted_at IS NULL
        "#,
    )
    .bind(&auth.user_id)
    .bind(&req.from_date)
    .fetch_all(&state.pool)
    .await?;

    ensure_daily_goal_snapshot(&state.pool, &auth.user_id, &req.to_date).await?;

    let now = Utc::now().to_rfc3339();
    let count = rows.len();
    let mut tx = state.pool.begin().await?;
    for r in rows {
        let id = Uuid::new_v4().to_string();
        let client_uuid = Uuid::new_v4().to_string();
        sqlx::query(
            r#"
            INSERT INTO diary_entries (
                id, client_uuid, user_id, logged_date, meal_slot, food_id,
                food_name_snapshot, food_source_snapshot, portion_label, amount, gram_weight,
                snapshot_kcal, snapshot_protein, snapshot_carbs, snapshot_fat,
                snapshot_fiber, snapshot_sugar, snapshot_sodium_mg, created_at, deleted_at,
                portion_unit, macros_overridden
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, ?, ?)
            "#,
        )
        .bind(&id)
        .bind(&client_uuid)
        .bind(&auth.user_id)
        .bind(&req.to_date)
        .bind(r.get::<String, _>("meal_slot"))
        .bind(r.get::<Option<String>, _>("food_id"))
        .bind(r.get::<String, _>("food_name_snapshot"))
        .bind(r.get::<String, _>("food_source_snapshot"))
        .bind(r.get::<String, _>("portion_label"))
        .bind(r.get::<f64, _>("amount"))
        .bind(r.get::<f64, _>("gram_weight"))
        .bind(r.get::<f64, _>("snapshot_kcal"))
        .bind(r.get::<f64, _>("snapshot_protein"))
        .bind(r.get::<f64, _>("snapshot_carbs"))
        .bind(r.get::<f64, _>("snapshot_fat"))
        .bind(r.get::<f64, _>("snapshot_fiber"))
        .bind(r.get::<f64, _>("snapshot_sugar"))
        .bind(r.get::<f64, _>("snapshot_sodium_mg"))
        .bind(&now)
        .bind(r.get::<Option<String>, _>("portion_unit"))
        .bind(r.get::<i64, _>("macros_overridden"))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    evaluate_fuel_goal(&state.pool, &auth.user_id, &req.to_date).await?;

    Ok(Json(serde_json::json!({ "copied": count })))
}

/// Returns built-in Compendium of Physical Activities MET entries.
pub async fn list_activities() -> Json<&'static [MetActivity]> {
    Json(BUILT_IN_ACTIVITIES)
}

/// Logs an exercise session using MET calculation or a manual calorie override.
pub async fn create_exercise_entry(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<CreateExerciseRequest>,
) -> AppResult<Json<ExerciseEntryDto>> {
    let (dto, is_dup) = insert_exercise_internal(&state.pool, &auth.user_id, req).await?;
    if !is_dup {
        award_nutrition_reward(
            &state.pool,
            &auth.user_id,
            &dto.id,
            &dto.logged_date,
            NutritionRewardKind::Exercise,
        )
        .await?;
        evaluate_fuel_goal(&state.pool, &auth.user_id, &dto.logged_date).await?;
    }
    Ok(Json(dto))
}

/// Soft-deletes an exercise log entry and reverses its cardio reward.
pub async fn delete_exercise_entry(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let deleted: Vec<(String, String)> = sqlx::query_as(
        "UPDATE exercise_entries SET deleted_at = ? WHERE (id = ? OR client_uuid = ?) AND user_id = ? AND deleted_at IS NULL RETURNING id, logged_date",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(&id)
    .bind(&id)
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;

    if deleted.is_empty() {
        return Err(AppError::NotFound("exercise entry not found".to_string()));
    }
    finish_exercise_delete(&state.pool, &auth.user_id, &deleted).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

/// Reverses the logging reward of each soft-deleted entry; entries never rewarded are skipped.
async fn reverse_entry_rewards(
    pool: &SqlitePool,
    user_id: &str,
    kind: RewardKind,
    entry_ids: &[String],
) -> AppResult<()> {
    for entry_id in entry_ids {
        ledger::reverse(pool, user_id, kind, entry_id).await?;
    }
    Ok(())
}

/// After soft-deleting food entries (`(id, logged_date)`): reverse meal rewards, re-check fuel goal.
async fn finish_diary_delete(
    pool: &SqlitePool,
    user_id: &str,
    deleted: &[(String, String)],
) -> AppResult<()> {
    let ids: Vec<String> = deleted.iter().map(|(id, _)| id.clone()).collect();
    reverse_entry_rewards(pool, user_id, RewardKind::Meal, &ids).await?;
    evaluate_dates(pool, user_id, deleted).await
}

/// Same as [`finish_diary_delete`] for exercise entries, which move the budget instead.
async fn finish_exercise_delete(
    pool: &SqlitePool,
    user_id: &str,
    deleted: &[(String, String)],
) -> AppResult<()> {
    let ids: Vec<String> = deleted.iter().map(|(id, _)| id.clone()).collect();
    reverse_entry_rewards(pool, user_id, RewardKind::Cardio, &ids).await?;
    evaluate_dates(pool, user_id, deleted).await
}

async fn evaluate_dates(
    pool: &SqlitePool,
    user_id: &str,
    deleted: &[(String, String)],
) -> AppResult<()> {
    let mut dates: Vec<&str> = deleted.iter().map(|(_, d)| d.as_str()).collect();
    dates.sort_unstable();
    dates.dedup();
    for date in dates {
        evaluate_fuel_goal(pool, user_id, date).await?;
    }
    Ok(())
}

/// The day's calorie budget: the target, plus burned calories when the profile counts them (0 without targets).
pub(crate) fn effective_goal(
    targets: Option<&DiaryTargetDto>,
    include_exercise: bool,
    exercise_kcal: f64,
) -> f64 {
    let base_goal = targets.map(|t| t.target_kcal).unwrap_or(0.0);
    if include_exercise {
        base_goal + exercise_kcal
    } else {
        base_goal
    }
}

/// `(food_kcal, effective_goal)` of a day: its non-deleted food kcal and the budget, which adds
/// burned calories when the profile counts them (0 without targets). One definition for the fuel goal and the recap.
pub(crate) async fn day_food_and_goal(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
    profile: Option<&crate::routes::profile::ProfileDto>,
    targets: Option<&DiaryTargetDto>,
) -> AppResult<(f64, f64)> {
    let food_kcal: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(snapshot_kcal), 0.0) FROM diary_entries WHERE user_id = ? AND logged_date = ? AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(date)
    .fetch_one(pool)
    .await?;
    let exercise_kcal: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(calories_burned), 0.0) FROM exercise_entries WHERE user_id = ? AND logged_date = ? AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(date)
    .fetch_one(pool)
    .await?;
    let include_exercise = profile.is_some_and(|p| p.include_exercise_in_budget);
    let goal = effective_goal(targets, include_exercise, exercise_kcal);
    Ok((food_kcal, goal))
}

/// Fuel goal: food kcal within 90-105% of the day's effective goal earns the reward once per
/// day; leaving the band (an edit, a delete, more exercise) takes it back. Without a profile
/// or targets there is no goal and nothing happens. Call after the caller's writes committed.
pub async fn evaluate_fuel_goal(pool: &SqlitePool, user_id: &str, date: &str) -> AppResult<()> {
    let Some(profile) = load_profile(pool, user_id).await? else {
        return Ok(());
    };
    let Some(targets) = load_targets_for_date(pool, user_id, date, Some(&profile)).await? else {
        return Ok(());
    };
    let (food_kcal, goal) = day_food_and_goal(pool, user_id, date, Some(&profile), Some(&targets)).await?;
    if goal > 0.0 && food_kcal >= goal * 0.90 && food_kcal <= goal * 1.05 {
        ledger::award(pool, user_id, RewardKind::FuelGoal, date, date).await?;
    } else {
        ledger::reverse(pool, user_id, RewardKind::FuelGoal, date).await?;
    }
    Ok(())
}

fn ignore_not_found(res: AppResult<()>) -> AppResult<bool> {
    match res {
        Ok(()) | Err(AppError::NotFound(_)) => Ok(false),
        Err(e) => Err(e),
    }
}

/// Replays queued offline client mutations idempotently.
pub async fn sync_batch(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<SyncBatchRequest>,
) -> AppResult<Json<SyncBatchResponse>> {
    let mut processed = 0;
    let mut skipped_duplicates = 0;
    let mut errors = Vec::new();

    for (idx, op) in req.operations.into_iter().enumerate() {
        // Dates whose fuel goal must be re-checked once the op's own writes have committed.
        let mut fuel_dates: Vec<String> = Vec::new();
        let result: AppResult<bool> = match op {
            SyncOperation::UpsertDiary(entry) => {
                match insert_diary_entry_internal(&state.pool, &auth.user_id, entry).await {
                    Ok((dto, dup)) => {
                        if !dup {
                            fuel_dates.push(dto.logged_date.clone());
                            award_nutrition_reward(
                                &state.pool,
                                &auth.user_id,
                                &dto.id,
                                &dto.logged_date,
                                NutritionRewardKind::Meal,
                            )
                            .await
                            .map(|_| false)
                        } else {
                            Ok(true)
                        }
                    }
                    Err(e) => Err(e),
                }
            }
            SyncOperation::QuickAddDiary(qa) => {
                match insert_quick_add_internal(&state.pool, &auth.user_id, qa).await {
                    Ok((dto, dup)) => {
                        if !dup {
                            fuel_dates.push(dto.logged_date.clone());
                            award_nutrition_reward(
                                &state.pool,
                                &auth.user_id,
                                &dto.id,
                                &dto.logged_date,
                                NutritionRewardKind::Meal,
                            )
                            .await
                            .map(|_| false)
                        } else {
                            Ok(true)
                        }
                    }
                    Err(e) => Err(e),
                }
            }
            SyncOperation::PatchDiary { id, req } => {
                patch_diary_entry_internal(&state.pool, &auth.user_id, &id, req)
                    .await
                    .map(|dto| {
                        fuel_dates.push(dto.logged_date);
                        false
                    })
            }
            SyncOperation::DeleteDiary { id } => {
                let deleted: Vec<(String, String)> = sqlx::query_as(
                    "UPDATE diary_entries SET deleted_at = COALESCE(deleted_at, ?) WHERE (id = ? OR client_uuid = ?) AND user_id = ? RETURNING id, logged_date",
                )
                .bind(Utc::now().to_rfc3339())
                .bind(&id)
                .bind(&id)
                .bind(&auth.user_id)
                .fetch_all(&state.pool)
                .await?;
                fuel_dates.extend(deleted.iter().map(|(_, d)| d.clone()));
                let ids: Vec<String> = deleted.into_iter().map(|(id, _)| id).collect();
                reverse_entry_rewards(&state.pool, &auth.user_id, RewardKind::Meal, &ids)
                    .await
                    .map(|_| false)
            }
            SyncOperation::UpsertExercise(ex) => {
                match insert_exercise_internal(&state.pool, &auth.user_id, ex).await {
                    Ok((dto, dup)) => {
                        if !dup {
                            fuel_dates.push(dto.logged_date.clone());
                            award_nutrition_reward(
                                &state.pool,
                                &auth.user_id,
                                &dto.id,
                                &dto.logged_date,
                                NutritionRewardKind::Exercise,
                            )
                            .await
                            .map(|_| false)
                        } else {
                            Ok(true)
                        }
                    }
                    Err(e) => Err(e),
                }
            }
            SyncOperation::DeleteExercise { id } => {
                let deleted: Vec<(String, String)> = sqlx::query_as(
                    "UPDATE exercise_entries SET deleted_at = COALESCE(deleted_at, ?) WHERE (id = ? OR client_uuid = ?) AND user_id = ? RETURNING id, logged_date",
                )
                .bind(Utc::now().to_rfc3339())
                .bind(&id)
                .bind(&id)
                .bind(&auth.user_id)
                .fetch_all(&state.pool)
                .await?;
                fuel_dates.extend(deleted.iter().map(|(_, d)| d.clone()));
                let ids: Vec<String> = deleted.into_iter().map(|(id, _)| id).collect();
                reverse_entry_rewards(&state.pool, &auth.user_id, RewardKind::Cardio, &ids)
                    .await
                    .map(|_| false)
            }
            SyncOperation::LogWeight(w) => {
                record_weight_internal(&state.pool, &auth.user_id, w)
                    .await
                    .map(|(_, dup)| dup)
            }
            SyncOperation::CreateTag(tag_req) => {
                create_tag_internal(&state.pool, &auth.user_id, tag_req, true)
                    .await
                    .map(|(_, dup)| dup)
            }
            SyncOperation::DeleteTag { id } => {
                ignore_not_found(delete_tag_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::CreateHabit(habit_req) => {
                create_habit_internal(&state.pool, &auth.user_id, habit_req)
                    .await
                    .map(|(_, dup)| dup)
            }
            SyncOperation::UpdateHabit { id, req } => {
                update_habit_internal(&state.pool, &auth.user_id, &id, req)
                    .await
                    .map(|_| false)
            }
            SyncOperation::DeleteHabit { id } => {
                ignore_not_found(delete_habit_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::ScoreHabit { id, req } => {
                score_habit_internal(&state.pool, &auth.user_id, &id, req)
                    .await
                    .map(|(_, dup)| dup)
            }
            SyncOperation::CreateTask(task_req) => {
                create_task_internal(&state.pool, &auth.user_id, task_req)
                    .await
                    .map(|(_, dup)| dup)
            }
            SyncOperation::UpdateTask { id, req } => {
                update_task_internal(&state.pool, &auth.user_id, &id, req)
                    .await
                    .map(|_| false)
            }
            SyncOperation::DeleteTask { id } => {
                ignore_not_found(delete_task_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::ToggleTask { id, req } => {
                toggle_task_internal(&state.pool, &auth.user_id, &id, req)
                    .await
                    .map(|_| false)
            }
            SyncOperation::UpdateHeroAvatar(avatar_req) => {
                update_avatar_internal(&state.pool, &auth.user_id, avatar_req)
                    .await
                    .map(|_| false)
            }
            SyncOperation::UpdateHeroSettings(settings_req) => {
                update_hero_settings_internal(&state.pool, &auth.user_id, settings_req)
                    .await
                    .map(|_| false)
            }
        };

        let result = match result {
            Ok(dup) => {
                fuel_dates.sort_unstable();
                fuel_dates.dedup();
                let mut res = Ok(dup);
                for date in &fuel_dates {
                    if let Err(e) = evaluate_fuel_goal(&state.pool, &auth.user_id, date).await {
                        res = Err(e);
                        break;
                    }
                }
                res
            }
            Err(e) => Err(e),
        };

        match result {
            Ok(true) => skipped_duplicates += 1,
            Ok(false) => processed += 1,
            Err(e) => errors.push(format!("op[{idx}]: {e}")),
        }
    }

    Ok(Json(SyncBatchResponse {
        processed,
        skipped_duplicates,
        errors,
    }))
}

async fn insert_diary_entry_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: CreateDiaryEntryRequest,
) -> AppResult<(DiaryEntryDto, bool)> {
    validate_iso_date(&req.logged_date)?;

    if let Some(cid) = req.client_uuid.as_deref() {
        let existing = sqlx::query(
            entry_sql!(r#"
            FROM diary_entries
            WHERE client_uuid = ? AND user_id = ?
            "#),
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;

        if let Some(row) = existing {
            return Ok((row_to_diary_dto(row), true));
        }
    }

    let food = find_food_by_id(pool, user_id, &req.food_id)
        .await?
        .ok_or_else(|| AppError::NotFound("food not found".to_string()))?;
    let scaled = scale_nutrients(&food.nutrients_per_100, req.amount, req.unit)?;

    ensure_daily_goal_snapshot(pool, user_id, &req.logged_date).await?;

    let id = Uuid::new_v4().to_string();
    let meal_str = meal_slot_str(req.meal_slot).to_string();
    let now = Utc::now().to_rfc3339();
    let portion_label = req.portion_label.trim().to_string();
    let portion_unit = portion_unit_str(
        req.portion_unit
            .unwrap_or_else(|| portion_unit_for(&req.unit)),
    );

    sqlx::query(
        r#"
        INSERT INTO diary_entries (
            id, client_uuid, user_id, logged_date, meal_slot, food_id,
            food_name_snapshot, food_source_snapshot, portion_label, amount, gram_weight,
            snapshot_kcal, snapshot_protein, snapshot_carbs, snapshot_fat,
            snapshot_fiber, snapshot_sugar, snapshot_sodium_mg, created_at, deleted_at,
            portion_unit
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, ?)
        "#,
    )
    .bind(&id)
    .bind(&req.client_uuid)
    .bind(user_id)
    .bind(&req.logged_date)
    .bind(&meal_str)
    .bind(&food.id)
    .bind(&food.name)
    .bind(&food.source)
    .bind(&portion_label)
    .bind(req.amount)
    .bind(scaled.canonical_amount)
    .bind(scaled.kcal)
    .bind(scaled.protein_g)
    .bind(scaled.carbs_g)
    .bind(scaled.fat_g)
    .bind(scaled.fiber_g)
    .bind(scaled.sugar_g)
    .bind(scaled.sodium_mg)
    .bind(&now)
    .bind(&portion_unit)
    .execute(pool)
    .await?;

    Ok((
        DiaryEntryDto {
            id,
            client_uuid: req.client_uuid,
            logged_date: req.logged_date,
            meal_slot: meal_str,
            food_id: Some(food.id),
            food_name: food.name,
            food_source: food.source,
            portion_label,
            amount: req.amount,
            gram_weight: scaled.canonical_amount,
            kcal: scaled.kcal,
            protein_g: scaled.protein_g,
            carbs_g: scaled.carbs_g,
            fat_g: scaled.fat_g,
            fiber_g: scaled.fiber_g,
            sugar_g: scaled.sugar_g,
            sodium_mg: scaled.sodium_mg,
            portion_unit: Some(portion_unit),
            macros_overridden: false,
            created_at: now,
        },
        false,
    ))
}

async fn insert_quick_add_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: QuickAddDiaryRequest,
) -> AppResult<(DiaryEntryDto, bool)> {
    validate_iso_date(&req.logged_date)?;
    let kcal = validate_positive_finite(req.kcal)?;
    let protein_g = validate_optional_nonneg(req.protein_g, "protein_g")?;
    let carbs_g = validate_optional_nonneg(req.carbs_g, "carbs_g")?;
    let fat_g = validate_optional_nonneg(req.fat_g, "fat_g")?;

    if let Some(cid) = req.client_uuid.as_deref() {
        let existing = sqlx::query(
            entry_sql!(r#"
            FROM diary_entries
            WHERE client_uuid = ? AND user_id = ?
            "#),
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;

        if let Some(row) = existing {
            return Ok((row_to_diary_dto(row), true));
        }
    }

    ensure_daily_goal_snapshot(pool, user_id, &req.logged_date).await?;

    let id = Uuid::new_v4().to_string();
    let meal_str = meal_slot_str(req.meal_slot).to_string();
    let food_name = req
        .label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Quick Add")
        .to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO diary_entries (
            id, client_uuid, user_id, logged_date, meal_slot, food_id,
            food_name_snapshot, food_source_snapshot, portion_label, amount, gram_weight,
            snapshot_kcal, snapshot_protein, snapshot_carbs, snapshot_fat,
            snapshot_fiber, snapshot_sugar, snapshot_sodium_mg, created_at, deleted_at
        )
        VALUES (?, ?, ?, ?, ?, NULL, ?, 'quick_add', 'Quick Add', 1.0, 0.0, ?, ?, ?, ?, 0.0, 0.0, 0.0, ?, NULL)
        "#,
    )
    .bind(&id)
    .bind(&req.client_uuid)
    .bind(user_id)
    .bind(&req.logged_date)
    .bind(&meal_str)
    .bind(&food_name)
    .bind(kcal)
    .bind(protein_g)
    .bind(carbs_g)
    .bind(fat_g)
    .bind(&now)
    .execute(pool)
    .await?;

    Ok((
        DiaryEntryDto {
            id,
            client_uuid: req.client_uuid,
            logged_date: req.logged_date,
            meal_slot: meal_str,
            food_id: None,
            food_name,
            food_source: "quick_add".to_string(),
            portion_label: "Quick Add".to_string(),
            amount: 1.0,
            gram_weight: 0.0,
            kcal,
            protein_g,
            carbs_g,
            fat_g,
            fiber_g: 0.0,
            sugar_g: 0.0,
            sodium_mg: 0.0,
            portion_unit: None,
            macros_overridden: false,
            created_at: now,
        },
        false,
    ))
}

fn validate_optional_nonneg(val: Option<f64>, field: &str) -> AppResult<f64> {
    let v = val.unwrap_or(0.0);
    if !v.is_finite() || v < 0.0 {
        return Err(AppError::BadRequest(format!(
            "{field} must be a non-negative finite number"
        )));
    }
    Ok(v)
}

async fn insert_exercise_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: CreateExerciseRequest,
) -> AppResult<(ExerciseEntryDto, bool)> {
    validate_iso_date(&req.logged_date)?;
    let activity_name = req.activity_name.trim().to_string();
    if activity_name.is_empty() {
        return Err(AppError::BadRequest("activity_name is required".to_string()));
    }

    if let Some(cid) = req.client_uuid.as_deref() {
        let existing = sqlx::query(
            r#"
            SELECT id, client_uuid, logged_date, activity_name, met_value, duration_min, calories_burned
            FROM exercise_entries
            WHERE client_uuid = ? AND user_id = ?
            "#,
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;

        if let Some(r) = existing {
            return Ok((
                ExerciseEntryDto {
                    id: r.get("id"),
                    client_uuid: r.get("client_uuid"),
                    logged_date: r.get("logged_date"),
                    activity_name: r.get("activity_name"),
                    met_value: r.get("met_value"),
                    duration_min: r.get("duration_min"),
                    calories_burned: r.get("calories_burned"),
                },
                true,
            ));
        }
    }

    let duration_min = validate_positive_finite(req.duration_min)?;
    let calories_burned = match req.calories_burned {
        Some(manual) => {
            if !manual.is_finite() || manual < 0.0 {
                return Err(AppError::BadRequest(
                    "calories_burned must be a non-negative finite number".to_string(),
                ));
            }
            manual
        }
        None => {
            let met = req.met_value.ok_or_else(|| {
                AppError::BadRequest(
                    "either met_value or calories_burned must be provided".to_string(),
                )
            })?;
            let weight_kg = load_profile(pool, user_id)
                .await?
                .map(|p| p.current_weight_kg)
                .unwrap_or(70.0);
            calculate_exercise_kcal(met, weight_kg, duration_min)?
        }
    };

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        INSERT INTO exercise_entries (
            id, client_uuid, user_id, logged_date, activity_name,
            met_value, duration_min, calories_burned, created_at, deleted_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, NULL)
        "#,
    )
    .bind(&id)
    .bind(&req.client_uuid)
    .bind(user_id)
    .bind(&req.logged_date)
    .bind(&activity_name)
    .bind(req.met_value)
    .bind(duration_min)
    .bind(calories_burned)
    .bind(&now)
    .execute(pool)
    .await?;

    Ok((
        ExerciseEntryDto {
            id,
            client_uuid: req.client_uuid,
            logged_date: req.logged_date,
            activity_name,
            met_value: req.met_value,
            duration_min,
            calories_burned,
        },
        false,
    ))
}

pub(crate) async fn load_targets_for_date(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
    profile: Option<&crate::routes::profile::ProfileDto>,
) -> AppResult<Option<DiaryTargetDto>> {
    let snap = sqlx::query(
        r#"
        SELECT target_kcal, target_protein, target_carbs, target_fat,
               target_fiber, target_sugar, target_sodium_mg
        FROM daily_goal_snapshots
        WHERE user_id = ? AND logged_date = ?
        "#,
    )
    .bind(user_id)
    .bind(date)
    .fetch_optional(pool)
    .await?;

    if let Some(r) = snap {
        return Ok(Some(DiaryTargetDto {
            target_kcal: r.get("target_kcal"),
            target_protein: r.get("target_protein"),
            target_carbs: r.get("target_carbs"),
            target_fat: r.get("target_fat"),
            target_fiber: r.get("target_fiber"),
            target_sugar: r.get("target_sugar"),
            target_sodium_mg: r.get("target_sodium_mg"),
        }));
    }

    if let Some(p) = profile {
        let t = calculate_targets(&profile_to_biometrics(p))?;
        return Ok(Some(DiaryTargetDto {
            target_kcal: t.target_kcal,
            target_protein: t.protein_g,
            target_carbs: t.carbs_g,
            target_fat: t.fat_g,
            target_fiber: t.fiber_g,
            target_sugar: t.sugar_g,
            target_sodium_mg: t.sodium_mg,
        }));
    }

    Ok(None)
}

fn row_to_diary_dto(r: sqlx::sqlite::SqliteRow) -> DiaryEntryDto {
    DiaryEntryDto {
        id: r.get("id"),
        client_uuid: r.get("client_uuid"),
        logged_date: r.get("logged_date"),
        meal_slot: r.get("meal_slot"),
        food_id: r.get("food_id"),
        food_name: r.get("food_name_snapshot"),
        food_source: r.get("food_source_snapshot"),
        portion_label: r.get("portion_label"),
        amount: r.get("amount"),
        gram_weight: r.get("gram_weight"),
        kcal: r.get("snapshot_kcal"),
        protein_g: r.get("snapshot_protein"),
        carbs_g: r.get("snapshot_carbs"),
        fat_g: r.get("snapshot_fat"),
        fiber_g: r.get("snapshot_fiber"),
        sugar_g: r.get("snapshot_sugar"),
        sodium_mg: r.get("snapshot_sodium_mg"),
        portion_unit: r.get("portion_unit"),
        macros_overridden: r.get::<i64, _>("macros_overridden") != 0,
        created_at: r.get("created_at"),
    }
}

fn portion_unit_str(unit: PortionUnit) -> String {
    match unit {
        PortionUnit::G => "g",
        PortionUnit::Kg => "kg",
        PortionUnit::Ml => "ml",
        PortionUnit::L => "L",
        PortionUnit::Oz => "oz",
        PortionUnit::Serv => "serv",
    }
    .to_string()
}

fn meal_slot_str(slot: MealSlot) -> &'static str {
    match slot {
        MealSlot::Breakfast => "breakfast",
        MealSlot::Lunch => "lunch",
        MealSlot::Dinner => "dinner",
        MealSlot::Snack => "snack",
    }
}

/// Validates a `YYYY-MM-DD` calendar date string.
pub fn validate_iso_date(date: &str) -> AppResult<()> {
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|_| ())
        .map_err(|_| AppError::BadRequest(format!("invalid date '{date}'; expected YYYY-MM-DD")))
}
