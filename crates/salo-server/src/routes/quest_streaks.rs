//! Streaks and reset-period counts for habits and dailies, computed from their logs.

use std::collections::{BTreeMap, HashSet};

use salo_core::{
    add_days, days_between, habit_period_success, period_start, streak_from_outcomes, Dated,
    HabitPolarity, Outcome, RecurrenceRule, ResetFrequency,
};

use crate::routes::quests::daily_due;

/// A daily's streak as of `date` over the days its history schedules, from its first rule on.
/// A completed day is a success, an earlier open day a miss, and `date` itself still pending.
pub(crate) fn daily_streak(
    history: &[Dated<RecurrenceRule>],
    done: Option<&HashSet<String>>,
    date: &str,
    protection: bool,
) -> u32 {
    let Some(first) = history.iter().map(|h| h.effective_from.as_str()).min() else {
        return 0;
    };
    let Some(span) = days_between(first, date) else {
        return 0;
    };
    let mut outcomes = Vec::new();
    for offset in 0..=span {
        let Some(day) = add_days(first, offset) else {
            break;
        };
        if !daily_due(history, &day) {
            continue;
        }
        outcomes.push(if done.is_some_and(|d| d.contains(&day)) {
            Outcome::Success
        } else if offset < span {
            Outcome::Miss
        } else {
            Outcome::Pending
        });
    }
    streak_from_outcomes(&outcomes, protection)
}

fn next_period_start(start: &str, freq: ResetFrequency) -> Option<String> {
    let step = match freq {
        ResetFrequency::Daily => 1,
        ResetFrequency::Weekly => 7,
        // From the 1st of a month, 31 days always lands in the next month.
        ResetFrequency::Monthly => 31,
    };
    period_start(&add_days(start, step)?, freq)
}

/// A habit's log counts for one day: `(logged_date, ups, downs)`.
pub(crate) type DayLog = (String, u32, u32);

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct HabitProgress {
    pub streak: u32,
    pub period_up: u32,
    pub period_down: u32,
}

/// A habit's streak and current-period counts as of `date`. Periods run from the one holding
/// the earlier of `created_date` and the first log to the one holding `date`. A finished period
/// succeeds or misses by polarity; the current one succeeds once it has an up that makes it a
/// success, misses once a down makes it a failure, and is pending otherwise.
pub(crate) fn habit_progress(
    polarity: HabitPolarity,
    freq: ResetFrequency,
    protection: bool,
    created_date: &str,
    logs: &[DayLog],
    date: &str,
) -> HabitProgress {
    let Some(current) = period_start(date, freq) else {
        return HabitProgress::default();
    };
    let mut by_period: BTreeMap<String, (u32, u32)> = BTreeMap::new();
    for (day, ups, downs) in logs {
        if let Some(start) = period_start(day, freq) {
            let counts = by_period.entry(start).or_default();
            counts.0 += ups;
            counts.1 += downs;
        }
    }
    let (period_up, period_down) = by_period.get(&current).copied().unwrap_or_default();

    let first = period_start(created_date, freq)
        .into_iter()
        .chain(by_period.keys().next().cloned())
        .min();
    let mut outcomes = Vec::new();
    if let Some(mut period) = first {
        while period < current {
            let (ups, downs) = by_period.get(&period).copied().unwrap_or_default();
            outcomes.push(if habit_period_success(polarity, ups, downs) {
                Outcome::Success
            } else {
                Outcome::Miss
            });
            match next_period_start(&period, freq) {
                Some(next) => period = next,
                None => break,
            }
        }
        if period == current {
            let success = habit_period_success(polarity, period_up, period_down);
            outcomes.push(if period_up > 0 && success {
                Outcome::Success
            } else if period_down > 0 && !success {
                Outcome::Miss
            } else {
                Outcome::Pending
            });
        }
    }
    HabitProgress {
        streak: streak_from_outcomes(&outcomes, protection),
        period_up,
        period_down,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(date: &str, ups: u32, downs: u32) -> DayLog {
        (date.to_string(), ups, downs)
    }

    #[test]
    fn period_steps_cross_month_and_year_ends() {
        assert_eq!(
            next_period_start("2026-12-31", ResetFrequency::Daily).unwrap(),
            "2027-01-01"
        );
        assert_eq!(
            next_period_start("2026-12-28", ResetFrequency::Weekly).unwrap(),
            "2027-01-04"
        );
        assert_eq!(
            next_period_start("2026-12-01", ResetFrequency::Monthly).unwrap(),
            "2027-01-01"
        );
        assert_eq!(
            next_period_start("2027-01-01", ResetFrequency::Monthly).unwrap(),
            "2027-02-01"
        );
        assert_eq!(
            next_period_start("2027-02-01", ResetFrequency::Monthly).unwrap(),
            "2027-03-01"
        );
    }

    #[test]
    fn monthly_habit_counts_finished_and_current_months() {
        let logs = [day("2026-10-20", 1, 0), day("2026-12-03", 1, 0)];
        let progress = |protection| {
            habit_progress(
                HabitPolarity::Positive,
                ResetFrequency::Monthly,
                protection,
                "2026-10-15",
                &logs,
                "2026-12-16",
            )
        };
        // October succeeds, November misses, December already has its up.
        assert_eq!(
            progress(false),
            HabitProgress {
                streak: 1,
                period_up: 1,
                period_down: 0
            }
        );
        assert_eq!(progress(true).streak, 2);
    }

    #[test]
    fn habit_before_its_first_period_has_no_streak() {
        let progress = habit_progress(
            HabitPolarity::Negative,
            ResetFrequency::Daily,
            false,
            "2026-12-16",
            &[],
            "2026-12-10",
        );
        assert_eq!(progress, HabitProgress::default());
    }

    #[test]
    fn daily_streak_skips_unscheduled_days() {
        let history = vec![Dated {
            effective_from: "2026-12-14".to_string(),
            value: RecurrenceRule::Weekdays {
                days: vec![1, 2, 3, 4, 5],
            },
        }];
        let done: HashSet<String> = [
            "2026-12-14",
            "2026-12-15",
            "2026-12-16",
            "2026-12-17",
            "2026-12-18",
        ]
        .iter()
        .map(|d| d.to_string())
        .collect();
        // Mon–Fri done, the weekend is not scheduled, and Monday the 21st is still pending.
        assert_eq!(daily_streak(&history, Some(&done), "2026-12-21", false), 5);
        // Tuesday the 22nd: Monday was missed.
        assert_eq!(daily_streak(&history, Some(&done), "2026-12-22", false), 0);
        assert_eq!(daily_streak(&history, Some(&done), "2026-12-13", false), 0);
        assert_eq!(daily_streak(&[], Some(&done), "2026-12-21", false), 0);
    }
}
