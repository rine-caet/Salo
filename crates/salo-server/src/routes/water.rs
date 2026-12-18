//! Drinking water: entries per local day, the day's total against the person's goal, and the
//! once-a-day water-goal reward.

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use salo_core::{RewardKind, RpgDeltaResult};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::ledger;
use crate::routes::diary::validate_iso_date;
use crate::routes::preferences::get_preferences_internal;
use crate::AppState;

/// The most one entry may hold (a large bottle), matching the table's CHECK.
pub const MAX_ENTRY_ML: i64 = 2000;

#[derive(Debug, Clone, Serialize)]
pub struct WaterEntryDto {
    pub id: String,
    pub client_uuid: Option<String>,
    pub date: String,
    pub ml: i64,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct WaterDayDto {
    pub date: String,
    /// Oldest first.
    pub entries: Vec<WaterEntryDto>,
    pub total_ml: i64,
    pub goal_ml: i64,
}

#[derive(Debug, Deserialize)]
pub struct AddWaterRequest {
    pub client_uuid: Option<String>,
    pub date: String,
    pub ml: i64,
    /// When the glass was logged on the phone (RFC 3339), so one logged offline keeps its
    /// time. Without it, the server's clock is used.
    #[serde(default)]
    pub created_at: Option<String>,
}

/// The logged time, in UTC: the phone's when given (not more than a day ahead of the server's
/// clock), else now.
fn logged_at(given: Option<&str>) -> AppResult<String> {
    let now = Utc::now();
    let Some(raw) = given else {
        return Ok(now.to_rfc3339());
    };
    let at = chrono::DateTime::parse_from_rfc3339(raw)
        .map_err(|_| AppError::BadRequest("created_at must be an RFC 3339 time".into()))?
        .with_timezone(&Utc);
    if at > now + chrono::Duration::days(1) {
        return Err(AppError::BadRequest("created_at is in the future".into()));
    }
    Ok(at.to_rfc3339())
}

#[derive(Debug, Serialize)]
pub struct AddWaterResponse {
    pub entry: WaterEntryDto,
    /// Set when this entry brought the day to its goal for the first time.
    pub rpg_delta: Option<RpgDeltaResult>,
    /// The `client_uuid` was already stored: nothing new was written.
    #[serde(skip)]
    pub duplicate: bool,
}

fn row_to_dto(r: &sqlx::sqlite::SqliteRow) -> WaterEntryDto {
    WaterEntryDto {
        id: r.get("id"),
        client_uuid: r.get("client_uuid"),
        date: r.get("entry_date"),
        ml: r.get("ml"),
        created_at: r.get("created_at"),
    }
}

/// `GET /api/v1/water/{date}`
pub async fn get_water_day(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(date): Path<String>,
) -> AppResult<Json<WaterDayDto>> {
    validate_iso_date(&date)?;
    let rows = sqlx::query(
        "SELECT id, client_uuid, entry_date, ml, created_at FROM water_entries \
         WHERE user_id = ? AND entry_date = ? AND deleted_at IS NULL \
         ORDER BY created_at ASC, id ASC",
    )
    .bind(&auth.user_id)
    .bind(&date)
    .fetch_all(&state.pool)
    .await?;
    let entries: Vec<WaterEntryDto> = rows.iter().map(row_to_dto).collect();
    let total_ml = entries.iter().map(|e| e.ml).sum();
    let goal_ml = get_preferences_internal(&state.pool, &auth.user_id)
        .await?
        .water_goal_ml;
    Ok(Json(WaterDayDto {
        date,
        entries,
        total_ml,
        goal_ml,
    }))
}

/// `POST /api/v1/water`
pub async fn add_water(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<AddWaterRequest>,
) -> AppResult<Json<AddWaterResponse>> {
    Ok(Json(
        add_water_internal(&state.pool, &auth.user_id, req).await?,
    ))
}

/// `DELETE /api/v1/water/{id}`: `id` is the row id or the client id.
pub async fn delete_water(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    delete_water_internal(&state.pool, &auth.user_id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The day's live total in millilitres.
pub(crate) async fn day_total_ml(pool: &SqlitePool, user_id: &str, date: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar(
        "SELECT COALESCE(SUM(ml), 0) FROM water_entries \
         WHERE user_id = ? AND entry_date = ? AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(date)
    .fetch_one(pool)
    .await?)
}

/// Live water totals per date from `from` to `to` (inclusive); days without water are absent.
pub(crate) async fn water_by_date(
    pool: &SqlitePool,
    user_id: &str,
    from: &str,
    to: &str,
) -> AppResult<HashMap<String, i64>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT entry_date, SUM(ml) FROM water_entries \
         WHERE user_id = ? AND entry_date BETWEEN ? AND ? AND deleted_at IS NULL \
         GROUP BY entry_date",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Live food entries per date from `from` to `to` (inclusive); days without food are absent.
pub(crate) async fn food_entries_by_date(
    pool: &SqlitePool,
    user_id: &str,
    from: &str,
    to: &str,
) -> AppResult<HashMap<String, i64>> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT logged_date, COUNT(*) FROM diary_entries \
         WHERE user_id = ? AND logged_date BETWEEN ? AND ? AND deleted_at IS NULL \
         GROUP BY logged_date",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Stores one entry, idempotent on `client_uuid` (a repeat returns the stored entry, even a
/// deleted one, and no reward). Reaching the goal grants `WaterGoal` once for the day.
pub(crate) async fn add_water_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: AddWaterRequest,
) -> AppResult<AddWaterResponse> {
    validate_iso_date(&req.date)?;
    let logged = logged_at(req.created_at.as_deref())?;
    if !(1..=MAX_ENTRY_ML).contains(&req.ml) {
        return Err(AppError::BadRequest(format!(
            "ml must be between 1 and {MAX_ENTRY_ML}"
        )));
    }

    if let Some(cid) = req.client_uuid.as_deref() {
        let existing = sqlx::query(
            "SELECT id, client_uuid, entry_date, ml, created_at FROM water_entries \
             WHERE client_uuid = ? AND user_id = ?",
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
        if let Some(row) = existing {
            return Ok(AddWaterResponse {
                entry: row_to_dto(&row),
                rpg_delta: None,
                duplicate: true,
            });
        }
    }

    let now = Utc::now().to_rfc3339();
    let entry = WaterEntryDto {
        id: Uuid::new_v4().to_string(),
        client_uuid: req.client_uuid,
        date: req.date,
        ml: req.ml,
        created_at: logged,
    };
    sqlx::query(
        "INSERT INTO water_entries (id, client_uuid, user_id, entry_date, ml, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&entry.id)
    .bind(&entry.client_uuid)
    .bind(user_id)
    .bind(&entry.date)
    .bind(entry.ml)
    .bind(&entry.created_at)
    .bind(&now)
    .execute(pool)
    .await?;

    let goal = get_preferences_internal(pool, user_id).await?.water_goal_ml;
    let rpg_delta = if day_total_ml(pool, user_id, &entry.date).await? >= goal {
        ledger::award(pool, user_id, RewardKind::WaterGoal, &entry.date, &entry.date).await?
    } else {
        None
    };
    Ok(AddWaterResponse {
        entry,
        rpg_delta,
        duplicate: false,
    })
}

/// Soft-deletes the entry `id` names (row id or client id). NotFound when no live entry matches.
/// The day's water reward stays: it is never taken back.
pub(crate) async fn delete_water_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let now = Utc::now().to_rfc3339();
    let done = sqlx::query(
        "UPDATE water_entries SET deleted_at = ?, updated_at = ? \
         WHERE (id = ? OR client_uuid = ?) AND user_id = ? AND deleted_at IS NULL",
    )
    .bind(&now)
    .bind(&now)
    .bind(id)
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound("water entry not found".to_string()));
    }
    Ok(())
}
