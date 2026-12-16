//! Anonymous USDA FoodData Central API client for whole and cooked foods.

use reqwest::Client;
use serde::Deserialize;

use crate::providers::ExternalFood;

#[derive(Debug, Deserialize)]
struct UsdaSearchResponse {
    #[serde(default)]
    foods: Vec<UsdaFood>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsdaFood {
    fdc_id: i64,
    description: String,
    brand_owner: Option<String>,
    serving_size: Option<f64>,
    serving_size_unit: Option<String>,
    #[serde(default)]
    food_nutrients: Vec<UsdaNutrient>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsdaNutrient {
    nutrient_id: Option<i64>,
    nutrient_name: Option<String>,
    value: Option<f64>,
}

/// Searches whole, branded, and survey foods via USDA FoodData Central.
pub async fn search_foods(
    client: &Client,
    api_key: &str,
    query: &str,
    limit: usize,
) -> Vec<ExternalFood> {
    let resp = match client
        .get("https://api.nal.usda.gov/fdc/v1/foods/search")
        .query(&[
            ("api_key", api_key),
            ("query", query),
            ("pageSize", &limit.to_string()),
        ])
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            tracing::warn!(status = %r.status(), "USDA FDC search non-200");
            return Vec::new();
        }
        Err(e) => {
            tracing::warn!(error = %e, "USDA FDC search failed");
            return Vec::new();
        }
    };

    let Ok(parsed) = resp.json::<UsdaSearchResponse>().await else {
        return Vec::new();
    };
    parsed
        .foods
        .into_iter()
        .filter_map(normalize_food)
        .collect()
}

fn normalize_food(f: UsdaFood) -> Option<ExternalFood> {
    let name = f.description.trim().to_string();
    if name.is_empty() {
        return None;
    }

    let mut kcal = 0.0;
    let mut protein = 0.0;
    let mut carbs = 0.0;
    let mut fat = 0.0;
    let mut fiber = 0.0;
    let mut sugar = 0.0;
    let mut sodium_mg = 0.0;

    for n in f.food_nutrients {
        let val = n.value.unwrap_or(0.0).max(0.0);
        match n.nutrient_id {
            Some(1008) => kcal = val,
            Some(1003) => protein = val,
            Some(1005) => carbs = val,
            Some(1004) => fat = val,
            Some(1079) => fiber = val,
            Some(2000) => sugar = val,
            Some(1093) => sodium_mg = val,
            _ => {
                if let Some(nname) = n.nutrient_name.as_deref() {
                    let low = nname.to_lowercase();
                    if low.contains("energy") && kcal == 0.0 {
                        kcal = val;
                    }
                }
            }
        }
    }

    if kcal == 0.0 && protein == 0.0 && carbs == 0.0 && fat == 0.0 {
        return None;
    }

    let is_liquid = f
        .serving_size_unit
        .as_deref()
        .map(|u| u.eq_ignore_ascii_case("ml"))
        .unwrap_or(false);

    let mut portions = Vec::new();
    if let Some(ss) = f.serving_size.filter(|s| *s > 0.0 && s.is_finite()) {
        let unit = f.serving_size_unit.as_deref().unwrap_or("g");
        portions.push((format!("1 serving ({ss:.0}{unit})"), ss));
    }

    Some(ExternalFood {
        id: format!("usda_{}", f.fdc_id),
        source: "usda",
        external_id: f.fdc_id.to_string(),
        barcode: None,
        name,
        brand: f
            .brand_owner
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty())
            .or_else(|| Some("USDA FoodData".to_string())),
        base_unit: if is_liquid { "milliliter" } else { "gram" },
        kcal_per_100: kcal,
        protein_per_100: protein,
        carbs_per_100: carbs,
        fat_per_100: fat,
        fiber_per_100: fiber,
        sugar_per_100: sugar,
        sodium_mg_per_100: sodium_mg,
        portions,
    })
}
