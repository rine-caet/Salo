//! Shared pure-Rust RPG progression, recurrence rules, and pixel hero catalog for Salo Quests.

use serde::{Deserialize, Serialize};

pub const HABIT_XP: i64 = 10;
pub const HABIT_COINS: i64 = 4;
pub const DAILY_XP: i64 = 15;
pub const DAILY_COINS: i64 = 6;
pub const TODO_XP: i64 = 20;
pub const TODO_COINS: i64 = 8;
pub const MEAL_XP: i64 = 5;
pub const MEAL_COINS: i64 = 2;
pub const EXERCISE_XP: i64 = 15;
pub const EXERCISE_COINS: i64 = 6;
pub const LEVEL_UP_BONUS_COINS: i64 = 25;
pub const NEGATIVE_HP_DAMAGE: i64 = 5;
pub const DEFAULT_MAX_HP: i64 = 50;
pub const MAX_MEAL_REWARDS_PER_DAY: i64 = 4;
pub const MAX_EXERCISE_REWARDS_PER_DAY: i64 = 2;

pub const FUEL_GOAL_XP: i64 = 15;
pub const FUEL_GOAL_COINS: i64 = 5;
pub const WATER_GOAL_XP: i64 = 10;
pub const WATER_GOAL_COINS: i64 = 3;
pub const SET_XP: i64 = 3;
pub const SET_COINS: i64 = 1;
pub const SESSION_XP: i64 = 40;
pub const SESSION_COINS: i64 = 15;
pub const WEIGH_IN_XP: i64 = 5;
pub const WEIGH_IN_COINS: i64 = 2;
pub const HEARTH_XP: i64 = 20;
pub const HEARTH_HP: i64 = 4;

pub const HABIT_BOSS_DAMAGE: i64 = 10;
pub const DAILY_BOSS_DAMAGE: i64 = 12;
pub const TODO_BOSS_DAMAGE: i64 = 15;
pub const FUEL_GOAL_BOSS_DAMAGE: i64 = 10;
pub const WATER_GOAL_BOSS_DAMAGE: i64 = 5;
pub const SET_BOSS_DAMAGE: i64 = 8;
pub const SESSION_BOSS_DAMAGE: i64 = 25;
pub const CARDIO_BOSS_DAMAGE: i64 = 10;

pub const BOSS_MAX_HP: i64 = 500;
pub const BOSS_REWARD_COINS: i64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HabitPolarity {
    Positive,
    Negative,
    Both,
}

impl HabitPolarity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Positive => "positive",
            Self::Negative => "negative",
            Self::Both => "both",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "positive" => Some(Self::Positive),
            "negative" => Some(Self::Negative),
            "both" => Some(Self::Both),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    Daily,
    Todo,
}

impl TaskKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Todo => "todo",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "daily" => Some(Self::Daily),
            "todo" => Some(Self::Todo),
            _ => None,
        }
    }
}

/// Recurrence schedule for `daily` tasks (`0 = Sunday .. 6 = Saturday`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RecurrenceRule {
    Daily,
    Weekdays { days: Vec<u8> },
    Weekly { weekday: u8 },
    Monthly { day_of_month: u8 },
    IntervalDays { every_n: u16, anchor_date: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpgDeltaResult {
    pub level: i64,
    pub xp: i64,
    pub xp_to_next: i64,
    pub coins: i64,
    pub hp: i64,
    pub max_hp: i64,
    pub xp_delta: i64,
    pub coins_delta: i64,
    pub hp_delta: i64,
    pub leveled_up: bool,
    pub levels_gained: i64,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct PixelShopItem {
    pub id: &'static str,
    pub slot: &'static str,
    pub name: &'static str,
    pub price: i64,
    pub description: &'static str,
}

pub const PIXEL_SHOP_CATALOG: &[PixelShopItem] = &[
    // Hats
    PixelShopItem {
        id: "salakot",
        slot: "hat",
        name: "Salakot",
        price: 20,
        description: "Traditional woven wide-brimmed Filipino farmer hat.",
    },
    PixelShopItem {
        id: "straw_hat",
        slot: "hat",
        name: "Kasa Straw Hat",
        price: 25,
        description: "Classic conical straw hat for sunlit quests.",
    },
    PixelShopItem {
        id: "samurai_helmet",
        slot: "hat",
        name: "Samurai Helmet",
        price: 60,
        description: "Crested kabuto helm forged for disciplined warriors.",
    },
    PixelShopItem {
        id: "chef_toque",
        slot: "hat",
        name: "Chef Toque",
        price: 30,
        description: "Crisp white hat for home-cooked meal masters.",
    },
    PixelShopItem {
        id: "wizard_hat",
        slot: "hat",
        name: "Starlight Wizard Hat",
        price: 45,
        description: "Midnight-blue pointed hat stitched with gold stars.",
    },
    // Outfits
    PixelShopItem {
        id: "adventurer_tunic",
        slot: "outfit",
        name: "Adventurer Tunic",
        price: 0,
        description: "Starter linen tunic for daily quests.",
    },
    PixelShopItem {
        id: "barong",
        slot: "outfit",
        name: "Barong Tagalog",
        price: 40,
        description: "Embroidered ivory barong suited for special feasts.",
    },
    PixelShopItem {
        id: "kimono",
        slot: "outfit",
        name: "Indigo Kimono",
        price: 45,
        description: "Traditional indigo kimono with warm obi sash.",
    },
    PixelShopItem {
        id: "apron",
        slot: "outfit",
        name: "Kitchen Apron",
        price: 25,
        description: "Sturdy culinary apron for sinigang and ramen prep.",
    },
    PixelShopItem {
        id: "knight_armor",
        slot: "outfit",
        name: "Steel Plate Armor",
        price: 75,
        description: "Polished knight armor for unbreakable streaks.",
    },
    // Accessories
    PixelShopItem {
        id: "wooden_spoon",
        slot: "accessory",
        name: "Wooden Ladle",
        price: 15,
        description: "Trusty sandok ready for simmering pots.",
    },
    PixelShopItem {
        id: "katana",
        slot: "accessory",
        name: "Katana",
        price: 65,
        description: "Gleaming blade for cutting through overdue tasks.",
    },
    PixelShopItem {
        id: "lantern",
        slot: "accessory",
        name: "Paper Lantern",
        price: 30,
        description: "Warm glowing chochin lantern for evening checklists.",
    },
    PixelShopItem {
        id: "rice_bowl",
        slot: "accessory",
        name: "Steaming Rice Bowl",
        price: 20,
        description: "Freshly cooked rice bowl paired with wooden chopsticks.",
    },
    // Pets
    PixelShopItem {
        id: "shiba_inu",
        slot: "pet",
        name: "Shiba Inu",
        price: 50,
        description: "Loyal orange Shiba pup cheering on every habit.",
    },
    PixelShopItem {
        id: "tarsier",
        slot: "pet",
        name: "Bohol Tarsier",
        price: 55,
        description: "Wide-eyed pocket companion watching your calendar.",
    },
    PixelShopItem {
        id: "calico_cat",
        slot: "pet",
        name: "Maneki Calico",
        price: 45,
        description: "Lucky spotted cat that attracts extra coins.",
    },
    PixelShopItem {
        id: "mini_slime",
        slot: "pet",
        name: "Matcha Slime",
        price: 35,
        description: "Bouncy green pixel companion.",
    },
];

pub fn find_shop_item(item_id: &str) -> Option<&'static PixelShopItem> {
    PIXEL_SHOP_CATALOG.iter().find(|item| item.id == item_id)
}

pub fn xp_for_next_level(level: i64) -> i64 {
    let lvl = level.max(1);
    100 + (lvl - 1) * 50
}

pub fn apply_reward(
    level: i64,
    xp: i64,
    coins: i64,
    hp: i64,
    max_hp: i64,
    xp_gain: i64,
    coin_gain: i64,
) -> RpgDeltaResult {
    let mut cur_level = level.max(1);
    let mut cur_xp = (xp + xp_gain).max(0);
    let mut levels_gained = 0_i64;
    let max_hp = max_hp.max(1);

    loop {
        let needed = xp_for_next_level(cur_level);
        if cur_xp < needed {
            break;
        }
        cur_xp -= needed;
        cur_level += 1;
        levels_gained += 1;
    }

    let leveled_up = levels_gained > 0;
    let bonus_coins = levels_gained * LEVEL_UP_BONUS_COINS;
    let total_coin_delta = coin_gain + bonus_coins;
    let cur_coins = (coins + total_coin_delta).max(0);
    let cur_hp = if leveled_up {
        max_hp
    } else {
        hp.clamp(0, max_hp)
    };

    RpgDeltaResult {
        level: cur_level,
        xp: cur_xp,
        xp_to_next: xp_for_next_level(cur_level),
        coins: cur_coins,
        hp: cur_hp,
        max_hp,
        xp_delta: xp_gain,
        coins_delta: total_coin_delta,
        hp_delta: cur_hp - hp,
        leveled_up,
        levels_gained,
    }
}

pub fn apply_hp_damage(
    level: i64,
    xp: i64,
    coins: i64,
    hp: i64,
    max_hp: i64,
    damage: i64,
) -> RpgDeltaResult {
    let cur_level = level.max(1);
    let max_hp = max_hp.max(1);
    let cur_hp = (hp - damage.max(0)).clamp(0, max_hp);

    RpgDeltaResult {
        level: cur_level,
        xp: xp.max(0),
        xp_to_next: xp_for_next_level(cur_level),
        coins: coins.max(0),
        hp: cur_hp,
        max_hp,
        xp_delta: 0,
        coins_delta: 0,
        hp_delta: cur_hp - hp,
        leveled_up: false,
        levels_gained: 0,
    }
}

/// Parses a date written exactly `YYYY-MM-DD` (zero-padded digits, a real calendar day, a year
/// in 1900..=2200, which also bounds the day-by-day streak loops) and returns `(year, month, day)`.
pub fn parse_ymd(date: &str) -> Option<(i32, u8, u8)> {
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !shaped {
        return None;
    }
    let year: i32 = date[0..4].parse().ok()?;
    let month: u8 = date[5..7].parse().ok()?;
    let day: u8 = date[8..10].parse().ok()?;
    if !(1900..=2200).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=crate::schedule::last_day_of_month(year, month)).contains(&day)
    {
        return None;
    }
    Some((year, month, day))
}

/// Returns day of week (`0 = Sunday .. 6 = Saturday`) using Tomohiko Sakamoto's algorithm.
pub fn weekday_from_ymd(year: i32, month: u8, day: u8) -> u8 {
    const OFFSETS: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year;
    if month < 3 {
        y -= 1;
    }
    let dow =
        (y + y / 4 - y / 100 + y / 400 + OFFSETS[(month - 1) as usize] + day as i32).rem_euclid(7);
    dow as u8
}

/// Returns whether a recurring daily task with `rule` falls on `date` (`YYYY-MM-DD`).
pub fn is_due_on_date(rule: &RecurrenceRule, date: &str) -> bool {
    let Some((year, month, day)) = parse_ymd(date) else {
        return false;
    };
    let dow = weekday_from_ymd(year, month, day);
    match rule {
        RecurrenceRule::Daily => true,
        RecurrenceRule::Weekdays { days } => days.contains(&dow),
        RecurrenceRule::Weekly { weekday } => dow == *weekday,
        RecurrenceRule::Monthly { day_of_month } => {
            day == (*day_of_month).min(crate::schedule::last_day_of_month(year, month))
        }
        RecurrenceRule::IntervalDays {
            every_n,
            anchor_date,
        } => {
            let n = i64::from(*every_n);
            n > 0
                && crate::schedule::days_between(anchor_date, date)
                    .is_some_and(|d| d >= 0 && d % n == 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recurrence_rule_json_shapes() {
        let r = RecurrenceRule::IntervalDays {
            every_n: 2,
            anchor_date: "2026-12-30".into(),
        };
        let json = r#"{"type":"interval_days","every_n":2,"anchor_date":"2026-12-30"}"#;
        assert_eq!(serde_json::to_string(&r).unwrap(), json);
        assert_eq!(serde_json::from_str::<RecurrenceRule>(json).unwrap(), r);
        let de = |s: &str| serde_json::from_str::<RecurrenceRule>(s).unwrap();
        assert_eq!(de(r#"{"type":"daily"}"#), RecurrenceRule::Daily);
        assert_eq!(
            de(r#"{"type":"weekdays","days":[1,3,5]}"#),
            RecurrenceRule::Weekdays {
                days: vec![1, 3, 5]
            }
        );
        assert_eq!(
            de(r#"{"type":"weekly","weekday":2}"#),
            RecurrenceRule::Weekly { weekday: 2 }
        );
        assert_eq!(
            de(r#"{"type":"monthly","day_of_month":15}"#),
            RecurrenceRule::Monthly { day_of_month: 15 }
        );
    }

    #[test]
    fn monthly_clamps_to_month_end() {
        let r = RecurrenceRule::Monthly { day_of_month: 31 };
        assert!(is_due_on_date(&r, "2027-02-28"));
        assert!(!is_due_on_date(&r, "2027-02-27"));
        assert!(is_due_on_date(&r, "2026-12-31"));
        assert!(!is_due_on_date(&r, "2026-12-30"));
    }

    #[test]
    fn interval_days_across_month_boundary() {
        let r = RecurrenceRule::IntervalDays {
            every_n: 2,
            anchor_date: "2026-12-30".into(),
        };
        assert!(is_due_on_date(&r, "2026-12-30"));
        assert!(is_due_on_date(&r, "2027-01-01"));
        assert!(!is_due_on_date(&r, "2026-12-31"));
        assert!(!is_due_on_date(&r, "2026-12-28"));
    }
    #[test]
    fn parse_ymd_takes_only_exact_dates() {
        assert_eq!(parse_ymd("2026-12-16"), Some((2026, 12, 16)));
        assert_eq!(parse_ymd("2028-02-29"), Some((2028, 2, 29)));
        assert_eq!(parse_ymd("1900-01-01"), Some((1900, 1, 1)));
        assert_eq!(parse_ymd("2200-12-31"), Some((2200, 12, 31)));
        for bad in [
            " 2026-12-16",
            "2026-12-16 ",
            "2026-1-5",
            "+2026-12-16",
            "+202-12-16",
            "2026-+1-16",
            "2026/12/16",
            "9999-12-31",
            "1899-12-31",
            "2201-01-01",
            "2026-02-30",
            "2027-02-29",
            "2026-13-01",
            "2026-00-10",
            "2026-12-00",
        ] {
            assert_eq!(parse_ymd(bad), None, "{bad:?}");
        }
    }
}
