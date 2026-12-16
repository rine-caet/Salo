//! Weight tracking, automatic target recalculation, and adherence statistics.

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::{Duration, Local, Utc};
use salo_core::{calculate_targets, RewardKind};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::ledger;
use crate::routes::diary::validate_iso_date;
use crate::routes::profile::{load_profile, profile_to_biometrics, upsert_daily_goal_snapshot};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct DaysQuery {
    pub days: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct LogWeightRequest {
    pub client_uuid: Option<String>,
    pub logged_date: String,
    pub weight_kg: f64,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WeightLogDto {
    pub id: String,
    pub client_uuid: Option<String>,
    pub logged_date: String,
    pub weight_kg: f64,
    pub moving_avg_7d: f64,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct WeightHistoryResponse {
    pub logs: Vec<WeightLogDto>,
    pub latest_weight_kg: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct DayStatDto {
    pub date: String,
    pub kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
}

#[derive(Debug, Serialize)]
pub struct StatsSummaryResponse {
    pub days_requested: i64,
    pub days_logged: usize,
    pub avg_kcal: f64,
    pub avg_protein_g: f64,
    pub avg_carbs_g: f64,
    pub avg_fat_g: f64,
    pub daily_series: Vec<DayStatDto>,
}

/// Returns weight logs over the requested lookback window with a 7-entry moving average.
pub async fn get_weights(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(q): Query<DaysQuery>,
) -> AppResult<Json<WeightHistoryResponse>> {
    let days = q.days.unwrap_or(90).clamp(7, 3650);
    let since = (Local::now().date_naive() - Duration::days(days))
        .format("%Y-%m-%d")
        .to_string();

    let rows = sqlx::query(
        r#"
        SELECT id, client_uuid, logged_date, weight_kg, note
        FROM weight_logs
        WHERE user_id = ? AND logged_date >= ?
        ORDER BY logged_date ASC, created_at ASC
        "#,
    )
    .bind(&auth.user_id)
    .bind(&since)
    .fetch_all(&state.pool)
    .await?;

    let mut logs = Vec::with_capacity(rows.len());
    for (idx, r) in rows.iter().enumerate() {
        let start = idx.saturating_sub(6);
        let window = &rows[start..=idx];
        let avg = window
            .iter()
            .map(|w| w.get::<f64, _>("weight_kg"))
            .sum::<f64>()
            / (window.len() as f64);

        logs.push(WeightLogDto {
            id: r.get("id"),
            client_uuid: r.get("client_uuid"),
            logged_date: r.get("logged_date"),
            weight_kg: r.get("weight_kg"),
            moving_avg_7d: (avg * 100.0).round() / 100.0,
            note: r.get("note"),
        });
    }

    let latest_weight_kg = logs.last().map(|w| w.weight_kg);
    Ok(Json(WeightHistoryResponse {
        logs,
        latest_weight_kg,
    }))
}

/// Logs a weight check-in and recalculates today's targets without mutating past days.
pub async fn post_weight(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<LogWeightRequest>,
) -> AppResult<Json<WeightLogDto>> {
    let (dto, _) = record_weight_internal(&state.pool, &auth.user_id, req).await?;
    Ok(Json(dto))
}

/// Records a weight entry idempotently; updates `user_profiles` & today's target snapshot if latest.
pub async fn record_weight_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: LogWeightRequest,
) -> AppResult<(WeightLogDto, bool)> {
    validate_iso_date(&req.logged_date)?;
    if !req.weight_kg.is_finite() || !(25.0..=350.0).contains(&req.weight_kg) {
        return Err(AppError::BadRequest(
            "weight_kg must be between 25 and 350 kg".to_string(),
        ));
    }

    if let Some(cid) = req.client_uuid.as_deref() {
        // Stored under this client id, or merged into an entry under it (a replay changes nothing).
        let existing = sqlx::query(
            "SELECT id, client_uuid, logged_date, weight_kg, note FROM weight_logs
             WHERE user_id = ? AND (client_uuid = ? OR id IN
               (SELECT weight_log_id FROM weight_log_aliases WHERE user_id = ? AND client_uuid = ?))
             ORDER BY (client_uuid = ?) DESC LIMIT 1",
        )
        .bind(user_id)
        .bind(cid)
        .bind(user_id)
        .bind(cid)
        .bind(cid)
        .fetch_optional(pool)
        .await?;

        if let Some(r) = existing {
            let w: f64 = r.get("weight_kg");
            return Ok((
                WeightLogDto {
                    id: r.get("id"),
                    // Echoed like the merge response does.
                    client_uuid: Some(cid.to_string()),
                    logged_date: r.get("logged_date"),
                    weight_kg: w,
                    moving_avg_7d: w,
                    note: r.get("note"),
                },
                true,
            ));
        }
    }

    let note = req
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let now = Utc::now().to_rfc3339();

    // One transaction: the same-date lookup and the write must not interleave with another POST.
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let max_prev_date: Option<String> =
        sqlx::query_scalar("SELECT MAX(logged_date) FROM weight_logs WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;

    // The date already has an entry: update the latest one, never add a second.
    let same_date: Option<String> = sqlx::query_scalar(
        "SELECT id FROM weight_logs WHERE user_id = ? AND logged_date = ? ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(&req.logged_date)
    .fetch_optional(&mut *tx)
    .await?;

    let id = match same_date {
        Some(existing_id) => {
            sqlx::query("UPDATE weight_logs SET weight_kg = ?, note = ? WHERE id = ?")
                .bind(req.weight_kg)
                .bind(&note)
                .bind(&existing_id)
                .execute(&mut *tx)
                .await?;
            // The client keeps addressing the entry by its own id: record where it went.
            if let Some(cid) = req.client_uuid.as_deref() {
                sqlx::query(
                    "INSERT INTO weight_log_aliases (user_id, client_uuid, weight_log_id) VALUES (?, ?, ?)
                     ON CONFLICT(user_id, client_uuid) DO UPDATE SET weight_log_id = excluded.weight_log_id",
                )
                .bind(user_id)
                .bind(cid)
                .bind(&existing_id)
                .execute(&mut *tx)
                .await?;
            }
            existing_id
        }
        None => {
            let id = Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO weight_logs (id, client_uuid, user_id, logged_date, weight_kg, note, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&id)
            .bind(&req.client_uuid)
            .bind(user_id)
            .bind(&req.logged_date)
            .bind(req.weight_kg)
            .bind(&note)
            .bind(&now)
            .execute(&mut *tx)
            .await?;
            id
        }
    };
    tx.commit().await?;

    let is_newest = max_prev_date
        .as_deref()
        .map(|prev| req.logged_date.as_str() >= prev)
        .unwrap_or(true);
    if is_newest {
        refresh_profile_weight(pool, user_id).await?;
    }

    ledger::award(
        pool,
        user_id,
        RewardKind::WeighIn,
        &req.logged_date,
        &req.logged_date,
    )
    .await?;

    Ok((
        WeightLogDto {
            id,
            client_uuid: req.client_uuid,
            logged_date: req.logged_date,
            weight_kg: req.weight_kg,
            moving_avg_7d: req.weight_kg,
            note,
        },
        false,
    ))
}

/// Sets the profile weight to the newest remaining entry (latest date, then latest `created_at`)
/// and refreshes today's target snapshot. Leaves the profile alone when no entries remain.
async fn refresh_profile_weight(pool: &SqlitePool, user_id: &str) -> AppResult<()> {
    let newest: Option<f64> = sqlx::query_scalar(
        "SELECT weight_kg FROM weight_logs WHERE user_id = ? ORDER BY logged_date DESC, created_at DESC, id DESC LIMIT 1",
    )
    .bind(user_id)
    .fetch_optional(pool)
    .await?;
    let Some(weight) = newest else {
        return Ok(());
    };
    sqlx::query("UPDATE user_profiles SET current_weight_kg = ?, updated_at = ? WHERE user_id = ?")
        .bind(weight)
        .bind(Utc::now().to_rfc3339())
        .bind(user_id)
        .execute(pool)
        .await?;
    if let Some(profile) = load_profile(pool, user_id).await? {
        let targets = calculate_targets(&profile_to_biometrics(&profile))?;
        let today = Local::now().format("%Y-%m-%d").to_string();
        upsert_daily_goal_snapshot(pool, user_id, &today, &targets).await?;
    }
    Ok(())
}

fn validate_weight(kg: f64) -> AppResult<()> {
    if !kg.is_finite() || !(25.0..=350.0).contains(&kg) {
        return Err(AppError::BadRequest(
            "weight_kg must be between 25 and 350 kg".to_string(),
        ));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct UpdateWeightRequest {
    pub weight_kg: Option<f64>,
    pub logged_date: Option<String>,
    pub note: Option<String>,
}

/// `PUT /api/v1/weight/{id}`
pub async fn put_weight(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateWeightRequest>,
) -> AppResult<Json<WeightLogDto>> {
    Ok(Json(
        update_weight_internal(&state.pool, &auth.user_id, &id, req).await?,
    ))
}

/// `DELETE /api/v1/weight/{id}`
pub async fn delete_weight(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_weight_internal(&state.pool, &auth.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

/// The entry `id` names: this user's row with that id or `client_uuid`, else the row a same-date
/// POST under that client id merged into (`weight_log_aliases`). Nothing else: an id whose entry
/// is gone is not found, so a stale edit or delete never lands on another entry of its date.
async fn find_entry(conn: &mut SqliteConnection, user_id: &str, id: &str) -> AppResult<SqliteRow> {
    let by_id = sqlx::query(
        "SELECT id, client_uuid, logged_date, weight_kg, note FROM weight_logs WHERE user_id = ? AND (id = ? OR client_uuid = ?) ORDER BY (id = ?) DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(id)
    .bind(id)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let row = match by_id {
        Some(row) => Some(row),
        None => {
            sqlx::query(
                "SELECT w.id, w.client_uuid, w.logged_date, w.weight_kg, w.note
                 FROM weight_log_aliases a JOIN weight_logs w ON w.id = a.weight_log_id
                 WHERE a.user_id = ? AND a.client_uuid = ? AND w.user_id = ?",
            )
            .bind(user_id)
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut *conn)
            .await?
        }
    };
    row.ok_or_else(|| AppError::NotFound("weight entry not found".to_string()))
}

/// Edits one entry (see `find_entry`). Moving it onto a date that already has another entry is
/// a 409. Rewards follow the dates: a date left empty is reversed, a new date is awarded.
pub(crate) async fn update_weight_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: UpdateWeightRequest,
) -> AppResult<WeightLogDto> {
    if let Some(kg) = req.weight_kg {
        validate_weight(kg)?;
    }
    if let Some(d) = req.logged_date.as_deref() {
        validate_iso_date(d)?;
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let row = find_entry(&mut tx, user_id, id).await?;
    let row_id: String = row.get("id");
    let old_date: String = row.get("logged_date");
    let new_date = req.logged_date.clone().unwrap_or_else(|| old_date.clone());
    let weight = req.weight_kg.unwrap_or_else(|| row.get("weight_kg"));
    let note: Option<String> = match req.note.as_deref() {
        Some(n) => Some(n.trim().to_string()).filter(|s| !s.is_empty()),
        None => row.get("note"),
    };

    let max_before: Option<String> =
        sqlx::query_scalar("SELECT MAX(logged_date) FROM weight_logs WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
    let moved = new_date != old_date;
    if moved {
        let taken: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM weight_logs WHERE user_id = ? AND logged_date = ?",
        )
        .bind(user_id)
        .bind(&new_date)
        .fetch_one(&mut *tx)
        .await?;
        if taken > 0 {
            return Err(AppError::Conflict(format!(
                "a weigh-in already exists on {new_date}"
            )));
        }
    }
    sqlx::query("UPDATE weight_logs SET logged_date = ?, weight_kg = ?, note = ? WHERE id = ?")
        .bind(&new_date)
        .bind(weight)
        .bind(&note)
        .bind(&row_id)
        .execute(&mut *tx)
        .await?;
    let max_after: Option<String> =
        sqlx::query_scalar("SELECT MAX(logged_date) FROM weight_logs WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
    let old_date_left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM weight_logs WHERE user_id = ? AND logged_date = ?",
    )
    .bind(user_id)
    .bind(&old_date)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    if max_before.as_deref() == Some(old_date.as_str())
        || max_after.as_deref() == Some(new_date.as_str())
    {
        refresh_profile_weight(pool, user_id).await?;
    }
    if moved {
        if old_date_left == 0 {
            ledger::reverse(pool, user_id, RewardKind::WeighIn, &old_date).await?;
        }
        ledger::award(pool, user_id, RewardKind::WeighIn, &new_date, &new_date).await?;
    }

    // Matched through an alias (`id` is neither the row's id nor its client id): echo the
    // caller's id, as the merging POST does.
    let stored_cuid: Option<String> = row.get("client_uuid");
    let client_uuid = if row_id != id && stored_cuid.as_deref() != Some(id) {
        Some(id.to_string())
    } else {
        stored_cuid
    };
    Ok(WeightLogDto {
        id: row_id,
        client_uuid,
        logged_date: new_date,
        weight_kg: weight,
        moving_avg_7d: weight,
        note,
    })
}

/// Hard-deletes one entry (see `find_entry`); its aliases go with it. Deleting the last entry of
/// a date reverses that date's weigh-in reward.
pub(crate) async fn delete_weight_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let row = find_entry(&mut tx, user_id, id).await?;
    let row_id: String = row.get("id");
    let date: String = row.get("logged_date");
    let max_before: Option<String> =
        sqlx::query_scalar("SELECT MAX(logged_date) FROM weight_logs WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query("DELETE FROM weight_logs WHERE id = ?")
        .bind(&row_id)
        .execute(&mut *tx)
        .await?;
    let left: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM weight_logs WHERE user_id = ? AND logged_date = ?",
    )
    .bind(user_id)
    .bind(&date)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    if max_before.as_deref() == Some(date.as_str()) {
        refresh_profile_weight(pool, user_id).await?;
    }
    if left == 0 {
        ledger::reverse(pool, user_id, RewardKind::WeighIn, &date).await?;
    }
    Ok(())
}

/// Computes calorie and macro adherence averages over the past N days.
pub async fn get_stats_summary(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(q): Query<DaysQuery>,
) -> AppResult<Json<StatsSummaryResponse>> {
    let days = q.days.unwrap_or(7).clamp(1, 365);
    let since = (Local::now().date_naive() - Duration::days(days - 1))
        .format("%Y-%m-%d")
        .to_string();

    let rows = sqlx::query(
        r#"
        SELECT logged_date,
               SUM(snapshot_kcal) AS kcal,
               SUM(snapshot_protein) AS protein,
               SUM(snapshot_carbs) AS carbs,
               SUM(snapshot_fat) AS fat
        FROM diary_entries
        WHERE user_id = ? AND logged_date >= ? AND deleted_at IS NULL
        GROUP BY logged_date
        ORDER BY logged_date ASC
        "#,
    )
    .bind(&auth.user_id)
    .bind(&since)
    .fetch_all(&state.pool)
    .await?;

    let daily_series: Vec<DayStatDto> = rows
        .into_iter()
        .map(|r| DayStatDto {
            date: r.get("logged_date"),
            kcal: r.get("kcal"),
            protein_g: r.get("protein"),
            carbs_g: r.get("carbs"),
            fat_g: r.get("fat"),
        })
        .collect();

    let days_logged = daily_series.len();
    let denom = days_logged.max(1) as f64;
    let avg_kcal = daily_series.iter().map(|d| d.kcal).sum::<f64>() / denom;
    let avg_protein_g = daily_series.iter().map(|d| d.protein_g).sum::<f64>() / denom;
    let avg_carbs_g = daily_series.iter().map(|d| d.carbs_g).sum::<f64>() / denom;
    let avg_fat_g = daily_series.iter().map(|d| d.fat_g).sum::<f64>() / denom;

    Ok(Json(StatsSummaryResponse {
        days_requested: days,
        days_logged,
        avg_kcal: (avg_kcal * 10.0).round() / 10.0,
        avg_protein_g: (avg_protein_g * 10.0).round() / 10.0,
        avg_carbs_g: (avg_carbs_g * 10.0).round() / 10.0,
        avg_fat_g: (avg_fat_g * 10.0).round() / 10.0,
        daily_series,
    }))
}
