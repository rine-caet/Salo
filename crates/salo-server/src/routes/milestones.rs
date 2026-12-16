//! Weight milestones ("flags") on the way to a goal weight. `reached_on` is computed on read.

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{sqlite::SqliteRow, Row, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::diary::validate_iso_date;
use crate::routes::hero::deserialize_double_option;
use crate::routes::quests::today_iso;
use crate::AppState;

#[derive(Debug, Serialize)]
pub struct MilestoneDto {
    pub id: String,
    pub label: String,
    pub target_kg: f64,
    pub start_kg: f64,
    pub target_date: Option<String>,
    pub reached_on: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateMilestoneRequest {
    pub id: Option<String>,
    pub label: String,
    pub target_kg: f64,
    pub target_date: Option<String>,
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateMilestoneRequest {
    pub label: Option<String>,
    pub target_kg: Option<f64>,
    /// Omitted keeps the date; `null` clears it.
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub target_date: Option<Option<String>>,
}

const COLUMNS: &str =
    "id, user_id, label, target_kg, start_kg, start_date, target_date, created_at, updated_at";

fn validate_label(label: &str) -> AppResult<String> {
    let label = label.trim();
    let n = label.chars().count();
    if !(1..=40).contains(&n) {
        return Err(AppError::BadRequest(
            "label must be 1-40 characters".to_string(),
        ));
    }
    Ok(label.to_string())
}

fn validate_target(kg: f64) -> AppResult<()> {
    if !kg.is_finite() || !(25.0..=350.0).contains(&kg) {
        return Err(AppError::BadRequest(
            "target_kg must be between 25 and 350 kg".to_string(),
        ));
    }
    Ok(())
}

/// The earliest weigh-in on or after `start_date` at or beyond the target, in the direction
/// from `start_kg`.
async fn reached_on(
    pool: &SqlitePool,
    user_id: &str,
    start_date: &str,
    start_kg: f64,
    target_kg: f64,
) -> AppResult<Option<String>> {
    let condition = if target_kg < start_kg {
        "weight_kg <= ?"
    } else if target_kg > start_kg {
        "weight_kg >= ?"
    } else {
        "? = ?"
    };
    let sql = format!(
        "SELECT MIN(logged_date) FROM weight_logs WHERE user_id = ? AND logged_date >= ? AND {condition}"
    );
    let mut q = sqlx::query_scalar(&sql)
        .bind(user_id)
        .bind(start_date)
        .bind(target_kg);
    if target_kg == start_kg {
        q = q.bind(target_kg);
    }
    Ok(q.fetch_one(pool).await?)
}

async fn to_dto(pool: &SqlitePool, user_id: &str, r: &SqliteRow) -> AppResult<MilestoneDto> {
    let start_kg: f64 = r.get("start_kg");
    let target_kg: f64 = r.get("target_kg");
    let start_date: String = r.get("start_date");
    Ok(MilestoneDto {
        id: r.get("id"),
        label: r.get("label"),
        target_kg,
        start_kg,
        target_date: r.get("target_date"),
        reached_on: reached_on(pool, user_id, &start_date, start_kg, target_kg).await?,
        created_at: r.get("created_at"),
        updated_at: r.get("updated_at"),
    })
}

/// `GET /api/v1/weight/milestones`
pub async fn list_milestones(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<MilestoneDto>>> {
    let rows = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM weight_milestones WHERE user_id = ? ORDER BY created_at ASC, id ASC"
    ))
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(to_dto(&state.pool, &auth.user_id, r).await?);
    }
    Ok(Json(out))
}

/// `POST /api/v1/weight/milestones`
pub async fn create_milestone(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<CreateMilestoneRequest>,
) -> AppResult<Json<MilestoneDto>> {
    Ok(Json(
        create_milestone_internal(&state.pool, &auth.user_id, req).await?,
    ))
}

/// `PUT /api/v1/weight/milestones/{id}`
pub async fn update_milestone(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateMilestoneRequest>,
) -> AppResult<Json<MilestoneDto>> {
    Ok(Json(
        update_milestone_internal(&state.pool, &auth.user_id, &id, req).await?,
    ))
}

/// `DELETE /api/v1/weight/milestones/{id}`
pub async fn delete_milestone(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_milestone_internal(&state.pool, &auth.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

pub(crate) async fn create_milestone_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: CreateMilestoneRequest,
) -> AppResult<MilestoneDto> {
    if let Some(id) = req.id.as_deref() {
        let existing = sqlx::query(&format!(
            "SELECT {COLUMNS} FROM weight_milestones WHERE id = ?"
        ))
        .bind(id)
        .fetch_optional(pool)
        .await?;
        if let Some(r) = existing {
            if r.get::<String, _>("user_id") != user_id {
                return Err(AppError::Conflict(
                    "milestone id already in use".to_string(),
                ));
            }
            return to_dto(pool, user_id, &r).await;
        }
    }
    let label = validate_label(&req.label)?;
    validate_target(req.target_kg)?;
    if let Some(d) = req.target_date.as_deref() {
        validate_iso_date(d)?;
    }
    let start_date = match req.today.as_deref() {
        Some(t) => {
            validate_iso_date(t)?;
            t.to_string()
        }
        None => today_iso(),
    };

    let from_log: Option<f64> = sqlx::query_scalar(
        "SELECT weight_kg FROM weight_logs WHERE user_id = ? AND logged_date <= ? ORDER BY logged_date DESC, created_at DESC, id DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(&start_date)
    .fetch_optional(pool)
    .await?;
    let start_kg = match from_log {
        Some(kg) => kg,
        None => sqlx::query_scalar("SELECT current_weight_kg FROM user_profiles WHERE user_id = ?")
            .bind(user_id)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::BadRequest("log a weigh-in first".to_string()))?,
    };

    let id = req.id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let now = Utc::now().to_rfc3339();
    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO weight_milestones (id, user_id, label, target_kg, start_kg, start_date, target_date, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&id)
    .bind(user_id)
    .bind(&label)
    .bind(req.target_kg)
    .bind(start_kg)
    .bind(&start_date)
    .bind(&req.target_date)
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await?;
    let r = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM weight_milestones WHERE id = ?"
    ))
    .bind(&id)
    .fetch_one(pool)
    .await?;
    if inserted.rows_affected() == 0 && r.get::<String, _>("user_id") != user_id {
        return Err(AppError::Conflict(
            "milestone id already in use".to_string(),
        ));
    }
    to_dto(pool, user_id, &r).await
}

pub(crate) async fn update_milestone_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: UpdateMilestoneRequest,
) -> AppResult<MilestoneDto> {
    let label = req.label.as_deref().map(validate_label).transpose()?;
    if let Some(kg) = req.target_kg {
        validate_target(kg)?;
    }
    if let Some(Some(d)) = &req.target_date {
        validate_iso_date(d)?;
    }
    let result = sqlx::query(
        r#"
        UPDATE weight_milestones
        SET label = COALESCE(?, label),
            target_kg = COALESCE(?, target_kg),
            target_date = CASE WHEN ? THEN ? ELSE target_date END,
            updated_at = ?
        WHERE id = ? AND user_id = ?
        "#,
    )
    .bind(&label)
    .bind(req.target_kg)
    .bind(req.target_date.is_some())
    .bind(req.target_date.flatten())
    .bind(Utc::now().to_rfc3339())
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("milestone not found".to_string()));
    }
    let r = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM weight_milestones WHERE id = ? AND user_id = ?"
    ))
    .bind(id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    to_dto(pool, user_id, &r).await
}

pub(crate) async fn delete_milestone_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let result = sqlx::query("DELETE FROM weight_milestones WHERE id = ? AND user_id = ?")
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("milestone not found".to_string()));
    }
    Ok(())
}
