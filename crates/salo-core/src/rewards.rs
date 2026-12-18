//! Reward rules: what each action grants, daily caps, apply/reverse math, and the weekly boss roster.

use serde::{Deserialize, Serialize};

use crate::rpg::parse_ymd;
use crate::rpg::{
    apply_hp_damage, apply_reward, xp_for_next_level, RpgDeltaResult, CARDIO_BOSS_DAMAGE,
    DAILY_BOSS_DAMAGE, DAILY_COINS, DAILY_XP, EXERCISE_COINS, EXERCISE_XP, FUEL_GOAL_BOSS_DAMAGE,
    FUEL_GOAL_COINS, FUEL_GOAL_XP, HABIT_BOSS_DAMAGE, HABIT_COINS, HABIT_XP, HEARTH_HP, HEARTH_XP,
    MAX_EXERCISE_REWARDS_PER_DAY, MAX_MEAL_REWARDS_PER_DAY, MEAL_COINS, MEAL_XP,
    NEGATIVE_HP_DAMAGE, SESSION_BOSS_DAMAGE, SESSION_COINS, SESSION_XP, SET_BOSS_DAMAGE, SET_COINS,
    SET_XP, TODO_BOSS_DAMAGE, TODO_COINS, TODO_XP, WATER_GOAL_BOSS_DAMAGE, WATER_GOAL_COINS,
    WATER_GOAL_XP, WEIGH_IN_COINS, WEIGH_IN_XP,
};
pub use crate::rpg::{BOSS_MAX_HP, BOSS_REWARD_COINS};
use crate::schedule::days_from_civil;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RewardKind {
    HabitUp,
    HabitDown,
    Daily,
    Todo,
    Meal,
    FuelGoal,
    /// The day's water reached the goal; granted once per day and never taken back.
    WaterGoal,
    WorkoutSet,
    SessionDone,
    Cardio,
    WeighIn,
    Hearth,
    BossReward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewardValues {
    pub xp: i64,
    pub coins: i64,
    /// Positive heals, negative damages.
    pub hp: i64,
    pub boss_damage: i64,
}

/// Values granted for one `kind`. HP loss for `HabitDown` applies only when the penalty is enabled.
pub fn reward_values(kind: RewardKind, hp_penalty_enabled: bool) -> RewardValues {
    let (xp, coins, hp, boss_damage) = match kind {
        RewardKind::HabitUp => (HABIT_XP, HABIT_COINS, 0, HABIT_BOSS_DAMAGE),
        RewardKind::HabitDown => (
            0,
            0,
            if hp_penalty_enabled {
                -NEGATIVE_HP_DAMAGE
            } else {
                0
            },
            0,
        ),
        RewardKind::Daily => (DAILY_XP, DAILY_COINS, 0, DAILY_BOSS_DAMAGE),
        RewardKind::Todo => (TODO_XP, TODO_COINS, 0, TODO_BOSS_DAMAGE),
        RewardKind::Meal => (MEAL_XP, MEAL_COINS, 0, 0),
        RewardKind::FuelGoal => (FUEL_GOAL_XP, FUEL_GOAL_COINS, 0, FUEL_GOAL_BOSS_DAMAGE),
        RewardKind::WaterGoal => (WATER_GOAL_XP, WATER_GOAL_COINS, 0, WATER_GOAL_BOSS_DAMAGE),
        RewardKind::WorkoutSet => (SET_XP, SET_COINS, 0, SET_BOSS_DAMAGE),
        RewardKind::SessionDone => (SESSION_XP, SESSION_COINS, 0, SESSION_BOSS_DAMAGE),
        RewardKind::Cardio => (EXERCISE_XP, EXERCISE_COINS, 0, CARDIO_BOSS_DAMAGE),
        RewardKind::WeighIn => (WEIGH_IN_XP, WEIGH_IN_COINS, 0, 0),
        RewardKind::Hearth => (HEARTH_XP, 0, HEARTH_HP, 0),
        RewardKind::BossReward => (0, BOSS_REWARD_COINS, 0, 0),
    };
    RewardValues {
        xp,
        coins,
        hp,
        boss_damage,
    }
}

/// Maximum rewarded events per local day, where a kind has one.
pub fn daily_cap(kind: RewardKind) -> Option<i64> {
    match kind {
        RewardKind::Meal => Some(MAX_MEAL_REWARDS_PER_DAY),
        RewardKind::Cardio => Some(MAX_EXERCISE_REWARDS_PER_DAY),
        _ => None,
    }
}

/// Applies `v`; level-ups add the usual bonus coins. Positive HP heals (capped), negative damages.
pub fn apply_reward_values(
    level: i64,
    xp: i64,
    coins: i64,
    hp: i64,
    max_hp: i64,
    v: &RewardValues,
) -> RpgDeltaResult {
    let mut r = apply_reward(level, xp, coins, hp, max_hp, v.xp, v.coins);
    if v.hp > 0 {
        r.hp = (r.hp + v.hp).min(r.max_hp);
    } else if v.hp < 0 {
        r.hp = apply_hp_damage(r.level, r.xp, r.coins, r.hp, r.max_hp, -v.hp).hp;
    }
    r.hp_delta = r.hp - hp;
    r
}

/// Undoes `v`: XP and coins floor at 0, the level never drops, and the HP effect is mirrored.
pub fn reverse_reward_values(
    level: i64,
    xp: i64,
    coins: i64,
    hp: i64,
    max_hp: i64,
    v: &RewardValues,
) -> RpgDeltaResult {
    let level = level.max(1);
    let max_hp = max_hp.max(1);
    let new_xp = (xp - v.xp).max(0);
    let new_coins = (coins - v.coins).max(0);
    let new_hp = (hp - v.hp).clamp(0, max_hp);
    RpgDeltaResult {
        level,
        xp: new_xp,
        xp_to_next: xp_for_next_level(level),
        coins: new_coins,
        hp: new_hp,
        max_hp,
        xp_delta: new_xp - xp,
        coins_delta: new_coins - coins,
        hp_delta: new_hp - hp,
        leveled_up: false,
        levels_gained: 0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BossDef {
    pub key: &'static str,
    pub name: &'static str,
    pub badge_key: &'static str,
    pub badge_name: &'static str,
}

pub const BOSS_ROSTER: &[BossDef] = &[
    BossDef {
        key: "procrastination_golem",
        name: "The Procrastination Golem",
        badge_key: "cozy_lantern",
        badge_name: "Cozy Lantern",
    },
    BossDef {
        key: "snooze_slime",
        name: "The Snooze Slime",
        badge_key: "sunrise_mug",
        badge_name: "Sunrise Mug",
    },
    BossDef {
        key: "couch_goblin",
        name: "The Couch Goblin",
        badge_key: "patchwork_quilt",
        badge_name: "Patchwork Quilt",
    },
    BossDef {
        key: "midnight_snacker",
        name: "The Midnight Snacker",
        badge_key: "kitchen_whisk",
        badge_name: "Kitchen Whisk",
    },
    BossDef {
        key: "clutter_gremlin",
        name: "The Clutter Gremlin",
        badge_key: "tidy_broom",
        badge_name: "Tidy Broom",
    },
    BossDef {
        key: "doomscroll_wisp",
        name: "The Doomscroll Wisp",
        badge_key: "paper_crane",
        badge_name: "Paper Crane",
    },
    BossDef {
        key: "excuse_dragon",
        name: "The Excuse Dragon",
        badge_key: "ember_kettle",
        badge_name: "Ember Kettle",
    },
    BossDef {
        key: "monday_troll",
        name: "The Monday Troll",
        badge_key: "mossy_stone",
        badge_name: "Mossy Stone",
    },
];

/// Boss for the Monday-start week beginning `week_start` (`YYYY-MM-DD`); stable across calls.
pub fn boss_for_week(week_start: &str) -> &'static BossDef {
    let days = parse_ymd(week_start)
        .map(|(y, m, d)| days_from_civil(y, m, d))
        .unwrap_or(0);
    let idx = days.div_euclid(7).rem_euclid(BOSS_ROSTER.len() as i64) as usize;
    &BOSS_ROSTER[idx]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reward_table_matches_spec() {
        let t = |k, p| {
            let v = reward_values(k, p);
            (v.xp, v.coins, v.boss_damage, v.hp)
        };
        assert_eq!(t(RewardKind::SessionDone, true), (40, 15, 25, 0));
        assert_eq!(t(RewardKind::HabitUp, true), (10, 4, 10, 0));
        assert_eq!(t(RewardKind::Daily, true), (15, 6, 12, 0));
        assert_eq!(t(RewardKind::Todo, true), (20, 8, 15, 0));
        assert_eq!(t(RewardKind::Meal, true), (5, 2, 0, 0));
        assert_eq!(t(RewardKind::FuelGoal, true), (15, 5, 10, 0));
        assert_eq!(t(RewardKind::WaterGoal, true), (10, 3, 5, 0));
        assert_eq!(t(RewardKind::WorkoutSet, true), (3, 1, 8, 0));
        assert_eq!(t(RewardKind::Cardio, true), (15, 6, 10, 0));
        assert_eq!(t(RewardKind::WeighIn, true), (5, 2, 0, 0));
        assert_eq!(t(RewardKind::Hearth, true), (20, 0, 0, 4));
        assert_eq!(t(RewardKind::BossReward, true), (0, 120, 0, 0));
        assert_eq!(reward_values(RewardKind::HabitDown, false).hp, 0);
        assert_eq!(reward_values(RewardKind::HabitDown, true).hp, -5);
        assert_eq!(reward_values(RewardKind::Hearth, true).hp, 4);
    }

    #[test]
    fn daily_caps() {
        assert_eq!(daily_cap(RewardKind::Meal), Some(4));
        assert_eq!(daily_cap(RewardKind::Cardio), Some(2));
        assert_eq!(daily_cap(RewardKind::Todo), None);
    }

    #[test]
    fn reversal_never_lowers_level_or_goes_negative() {
        let v = reward_values(RewardKind::Todo, true);
        let up = apply_reward_values(1, 95, 3, 50, 50, &v);
        assert!(up.level >= 2);
        let down = reverse_reward_values(up.level, up.xp, up.coins, up.hp, up.max_hp, &v);
        assert_eq!(down.level, up.level);
        assert!(down.xp >= 0 && down.coins >= 0);
        assert!(down.xp_delta <= 0 && down.xp_delta >= -v.xp);
    }

    #[test]
    fn hp_heal_damage_and_reversal() {
        let heal = reward_values(RewardKind::Hearth, true);
        let r = apply_reward_values(1, 0, 0, 48, 50, &heal);
        assert_eq!((r.hp, r.hp_delta), (50, 2));
        let back = reverse_reward_values(1, r.xp, r.coins, 2, 50, &heal);
        assert_eq!(back.hp, 0);
        let dmg = reward_values(RewardKind::HabitDown, true);
        let r = apply_reward_values(1, 0, 0, 3, 50, &dmg);
        assert_eq!((r.hp, r.hp_delta), (0, -3));
        let r = apply_reward_values(1, 5, 5, 30, 50, &dmg);
        assert_eq!((r.hp, r.xp, r.coins), (25, 5, 5));
        let restored = reverse_reward_values(1, 5, 5, 48, 50, &dmg);
        assert_eq!(restored.hp, 50);
    }

    #[test]
    fn boss_rotation() {
        assert_eq!(BOSS_ROSTER[0].key, "procrastination_golem");
        assert_eq!(BOSS_ROSTER[0].badge_key, "cozy_lantern");
        assert!(BOSS_ROSTER.len() >= 8);
        assert!(BOSS_ROSTER.iter().all(|b| b.name.chars().count() <= 28));
        assert_eq!(
            boss_for_week("2026-12-14").key,
            boss_for_week("2026-12-14").key
        );
        assert_ne!(
            boss_for_week("2026-12-14").key,
            boss_for_week("2026-12-21").key
        );
        assert_eq!(BOSS_MAX_HP, 500);
    }
}
