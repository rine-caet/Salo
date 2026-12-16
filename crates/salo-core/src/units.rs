//! Measurement unit conversions and nutrient scaling helpers.

use serde::{Deserialize, Serialize};

use crate::models::{NutrientsPer100, ScaledNutrients};
use crate::validation::{validate_nutrients_per_100, validate_positive_finite, ValidationError};

const GRAMS_PER_OUNCE: f64 = 28.349_523_125;
const GRAMS_PER_POUND: f64 = 453.592_37;
const ML_PER_CUP_METRIC: f64 = 240.0;
const ML_PER_TBSP: f64 = 15.0;
const ML_PER_TSP: f64 = 5.0;
const ML_PER_FL_OZ: f64 = 29.573_529_562_5;
const CM_PER_INCH: f64 = 2.54;

/// Supported measurement units for logging food, drinks, and recipe portions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MeasureUnit {
    Gram,
    Kilogram,
    Ounce,
    Pound,
    Milliliter,
    Liter,
    Cup,
    Tablespoon,
    Teaspoon,
    FluidOunce,
    Portion { gram_weight: f64 },
}

/// Unit a food is displayed and portioned in (wire strings: g, kg, ml, L, oz, serv).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PortionUnit {
    #[serde(rename = "g")]
    G,
    #[serde(rename = "kg")]
    Kg,
    #[serde(rename = "ml")]
    Ml,
    #[serde(rename = "L")]
    L,
    #[serde(rename = "oz")]
    Oz,
    #[serde(rename = "serv")]
    Serv,
}

/// Maps a logging unit to the portion unit it is shown in; everything else is a serving.
pub fn portion_unit_for(unit: &MeasureUnit) -> PortionUnit {
    match unit {
        MeasureUnit::Gram => PortionUnit::G,
        MeasureUnit::Kilogram => PortionUnit::Kg,
        MeasureUnit::Ounce => PortionUnit::Oz,
        MeasureUnit::Milliliter => PortionUnit::Ml,
        MeasureUnit::Liter => PortionUnit::L,
        _ => PortionUnit::Serv,
    }
}

/// Converts a quantity and unit into canonical grams (or ml for liquid items).
pub fn to_canonical_amount(quantity: f64, unit: MeasureUnit) -> Result<f64, ValidationError> {
    let q = validate_positive_finite(quantity)?;
    let factor = match unit {
        MeasureUnit::Gram | MeasureUnit::Milliliter => 1.0,
        MeasureUnit::Kilogram | MeasureUnit::Liter => 1_000.0,
        MeasureUnit::Ounce => GRAMS_PER_OUNCE,
        MeasureUnit::Pound => GRAMS_PER_POUND,
        MeasureUnit::Cup => ML_PER_CUP_METRIC,
        MeasureUnit::Tablespoon => ML_PER_TBSP,
        MeasureUnit::Teaspoon => ML_PER_TSP,
        MeasureUnit::FluidOunce => ML_PER_FL_OZ,
        MeasureUnit::Portion { gram_weight } => {
            if !gram_weight.is_finite() || gram_weight <= 0.0 {
                return Err(ValidationError::InvalidPortionWeight(gram_weight));
            }
            gram_weight
        }
    };
    Ok(q * factor)
}

/// Scales canonical per-100g/ml nutrition facts to any supported unit and quantity.
pub fn scale_nutrients(
    per_100: &NutrientsPer100,
    quantity: f64,
    unit: MeasureUnit,
) -> Result<ScaledNutrients, ValidationError> {
    validate_nutrients_per_100(per_100)?;
    let canonical = to_canonical_amount(quantity, unit)?;
    let scale = canonical / 100.0;

    Ok(ScaledNutrients {
        canonical_amount: canonical,
        kcal: per_100.kcal * scale,
        protein_g: per_100.protein_g * scale,
        carbs_g: per_100.carbs_g * scale,
        fat_g: per_100.fat_g * scale,
        fiber_g: per_100.fiber_g * scale,
        sugar_g: per_100.sugar_g * scale,
        sodium_mg: per_100.sodium_mg * scale,
    })
}

/// Converts kilograms to pounds.
pub fn kg_to_lb(kg: f64) -> f64 {
    kg * (1_000.0 / GRAMS_PER_POUND)
}

/// Converts pounds to kilograms.
pub fn lb_to_kg(lb: f64) -> f64 {
    lb * (GRAMS_PER_POUND / 1_000.0)
}

/// Converts centimeters to `(feet, remaining_inches)`.
pub fn cm_to_feet_inches(cm: f64) -> (u32, f64) {
    let total_inches = cm / CM_PER_INCH;
    let feet = (total_inches / 12.0).floor() as u32;
    let inches = total_inches - (f64::from(feet) * 12.0);
    (feet, (inches * 10.0).round() / 10.0)
}

/// Converts `(feet, inches)` to centimeters.
pub fn feet_inches_to_cm(feet: u32, inches: f64) -> f64 {
    ((f64::from(feet) * 12.0) + inches) * CM_PER_INCH
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portion_unit_mapping_and_wire_names() {
        assert_eq!(portion_unit_for(&MeasureUnit::Gram), PortionUnit::G);
        assert_eq!(portion_unit_for(&MeasureUnit::Kilogram), PortionUnit::Kg);
        assert_eq!(portion_unit_for(&MeasureUnit::Ounce), PortionUnit::Oz);
        assert_eq!(portion_unit_for(&MeasureUnit::Milliliter), PortionUnit::Ml);
        assert_eq!(portion_unit_for(&MeasureUnit::Liter), PortionUnit::L);
        assert_eq!(portion_unit_for(&MeasureUnit::Cup), PortionUnit::Serv);
        assert_eq!(portion_unit_for(&MeasureUnit::Pound), PortionUnit::Serv);
        assert_eq!(
            portion_unit_for(&MeasureUnit::Portion { gram_weight: 50.0 }),
            PortionUnit::Serv
        );
        assert_eq!(serde_json::to_string(&PortionUnit::L).unwrap(), r#""L""#);
        assert_eq!(
            serde_json::to_string(&PortionUnit::Serv).unwrap(),
            r#""serv""#
        );
    }

    fn sinigang_per_100() -> NutrientsPer100 {
        NutrientsPer100 {
            kcal: 92.0,
            protein_g: 7.4,
            carbs_g: 3.1,
            fat_g: 5.5,
            fiber_g: 0.9,
            sugar_g: 1.1,
            sodium_mg: 390.0,
        }
    }

    #[test]
    fn converts_all_supported_units() {
        assert!((to_canonical_amount(250.0, MeasureUnit::Gram).unwrap() - 250.0).abs() < 1e-6);
        assert!((to_canonical_amount(0.5, MeasureUnit::Kilogram).unwrap() - 500.0).abs() < 1e-6);
        assert!(
            (to_canonical_amount(2.0, MeasureUnit::Ounce).unwrap() - 56.699_046_25).abs() < 1e-6
        );
        assert!((to_canonical_amount(1.0, MeasureUnit::Pound).unwrap() - 453.592_37).abs() < 1e-6);
        assert!((to_canonical_amount(2.0, MeasureUnit::Cup).unwrap() - 480.0).abs() < 1e-6);
        assert!((to_canonical_amount(2.0, MeasureUnit::Tablespoon).unwrap() - 30.0).abs() < 1e-6);
        assert!((to_canonical_amount(3.0, MeasureUnit::Teaspoon).unwrap() - 15.0).abs() < 1e-6);
        assert!((to_canonical_amount(1.0, MeasureUnit::Liter).unwrap() - 1_000.0).abs() < 1e-6);
        assert!(
            (to_canonical_amount(1.0, MeasureUnit::FluidOunce).unwrap() - 29.573_529_562_5).abs()
                < 1e-6
        );
        assert!(
            (to_canonical_amount(1.5, MeasureUnit::Portion { gram_weight: 350.0 }).unwrap()
                - 525.0)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn scales_food_portion_nutrients_accurately() {
        // 1 bowl of Pork Sinigang (350g) -> 3.5x per-100g values
        let scaled = scale_nutrients(
            &sinigang_per_100(),
            1.0,
            MeasureUnit::Portion { gram_weight: 350.0 },
        )
        .unwrap();
        assert!((scaled.canonical_amount - 350.0).abs() < 1e-6);
        assert!((scaled.kcal - 322.0).abs() < 1e-6);
        assert!((scaled.protein_g - 25.9).abs() < 1e-6);
        assert!((scaled.sodium_mg - 1365.0).abs() < 1e-6);
    }

    #[test]
    fn converts_body_metrics_imperial_metric_round_trip() {
        let lb = kg_to_lb(74.2);
        assert!((lb - 163.583).abs() < 0.01);
        assert!((lb_to_kg(lb) - 74.2).abs() < 1e-6);

        let cm = feet_inches_to_cm(5, 8.0);
        assert!((cm - 172.72).abs() < 0.01);
        let (ft, inches) = cm_to_feet_inches(cm);
        assert_eq!(ft, 5);
        assert!((inches - 8.0).abs() < 0.1);
    }

    #[test]
    fn rejects_zero_or_invalid_portion_weight() {
        assert!(matches!(
            to_canonical_amount(0.0, MeasureUnit::Gram),
            Err(ValidationError::InvalidPositiveQuantity(_))
        ));
        assert!(matches!(
            to_canonical_amount(1.0, MeasureUnit::Portion { gram_weight: -10.0 }),
            Err(ValidationError::InvalidPortionWeight(_))
        ));
    }
}
