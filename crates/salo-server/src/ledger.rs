//! The reward ledger: every XP, gold, HP and boss-damage grant is one event, idempotent per key.
//! Every reward path must go through [`award`] and [`reverse`].
//!
//! An event row stores what it actually applied (nominal XP and gold, the HP it really moved,
//! the boss damage that counted), so a reversal takes back exactly that. Level-up bonus coins
//! and a level-up's full heal belong to the level, not to the event, and are never taken back.

use chrono::Utc;
use salo_core::{
    add_days, apply_reward_values, boss_for_week, daily_cap, reverse_reward_values, reward_values,
    week_start_monday, xp_for_next_level, RewardKind, RewardValues, RpgDeltaResult, BOSS_MAX_HP,
    BOSS_ROSTER,
};
use sqlx::{Row, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::routes::hero::ensure_rpg_profile;

/// Takes SQLite's write lock up front so key, cap and boss checks cannot race another award.
const BEGIN_WRITE: &str = "BEGIN IMMEDIATE";

/// `"{kind_snake}:{source}"`, e.g. `todo:<id>`, `daily:<id>:<date>`, `fuel_goal:<date>`.
pub fn event_key(kind: RewardKind, source: &str) -> String {
    format!("{}:{source}", kind_name(kind))
}

/// Grants `kind` for `source` on `occurred_on` (`YYYY-MM-DD`). `None` when an active event with
/// this key exists or the kind's daily cap for `occurred_on` is reached. A reversed event with
/// the key is re-activated and re-applied. A blow that defeats the week's boss also grants the
/// boss reward, folded into the returned delta.
pub async fn award(
    pool: &SqlitePool,
    user_id: &str,
    kind: RewardKind,
    source: &str,
    occurred_on: &str,
) -> AppResult<Option<RpgDeltaResult>> {
    let week_start = week_start_monday(occurred_on)
        .ok_or_else(|| AppError::BadRequest(format!("invalid date '{occurred_on}'")))?;
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let key = event_key(kind, source);
    let Some((delta, boss_damage)) =
        grant(&mut tx, user_id, kind, &key, occurred_on, &week_start).await?
    else {
        return Ok(None);
    };
    let delta = if boss_damage > 0 {
        match check_boss_defeat(&mut tx, user_id, &week_start, occurred_on).await? {
            Some(boss_reward) => combine(delta, boss_reward),
            None => delta,
        }
    } else {
        delta
    };
    tx.commit().await?;
    Ok(Some(delta))
}

/// Takes back the active event for `kind`/`source` using its stored values. `None` when there
/// is no active event. A boss defeated earlier stays defeated.
pub async fn reverse(
    pool: &SqlitePool,
    user_id: &str,
    kind: RewardKind,
    source: &str,
) -> AppResult<Option<RpgDeltaResult>> {
    let mut tx = pool.begin_with(BEGIN_WRITE).await?;
    let Some(event) = sqlx::query(
        r#"
        SELECT id, xp, coins, hp, boss_damage FROM reward_events
        WHERE user_id = ? AND event_key = ? AND reversed_at IS NULL
        "#,
    )
    .bind(user_id)
    .bind(event_key(kind, source))
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(None);
    };
    let applied = RewardValues {
        xp: event.get("xp"),
        coins: event.get("coins"),
        hp: event.get("hp"),
        boss_damage: event.get("boss_damage"),
    };

    let p = load_profile(&mut tx, user_id).await?;
    let delta = reverse_reward_values(p.level, p.xp, p.coins, p.hp, p.max_hp, &applied);
    save_profile(&mut tx, user_id, &delta).await?;
    sqlx::query("UPDATE reward_events SET reversed_at = ? WHERE id = ?")
        .bind(Utc::now().to_rfc3339())
        .bind(event.get::<String, _>("id"))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(delta))
}

/// The current profile with zero deltas, for responses whose `rpg` is not optional.
pub async fn zero_delta(pool: &SqlitePool, user_id: &str) -> AppResult<RpgDeltaResult> {
    let mut conn = pool.acquire().await?;
    let p = load_profile(&mut conn, user_id).await?;
    Ok(RpgDeltaResult {
        level: p.level,
        xp: p.xp,
        xp_to_next: xp_for_next_level(p.level),
        coins: p.coins,
        hp: p.hp,
        max_hp: p.max_hp,
        xp_delta: 0,
        coins_delta: 0,
        hp_delta: 0,
        leveled_up: false,
        levels_gained: 0,
    })
}

/// `(xp, boss_damage)` of the active events dated `date`.
pub async fn day_totals(pool: &SqlitePool, user_id: &str, date: &str) -> AppResult<(i64, i64)> {
    let row = sqlx::query(
        r#"
        SELECT COALESCE(SUM(xp), 0) AS xp, COALESCE(SUM(boss_damage), 0) AS boss_damage
        FROM reward_events
        WHERE user_id = ? AND occurred_on = ? AND reversed_at IS NULL
        "#,
    )
    .bind(user_id)
    .bind(date)
    .fetch_one(pool)
    .await?;
    Ok((row.get("xp"), row.get("boss_damage")))
}

/// `(boss_key, max_hp, defeated_at)` of the boss for the week holding `week_start` (normalised
/// to its Monday), created on first use.
pub async fn ensure_week_boss(
    pool: &SqlitePool,
    user_id: &str,
    week_start: &str,
) -> AppResult<(String, i64, Option<String>)> {
    let mut conn = pool.acquire().await?;
    ensure_week_boss_on(&mut conn, user_id, week_start).await
}

/// Boss damage of the active events dated in the Monday–Sunday week from `week_start`.
pub async fn week_damage(pool: &SqlitePool, user_id: &str, week_start: &str) -> AppResult<i64> {
    let mut conn = pool.acquire().await?;
    week_damage_on(&mut conn, user_id, week_start).await
}

struct Profile {
    level: i64,
    xp: i64,
    coins: i64,
    hp: i64,
    max_hp: i64,
    hp_penalty_enabled: bool,
}

fn kind_name(kind: RewardKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .expect("RewardKind serializes to its snake_case name")
}

/// Inserts or re-activates the event and applies it. Returns the delta and the boss damage
/// that counted (0 once the week's boss is defeated).
async fn grant(
    conn: &mut SqliteConnection,
    user_id: &str,
    kind: RewardKind,
    key: &str,
    occurred_on: &str,
    week_start: &str,
) -> AppResult<Option<(RpgDeltaResult, i64)>> {
    let existing = sqlx::query(
        "SELECT id, reversed_at FROM reward_events WHERE user_id = ? AND event_key = ?",
    )
    .bind(user_id)
    .bind(key)
    .fetch_optional(&mut *conn)
    .await?;
    let reversed_id = match existing {
        Some(row) if row.get::<Option<String>, _>("reversed_at").is_none() => return Ok(None),
        Some(row) => Some(row.get::<String, _>("id")),
        None => None,
    };

    let kind_name = kind_name(kind);
    if let Some(cap) = daily_cap(kind) {
        let active: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*) FROM reward_events
            WHERE user_id = ? AND kind = ? AND occurred_on = ? AND reversed_at IS NULL
            "#,
        )
        .bind(user_id)
        .bind(&kind_name)
        .bind(occurred_on)
        .fetch_one(&mut *conn)
        .await?;
        if active >= cap {
            return Ok(None);
        }
    }

    let p = load_profile(conn, user_id).await?;
    let mut values = reward_values(kind, p.hp_penalty_enabled);
    if values.boss_damage > 0 {
        let (_, _, defeated_at) = ensure_week_boss_on(conn, user_id, week_start).await?;
        if defeated_at.is_some() {
            values.boss_damage = 0;
        }
    }
    let delta = apply_reward_values(p.level, p.xp, p.coins, p.hp, p.max_hp, &values);
    let hp_unchanged = RewardValues { hp: 0, ..values };
    let applied_hp =
        delta.hp - apply_reward_values(p.level, p.xp, p.coins, p.hp, p.max_hp, &hp_unchanged).hp;
    save_profile(conn, user_id, &delta).await?;

    let query = match reversed_id {
        Some(id) => sqlx::query(
            r#"
            UPDATE reward_events
            SET occurred_on = ?, xp = ?, coins = ?, hp = ?, boss_damage = ?, reversed_at = NULL
            WHERE id = ?
            "#,
        )
        .bind(occurred_on)
        .bind(values.xp)
        .bind(values.coins)
        .bind(applied_hp)
        .bind(values.boss_damage)
        .bind(id),
        None => sqlx::query(
            r#"
            INSERT INTO reward_events
                (id, user_id, event_key, kind, occurred_on, xp, coins, hp, boss_damage, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(user_id)
        .bind(key)
        .bind(&kind_name)
        .bind(occurred_on)
        .bind(values.xp)
        .bind(values.coins)
        .bind(applied_hp)
        .bind(values.boss_damage)
        .bind(Utc::now().to_rfc3339()),
    };
    query.execute(&mut *conn).await?;
    Ok(Some((delta, values.boss_damage)))
}

/// Defeats the week's boss once its damage reaches `max_hp`: marks it, adds the badge and grants
/// the boss reward (dated `occurred_on`, the day of the defeating blow).
async fn check_boss_defeat(
    conn: &mut SqliteConnection,
    user_id: &str,
    week_start: &str,
    occurred_on: &str,
) -> AppResult<Option<RpgDeltaResult>> {
    let (boss_key, max_hp, defeated_at) = ensure_week_boss_on(conn, user_id, week_start).await?;
    if defeated_at.is_some() || week_damage_on(conn, user_id, week_start).await? < max_hp {
        return Ok(None);
    }

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "UPDATE weekly_bosses SET defeated_at = ? WHERE user_id = ? AND week_start = ? AND defeated_at IS NULL",
    )
    .bind(&now)
    .bind(user_id)
    .bind(week_start)
    .execute(&mut *conn)
    .await?;
    let boss = BOSS_ROSTER
        .iter()
        .find(|b| b.key == boss_key)
        .unwrap_or_else(|| boss_for_week(week_start));
    sqlx::query(
        "INSERT OR IGNORE INTO boss_badges (user_id, week_start, badge_key, earned_at) VALUES (?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(week_start)
    .bind(boss.badge_key)
    .bind(&now)
    .execute(&mut *conn)
    .await?;

    let key = event_key(RewardKind::BossReward, week_start);
    let reward = grant(
        conn,
        user_id,
        RewardKind::BossReward,
        &key,
        occurred_on,
        week_start,
    )
    .await?;
    Ok(reward.map(|(delta, _)| delta))
}

/// The Monday of the week holding `date`, so no caller can key a boss row by a mid-week date.
fn monday_of(date: &str) -> AppResult<String> {
    week_start_monday(date).ok_or_else(|| AppError::BadRequest(format!("invalid date '{date}'")))
}

async fn ensure_week_boss_on(
    conn: &mut SqliteConnection,
    user_id: &str,
    week_start: &str,
) -> AppResult<(String, i64, Option<String>)> {
    let week_start = monday_of(week_start)?;
    let week_start = week_start.as_str();
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO weekly_bosses (user_id, week_start, boss_key, max_hp)
        VALUES (?, ?, ?, ?)
        "#,
    )
    .bind(user_id)
    .bind(week_start)
    .bind(boss_for_week(week_start).key)
    .bind(BOSS_MAX_HP)
    .execute(&mut *conn)
    .await?;
    let row = sqlx::query(
        "SELECT boss_key, max_hp, defeated_at FROM weekly_bosses WHERE user_id = ? AND week_start = ?",
    )
    .bind(user_id)
    .bind(week_start)
    .fetch_one(&mut *conn)
    .await?;
    Ok((
        row.get("boss_key"),
        row.get("max_hp"),
        row.get("defeated_at"),
    ))
}

async fn week_damage_on(
    conn: &mut SqliteConnection,
    user_id: &str,
    week_start: &str,
) -> AppResult<i64> {
    let week_start = monday_of(week_start)?;
    let week_start = week_start.as_str();
    let week_end = add_days(week_start, 6)
        .ok_or_else(|| AppError::BadRequest(format!("invalid week start '{week_start}'")))?;
    let damage = sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(boss_damage), 0) FROM reward_events
        WHERE user_id = ? AND occurred_on BETWEEN ? AND ? AND reversed_at IS NULL
        "#,
    )
    .bind(user_id)
    .bind(week_start)
    .bind(week_end)
    .fetch_one(&mut *conn)
    .await?;
    Ok(damage)
}

async fn load_profile(conn: &mut SqliteConnection, user_id: &str) -> AppResult<Profile> {
    ensure_rpg_profile(&mut *conn, user_id).await?;
    let row = sqlx::query(
        "SELECT level, xp, coins, hp, max_hp, enable_hp_penalty FROM rpg_profiles WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_one(&mut *conn)
    .await?;
    Ok(Profile {
        level: row.get("level"),
        xp: row.get("xp"),
        coins: row.get("coins"),
        hp: row.get("hp"),
        max_hp: row.get("max_hp"),
        hp_penalty_enabled: row.get::<i64, _>("enable_hp_penalty") != 0,
    })
}

async fn save_profile(
    conn: &mut SqliteConnection,
    user_id: &str,
    r: &RpgDeltaResult,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE rpg_profiles SET level = ?, xp = ?, coins = ?, hp = ?, updated_at = ? WHERE user_id = ?",
    )
    .bind(r.level)
    .bind(r.xp)
    .bind(r.coins)
    .bind(r.hp)
    .bind(Utc::now().to_rfc3339())
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// One delta for two grants applied in sequence: final state from `then`, summed changes.
fn combine(first: RpgDeltaResult, then: RpgDeltaResult) -> RpgDeltaResult {
    RpgDeltaResult {
        xp_delta: first.xp_delta + then.xp_delta,
        coins_delta: first.coins_delta + then.coins_delta,
        hp_delta: first.hp_delta + then.hp_delta,
        leveled_up: first.leveled_up || then.leveled_up,
        levels_gained: first.levels_gained + then.levels_gained,
        ..then
    }
}
