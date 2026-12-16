//! Workout sessions: a routine snapshot per date, logged sets, starting weights and history.

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::Utc;
use salo_core::{add_days, RewardKind, RpgDeltaResult};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::ledger;
use crate::routes::diary::{validate_iso_date, ExerciseEntryDto};
use crate::routes::quests::today_iso;
use crate::routes::workouts::{
    fetch_active_routine_row, fetch_routine_row, load_exercises, resolve_day_plan, resolve_today,
    validate_exercise_fields, DayPlanDto, RoutineExerciseDto,
};
use crate::AppState;

const BEGIN_WRITE: &str = "BEGIN IMMEDIATE";
const QUICK_WORKOUT: &str = "Quick workout";

#[derive(Debug, Clone, Serialize)]
pub struct WorkoutSetDto {
    pub id: String,
    pub set_index: i64,
    pub weight_kg: f64,
    pub reps: i64,
    pub logged_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionExerciseDto {
    pub id: String,
    pub position: i64,
    pub name: String,
    pub target_sets: i64,
    pub target_reps: i64,
    pub weight_kg: f64,
    pub rest_sec: i64,
    pub source_routine_exercise_id: Option<String>,
    pub sets: Vec<WorkoutSetDto>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionDto {
    pub id: String,
    pub date: String,
    pub routine_id: Option<String>,
    pub routine_name: String,
    pub status: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub exercises: Vec<SessionExerciseDto>,
}

#[derive(Debug, Serialize)]
pub struct WorkoutDayResponse {
    pub plan: DayPlanDto,
    /// `scheduled`, `in_progress`, `done`, `rest` or `none`.
    pub status: String,
    pub session: Option<SessionDto>,
    pub preview: Vec<SessionExerciseDto>,
}

#[derive(Debug, Deserialize)]
pub struct SessionExerciseInput {
    pub id: String,
    pub source_routine_exercise_id: Option<String>,
    pub name: String,
    pub target_sets: i64,
    pub target_reps: i64,
    pub weight_kg: f64,
    pub rest_sec: i64,
}

#[derive(Debug, Deserialize)]
pub struct StartSessionRequest {
    pub id: Option<String>,
    pub date: String,
    pub routine_id: Option<String>,
    pub exercises: Option<Vec<SessionExerciseInput>>,
}

#[derive(Debug, Serialize)]
pub struct WeightChangeDto {
    pub routine_exercise_id: String,
    pub name: String,
    pub old_kg: f64,
    pub new_kg: f64,
}

#[derive(Debug, Serialize)]
pub struct CompleteSessionResponse {
    pub session: SessionDto,
    pub rpg: Option<RpgDeltaResult>,
    pub weight_changes: Vec<WeightChangeDto>,
}

#[derive(Debug, Deserialize)]
pub struct SaveWeightChange {
    pub routine_exercise_id: String,
    pub weight_kg: f64,
}

#[derive(Debug, Deserialize)]
pub struct SaveWeightsRequest {
    pub changes: Vec<SaveWeightChange>,
}

#[derive(Debug, Deserialize)]
pub struct AddSessionExerciseRequest {
    pub id: Option<String>,
    pub name: String,
    pub target_sets: i64,
    pub target_reps: i64,
    pub weight_kg: f64,
    pub rest_sec: i64,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSessionExerciseRequest {
    pub name: Option<String>,
    pub target_sets: Option<i64>,
    pub target_reps: Option<i64>,
    pub weight_kg: Option<f64>,
    pub rest_sec: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct LogSetRequest {
    pub id: Option<String>,
    pub weight_kg: f64,
    pub reps: i64,
}

#[derive(Debug, Serialize)]
pub struct LogSetResponse {
    pub set: WorkoutSetDto,
    pub rpg: Option<RpgDeltaResult>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSetRequest {
    pub weight_kg: Option<f64>,
    pub reps: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SessionSummaryDto {
    pub id: String,
    pub date: String,
    pub routine_name: String,
    pub status: String,
    pub set_count: i64,
    pub volume_kg: f64,
}

#[derive(Debug, Serialize)]
pub struct WorkoutHistoryResponse {
    pub sessions: Vec<SessionSummaryDto>,
    pub cardio: Vec<ExerciseEntryDto>,
}

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub from: Option<String>,
    pub to: Option<String>,
    pub today: Option<String>,
}

fn clean_id(id: Option<&str>) -> Option<String> {
    id.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn new_id(id: Option<&str>) -> String {
    clean_id(id).unwrap_or_else(|| Uuid::new_v4().to_string())
}

fn validate_set_fields(weight_kg: f64, reps: i64) -> AppResult<()> {
    if !weight_kg.is_finite() || !(0.0..=1000.0).contains(&weight_kg) {
        return Err(AppError::BadRequest(
            "weight_kg must be 0..=1000".to_string(),
        ));
    }
    if !(1..=1000).contains(&reps) {
        return Err(AppError::BadRequest("reps must be 1..=1000".to_string()));
    }
    Ok(())
}

fn set_from_row(r: &SqliteRow) -> WorkoutSetDto {
    WorkoutSetDto {
        id: r.get("id"),
        set_index: r.get("set_index"),
        weight_kg: r.get::<Option<f64>, _>("weight_kg").unwrap_or(0.0),
        reps: r.get("reps"),
        logged_at: r.get("logged_at"),
    }
}

fn exercise_from_row(r: &SqliteRow, sets: Vec<WorkoutSetDto>) -> SessionExerciseDto {
    SessionExerciseDto {
        id: r.get("id"),
        position: r.get("position"),
        name: r.get("name"),
        target_sets: r.get("target_sets"),
        target_reps: r.get("target_reps"),
        weight_kg: r.get::<Option<f64>, _>("weight_kg").unwrap_or(0.0),
        rest_sec: r.get::<Option<i64>, _>("rest_sec").unwrap_or(0),
        source_routine_exercise_id: r.get("source_routine_exercise_id"),
        sets,
    }
}

async fn fetch_session_row(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
) -> AppResult<SqliteRow> {
    sqlx::query("SELECT * FROM workout_sessions WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::NotFound("session not found".to_string()))
}

/// The session `id` names for an action on it: this user's session with that id, else the one an
/// offline start under that id joined (`workout_session_aliases`). Never used to delete: a delete
/// sent with the client's id must not remove the session another device started.
async fn fetch_session_row_or_alias(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
) -> AppResult<SqliteRow> {
    match fetch_session_row(conn, user_id, id).await {
        Err(AppError::NotFound(_)) => sqlx::query(
            "SELECT s.* FROM workout_session_aliases a
             JOIN workout_sessions s ON s.id = a.session_id
             WHERE a.user_id = ? AND a.client_session_id = ? AND s.user_id = ?",
        )
        .bind(user_id)
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::NotFound("session not found".to_string())),
        other => other,
    }
}

async fn load_session_exercises(
    conn: &mut SqliteConnection,
    session_id: &str,
) -> AppResult<Vec<SessionExerciseDto>> {
    let ex_rows = sqlx::query(
        "SELECT * FROM workout_session_exercises WHERE session_id = ? ORDER BY position",
    )
    .bind(session_id)
    .fetch_all(&mut *conn)
    .await?;
    let set_rows = sqlx::query(
        "SELECT w.*, w.session_exercise_id AS ex_id FROM workout_sets w
         JOIN workout_session_exercises e ON e.id = w.session_exercise_id
         WHERE e.session_id = ? ORDER BY w.set_index, w.logged_at",
    )
    .bind(session_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(ex_rows
        .iter()
        .map(|r| {
            let id: String = r.get("id");
            let sets = set_rows
                .iter()
                .filter(|s| s.get::<String, _>("ex_id") == id)
                .map(set_from_row)
                .collect();
            exercise_from_row(r, sets)
        })
        .collect())
}

async fn load_session(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
) -> AppResult<SessionDto> {
    let row = fetch_session_row(conn, user_id, id).await?;
    session_from_row(conn, &row).await
}

async fn session_from_row(conn: &mut SqliteConnection, row: &SqliteRow) -> AppResult<SessionDto> {
    let id: String = row.get("id");
    Ok(SessionDto {
        exercises: load_session_exercises(conn, &id).await?,
        date: row.get("date"),
        routine_id: row.get("routine_id"),
        routine_name: row.get("routine_name"),
        status: row.get("status"),
        started_at: row.get("started_at"),
        completed_at: row.get("completed_at"),
        id,
    })
}

/// The session exercise (owned by `user_id`) with its session id and date.
async fn fetch_exercise_ctx(
    conn: &mut SqliteConnection,
    user_id: &str,
    exercise_id: &str,
) -> AppResult<SqliteRow> {
    sqlx::query(
        "SELECT e.*, s.date AS session_date FROM workout_session_exercises e
         JOIN workout_sessions s ON s.id = e.session_id
         WHERE e.id = ? AND s.user_id = ?",
    )
    .bind(exercise_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| AppError::NotFound("session exercise not found".to_string()))
}

/// The session exercise `id` names for a set or an edit: this user's exercise with that id, else
/// the row an offline start merged that client id into (`workout_session_exercise_aliases`).
/// Same columns as `fetch_exercise_ctx`. Never used to delete or add: a delete sent with the
/// client's id must not remove the row another device started.
async fn fetch_exercise_ctx_or_alias(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
) -> AppResult<SqliteRow> {
    match fetch_exercise_ctx(conn, user_id, id).await {
        Err(AppError::NotFound(_)) => sqlx::query(
            "SELECT e.*, s.date AS session_date FROM workout_session_exercise_aliases a
             JOIN workout_session_exercises e ON e.id = a.session_exercise_id
             JOIN workout_sessions s ON s.id = e.session_id
             WHERE a.user_id = ? AND a.client_exercise_id = ? AND s.user_id = ?",
        )
        .bind(user_id)
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::NotFound("session exercise not found".to_string())),
        other => other,
    }
}

/// The set (owned by `user_id`) with its session date.
async fn fetch_set_ctx(
    conn: &mut SqliteConnection,
    user_id: &str,
    set_id: &str,
) -> AppResult<Option<SqliteRow>> {
    Ok(sqlx::query(
        "SELECT w.*, s.date AS session_date FROM workout_sets w
         JOIN workout_session_exercises e ON e.id = w.session_exercise_id
         JOIN workout_sessions s ON s.id = e.session_id
         WHERE w.id = ? AND s.user_id = ?",
    )
    .bind(set_id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?)
}

/// Weight to start `routine_exercise` with on `before_date`: the last logged set of the most
/// recent earlier session exercise from the same routine exercise, else the same name within
/// sessions of the same routine, else the routine's own weight.
pub async fn starting_weight(
    pool: &SqlitePool,
    user_id: &str,
    routine_exercise: &RoutineExerciseDto,
    before_date: &str,
) -> AppResult<f64> {
    let mut conn = pool.acquire().await?;
    starting_weight_conn(&mut conn, user_id, routine_exercise, before_date).await
}

async fn starting_weight_conn(
    conn: &mut SqliteConnection,
    user_id: &str,
    routine_exercise: &RoutineExerciseDto,
    before_date: &str,
) -> AppResult<f64> {
    let by_source: Option<Option<f64>> = sqlx::query_scalar(
        "SELECT w.weight_kg FROM workout_sets w
         JOIN workout_session_exercises e ON e.id = w.session_exercise_id
         JOIN workout_sessions s ON s.id = e.session_id
         WHERE s.user_id = ? AND s.date < ? AND e.source_routine_exercise_id = ?
         ORDER BY s.date DESC, w.set_index DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(before_date)
    .bind(&routine_exercise.id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(Some(w)) = by_source {
        return Ok(w);
    }
    let by_name: Option<Option<f64>> = sqlx::query_scalar(
        "SELECT w.weight_kg FROM workout_sets w
         JOIN workout_session_exercises e ON e.id = w.session_exercise_id
         JOIN workout_sessions s ON s.id = e.session_id
         WHERE s.user_id = ? AND s.date < ? AND e.name = ?
           AND s.routine_id = (SELECT routine_id FROM workout_routine_exercises WHERE id = ?)
         ORDER BY s.date DESC, w.set_index DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(before_date)
    .bind(&routine_exercise.name)
    .bind(&routine_exercise.id)
    .fetch_optional(&mut *conn)
    .await?;
    if let Some(Some(w)) = by_name {
        return Ok(w);
    }
    Ok(routine_exercise.weight_kg)
}

/// What the user trains on `date`: the session if started, else the plan with a live preview.
pub async fn load_workout_day(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
) -> AppResult<WorkoutDayResponse> {
    let plan = resolve_day_plan(pool, user_id, date).await?;
    let mut conn = pool.acquire().await?;
    let row = sqlx::query("SELECT * FROM workout_sessions WHERE user_id = ? AND date = ?")
        .bind(user_id)
        .bind(date)
        .fetch_optional(&mut *conn)
        .await?;
    if let Some(row) = row {
        let session = session_from_row(&mut conn, &row).await?;
        let status = match session.status.as_str() {
            "not_started" => "scheduled",
            other => other,
        }
        .to_string();
        return Ok(WorkoutDayResponse {
            plan,
            status,
            session: Some(session),
            preview: Vec::new(),
        });
    }
    let (status, preview) = match (plan.kind.as_str(), plan.routine_id.as_deref()) {
        ("routine", Some(rid)) => {
            let mut preview = Vec::new();
            for e in load_exercises(&mut *conn, rid).await? {
                let weight_kg = starting_weight_conn(&mut conn, user_id, &e, date).await?;
                preview.push(SessionExerciseDto {
                    id: e.id.clone(),
                    position: e.position,
                    name: e.name,
                    target_sets: e.target_sets,
                    target_reps: e.target_reps,
                    weight_kg,
                    rest_sec: e.rest_sec,
                    source_routine_exercise_id: Some(e.id),
                    sets: Vec::new(),
                });
            }
            ("scheduled", preview)
        }
        ("rest", _) => ("rest", Vec::new()),
        _ => ("none", Vec::new()),
    };
    Ok(WorkoutDayResponse {
        plan,
        status: status.to_string(),
        session: None,
        preview,
    })
}

/// `GET /api/v1/workouts/day/{date}`
pub async fn get_day(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
) -> AppResult<Json<WorkoutDayResponse>> {
    Ok(Json(
        load_workout_day(&state.pool, &user.user_id, &date).await?,
    ))
}

/// `POST /api/v1/workouts/sessions`
pub async fn start_session(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<StartSessionRequest>,
) -> AppResult<Json<SessionDto>> {
    Ok(Json(
        start_session_internal(&state.pool, &user.user_id, req).await?,
    ))
}

pub(crate) async fn start_session_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: StartSessionRequest,
) -> AppResult<SessionDto> {
    validate_iso_date(&req.date)?;
    let mut supplied_names = Vec::new();
    if let Some(list) = &req.exercises {
        let mut seen = std::collections::HashSet::new();
        for e in list {
            let id = e.id.trim();
            if id.is_empty() || !seen.insert(id.to_string()) {
                return Err(AppError::BadRequest(
                    "exercise ids must be unique and non-empty".to_string(),
                ));
            }
            supplied_names.push(validate_exercise_fields(
                &e.name,
                e.target_sets,
                e.target_reps,
                e.weight_kg,
                e.rest_sec,
            )?);
        }
    }

    let routine_id = match clean_id(req.routine_id.as_deref()) {
        // A client snapshot needs the routine only for its name, so one archived meanwhile (an
        // offline workout whose routine another device deleted) still names the session, and
        // one that does not exist leaves it a quick workout.
        Some(rid) if req.exercises.is_some() => {
            match fetch_routine_row(pool, user_id, &rid).await {
                Ok(_) => Some(rid),
                Err(AppError::NotFound(_)) => None,
                Err(e) => return Err(e),
            }
        }
        Some(rid) => {
            fetch_active_routine_row(pool, user_id, &rid).await?;
            Some(rid)
        }
        None => {
            let plan = resolve_day_plan(pool, user_id, &req.date).await?;
            if plan.kind == "routine" {
                plan.routine_id
            } else {
                None
            }
        }
    };
    let (routine_name, snapshot) = match &routine_id {
        Some(rid) => {
            let row = fetch_routine_row(pool, user_id, rid).await?;
            let snapshot = if req.exercises.is_none() {
                load_exercises(pool, rid).await?
            } else {
                Vec::new()
            };
            (row.get::<String, _>("name"), snapshot)
        }
        None => (QUICK_WORKOUT.to_string(), Vec::new()),
    };

    let id = new_id(req.id.as_deref());
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let existing: Option<String> =
        sqlx::query_scalar("SELECT id FROM workout_sessions WHERE user_id = ? AND date = ?")
            .bind(user_id)
            .bind(&req.date)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some(existing) = existing {
        // Started on another device: sets logged offline point at the client's exercise ids,
        // so those exercises join the session (merging into rows from the same routine
        // exercise), and the client's session id names it from now on.
        if let Some(list) = &req.exercises {
            append_client_exercises(&mut tx, user_id, &existing, list, &supplied_names).await?;
        }
        if let Some(client_id) = clean_id(req.id.as_deref()).filter(|cid| *cid != existing) {
            sqlx::query(
                "INSERT INTO workout_session_aliases (user_id, client_session_id, session_id)
                 VALUES (?, ?, ?)
                 ON CONFLICT(user_id, client_session_id) DO UPDATE SET session_id = excluded.session_id",
            )
            .bind(user_id)
            .bind(&client_id)
            .bind(&existing)
            .execute(&mut *tx)
            .await?;
        }
        let dto = load_session(&mut tx, user_id, &existing).await?;
        tx.commit().await?;
        return Ok(dto);
    }
    let taken: Option<String> =
        sqlx::query_scalar("SELECT user_id FROM workout_sessions WHERE id = ?")
            .bind(&id)
            .fetch_optional(&mut *tx)
            .await?;
    if taken.is_some() {
        return Err(AppError::Conflict("session id already exists".to_string()));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO workout_sessions
         (id, user_id, date, routine_id, routine_name, status, started_at, completed_at, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, 'in_progress', ?, NULL, ?, ?)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(&req.date)
    .bind(&routine_id)
    .bind(&routine_name)
    .bind(&now)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    if let Some(list) = &req.exercises {
        for (pos, (e, name)) in list.iter().zip(&supplied_names).enumerate() {
            let ex_id = e.id.trim();
            ensure_exercise_id_free(&mut tx, ex_id).await?;
            insert_exercise(
                &mut tx,
                &id,
                ex_id,
                pos as i64,
                name,
                (e.target_sets, e.target_reps, e.weight_kg, e.rest_sec),
                clean_id(e.source_routine_exercise_id.as_deref()).as_deref(),
            )
            .await?;
        }
    } else {
        for (pos, e) in snapshot.iter().enumerate() {
            let weight = starting_weight_conn(&mut tx, user_id, e, &req.date).await?;
            insert_exercise(
                &mut tx,
                &id,
                &Uuid::new_v4().to_string(),
                pos as i64,
                &e.name,
                (e.target_sets, e.target_reps, weight, e.rest_sec),
                Some(&e.id),
            )
            .await?;
        }
    }
    tx.commit().await?;
    load_session(&mut *pool.acquire().await?, user_id, &id).await
}

/// Joins a client's exercises to the session another device started, in order:
/// - one whose id is already stored, as an exercise or as this user's alias, is skipped, so a
///   replay changes nothing;
/// - one from the same routine exercise as a row of the session aliases to that row (the lowest
///   position), whose targets and weight win over the client's;
/// - any other is appended after the session's last position.
async fn append_client_exercises(
    conn: &mut SqliteConnection,
    user_id: &str,
    session_id: &str,
    list: &[SessionExerciseInput],
    names: &[String],
) -> AppResult<()> {
    let mut position: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM workout_session_exercises WHERE session_id = ?",
    )
    .bind(session_id)
    .fetch_one(&mut *conn)
    .await?;
    for (e, name) in list.iter().zip(names) {
        let ex_id = e.id.trim();
        let stored: Option<String> = sqlx::query_scalar(
            "SELECT id FROM workout_session_exercises WHERE id = ?
             UNION ALL
             SELECT client_exercise_id FROM workout_session_exercise_aliases
             WHERE user_id = ? AND client_exercise_id = ?
             LIMIT 1",
        )
        .bind(ex_id)
        .bind(user_id)
        .bind(ex_id)
        .fetch_optional(&mut *conn)
        .await?;
        if stored.is_some() {
            continue;
        }
        let source = clean_id(e.source_routine_exercise_id.as_deref());
        if let Some(source) = &source {
            let same_source: Option<String> = sqlx::query_scalar(
                "SELECT id FROM workout_session_exercises
                 WHERE session_id = ? AND source_routine_exercise_id = ?
                 ORDER BY position LIMIT 1",
            )
            .bind(session_id)
            .bind(source)
            .fetch_optional(&mut *conn)
            .await?;
            if let Some(row_id) = same_source {
                sqlx::query(
                    "INSERT INTO workout_session_exercise_aliases
                     (user_id, client_exercise_id, session_exercise_id) VALUES (?, ?, ?)
                     ON CONFLICT(user_id, client_exercise_id) DO NOTHING",
                )
                .bind(user_id)
                .bind(ex_id)
                .bind(&row_id)
                .execute(&mut *conn)
                .await?;
                continue;
            }
        }
        insert_exercise(
            conn,
            session_id,
            ex_id,
            position,
            name,
            (e.target_sets, e.target_reps, e.weight_kg, e.rest_sec),
            source.as_deref(),
        )
        .await?;
        position += 1;
    }
    Ok(())
}

async fn ensure_exercise_id_free(conn: &mut SqliteConnection, id: &str) -> AppResult<()> {
    let taken: Option<String> =
        sqlx::query_scalar("SELECT id FROM workout_session_exercises WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    if taken.is_some() {
        return Err(AppError::Conflict("exercise id already exists".to_string()));
    }
    Ok(())
}

async fn insert_exercise(
    conn: &mut SqliteConnection,
    session_id: &str,
    id: &str,
    position: i64,
    name: &str,
    (target_sets, target_reps, weight_kg, rest_sec): (i64, i64, f64, i64),
    source: Option<&str>,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO workout_session_exercises
         (id, session_id, position, name, target_sets, target_reps, weight_kg, rest_sec, source_routine_exercise_id)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id)
    .bind(session_id)
    .bind(position)
    .bind(name)
    .bind(target_sets)
    .bind(target_reps)
    .bind(weight_kg)
    .bind(rest_sec)
    .bind(source)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Set ids of a session (or one of its exercises), gathered before deleting rows.
async fn collect_set_ids(
    conn: &mut SqliteConnection,
    column: &str,
    id: &str,
) -> AppResult<Vec<String>> {
    let sql = format!(
        "SELECT w.id FROM workout_sets w
         JOIN workout_session_exercises e ON e.id = w.session_exercise_id
         WHERE {column} = ?"
    );
    Ok(sqlx::query_scalar(&sql)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?)
}

async fn reverse_sets(pool: &SqlitePool, user_id: &str, set_ids: &[String]) -> AppResult<()> {
    for sid in set_ids {
        ledger::reverse(pool, user_id, RewardKind::WorkoutSet, sid).await?;
    }
    Ok(())
}

/// `DELETE /api/v1/workouts/sessions/{id}`
pub async fn delete_session(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_session_internal(&state.pool, &user.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// Deletes the session with exactly this id; an alias never resolves here (see
/// `fetch_session_row_or_alias`).
pub(crate) async fn delete_session_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    match fetch_session_row(&mut tx, user_id, id).await {
        Ok(_) => {}
        Err(AppError::NotFound(msg)) => {
            tx.rollback().await?;
            // Still a 404, but a retry whose first attempt deleted the session and then failed
            // takes its completion reward back now (its sets' ids are gone with it).
            ledger::reverse(pool, user_id, RewardKind::SessionDone, id).await?;
            return Err(AppError::NotFound(msg));
        }
        Err(e) => return Err(e),
    }
    let set_ids = collect_set_ids(&mut tx, "e.session_id", id).await?;
    sqlx::query(
        "DELETE FROM workout_sets WHERE session_exercise_id IN
         (SELECT id FROM workout_session_exercises WHERE session_id = ?)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM workout_session_exercises WHERE session_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM workout_sessions WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    reverse_sets(pool, user_id, &set_ids).await?;
    ledger::reverse(pool, user_id, RewardKind::SessionDone, id).await?;
    Ok(())
}

/// Exercises whose last logged set differs from the routine exercise's current weight.
async fn weight_changes(
    conn: &mut SqliteConnection,
    user_id: &str,
    session: &SessionDto,
) -> AppResult<Vec<WeightChangeDto>> {
    let mut out = Vec::new();
    for e in &session.exercises {
        let (Some(source), Some(last)) = (&e.source_routine_exercise_id, e.sets.last()) else {
            continue;
        };
        // A routine exercise that is gone, or whose routine is archived, cannot be saved to.
        let current: Option<Option<f64>> = sqlx::query_scalar(
            "SELECT x.weight_kg FROM workout_routine_exercises x
             JOIN workout_routines r ON r.id = x.routine_id
             WHERE x.id = ? AND r.user_id = ? AND r.archived = 0",
        )
        .bind(source)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
        let Some(current) = current else { continue };
        let old_kg = current.unwrap_or(0.0);
        if (last.weight_kg - old_kg).abs() > 1e-6 {
            out.push(WeightChangeDto {
                routine_exercise_id: source.clone(),
                name: e.name.clone(),
                old_kg,
                new_kg: last.weight_kg,
            });
        }
    }
    Ok(out)
}

/// `POST /api/v1/workouts/sessions/{id}/done`
pub async fn complete_session(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<CompleteSessionResponse>> {
    Ok(Json(
        complete_session_internal(&state.pool, &user.user_id, &id).await?,
    ))
}

pub(crate) async fn complete_session_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<CompleteSessionResponse> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let row = fetch_session_row_or_alias(&mut tx, user_id, id).await?;
    let id: String = row.get("id");
    let id = id.as_str();
    let was_done = row.get::<String, _>("status") == "done";
    let date: String = row.get("date");
    if !was_done {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE workout_sessions SET status = 'done', completed_at = ?, updated_at = ? WHERE id = ?",
        )
        .bind(&now)
        .bind(&now)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    // Also when already done: the award is idempotent, so a reward the first completion failed
    // to grant after its commit is granted now.
    let rpg = ledger::award(pool, user_id, RewardKind::SessionDone, id, &date).await?;
    let mut conn = pool.acquire().await?;
    let session = load_session(&mut conn, user_id, id).await?;
    let weight_changes = weight_changes(&mut conn, user_id, &session).await?;
    Ok(CompleteSessionResponse {
        session,
        rpg,
        weight_changes,
    })
}

/// `POST /api/v1/workouts/sessions/{id}/reopen`
pub async fn reopen_session(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<SessionDto>> {
    Ok(Json(
        reopen_session_internal(&state.pool, &user.user_id, &id).await?,
    ))
}

pub(crate) async fn reopen_session_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<SessionDto> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let row = fetch_session_row_or_alias(&mut tx, user_id, id).await?;
    let id: String = row.get("id");
    let id = id.as_str();
    let was_done = row.get::<String, _>("status") == "done";
    if was_done {
        sqlx::query(
            "UPDATE workout_sessions SET status = 'in_progress', completed_at = NULL, updated_at = ? WHERE id = ?",
        )
        .bind(Utc::now().to_rfc3339())
        .bind(id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    if was_done {
        ledger::reverse(pool, user_id, RewardKind::SessionDone, id).await?;
    }
    load_session(&mut *pool.acquire().await?, user_id, id).await
}

/// `POST /api/v1/workouts/sessions/{id}/save-weights`
pub async fn save_weights(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<SaveWeightsRequest>,
) -> AppResult<Json<serde_json::Value>> {
    save_weights_internal(&state.pool, &user.user_id, &id, req).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub(crate) async fn save_weights_internal(
    pool: &SqlitePool,
    user_id: &str,
    session_id: &str,
    req: SaveWeightsRequest,
) -> AppResult<()> {
    for c in &req.changes {
        if !c.weight_kg.is_finite() || !(0.0..=1000.0).contains(&c.weight_kg) {
            return Err(AppError::BadRequest(
                "weight_kg must be 0..=1000".to_string(),
            ));
        }
    }
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    fetch_session_row_or_alias(&mut tx, user_id, session_id).await?;
    for c in &req.changes {
        let res = sqlx::query(
            "UPDATE workout_routine_exercises SET weight_kg = ?
             WHERE id = ? AND routine_id IN
               (SELECT id FROM workout_routines WHERE user_id = ? AND archived = 0)",
        )
        .bind(c.weight_kg)
        .bind(&c.routine_exercise_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            // Dropping the transaction rolls back every earlier update.
            return Err(AppError::NotFound("routine exercise not found".to_string()));
        }
    }
    tx.commit().await?;
    Ok(())
}

/// `POST /api/v1/workouts/sessions/{id}/exercises`
pub async fn add_exercise(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<AddSessionExerciseRequest>,
) -> AppResult<Json<SessionExerciseDto>> {
    Ok(Json(
        add_exercise_internal(&state.pool, &user.user_id, &id, req).await?,
    ))
}

/// Adds the exercise under exactly the id given (a replay finds it by that id); an exercise
/// alias never resolves here (see `fetch_exercise_ctx_or_alias`). The session id may be an alias.
pub(crate) async fn add_exercise_internal(
    pool: &SqlitePool,
    user_id: &str,
    session_id: &str,
    req: AddSessionExerciseRequest,
) -> AppResult<SessionExerciseDto> {
    let name = validate_exercise_fields(
        &req.name,
        req.target_sets,
        req.target_reps,
        req.weight_kg,
        req.rest_sec,
    )?;
    let id = new_id(req.id.as_deref());
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let session_id: String = fetch_session_row_or_alias(&mut tx, user_id, session_id)
        .await?
        .get("id");
    let session_id = session_id.as_str();
    if sqlx::query_scalar::<_, String>("SELECT id FROM workout_session_exercises WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
        .is_some()
    {
        let row = fetch_exercise_ctx(&mut tx, user_id, &id)
            .await
            .map_err(|_| AppError::Conflict("exercise id already exists".to_string()))?;
        return exercise_dto(&mut tx, &row).await;
    }
    let position: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM workout_session_exercises WHERE session_id = ?",
    )
    .bind(session_id)
    .fetch_one(&mut *tx)
    .await?;
    insert_exercise(
        &mut tx,
        session_id,
        &id,
        position,
        &name,
        (
            req.target_sets,
            req.target_reps,
            req.weight_kg,
            req.rest_sec,
        ),
        None,
    )
    .await?;
    let row = fetch_exercise_ctx(&mut tx, user_id, &id).await?;
    let dto = exercise_dto(&mut tx, &row).await?;
    tx.commit().await?;
    Ok(dto)
}

async fn exercise_dto(
    conn: &mut SqliteConnection,
    row: &SqliteRow,
) -> AppResult<SessionExerciseDto> {
    let id: String = row.get("id");
    let sets = sqlx::query(
        "SELECT * FROM workout_sets WHERE session_exercise_id = ? ORDER BY set_index, logged_at",
    )
    .bind(&id)
    .fetch_all(&mut *conn)
    .await?
    .iter()
    .map(set_from_row)
    .collect();
    Ok(exercise_from_row(row, sets))
}

/// `PUT /api/v1/workouts/session-exercises/{id}`
pub async fn update_exercise(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateSessionExerciseRequest>,
) -> AppResult<Json<SessionExerciseDto>> {
    Ok(Json(
        update_exercise_internal(&state.pool, &user.user_id, &id, req).await?,
    ))
}

pub(crate) async fn update_exercise_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: UpdateSessionExerciseRequest,
) -> AppResult<SessionExerciseDto> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let row = fetch_exercise_ctx_or_alias(&mut tx, user_id, id).await?;
    let id: String = row.get("id");
    let id = id.as_str();
    let name = validate_exercise_fields(
        req.name.as_deref().unwrap_or(&row.get::<String, _>("name")),
        req.target_sets.unwrap_or_else(|| row.get("target_sets")),
        req.target_reps.unwrap_or_else(|| row.get("target_reps")),
        req.weight_kg
            .unwrap_or_else(|| row.get::<Option<f64>, _>("weight_kg").unwrap_or(0.0)),
        req.rest_sec
            .unwrap_or_else(|| row.get::<Option<i64>, _>("rest_sec").unwrap_or(0)),
    )?;
    sqlx::query(
        "UPDATE workout_session_exercises SET name = ?, target_sets = COALESCE(?, target_sets),
         target_reps = COALESCE(?, target_reps), weight_kg = COALESCE(?, weight_kg),
         rest_sec = COALESCE(?, rest_sec) WHERE id = ?",
    )
    .bind(name)
    .bind(req.target_sets)
    .bind(req.target_reps)
    .bind(req.weight_kg)
    .bind(req.rest_sec)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let row = fetch_exercise_ctx(&mut tx, user_id, id).await?;
    let dto = exercise_dto(&mut tx, &row).await?;
    tx.commit().await?;
    Ok(dto)
}

/// `DELETE /api/v1/workouts/session-exercises/{id}`
pub async fn delete_exercise(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_exercise_internal(&state.pool, &user.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

/// Deletes the session exercise with exactly this id; an alias never resolves here (see
/// `fetch_exercise_ctx_or_alias`), so a delete sent with a client id that merged into another
/// device's row leaves that row alone.
pub(crate) async fn delete_exercise_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    fetch_exercise_ctx(&mut tx, user_id, id).await?;
    let set_ids = collect_set_ids(&mut tx, "e.id", id).await?;
    sqlx::query("DELETE FROM workout_sets WHERE session_exercise_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM workout_session_exercises WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    reverse_sets(pool, user_id, &set_ids).await
}

/// `POST /api/v1/workouts/session-exercises/{id}/sets`
pub async fn log_set(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<LogSetRequest>,
) -> AppResult<Json<LogSetResponse>> {
    Ok(Json(
        log_set_internal(&state.pool, &user.user_id, &id, req).await?,
    ))
}

pub(crate) async fn log_set_internal(
    pool: &SqlitePool,
    user_id: &str,
    exercise_id: &str,
    req: LogSetRequest,
) -> AppResult<LogSetResponse> {
    validate_set_fields(req.weight_kg, req.reps)?;
    let id = new_id(req.id.as_deref());
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let ctx = fetch_exercise_ctx_or_alias(&mut tx, user_id, exercise_id).await?;
    let exercise_id: String = ctx.get("id");
    let exercise_id = exercise_id.as_str();
    let date: String = ctx.get("session_date");
    if sqlx::query_scalar::<_, String>("SELECT id FROM workout_sets WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
        .is_some()
    {
        let row = fetch_set_ctx(&mut tx, user_id, &id)
            .await?
            .ok_or_else(|| AppError::Conflict("set id already exists".to_string()))?;
        tx.rollback().await?;
        // A replay grants the set's reward again (idempotent), in case the first attempt
        // committed the set but failed before granting it.
        let date: String = row.get("session_date");
        let rpg = ledger::award(pool, user_id, RewardKind::WorkoutSet, &id, &date).await?;
        return Ok(LogSetResponse {
            set: set_from_row(&row),
            rpg,
        });
    }
    let set_index: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(set_index) + 1, 0) FROM workout_sets WHERE session_exercise_id = ?",
    )
    .bind(exercise_id)
    .fetch_one(&mut *tx)
    .await?;
    let logged_at = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO workout_sets (id, session_exercise_id, set_index, weight_kg, reps, logged_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(exercise_id)
    .bind(set_index)
    .bind(req.weight_kg)
    .bind(req.reps)
    .bind(&logged_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let rpg = ledger::award(pool, user_id, RewardKind::WorkoutSet, &id, &date).await?;
    Ok(LogSetResponse {
        set: WorkoutSetDto {
            id,
            set_index,
            weight_kg: req.weight_kg,
            reps: req.reps,
            logged_at,
        },
        rpg,
    })
}

/// `PUT /api/v1/workouts/sets/{id}`
pub async fn update_set(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateSetRequest>,
) -> AppResult<Json<WorkoutSetDto>> {
    Ok(Json(
        update_set_internal(&state.pool, &user.user_id, &id, req).await?,
    ))
}

pub(crate) async fn update_set_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: UpdateSetRequest,
) -> AppResult<WorkoutSetDto> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let row = fetch_set_ctx(&mut tx, user_id, id)
        .await?
        .ok_or_else(|| AppError::NotFound("set not found".to_string()))?;
    let weight = req
        .weight_kg
        .unwrap_or_else(|| row.get::<Option<f64>, _>("weight_kg").unwrap_or(0.0));
    let reps = req.reps.unwrap_or_else(|| row.get("reps"));
    validate_set_fields(weight, reps)?;
    sqlx::query("UPDATE workout_sets SET weight_kg = ?, reps = ? WHERE id = ?")
        .bind(weight)
        .bind(reps)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let row = fetch_set_ctx(&mut tx, user_id, id)
        .await?
        .ok_or_else(|| AppError::NotFound("set not found".to_string()))?;
    tx.commit().await?;
    Ok(set_from_row(&row))
}

/// `DELETE /api/v1/workouts/sets/{id}`
pub async fn delete_set(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_set_internal(&state.pool, &user.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub(crate) async fn delete_set_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    if fetch_set_ctx(&mut tx, user_id, id).await?.is_none() {
        tx.rollback().await?;
        // Still a 404, but a retry whose first attempt deleted the set and then failed takes
        // its reward back now.
        ledger::reverse(pool, user_id, RewardKind::WorkoutSet, id).await?;
        return Err(AppError::NotFound("set not found".to_string()));
    }
    sqlx::query("DELETE FROM workout_sets WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    ledger::reverse(pool, user_id, RewardKind::WorkoutSet, id).await?;
    Ok(())
}

/// `GET /api/v1/workouts/history?from=&to=&today=`
pub async fn get_history(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<HistoryQuery>,
) -> AppResult<Json<WorkoutHistoryResponse>> {
    Ok(Json(history_internal(&state.pool, &user.user_id, q).await?))
}

pub(crate) async fn history_internal(
    pool: &SqlitePool,
    user_id: &str,
    q: HistoryQuery,
) -> AppResult<WorkoutHistoryResponse> {
    let today = match q.today.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(t) => resolve_today(Some(t))?,
        None => today_iso(),
    };
    let to = match q.to.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(t) => {
            validate_iso_date(t)?;
            t.to_string()
        }
        None => today.clone(),
    };
    // Without `from`: the 90 days ending at `to`.
    let from = match q.from.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(f) => {
            validate_iso_date(f)?;
            f.to_string()
        }
        None => add_days(&to, -89)
            .ok_or_else(|| AppError::BadRequest(format!("invalid date '{to}'")))?,
    };

    let sessions = sqlx::query(
        "SELECT s.id, s.date, s.routine_name, s.status,
                COUNT(w.id) AS set_count,
                COALESCE(SUM(w.weight_kg * w.reps), 0.0) AS volume_kg
         FROM workout_sessions s
         LEFT JOIN workout_session_exercises e ON e.session_id = s.id
         LEFT JOIN workout_sets w ON w.session_exercise_id = e.id
         WHERE s.user_id = ? AND s.date >= ? AND s.date <= ?
         GROUP BY s.id ORDER BY s.date DESC, s.created_at DESC",
    )
    .bind(user_id)
    .bind(&from)
    .bind(&to)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|r| SessionSummaryDto {
        id: r.get("id"),
        date: r.get("date"),
        routine_name: r.get("routine_name"),
        status: r.get("status"),
        set_count: r.get("set_count"),
        volume_kg: r.get("volume_kg"),
    })
    .collect();

    let cardio = sqlx::query(
        "SELECT id, client_uuid, logged_date, activity_name, met_value, duration_min, calories_burned
         FROM exercise_entries
         WHERE user_id = ? AND logged_date >= ? AND logged_date <= ? AND deleted_at IS NULL
         ORDER BY logged_date DESC, created_at DESC",
    )
    .bind(user_id)
    .bind(&from)
    .bind(&to)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|r| ExerciseEntryDto {
        id: r.get("id"),
        client_uuid: r.get("client_uuid"),
        logged_date: r.get("logged_date"),
        activity_name: r.get("activity_name"),
        met_value: r.get("met_value"),
        duration_min: r.get("duration_min"),
        calories_burned: r.get("calories_burned"),
    })
    .collect();
    Ok(WorkoutHistoryResponse { sessions, cardio })
}
