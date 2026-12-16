//! Input validation helpers and structured validation errors for Salo.

use thiserror::Error;

use crate::models::{BiometricsInput, MacroPreset, NutrientsPer100};

/// Validation failures returned by nutrition, unit, and biometric calculations.
#[derive(Debug, Error, PartialEq)]
pub enum ValidationError {
    #[error("age must be between 13 and 120 years (got {0})")]
    InvalidAge(u8),

    #[error("height must be a finite value between 90 and 260 cm (got {0})")]
    InvalidHeightCm(f64),

    #[error("weight must be a finite value between 25 and 350 kg (got {0})")]
    InvalidWeightKg(f64),

    #[error("weekly weight change rate must be between 0.0 and 2.0 kg/week (got {0})")]
    InvalidWeeklyRate(f64),

    #[error("custom macro targets must be provided when macro_preset is 'custom'")]
    MissingCustomMacros,

    #[error("quantity must be a positive finite number (got {0})")]
    InvalidPositiveQuantity(f64),

    #[error("MET value must be a finite number between 0.8 and 25.0 (got {0})")]
    InvalidMet(f64),

    #[error("exercise duration must be a finite number between 1 and 1440 minutes (got {0})")]
    InvalidDurationMinutes(f64),

    #[error("nutrient values must be finite and non-negative ({0})")]
    InvalidNutrientValue(&'static str),

    #[error("recipe must contain at least one ingredient")]
    EmptyRecipeIngredients,

    #[error("total cooked weight must be a positive finite number in grams (got {0})")]
    InvalidCookedWeight(f64),

    #[error("custom calorie target must be a finite number between 0 and 10000 kcal (got {0})")]
    InvalidCustomKcal(f64),

    #[error("portion weight must be a positive finite number in grams (got {0})")]
    InvalidPortionWeight(f64),
}

/// Validates that a number is finite and strictly greater than zero.
pub fn validate_positive_finite(value: f64) -> Result<f64, ValidationError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(ValidationError::InvalidPositiveQuantity(value));
    }
    Ok(value)
}

/// Validates biometric and goal parameters prior to BMR/TDEE calculation.
pub fn validate_biometrics(input: &BiometricsInput) -> Result<(), ValidationError> {
    if !(13..=120).contains(&input.age_years) {
        return Err(ValidationError::InvalidAge(input.age_years));
    }
    if !input.height_cm.is_finite() || !(90.0..=260.0).contains(&input.height_cm) {
        return Err(ValidationError::InvalidHeightCm(input.height_cm));
    }
    if !input.weight_kg.is_finite() || !(25.0..=350.0).contains(&input.weight_kg) {
        return Err(ValidationError::InvalidWeightKg(input.weight_kg));
    }
    if !input.weekly_rate_kg.is_finite() || !(0.0..=2.0).contains(&input.weekly_rate_kg) {
        return Err(ValidationError::InvalidWeeklyRate(input.weekly_rate_kg));
    }
    if input.macro_preset == MacroPreset::Custom {
        let custom = input
            .custom_macros
            .as_ref()
            .ok_or(ValidationError::MissingCustomMacros)?;
        for (name, val) in [
            ("custom_macros.protein_g", custom.protein_g),
            ("custom_macros.carbs_g", custom.carbs_g),
            ("custom_macros.fat_g", custom.fat_g),
        ] {
            if !val.is_finite() || val < 0.0 {
                return Err(ValidationError::InvalidNutrientValue(name));
            }
        }
        if let Some(k) = custom.kcal {
            if !k.is_finite() || !(0.0..=10_000.0).contains(&k) {
                return Err(ValidationError::InvalidCustomKcal(k));
            }
        }
    }
    Ok(())
}

/// Validates that every nutrient per 100g/ml field is finite and non-negative.
pub fn validate_nutrients_per_100(nutrients: &NutrientsPer100) -> Result<(), ValidationError> {
    let fields = [
        ("kcal", nutrients.kcal),
        ("protein_g", nutrients.protein_g),
        ("carbs_g", nutrients.carbs_g),
        ("fat_g", nutrients.fat_g),
        ("fiber_g", nutrients.fiber_g),
        ("sugar_g", nutrients.sugar_g),
        ("sodium_mg", nutrients.sodium_mg),
    ];
    for (name, value) in fields {
        if !value.is_finite() || value < 0.0 {
            return Err(ValidationError::InvalidNutrientValue(name));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ActivityLevel, CustomMacroTargets, GoalType, Sex};

    fn sample_biometrics() -> BiometricsInput {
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

    #[test]
    fn rejects_invalid_biometrics_ranges() {
        let mut bad_age = sample_biometrics();
        bad_age.age_years = 10;
        assert_eq!(
            validate_biometrics(&bad_age),
            Err(ValidationError::InvalidAge(10))
        );

        let mut bad_height = sample_biometrics();
        bad_height.height_cm = f64::NAN;
        assert!(matches!(
            validate_biometrics(&bad_height),
            Err(ValidationError::InvalidHeightCm(_))
        ));

        let mut bad_weight = sample_biometrics();
        bad_weight.weight_kg = 12.0;
        assert_eq!(
            validate_biometrics(&bad_weight),
            Err(ValidationError::InvalidWeightKg(12.0))
        );

        let mut bad_rate = sample_biometrics();
        bad_rate.weekly_rate_kg = -0.5;
        assert_eq!(
            validate_biometrics(&bad_rate),
            Err(ValidationError::InvalidWeeklyRate(-0.5))
        );
    }

    #[test]
    fn requires_custom_macros_when_preset_is_custom() {
        let mut input = sample_biometrics();
        input.macro_preset = MacroPreset::Custom;
        assert_eq!(
            validate_biometrics(&input),
            Err(ValidationError::MissingCustomMacros)
        );

        input.custom_macros = Some(CustomMacroTargets {
            protein_g: 150.0,
            carbs_g: 200.0,
            fat_g: 60.0,
            kcal: None,
        });
        assert!(validate_biometrics(&input).is_ok());

        for bad in [f64::NAN, f64::INFINITY, 10_001.0, -1.0] {
            let mut c = input.custom_macros.unwrap();
            c.kcal = Some(bad);
            input.custom_macros = Some(c);
            assert!(matches!(
                validate_biometrics(&input),
                Err(ValidationError::InvalidCustomKcal(_))
            ));
        }
    }

    #[test]
    fn rejects_negative_or_nan_nutrients() {
        let bad = NutrientsPer100 {
            kcal: 100.0,
            protein_g: -1.0,
            carbs_g: 10.0,
            fat_g: 5.0,
            fiber_g: 1.0,
            sugar_g: 2.0,
            sodium_mg: 50.0,
        };
        assert_eq!(
            validate_nutrients_per_100(&bad),
            Err(ValidationError::InvalidNutrientValue("protein_g"))
        );

        assert!(matches!(
            validate_positive_finite(f64::INFINITY),
            Err(ValidationError::InvalidPositiveQuantity(_))
        ));
    }
}
