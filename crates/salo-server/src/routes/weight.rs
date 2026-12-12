//! Weight tracking, automatic target recalculation, and adherence statistics.

use axum::extract::{Query, State};
use axum::Json;
use chrono::{Duration, Local, Utc};
use salo_core::calculate_targets;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::diary::validate_iso_date;
use crate::routes::profile::{
    load_profile, profile_to_biometrics, upsert_daily_goal_snapshot,
};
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
        let avg = window.iter().map(|w| w.get::<f64, _>("weight_kg")).sum::<f64>()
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
        let existing = sqlx::query(
            "SELECT id, client_uuid, logged_date, weight_kg, note FROM weight_logs WHERE client_uuid = ? AND user_id = ?",
        )
        .bind(cid)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;

        if let Some(r) = existing {
            let w: f64 = r.get("weight_kg");
            return Ok((
                WeightLogDto {
                    id: r.get("id"),
                    client_uuid: r.get("client_uuid"),
                    logged_date: r.get("logged_date"),
                    weight_kg: w,
                    moving_avg_7d: w,
                    note: r.get("note"),
                },
                true,
            ));
        }
    }

    let max_prev_date: Option<String> = sqlx::query_scalar(
        "SELECT MAX(logged_date) FROM weight_logs WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();
    let note = req
        .note
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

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
    .execute(pool)
    .await?;

    let is_newest = max_prev_date
        .as_deref()
        .map(|prev| req.logged_date.as_str() >= prev)
        .unwrap_or(true);

    if is_newest {
        sqlx::query(
            "UPDATE user_profiles SET current_weight_kg = ?, updated_at = ? WHERE user_id = ?",
        )
        .bind(req.weight_kg)
        .bind(&now)
        .bind(user_id)
        .execute(pool)
        .await?;

        if let Some(profile) = load_profile(pool, user_id).await? {
            let targets = calculate_targets(&profile_to_biometrics(&profile))?;
            let today = Local::now().format("%Y-%m-%d").to_string();
            upsert_daily_goal_snapshot(pool, user_id, &today, &targets).await?;
        }
    }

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
