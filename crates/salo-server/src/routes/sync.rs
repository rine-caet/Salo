//! Offline batch sync: replays the client's queued mutations in order through the same internal
//! functions as the REST routes. A replayed op changes nothing, a missing target is skipped, and
//! one refused op never stops the ones after it. A database or internal error stops the batch
//! with a 503, so the client keeps the op instead of dropping it.

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::diary::{
    delete_diary_entry_internal, delete_exercise_entry_internal, evaluate_fuel_goal,
    insert_diary_entry_internal, insert_exercise_internal, insert_quick_add_internal,
    patch_diary_entry_internal, CreateDiaryEntryRequest, CreateExerciseRequest,
    PatchDiaryEntryRequest, QuickAddDiaryRequest,
};
use crate::routes::foods::{
    copy_food_internal, create_custom_food_synced, delete_custom_food_internal,
    update_custom_food_internal, CreateCustomFoodRequest,
};
use crate::routes::hero::{
    award_nutrition_reward, update_avatar_internal, update_hero_settings_internal,
    update_tapestry_internal, NutritionRewardKind, UpdateAvatarRequest, UpdateHeroSettingsRequest,
    UpdateTapestryRequest,
};
use crate::routes::journal::put_journal_internal;
use crate::routes::water::{add_water_internal, delete_water_internal, AddWaterRequest};
use crate::routes::milestones::{
    create_milestone_internal, delete_milestone_internal, update_milestone_internal,
    CreateMilestoneRequest, UpdateMilestoneRequest,
};
use crate::routes::pantry::{
    remove_pantry_item_internal, save_pantry_item_internal, SavePantryItemRequest,
};
use crate::routes::preferences::{update_preferences_internal, UpdatePreferencesRequest};
use crate::routes::quests::{
    create_habit_internal, create_tag_internal, create_task_internal, delete_habit_internal,
    delete_tag_internal, delete_task_internal, score_habit_internal, toggle_task_internal,
    update_habit_internal, update_task_internal, CreateHabitRequest, CreateTagRequest,
    CreateTaskRequest, ScoreHabitRequest, ToggleTaskRequest, UpdateHabitRequest, UpdateTaskRequest,
};
use crate::routes::recap::{
    claim_hearth_internal, put_recap_note_internal, HearthRequest, UpdateRecapRequest,
};
use crate::routes::recipes::{
    create_recipe_internal, delete_recipe_internal, update_recipe_internal, CreateRecipeRequest,
};
use crate::routes::sessions::{
    add_exercise_internal, complete_session_internal, delete_exercise_internal,
    delete_session_internal, delete_set_internal, log_set_internal, reopen_session_internal,
    save_weights_internal, start_session_internal, update_exercise_internal, update_set_internal,
    AddSessionExerciseRequest, LogSetRequest, SaveWeightsRequest, StartSessionRequest,
    UpdateSessionExerciseRequest, UpdateSetRequest,
};
use crate::routes::weight::{
    delete_weight_internal, record_weight_internal, update_weight_internal, LogWeightRequest,
    UpdateWeightRequest,
};
use crate::routes::workouts::{
    create_routine_internal, delete_override_internal, delete_routine_internal,
    put_override_internal, reorder_routines_internal, resolve_today, retain_active_routine_ids,
    swap_days_internal, update_routine_internal, CreateRoutineRequest, DayOverrideRequest,
    ReorderRoutinesRequest, SwapDaysRequest, UpdateRoutineRequest,
};
use crate::AppState;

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
    DeleteDiary {
        id: String,
    },
    UpsertExercise(CreateExerciseRequest),
    DeleteExercise {
        id: String,
    },
    LogWeight(LogWeightRequest),
    CreateTag(CreateTagRequest),
    DeleteTag {
        id: String,
    },
    CreateHabit(CreateHabitRequest),
    UpdateHabit {
        id: String,
        #[serde(flatten)]
        req: UpdateHabitRequest,
    },
    DeleteHabit {
        id: String,
    },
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
    DeleteTask {
        id: String,
    },
    ToggleTask {
        id: String,
        #[serde(flatten)]
        req: ToggleTaskRequest,
    },
    UpdateHeroAvatar(UpdateAvatarRequest),
    UpdateHeroSettings(UpdateHeroSettingsRequest),
    CreateRoutine(CreateRoutineRequest),
    UpdateRoutine {
        id: String,
        #[serde(flatten)]
        req: UpdateRoutineRequest,
    },
    DeleteRoutine {
        id: String,
        today: Option<String>,
    },
    ReorderRoutines(ReorderRoutinesRequest),
    SetDayOverride {
        date: String,
        #[serde(flatten)]
        req: DayOverrideRequest,
    },
    /// Skipped on replay: the two dates already point at each other.
    SwapDays(SwapDaysRequest),
    ResetDayOverride {
        date: String,
    },
    StartSession(StartSessionRequest),
    CompleteSession {
        id: String,
    },
    ReopenSession {
        id: String,
    },
    DeleteSession {
        id: String,
    },
    /// `id` is the session's.
    SaveRoutineWeights {
        id: String,
        #[serde(flatten)]
        req: SaveWeightsRequest,
    },
    AddSessionExercise {
        session_id: String,
        #[serde(flatten)]
        req: AddSessionExerciseRequest,
    },
    UpdateSessionExercise {
        id: String,
        #[serde(flatten)]
        req: UpdateSessionExerciseRequest,
    },
    DeleteSessionExercise {
        id: String,
    },
    LogSet {
        session_exercise_id: String,
        #[serde(flatten)]
        req: LogSetRequest,
    },
    UpdateSet {
        id: String,
        #[serde(flatten)]
        req: UpdateSetRequest,
    },
    DeleteSet {
        id: String,
    },
    /// `id`: the entry's row id or client id, including one that merged into another entry.
    UpdateWeight {
        id: String,
        #[serde(flatten)]
        req: UpdateWeightRequest,
    },
    DeleteWeight {
        id: String,
    },
    CreateMilestone(CreateMilestoneRequest),
    UpdateMilestone {
        id: String,
        #[serde(flatten)]
        req: UpdateMilestoneRequest,
    },
    DeleteMilestone {
        id: String,
    },
    SavePantryItem(SavePantryItemRequest),
    UnsavePantryItem {
        food_id: String,
    },
    UpdateCustomFood {
        id: String,
        #[serde(flatten)]
        req: CreateCustomFoodRequest,
    },
    /// `id` is client-made (`cust_…`).
    CreateCustomFood {
        id: String,
        #[serde(flatten)]
        req: CreateCustomFoodRequest,
    },
    DeleteCustomFood {
        id: String,
    },
    /// `id` is the source food's; `new_id` is the copy's client-made id (`cust_…`).
    CopyFood {
        id: String,
        new_id: String,
    },
    /// `id` (`rec_…`) and `food_id` (`rfood_…`) are client-made.
    CreateRecipe {
        id: String,
        food_id: String,
        #[serde(flatten)]
        req: CreateRecipeRequest,
    },
    UpdateRecipe {
        id: String,
        #[serde(flatten)]
        req: CreateRecipeRequest,
    },
    DeleteRecipe {
        id: String,
    },
    SaveRecapNote {
        date: String,
        #[serde(flatten)]
        req: UpdateRecapRequest,
    },
    SaveJournal {
        date: String,
        body: String,
    },
    AddWater {
        client_uuid: String,
        date: String,
        ml: i64,
        #[serde(default)]
        created_at: Option<String>,
    },
    DeleteWater {
        id: String,
    },
    /// `today` is the client's date when it claimed, so a claim synced days later still counts.
    ClaimHearth {
        date: String,
        #[serde(flatten)]
        req: HearthRequest,
    },
    PutPreferences(UpdatePreferencesRequest),
    UpdateTapestry(UpdateTapestryRequest),
}

#[derive(Debug, Deserialize)]
pub struct SyncBatchRequest {
    /// Parsed one at a time, so a malformed or unknown op is reported in `errors` instead of
    /// rejecting the whole batch (a 0.1.x client would resend a rejected batch forever).
    pub operations: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct SyncBatchResponse {
    pub processed: usize,
    pub skipped_duplicates: usize,
    pub errors: Vec<String>,
}

/// Counts an op as skipped (`true`) when its target is missing: deleted on another device, or
/// already gone when a batch is replayed. `Ok` keeps the op's own duplicate flag.
fn skip_if_missing(res: AppResult<bool>) -> AppResult<bool> {
    match res {
        Err(AppError::NotFound(_)) => Ok(true),
        other => other,
    }
}

/// For an op without a duplicate flag: processed (`false`), or skipped when its target is missing.
fn ignore_not_found<T>(res: AppResult<T>) -> AppResult<bool> {
    skip_if_missing(res.map(|_| false))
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

    // Every per-op error starts with `op[{idx}]: `: ops can share an id (a create and an update
    // of one habit), so only the position tells the client which one was refused.
    for (idx, raw) in req.operations.into_iter().enumerate() {
        let op = match serde_json::from_value::<SyncOperation>(raw) {
            Ok(op) => op,
            Err(e) => {
                errors.push(format!("op[{idx}]: invalid operation: {e}"));
                continue;
            }
        };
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
            SyncOperation::PatchDiary { id, req } => ignore_not_found(
                patch_diary_entry_internal(&state.pool, &auth.user_id, &id, req)
                    .await
                    .map(|dto| fuel_dates.push(dto.logged_date)),
            ),
            SyncOperation::DeleteDiary { id } => {
                delete_diary_entry_internal(&state.pool, &auth.user_id, &id)
                    .await
                    .map(|deleted| {
                        fuel_dates.extend(deleted.into_iter().map(|e| e.logged_date));
                        false
                    })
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
                delete_exercise_entry_internal(&state.pool, &auth.user_id, &id)
                    .await
                    .map(|deleted| {
                        fuel_dates.extend(deleted.into_iter().map(|e| e.logged_date));
                        false
                    })
            }
            SyncOperation::LogWeight(w) => record_weight_internal(&state.pool, &auth.user_id, w)
                .await
                .map(|(_, dup)| dup),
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
                ignore_not_found(update_habit_internal(&state.pool, &auth.user_id, &id, req).await)
            }
            SyncOperation::DeleteHabit { id } => {
                ignore_not_found(delete_habit_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::ScoreHabit { id, req } => skip_if_missing(
                score_habit_internal(&state.pool, &auth.user_id, &id, req)
                    .await
                    .map(|(_, dup)| dup),
            ),
            SyncOperation::CreateTask(task_req) => {
                create_task_internal(&state.pool, &auth.user_id, task_req)
                    .await
                    .map(|(_, dup)| dup)
            }
            SyncOperation::UpdateTask { id, req } => {
                ignore_not_found(update_task_internal(&state.pool, &auth.user_id, &id, req).await)
            }
            SyncOperation::DeleteTask { id } => {
                ignore_not_found(delete_task_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::ToggleTask { id, req } => {
                ignore_not_found(toggle_task_internal(&state.pool, &auth.user_id, &id, req).await)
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
            SyncOperation::CreateRoutine(req) => {
                ignore_not_found(create_routine_internal(&state.pool, &auth.user_id, req).await)
            }
            SyncOperation::UpdateRoutine { id, req } => ignore_not_found(
                update_routine_internal(&state.pool, &auth.user_id, &id, req).await,
            ),
            SyncOperation::DeleteRoutine { id, today } => ignore_not_found(
                delete_routine_internal(&state.pool, &auth.user_id, &id, today.as_deref()).await,
            ),
            SyncOperation::ReorderRoutines(req) => {
                match retain_active_routine_ids(&state.pool, &auth.user_id, req.ids).await {
                    Ok(ids) => ignore_not_found(
                        reorder_routines_internal(&state.pool, &auth.user_id, &ids).await,
                    ),
                    Err(e) => Err(e),
                }
            }
            SyncOperation::SetDayOverride { date, req } => ignore_not_found(
                put_override_internal(&state.pool, &auth.user_id, &date, req).await,
            ),
            SyncOperation::SwapDays(req) => {
                swap_days_internal(&state.pool, &auth.user_id, &req, true)
                    .await
                    .map(|(_, skipped)| skipped)
            }
            SyncOperation::ResetDayOverride { date } => {
                ignore_not_found(delete_override_internal(&state.pool, &auth.user_id, &date).await)
            }
            SyncOperation::StartSession(req) => {
                ignore_not_found(start_session_internal(&state.pool, &auth.user_id, req).await)
            }
            SyncOperation::CompleteSession { id } => {
                ignore_not_found(complete_session_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::ReopenSession { id } => {
                ignore_not_found(reopen_session_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::DeleteSession { id } => {
                ignore_not_found(delete_session_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::SaveRoutineWeights { id, req } => {
                ignore_not_found(save_weights_internal(&state.pool, &auth.user_id, &id, req).await)
            }
            SyncOperation::AddSessionExercise { session_id, req } => ignore_not_found(
                add_exercise_internal(&state.pool, &auth.user_id, &session_id, req).await,
            ),
            SyncOperation::UpdateSessionExercise { id, req } => ignore_not_found(
                update_exercise_internal(&state.pool, &auth.user_id, &id, req).await,
            ),
            SyncOperation::DeleteSessionExercise { id } => {
                ignore_not_found(delete_exercise_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::LogSet {
                session_exercise_id,
                req,
            } => ignore_not_found(
                log_set_internal(&state.pool, &auth.user_id, &session_exercise_id, req).await,
            ),
            SyncOperation::UpdateSet { id, req } => {
                ignore_not_found(update_set_internal(&state.pool, &auth.user_id, &id, req).await)
            }
            SyncOperation::DeleteSet { id } => {
                ignore_not_found(delete_set_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::UpdateWeight { id, req } => {
                ignore_not_found(update_weight_internal(&state.pool, &auth.user_id, &id, req).await)
            }
            SyncOperation::DeleteWeight { id } => {
                ignore_not_found(delete_weight_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::CreateMilestone(req) => {
                ignore_not_found(create_milestone_internal(&state.pool, &auth.user_id, req).await)
            }
            SyncOperation::UpdateMilestone { id, req } => ignore_not_found(
                update_milestone_internal(&state.pool, &auth.user_id, &id, req).await,
            ),
            SyncOperation::DeleteMilestone { id } => {
                ignore_not_found(delete_milestone_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::SavePantryItem(req) => ignore_not_found(
                save_pantry_item_internal(&state.pool, &auth.user_id, &req.food_id).await,
            ),
            SyncOperation::UnsavePantryItem { food_id } => ignore_not_found(
                remove_pantry_item_internal(&state.pool, &auth.user_id, &food_id).await,
            ),
            SyncOperation::UpdateCustomFood { id, req } => ignore_not_found(
                update_custom_food_internal(&state.pool, &auth.user_id, &id, req).await,
            ),
            SyncOperation::CreateCustomFood { id, req } => {
                create_custom_food_synced(&state.pool, &auth.user_id, &id, req)
                    .await
                    .map(|(_, dup)| dup)
            }
            SyncOperation::DeleteCustomFood { id } => {
                ignore_not_found(delete_custom_food_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::CopyFood { id, new_id } => skip_if_missing(
                copy_food_internal(&state.pool, &auth.user_id, &id, Some(&new_id))
                    .await
                    .map(|(_, dup)| dup),
            ),
            SyncOperation::CreateRecipe { id, food_id, req } => skip_if_missing(
                create_recipe_internal(&state.pool, &auth.user_id, Some((&id, &food_id)), req)
                    .await
                    .map(|(_, dup)| dup),
            ),
            SyncOperation::UpdateRecipe { id, req } => {
                ignore_not_found(update_recipe_internal(&state.pool, &auth.user_id, &id, req).await)
            }
            SyncOperation::DeleteRecipe { id } => {
                ignore_not_found(delete_recipe_internal(&state.pool, &auth.user_id, &id).await)
            }
            SyncOperation::SaveRecapNote { date, req } => ignore_not_found(
                put_recap_note_internal(&state.pool, &auth.user_id, &date, req.note).await,
            ),
            SyncOperation::SaveJournal { date, body } => ignore_not_found(
                put_journal_internal(&state.pool, &auth.user_id, &date, &body).await,
            ),
            SyncOperation::AddWater {
                client_uuid,
                date,
                ml,
                created_at,
            } => add_water_internal(
                &state.pool,
                &auth.user_id,
                AddWaterRequest {
                    client_uuid: Some(client_uuid),
                    date,
                    ml,
                    created_at,
                },
            )
            .await
            .map(|r| r.duplicate),
            SyncOperation::DeleteWater { id } => ignore_not_found(
                delete_water_internal(&state.pool, &auth.user_id, &id).await,
            ),
            SyncOperation::ClaimHearth { date, req } => match resolve_today(req.today.as_deref()) {
                Ok(today) => ignore_not_found(
                    claim_hearth_internal(&state.pool, &auth.user_id, &date, &today).await,
                ),
                Err(e) => Err(e),
            },
            SyncOperation::PutPreferences(req) => {
                ignore_not_found(update_preferences_internal(&state.pool, &auth.user_id, req).await)
            }
            SyncOperation::UpdateTapestry(req) => {
                ignore_not_found(update_tapestry_internal(&state.pool, &auth.user_id, req).await)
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
            // Not the op's fault: answer 503 so the client keeps its whole queue and sends it
            // again. The ops before this one have been applied and replay as duplicates.
            Err(e) if e.is_server_fault() => {
                tracing::error!(error = %e, op = idx, "sync batch stopped on a server error");
                return Err(AppError::ServiceUnavailable(
                    "the server could not save your changes right now; they will be sent again"
                        .to_string(),
                ));
            }
            Err(e) => errors.push(format!("op[{idx}]: {e}")),
        }
    }

    Ok(Json(SyncBatchResponse {
        processed,
        skipped_duplicates,
        errors,
    }))
}
