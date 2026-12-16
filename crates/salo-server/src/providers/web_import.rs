//! Anonymous webpage nutrition metadata extractor (`schema.org` JSON-LD `Recipe` / `NutritionInformation`).

use std::net::IpAddr;

use reqwest::{Client, Url};
use salo_core::NutrientsPer100;
use serde::Serialize;
use serde_json::Value;

use crate::error::{AppError, AppResult};

const MAX_HTML_BYTES: usize = 2 * 1024 * 1024;

/// Nutrition preview extracted from a public recipe or food webpage.
#[derive(Debug, Clone, Serialize)]
pub struct ImportedNutritionPreview {
    pub name: String,
    pub brand: Option<String>,
    pub serving_label: String,
    pub serving_grams: f64,
    pub nutrients_per_100: NutrientsPer100,
    pub per_serving: NutrientsPer100,
    pub source_url: String,
}

/// Validates that a user-supplied URL is a public `http://` or `https://` address (SSRF guard).
pub fn validate_public_url(raw: &str) -> AppResult<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("URL is required".to_string()));
    }

    let url =
        Url::parse(trimmed).map_err(|_| AppError::BadRequest("invalid URL format".to_string()))?;

    match url.scheme() {
        "http" | "https" => {}
        _ => {
            return Err(AppError::BadRequest(
                "only http:// and https:// URLs are allowed".to_string(),
            ))
        }
    }

    let host = url
        .host_str()
        .ok_or_else(|| AppError::BadRequest("URL must include a hostname".to_string()))?;
    let host_lower = host.trim_matches(['[', ']']).to_lowercase();

    if host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
    {
        return Err(AppError::BadRequest(
            "local or private network URLs are not allowed".to_string(),
        ));
    }

    if let Ok(ip) = host_lower.parse::<IpAddr>() {
        let forbidden = match ip {
            IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
            }
            IpAddr::V6(v6) => {
                v6.is_loopback()
                    || v6.is_unspecified()
                    || v6.is_unique_local()
                    || v6.is_unicast_link_local()
            }
        };
        if forbidden {
            return Err(AppError::BadRequest(
                "local or private IP addresses are not allowed".to_string(),
            ));
        }
    }

    Ok(url)
}

/// Fetches a public webpage anonymously and extracts structured nutrition metadata if present.
pub async fn fetch_and_extract(
    client: &Client,
    raw_url: &str,
) -> AppResult<ImportedNutritionPreview> {
    let url = validate_public_url(raw_url)?;
    let resp = client
        .get(url.clone())
        .header("Accept", "text/html,application/xhtml+xml")
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("could not fetch webpage: {e}")))?;

    if !resp.status().is_success() {
        return Err(AppError::BadRequest(format!(
            "webpage returned HTTP {}",
            resp.status()
        )));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| AppError::BadRequest(format!("failed reading webpage: {e}")))?;
    let slice = if bytes.len() > MAX_HTML_BYTES {
        &bytes[..MAX_HTML_BYTES]
    } else {
        &bytes
    };
    let html = String::from_utf8_lossy(slice);

    extract_nutrition_from_html(&html, url.as_str()).ok_or_else(|| {
        AppError::NotFound(
            "no structured nutrition metadata found on that webpage — try copying and pasting the nutrition text instead"
                .to_string(),
        )
    })
}

/// Extracts `schema.org` `Recipe` / `NutritionInformation` JSON-LD from raw HTML.
pub fn extract_nutrition_from_html(
    html: &str,
    source_url: &str,
) -> Option<ImportedNutritionPreview> {
    let blocks = extract_json_ld_blocks(html);
    for block in blocks {
        let Ok(parsed) = serde_json::from_str::<Value>(&block) else {
            continue;
        };
        if let Some(found) = find_nutrition_in_value(&parsed, source_url, None) {
            return Some(found);
        }
    }
    None
}

fn extract_json_ld_blocks(html: &str) -> Vec<String> {
    let lower = html.to_lowercase();
    let mut blocks = Vec::new();
    let mut search_from = 0;

    while let Some(rel_start) = lower[search_from..].find("<script") {
        let tag_start = search_from + rel_start;
        let Some(rel_gt) = lower[tag_start..].find('>') else {
            break;
        };
        let open_end = tag_start + rel_gt + 1;
        let tag_attrs = &lower[tag_start..open_end];

        let Some(rel_close) = lower[open_end..].find("</script>") else {
            break;
        };
        let close_start = open_end + rel_close;

        if tag_attrs.contains("application/ld+json") {
            blocks.push(html[open_end..close_start].trim().to_string());
        }
        search_from = close_start + "</script>".len();
    }

    blocks
}

fn find_nutrition_in_value(
    val: &Value,
    source_url: &str,
    fallback_name: Option<&str>,
) -> Option<ImportedNutritionPreview> {
    match val {
        Value::Array(arr) => {
            for item in arr {
                if let Some(found) = find_nutrition_in_value(item, source_url, fallback_name) {
                    return Some(found);
                }
            }
            None
        }
        Value::Object(map) => {
            let obj_name = map
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or(fallback_name);

            if is_type(map.get("@type"), "Recipe") {
                if let Some(nut_val) = map.get("nutrition") {
                    if let Some(preview) = build_preview_from_nutrition(
                        nut_val,
                        obj_name.unwrap_or("Imported Recipe"),
                        map.get("author").and_then(extract_author_name),
                        source_url,
                    ) {
                        return Some(preview);
                    }
                }
            }

            if is_type(map.get("@type"), "NutritionInformation") {
                if let Some(preview) = build_preview_from_nutrition(
                    val,
                    obj_name.unwrap_or("Imported Food"),
                    None,
                    source_url,
                ) {
                    return Some(preview);
                }
            }

            if let Some(graph) = map.get("@graph") {
                if let Some(found) = find_nutrition_in_value(graph, source_url, obj_name) {
                    return Some(found);
                }
            }

            for (k, v) in map {
                if k == "@graph" {
                    continue;
                }
                if v.is_object() || v.is_array() {
                    if let Some(found) = find_nutrition_in_value(v, source_url, obj_name) {
                        return Some(found);
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn build_preview_from_nutrition(
    nut: &Value,
    name: &str,
    author: Option<String>,
    source_url: &str,
) -> Option<ImportedNutritionPreview> {
    let obj = nut.as_object()?;
    let kcal = parse_nutrient_number(obj.get("calories")).unwrap_or(0.0);
    let protein_g = parse_nutrient_number(obj.get("proteinContent")).unwrap_or(0.0);
    let carbs_g = parse_nutrient_number(obj.get("carbohydrateContent")).unwrap_or(0.0);
    let fat_g = parse_nutrient_number(obj.get("fatContent")).unwrap_or(0.0);

    if kcal <= 0.0 && protein_g <= 0.0 && carbs_g <= 0.0 && fat_g <= 0.0 {
        return None;
    }

    let fiber_g = parse_nutrient_number(obj.get("fiberContent")).unwrap_or(0.0);
    let sugar_g = parse_nutrient_number(obj.get("sugarContent")).unwrap_or(0.0);
    let sodium_mg = parse_sodium_mg(obj.get("sodiumContent")).unwrap_or(0.0);

    let serving_label = obj
        .get("servingSize")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1 serving")
        .to_string();

    let serving_grams = parse_serving_grams(&serving_label).unwrap_or(100.0);
    let factor = 100.0 / serving_grams;

    let per_serving = NutrientsPer100 {
        kcal,
        protein_g,
        carbs_g,
        fat_g,
        fiber_g,
        sugar_g,
        sodium_mg,
    };

    let nutrients_per_100 = NutrientsPer100 {
        kcal: round_1(kcal * factor),
        protein_g: round_1(protein_g * factor),
        carbs_g: round_1(carbs_g * factor),
        fat_g: round_1(fat_g * factor),
        fiber_g: round_1(fiber_g * factor),
        sugar_g: round_1(sugar_g * factor),
        sodium_mg: round_1(sodium_mg * factor),
    };

    let brand = author.or_else(|| {
        Url::parse(source_url)
            .ok()
            .and_then(|u| u.host_str().map(ToString::to_string))
    });

    Some(ImportedNutritionPreview {
        name: name.to_string(),
        brand,
        serving_label,
        serving_grams,
        nutrients_per_100,
        per_serving,
        source_url: source_url.to_string(),
    })
}

fn is_type(ty: Option<&Value>, target: &str) -> bool {
    match ty {
        Some(Value::String(s)) => {
            s.eq_ignore_ascii_case(target) || s.ends_with(&format!("/{target}"))
        }
        Some(Value::Array(arr)) => arr.iter().any(|v| is_type(Some(v), target)),
        _ => false,
    }
}

fn extract_author_name(val: &Value) -> Option<String> {
    match val {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Object(m) => m
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string),
        Value::Array(arr) => arr.iter().find_map(extract_author_name),
        _ => None,
    }
}

fn parse_nutrient_number(val: Option<&Value>) -> Option<f64> {
    let v = val?;
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite() && *x >= 0.0),
        Value::String(s) => extract_first_number(s).filter(|x| *x >= 0.0),
        _ => None,
    }
}

fn parse_sodium_mg(val: Option<&Value>) -> Option<f64> {
    let v = val?;
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite() && *x >= 0.0),
        Value::String(s) => {
            let num = extract_first_number(s).filter(|x| *x >= 0.0)?;
            let low = s.to_lowercase();
            if low.contains("mg") {
                Some(num)
            } else if low.contains('g') {
                Some(num * 1_000.0)
            } else {
                Some(num)
            }
        }
        _ => None,
    }
}

fn parse_serving_grams(label: &str) -> Option<f64> {
    let lower = label.to_lowercase();
    let bytes = lower.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'g' || (b == b'm' && bytes.get(idx + 1) == Some(&b'l')) {
            // Walk backwards skipping optional spaces to grab the preceding number
            let mut end = idx;
            while end > 0 && bytes[end - 1].is_ascii_whitespace() {
                end -= 1;
            }
            let mut start = end;
            while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
                start -= 1;
            }
            if start < end {
                if let Ok(n) = lower[start..end].parse::<f64>() {
                    if n > 0.0 && n.is_finite() {
                        return Some(n);
                    }
                }
            }
        }
    }
    None
}

fn extract_first_number(s: &str) -> Option<f64> {
    let mut started = false;
    let mut buf = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() || (ch == '.' && started && !buf.contains('.')) {
            started = true;
            buf.push(ch);
        } else if started {
            break;
        }
    }
    buf.parse::<f64>().ok().filter(|n| n.is_finite())
}

#[inline]
fn round_1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_wordpress_graph_recipe_nutrition() {
        let html = r#"
        <html><head>
        <script type="application/ld+json">
        {
          "@context": "https://schema.org",
          "@graph": [
            { "@type": "WebSite", "name": "Example Cooking" },
            {
              "@type": "Recipe",
              "name": "Chicken Adobo",
              "author": { "@type": "Person", "name": "Home Kitchen" },
              "nutrition": {
                "@type": "NutritionInformation",
                "calories": "370 kcal",
                "proteinContent": "33 g",
                "carbohydrateContent": "8.4 g",
                "fatContent": "22.4 g",
                "fiberContent": "0.4 g",
                "sugarContent": "3.6 g",
                "sodiumContent": "1080 mg",
                "servingSize": "1 serving (200g)"
              }
            }
          ]
        }
        </script>
        </head><body></body></html>
        "#;

        let res = extract_nutrition_from_html(html, "https://example.com/adobo").unwrap();
        assert_eq!(res.name, "Chicken Adobo");
        assert_eq!(res.brand.as_deref(), Some("Home Kitchen"));
        assert_eq!(res.serving_grams, 200.0);
        assert_eq!(res.per_serving.kcal, 370.0);
        assert_eq!(res.nutrients_per_100.kcal, 185.0);
        assert_eq!(res.nutrients_per_100.protein_g, 16.5);
        assert_eq!(res.nutrients_per_100.sodium_mg, 540.0);
    }

    #[test]
    fn rejects_private_and_loopback_urls() {
        assert!(validate_public_url("http://127.0.0.1:8080").is_err());
        assert!(validate_public_url("http://localhost/admin").is_err());
        assert!(validate_public_url("http://192.168.1.42:8080").is_err());
        assert!(validate_public_url("file:///etc/passwd").is_err());
        assert!(validate_public_url("https://www.justonecookbook.com/gyudon/").is_ok());
    }
}
