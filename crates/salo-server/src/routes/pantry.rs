//! The pantry: the user's own foods and recipes plus foods they saved from the shared catalog.

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::foods::{find_food_by_id, hydrate_food_rows, FoodDto};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct PantryQuery {
    pub q: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SavePantryItemRequest {
    pub food_id: String,
}

/// `kind` is `custom`, `saved` or `recipe`; `recipe_id` is set only for recipes.
#[derive(Debug, Serialize)]
pub struct PantryItemDto {
    pub kind: String,
    pub food: FoodDto,
    pub recipe_id: Option<String>,
}

const FOOD_COLUMNS: &str =
    "f.id, f.source, f.barcode, f.name, f.brand, f.base_unit, f.owner_user_id, \
    f.kcal_per_100, f.protein_per_100, f.carbs_per_100, f.fat_per_100, \
    f.fiber_per_100, f.sugar_per_100, f.sodium_mg_per_100";

/// Case-insensitive name/brand match; an empty needle matches everything.
const MATCH: &str =
    "(instr(lower(f.name), lower(?)) > 0 OR instr(lower(COALESCE(f.brand, '')), lower(?)) > 0)";

/// Lists the pantry ordered by kind (custom, recipe, saved) then name, optionally filtered by `q`.
pub async fn list_pantry(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(params): Query<PantryQuery>,
) -> AppResult<Json<Vec<PantryItemDto>>> {
    let needle = params.q.unwrap_or_default().trim().to_string();
    let mut items = Vec::new();

    let custom_sql = format!(
        "SELECT {FOOD_COLUMNS} FROM foods f WHERE f.owner_user_id = ? AND {MATCH} \
         AND f.id NOT IN (SELECT food_id FROM recipes) ORDER BY lower(f.name)"
    );
    let rows = sqlx::query(&custom_sql)
        .bind(&auth.user_id)
        .bind(&needle)
        .bind(&needle)
        .fetch_all(&state.pool)
        .await?;
    for food in hydrate_food_rows(&state.pool, rows).await? {
        items.push(PantryItemDto {
            kind: "custom".to_string(),
            food,
            recipe_id: None,
        });
    }

    let recipe_sql = format!(
        "SELECT {FOOD_COLUMNS}, r.id AS recipe_id FROM recipes r JOIN foods f ON f.id = r.food_id \
         WHERE r.user_id = ? AND {MATCH} ORDER BY lower(f.name)"
    );
    let rows = sqlx::query(&recipe_sql)
        .bind(&auth.user_id)
        .bind(&needle)
        .bind(&needle)
        .fetch_all(&state.pool)
        .await?;
    let recipe_ids: Vec<String> = rows.iter().map(|r| r.get("recipe_id")).collect();
    for (food, recipe_id) in hydrate_food_rows(&state.pool, rows)
        .await?
        .into_iter()
        .zip(recipe_ids)
    {
        items.push(PantryItemDto {
            kind: "recipe".to_string(),
            food,
            recipe_id: Some(recipe_id),
        });
    }

    let saved_sql = format!(
        "SELECT {FOOD_COLUMNS} FROM pantry_items p JOIN foods f ON f.id = p.food_id \
         WHERE p.user_id = ? AND {MATCH} ORDER BY lower(f.name)"
    );
    let rows = sqlx::query(&saved_sql)
        .bind(&auth.user_id)
        .bind(&needle)
        .bind(&needle)
        .fetch_all(&state.pool)
        .await?;
    for food in hydrate_food_rows(&state.pool, rows).await? {
        items.push(PantryItemDto {
            kind: "saved".to_string(),
            food,
            recipe_id: None,
        });
    }

    Ok(Json(items))
}

/// Saves a food to the pantry; saving it again changes nothing.
pub async fn save_pantry_item(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<SavePantryItemRequest>,
) -> AppResult<Json<PantryItemDto>> {
    Ok(Json(
        save_pantry_item_internal(&state.pool, &auth.user_id, &req.food_id).await?,
    ))
}

pub(crate) async fn save_pantry_item_internal(
    pool: &SqlitePool,
    user_id: &str,
    food_id: &str,
) -> AppResult<PantryItemDto> {
    let food = find_food_by_id(pool, user_id, food_id)
        .await?
        .ok_or_else(|| AppError::NotFound("food not found".to_string()))?;
    sqlx::query("INSERT OR IGNORE INTO pantry_items (user_id, food_id, added_at) VALUES (?, ?, ?)")
        .bind(user_id)
        .bind(&food.id)
        .bind(Utc::now().to_rfc3339())
        .execute(pool)
        .await?;
    Ok(PantryItemDto {
        kind: "saved".to_string(),
        food,
        recipe_id: None,
    })
}

/// Removes a saved food from the pantry (never the food itself); missing items are fine.
pub async fn remove_pantry_item(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(food_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    remove_pantry_item_internal(&state.pool, &auth.user_id, &food_id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

pub(crate) async fn remove_pantry_item_internal(
    pool: &SqlitePool,
    user_id: &str,
    food_id: &str,
) -> AppResult<()> {
    sqlx::query("DELETE FROM pantry_items WHERE user_id = ? AND food_id = ?")
        .bind(user_id)
        .bind(food_id)
        .execute(pool)
        .await?;
    Ok(())
}
