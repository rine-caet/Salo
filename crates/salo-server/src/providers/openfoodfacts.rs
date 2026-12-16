//! Anonymous Open Food Facts API client for barcodes and packaged products.

use reqwest::Client;
use serde::Deserialize;

use crate::providers::ExternalFood;

#[derive(Debug, Deserialize)]
struct OffBarcodeResponse {
    status: Option<i32>,
    product: Option<OffProduct>,
}

#[derive(Debug, Deserialize)]
struct OffSearchResponse {
    #[serde(default)]
    products: Vec<OffProduct>,
}

#[derive(Debug, Deserialize)]
struct OffProduct {
    code: Option<String>,
    product_name: Option<String>,
    brands: Option<String>,
    serving_size: Option<String>,
    serving_quantity: Option<serde_json::Value>,
    quantity: Option<String>,
    nutriments: Option<OffNutriments>,
}

#[derive(Debug, Deserialize, Default)]
struct OffNutriments {
    #[serde(rename = "energy-kcal_100g")]
    energy_kcal_100g: Option<f64>,
    proteins_100g: Option<f64>,
    carbohydrates_100g: Option<f64>,
    fat_100g: Option<f64>,
    fiber_100g: Option<f64>,
    sugars_100g: Option<f64>,
    sodium_100g: Option<f64>,
}

/// Looks up a single product barcode via Open Food Facts.
pub async fn lookup_barcode(client: &Client, barcode: &str) -> Option<ExternalFood> {
    let url = format!(
        "https://world.openfoodfacts.org/api/v2/product/{}.json?fields=code,product_name,brands,serving_size,serving_quantity,quantity,nutriments",
        barcode.trim()
    );

    let resp = match client.get(&url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            tracing::warn!(status = %r.status(), "Open Food Facts barcode lookup non-200");
            return None;
        }
        Err(e) => {
            tracing::warn!(error = %e, "Open Food Facts barcode request failed");
            return None;
        }
    };

    let parsed: OffBarcodeResponse = resp.json().await.ok()?;
    if parsed.status != Some(1) {
        return None;
    }
    parsed.product.and_then(normalize_product)
}

/// Searches packaged foods/drinks via Open Food Facts.
pub async fn search_products(client: &Client, query: &str, limit: usize) -> Vec<ExternalFood> {
    let resp = match client
        .get("https://world.openfoodfacts.org/cgi/search.pl")
        .query(&[
            ("search_terms", query),
            ("search_simple", "1"),
            ("action", "process"),
            ("json", "1"),
            ("page_size", &limit.to_string()),
            (
                "fields",
                "code,product_name,brands,serving_size,serving_quantity,quantity,nutriments",
            ),
        ])
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            tracing::warn!(status = %r.status(), "Open Food Facts search non-200");
            return Vec::new();
        }
        Err(e) => {
            tracing::warn!(error = %e, "Open Food Facts search failed");
            return Vec::new();
        }
    };

    let Ok(parsed) = resp.json::<OffSearchResponse>().await else {
        return Vec::new();
    };
    parsed
        .products
        .into_iter()
        .filter_map(normalize_product)
        .collect()
}

fn normalize_product(p: OffProduct) -> Option<ExternalFood> {
    let name = p.product_name?.trim().to_string();
    if name.is_empty() {
        return None;
    }
    let code = p.code?.trim().to_string();
    if code.is_empty() {
        return None;
    }
    let nut = p.nutriments.unwrap_or_default();
    let kcal = nut.energy_kcal_100g.unwrap_or(0.0).max(0.0);
    let protein = nut.proteins_100g.unwrap_or(0.0).max(0.0);
    let carbs = nut.carbohydrates_100g.unwrap_or(0.0).max(0.0);
    let fat = nut.fat_100g.unwrap_or(0.0).max(0.0);

    // Skip empty placeholder items without macro data.
    if kcal == 0.0 && protein == 0.0 && carbs == 0.0 && fat == 0.0 {
        return None;
    }

    let is_liquid = p
        .quantity
        .as_deref()
        .map(|q| q.to_lowercase().contains("ml") || q.to_lowercase().ends_with('l'))
        .unwrap_or(false);

    let mut portions = Vec::new();
    if let Some(sq) = p.serving_quantity.and_then(parse_json_f64) {
        if sq > 0.0 && sq.is_finite() {
            let label = p
                .serving_size
                .as_deref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    format!("1 serving ({sq:.0}{})", if is_liquid { "ml" } else { "g" })
                });
            portions.push((label, sq));
        }
    }

    Some(ExternalFood {
        id: format!("off_{code}"),
        source: "openfoodfacts",
        external_id: code.clone(),
        barcode: Some(code),
        name,
        brand: p
            .brands
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty()),
        base_unit: if is_liquid { "milliliter" } else { "gram" },
        kcal_per_100: kcal,
        protein_per_100: protein,
        carbs_per_100: carbs,
        fat_per_100: fat,
        fiber_per_100: nut.fiber_100g.unwrap_or(0.0).max(0.0),
        sugar_per_100: nut.sugars_100g.unwrap_or(0.0).max(0.0),
        // OFF reports sodium_100g in grams; convert to milligrams.
        sodium_mg_per_100: (nut.sodium_100g.unwrap_or(0.0).max(0.0)) * 1_000.0,
        portions,
    })
}

fn parse_json_f64(v: serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}
