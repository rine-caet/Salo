//! SQLite initialization, WAL tuning, migrations, and Filipino/Japanese dish seeding.

use std::path::Path;
use std::str::FromStr;

use chrono::Utc;
use serde::Deserialize;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

/// Migrations bundled into this binary; shared by `init_db` and `db-check`.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

const COMMON_DISHES_JSON: &str = include_str!("../seed/common_dishes.json");

#[derive(Debug, Deserialize)]
struct SeedPortion {
    label: String,
    gram_weight: f64,
}

#[derive(Debug, Deserialize)]
struct SeedDish {
    id: String,
    name: String,
    brand: String,
    base_unit: String,
    kcal: f64,
    protein: f64,
    carbs: f64,
    fat: f64,
    fiber: f64,
    sugar: f64,
    sodium_mg: f64,
    portions: Vec<SeedPortion>,
}

/// Opens SQLite in WAL mode, runs schema migrations, and seeds built-in dishes.
pub async fn init_db(db_path: &Path) -> Result<SqlitePool, sqlx::Error> {
    if let Some(parent) = db_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }

    let url = format!("sqlite://{}", db_path.to_string_lossy());
    let options = SqliteConnectOptions::from_str(&url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true);

    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(options)
        .await?;

    MIGRATOR.run(&pool).await?;
    seed_common_dishes(&pool).await?;

    Ok(pool)
}

async fn seed_common_dishes(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let dishes: Vec<SeedDish> = serde_json::from_str(COMMON_DISHES_JSON)
        .expect("embedded common_dishes.json must be valid JSON");
    let now = Utc::now().to_rfc3339();

    let mut tx = pool.begin().await?;
    for dish in dishes {
        let inserted = sqlx::query(
            r#"
            INSERT OR IGNORE INTO foods (
                id, source, external_id, barcode, name, brand, owner_user_id,
                base_unit, kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
                fiber_per_100, sugar_per_100, sodium_mg_per_100, cached_at
            )
            VALUES (?, 'seed', ?, NULL, ?, ?, NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&dish.id)
        .bind(&dish.id)
        .bind(&dish.name)
        .bind(&dish.brand)
        .bind(&dish.base_unit)
        .bind(dish.kcal)
        .bind(dish.protein)
        .bind(dish.carbs)
        .bind(dish.fat)
        .bind(dish.fiber)
        .bind(dish.sugar)
        .bind(dish.sodium_mg)
        .bind(&now)
        .execute(&mut *tx)
        .await?;

        if inserted.rows_affected() > 0 {
            for (idx, p) in dish.portions.into_iter().enumerate() {
                let portion_id = format!("{}_p{}", dish.id, idx);
                sqlx::query(
                    r#"
                    INSERT OR IGNORE INTO food_portions (id, food_id, label, gram_weight)
                    VALUES (?, ?, ?, ?)
                    "#,
                )
                .bind(&portion_id)
                .bind(&dish.id)
                .bind(&p.label)
                .bind(p.gram_weight)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;
    Ok(())
}
