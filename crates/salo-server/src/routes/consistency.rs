//! Per-day workout status and consistency counts, the calendar year view and the heatmap.

use std::collections::{HashMap, HashSet};

use axum::extract::{Path, Query, State};
use axum::Json;
use salo_core::{
    add_days, consistency_level, habit_period_success, week_start_monday, Dated, HabitPolarity,
    RecurrenceRule,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::diary::validate_iso_date;
use crate::routes::quests::{daily_due, dated_rule, today_iso};
use crate::routes::workouts::{resolve_day_plans, resolve_today, DayPlanDto, TodayQuery};
use crate::AppState;

/// What one date holds for the calendar and the heatmap.
#[derive(Debug, Clone)]
pub(crate) struct DayFacts {
    pub date: String,
    /// Dailies due + 1 if a routine is planned + habits with a success. Zero after `today`.
    pub scheduled: u32,
    /// Dailies done + 1 if a session is done + habits with a success. Zero after `today`.
    pub completed: u32,
    pub level: Option<u8>,
    pub workout_status: Option<String>,
    /// Open to-dos marked urgent and due that day.
    pub urgent_count: i64,
}

/// `done`, `in_progress`, `rest`, `missed` or `scheduled` for a date, or `None` when the day has
/// neither a plan nor a session. `session` is that day's `workout_sessions.status`.
pub(crate) fn workout_status_for_day(
    plan_kind: &str,
    session: Option<&str>,
    date: &str,
    today: &str,
) -> Option<String> {
    let status = match (session, plan_kind) {
        (Some("done"), _) => "done",
        (Some("in_progress"), _) if date >= today => "in_progress",
        (Some("rest"), _) => "rest",
        (_, "rest") => "rest",
        (_, "routine") if date < today => "missed",
        (_, "routine") => "scheduled",
        _ => return None,
    };
    Some(status.to_string())
}

/// Facts for every date in `[from, to]`, with one query per table. Days after `today` carry no
/// counts and no level, but still show their planned workout.
pub(crate) async fn load_day_facts(
    pool: &SqlitePool,
    user_id: &str,
    from: &str,
    to: &str,
    today: &str,
) -> AppResult<Vec<DayFacts>> {
    let plans: Vec<DayPlanDto> = resolve_day_plans(pool, user_id, from, to).await?;

    let sessions: HashMap<String, String> = sqlx::query(
        "SELECT date, status FROM workout_sessions WHERE user_id = ? AND date >= ? AND date <= ?",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|r| (r.get("date"), r.get("status")))
    .collect();

    let mut histories: Vec<Vec<Dated<RecurrenceRule>>> = Vec::new();
    let mut history_index: HashMap<String, usize> = HashMap::new();
    for row in sqlx::query(
        "SELECT h.task_id, h.effective_from, h.recurrence_json
         FROM task_recurrence_history h
         JOIN tasks t ON t.id = h.task_id
         WHERE t.user_id = ? AND t.kind = 'daily'
         ORDER BY h.task_id, h.effective_from",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?
    {
        let Some(rule) = dated_rule(&row) else {
            continue;
        };
        let idx = *history_index.entry(row.get("task_id")).or_insert_with(|| {
            histories.push(Vec::new());
            histories.len() - 1
        });
        histories[idx].push(rule);
    }
    let mut done: HashSet<(String, String)> = HashSet::new();
    for row in sqlx::query(
        "SELECT tc.task_id, tc.completed_date
         FROM task_completions tc
         JOIN tasks t ON t.id = tc.task_id
         WHERE t.user_id = ? AND t.kind = 'daily'
           AND tc.completed_date >= ? AND tc.completed_date <= ?",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?
    {
        done.insert((row.get("task_id"), row.get("completed_date")));
    }

    // Habit id -> polarity, then (habit, date) -> (ups, downs).
    let polarities: HashMap<String, HabitPolarity> =
        sqlx::query("SELECT id, polarity FROM habits WHERE user_id = ?")
            .bind(user_id)
            .fetch_all(pool)
            .await?
            .iter()
            .map(|r| {
                let raw: String = r.get("polarity");
                (
                    r.get("id"),
                    HabitPolarity::parse(&raw).unwrap_or(HabitPolarity::Both),
                )
            })
            .collect();
    let mut habit_days: HashMap<String, Vec<(String, u32, u32)>> = HashMap::new();
    for row in sqlx::query(
        "SELECT habit_id, logged_date,
                SUM(direction = 'up') AS ups, SUM(direction = 'down') AS downs
         FROM habit_logs
         WHERE user_id = ? AND logged_date >= ? AND logged_date <= ?
         GROUP BY habit_id, logged_date",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?
    {
        habit_days.entry(row.get("logged_date")).or_default().push((
            row.get("habit_id"),
            row.get::<i64, _>("ups") as u32,
            row.get::<i64, _>("downs") as u32,
        ));
    }

    let mut urgent: HashMap<String, i64> = HashMap::new();
    for row in sqlx::query(
        "SELECT due_date, COUNT(*) AS n FROM tasks
         WHERE user_id = ? AND kind = 'todo' AND archived = 0 AND completed = 0
           AND priority = 'urgent' AND due_date >= ? AND due_date <= ?
         GROUP BY due_date",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?
    {
        urgent.insert(row.get("due_date"), row.get("n"));
    }

    let task_ids: Vec<&String> = history_index.keys().collect();
    let mut facts = Vec::with_capacity(plans.len());
    for plan in plans {
        let date = plan.date.as_str();
        let session = sessions.get(date).map(String::as_str);
        let (mut scheduled, mut completed) = (0_u32, 0_u32);
        if date <= today {
            for id in &task_ids {
                if daily_due(&histories[history_index[*id]], date) {
                    scheduled += 1;
                    if done.contains(&((*id).clone(), date.to_string())) {
                        completed += 1;
                    }
                }
            }
            if plan.kind == "routine" {
                scheduled += 1;
            }
            if session == Some("done") {
                completed += 1;
            }
            for (habit_id, ups, downs) in habit_days.get(date).into_iter().flatten() {
                let polarity = polarities.get(habit_id).copied();
                if polarity.is_some_and(|p| *ups > 0 && habit_period_success(p, *ups, *downs)) {
                    scheduled += 1;
                    completed += 1;
                }
            }
        }
        facts.push(DayFacts {
            level: if date <= today {
                consistency_level(scheduled, completed)
            } else {
                None
            },
            workout_status: workout_status_for_day(&plan.kind, session, date, today),
            urgent_count: urgent.get(date).copied().unwrap_or(0),
            scheduled,
            completed,
            date: plan.date,
        });
    }
    Ok(facts)
}

#[derive(Debug, Serialize)]
pub struct YearDayDto {
    pub date: String,
    pub level: Option<u8>,
    pub workout_status: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CalendarYearResponse {
    pub year: i32,
    pub days: Vec<YearDayDto>,
}

/// `GET /api/v1/calendar/year/{year}?today=`
pub async fn get_calendar_year(
    State(state): State<AppState>,
    user: AuthUser,
    Path(year): Path<i32>,
    Query(q): Query<TodayQuery>,
) -> AppResult<Json<CalendarYearResponse>> {
    if !(1970..=2100).contains(&year) {
        return Err(AppError::BadRequest("invalid calendar year".to_string()));
    }
    let today = resolve_today(q.today.as_deref())?;
    let facts = load_day_facts(
        &state.pool,
        &user.user_id,
        &format!("{year:04}-01-01"),
        &format!("{year:04}-12-31"),
        &today,
    )
    .await?;
    Ok(Json(CalendarYearResponse {
        year,
        days: facts
            .into_iter()
            .map(|f| YearDayDto {
                date: f.date,
                level: f.level,
                workout_status: f.workout_status,
            })
            .collect(),
    }))
}

#[derive(Debug, Deserialize)]
pub struct ConsistencyQuery {
    pub end: Option<String>,
    pub weeks: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct ConsistencyDayDto {
    pub date: String,
    pub scheduled: u32,
    pub completed: u32,
    pub level: Option<u8>,
}

#[derive(Debug, Serialize)]
pub struct ConsistencySummary {
    pub active_days: u32,
    pub current_streak: u32,
    pub best_streak: u32,
    pub completion_pct: f64,
}

#[derive(Debug, Serialize)]
pub struct ConsistencyResponse {
    pub start: String,
    pub end: String,
    pub days: Vec<ConsistencyDayDto>,
    pub summary: ConsistencySummary,
}

/// Active-day runs over the days on or before `end`. A day with no level neither breaks nor
/// extends a run; a level-0 day breaks it, except `end` itself while the day is still open.
fn summarize(days: &[ConsistencyDayDto], end: &str) -> ConsistencySummary {
    let counted: Vec<&ConsistencyDayDto> = days.iter().filter(|d| d.date.as_str() <= end).collect();
    let active = |d: &&ConsistencyDayDto| d.level.is_some_and(|l| l >= 1);

    let (mut run, mut best) = (0_u32, 0_u32);
    for d in &counted {
        match d.level {
            None => {}
            Some(l) if l >= 1 => {
                run += 1;
                best = best.max(run);
            }
            Some(_) => run = 0,
        }
    }
    let mut current = 0_u32;
    for d in counted.iter().rev() {
        match d.level {
            None => {}
            Some(l) if l >= 1 => current += 1,
            Some(_) if d.date == end => {}
            Some(_) => break,
        }
    }
    // Same denominator as `consistency_level`, so unplanned sessions cannot push it past 100.
    let scheduled: u32 = counted.iter().map(|d| d.scheduled.max(d.completed)).sum();
    let completed: u32 = counted.iter().map(|d| d.completed).sum();
    let completion_pct = if scheduled == 0 {
        0.0
    } else {
        (1000.0 * f64::from(completed) / f64::from(scheduled)).round() / 10.0
    };
    ConsistencySummary {
        active_days: counted.iter().filter(|d| active(d)).count() as u32,
        current_streak: current,
        best_streak: best,
        completion_pct,
    }
}

/// `GET /api/v1/consistency?end=&weeks=12`
pub async fn get_consistency(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ConsistencyQuery>,
) -> AppResult<Json<ConsistencyResponse>> {
    let end = match q.end.as_deref() {
        Some(raw) => {
            validate_iso_date(raw)?;
            raw.to_string()
        }
        None => today_iso(),
    };
    let weeks = q.weeks.unwrap_or(12);
    if !(1..=53).contains(&weeks) {
        return Err(AppError::BadRequest("weeks must be 1..=53".to_string()));
    }
    let bad = || AppError::BadRequest("invalid consistency window".to_string());
    let start = week_start_monday(&end)
        .and_then(|monday| add_days(&monday, -7 * i64::from(weeks - 1)))
        .ok_or_else(bad)?;
    let last = add_days(&start, 7 * i64::from(weeks) - 1).ok_or_else(bad)?;

    let facts = load_day_facts(&state.pool, &user.user_id, &start, &last, &end).await?;
    let days: Vec<ConsistencyDayDto> = facts
        .into_iter()
        .map(|f| ConsistencyDayDto {
            date: f.date,
            scheduled: f.scheduled,
            completed: f.completed,
            level: f.level,
        })
        .collect();
    let summary = summarize(&days, &end);
    Ok(Json(ConsistencyResponse {
        start,
        end,
        days,
        summary,
    }))
}

#[cfg(test)]
mod tests {
    use super::workout_status_for_day as status;

    #[test]
    fn session_statuses_shape_the_workout_status() {
        let today = "2026-12-16";
        assert_eq!(
            status("none", Some("rest"), "2026-12-10", today).as_deref(),
            Some("rest")
        );
        assert_eq!(
            status("routine", Some("not_started"), "2026-12-10", today).as_deref(),
            Some("missed")
        );
        assert_eq!(
            status("none", Some("not_started"), "2026-12-10", today),
            None
        );
        assert_eq!(
            status("routine", Some("in_progress"), "2026-12-10", today).as_deref(),
            Some("missed")
        );
        assert_eq!(
            status("routine", Some("in_progress"), today, today).as_deref(),
            Some("in_progress")
        );
    }
}
