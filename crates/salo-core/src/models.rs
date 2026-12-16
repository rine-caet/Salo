//! Strongly typed shared domain models and API DTOs for Salo.

use serde::{Deserialize, Serialize};

/// Biological sex used in Mifflin-St Jeor BMR calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sex {
    Male,
    Female,
}

/// Standard PAL lifestyle activity multipliers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityLevel {
    Sedentary,
    LightlyActive,
    ModeratelyActive,
    VeryActive,
    ExtraActive,
}

impl ActivityLevel {
    /// Returns the TDEE activity factor applied to BMR.
    pub const fn multiplier(self) -> f64 {
        match self {
            Self::Sedentary => 1.2,
            Self::LightlyActive => 1.375,
            Self::ModeratelyActive => 1.55,
            Self::VeryActive => 1.725,
            Self::ExtraActive => 1.9,
        }
    }

    /// Human-readable description of the activity tier.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sedentary => "Sedentary (desk job, little exercise)",
            Self::LightlyActive => "Lightly Active (1–3 days/week)",
            Self::ModeratelyActive => "Moderately Active (3–5 days/week)",
            Self::VeryActive => "Very Active (6–7 days/week)",
            Self::ExtraActive => "Extra Active (physical job or twice-daily training)",
        }
    }
}

/// Direction of the user's body-weight goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalType {
    Lose,
    Maintain,
    Gain,
}

/// Macro distribution preset for daily nutrient targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroPreset {
    EvidenceBased,
    Balanced,
    HighProtein,
    LowCarb,
    Custom,
}

/// Display unit preference stored per user profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitSystem {
    Metric,
    Imperial,
}

/// Canonical nutrition storage unit for a food item (per 100g or per 100ml).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BaseUnit {
    Gram,
    Milliliter,
}

/// Diary meal slot classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MealSlot {
    Breakfast,
    Lunch,
    Dinner,
    Snack,
}

/// Provenance of a cached or user-defined food item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoodSource {
    Seed,
    OpenFoodFacts,
    Usda,
    Custom,
    Recipe,
}

/// Explicit gram overrides used when [`MacroPreset::Custom`] is selected.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CustomMacroTargets {
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
    /// Optional custom daily calorie target (kcal); floors still apply.
    #[serde(default)]
    pub kcal: Option<f64>,
}

/// Input parameters required to calculate personalized energy and nutrient goals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BiometricsInput {
    pub sex: Sex,
    pub age_years: u8,
    pub height_cm: f64,
    pub weight_kg: f64,
    pub activity_level: ActivityLevel,
    pub goal_type: GoalType,
    /// Absolute weekly rate in kg/week (e.g., 0.4 means +/-0.4 kg/week based on `goal_type`).
    pub weekly_rate_kg: f64,
    pub macro_preset: MacroPreset,
    pub custom_macros: Option<CustomMacroTargets>,
}

/// Calculated daily energy and nutrient targets with transparent breakdown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NutritionTargets {
    pub bmr_kcal: f64,
    pub tdee_kcal: f64,
    pub daily_adjustment_kcal: f64,
    pub target_kcal: f64,
    pub safety_floor_applied: bool,
    pub safety_warning: Option<String>,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
    pub fiber_g: f64,
    pub sugar_g: f64,
    pub sodium_mg: f64,
}

/// Canonical nutrition facts normalized per 100g or 100ml.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NutrientsPer100 {
    pub kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
    pub fiber_g: f64,
    pub sugar_g: f64,
    pub sodium_mg: f64,
}

/// Nutrition facts scaled to a specific logged quantity and unit.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScaledNutrients {
    pub canonical_amount: f64,
    pub kcal: f64,
    pub protein_g: f64,
    pub carbs_g: f64,
    pub fat_g: f64,
    pub fiber_g: f64,
    pub sugar_g: f64,
    pub sodium_mg: f64,
}

/// Named serving preset attached to a food item (e.g., "1 bowl (350g)").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoodPortion {
    pub label: String,
    pub gram_weight: f64,
}

/// Entry from the Compendium of Physical Activities used for MET burn estimates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MetActivity {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub met: f64,
}
