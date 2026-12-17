//! Workout routines, dated weekday schedules, per-date overrides and day resolution.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::Utc;
use salo_core::rpg::{parse_ymd, weekday_from_ymd};
use salo_core::schedule::{
    add_days, days_between, in_effect, mask_from_weekdays, weekdays_from_mask, Dated,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection, SqliteExecutor, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::diary::validate_iso_date;
use crate::routes::quests::today_iso;
use crate::AppState;

/// Takes SQLite's write lock up front for transactions that read before they write.
const BEGIN_WRITE: &str = "BEGIN IMMEDIATE";

#[derive(Debug, Clone, Serialize)]
pub struct RoutineExerciseDto {
    pub id: String,
    pub position: i64,
    pub name: String,
    pub target_sets: i64,
    pub target_reps: i64,
    pub weight_kg: f64,
    pub rest_sec: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RoutineDto {
    pub id: String,
    pub name: String,
    /// Up to five characters, shown in the week strip.
    pub short_name: String,
    /// Weekdays in effect on the request's `today` (the client's date; the server's UTC date
    /// when omitted) as `0 = Sunday … 6`.
    pub weekdays: Vec<u8>,
    pub sort_order: i64,
    pub archived: bool,
    pub exercises: Vec<RoutineExerciseDto>,
    pub schedule_history: Vec<Dated<Vec<u8>>>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RoutineExerciseInput {
    pub id: Option<String>,
    pub name: String,
    pub target_sets: i64,
    pub target_reps: i64,
    pub weight_kg: f64,
    pub rest_sec: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateRoutineRequest {
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub short_name: Option<String>,
    pub weekdays: Vec<u8>,
    pub exercises: Vec<RoutineExerciseInput>,
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRoutineRequest {
    pub name: Option<String>,
    #[serde(default)]
    pub short_name: Option<String>,
    pub weekdays: Option<Vec<u8>>,
    pub exercises: Option<Vec<RoutineExerciseInput>>,
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ReorderRoutinesRequest {
    pub ids: Vec<String>,
    /// The client's local date, used only for the response's weekdays (default: server date).
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DayOverrideRequest {
    /// `routine` or `rest`.
    pub kind: String,
    pub routine_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SwapDaysRequest {
    pub date_a: String,
    pub date_b: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DayPlanDto {
    pub date: String,
    /// `override`, `schedule` or `none`.
    pub source: String,
    /// `routine`, `rest` or `none`.
    pub kind: String,
    pub routine_id: Option<String>,
    pub routine_name: Option<String>,
    pub swapped_with_date: Option<String>,
    pub clash: bool,
}

#[derive(Debug, Deserialize)]
pub struct TodayQuery {
    pub today: Option<String>,
}

fn validate_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    let n = name.chars().count();
    if !(1..=60).contains(&n) {
        return Err(AppError::BadRequest(
            "name must be 1..=60 characters".to_string(),
        ));
    }
    Ok(name.to_string())
}

/// Default week-strip label: the first word, letters and digits only, cut to five
/// characters ("Day" when nothing is left); on a clash with `taken`, the last character
/// becomes 2..=9. Mirrors `defaultShortName` in web/src/lib/workout.ts.
pub fn derive_short_name(name: &str, taken: &[String]) -> String {
    let word: String = name
        .split_whitespace()
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .take(5)
        .collect();
    let base = if word.is_empty() {
        "Day".to_string()
    } else {
        word
    };
    if !taken.iter().any(|t| t == &base) {
        return base;
    }
    let stem: String = base.chars().take(4).collect();
    for n in 2..=9 {
        let cand = format!("{stem}{n}");
        if !taken.iter().any(|t| t == &cand) {
            return cand;
        }
    }
    base
}

fn validate_short_name(raw: &str) -> AppResult<Option<String>> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(None);
    }
    if s.chars().count() > 5 {
        return Err(AppError::BadRequest(
            "short_name must be 1..=5 characters".to_string(),
        ));
    }
    Ok(Some(s.to_string()))
}

async fn taken_short_names(
    conn: &mut sqlx::SqliteConnection,
    user_id: &str,
    except_id: &str,
) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT short_name FROM workout_routines
         WHERE user_id = ? AND archived = 0 AND id != ? AND short_name IS NOT NULL",
    )
    .bind(user_id)
    .bind(except_id)
    .fetch_all(conn)
    .await?)
}

fn validate_weekdays(days: &[u8]) -> AppResult<u8> {
    if days.iter().any(|d| *d > 6) {
        return Err(AppError::BadRequest(
            "weekdays must be between 0 (Sunday) and 6 (Saturday)".to_string(),
        ));
    }
    Ok(mask_from_weekdays(days))
}

/// Validates one exercise's fields and returns the trimmed name.
pub(crate) fn validate_exercise_fields(
    name: &str,
    target_sets: i64,
    target_reps: i64,
    weight_kg: f64,
    rest_sec: i64,
) -> AppResult<String> {
    let name = validate_name(name)?;
    if !(1..=20).contains(&target_sets) {
        return Err(AppError::BadRequest(
            "target_sets must be 1..=20".to_string(),
        ));
    }
    if !(1..=100).contains(&target_reps) {
        return Err(AppError::BadRequest(
            "target_reps must be 1..=100".to_string(),
        ));
    }
    if !weight_kg.is_finite() || !(0.0..=1000.0).contains(&weight_kg) {
        return Err(AppError::BadRequest(
            "weight_kg must be 0..=1000".to_string(),
        ));
    }
    if !(0..=900).contains(&rest_sec) {
        return Err(AppError::BadRequest("rest_sec must be 0..=900".to_string()));
    }
    Ok(name)
}

fn validate_exercises(list: &[RoutineExerciseInput]) -> AppResult<()> {
    let mut seen = std::collections::HashSet::new();
    for e in list {
        validate_exercise_fields(
            &e.name,
            e.target_sets,
            e.target_reps,
            e.weight_kg,
            e.rest_sec,
        )?;
        if let Some(id) = e.id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if !seen.insert(id.to_string()) {
                return Err(AppError::BadRequest("duplicate exercise id".to_string()));
            }
        }
    }
    Ok(())
}

pub(crate) fn resolve_today(today: Option<&str>) -> AppResult<String> {
    match today.map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => {
            validate_iso_date(t)?;
            Ok(t.to_string())
        }
        None => Ok(today_iso()),
    }
}

/// Inserts a schedule row, replacing one already dated `effective_from`.
async fn upsert_schedule(
    conn: &mut SqliteConnection,
    routine_id: &str,
    effective_from: &str,
    mask: u8,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO workout_routine_schedules (routine_id, effective_from, weekday_mask)
         VALUES (?, ?, ?)
         ON CONFLICT(routine_id, effective_from) DO UPDATE SET weekday_mask = excluded.weekday_mask",
    )
    .bind(routine_id)
    .bind(effective_from)
    .bind(i64::from(mask))
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Drops schedule rows dated after `from`, so a change made "today" is not
/// overridden by a row written with a later (e.g. client-local) date.
async fn drop_later_schedules(
    conn: &mut SqliteConnection,
    routine_id: &str,
    from: &str,
) -> AppResult<()> {
    sqlx::query(
        "DELETE FROM workout_routine_schedules WHERE routine_id = ? AND effective_from > ?",
    )
    .bind(routine_id)
    .bind(from)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn load_history(conn: &mut SqliteConnection, routine_id: &str) -> AppResult<Vec<Dated<u8>>> {
    let rows = sqlx::query(
        "SELECT effective_from, weekday_mask FROM workout_routine_schedules
         WHERE routine_id = ? ORDER BY effective_from",
    )
    .bind(routine_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| Dated {
            effective_from: r.get("effective_from"),
            value: r.get::<i64, _>("weekday_mask") as u8,
        })
        .collect())
}

/// A routine's exercises in order. Takes any executor, so a caller holding a pooled connection
/// reads on it instead of waiting for a second one.
pub(crate) async fn load_exercises(
    conn: impl SqliteExecutor<'_>,
    routine_id: &str,
) -> AppResult<Vec<RoutineExerciseDto>> {
    let rows = sqlx::query(
        "SELECT id, position, name, target_sets, target_reps, weight_kg, rest_sec
         FROM workout_routine_exercises WHERE routine_id = ? ORDER BY position",
    )
    .bind(routine_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .iter()
        .map(|r| RoutineExerciseDto {
            id: r.get("id"),
            position: r.get("position"),
            name: r.get("name"),
            target_sets: r.get("target_sets"),
            target_reps: r.get("target_reps"),
            weight_kg: r.get::<Option<f64>, _>("weight_kg").unwrap_or(0.0),
            rest_sec: r.get::<Option<i64>, _>("rest_sec").unwrap_or(0),
        })
        .collect())
}

async fn build_routine_dto(
    pool: &SqlitePool,
    row: &sqlx::sqlite::SqliteRow,
    today: &str,
) -> AppResult<RoutineDto> {
    let id: String = row.get("id");
    let history = load_history(&mut *pool.acquire().await?, &id).await?;
    let weekdays = in_effect(&history, today)
        .map(|m| weekdays_from_mask(*m))
        .unwrap_or_default();
    Ok(RoutineDto {
        short_name: row
            .get::<Option<String>, _>("short_name")
            .unwrap_or_else(|| derive_short_name(&row.get::<String, _>("name"), &[])),
        exercises: load_exercises(pool, &id).await?,
        schedule_history: history
            .iter()
            .map(|h| Dated {
                effective_from: h.effective_from.clone(),
                value: weekdays_from_mask(h.value),
            })
            .collect(),
        weekdays,
        sort_order: row.get("sort_order"),
        archived: row.get::<i64, _>("archived") != 0,
        name: row.get("name"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        id,
    })
}

pub(crate) async fn fetch_routine_row(
    pool: impl SqliteExecutor<'_>,
    user_id: &str,
    id: &str,
) -> AppResult<sqlx::sqlite::SqliteRow> {
    sqlx::query("SELECT * FROM workout_routines WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("routine not found".to_string()))
}

/// Like `fetch_routine_row` but archived routines count as not found.
pub(crate) async fn fetch_active_routine_row(
    pool: impl SqliteExecutor<'_>,
    user_id: &str,
    id: &str,
) -> AppResult<sqlx::sqlite::SqliteRow> {
    let row = fetch_routine_row(pool, user_id, id).await?;
    if row.get::<i64, _>("archived") != 0 {
        return Err(AppError::NotFound("routine not found".to_string()));
    }
    Ok(row)
}

/// Replaces the routine's exercises with the full ordered list.
async fn replace_exercises(
    tx: &mut SqliteConnection,
    routine_id: &str,
    list: &[RoutineExerciseInput],
) -> AppResult<()> {
    let existing: Vec<String> =
        sqlx::query_scalar("SELECT id FROM workout_routine_exercises WHERE routine_id = ?")
            .bind(routine_id)
            .fetch_all(&mut *tx)
            .await?;
    let mut keep: Vec<String> = Vec::new();
    for (pos, e) in list.iter().enumerate() {
        let name = validate_name(&e.name)?;
        let given = e.id.as_deref().map(str::trim).filter(|s| !s.is_empty());
        match given {
            Some(id) if existing.iter().any(|x| x == id) => {
                sqlx::query(
                    "UPDATE workout_routine_exercises
                     SET position = ?, name = ?, target_sets = ?, target_reps = ?, weight_kg = ?, rest_sec = ?
                     WHERE id = ? AND routine_id = ?",
                )
                .bind(pos as i64)
                .bind(&name)
                .bind(e.target_sets)
                .bind(e.target_reps)
                .bind(e.weight_kg)
                .bind(e.rest_sec)
                .bind(id)
                .bind(routine_id)
                .execute(&mut *tx)
                .await?;
                keep.push(id.to_string());
            }
            other => {
                let id = other
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| Uuid::new_v4().to_string());
                let taken: Option<String> =
                    sqlx::query_scalar("SELECT id FROM workout_routine_exercises WHERE id = ?")
                        .bind(&id)
                        .fetch_optional(&mut *tx)
                        .await?;
                if taken.is_some() {
                    return Err(AppError::Conflict("exercise id already exists".to_string()));
                }
                sqlx::query(
                    "INSERT INTO workout_routine_exercises
                     (id, routine_id, position, name, target_sets, target_reps, weight_kg, rest_sec)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(&id)
                .bind(routine_id)
                .bind(pos as i64)
                .bind(&name)
                .bind(e.target_sets)
                .bind(e.target_reps)
                .bind(e.weight_kg)
                .bind(e.rest_sec)
                .execute(&mut *tx)
                .await?;
                keep.push(id);
            }
        }
    }
    for id in existing.iter().filter(|id| !keep.contains(id)) {
        sqlx::query("DELETE FROM workout_routine_exercises WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// `GET /api/v1/workouts/routines`
pub async fn list_routines(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<TodayQuery>,
) -> AppResult<Json<Vec<RoutineDto>>> {
    Ok(Json(
        list_routines_internal(&state.pool, &user.user_id, q.today.as_deref()).await?,
    ))
}

pub(crate) async fn list_routines_internal(
    pool: &SqlitePool,
    user_id: &str,
    today: Option<&str>,
) -> AppResult<Vec<RoutineDto>> {
    let today = resolve_today(today)?;
    let rows = sqlx::query(
        "SELECT * FROM workout_routines WHERE user_id = ? AND archived = 0
         ORDER BY sort_order, created_at",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        out.push(build_routine_dto(pool, row, &today).await?);
    }
    Ok(out)
}

/// `POST /api/v1/workouts/routines`
pub async fn create_routine(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateRoutineRequest>,
) -> AppResult<Json<RoutineDto>> {
    Ok(Json(
        create_routine_internal(&state.pool, &user.user_id, req).await?,
    ))
}

pub(crate) async fn create_routine_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: CreateRoutineRequest,
) -> AppResult<RoutineDto> {
    let name = validate_name(&req.name)?;
    let short = req
        .short_name
        .as_deref()
        .map(validate_short_name)
        .transpose()?
        .flatten();
    let mask = validate_weekdays(&req.weekdays)?;
    validate_exercises(&req.exercises)?;
    let today = resolve_today(req.today.as_deref())?;
    let id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    if let Some(existing) = sqlx::query("SELECT * FROM workout_routines WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
    {
        drop(tx);
        let owner: String = existing.get("user_id");
        if owner != user_id {
            return Err(AppError::Conflict("routine id already exists".to_string()));
        }
        return build_routine_dto(pool, &existing, &today).await;
    }

    let taken = taken_short_names(&mut tx, user_id, &id).await?;
    let short = match short {
        Some(s) if taken.contains(&s) => {
            return Err(AppError::Conflict(
                "another routine already uses this short name".to_string(),
            ))
        }
        Some(s) => s,
        None => derive_short_name(&name, &taken),
    };
    let now = Utc::now().to_rfc3339();
    let next_order: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM workout_routines WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO workout_routines (id, user_id, name, short_name, sort_order, archived, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 0, ?, ?)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(&name)
    .bind(&short)
    .bind(next_order)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    upsert_schedule(&mut tx, &id, &today, mask).await?;
    replace_exercises(&mut tx, &id, &req.exercises).await?;
    tx.commit().await?;
    let row = fetch_routine_row(pool, user_id, &id).await?;
    build_routine_dto(pool, &row, &today).await
}

/// `PUT /api/v1/workouts/routines/{id}`
pub async fn update_routine(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateRoutineRequest>,
) -> AppResult<Json<RoutineDto>> {
    Ok(Json(
        update_routine_internal(&state.pool, &user.user_id, &id, req).await?,
    ))
}

pub(crate) async fn update_routine_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: UpdateRoutineRequest,
) -> AppResult<RoutineDto> {
    let name = req.name.as_deref().map(validate_name).transpose()?;
    let short = req
        .short_name
        .as_deref()
        .map(validate_short_name)
        .transpose()?
        .flatten();
    let mask = req.weekdays.as_deref().map(validate_weekdays).transpose()?;
    if let Some(list) = &req.exercises {
        validate_exercises(list)?;
    }
    let today = resolve_today(req.today.as_deref())?;
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    fetch_active_routine_row(&mut *tx, user_id, id).await?;
    if let Some(s) = &short {
        if taken_short_names(&mut tx, user_id, id).await?.contains(s) {
            return Err(AppError::Conflict(
                "another routine already uses this short name".to_string(),
            ));
        }
    }

    if let Some(mask) = mask {
        drop_later_schedules(&mut tx, id, &today).await?;
        let history = load_history(&mut tx, id).await?;
        if in_effect(&history, &today).copied() != Some(mask) {
            upsert_schedule(&mut tx, id, &today, mask).await?;
        }
    }
    if let Some(list) = &req.exercises {
        replace_exercises(&mut tx, id, list).await?;
    }
    sqlx::query(
        "UPDATE workout_routines SET name = COALESCE(?, name),
         short_name = COALESCE(?, short_name), updated_at = ? WHERE id = ?",
    )
    .bind(name)
    .bind(short)
    .bind(Utc::now().to_rfc3339())
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let row = fetch_routine_row(pool, user_id, id).await?;
    build_routine_dto(pool, &row, &today).await
}

/// `DELETE /api/v1/workouts/routines/{id}?today=YYYY-MM-DD` (archives the routine).
pub async fn delete_routine(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Query(q): Query<TodayQuery>,
) -> AppResult<Json<serde_json::Value>> {
    delete_routine_internal(&state.pool, &user.user_id, &id, q.today.as_deref()).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub(crate) async fn delete_routine_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    today: Option<&str>,
) -> AppResult<()> {
    let today = resolve_today(today)?;
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    fetch_active_routine_row(&mut *tx, user_id, id).await?;
    sqlx::query("UPDATE workout_routines SET archived = 1, updated_at = ? WHERE id = ?")
        .bind(Utc::now().to_rfc3339())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    drop_later_schedules(&mut tx, id, &today).await?;
    upsert_schedule(&mut tx, id, &today, 0).await?;
    tx.commit().await?;
    Ok(())
}

/// `PUT /api/v1/workouts/routines/order`
pub async fn reorder_routines(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<ReorderRoutinesRequest>,
) -> AppResult<Json<Vec<RoutineDto>>> {
    let today = resolve_today(req.today.as_deref())?;
    reorder_routines_internal(&state.pool, &user.user_id, &req.ids).await?;
    Ok(Json(
        list_routines_internal(&state.pool, &user.user_id, Some(&today)).await?,
    ))
}

/// `ids` without those that do not name one of the user's active routines, order kept. An
/// offline reorder naming a routine archived on another device still orders the rest.
pub(crate) async fn retain_active_routine_ids(
    pool: &SqlitePool,
    user_id: &str,
    ids: Vec<String>,
) -> AppResult<Vec<String>> {
    let active: std::collections::HashSet<String> =
        sqlx::query_scalar("SELECT id FROM workout_routines WHERE user_id = ? AND archived = 0")
            .bind(user_id)
            .fetch_all(pool)
            .await?
            .into_iter()
            .collect();
    Ok(ids.into_iter().filter(|id| active.contains(id)).collect())
}

pub(crate) async fn reorder_routines_internal(
    pool: &SqlitePool,
    user_id: &str,
    ids: &[String],
) -> AppResult<()> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    for (idx, id) in ids.iter().enumerate() {
        let res = sqlx::query(
            "UPDATE workout_routines SET sort_order = ?
             WHERE id = ? AND user_id = ? AND archived = 0",
        )
        .bind(idx as i64)
        .bind(id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            // Dropping the transaction rolls back every earlier update.
            return Err(AppError::NotFound("routine not found".to_string()));
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Resolves what the user trains on `date`: override, else schedule, else none.
pub async fn resolve_day_plan(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
) -> AppResult<DayPlanDto> {
    let mut conn = pool.acquire().await?;
    resolve_day_plan_conn(&mut conn, user_id, date).await
}

/// A stored per-date override, with its routine's name when it points at one.
pub(crate) struct PlanOverride {
    kind: String,
    routine_id: Option<String>,
    routine_name: Option<String>,
    swapped_with_date: Option<String>,
}

impl PlanOverride {
    fn from_row(row: &sqlx::sqlite::SqliteRow) -> Self {
        Self {
            kind: row.get("kind"),
            routine_id: row.get("routine_id"),
            routine_name: row.get("routine_name"),
            swapped_with_date: row.get("swapped_with_date"),
        }
    }
}

/// A routine (archived included) with its dated weekday-mask history.
pub(crate) struct PlanRoutine {
    id: String,
    name: String,
    history: Vec<Dated<u8>>,
}

/// The one rule for what the user trains on `date`: the override if any, else the first routine
/// (in the given order) whose schedule in effect that day includes the weekday, else none.
/// Shared by the single-day and range resolvers so they cannot drift.
fn plan_for_date(
    date: &str,
    weekday: u8,
    ov: Option<&PlanOverride>,
    routines: &[PlanRoutine],
) -> DayPlanDto {
    let mut plan = DayPlanDto {
        date: date.to_string(),
        source: "none".to_string(),
        kind: "none".to_string(),
        routine_id: None,
        routine_name: None,
        swapped_with_date: None,
        clash: false,
    };
    if let Some(ov) = ov {
        plan.source = "override".to_string();
        plan.kind = ov.kind.clone();
        plan.routine_id = ov.routine_id.clone();
        plan.routine_name = ov.routine_name.clone();
        plan.swapped_with_date = ov.swapped_with_date.clone();
        return plan;
    }
    let mut matches = routines
        .iter()
        .filter(|r| in_effect(&r.history, date).is_some_and(|mask| mask & (1 << weekday) != 0));
    let first = matches.next();
    plan.clash = first.is_some() && matches.next().is_some();
    if let Some(r) = first {
        plan.source = "schedule".to_string();
        plan.kind = "routine".to_string();
        plan.routine_id = Some(r.id.clone());
        plan.routine_name = Some(r.name.clone());
    }
    plan
}

fn weekday_of(date: &str) -> AppResult<u8> {
    let (y, m, d) =
        parse_ymd(date).ok_or_else(|| AppError::BadRequest(format!("invalid date '{date}'")))?;
    Ok(weekday_from_ymd(y, m, d))
}

const OVERRIDE_SELECT: &str =
    "SELECT o.date, o.kind, o.routine_id, o.swapped_with_date, r.name AS routine_name
     FROM workout_day_overrides o
     LEFT JOIN workout_routines r ON r.id = o.routine_id";

pub(crate) async fn resolve_day_plan_conn(
    conn: &mut SqliteConnection,
    user_id: &str,
    date: &str,
) -> AppResult<DayPlanDto> {
    validate_iso_date(date)?;
    let weekday = weekday_of(date)?;
    let ov = sqlx::query(&format!(
        "{OVERRIDE_SELECT} WHERE o.user_id = ? AND o.date = ?"
    ))
    .bind(user_id)
    .bind(date)
    .fetch_optional(&mut *conn)
    .await?
    .map(|row| PlanOverride::from_row(&row));
    let mut routines = Vec::new();
    if ov.is_none() {
        let rows = sqlx::query(
            "SELECT id, name FROM workout_routines WHERE user_id = ? ORDER BY sort_order, created_at",
        )
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
        for row in &rows {
            let id: String = row.get("id");
            let history = load_history(conn, &id).await?;
            routines.push(PlanRoutine {
                name: row.get("name"),
                id,
                history,
            });
        }
    }
    Ok(plan_for_date(date, weekday, ov.as_ref(), &routines))
}

/// Resolves every date in `[from, to]` (inclusive, in order) with one query per table.
pub async fn resolve_day_plans(
    pool: &SqlitePool,
    user_id: &str,
    from: &str,
    to: &str,
) -> AppResult<Vec<DayPlanDto>> {
    validate_iso_date(from)?;
    validate_iso_date(to)?;
    let span = days_between(from, to)
        .filter(|n| *n >= 0)
        .ok_or_else(|| AppError::BadRequest("invalid date range".to_string()))?;

    let rows = sqlx::query(
        "SELECT id, name FROM workout_routines WHERE user_id = ? ORDER BY sort_order, created_at",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let mut histories: HashMap<String, Vec<Dated<u8>>> = HashMap::new();
    for row in sqlx::query(
        "SELECT s.routine_id, s.effective_from, s.weekday_mask
         FROM workout_routine_schedules s
         JOIN workout_routines r ON r.id = s.routine_id
         WHERE r.user_id = ? ORDER BY s.effective_from",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?
    {
        histories
            .entry(row.get("routine_id"))
            .or_default()
            .push(Dated {
                effective_from: row.get("effective_from"),
                value: row.get::<i64, _>("weekday_mask") as u8,
            });
    }
    let routines: Vec<PlanRoutine> = rows
        .iter()
        .map(|row| {
            let id: String = row.get("id");
            PlanRoutine {
                history: histories.remove(&id).unwrap_or_default(),
                name: row.get("name"),
                id,
            }
        })
        .collect();
    let overrides: HashMap<String, PlanOverride> = sqlx::query(&format!(
        "{OVERRIDE_SELECT} WHERE o.user_id = ? AND o.date >= ? AND o.date <= ?"
    ))
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|row| (row.get("date"), PlanOverride::from_row(row)))
    .collect();

    let mut plans = Vec::with_capacity(span as usize + 1);
    for offset in 0..=span {
        let date = add_days(from, offset)
            .ok_or_else(|| AppError::BadRequest("invalid date range".to_string()))?;
        let weekday = weekday_of(&date)?;
        plans.push(plan_for_date(
            &date,
            weekday,
            overrides.get(&date),
            &routines,
        ));
    }
    Ok(plans)
}

/// `PUT /api/v1/workouts/overrides/{date}`
pub async fn put_override(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
    Json(req): Json<DayOverrideRequest>,
) -> AppResult<Json<DayPlanDto>> {
    Ok(Json(
        put_override_internal(&state.pool, &user.user_id, &date, req).await?,
    ))
}

pub(crate) async fn put_override_internal(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
    req: DayOverrideRequest,
) -> AppResult<DayPlanDto> {
    validate_iso_date(date)?;
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let routine_id = match req.kind.as_str() {
        "rest" => None,
        "routine" => {
            let id = req
                .routine_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AppError::BadRequest("routine_id is required".to_string()))?;
            fetch_active_routine_row(&mut *tx, user_id, id).await?;
            Some(id.to_string())
        }
        other => {
            return Err(AppError::BadRequest(format!(
                "invalid kind '{other}'; expected routine or rest"
            )))
        }
    };
    write_override(
        &mut tx,
        user_id,
        date,
        &req.kind,
        routine_id.as_deref(),
        None,
    )
    .await?;
    tx.commit().await?;
    resolve_day_plan(pool, user_id, date).await
}

async fn write_override(
    conn: &mut SqliteConnection,
    user_id: &str,
    date: &str,
    kind: &str,
    routine_id: Option<&str>,
    swapped_with: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO workout_day_overrides (user_id, date, kind, routine_id, swapped_with_date, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT(user_id, date) DO UPDATE SET
            kind = excluded.kind, routine_id = excluded.routine_id,
            swapped_with_date = excluded.swapped_with_date, updated_at = excluded.updated_at",
    )
    .bind(user_id)
    .bind(date)
    .bind(kind)
    .bind(routine_id)
    .bind(swapped_with)
    .bind(Utc::now().to_rfc3339())
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// `DELETE /api/v1/workouts/overrides/{date}`
pub async fn delete_override(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
) -> AppResult<Json<DayPlanDto>> {
    Ok(Json(
        delete_override_internal(&state.pool, &user.user_id, &date).await?,
    ))
}

pub(crate) async fn delete_override_internal(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
) -> AppResult<DayPlanDto> {
    validate_iso_date(date)?;
    sqlx::query("DELETE FROM workout_day_overrides WHERE user_id = ? AND date = ?")
        .bind(user_id)
        .bind(date)
        .execute(pool)
        .await?;
    resolve_day_plan(pool, user_id, date).await
}

/// `POST /api/v1/workouts/overrides/swap`
pub async fn swap_days(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<SwapDaysRequest>,
) -> AppResult<Json<Vec<DayPlanDto>>> {
    let (plans, _) = swap_days_internal(&state.pool, &user.user_id, &req, false).await?;
    Ok(Json(plans))
}

/// Swaps what two dates train. A swap is a toggle, so a replayed one would undo it: with
/// `skip_if_swapped` (offline sync) nothing is written when both dates already hold overrides
/// pointing at each other, and the returned flag is `true`.
pub(crate) async fn swap_days_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: &SwapDaysRequest,
    skip_if_swapped: bool,
) -> AppResult<(Vec<DayPlanDto>, bool)> {
    validate_iso_date(&req.date_a)?;
    validate_iso_date(&req.date_b)?;
    if req.date_a == req.date_b {
        return Err(AppError::BadRequest(
            "cannot swap a day with itself".to_string(),
        ));
    }
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    if skip_if_swapped && swapped_with_each_other(&mut tx, user_id, req).await? {
        drop(tx);
        return Ok((pair_plans(pool, user_id, req).await?, true));
    }
    let plan_a = resolve_day_plan_conn(&mut tx, user_id, &req.date_a).await?;
    let plan_b = resolve_day_plan_conn(&mut tx, user_id, &req.date_b).await?;
    for (date, other, other_date) in [
        (&req.date_a, &plan_b, &req.date_b),
        (&req.date_b, &plan_a, &req.date_a),
    ] {
        // An archived routine is never copied into a new override: that side rests instead.
        let rid = match (other.kind.as_str(), other.routine_id.as_deref()) {
            ("routine", Some(rid)) => {
                match fetch_active_routine_row(&mut *tx, user_id, rid).await {
                    Ok(_) => Some(rid),
                    Err(AppError::NotFound(_)) => None,
                    Err(e) => return Err(e),
                }
            }
            _ => None,
        };
        match rid {
            Some(rid) => {
                write_override(
                    &mut tx,
                    user_id,
                    date,
                    "routine",
                    Some(rid),
                    Some(other_date),
                )
                .await?
            }
            None => write_override(&mut tx, user_id, date, "rest", None, Some(other_date)).await?,
        }
    }
    tx.commit().await?;
    Ok((pair_plans(pool, user_id, req).await?, false))
}

/// The plans of `date_a` and `date_b`, in that order.
async fn pair_plans(
    pool: &SqlitePool,
    user_id: &str,
    req: &SwapDaysRequest,
) -> AppResult<Vec<DayPlanDto>> {
    Ok(vec![
        resolve_day_plan(pool, user_id, &req.date_a).await?,
        resolve_day_plan(pool, user_id, &req.date_b).await?,
    ])
}

/// Whether both dates hold overrides whose `swapped_with_date` points at the other one.
async fn swapped_with_each_other(
    conn: &mut SqliteConnection,
    user_id: &str,
    req: &SwapDaysRequest,
) -> AppResult<bool> {
    let pointing: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM workout_day_overrides WHERE user_id = ?
         AND ((date = ? AND swapped_with_date = ?) OR (date = ? AND swapped_with_date = ?))",
    )
    .bind(user_id)
    .bind(&req.date_a)
    .bind(&req.date_b)
    .bind(&req.date_b)
    .bind(&req.date_a)
    .fetch_one(&mut *conn)
    .await?;
    Ok(pointing == 2)
}
