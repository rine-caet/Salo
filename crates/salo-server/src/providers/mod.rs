//! Privacy-proxied external nutrition database clients (Open Food Facts & USDA) with local caching.

pub mod openfoodfacts;
pub mod usda;
pub mod web_import;

use chrono::Utc;
use sqlx::SqlitePool;

/// Normalized food + portions payload returned by an external nutrition provider.
#[derive(Debug, Clone)]
pub struct ExternalFood {
    pub id: String,
    pub source: &'static str,
    pub external_id: String,
    pub barcode: Option<String>,
    pub name: String,
    pub brand: Option<String>,
    pub base_unit: &'static str,
    pub kcal_per_100: f64,
    pub protein_per_100: f64,
    pub carbs_per_100: f64,
    pub fat_per_100: f64,
    pub fiber_per_100: f64,
    pub sugar_per_100: f64,
    pub sodium_mg_per_100: f64,
    pub portions: Vec<(String, f64)>,
}

/// Caches a batch of externally resolved foods into SQLite idempotently.
pub async fn cache_external_foods(
    pool: &SqlitePool,
    items: &[ExternalFood],
) -> Result<(), sqlx::Error> {
    if items.is_empty() {
        return Ok(());
    }
    let now = Utc::now().to_rfc3339();
    let mut tx = pool.begin().await?;

    for item in items {
        let inserted = sqlx::query(
            r#"
            INSERT OR IGNORE INTO foods (
                id, source, external_id, barcode, name, brand, owner_user_id,
                base_unit, kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
                fiber_per_100, sugar_per_100, sodium_mg_per_100, cached_at
            )
            VALUES (?, ?, ?, ?, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&item.id)
        .bind(item.source)
        .bind(&item.external_id)
        .bind(&item.barcode)
        .bind(&item.name)
        .bind(&item.brand)
        .bind(item.base_unit)
        .bind(item.kcal_per_100)
        .bind(item.protein_per_100)
        .bind(item.carbs_per_100)
        .bind(item.fat_per_100)
        .bind(item.fiber_per_100)
        .bind(item.sugar_per_100)
        .bind(item.sodium_mg_per_100)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        if inserted.rows_affected() > 0 {
            for (idx, (label, grams)) in item.portions.iter().enumerate() {
                if *grams <= 0.0 || !grams.is_finite() {
                    continue;
                }
                let pid = format!("{}_p{}", item.id, idx);
                sqlx::query(
                    "INSERT OR IGNORE INTO food_portions (id, food_id, label, gram_weight) VALUES (?, ?, ?, ?)",
                )
                .bind(pid)
                .bind(&item.id)
                .bind(label)
                .bind(*grams)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    tx.commit().await?;
    Ok(())
}
