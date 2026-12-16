//! Hero tab: the weekly boss and the evening recap with its once-a-day "rest by the hearth".

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::Utc;
use salo_core::{add_days, week_start_monday, RewardKind, RpgDeltaResult, BOSS_ROSTER};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::ledger;
use crate::routes::consistency::load_day_facts;
use crate::routes::diary::{effective_goal, load_targets_for_date, validate_iso_date};
use crate::routes::profile::load_profile;
use crate::routes::quests::today_iso;
use crate::AppState;

const NOTE_MAX_CHARS: usize = 280;

#[derive(Debug, Serialize)]
pub struct BadgeDto {
    pub badge_key: String,
    pub badge_name: String,
    pub week_start: String,
    pub earned_at: String,
}

#[derive(Debug, Serialize)]
pub struct BossStatusDto {
    pub week_start: String,
    pub boss_key: String,
    pub name: String,
    pub max_hp: i64,
    pub damage: i64,
    pub hp_remaining: i64,
    pub defeated_at: Option<String>,
    pub reward_coins: i64,
    pub badge_key: String,
    pub badge_name: String,
    pub badges: Vec<BadgeDto>,
}

#[derive(Debug, Serialize)]
pub struct RecapDto {
    pub date: String,
    pub kcal: f64,
    pub target_kcal: f64,
    pub workout_status: String,
    pub quests_completed: i64,
    pub boss_damage: i64,
    pub xp_earned: i64,
    pub note: Option<String>,
    pub hearth_claimed: bool,
}

#[derive(Debug, Serialize)]
pub struct HearthResponse {
    pub recap: RecapDto,
    pub rpg: Option<RpgDeltaResult>,
}

#[derive(Debug, Deserialize)]
pub struct BossQuery {
    pub date: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TodayQuery {
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRecapRequest {
    pub note: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct HearthRequest {
    pub today: Option<String>,
}

fn resolve_today(today: Option<String>) -> AppResult<String> {
    match today {
        Some(t) => {
            validate_iso_date(&t)?;
            Ok(t)
        }
        None => Ok(today_iso()),
    }
}

/// `GET /api/v1/hero/boss?date=`
pub async fn get_boss(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<BossQuery>,
) -> AppResult<Json<BossStatusDto>> {
    let date = resolve_today(q.date)?;
    Ok(Json(boss_status(&state.pool, &user.user_id, &date).await?))
}

async fn boss_status(pool: &SqlitePool, user_id: &str, date: &str) -> AppResult<BossStatusDto> {
    let week_start = week_start_monday(date)
        .ok_or_else(|| AppError::BadRequest(format!("invalid date '{date}'")))?;
    let (boss_key, max_hp, defeated_at) =
        ledger::ensure_week_boss(pool, user_id, &week_start).await?;
    let damage = ledger::week_damage(pool, user_id, &week_start)
        .await?
        .min(max_hp);
    let boss = BOSS_ROSTER
        .iter()
        .find(|b| b.key == boss_key)
        .unwrap_or_else(|| salo_core::boss_for_week(&week_start));

    let rows = sqlx::query(
        "SELECT badge_key, week_start, earned_at FROM boss_badges WHERE user_id = ? ORDER BY week_start DESC",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    let badges = rows
        .iter()
        .map(|r| {
            let badge_key: String = r.get("badge_key");
            let badge_name = BOSS_ROSTER
                .iter()
                .find(|b| b.badge_key == badge_key)
                .map(|b| b.badge_name.to_string())
                .unwrap_or_else(|| badge_key.clone());
            BadgeDto {
                badge_key,
                badge_name,
                week_start: r.get("week_start"),
                earned_at: r.get("earned_at"),
            }
        })
        .collect();

    Ok(BossStatusDto {
        week_start,
        boss_key,
        name: boss.name.to_string(),
        max_hp,
        damage,
        hp_remaining: max_hp - damage,
        defeated_at,
        reward_coins: salo_core::reward_values(RewardKind::BossReward, false).coins,
        badge_key: boss.badge_key.to_string(),
        badge_name: boss.badge_name.to_string(),
        badges,
    })
}

/// `GET /api/v1/hero/recap/{date}?today=`
pub async fn get_recap(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
    Query(q): Query<TodayQuery>,
) -> AppResult<Json<RecapDto>> {
    validate_iso_date(&date)?;
    let today = resolve_today(q.today)?;
    Ok(Json(
        build_recap(&state.pool, &user.user_id, &date, &today).await?,
    ))
}

async fn build_recap(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
    today: &str,
) -> AppResult<RecapDto> {
    let kcal: f64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(snapshot_kcal), 0.0) FROM diary_entries WHERE user_id = ? AND logged_date = ? AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(date)
    .fetch_one(pool)
    .await?;

    let profile = load_profile(pool, user_id).await?;
    let targets = load_targets_for_date(pool, user_id, date, profile.as_ref()).await?;
    let target_kcal = match &profile {
        Some(p) => {
            let exercise_kcal: f64 = sqlx::query_scalar(
                "SELECT COALESCE(SUM(calories_burned), 0.0) FROM exercise_entries WHERE user_id = ? AND logged_date = ? AND deleted_at IS NULL",
            )
            .bind(user_id)
            .bind(date)
            .fetch_one(pool)
            .await?;
            effective_goal(
                targets.as_ref(),
                p.include_exercise_in_budget,
                exercise_kcal,
            )
        }
        None => 0.0,
    };

    let workout_status = load_day_facts(pool, user_id, date, date, today)
        .await?
        .into_iter()
        .next()
        .and_then(|f| f.workout_status)
        .unwrap_or_else(|| "none".to_string());

    // Dailies by completion date, to-dos by the date their reward event carries (the date the
    // toggle was sent with), habit `+` logs by logged date.
    let quests_completed: i64 = sqlx::query_scalar(
        r#"
        SELECT
          (SELECT COUNT(*) FROM task_completions c JOIN tasks t ON t.id = c.task_id
            WHERE t.user_id = ?1 AND c.completed_date = ?2)
        + (SELECT COUNT(*) FROM reward_events
            WHERE user_id = ?1 AND kind = 'todo' AND occurred_on = ?2 AND reversed_at IS NULL)
        + (SELECT COUNT(*) FROM habit_logs
            WHERE user_id = ?1 AND direction = 'up' AND logged_date = ?2)
        "#,
    )
    .bind(user_id)
    .bind(date)
    .fetch_one(pool)
    .await?;

    let (xp_earned, boss_damage) = ledger::day_totals(pool, user_id, date).await?;

    let note: Option<String> =
        sqlx::query_scalar("SELECT note FROM daily_recaps WHERE user_id = ? AND date = ?")
            .bind(user_id)
            .bind(date)
            .fetch_optional(pool)
            .await?
            .flatten();
    let hearth_claimed: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reward_events WHERE user_id = ? AND event_key = ? AND reversed_at IS NULL",
    )
    .bind(user_id)
    .bind(ledger::event_key(RewardKind::Hearth, date))
    .fetch_one(pool)
    .await?;

    Ok(RecapDto {
        date: date.to_string(),
        kcal,
        target_kcal,
        workout_status,
        quests_completed,
        boss_damage,
        xp_earned,
        note,
        hearth_claimed: hearth_claimed > 0,
    })
}

/// `PUT /api/v1/hero/recap/{date}`
pub async fn put_recap(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
    Query(q): Query<TodayQuery>,
    Json(req): Json<UpdateRecapRequest>,
) -> AppResult<Json<RecapDto>> {
    let today = resolve_today(q.today)?;
    put_recap_note_internal(&state.pool, &user.user_id, &date, req.note).await?;
    Ok(Json(
        build_recap(&state.pool, &user.user_id, &date, &today).await?,
    ))
}

/// Saves the day's note, trimmed; blank clears it. At most 280 characters.
pub(crate) async fn put_recap_note_internal(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
    note: Option<String>,
) -> AppResult<()> {
    validate_iso_date(date)?;
    let note = note.map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    if note
        .as_ref()
        .is_some_and(|n| n.chars().count() > NOTE_MAX_CHARS)
    {
        return Err(AppError::BadRequest(format!(
            "note must be at most {NOTE_MAX_CHARS} characters"
        )));
    }
    sqlx::query(
        r#"
        INSERT INTO daily_recaps (user_id, date, note, updated_at) VALUES (?, ?, ?, ?)
        ON CONFLICT(user_id, date) DO UPDATE SET note = excluded.note, updated_at = excluded.updated_at
        "#,
    )
    .bind(user_id)
    .bind(date)
    .bind(&note)
    .bind(Utc::now().to_rfc3339())
    .execute(pool)
    .await?;
    Ok(())
}

/// `POST /api/v1/hero/recap/{date}/hearth`
pub async fn post_hearth(
    State(state): State<AppState>,
    user: AuthUser,
    Path(date): Path<String>,
    Query(q): Query<TodayQuery>,
    body: Option<Json<HearthRequest>>,
) -> AppResult<Json<HearthResponse>> {
    let today = body.and_then(|Json(b)| b.today).or(q.today);
    let today = resolve_today(today)?;
    Ok(Json(
        claim_hearth_internal(&state.pool, &user.user_id, &date, &today).await?,
    ))
}

/// Rests by the hearth for `date` (today or yesterday only), once per date.
pub(crate) async fn claim_hearth_internal(
    pool: &SqlitePool,
    user_id: &str,
    date: &str,
    today: &str,
) -> AppResult<HearthResponse> {
    validate_iso_date(date)?;
    let yesterday = add_days(today, -1)
        .ok_or_else(|| AppError::BadRequest(format!("invalid date '{today}'")))?;
    if date != today && date != yesterday {
        return Err(AppError::BadRequest(
            "the hearth is only lit for today".to_string(),
        ));
    }

    let rpg = ledger::award(pool, user_id, RewardKind::Hearth, date, date).await?;
    if rpg.is_some() {
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO daily_recaps (user_id, date, hearth_claimed_at, updated_at) VALUES (?, ?, ?, ?)
            ON CONFLICT(user_id, date) DO UPDATE
            SET hearth_claimed_at = excluded.hearth_claimed_at, updated_at = excluded.updated_at
            "#,
        )
        .bind(user_id)
        .bind(date)
        .bind(&now)
        .bind(&now)
        .execute(pool)
        .await?;
    }
    Ok(HearthResponse {
        recap: build_recap(pool, user_id, date, today).await?,
        rpg,
    })
}
