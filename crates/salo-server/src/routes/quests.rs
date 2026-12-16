//! Tags, Habits, To-Dos & Dailies, and one-page Zooming Calendar endpoints.

use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{NaiveDate, Utc};
use salo_core::{
    is_due_on_date, xp_for_next_level, HabitPolarity, PixelShopItem, RecurrenceRule,
    RpgDeltaResult, TaskKind, DAILY_COINS, DAILY_XP, HABIT_COINS, HABIT_XP, NEGATIVE_HP_DAMAGE,
    PIXEL_SHOP_CATALOG, TODO_COINS, TODO_XP,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::diary::validate_iso_date;
use crate::routes::hero::{
    award_hp_damage_if_enabled, award_rpg_progress, deserialize_double_option, load_rpg_profile,
    validate_hex_color, HeroProfileDto,
};
use crate::routes::notifications::{
    compute_upcoming_reminders, load_notification_settings, UpcomingReminderDto,
};
use crate::AppState;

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
    pub streak: i64,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateHabitRequest {
    pub id: Option<String>,
    pub title: String,
    pub notes: Option<String>,
    pub polarity: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateHabitRequest {
    pub title: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub notes: Option<Option<String>>,
    pub polarity: Option<String>,
    pub archived: Option<bool>,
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
}

fn today_iso() -> String {
    Utc::now().date_naive().format("%Y-%m-%d").to_string()
}

fn validate_title(raw: &str, field: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 200 {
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
        RecurrenceRule::IntervalDays { every_n, anchor_date } => {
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
    if name.is_empty() || name.len() > 32 {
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

    if let Some(existing) = sqlx::query(
        "SELECT id, user_id, name, color_hex, created_at FROM user_tags WHERE id = ?",
    )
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

fn map_habit_row(row: &sqlx::sqlite::SqliteRow) -> HabitDto {
    HabitDto {
        id: row.get("id"),
        title: row.get("title"),
        notes: row.get("notes"),
        polarity: row.get("polarity"),
        positive_count: row.get("positive_count"),
        negative_count: row.get("negative_count"),
        streak: row.get("streak"),
        archived: row.get::<i64, _>("archived") != 0,
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

#[derive(Debug, Deserialize)]
pub struct ListHabitsQuery {
    pub include_archived: Option<bool>,
}

/// `GET /api/v1/habits`
pub async fn list_habits(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListHabitsQuery>,
) -> AppResult<Json<Vec<HabitDto>>> {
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
    Ok(Json(rows.iter().map(map_habit_row).collect()))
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
    let notes = req.notes.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    if let Some(existing) = sqlx::query("SELECT * FROM habits WHERE id = ?")
        .bind(&id)
        .fetch_optional(pool)
        .await?
    {
        let owner: String = existing.get("user_id");
        if owner != user_id {
            return Err(AppError::Conflict("habit id already exists".to_string()));
        }
        return Ok((map_habit_row(&existing), true));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT INTO habits (id, user_id, title, notes, polarity, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(user_id)
    .bind(&title)
    .bind(&notes)
    .bind(polarity.as_str())
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;

    let row = sqlx::query("SELECT * FROM habits WHERE id = ?")
        .bind(&id)
        .fetch_one(pool)
        .await?;
    Ok((map_habit_row(&row), false))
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
    let existing = sqlx::query("SELECT * FROM habits WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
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
        Some(a) => if a { 1_i64 } else { 0_i64 },
        None => existing.get("archived"),
    };
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE habits
        SET title = ?, notes = ?, polarity = ?, archived = ?, updated_at = ?
        WHERE id = ? AND user_id = ?
        "#,
    )
    .bind(&title)
    .bind(&notes)
    .bind(&polarity)
    .bind(archived)
    .bind(&now)
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;

    let row = sqlx::query("SELECT * FROM habits WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(map_habit_row(&row))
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
    let row = sqlx::query("SELECT * FROM habits WHERE id = ? AND user_id = ?")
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

    let already_logged: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM habit_logs WHERE id = ? AND user_id = ?")
            .bind(&log_id)
            .bind(user_id)
            .fetch_one(pool)
            .await?;
    if already_logged > 0 {
        let hero = load_rpg_profile(pool, user_id).await?;
        let rpg = RpgDeltaResult {
            level: hero.level,
            xp: hero.xp,
            xp_to_next: xp_for_next_level(hero.level),
            coins: hero.coins,
            hp: hero.hp,
            max_hp: hero.max_hp,
            xp_delta: 0,
            coins_delta: 0,
            hp_delta: 0,
            leveled_up: false,
            levels_gained: 0,
        };
        return Ok((
            ScoreHabitResponse {
                habit: map_habit_row(&row),
                rpg,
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

    let polarity: String = row.get("polarity");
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

    let rpg = if direction == "up" {
        award_rpg_progress(pool, user_id, HABIT_XP, HABIT_COINS).await?
    } else {
        award_hp_damage_if_enabled(pool, user_id, NEGATIVE_HP_DAMAGE).await?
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

    let updated = sqlx::query("SELECT * FROM habits WHERE id = ?")
        .bind(id)
        .fetch_one(pool)
        .await?;

    Ok((
        ScoreHabitResponse {
            habit: map_habit_row(&updated),
            rpg,
        },
        false,
    ))
}

async fn sync_task_tags(
    pool: &SqlitePool,
    user_id: &str,
    task_id: &str,
    tag_ids: &[String],
) -> AppResult<()> {
    sqlx::query("DELETE FROM task_tags WHERE task_id = ?")
        .bind(task_id)
        .execute(pool)
        .await?;

    if tag_ids.is_empty() {
        return Ok(());
    }

    let user_tags: Vec<String> =
        sqlx::query_scalar("SELECT id FROM user_tags WHERE user_id = ?")
            .bind(user_id)
            .fetch_all(pool)
            .await?;
    let valid_set: HashSet<String> = user_tags.into_iter().collect();

    // Silently ignore tag IDs that may have been deleted concurrently on another session.
    for tag_id in tag_ids {
        if valid_set.contains(tag_id) {
            sqlx::query("INSERT OR IGNORE INTO task_tags (task_id, tag_id) VALUES (?, ?)")
                .bind(task_id)
                .bind(tag_id)
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

async fn load_tags_for_tasks(
    pool: &SqlitePool,
    user_id: &str,
) -> AppResult<HashMap<String, Vec<TagDto>>> {
    let rows = sqlx::query(
        r#"
        SELECT tt.task_id, ut.id, ut.name, ut.color_hex, ut.created_at
        FROM task_tags tt
        JOIN user_tags ut ON ut.id = tt.tag_id
        WHERE ut.user_id = ?
        ORDER BY ut.name ASC
        "#,
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut map: HashMap<String, Vec<TagDto>> = HashMap::new();
    for r in rows {
        let task_id: String = r.get("task_id");
        map.entry(task_id).or_default().push(TagDto {
            id: r.get("id"),
            name: r.get("name"),
            color_hex: r.get("color_hex"),
            created_at: r.get("created_at"),
        });
    }
    Ok(map)
}

async fn load_completions_for_date(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
) -> AppResult<HashSet<String>> {
    let ids: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT tc.task_id
        FROM task_completions tc
        JOIN tasks t ON t.id = tc.task_id
        WHERE t.user_id = ? AND tc.completed_date = ?
        "#,
    )
    .bind(user_id)
    .bind(date)
    .fetch_all(pool)
    .await?;
    Ok(ids.into_iter().collect())
}

fn build_task_dto(
    row: &sqlx::sqlite::SqliteRow,
    tags_map: &HashMap<String, Vec<TagDto>>,
    completed_on_date_set: &HashSet<String>,
    target_date: &str,
) -> TaskDto {
    let id: String = row.get("id");
    let kind: String = row.get("kind");
    let due_date: Option<String> = row.get("due_date");
    let recurrence_raw: Option<String> = row.get("recurrence_json");
    let recurrence = recurrence_raw
        .as_deref()
        .and_then(|raw| serde_json::from_str::<RecurrenceRule>(raw).ok());
    let completed = row.get::<i64, _>("completed") != 0;

    let completed_on_date = if kind == "daily" {
        completed_on_date_set.contains(&id)
    } else {
        completed
    };

    let due_on_date = if kind == "daily" {
        recurrence
            .as_ref()
            .is_some_and(|rule| is_due_on_date(rule, target_date))
    } else {
        due_date.as_deref() == Some(target_date)
    };

    TaskDto {
        id: id.clone(),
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
        tags: tags_map.get(&id).cloned().unwrap_or_default(),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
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

    let tags_map = load_tags_for_tasks(pool, user_id).await?;
    let completed_set = load_completions_for_date(pool, user_id, target_date).await?;
    Ok(build_task_dto(&row, &tags_map, &completed_set, target_date))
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

    let tags_map = load_tags_for_tasks(&state.pool, &user.user_id).await?;
    let completed_set = load_completions_for_date(&state.pool, &user.user_id, &target_date).await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let dto = build_task_dto(&row, &tags_map, &completed_set, &target_date);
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
    let notes = req.notes.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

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

    if let Some(existing) = sqlx::query("SELECT user_id FROM tasks WHERE id = ?")
        .bind(&id)
        .fetch_optional(pool)
        .await?
    {
        let owner: String = existing.get("user_id");
        if owner != user_id {
            return Err(AppError::Conflict("task id already exists".to_string()));
        }
        let dto = load_single_task_dto(pool, user_id, &id, &today_iso()).await?;
        return Ok((dto, true));
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT INTO tasks (id, user_id, kind, title, notes, due_date, recurrence_json, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(user_id)
    .bind(kind.as_str())
    .bind(&title)
    .bind(&notes)
    .bind(&due_date)
    .bind(&recurrence_json)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;

    if let Some(tag_ids) = req.tag_ids {
        sync_task_tags(pool, user_id, &id, &tag_ids).await?;
    }

    let dto = load_single_task_dto(pool, user_id, &id, &today_iso()).await?;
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
    let existing = sqlx::query("SELECT * FROM tasks WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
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
    let recurrence_json: Option<String> = match req.recurrence {
        Some(Some(rule)) => {
            validate_recurrence(&rule)?;
            Some(serde_json::to_string(&rule).map_err(|e| AppError::Internal(e.to_string()))?)
        }
        Some(None) => None,
        None => existing.get("recurrence_json"),
    };
    let archived = match req.archived {
        Some(a) => if a { 1_i64 } else { 0_i64 },
        None => existing.get("archived"),
    };
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE tasks
        SET title = ?, notes = ?, due_date = ?, recurrence_json = ?, archived = ?, updated_at = ?
        WHERE id = ? AND user_id = ?
        "#,
    )
    .bind(&title)
    .bind(&notes)
    .bind(&due_date)
    .bind(&recurrence_json)
    .bind(archived)
    .bind(&now)
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;

    if let Some(tag_ids) = req.tag_ids {
        sync_task_tags(pool, user_id, id, &tag_ids).await?;
    }

    load_single_task_dto(pool, user_id, id, &today_iso()).await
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
        if want_done && already_done == 0 {
            sqlx::query(
                "INSERT INTO task_completions (task_id, completed_date, completed_at) VALUES (?, ?, ?)",
            )
            .bind(id)
            .bind(&target_date)
            .bind(&now)
            .execute(pool)
            .await?;
            rpg = Some(award_rpg_progress(pool, user_id, DAILY_XP, DAILY_COINS).await?);
        } else if !want_done && already_done > 0 {
            sqlx::query("DELETE FROM task_completions WHERE task_id = ? AND completed_date = ?")
                .bind(id)
                .bind(&target_date)
                .execute(pool)
                .await?;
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
            rpg = Some(award_rpg_progress(pool, user_id, TODO_XP, TODO_COINS).await?);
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
) -> AppResult<Json<CalendarMonthResponse>> {
    if !(1970..=2100).contains(&year) || !(1..=12).contains(&month) {
        return Err(AppError::BadRequest(
            "invalid calendar year or month".to_string(),
        ));
    }
    let total_days = days_in_month(year, month)
        .ok_or_else(|| AppError::BadRequest("invalid calendar month".to_string()))?;

    let rows = sqlx::query(
        "SELECT * FROM tasks WHERE user_id = ? AND archived = 0 ORDER BY created_at DESC",
    )
    .bind(&user.user_id)
    .fetch_all(&state.pool)
    .await?;

    let tags_map = load_tags_for_tasks(&state.pool, &user.user_id).await?;
    let month_prefix = format!("{year:04}-{month:02}-");

    let comp_rows = sqlx::query(
        r#"
        SELECT tc.task_id, tc.completed_date
        FROM task_completions tc
        JOIN tasks t ON t.id = tc.task_id
        WHERE t.user_id = ? AND tc.completed_date LIKE ?
        "#,
    )
    .bind(&user.user_id)
    .bind(format!("{month_prefix}%"))
    .fetch_all(&state.pool)
    .await?;

    let mut completions_by_date: HashMap<String, HashSet<String>> = HashMap::new();
    for r in comp_rows {
        let task_id: String = r.get("task_id");
        let completed_date: String = r.get("completed_date");
        completions_by_date
            .entry(completed_date)
            .or_default()
            .insert(task_id);
    }

    let empty_set = HashSet::new();
    let undated_todos: Vec<TaskDto> = rows
        .iter()
        .map(|r| build_task_dto(r, &tags_map, &empty_set, ""))
        .filter(|t| t.kind == "todo" && t.due_date.is_none() && !t.completed)
        .collect();

    let mut days = Vec::with_capacity(total_days as usize);
    for day in 1..=total_days {
        let date = format!("{year:04}-{month:02}-{day:02}");
        let comp_set = completions_by_date.get(&date).unwrap_or(&empty_set);

        let mut todo_due_count = 0_i64;
        let mut todo_completed_count = 0_i64;
        let mut daily_due_count = 0_i64;
        let mut daily_completed_count = 0_i64;
        let mut urgent_or_important_count = 0_i64;
        let mut colors: Vec<String> = Vec::new();

        for row in &rows {
            let dto = build_task_dto(row, &tags_map, comp_set, &date);
            if !dto.due_on_date {
                continue;
            }
            let is_done = if dto.kind == "daily" {
                daily_due_count += 1;
                if dto.completed_on_date {
                    daily_completed_count += 1;
                    true
                } else {
                    false
                }
            } else {
                if dto.completed {
                    todo_completed_count += 1;
                    true
                } else {
                    todo_due_count += 1;
                    false
                }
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

        days.push(CalendarDaySummaryDto {
            date,
            todo_due_count,
            todo_completed_count,
            daily_due_count,
            daily_completed_count,
            urgent_or_important_count,
            tag_colors: colors,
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
) -> AppResult<Json<CalendarDayResponse>> {
    validate_iso_date(&date)?;

    let rows = sqlx::query(
        "SELECT * FROM tasks WHERE user_id = ? AND archived = 0 ORDER BY created_at DESC",
    )
    .bind(&user.user_id)
    .fetch_all(&state.pool)
    .await?;

    let tags_map = load_tags_for_tasks(&state.pool, &user.user_id).await?;
    let completed_set = load_completions_for_date(&state.pool, &user.user_id, &date).await?;

    let mut todos_due = Vec::new();
    let mut dailies_due = Vec::new();
    let mut undated_todos = Vec::new();

    for row in rows {
        let dto = build_task_dto(&row, &tags_map, &completed_set, &date);
        if dto.kind == "daily" {
            if dto.due_on_date {
                dailies_due.push(dto);
            }
        } else if dto.due_date.as_deref() == Some(date.as_str()) {
            todos_due.push(dto);
        } else if dto.due_date.is_none() && !dto.completed {
            undated_todos.push(dto);
        }
    }

    let habit_logs_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM habit_logs WHERE user_id = ? AND logged_date = ?",
    )
    .bind(&user.user_id)
    .bind(&date)
    .fetch_one(&state.pool)
    .await?;

    Ok(Json(CalendarDayResponse {
        date,
        todos_due,
        dailies_due,
        undated_todos,
        habit_logs_count,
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

/// `GET /api/v1/quests/snapshot` — single payload hydrating offline local-first state.
pub async fn get_quests_snapshot(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<QuestsSnapshotResponse>> {
    ensure_default_tags(&state.pool, &user.user_id).await?;
    let today = today_iso();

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
    let habits: Vec<HabitDto> = habit_rows.iter().map(map_habit_row).collect();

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
    let tags_map = load_tags_for_tasks(&state.pool, &user.user_id).await?;
    let completed_set = load_completions_for_date(&state.pool, &user.user_id, &today).await?;
    let tasks: Vec<TaskDto> = task_rows
        .iter()
        .map(|r| build_task_dto(r, &tags_map, &completed_set, &today))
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
