//! Pure date arithmetic and dated schedule history helpers.

use serde::{Deserialize, Serialize};

use crate::rpg::{is_due_on_date, parse_ymd, weekday_from_ymd, RecurrenceRule};

/// A value that takes effect on `effective_from` (`YYYY-MM-DD`) and stays until superseded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Dated<T> {
    pub effective_from: String,
    pub value: T,
}

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
pub fn days_from_civil(y: i32, m: u8, d: u8) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Inverse of [`days_from_civil`].
pub fn civil_from_days(n: i64) -> (i32, u8, u8) {
    let z = n + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y as i32, m, d)
}

fn format_ymd((y, m, d): (i32, u8, u8)) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

fn days_of(date: &str) -> Option<i64> {
    let (y, m, d) = parse_ymd(date)?;
    if d > last_day_of_month(y, m) {
        return None;
    }
    Some(days_from_civil(y, m, d))
}

/// Adds `n` (possibly negative) days to a `YYYY-MM-DD` date.
pub fn add_days(date: &str, n: i64) -> Option<String> {
    Some(format_ymd(civil_from_days(days_of(date)? + n)))
}

/// Returns `b - a` in days for two `YYYY-MM-DD` dates.
pub fn days_between(a: &str, b: &str) -> Option<i64> {
    Some(days_of(b)? - days_of(a)?)
}

/// Returns the Monday on or before `date`.
pub fn week_start_monday(date: &str) -> Option<String> {
    let (y, m, d) = parse_ymd(date)?;
    let back = i64::from((weekday_from_ymd(y, m, d) + 6) % 7);
    add_days(date, -back)
}

/// Number of days in the given month (`m` in 1..=12).
pub fn last_day_of_month(y: i32, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

/// Builds a weekday bitmask (bit `d` = weekday `d`); values above 6 are ignored.
pub fn mask_from_weekdays(days: &[u8]) -> u8 {
    days.iter()
        .filter(|d| **d <= 6)
        .fold(0, |m, d| m | (1 << d))
}

/// Expands a weekday bitmask into ascending weekdays `0..=6`.
pub fn weekdays_from_mask(mask: u8) -> Vec<u8> {
    (0..=6).filter(|d| mask & (1 << d) != 0).collect()
}

/// Returns the value with the latest `effective_from <= date`, or `None` before the first.
pub fn in_effect<'a, T>(history: &'a [Dated<T>], date: &str) -> Option<&'a T> {
    history
        .iter()
        .filter(|h| h.effective_from.as_str() <= date)
        .max_by(|a, b| a.effective_from.cmp(&b.effective_from))
        .map(|h| &h.value)
}

/// Whether a daily is due on `date` under the rule in effect that day. No rule in effect means not due.
pub fn is_due_with_history(history: &[Dated<RecurrenceRule>], date: &str) -> bool {
    in_effect(history, date).is_some_and(|rule| is_due_on_date(rule, date))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_math() {
        assert_eq!(add_days("2026-02-28", 1).unwrap(), "2026-03-01");
        assert_eq!(add_days("2028-02-28", 1).unwrap(), "2028-02-29");
        assert_eq!(add_days("2026-12-31", 1).unwrap(), "2027-01-01");
        assert_eq!(days_between("2026-12-30", "2027-01-01"), Some(2));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(days_from_civil(2028, 2, 29)), (2028, 2, 29));
        assert_eq!(add_days("nope", 1), None);
        assert_eq!(last_day_of_month(2027, 2), 28);
        assert_eq!(last_day_of_month(2028, 2), 29);
        assert_eq!(last_day_of_month(2026, 12), 31);
        assert_eq!(last_day_of_month(1900, 2), 28);
        assert_eq!(last_day_of_month(2000, 2), 29);
    }

    #[test]
    fn week_start() {
        assert_eq!(week_start_monday("2026-12-20").unwrap(), "2026-12-14");
        assert_eq!(week_start_monday("2026-12-14").unwrap(), "2026-12-14");
    }

    #[test]
    fn masks() {
        assert_eq!(
            weekdays_from_mask(mask_from_weekdays(&[1, 4, 9])),
            vec![1, 4]
        );
        assert_eq!(mask_from_weekdays(&[0, 6]), 0b100_0001);
    }

    #[test]
    fn effective_history() {
        let h = vec![
            Dated {
                effective_from: "2026-12-01".into(),
                value: 0b0000_0010u8,
            },
            Dated {
                effective_from: "2026-12-16".into(),
                value: 0b0000_0100u8,
            },
        ];
        assert_eq!(in_effect(&h, "2026-11-30"), None);
        assert_eq!(in_effect(&h, "2026-12-15"), Some(&0b10));
        assert_eq!(in_effect(&h, "2026-12-16"), Some(&0b100));
    }

    #[test]
    fn due_with_history() {
        let h = vec![
            Dated {
                effective_from: "2026-12-01".into(),
                value: RecurrenceRule::Daily,
            },
            Dated {
                effective_from: "2026-12-16".into(),
                value: RecurrenceRule::Weekly { weekday: 1 },
            },
        ];
        assert!(!is_due_with_history(&h, "2026-11-30"));
        assert!(is_due_with_history(&h, "2026-12-15")); // older rule: daily
        assert!(!is_due_with_history(&h, "2026-12-17")); // Thursday, weekly Monday
        assert!(is_due_with_history(&h, "2026-12-21")); // Monday
        assert!(!is_due_with_history(&[], "2026-12-21"));
    }
}
