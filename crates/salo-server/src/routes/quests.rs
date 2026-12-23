//! Tags, Habits, To-Dos & Dailies, and one-page Zooming Calendar endpoints.

use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{NaiveDate, Utc};
use salo_core::{
    is_due_with_history, Dated, HabitPolarity, PixelShopItem, RecurrenceRule, ResetFrequency,
    RewardKind, RpgDeltaResult, TaskKind, PIXEL_SHOP_CATALOG,
};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection, SqliteExecutor, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::ledger;
use crate::routes::consistency::{load_day_facts, workout_status_for_day};
use crate::routes::diary::validate_iso_date;
use crate::routes::hero::{
    deserialize_double_option, load_rpg_profile, validate_hex_color, HeroProfileDto,
};
use crate::routes::notifications::{
    compute_upcoming_reminders, load_notification_settings, UpcomingReminderDto,
};
use crate::routes::quest_streaks::{daily_streak, habit_progress, DayLog};
use crate::routes::sessions::{load_workout_day, WorkoutDayResponse};
use crate::routes::workouts::{resolve_today, TodayQuery};
use crate::AppState;

/// Takes SQLite's write lock up front for transactions that read before they write.
const BEGIN_WRITE: &str = "BEGIN IMMEDIATE";

const DEFAULT_TAGS: &[(&str, &str)] = &[
    ("urgent", "#f43f5e"),
    ("important", "#f59e0b"),
    ("health", "#22c55e"),
    ("work", "#38bdf8"),
    ("home", "#a78bfa"),
];

#[derive(Debug, Clone, Serialize)]
pub struct TagDto {
    pub id: String,
    pub name: String,
    pub color_hex: String,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateTagRequest {
    pub id: Option<String>,
    pub name: String,
    pub color_hex: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HabitDto {
    pub id: String,
    pub title: String,
    pub notes: Option<String>,
    pub polarity: String,
    pub positive_count: i64,
    pub negative_count: i64,
    /// Consecutive successful reset periods up to the requested date (computed from the logs).
    pub streak: i64,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
    /// `daily`, `weekly` or `monthly`.
    pub reset_frequency: String,
    pub streak_protection: bool,
    pub tags: Vec<TagDto>,
    /// `+` and `−` logs in the reset period containing the requested date.
    pub period_up: i64,
    pub period_down: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateHabitRequest {
    pub id: Option<String>,
    pub title: String,
    pub notes: Option<String>,
    pub polarity: Option<String>,
    pub reset_frequency: Option<String>,
    pub streak_protection: Option<bool>,
    pub tag_ids: Option<Vec<String>>,
    /// The client's local date; the habit's first period starts here (default: server date).
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateHabitRequest {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub notes: Option<Option<String>>,
    pub polarity: Option<String>,
    pub archived: Option<bool>,
    pub reset_frequency: Option<String>,
    pub streak_protection: Option<bool>,
    /// Replaces the habit's tags; omitted leaves them unchanged.
    pub tag_ids: Option<Vec<String>>,
    /// The client's local date, used only for the response's period and streak.
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ScoreHabitRequest {
    pub direction: String,
    pub date: Option<String>,
    pub client_log_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ScoreHabitResponse {
    pub habit: HabitDto,
    pub rpg: RpgDeltaResult,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskDto {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub notes: Option<String>,
    pub due_date: Option<String>,
    pub recurrence: Option<RecurrenceRule>,
    pub completed: bool,
    pub completed_on_date: bool,
    pub due_on_date: bool,
    pub completed_at: Option<String>,
    pub archived: bool,
    pub tags: Vec<TagDto>,
    pub created_at: String,
    pub updated_at: String,
    /// `normal` or `urgent`.
    pub priority: String,
    pub streak_protection: bool,
    /// A daily's streak over its scheduled days up to the requested date; 0 for to-dos.
    pub streak: i64,
    /// A daily's rules by the date each took effect (empty for to-dos). The never-due rule
    /// `{"type":"weekdays","days":[]}` marks an archived daily from the archive date, or the next
    /// day when it was completed on the archive date; days before it keep the rule they had.
    pub recurrence_history: Vec<Dated<RecurrenceRule>>,
}

#[derive(Debug, Deserialize)]
pub struct ListTasksQuery {
    pub kind: Option<String>,
    pub tag_id: Option<String>,
    pub include_completed: Option<bool>,
    pub include_archived: Option<bool>,
    pub date: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTaskRequest {
    pub id: Option<String>,
    pub kind: String,
    pub title: String,
    pub notes: Option<String>,
    pub due_date: Option<String>,
    pub recurrence: Option<RecurrenceRule>,
    pub tag_ids: Option<Vec<String>>,
    pub priority: Option<String>,
    pub streak_protection: Option<bool>,
    /// The client's local date; a daily's schedule starts here (default: server date).
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateTaskRequest {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub notes: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub due_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub recurrence: Option<Option<RecurrenceRule>>,
    pub archived: Option<bool>,
    pub tag_ids: Option<Vec<String>>,
    pub priority: Option<String>,
    pub streak_protection: Option<bool>,
    /// The client's local date; a recurrence change takes effect here (default: server date).
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ToggleTaskRequest {
    pub date: Option<String>,
    pub completed: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct ToggleTaskResponse {
    pub task: TaskDto,
    pub rpg: Option<RpgDeltaResult>,
}

#[derive(Debug, Serialize)]
pub struct CalendarDaySummaryDto {
    pub date: String,
    pub todo_due_count: i64,
    pub todo_completed_count: i64,
    pub daily_due_count: i64,
    pub daily_completed_count: i64,
    pub urgent_or_important_count: i64,
    pub tag_colors: Vec<String>,
    pub urgent_count: i64,
    /// `scheduled|in_progress|done|rest|missed`, or null when nothing is planned or logged.
    pub workout_status: Option<String>,
    pub level: Option<u8>,
    /// The day has a journal entry.
    pub has_journal: bool,
    /// Live water logged that day, in millilitres.
    pub water_ml: i64,
    /// Live food entries logged that day.
    pub food_entries: i64,
}

#[derive(Debug, Serialize)]
pub struct CalendarMonthResponse {
    pub year: i32,
    pub month: u32,
    pub days: Vec<CalendarDaySummaryDto>,
    pub undated_todos: Vec<TaskDto>,
}

#[derive(Debug, Serialize)]
pub struct CalendarDayResponse {
    pub date: String,
    pub todos_due: Vec<TaskDto>,
    pub dailies_due: Vec<TaskDto>,
    pub undated_todos: Vec<TaskDto>,
    pub habit_logs_count: i64,
    pub workout: WorkoutDayResponse,
    /// Same value the month view shows for this date.
    pub workout_status: Option<String>,
    /// Live water logged that day, in millilitres.
    pub water_ml: i64,
}

pub(crate) fn today_iso() -> String {
    Utc::now().date_naive().format("%Y-%m-%d").to_string()
}

fn validate_title(raw: &str, field: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(AppError::BadRequest(format!(
            "{field} must be 1..=200 characters"
        )));
    }
    Ok(trimmed.to_string())
}

fn validate_recurrence(rule: &RecurrenceRule) -> AppResult<()> {
    match rule {
        RecurrenceRule::Daily => Ok(()),
        RecurrenceRule::Weekdays { days } => {
            if days.is_empty() || days.iter().any(|d| *d > 6) {
                return Err(AppError::BadRequest(
                    "weekdays must be non-empty values in 0..=6".to_string(),
                ));
            }
            Ok(())
        }
        RecurrenceRule::Weekly { weekday } => {
            if *weekday > 6 {
                return Err(AppError::BadRequest(
                    "weekly weekday must be in 0..=6".to_string(),
                ));
            }
            Ok(())
        }
        RecurrenceRule::Monthly { day_of_month } => {
            if !(1..=31).contains(day_of_month) {
                return Err(AppError::BadRequest(
                    "monthly day_of_month must be in 1..=31".to_string(),
                ));
            }
            Ok(())
        }
        RecurrenceRule::IntervalDays {
            every_n,
            anchor_date,
        } => {
            if !(1..=365).contains(every_n) {
                return Err(AppError::BadRequest(
                    "interval every_n must be in 1..=365".to_string(),
                ));
            }
            if salo_core::days_between(anchor_date, anchor_date).is_none() {
                return Err(AppError::BadRequest(
                    "interval anchor_date must be YYYY-MM-DD".to_string(),
                ));
            }
            Ok(())
        }
    }
}

fn parse_reset_frequency(raw: &str) -> AppResult<ResetFrequency> {
    match raw.trim() {
        "daily" => Ok(ResetFrequency::Daily),
        "weekly" => Ok(ResetFrequency::Weekly),
        "monthly" => Ok(ResetFrequency::Monthly),
        other => Err(AppError::BadRequest(format!(
            "invalid reset_frequency '{other}'; expected daily, weekly or monthly"
        ))),
    }
}

fn reset_frequency_str(freq: ResetFrequency) -> &'static str {
    match freq {
        ResetFrequency::Daily => "daily",
        ResetFrequency::Weekly => "weekly",
        ResetFrequency::Monthly => "monthly",
    }
}

fn parse_priority(raw: &str) -> AppResult<&'static str> {
    match raw.trim() {
        "normal" => Ok("normal"),
        "urgent" => Ok("urgent"),
        other => Err(AppError::BadRequest(format!(
            "invalid priority '{other}'; expected normal or urgent"
        ))),
    }
}

/// Whether a daily is due on `date` under the rule in effect that day (none before its first rule).
pub fn daily_due(history: &[Dated<RecurrenceRule>], date: &str) -> bool {
    is_due_with_history(history, date)
}

pub(crate) fn dated_rule(row: &SqliteRow) -> Option<Dated<RecurrenceRule>> {
    let raw: String = row.get("recurrence_json");
    Some(Dated {
        effective_from: row.get("effective_from"),
        value: serde_json::from_str(&raw).ok()?,
    })
}

/// A daily's recurrence rules, oldest first. Empty for a to-do or a daily without a rule.
pub async fn load_recurrence_history(
    pool: impl SqliteExecutor<'_>,
    task_id: &str,
) -> AppResult<Vec<Dated<RecurrenceRule>>> {
    let rows = sqlx::query(
        "SELECT effective_from, recurrence_json FROM task_recurrence_history
         WHERE task_id = ? ORDER BY effective_from",
    )
    .bind(task_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().filter_map(dated_rule).collect())
}

/// Internal rule for an archived daily: weekdays with no days is never due. Clients cannot send
/// it (`validate_recurrence` rejects empty `days`), so only the server writes it.
pub(crate) const NEVER_DUE_RULE: &str = r#"{"type":"weekdays","days":[]}"#;

/// Makes `rule_json` a daily's rule from `effective_from` on. Rows dated later are dropped first,
/// so a change made today is not overridden by a row written earlier with a later client date.
async fn record_recurrence(
    conn: &mut SqliteConnection,
    task_id: &str,
    effective_from: &str,
    rule_json: &str,
) -> AppResult<()> {
    sqlx::query("DELETE FROM task_recurrence_history WHERE task_id = ? AND effective_from > ?")
        .bind(task_id)
        .bind(effective_from)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO task_recurrence_history (task_id, effective_from, recurrence_json)
         VALUES (?, ?, ?)
         ON CONFLICT(task_id, effective_from) DO UPDATE SET recurrence_json = excluded.recurrence_json",
    )
    .bind(task_id)
    .bind(effective_from)
    .bind(rule_json)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

pub async fn ensure_default_tags(pool: &SqlitePool, user_id: &str) -> AppResult<()> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_tags WHERE user_id = ?")
        .bind(user_id)
        .fetch_one(pool)
        .await?;
    if count == 0 {
        let now = Utc::now().to_rfc3339();
        for (name, color) in DEFAULT_TAGS {
            sqlx::query(
                r#"
                INSERT OR IGNORE INTO user_tags (id, user_id, name, color_hex, created_at)
                VALUES (?, ?, ?, ?, ?)
                "#,
            )
            .bind(Uuid::new_v4().to_string())
            .bind(user_id)
            .bind(*name)
            .bind(*color)
            .bind(&now)
            .execute(pool)
            .await?;
        }
    }
    Ok(())
}

/// `GET /api/v1/tags`
pub async fn list_tags(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<TagDto>>> {
    ensure_default_tags(&state.pool, &user.user_id).await?;
    let rows = sqlx::query(
        "SELECT id, name, color_hex, created_at FROM user_tags WHERE user_id = ? ORDER BY name ASC",
    )
    .bind(&user.user_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(
        rows.into_iter()
            .map(|r| TagDto {
                id: r.get("id"),
                name: r.get("name"),
                color_hex: r.get("color_hex"),
                created_at: r.get("created_at"),
            })
            .collect(),
    ))
}

/// `POST /api/v1/tags`
pub async fn create_tag(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateTagRequest>,
) -> AppResult<Json<TagDto>> {
    let (dto, _) = create_tag_internal(&state.pool, &user.user_id, req, false).await?;
    Ok(Json(dto))
}

pub(crate) async fn create_tag_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: CreateTagRequest,
    allow_existing_name: bool,
) -> AppResult<(TagDto, bool)> {
    ensure_default_tags(pool, user_id).await?;
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 32 {
        return Err(AppError::BadRequest(
            "tag name must be 1..=32 characters".to_string(),
        ));
    }
    let color_hex = match req.color_hex {
        Some(c) => validate_hex_color(&c)?,
        None => "#38bdf8".to_string(),
    };
    let id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    if let Some(existing) =
        sqlx::query("SELECT id, user_id, name, color_hex, created_at FROM user_tags WHERE id = ?")
            .bind(&id)
            .fetch_optional(pool)
            .await?
    {
        let owner: String = existing.get("user_id");
        if owner != user_id {
            return Err(AppError::Conflict("tag id already exists".to_string()));
        }
        return Ok((
            TagDto {
                id: existing.get("id"),
                name: existing.get("name"),
                color_hex: existing.get("color_hex"),
                created_at: existing.get("created_at"),
            },
            true,
        ));
    }

    let now = Utc::now().to_rfc3339();
    let res = sqlx::query(
        r#"
        INSERT INTO user_tags (id, user_id, name, color_hex, created_at)
        VALUES (?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(user_id)
    .bind(name)
    .bind(&color_hex)
    .bind(&now)
    .execute(pool)
    .await;

    match res {
        Ok(_) => Ok((
            TagDto {
                id,
                name: name.to_string(),
                color_hex,
                created_at: now,
            },
            false,
        )),
        Err(sqlx::Error::Database(db_err)) if db_err.is_unique_violation() => {
            if allow_existing_name {
                if let Some(existing) = sqlx::query(
                    "SELECT id, name, color_hex, created_at FROM user_tags WHERE user_id = ? AND name = ?",
                )
                .bind(user_id)
                .bind(name)
                .fetch_optional(pool)
                .await?
                {
                    return Ok((
                        TagDto {
                            id: existing.get("id"),
                            name: existing.get("name"),
                            color_hex: existing.get("color_hex"),
                            created_at: existing.get("created_at"),
                        },
                        true,
                    ));
                }
            }
            Err(AppError::Conflict(format!("tag '{name}' already exists")))
        }
        Err(e) => Err(AppError::Sqlx(e)),
    }
}

/// `DELETE /api/v1/tags/{id}`
pub async fn delete_tag(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_tag_internal(&state.pool, &user.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

pub(crate) async fn delete_tag_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM user_tags WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("tag not found".to_string()));
    }
    Ok(())
}

fn tag_from_row(row: &SqliteRow) -> TagDto {
    TagDto {
        id: row.get("id"),
        name: row.get("name"),
        color_hex: row.get("color_hex"),
        created_at: row.get("created_at"),
    }
}

/// Tags and per-day log counts that turn habit rows into DTOs.
#[derive(Default)]
struct HabitLookups {
    tags: HashMap<String, Vec<TagDto>>,
    logs: HashMap<String, Vec<DayLog>>,
}

/// Loads the lookups for every habit of `user_id`, or only for `habit_id`.
async fn load_habit_lookups(
    pool: &SqlitePool,
    user_id: &str,
    habit_id: Option<&str>,
) -> AppResult<HabitLookups> {
    let tag_rows = sqlx::query(
        r#"
        SELECT ht.habit_id, ut.id, ut.name, ut.color_hex, ut.created_at
        FROM habit_tags ht
        JOIN user_tags ut ON ut.id = ht.tag_id
        WHERE ut.user_id = ? AND (? IS NULL OR ht.habit_id = ?)
        ORDER BY ut.name ASC
        "#,
    )
    .bind(user_id)
    .bind(habit_id)
    .bind(habit_id)
    .fetch_all(pool)
    .await?;
    let log_rows = sqlx::query(
        r#"
        SELECT habit_id, logged_date,
               SUM(direction = 'up') AS ups, SUM(direction = 'down') AS downs
        FROM habit_logs
        WHERE user_id = ? AND (? IS NULL OR habit_id = ?)
        GROUP BY habit_id, logged_date
        "#,
    )
    .bind(user_id)
    .bind(habit_id)
    .bind(habit_id)
    .fetch_all(pool)
    .await?;

    let mut lookups = HabitLookups::default();
    for r in tag_rows {
        lookups
            .tags
            .entry(r.get("habit_id"))
            .or_default()
            .push(tag_from_row(&r));
    }
    for r in log_rows {
        let count = |col: &str| u32::try_from(r.get::<i64, _>(col)).unwrap_or(0);
        let day_log = (r.get("logged_date"), count("ups"), count("downs"));
        lookups
            .logs
            .entry(r.get("habit_id"))
            .or_default()
            .push(day_log);
    }
    Ok(lookups)
}

/// Builds a habit DTO whose streak and period counts are as of `date`.
fn build_habit_dto(row: &SqliteRow, lookups: &HabitLookups, date: &str) -> HabitDto {
    let id: String = row.get("id");
    let polarity: String = row.get("polarity");
    let freq_raw: String = row.get("reset_frequency");
    let freq = parse_reset_frequency(&freq_raw).unwrap_or(ResetFrequency::Daily);
    let streak_protection = row.get::<i64, _>("streak_protection") != 0;
    let created_at: String = row.get("created_at");
    // Habits from before `start_date` existed start on their UTC creation date.
    let start_date: Option<String> = row.get("start_date");
    let start_date =
        start_date.unwrap_or_else(|| created_at.get(..10).unwrap_or_default().to_string());
    let progress = habit_progress(
        HabitPolarity::parse(&polarity).unwrap_or(HabitPolarity::Both),
        freq,
        streak_protection,
        &start_date,
        lookups.logs.get(&id).map(Vec::as_slice).unwrap_or_default(),
        date,
    );
    HabitDto {
        title: row.get("title"),
        notes: row.get("notes"),
        polarity,
        positive_count: row.get("positive_count"),
        negative_count: row.get("negative_count"),
        streak: i64::from(progress.streak),
        archived: row.get::<i64, _>("archived") != 0,
        created_at,
        updated_at: row.get("updated_at"),
        reset_frequency: reset_frequency_str(freq).to_string(),
        streak_protection,
        tags: lookups.tags.get(&id).cloned().unwrap_or_default(),
        period_up: i64::from(progress.period_up),
        period_down: i64::from(progress.period_down),
        id,
    }
}

async fn load_habit_dto(
    pool: &SqlitePool,
    user_id: &str,
    habit_id: &str,
    date: &str,
) -> AppResult<HabitDto> {
    let row = sqlx::query("SELECT * FROM habits WHERE id = ? AND user_id = ?")
        .bind(habit_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("habit not found".to_string()))?;
    let lookups = load_habit_lookups(pool, user_id, Some(habit_id)).await?;
    Ok(build_habit_dto(&row, &lookups, date))
}

/// Replaces a habit's tags. Ids that are not the user's tags are skipped, as for task tags,
/// so an offline change still lands when one of its tags was deleted on another device.
async fn replace_habit_tags(
    conn: &mut SqliteConnection,
    user_id: &str,
    habit_id: &str,
    tag_ids: &[String],
) -> AppResult<()> {
    let user_tags: HashSet<String> =
        sqlx::query_scalar("SELECT id FROM user_tags WHERE user_id = ?")
            .bind(user_id)
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .collect();
    sqlx::query("DELETE FROM habit_tags WHERE habit_id = ?")
        .bind(habit_id)
        .execute(&mut *conn)
        .await?;
    for tag_id in tag_ids.iter().filter(|t| user_tags.contains(*t)) {
        sqlx::query("INSERT OR IGNORE INTO habit_tags (habit_id, tag_id) VALUES (?, ?)")
            .bind(habit_id)
            .bind(tag_id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct ListHabitsQuery {
    pub include_archived: Option<bool>,
    /// The day whose reset period, streak and counts are reported (default: server date).
    pub date: Option<String>,
}

/// `GET /api/v1/habits`
pub async fn list_habits(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListHabitsQuery>,
) -> AppResult<Json<Vec<HabitDto>>> {
    let date = resolve_today(query.date.as_deref())?;
    let include_archived = query.include_archived.unwrap_or(false);
    let rows = if include_archived {
        sqlx::query("SELECT * FROM habits WHERE user_id = ? ORDER BY created_at DESC")
            .bind(&user.user_id)
            .fetch_all(&state.pool)
            .await?
    } else {
        sqlx::query(
            "SELECT * FROM habits WHERE user_id = ? AND archived = 0 ORDER BY created_at DESC",
        )
        .bind(&user.user_id)
        .fetch_all(&state.pool)
        .await?
    };
    let lookups = load_habit_lookups(&state.pool, &user.user_id, None).await?;
    Ok(Json(
        rows.iter()
            .map(|r| build_habit_dto(r, &lookups, &date))
            .collect(),
    ))
}

/// `POST /api/v1/habits`
pub async fn create_habit(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateHabitRequest>,
) -> AppResult<Json<HabitDto>> {
    let (dto, _) = create_habit_internal(&state.pool, &user.user_id, req).await?;
    Ok(Json(dto))
}

pub(crate) async fn create_habit_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: CreateHabitRequest,
) -> AppResult<(HabitDto, bool)> {
    let title = validate_title(&req.title, "habit title")?;
    let polarity = match req.polarity.as_deref() {
        Some(raw) => HabitPolarity::parse(raw)
            .ok_or_else(|| AppError::BadRequest(format!("invalid polarity '{raw}'")))?,
        None => HabitPolarity::Both,
    };
    let reset_frequency = match req.reset_frequency.as_deref() {
        Some(raw) => parse_reset_frequency(raw)?,
        None => ResetFrequency::Daily,
    };
    let streak_protection = req.streak_protection.unwrap_or(false);
    let notes = req
        .notes
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let today = resolve_today(req.today.as_deref())?;

    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    if let Some(owner) = sqlx::query_scalar::<_, String>("SELECT user_id FROM habits WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
    {
        drop(tx);
        if owner != user_id {
            return Err(AppError::Conflict("habit id already exists".to_string()));
        }
        return Ok((load_habit_dto(pool, user_id, &id, &today).await?, true));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT INTO habits (id, user_id, title, notes, polarity, reset_frequency, streak_protection, start_date, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(user_id)
    .bind(&title)
    .bind(&notes)
    .bind(polarity.as_str())
    .bind(reset_frequency_str(reset_frequency))
    .bind(i64::from(streak_protection))
    .bind(&today)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;
    if let Some(tag_ids) = &req.tag_ids {
        replace_habit_tags(&mut tx, user_id, &id, tag_ids).await?;
    }
    tx.commit().await?;

    Ok((load_habit_dto(pool, user_id, &id, &today).await?, false))
}

/// `PUT /api/v1/habits/{id}`
pub async fn update_habit(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateHabitRequest>,
) -> AppResult<Json<HabitDto>> {
    Ok(Json(
        update_habit_internal(&state.pool, &user.user_id, &id, req).await?,
    ))
}

pub(crate) async fn update_habit_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: UpdateHabitRequest,
) -> AppResult<HabitDto> {
    let today = resolve_today(req.today.as_deref())?;
    let reset_frequency = req
        .reset_frequency
        .as_deref()
        .map(parse_reset_frequency)
        .transpose()?;
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let existing = sqlx::query("SELECT * FROM habits WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("habit not found".to_string()))?;

    let title = match req.title {
        Some(t) => validate_title(&t, "habit title")?,
        None => existing.get("title"),
    };
    let notes: Option<String> = match req.notes {
        Some(n) => n.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        None => existing.get("notes"),
    };
    let polarity = match req.polarity {
        Some(raw) => HabitPolarity::parse(&raw)
            .ok_or_else(|| AppError::BadRequest(format!("invalid polarity '{raw}'")))?
            .as_str()
            .to_string(),
        None => existing.get("polarity"),
    };
    let archived = match req.archived {
        Some(a) => {
            if a {
                1_i64
            } else {
                0_i64
            }
        }
        None => existing.get("archived"),
    };
    let reset_frequency = match reset_frequency {
        Some(freq) => reset_frequency_str(freq).to_string(),
        None => existing.get("reset_frequency"),
    };
    let streak_protection = match req.streak_protection {
        Some(on) => i64::from(on),
        None => existing.get("streak_protection"),
    };
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE habits
        SET title = ?, notes = ?, polarity = ?, archived = ?, reset_frequency = ?,
            streak_protection = ?, updated_at = ?
        WHERE id = ? AND user_id = ?
        "#,
    )
    .bind(&title)
    .bind(&notes)
    .bind(&polarity)
    .bind(archived)
    .bind(&reset_frequency)
    .bind(streak_protection)
    .bind(&now)
    .bind(id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    if let Some(tag_ids) = &req.tag_ids {
        replace_habit_tags(&mut tx, user_id, id, tag_ids).await?;
    }
    tx.commit().await?;

    load_habit_dto(pool, user_id, id, &today).await
}

/// `DELETE /api/v1/habits/{id}`
pub async fn delete_habit(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_habit_internal(&state.pool, &user.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

pub(crate) async fn delete_habit_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM habits WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("habit not found".to_string()));
    }
    Ok(())
}

/// `POST /api/v1/habits/{id}/score`
pub async fn score_habit(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<ScoreHabitRequest>,
) -> AppResult<Json<ScoreHabitResponse>> {
    let (res, _) = score_habit_internal(&state.pool, &user.user_id, &id, req).await?;
    Ok(Json(res))
}

pub(crate) async fn score_habit_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: ScoreHabitRequest,
) -> AppResult<(ScoreHabitResponse, bool)> {
    let polarity: String =
        sqlx::query_scalar("SELECT polarity FROM habits WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound("habit not found".to_string()))?;

    let log_id = req
        .client_log_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let logged_before: Option<String> =
        sqlx::query_scalar("SELECT logged_date FROM habit_logs WHERE id = ? AND user_id = ?")
            .bind(&log_id)
            .bind(user_id)
            .fetch_optional(pool)
            .await?;
    if let Some(logged_date) = logged_before {
        return Ok((
            ScoreHabitResponse {
                habit: load_habit_dto(pool, user_id, id, &logged_date).await?,
                rpg: ledger::zero_delta(pool, user_id).await?,
            },
            true,
        ));
    }

    let direction = req.direction.trim();
    if direction != "up" && direction != "down" {
        return Err(AppError::BadRequest(
            "direction must be 'up' or 'down'".to_string(),
        ));
    }

    if polarity == "positive" && direction == "down" {
        return Err(AppError::BadRequest(
            "this habit only allows '+' scoring".to_string(),
        ));
    }
    if polarity == "negative" && direction == "up" {
        return Err(AppError::BadRequest(
            "this habit only allows '-' scoring".to_string(),
        ));
    }

    let logged_date = match req.date {
        Some(d) => {
            validate_iso_date(&d)?;
            d
        }
        None => today_iso(),
    };

    let kind = if direction == "up" {
        RewardKind::HabitUp
    } else {
        RewardKind::HabitDown
    };
    let rpg = match ledger::award(pool, user_id, kind, &log_id, &logged_date).await? {
        Some(delta) => delta,
        None => ledger::zero_delta(pool, user_id).await?,
    };

    let now = Utc::now().to_rfc3339();
    if direction == "up" {
        sqlx::query(
            "UPDATE habits SET positive_count = positive_count + 1, streak = streak + 1, updated_at = ? WHERE id = ?",
        )
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?;
    } else {
        sqlx::query(
            "UPDATE habits SET negative_count = negative_count + 1, streak = 0, updated_at = ? WHERE id = ?",
        )
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?;
    }

    sqlx::query(
        r#"
        INSERT INTO habit_logs (id, user_id, habit_id, direction, logged_date, xp_delta, hp_delta, coins_delta, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&log_id)
    .bind(user_id)
    .bind(id)
    .bind(direction)
    .bind(&logged_date)
    .bind(rpg.xp_delta)
    .bind(rpg.hp_delta)
    .bind(rpg.coins_delta)
    .bind(&now)
    .execute(pool)
    .await?;

    Ok((
        ScoreHabitResponse {
            habit: load_habit_dto(pool, user_id, id, &logged_date).await?,
            rpg,
        },
        false,
    ))
}

async fn sync_task_tags(
    conn: &mut SqliteConnection,
    user_id: &str,
    task_id: &str,
    tag_ids: &[String],
) -> AppResult<()> {
    sqlx::query("DELETE FROM task_tags WHERE task_id = ?")
        .bind(task_id)
        .execute(&mut *conn)
        .await?;

    if tag_ids.is_empty() {
        return Ok(());
    }

    let user_tags: Vec<String> = sqlx::query_scalar("SELECT id FROM user_tags WHERE user_id = ?")
        .bind(user_id)
        .fetch_all(&mut *conn)
        .await?;
    let valid_set: HashSet<String> = user_tags.into_iter().collect();

    // Silently ignore tag IDs that may have been deleted concurrently on another session.
    for tag_id in tag_ids {
        if valid_set.contains(tag_id) {
            sqlx::query("INSERT OR IGNORE INTO task_tags (task_id, tag_id) VALUES (?, ?)")
                .bind(task_id)
                .bind(tag_id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// Tags, recurrence histories and daily completions that turn task rows into DTOs.
#[derive(Default)]
struct TaskLookups {
    tags: HashMap<String, Vec<TagDto>>,
    histories: HashMap<String, Vec<Dated<RecurrenceRule>>>,
    /// Daily task id → dates it was completed.
    completions: HashMap<String, HashSet<String>>,
}

impl TaskLookups {
    fn done_on(&self, task_id: &str, date: &str) -> bool {
        self.completions
            .get(task_id)
            .is_some_and(|dates| dates.contains(date))
    }
}

/// Loads the lookups for every task of `user_id`, or only for `task_id`.
async fn load_task_lookups(
    pool: &SqlitePool,
    user_id: &str,
    task_id: Option<&str>,
) -> AppResult<TaskLookups> {
    let tag_rows = sqlx::query(
        r#"
        SELECT tt.task_id, ut.id, ut.name, ut.color_hex, ut.created_at
        FROM task_tags tt
        JOIN user_tags ut ON ut.id = tt.tag_id
        WHERE ut.user_id = ? AND (? IS NULL OR tt.task_id = ?)
        ORDER BY ut.name ASC
        "#,
    )
    .bind(user_id)
    .bind(task_id)
    .bind(task_id)
    .fetch_all(pool)
    .await?;
    let history_rows = sqlx::query(
        r#"
        SELECT h.task_id, h.effective_from, h.recurrence_json
        FROM task_recurrence_history h
        JOIN tasks t ON t.id = h.task_id
        WHERE t.user_id = ? AND (? IS NULL OR h.task_id = ?)
        ORDER BY h.task_id, h.effective_from
        "#,
    )
    .bind(user_id)
    .bind(task_id)
    .bind(task_id)
    .fetch_all(pool)
    .await?;
    let completion_rows = sqlx::query(
        r#"
        SELECT tc.task_id, tc.completed_date
        FROM task_completions tc
        JOIN tasks t ON t.id = tc.task_id
        WHERE t.user_id = ? AND (? IS NULL OR tc.task_id = ?)
        "#,
    )
    .bind(user_id)
    .bind(task_id)
    .bind(task_id)
    .fetch_all(pool)
    .await?;

    let mut lookups = TaskLookups::default();
    for r in tag_rows {
        lookups
            .tags
            .entry(r.get("task_id"))
            .or_default()
            .push(tag_from_row(&r));
    }
    for r in history_rows {
        if let Some(dated) = dated_rule(&r) {
            lookups
                .histories
                .entry(r.get("task_id"))
                .or_default()
                .push(dated);
        }
    }
    for r in completion_rows {
        lookups
            .completions
            .entry(r.get("task_id"))
            .or_default()
            .insert(r.get("completed_date"));
    }
    Ok(lookups)
}

/// Builds a task DTO as of `target_date` (due, completed on and streak for that day).
fn build_task_dto(row: &SqliteRow, lookups: &TaskLookups, target_date: &str) -> TaskDto {
    let id: String = row.get("id");
    let kind: String = row.get("kind");
    let is_daily = kind == "daily";
    let due_date: Option<String> = row.get("due_date");
    let recurrence_raw: Option<String> = row.get("recurrence_json");
    let recurrence = recurrence_raw
        .as_deref()
        .and_then(|raw| serde_json::from_str::<RecurrenceRule>(raw).ok());
    let completed = row.get::<i64, _>("completed") != 0;
    let streak_protection = row.get::<i64, _>("streak_protection") != 0;
    let recurrence_history = if is_daily {
        lookups.histories.get(&id).cloned().unwrap_or_default()
    } else {
        Vec::new()
    };

    let (completed_on_date, due_on_date, streak) = if is_daily {
        (
            lookups.done_on(&id, target_date),
            daily_due(&recurrence_history, target_date),
            daily_streak(
                &recurrence_history,
                lookups.completions.get(&id),
                target_date,
                streak_protection,
            ),
        )
    } else {
        (completed, due_date.as_deref() == Some(target_date), 0)
    };

    TaskDto {
        tags: lookups.tags.get(&id).cloned().unwrap_or_default(),
        id,
        kind,
        title: row.get("title"),
        notes: row.get("notes"),
        due_date,
        recurrence,
        completed,
        completed_on_date,
        due_on_date,
        completed_at: row.get("completed_at"),
        archived: row.get::<i64, _>("archived") != 0,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
        priority: row.get("priority"),
        streak_protection,
        streak: i64::from(streak),
        recurrence_history,
    }
}

async fn load_single_task_dto(
    pool: &SqlitePool,
    user_id: &str,
    task_id: &str,
    target_date: &str,
) -> AppResult<TaskDto> {
    let row = sqlx::query("SELECT * FROM tasks WHERE id = ? AND user_id = ?")
        .bind(task_id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("task not found".to_string()))?;

    let lookups = load_task_lookups(pool, user_id, Some(task_id)).await?;
    Ok(build_task_dto(&row, &lookups, target_date))
}

/// `GET /api/v1/tasks`
pub async fn list_tasks(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListTasksQuery>,
) -> AppResult<Json<Vec<TaskDto>>> {
    ensure_default_tags(&state.pool, &user.user_id).await?;
    let target_date = match query.date.as_deref() {
        Some(d) => {
            validate_iso_date(d)?;
            d.to_string()
        }
        None => today_iso(),
    };
    if let Some(ref k) = query.kind {
        if TaskKind::parse(k).is_none() {
            return Err(AppError::BadRequest(format!("invalid task kind '{k}'")));
        }
    }

    let include_archived = query.include_archived.unwrap_or(false);
    let include_completed = query.include_completed.unwrap_or(true);

    let rows = sqlx::query(
        r#"
        SELECT * FROM tasks
        WHERE user_id = ?
        ORDER BY
            CASE WHEN due_date IS NULL THEN 1 ELSE 0 END ASC,
            due_date ASC,
            created_at DESC
        "#,
    )
    .bind(&user.user_id)
    .fetch_all(&state.pool)
    .await?;

    let lookups = load_task_lookups(&state.pool, &user.user_id, None).await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let dto = build_task_dto(&row, &lookups, &target_date);
        if !include_archived && dto.archived {
            continue;
        }
        if let Some(ref kind_filter) = query.kind {
            if &dto.kind != kind_filter {
                continue;
            }
        }
        if !include_completed && dto.kind == "todo" && dto.completed {
            continue;
        }
        if let Some(ref tag_id) = query.tag_id {
            if !dto.tags.iter().any(|t| &t.id == tag_id) {
                continue;
            }
        }
        out.push(dto);
    }

    Ok(Json(out))
}

/// `POST /api/v1/tasks`
pub async fn create_task(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CreateTaskRequest>,
) -> AppResult<Json<TaskDto>> {
    let (dto, _) = create_task_internal(&state.pool, &user.user_id, req).await?;
    Ok(Json(dto))
}

pub(crate) async fn create_task_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: CreateTaskRequest,
) -> AppResult<(TaskDto, bool)> {
    ensure_default_tags(pool, user_id).await?;
    let kind = TaskKind::parse(req.kind.trim())
        .ok_or_else(|| AppError::BadRequest(format!("invalid task kind '{}'", req.kind)))?;
    let title = validate_title(&req.title, "task title")?;
    let notes = req
        .notes
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let priority = match req.priority.as_deref() {
        Some(raw) => parse_priority(raw)?,
        None => "normal",
    };
    let streak_protection = req.streak_protection.unwrap_or(false);
    let today = resolve_today(req.today.as_deref())?;

    let due_date = match req.due_date {
        Some(d) if !d.trim().is_empty() => {
            let trimmed = d.trim().to_string();
            validate_iso_date(&trimmed)?;
            Some(trimmed)
        }
        _ => None,
    };

    let recurrence = match kind {
        TaskKind::Daily => {
            let rule = req.recurrence.unwrap_or(RecurrenceRule::Daily);
            validate_recurrence(&rule)?;
            Some(rule)
        }
        TaskKind::Todo => {
            if let Some(ref rule) = req.recurrence {
                validate_recurrence(rule)?;
            }
            req.recurrence
        }
    };

    let recurrence_json = recurrence
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    if let Some(owner) = sqlx::query_scalar::<_, String>("SELECT user_id FROM tasks WHERE id = ?")
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?
    {
        drop(tx);
        if owner != user_id {
            return Err(AppError::Conflict("task id already exists".to_string()));
        }
        let dto = load_single_task_dto(pool, user_id, &id, &today).await?;
        return Ok((dto, true));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT INTO tasks (id, user_id, kind, title, notes, due_date, recurrence_json, priority, streak_protection, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(user_id)
    .bind(kind.as_str())
    .bind(&title)
    .bind(&notes)
    .bind(&due_date)
    .bind(&recurrence_json)
    .bind(priority)
    .bind(i64::from(streak_protection))
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    // A daily's schedule starts on the day it is created.
    if let (TaskKind::Daily, Some(rule_json)) = (kind, &recurrence_json) {
        record_recurrence(&mut tx, &id, &today, rule_json).await?;
    }
    if let Some(tag_ids) = &req.tag_ids {
        sync_task_tags(&mut tx, user_id, &id, tag_ids).await?;
    }
    tx.commit().await?;

    let dto = load_single_task_dto(pool, user_id, &id, &today).await?;
    Ok((dto, false))
}

/// `PUT /api/v1/tasks/{id}`
pub async fn update_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<UpdateTaskRequest>,
) -> AppResult<Json<TaskDto>> {
    Ok(Json(
        update_task_internal(&state.pool, &user.user_id, &id, req).await?,
    ))
}

pub(crate) async fn update_task_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: UpdateTaskRequest,
) -> AppResult<TaskDto> {
    let today = resolve_today(req.today.as_deref())?;
    let priority = req.priority.as_deref().map(parse_priority).transpose()?;
    if let Some(Some(rule)) = &req.recurrence {
        validate_recurrence(rule)?;
    }

    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let existing = sqlx::query("SELECT * FROM tasks WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("task not found".to_string()))?;

    let title = match req.title {
        Some(t) => validate_title(&t, "task title")?,
        None => existing.get("title"),
    };
    let notes: Option<String> = match req.notes {
        Some(n) => n.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        None => existing.get("notes"),
    };
    let due_date: Option<String> = match req.due_date {
        Some(Some(d)) if !d.trim().is_empty() => {
            let trimmed = d.trim().to_string();
            validate_iso_date(&trimmed)?;
            Some(trimmed)
        }
        Some(_) => None,
        None => existing.get("due_date"),
    };
    let is_daily = existing.get::<String, _>("kind") == "daily";
    let current_json: Option<String> = existing.get("recurrence_json");
    let recurrence_json: Option<String> = match req.recurrence {
        // Past days keep their schedule, so a daily's rule can change but never be removed.
        Some(None) if is_daily => {
            return Err(AppError::BadRequest(
                "a daily needs a repeat rule".to_string(),
            ));
        }
        Some(rule) => {
            let rule_json = rule
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let current = current_json
                .as_deref()
                .and_then(|raw| serde_json::from_str::<RecurrenceRule>(raw).ok());
            // An archived daily keeps its never-due row; the new rule applies on unarchiving.
            let ends_archived = req
                .archived
                .unwrap_or_else(|| existing.get::<i64, _>("archived") != 0);
            if is_daily && rule != current && !ends_archived {
                if let Some(json) = &rule_json {
                    record_recurrence(&mut tx, id, &today, json).await?;
                }
            }
            rule_json
        }
        None => current_json,
    };
    let archived = match req.archived {
        Some(a) => {
            if a {
                1_i64
            } else {
                0_i64
            }
        }
        None => existing.get("archived"),
    };
    // Archiving freezes the past: a never-due row from the archive date, or from the next day when
    // the daily was completed on the archive date (so today's square stays), so earlier days keep
    // the rule they had. Unarchiving makes the daily's current rule apply again from `today`.
    if is_daily && archived != existing.get::<i64, _>("archived") {
        if archived == 1 {
            let ticked_today: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM task_completions WHERE task_id = ? AND completed_date = ?",
            )
            .bind(id)
            .bind(&today)
            .fetch_one(&mut *tx)
            .await?;
            let effective_from = if ticked_today > 0 {
                salo_core::add_days(&today, 1)
                    .ok_or_else(|| AppError::BadRequest("invalid today".to_string()))?
            } else {
                today.clone()
            };
            record_recurrence(&mut tx, id, &effective_from, NEVER_DUE_RULE).await?;
        } else if let Some(json) = &recurrence_json {
            record_recurrence(&mut tx, id, &today, json).await?;
        }
    }
    let priority: String = match priority {
        Some(p) => p.to_string(),
        None => existing.get("priority"),
    };
    let streak_protection = match req.streak_protection {
        Some(on) => i64::from(on),
        None => existing.get("streak_protection"),
    };
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE tasks
        SET title = ?, notes = ?, due_date = ?, recurrence_json = ?, archived = ?,
            priority = ?, streak_protection = ?, updated_at = ?
        WHERE id = ? AND user_id = ?
        "#,
    )
    .bind(&title)
    .bind(&notes)
    .bind(&due_date)
    .bind(&recurrence_json)
    .bind(archived)
    .bind(&priority)
    .bind(streak_protection)
    .bind(&now)
    .bind(id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    if let Some(tag_ids) = &req.tag_ids {
        sync_task_tags(&mut tx, user_id, id, tag_ids).await?;
    }
    tx.commit().await?;

    load_single_task_dto(pool, user_id, id, &today).await
}

/// `DELETE /api/v1/tasks/{id}`
pub async fn delete_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_task_internal(&state.pool, &user.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

pub(crate) async fn delete_task_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM tasks WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("task not found".to_string()));
    }
    Ok(())
}

/// `POST /api/v1/tasks/{id}/toggle`
pub async fn toggle_task(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<ToggleTaskRequest>,
) -> AppResult<Json<ToggleTaskResponse>> {
    Ok(Json(
        toggle_task_internal(&state.pool, &user.user_id, &id, req).await?,
    ))
}

pub(crate) async fn toggle_task_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: ToggleTaskRequest,
) -> AppResult<ToggleTaskResponse> {
    let existing = sqlx::query("SELECT * FROM tasks WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("task not found".to_string()))?;

    let target_date = match req.date {
        Some(d) => {
            validate_iso_date(&d)?;
            d
        }
        None => today_iso(),
    };

    let kind: String = existing.get("kind");
    let now = Utc::now().to_rfc3339();
    let mut rpg: Option<RpgDeltaResult> = None;

    if kind == "daily" {
        let already_done: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM task_completions WHERE task_id = ? AND completed_date = ?",
        )
        .bind(id)
        .bind(&target_date)
        .fetch_one(pool)
        .await?;

        let want_done = req.completed.unwrap_or(already_done == 0);
        let source = format!("{id}:{target_date}");
        if want_done && already_done == 0 {
            sqlx::query(
                "INSERT INTO task_completions (task_id, completed_date, completed_at) VALUES (?, ?, ?)",
            )
            .bind(id)
            .bind(&target_date)
            .bind(&now)
            .execute(pool)
            .await?;
            rpg = ledger::award(pool, user_id, RewardKind::Daily, &source, &target_date).await?;
        } else if !want_done && already_done > 0 {
            sqlx::query("DELETE FROM task_completions WHERE task_id = ? AND completed_date = ?")
                .bind(id)
                .bind(&target_date)
                .execute(pool)
                .await?;
            rpg = ledger::reverse(pool, user_id, RewardKind::Daily, &source).await?;
        }
    } else {
        let cur_completed = existing.get::<i64, _>("completed") != 0;
        let want_done = req.completed.unwrap_or(!cur_completed);
        let completed_at = if want_done { Some(now.clone()) } else { None };
        sqlx::query(
            "UPDATE tasks SET completed = ?, completed_at = ?, updated_at = ? WHERE id = ? AND user_id = ?",
        )
        .bind(if want_done { 1_i64 } else { 0_i64 })
        .bind(&completed_at)
        .bind(&now)
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;

        if want_done && !cur_completed {
            rpg = ledger::award(pool, user_id, RewardKind::Todo, id, &target_date).await?;
        } else if !want_done && cur_completed {
            rpg = ledger::reverse(pool, user_id, RewardKind::Todo, id).await?;
        }
    }

    let task = load_single_task_dto(pool, user_id, id, &target_date).await?;
    Ok(ToggleTaskResponse { task, rpg })
}

fn days_in_month(year: i32, month: u32) -> Option<u32> {
    let start = NaiveDate::from_ymd_opt(year, month, 1)?;
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let next_start = NaiveDate::from_ymd_opt(next_year, next_month, 1)?;
    Some((next_start - start).num_days() as u32)
}

/// `GET /api/v1/calendar/{year}/{month}`
pub async fn get_calendar_month(
    State(state): State<AppState>,
    user: AuthUser,
    Path((year, month)): Path<(i32, u32)>,
    Query(q): Query<TodayQuery>,
) -> AppResult<Json<CalendarMonthResponse>> {
    if !(1970..=2100).contains(&year) || !(1..=12).contains(&month) {
        return Err(AppError::BadRequest(
            "invalid calendar year or month".to_string(),
        ));
    }
    let total_days = days_in_month(year, month)
        .ok_or_else(|| AppError::BadRequest("invalid calendar month".to_string()))?;
    let today = resolve_today(q.today.as_deref())?;
    let facts = load_day_facts(
        &state.pool,
        &user.user_id,
        &format!("{year:04}-{month:02}-01"),
        &format!("{year:04}-{month:02}-{total_days:02}"),
        &today,
    )
    .await?;

    // Archived dailies included: their history (never due from the archive date on) keeps the
    // days before it as they were. Archived to-dos are left out.
    let rows = sqlx::query("SELECT * FROM tasks WHERE user_id = ? ORDER BY created_at DESC")
        .bind(&user.user_id)
        .fetch_all(&state.pool)
        .await?;

    let lookups = load_task_lookups(&state.pool, &user.user_id, None).await?;
    let month_from = format!("{year:04}-{month:02}-01");
    let month_to = format!("{year:04}-{month:02}-{total_days:02}");
    let journal =
        crate::routes::journal::journal_dates(&state.pool, &user.user_id, &month_from, &month_to)
            .await?;
    let water =
        crate::routes::water::water_by_date(&state.pool, &user.user_id, &month_from, &month_to)
            .await?;
    let food = crate::routes::water::food_entries_by_date(
        &state.pool,
        &user.user_id,
        &month_from,
        &month_to,
    )
    .await?;
    // Built once per task: date-independent fields plus the history to test each day against.
    let tasks: Vec<TaskDto> = rows
        .iter()
        .map(|r| build_task_dto(r, &lookups, ""))
        .filter(|t| t.kind == "daily" || !t.archived)
        .collect();
    let undated_todos: Vec<TaskDto> = tasks
        .iter()
        .filter(|t| t.kind == "todo" && t.due_date.is_none() && !t.completed)
        .cloned()
        .collect();

    let mut days = Vec::with_capacity(total_days as usize);
    for day in 1..=total_days {
        let date = format!("{year:04}-{month:02}-{day:02}");

        let mut todo_due_count = 0_i64;
        let mut todo_completed_count = 0_i64;
        let mut daily_due_count = 0_i64;
        let mut daily_completed_count = 0_i64;
        let mut urgent_or_important_count = 0_i64;
        let mut colors: Vec<String> = Vec::new();

        for dto in &tasks {
            let is_daily = dto.kind == "daily";
            let due = if is_daily {
                daily_due(&dto.recurrence_history, &date)
            } else {
                dto.due_date.as_deref() == Some(date.as_str())
            };
            if !due {
                continue;
            }
            let is_done = if is_daily {
                daily_due_count += 1;
                if lookups.done_on(&dto.id, &date) {
                    daily_completed_count += 1;
                    true
                } else {
                    false
                }
            } else if dto.completed {
                todo_completed_count += 1;
                true
            } else {
                todo_due_count += 1;
                false
            };

            for tag in &dto.tags {
                if !is_done
                    && (tag.name.eq_ignore_ascii_case("urgent")
                        || tag.name.eq_ignore_ascii_case("important"))
                {
                    urgent_or_important_count += 1;
                }
                if colors.len() < 4 && !colors.contains(&tag.color_hex) {
                    colors.push(tag.color_hex.clone());
                }
            }
        }

        let has_journal = journal.contains(&date);
        let water_ml = water.get(&date).copied().unwrap_or(0);
        let food_entries = food.get(&date).copied().unwrap_or(0);
        days.push(CalendarDaySummaryDto {
            date,
            todo_due_count,
            todo_completed_count,
            daily_due_count,
            daily_completed_count,
            urgent_or_important_count,
            tag_colors: colors,
            urgent_count: facts[day as usize - 1].urgent_count,
            workout_status: facts[day as usize - 1].workout_status.clone(),
            level: facts[day as usize - 1].level,
            has_journal,
            water_ml,
            food_entries,
        });
    }

    Ok(Json(CalendarMonthResponse {
        year,
        month,
        days,
        undated_todos,
    }))
}

/// `GET /api/v1/calendar/day/{date}`
pub async fn get_calendar_day(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
    Query(q): Query<TodayQuery>,
) -> AppResult<Json<CalendarDayResponse>> {
    validate_iso_date(&date)?;
    let today = resolve_today(q.today.as_deref())?;

    // Archived dailies included, as in the month view; archived to-dos are left out.
    let rows = sqlx::query("SELECT * FROM tasks WHERE user_id = ? ORDER BY created_at DESC")
        .bind(&user.user_id)
        .fetch_all(&state.pool)
        .await?;

    let lookups = load_task_lookups(&state.pool, &user.user_id, None).await?;

    let mut todos_due = Vec::new();
    let mut dailies_due = Vec::new();
    let mut undated_todos = Vec::new();

    for row in rows {
        let dto = build_task_dto(&row, &lookups, &date);
        if dto.kind == "daily" {
            if dto.due_on_date {
                dailies_due.push(dto);
            }
        } else if dto.archived {
            continue;
        } else if dto.due_date.as_deref() == Some(date.as_str()) {
            todos_due.push(dto);
        } else if dto.due_date.is_none() && !dto.completed {
            undated_todos.push(dto);
        }
    }

    let habit_logs_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM habit_logs WHERE user_id = ? AND logged_date = ?")
            .bind(&user.user_id)
            .bind(&date)
            .fetch_one(&state.pool)
            .await?;

    let workout = load_workout_day(&state.pool, &user.user_id, &date).await?;
    let workout_status = workout_status_for_day(
        &workout.plan.kind,
        workout.session.as_ref().map(|s| s.status.as_str()),
        &date,
        &today,
    );
    let water_ml = crate::routes::water::day_total_ml(&state.pool, &user.user_id, &date).await?;
    Ok(Json(CalendarDayResponse {
        date,
        todos_due,
        dailies_due,
        undated_todos,
        habit_logs_count,
        workout,
        workout_status,
        water_ml,
    }))
}

#[derive(Debug, Serialize)]
pub struct QuestsSnapshotResponse {
    pub tags: Vec<TagDto>,
    pub habits: Vec<HabitDto>,
    pub tasks: Vec<TaskDto>,
    pub daily_completions: HashMap<String, Vec<String>>,
    pub hero: HeroProfileDto,
    pub shop_catalog: &'static [PixelShopItem],
    pub upcoming_reminders: Vec<UpcomingReminderDto>,
}

/// `GET /api/v1/quests/snapshot?today=` — single payload hydrating offline local-first state.
pub async fn get_quests_snapshot(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<TodayQuery>,
) -> AppResult<Json<QuestsSnapshotResponse>> {
    let today = resolve_today(q.today.as_deref())?;
    ensure_default_tags(&state.pool, &user.user_id).await?;

    let tag_rows = sqlx::query(
        "SELECT id, name, color_hex, created_at FROM user_tags WHERE user_id = ? ORDER BY name ASC",
    )
    .bind(&user.user_id)
    .fetch_all(&state.pool)
    .await?;
    let tags: Vec<TagDto> = tag_rows
        .into_iter()
        .map(|r| TagDto {
            id: r.get("id"),
            name: r.get("name"),
            color_hex: r.get("color_hex"),
            created_at: r.get("created_at"),
        })
        .collect();

    let habit_rows = sqlx::query(
        "SELECT * FROM habits WHERE user_id = ? AND archived = 0 ORDER BY created_at DESC",
    )
    .bind(&user.user_id)
    .fetch_all(&state.pool)
    .await?;
    let habit_lookups = load_habit_lookups(&state.pool, &user.user_id, None).await?;
    let habits: Vec<HabitDto> = habit_rows
        .iter()
        .map(|r| build_habit_dto(r, &habit_lookups, &today))
        .collect();

    let task_rows = sqlx::query(
        r#"
        SELECT * FROM tasks
        WHERE user_id = ? AND archived = 0
        ORDER BY
            CASE WHEN due_date IS NULL THEN 1 ELSE 0 END ASC,
            due_date ASC,
            created_at DESC
        "#,
    )
    .bind(&user.user_id)
    .fetch_all(&state.pool)
    .await?;
    let task_lookups = load_task_lookups(&state.pool, &user.user_id, None).await?;
    let tasks: Vec<TaskDto> = task_rows
        .iter()
        .map(|r| build_task_dto(r, &task_lookups, &today))
        .collect();

    let comp_rows = sqlx::query(
        r#"
        SELECT tc.task_id, tc.completed_date
        FROM task_completions tc
        JOIN tasks t ON t.id = tc.task_id
        WHERE t.user_id = ? AND t.archived = 0
        "#,
    )
    .bind(&user.user_id)
    .fetch_all(&state.pool)
    .await?;
    let mut daily_completions: HashMap<String, Vec<String>> = HashMap::new();
    for r in comp_rows {
        let task_id: String = r.get("task_id");
        let date: String = r.get("completed_date");
        daily_completions.entry(date).or_default().push(task_id);
    }

    let hero = load_rpg_profile(&state.pool, &user.user_id).await?;
    let notif_settings = load_notification_settings(&state.pool, &user.user_id).await?;
    let upcoming_reminders =
        compute_upcoming_reminders(&state.pool, &notif_settings, Utc::now().date_naive()).await?;

    Ok(Json(QuestsSnapshotResponse {
        tags,
        habits,
        tasks,
        daily_completions,
        hero,
        shop_catalog: PIXEL_SHOP_CATALOG,
        upcoming_reminders,
    }))
}
