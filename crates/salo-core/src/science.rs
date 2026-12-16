//! Evidence-based nutrition science, energy balance, MET exercise, and recipe math.

use crate::models::{
    ActivityLevel, BiometricsInput, GoalType, MacroPreset, MetActivity, NutrientsPer100,
    NutritionTargets, Sex,
};
use crate::validation::{
    validate_biometrics, validate_nutrients_per_100, validate_positive_finite, ValidationError,
};

const KCAL_PER_KG_BODY_TISSUE: f64 = 7_700.0;
const DAYS_PER_WEEK: f64 = 7.0;
const MIN_SAFE_KCAL_MALE: f64 = 1_500.0;
const MIN_SAFE_KCAL_FEMALE: f64 = 1_200.0;
const MIN_FAT_G_PER_KG: f64 = 0.7;
const MIN_CARBS_G: f64 = 50.0;
const WHO_SODIUM_LIMIT_MG: f64 = 2_300.0;
const DRI_FIBER_PER_1000_KCAL: f64 = 14.0;

/// Built-in physical activities from the Compendium of Physical Activities.
pub const BUILT_IN_ACTIVITIES: &[MetActivity] = &[
    MetActivity {
        id: "walk_casual",
        name: "Casual Walking (4 km/h)",
        category: "Cardio",
        met: 3.0,
    },
    MetActivity {
        id: "walk_brisk",
        name: "Brisk Walking (5.5 km/h)",
        category: "Cardio",
        met: 4.3,
    },
    MetActivity {
        id: "jog_light",
        name: "Light Jogging (6.5 km/h)",
        category: "Cardio",
        met: 6.0,
    },
    MetActivity {
        id: "run_moderate",
        name: "Running (8 km/h)",
        category: "Cardio",
        met: 8.3,
    },
    MetActivity {
        id: "run_fast",
        name: "Fast Running (10 km/h)",
        category: "Cardio",
        met: 9.8,
    },
    MetActivity {
        id: "cycling_leisure",
        name: "Cycling (Leisure)",
        category: "Cardio",
        met: 4.0,
    },
    MetActivity {
        id: "cycling_moderate",
        name: "Cycling (Moderate, 19–22 km/h)",
        category: "Cardio",
        met: 6.8,
    },
    MetActivity {
        id: "cycling_vigorous",
        name: "Cycling (Vigorous)",
        category: "Cardio",
        met: 10.0,
    },
    MetActivity {
        id: "strength_moderate",
        name: "Strength / Weight Training (Moderate)",
        category: "Strength",
        met: 3.5,
    },
    MetActivity {
        id: "strength_vigorous",
        name: "Weightlifting (Vigorous)",
        category: "Strength",
        met: 5.0,
    },
    MetActivity {
        id: "swimming_laps",
        name: "Swimming Laps (Moderate)",
        category: "Cardio",
        met: 5.8,
    },
    MetActivity {
        id: "jump_rope",
        name: "Jump Rope (Moderate)",
        category: "Cardio",
        met: 8.8,
    },
    MetActivity {
        id: "basketball",
        name: "Basketball (Pickup Game)",
        category: "Sports",
        met: 6.5,
    },
    MetActivity {
        id: "badminton",
        name: "Badminton (Social / Singles)",
        category: "Sports",
        met: 5.5,
    },
    MetActivity {
        id: "yoga",
        name: "Yoga / Mobility Flow",
        category: "Flexibility",
        met: 2.5,
    },
];

/// Looks up a built-in MET activity by its stable identifier.
pub fn find_activity(id: &str) -> Option<&'static MetActivity> {
    BUILT_IN_ACTIVITIES.iter().find(|a| a.id == id)
}

/// Computes Basal Metabolic Rate (kcal/day) using the Mifflin-St Jeor equation.
pub fn calculate_bmr_mifflin_st_jeor(
    sex: Sex,
    weight_kg: f64,
    height_cm: f64,
    age_years: u8,
) -> f64 {
    let sex_offset = match sex {
        Sex::Male => 5.0,
        Sex::Female => -161.0,
    };
    (10.0 * weight_kg) + (6.25 * height_cm) - (5.0 * f64::from(age_years)) + sex_offset
}

/// Computes Total Daily Energy Expenditure (kcal/day) from BMR and lifestyle tier.
pub fn calculate_tdee(bmr_kcal: f64, activity: ActivityLevel) -> f64 {
    bmr_kcal * activity.multiplier()
}

/// Computes daily calorie, macro, fiber, sugar, and sodium targets from biometrics.
pub fn calculate_targets(input: &BiometricsInput) -> Result<NutritionTargets, ValidationError> {
    validate_biometrics(input)?;

    let bmr =
        calculate_bmr_mifflin_st_jeor(input.sex, input.weight_kg, input.height_cm, input.age_years);
    let tdee = calculate_tdee(bmr, input.activity_level);

    let daily_delta_mag = (input.weekly_rate_kg.abs() * KCAL_PER_KG_BODY_TISSUE) / DAYS_PER_WEEK;
    let daily_adjustment = match input.goal_type {
        GoalType::Lose => -daily_delta_mag,
        GoalType::Maintain => 0.0,
        GoalType::Gain => daily_delta_mag,
    };

    let custom_kcal = if input.macro_preset == MacroPreset::Custom {
        input.custom_macros.as_ref().and_then(|c| c.kcal)
    } else {
        None
    };
    let raw_target = custom_kcal.unwrap_or(tdee + daily_adjustment);
    let safety_floor = match input.sex {
        Sex::Male => MIN_SAFE_KCAL_MALE,
        Sex::Female => MIN_SAFE_KCAL_FEMALE,
    };

    let (target_kcal, safety_floor_applied, safety_warning) = if let Some(k) = custom_kcal {
        if k < safety_floor {
            (
                safety_floor,
                true,
                Some(format!(
                    "Custom target ({:.0} kcal/day) is below the recommended minimum of {:.0} kcal/day and was raised for safety.",
                    k.round(),
                    safety_floor
                )),
            )
        } else {
            (k, false, None)
        }
    } else if input.goal_type == GoalType::Lose && raw_target < safety_floor {
        (
                safety_floor,
                true,
                Some(format!(
                    "Requested deficit ({:.0} kcal/day) falls below the recommended minimum of {:.0} kcal/day and was clamped for safety.",
                    raw_target.round(),
                    safety_floor
                )),
            )
    } else {
        (raw_target.max(safety_floor), false, None)
    };

    let (protein_g, carbs_g, fat_g) = compute_macros(input, target_kcal);

    let fiber_g = round_1((target_kcal / 1_000.0) * DRI_FIBER_PER_1000_KCAL);
    // WHO conditional recommendation: free sugars < 10% of total energy intake.
    let sugar_g = round_1((target_kcal * 0.10) / 4.0);

    Ok(NutritionTargets {
        bmr_kcal: bmr.round(),
        tdee_kcal: tdee.round(),
        daily_adjustment_kcal: daily_adjustment.round(),
        target_kcal: target_kcal.round(),
        safety_floor_applied,
        safety_warning,
        protein_g: protein_g.round(),
        carbs_g: carbs_g.round(),
        fat_g: fat_g.round(),
        fiber_g,
        sugar_g,
        sodium_mg: WHO_SODIUM_LIMIT_MG,
    })
}

fn compute_macros(input: &BiometricsInput, target_kcal: f64) -> (f64, f64, f64) {
    match input.macro_preset {
        MacroPreset::EvidenceBased => {
            let protein_per_kg = match input.goal_type {
                GoalType::Lose => 1.6,
                GoalType::Maintain => 1.4,
                GoalType::Gain => 1.8,
            };
            let protein_g = input.weight_kg * protein_per_kg;
            let min_fat_g = input.weight_kg * MIN_FAT_G_PER_KG;
            let pct_fat_g = (target_kcal * 0.28) / 9.0;
            let fat_g = pct_fat_g.max(min_fat_g);
            let remaining_kcal =
                (target_kcal - (protein_g * 4.0) - (fat_g * 9.0)).max(MIN_CARBS_G * 4.0);
            let carbs_g = remaining_kcal / 4.0;
            (protein_g, carbs_g, fat_g)
        }
        MacroPreset::Balanced => split_by_ratio(target_kcal, 0.25, 0.45, 0.30),
        MacroPreset::HighProtein => split_by_ratio(target_kcal, 0.35, 0.35, 0.30),
        MacroPreset::LowCarb => split_by_ratio(target_kcal, 0.30, 0.20, 0.50),
        MacroPreset::Custom => {
            let c = input
                .custom_macros
                .expect("validated custom_macros must exist for Custom preset");
            (c.protein_g, c.carbs_g, c.fat_g)
        }
    }
}

fn split_by_ratio(target_kcal: f64, p_pct: f64, c_pct: f64, f_pct: f64) -> (f64, f64, f64) {
    (
        (target_kcal * p_pct) / 4.0,
        (target_kcal * c_pct) / 4.0,
        (target_kcal * f_pct) / 9.0,
    )
}

/// Estimates calories burned for an activity using the MET formula:
/// `kcal = MET * weight_kg * (duration_minutes / 60)`.
pub fn calculate_exercise_kcal(
    met: f64,
    weight_kg: f64,
    duration_minutes: f64,
) -> Result<f64, ValidationError> {
    if !met.is_finite() || !(0.8..=25.0).contains(&met) {
        return Err(ValidationError::InvalidMet(met));
    }
    if !weight_kg.is_finite() || !(25.0..=350.0).contains(&weight_kg) {
        return Err(ValidationError::InvalidWeightKg(weight_kg));
    }
    if !duration_minutes.is_finite() || !(1.0..=1440.0).contains(&duration_minutes) {
        return Err(ValidationError::InvalidDurationMinutes(duration_minutes));
    }
    Ok(round_1(met * weight_kg * (duration_minutes / 60.0)))
}

/// Computes canonical per-100g nutrition facts for a cooked recipe from raw ingredients.
///
/// Each item in `ingredients` is `(ingredient_nutrients_per_100g, raw_weight_grams)`.
/// Dividing total ingredient nutrients by `total_cooked_weight_g` accounts for water
/// evaporation or absorption during cooking (e.g., simmering sinigang or boiling rice).
pub fn calculate_recipe_per_100(
    ingredients: &[(NutrientsPer100, f64)],
    total_cooked_weight_g: f64,
) -> Result<NutrientsPer100, ValidationError> {
    if ingredients.is_empty() {
        return Err(ValidationError::EmptyRecipeIngredients);
    }
    if !total_cooked_weight_g.is_finite() || total_cooked_weight_g <= 0.0 {
        return Err(ValidationError::InvalidCookedWeight(total_cooked_weight_g));
    }

    let mut total = NutrientsPer100 {
        kcal: 0.0,
        protein_g: 0.0,
        carbs_g: 0.0,
        fat_g: 0.0,
        fiber_g: 0.0,
        sugar_g: 0.0,
        sodium_mg: 0.0,
    };

    for (nutrients, grams) in ingredients {
        validate_nutrients_per_100(nutrients)?;
        let valid_grams = validate_positive_finite(*grams)?;
        let scale = valid_grams / 100.0;
        total.kcal += nutrients.kcal * scale;
        total.protein_g += nutrients.protein_g * scale;
        total.carbs_g += nutrients.carbs_g * scale;
        total.fat_g += nutrients.fat_g * scale;
        total.fiber_g += nutrients.fiber_g * scale;
        total.sugar_g += nutrients.sugar_g * scale;
        total.sodium_mg += nutrients.sodium_mg * scale;
    }

    let per_100_factor = 100.0 / total_cooked_weight_g;
    Ok(NutrientsPer100 {
        kcal: total.kcal * per_100_factor,
        protein_g: total.protein_g * per_100_factor,
        carbs_g: total.carbs_g * per_100_factor,
        fat_g: total.fat_g * per_100_factor,
        fiber_g: total.fiber_g * per_100_factor,
        sugar_g: total.sugar_g * per_100_factor,
        sodium_mg: total.sodium_mg * per_100_factor,
    })
}

#[inline]
fn round_1(val: f64) -> f64 {
    (val * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::CustomMacroTargets;

    fn base_male() -> BiometricsInput {
        BiometricsInput {
            sex: Sex::Male,
            age_years: 26,
            height_cm: 172.0,
            weight_kg: 74.2,
            activity_level: ActivityLevel::ModeratelyActive,
            goal_type: GoalType::Lose,
            weekly_rate_kg: 0.4,
            macro_preset: MacroPreset::EvidenceBased,
            custom_macros: None,
        }
    }

    fn base_female() -> BiometricsInput {
        BiometricsInput {
            sex: Sex::Female,
            age_years: 30,
            height_cm: 160.0,
            weight_kg: 60.0,
            activity_level: ActivityLevel::LightlyActive,
            goal_type: GoalType::Maintain,
            weekly_rate_kg: 0.0,
            macro_preset: MacroPreset::EvidenceBased,
            custom_macros: None,
        }
    }

    fn custom_kcal_input(mut b: BiometricsInput, kcal: Option<f64>) -> BiometricsInput {
        b.macro_preset = MacroPreset::Custom;
        b.custom_macros = Some(CustomMacroTargets {
            protein_g: 100.0,
            carbs_g: 100.0,
            fat_g: 40.0,
            kcal,
        });
        b
    }

    #[test]
    fn custom_kcal_below_floor_is_raised() {
        let t = calculate_targets(&custom_kcal_input(base_female(), Some(1000.0))).unwrap();
        assert_eq!(t.target_kcal, 1200.0);
        assert!(t.safety_floor_applied);
        assert_eq!(
            t.safety_warning.as_deref(),
            Some("Custom target (1000 kcal/day) is below the recommended minimum of 1200 kcal/day and was raised for safety.")
        );
        let m = calculate_targets(&custom_kcal_input(base_male(), Some(1400.0))).unwrap();
        assert_eq!(m.target_kcal, 1500.0);
        assert!(m.safety_floor_applied);
    }

    #[test]
    fn custom_kcal_above_floor_is_used_and_none_falls_back() {
        let t = calculate_targets(&custom_kcal_input(base_male(), Some(2300.0))).unwrap();
        assert_eq!(t.target_kcal, 2300.0);
        assert!(!t.safety_floor_applied);
        assert!(t.safety_warning.is_none());
        let calc = calculate_targets(&base_male()).unwrap();
        let none = calculate_targets(&custom_kcal_input(base_male(), None)).unwrap();
        assert_eq!(none.target_kcal, calc.target_kcal);
    }

    #[test]
    fn custom_macros_without_kcal_parse() {
        let c: CustomMacroTargets =
            serde_json::from_str(r#"{"protein_g":1,"carbs_g":1,"fat_g":1}"#).unwrap();
        assert_eq!(c.kcal, None);
    }

    #[test]
    fn mifflin_st_jeor_matches_reference_values() {
        // Male: 10*74.2 + 6.25*172 - 5*26 + 5 = 742 + 1075 - 130 + 5 = 1692.0
        let male_bmr = calculate_bmr_mifflin_st_jeor(Sex::Male, 74.2, 172.0, 26);
        assert!((male_bmr - 1692.0).abs() < 1e-6);

        // Female: 10*60 + 6.25*160 - 5*30 - 161 = 600 + 1000 - 150 - 161 = 1289.0
        let female_bmr = calculate_bmr_mifflin_st_jeor(Sex::Female, 60.0, 160.0, 30);
        assert!((female_bmr - 1289.0).abs() < 1e-6);
    }

    #[test]
    fn computes_targets_for_lose_maintain_and_gain() {
        let lose = calculate_targets(&base_male()).unwrap();
        // BMR 1692 * 1.55 = 2622.6; -440 = 2182.6 -> 2183
        assert_eq!(lose.bmr_kcal, 1692.0);
        assert_eq!(lose.tdee_kcal, 2623.0);
        assert_eq!(lose.daily_adjustment_kcal, -440.0);
        assert_eq!(lose.target_kcal, 2183.0);
        assert!(!lose.safety_floor_applied);
        assert_eq!(lose.sodium_mg, 2300.0);

        let mut maintain = base_male();
        maintain.goal_type = GoalType::Maintain;
        let maint_res = calculate_targets(&maintain).unwrap();
        assert_eq!(maint_res.daily_adjustment_kcal, 0.0);
        assert_eq!(maint_res.target_kcal, 2623.0);

        let mut gain = base_male();
        gain.goal_type = GoalType::Gain;
        gain.weekly_rate_kg = 0.25;
        let gain_res = calculate_targets(&gain).unwrap();
        assert_eq!(gain_res.daily_adjustment_kcal, 275.0);
        assert_eq!(gain_res.target_kcal, 2898.0);
    }

    #[test]
    fn enforces_safety_floor_on_aggressive_deficit() {
        let extreme = BiometricsInput {
            sex: Sex::Female,
            age_years: 30,
            height_cm: 155.0,
            weight_kg: 52.0,
            activity_level: ActivityLevel::Sedentary,
            goal_type: GoalType::Lose,
            weekly_rate_kg: 1.0, // -1100 kcal/day on ~1512 TDEE -> ~412 kcal
            macro_preset: MacroPreset::EvidenceBased,
            custom_macros: None,
        };
        let res = calculate_targets(&extreme).unwrap();
        assert!(res.safety_floor_applied);
        assert_eq!(res.target_kcal, 1200.0);
        assert!(res.safety_warning.is_some());
    }

    #[test]
    fn supports_all_macro_presets() {
        for preset in [
            MacroPreset::EvidenceBased,
            MacroPreset::Balanced,
            MacroPreset::HighProtein,
            MacroPreset::LowCarb,
        ] {
            let mut input = base_male();
            input.macro_preset = preset;
            let res = calculate_targets(&input).unwrap();
            assert!(res.protein_g > 0.0 && res.carbs_g > 0.0 && res.fat_g > 0.0);
        }

        let mut custom = base_male();
        custom.macro_preset = MacroPreset::Custom;
        custom.custom_macros = Some(CustomMacroTargets {
            protein_g: 165.0,
            carbs_g: 210.0,
            fat_g: 65.0,
            kcal: None,
        });
        let res = calculate_targets(&custom).unwrap();
        assert_eq!(res.protein_g, 165.0);
        assert_eq!(res.carbs_g, 210.0);
        assert_eq!(res.fat_g, 65.0);
    }

    #[test]
    fn calculates_met_exercise_calories() {
        // 4.3 * 74.2 * (30 / 60) = 159.53 -> rounded to 159.5
        let kcal = calculate_exercise_kcal(4.3, 74.2, 30.0).unwrap();
        assert!((kcal - 159.5).abs() < 1e-6);
        assert!(find_activity("walk_brisk").is_some());
        assert!(calculate_exercise_kcal(0.2, 74.2, 30.0).is_err());
    }

    #[test]
    fn calculates_recipe_yield_preserving_total_nutrients() {
        let chicken = NutrientsPer100 {
            kcal: 165.0,
            protein_g: 31.0,
            carbs_g: 0.0,
            fat_g: 3.6,
            fiber_g: 0.0,
            sugar_g: 0.0,
            sodium_mg: 74.0,
        };
        let soy_mix = NutrientsPer100 {
            kcal: 60.0,
            protein_g: 8.0,
            carbs_g: 5.0,
            fat_g: 0.1,
            fiber_g: 0.5,
            sugar_g: 2.0,
            sodium_mg: 3000.0,
        };

        // 800g raw chicken + 200g sauce = 1320 + 120 = 1440 kcal total
        // Cooked pot shrinks to 900g -> 160 kcal / 100g cooked
        let per_100 =
            calculate_recipe_per_100(&[(chicken, 800.0), (soy_mix, 200.0)], 900.0).unwrap();
        assert!((per_100.kcal - 160.0).abs() < 1e-6);

        // Logging the whole 900g pot gives exact sum (1440 kcal, 264g protein)
        assert!((per_100.kcal * 9.0 - 1440.0).abs() < 1e-6);
        assert!((per_100.protein_g * 9.0 - 264.0).abs() < 1e-6);
    }
}
