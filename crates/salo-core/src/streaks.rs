//! Habit streak, reset-period, and consistency-level rules.

use serde::{Deserialize, Serialize};

use crate::rpg::{parse_ymd, HabitPolarity};
use crate::schedule::{add_days, week_start_monday};

/// How often a habit's progress resets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetFrequency {
    Daily,
    Weekly,
    Monthly,
}

/// The result of one finished (or still running) period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Success,
    Miss,
    /// The current, unfinished period: neither breaks nor extends a streak.
    Pending,
}

/// Consecutive successful periods a streak protection charge needs to come back.
const PROTECTION_RECHARGE_SUCCESSES: u32 = 7;

/// Computes the current streak from period outcomes ordered oldest to newest.
///
/// With `protection`, the streak starts with one charge. A miss while charged keeps
/// the streak and spends the charge; the charge returns after
/// [`PROTECTION_RECHARGE_SUCCESSES`] consecutive successes.
pub fn streak_from_outcomes(outcomes: &[Outcome], protection: bool) -> u32 {
    let mut streak = 0u32;
    let mut charged = protection;
    let mut consecutive = 0u32;
    for outcome in outcomes {
        match outcome {
            Outcome::Pending => {}
            Outcome::Success => {
                streak += 1;
                consecutive += 1;
                if !charged && consecutive >= PROTECTION_RECHARGE_SUCCESSES {
                    charged = true;
                }
            }
            Outcome::Miss => {
                consecutive = 0;
                if charged {
                    charged = false;
                } else {
                    streak = 0;
                }
            }
        }
    }
    streak
}

/// Start date (`YYYY-MM-DD`) of the reset period containing `date`:
/// the day itself, its Monday, or the first of its month.
pub fn period_start(date: &str, freq: ResetFrequency) -> Option<String> {
    match freq {
        ResetFrequency::Daily => add_days(date, 0),
        ResetFrequency::Weekly => week_start_monday(date),
        ResetFrequency::Monthly => {
            let (y, m, _) = parse_ymd(date)?;
            add_days(date, 0)?;
            Some(format!("{y:04}-{m:02}-01"))
        }
    }
}

/// Whether a habit period counts as a success.
/// Positive and both-polarity habits succeed with any up-tick; negative habits succeed with no down-tick.
pub fn habit_period_success(polarity: HabitPolarity, ups: u32, downs: u32) -> bool {
    match polarity {
        HabitPolarity::Positive | HabitPolarity::Both => ups > 0,
        HabitPolarity::Negative => downs == 0,
    }
}

/// Consistency heatmap level (0..=4) for a period, or `None` when nothing was scheduled or done.
///
/// Uses integer arithmetic: the rate is `completed / max(scheduled, completed)`, compared
/// against thirds without floating point.
pub fn consistency_level(scheduled: u32, completed: u32) -> Option<u8> {
    if scheduled == 0 && completed == 0 {
        return None;
    }
    let denom = scheduled.max(completed);
    let level = if completed == 0 {
        0
    } else if 3 * completed <= denom {
        1
    } else if 3 * completed <= 2 * denom {
        2
    } else if completed < denom {
        3
    } else {
        4
    };
    Some(level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Outcome::*;

    #[test]
    fn streak_counts_successes_without_protection() {
        assert_eq!(
            streak_from_outcomes(&[Success, Success, Miss, Success], false),
            1
        );
    }

    #[test]
    fn streak_protection_keeps_streak_through_one_miss() {
        assert_eq!(
            streak_from_outcomes(&[Success, Success, Miss, Success], true),
            3
        );
        assert_eq!(
            streak_from_outcomes(&[Success, Miss, Miss, Success], true),
            1
        );
    }

    #[test]
    fn pending_period_neither_breaks_nor_extends() {
        assert_eq!(streak_from_outcomes(&[Success, Success, Pending], false), 2);
    }

    #[test]
    fn protection_recharges_after_seven_successes() {
        let mut v = vec![Miss];
        v.extend([Success; 7]);
        v.push(Miss);
        v.push(Success);
        assert_eq!(streak_from_outcomes(&v, true), 8);
    }

    #[test]
    fn protection_does_not_recharge_after_six_successes() {
        let mut w = vec![Miss];
        w.extend([Success; 6]);
        w.push(Miss);
        w.push(Success);
        assert_eq!(streak_from_outcomes(&w, true), 1);
    }

    #[test]
    fn period_start_for_each_frequency() {
        assert_eq!(
            period_start("2026-12-20", ResetFrequency::Daily).unwrap(),
            "2026-12-20"
        );
        assert_eq!(
            period_start("2026-12-20", ResetFrequency::Weekly).unwrap(),
            "2026-12-14"
        );
        assert_eq!(
            period_start("2026-12-20", ResetFrequency::Monthly).unwrap(),
            "2026-12-01"
        );
        assert_eq!(period_start("2026-02-30", ResetFrequency::Daily), None);
        assert_eq!(period_start("not-a-date", ResetFrequency::Monthly), None);
    }

    #[test]
    fn habit_period_success_by_polarity() {
        assert!(habit_period_success(HabitPolarity::Negative, 0, 0));
        assert!(!habit_period_success(HabitPolarity::Negative, 3, 1));
        assert!(habit_period_success(HabitPolarity::Positive, 1, 0));
        assert!(!habit_period_success(HabitPolarity::Positive, 0, 2));
        assert!(habit_period_success(HabitPolarity::Both, 2, 1));
        assert!(!habit_period_success(HabitPolarity::Both, 0, 0));
    }

    #[test]
    fn consistency_levels() {
        assert_eq!(consistency_level(0, 0), None);
        assert_eq!(consistency_level(3, 0), Some(0));
        assert_eq!(consistency_level(3, 1), Some(1));
        assert_eq!(consistency_level(3, 2), Some(2));
        assert_eq!(consistency_level(4, 3), Some(3));
        assert_eq!(consistency_level(2, 2), Some(4));
        assert_eq!(consistency_level(0, 1), Some(4));
    }
}
