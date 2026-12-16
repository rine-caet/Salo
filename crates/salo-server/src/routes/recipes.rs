//! Home-cooked recipe builder routes (`recipes` + linked `foods` row).

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use salo_core::{
    calculate_recipe_per_100, scale_nutrients, validate_positive_finite, MeasureUnit,
    NutrientsPer100,
};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::routes::foods::{client_id_or_new, find_food_by_id, FoodDto};
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct RecipeIngredientInput {
    pub food_id: String,
    pub amount: f64,
    pub portion_label: String,
    pub unit: MeasureUnit,
}

#[derive(Debug, Deserialize)]
pub struct CreateRecipeRequest {
    pub name: String,
    pub servings_count: f64,
    pub total_cooked_weight_g: Option<f64>,
    pub notes: Option<String>,
    pub ingredients: Vec<RecipeIngredientInput>,
}

#[derive(Debug, Serialize)]
pub struct RecipeIngredientDto {
    pub id: String,
    pub ingredient_food_id: Option<String>,
    pub ingredient_name: String,
    pub amount: f64,
    pub portion_label: String,
    pub gram_weight: f64,
}

#[derive(Debug, Serialize)]
pub struct RecipeDto {
    pub id: String,
    pub food_id: String,
    pub name: String,
    pub servings_count: f64,
    pub total_cooked_weight_g: f64,
    pub notes: Option<String>,
    pub nutrients_per_100: NutrientsPer100,
    pub nutrients_per_serving: NutrientsPer100,
    pub ingredients: Vec<RecipeIngredientDto>,
}

/// A recipe row joined to its backing food; callers add the `WHERE` clause.
const RECIPE_SELECT: &str = r#"
    SELECT r.id, r.food_id, r.servings_count, r.total_cooked_weight_g, r.notes,
           f.name, f.kcal_per_100, f.protein_per_100, f.carbs_per_100, f.fat_per_100,
           f.fiber_per_100, f.sugar_per_100, f.sodium_mg_per_100
    FROM recipes r
    JOIN foods f ON f.id = r.food_id
"#;

/// Lists all saved recipes owned by the signed-in user.
pub async fn list_recipes(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<RecipeDto>>> {
    let rows = sqlx::query(&format!(
        "{RECIPE_SELECT} WHERE r.user_id = ? ORDER BY r.updated_at DESC"
    ))
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(recipe_from_row(&state.pool, r).await?);
    }
    Ok(Json(out))
}

/// One of the user's recipes with its ingredients and nutrition, if they have it.
pub(crate) async fn load_recipe(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<Option<RecipeDto>> {
    let row = sqlx::query(&format!("{RECIPE_SELECT} WHERE r.id = ? AND r.user_id = ?"))
        .bind(id)
        .bind(user_id)
        .fetch_optional(pool)
        .await?;
    match row {
        Some(r) => Ok(Some(recipe_from_row(pool, r).await?)),
        None => Ok(None),
    }
}

async fn recipe_from_row(pool: &SqlitePool, r: SqliteRow) -> AppResult<RecipeDto> {
    let recipe_id: String = r.get("id");
    let ingredients = load_recipe_ingredients(pool, &recipe_id).await?;
    let per_100 = NutrientsPer100 {
        kcal: r.get("kcal_per_100"),
        protein_g: r.get("protein_per_100"),
        carbs_g: r.get("carbs_per_100"),
        fat_g: r.get("fat_per_100"),
        fiber_g: r.get("fiber_per_100"),
        sugar_g: r.get("sugar_per_100"),
        sodium_mg: r.get("sodium_mg_per_100"),
    };
    let servings: f64 = r.get("servings_count");
    let cooked_g: f64 = r.get("total_cooked_weight_g");
    let per_serving = scale_per_serving(&per_100, cooked_g / servings);

    Ok(RecipeDto {
        id: recipe_id,
        food_id: r.get("food_id"),
        name: r.get("name"),
        servings_count: servings,
        total_cooked_weight_g: cooked_g,
        notes: r.get("notes"),
        nutrients_per_100: per_100,
        nutrients_per_serving: per_serving,
        ingredients,
    })
}

/// A validated recipe request with its ingredients looked up and the nutrition computed.
struct ResolvedRecipe<'a> {
    name: String,
    servings: f64,
    cooked_weight_g: f64,
    per_100: NutrientsPer100,
    ingredients: Vec<(FoodDto, &'a RecipeIngredientInput, f64)>,
}

impl ResolvedRecipe<'_> {
    fn serving_g(&self) -> f64 {
        self.cooked_weight_g / self.servings
    }

    fn portion_label(&self) -> String {
        format!("1 serving ({:.0}g)", self.serving_g())
    }
}

async fn resolve_recipe<'a>(
    pool: &SqlitePool,
    user_id: &str,
    req: &'a CreateRecipeRequest,
) -> AppResult<ResolvedRecipe<'a>> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest("recipe name is required".to_string()));
    }
    let servings = validate_positive_finite(req.servings_count)?;
    if req.ingredients.is_empty() {
        return Err(AppError::BadRequest(
            "recipe must include at least one ingredient".to_string(),
        ));
    }

    let mut ingredients = Vec::with_capacity(req.ingredients.len());
    let mut raw_sum_grams = 0.0;

    for ing in &req.ingredients {
        let food = find_food_by_id(pool, user_id, &ing.food_id)
            .await?
            .ok_or_else(|| {
                AppError::NotFound(format!("ingredient food '{}' not found", ing.food_id))
            })?;
        let scaled = scale_nutrients(&food.nutrients_per_100, ing.amount, ing.unit)?;
        raw_sum_grams += scaled.canonical_amount;
        ingredients.push((food, ing, scaled.canonical_amount));
    }

    let cooked_weight_g = match req.total_cooked_weight_g {
        Some(w) => validate_positive_finite(w)?,
        None => raw_sum_grams,
    };

    let calc_input: Vec<(NutrientsPer100, f64)> = ingredients
        .iter()
        .map(|(food, _, g)| (food.nutrients_per_100, *g))
        .collect();
    let per_100 = calculate_recipe_per_100(&calc_input, cooked_weight_g)?;

    Ok(ResolvedRecipe {
        name,
        servings,
        cooked_weight_g,
        per_100,
        ingredients,
    })
}

async fn insert_ingredients(
    conn: &mut SqliteConnection,
    recipe_id: &str,
    resolved: ResolvedRecipe<'_>,
) -> AppResult<Vec<RecipeIngredientDto>> {
    let mut dtos = Vec::with_capacity(resolved.ingredients.len());
    for (food, ing, gram_weight) in resolved.ingredients {
        let ing_id = Uuid::new_v4().to_string();
        sqlx::query(
            r#"
            INSERT INTO recipe_ingredients (
                id, recipe_id, ingredient_food_id, ingredient_name, amount, portion_label, gram_weight
            )
            VALUES (?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&ing_id)
        .bind(recipe_id)
        .bind(&food.id)
        .bind(&food.name)
        .bind(ing.amount)
        .bind(ing.portion_label.trim())
        .bind(gram_weight)
        .execute(&mut *conn)
        .await?;

        dtos.push(RecipeIngredientDto {
            id: ing_id,
            ingredient_food_id: Some(food.id),
            ingredient_name: food.name,
            amount: ing.amount,
            portion_label: ing.portion_label.trim().to_string(),
            gram_weight,
        });
    }
    Ok(dtos)
}

/// Creates a custom home-cooked recipe and a linked loggable `foods` entry.
pub async fn create_recipe(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<CreateRecipeRequest>,
) -> AppResult<Json<RecipeDto>> {
    let (recipe, _) = create_recipe_internal(&state.pool, &auth.user_id, None, req).await?;
    Ok(Json(recipe))
}

/// Creates a recipe and its food under the client's `(recipe id, food id)`, or new server ids.
/// A replay of the same recipe id returns the stored recipe with `true`. A recipe id of another
/// user's, or a food id already taken without its recipe, is a 409.
pub(crate) async fn create_recipe_internal(
    pool: &SqlitePool,
    user_id: &str,
    ids: Option<(&str, &str)>,
    req: CreateRecipeRequest,
) -> AppResult<(RecipeDto, bool)> {
    let recipe_id = client_id_or_new(ids.map(|(recipe_id, _)| recipe_id), "rec_")?;
    let food_id = client_id_or_new(ids.map(|(_, food_id)| food_id), "rfood_")?;
    let resolved = resolve_recipe(pool, user_id, &req).await?;
    let (name, servings, cooked_weight_g, per_100) = (
        resolved.name.clone(),
        resolved.servings,
        resolved.cooked_weight_g,
        resolved.per_100,
    );
    let serving_g = resolved.serving_g();
    let portion_label = resolved.portion_label();

    let now = Utc::now().to_rfc3339();

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let owner: Option<String> = sqlx::query_scalar("SELECT user_id FROM recipes WHERE id = ?")
        .bind(&recipe_id)
        .fetch_optional(&mut *tx)
        .await?;
    match owner {
        Some(owner) if owner == user_id => {
            drop(tx);
            let stored = load_recipe(pool, user_id, &recipe_id)
                .await?
                .ok_or_else(|| AppError::Internal("failed to reload recipe".to_string()))?;
            return Ok((stored, true));
        }
        Some(_) => return Err(AppError::Conflict("recipe id already exists".to_string())),
        None => {}
    }
    let food_taken: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM foods WHERE id = ?)")
        .bind(&food_id)
        .fetch_one(&mut *tx)
        .await?;
    if food_taken {
        return Err(AppError::Conflict(
            "recipe food id already exists".to_string(),
        ));
    }

    sqlx::query(
        r#"
        INSERT INTO foods (
            id, source, external_id, barcode, name, brand, owner_user_id,
            base_unit, kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
            fiber_per_100, sugar_per_100, sodium_mg_per_100, cached_at
        )
        VALUES (?, 'recipe', ?, NULL, ?, 'Home Recipe', ?, 'gram', ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&food_id)
    .bind(&recipe_id)
    .bind(&name)
    .bind(user_id)
    .bind(per_100.kcal)
    .bind(per_100.protein_g)
    .bind(per_100.carbs_g)
    .bind(per_100.fat_g)
    .bind(per_100.fiber_g)
    .bind(per_100.sugar_g)
    .bind(per_100.sodium_mg)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    sqlx::query("INSERT INTO food_portions (id, food_id, label, gram_weight) VALUES (?, ?, ?, ?)")
        .bind(format!("{food_id}_p0"))
        .bind(&food_id)
        .bind(&portion_label)
        .bind(serving_g)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        r#"
        INSERT INTO recipes (
            id, user_id, food_id, servings_count, total_cooked_weight_g, notes, created_at, updated_at
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&recipe_id)
    .bind(user_id)
    .bind(&food_id)
    .bind(servings)
    .bind(cooked_weight_g)
    .bind(&req.notes)
    .bind(&now)
    .bind(&now)
    .execute(&mut *tx)
    .await?;

    let ingredient_dtos = insert_ingredients(&mut tx, &recipe_id, resolved).await?;
    tx.commit().await?;

    Ok((
        RecipeDto {
            id: recipe_id,
            food_id,
            name,
            servings_count: servings,
            total_cooked_weight_g: cooked_weight_g,
            notes: req.notes,
            nutrients_per_100: per_100,
            nutrients_per_serving: scale_per_serving(&per_100, serving_g),
            ingredients: ingredient_dtos,
        },
        false,
    ))
}

/// Replaces a recipe's body and recomputes its backing food and serving portion in one
/// transaction. Past diary entries keep their snapshots.
pub async fn update_recipe(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<CreateRecipeRequest>,
) -> AppResult<Json<RecipeDto>> {
    Ok(Json(
        update_recipe_internal(&state.pool, &auth.user_id, &id, req).await?,
    ))
}

pub(crate) async fn update_recipe_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: CreateRecipeRequest,
) -> AppResult<RecipeDto> {
    let resolved = resolve_recipe(pool, user_id, &req).await?;
    let (name, servings, cooked_weight_g, per_100) = (
        resolved.name.clone(),
        resolved.servings,
        resolved.cooked_weight_g,
        resolved.per_100,
    );
    let serving_g = resolved.serving_g();
    let portion_label = resolved.portion_label();
    let now = Utc::now().to_rfc3339();

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let food_id: String =
        sqlx::query_scalar("SELECT food_id FROM recipes WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("recipe not found".to_string()))?;

    sqlx::query(
        r#"
        UPDATE foods
        SET name = ?, kcal_per_100 = ?, protein_per_100 = ?, carbs_per_100 = ?, fat_per_100 = ?,
            fiber_per_100 = ?, sugar_per_100 = ?, sodium_mg_per_100 = ?, cached_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&name)
    .bind(per_100.kcal)
    .bind(per_100.protein_g)
    .bind(per_100.carbs_g)
    .bind(per_100.fat_g)
    .bind(per_100.fiber_g)
    .bind(per_100.sugar_g)
    .bind(per_100.sodium_mg)
    .bind(&now)
    .bind(&food_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE food_portions SET label = ?, gram_weight = ? WHERE id = ?")
        .bind(&portion_label)
        .bind(serving_g)
        .bind(format!("{food_id}_p0"))
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        "UPDATE recipes SET servings_count = ?, total_cooked_weight_g = ?, notes = ?, updated_at = ? WHERE id = ?",
    )
    .bind(servings)
    .bind(cooked_weight_g)
    .bind(&req.notes)
    .bind(&now)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM recipe_ingredients WHERE recipe_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let ingredient_dtos = insert_ingredients(&mut tx, id, resolved).await?;
    tx.commit().await?;

    Ok(RecipeDto {
        id: id.to_string(),
        food_id,
        name,
        servings_count: servings,
        total_cooked_weight_g: cooked_weight_g,
        notes: req.notes,
        nutrients_per_100: per_100,
        nutrients_per_serving: scale_per_serving(&per_100, serving_g),
        ingredients: ingredient_dtos,
    })
}

/// Deletes a user recipe and its linked `foods` row (diary snapshots remain intact via `ON DELETE SET NULL`).
pub async fn delete_recipe(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_recipe_internal(&state.pool, &auth.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

/// Deletes one of the user's recipes; not found when there is none under `id`.
pub(crate) async fn delete_recipe_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    // Deleting the linked food cascades to `recipes` and `recipe_ingredients`,
    // while `diary_entries.food_id` becomes NULL and keeps its nutrient snapshots.
    let res = sqlx::query(
        "DELETE FROM foods WHERE owner_user_id = ?
           AND id = (SELECT food_id FROM recipes WHERE id = ? AND user_id = ?)",
    )
    .bind(user_id)
    .bind(id)
    .bind(user_id)
    .execute(pool)
    .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("recipe not found".to_string()));
    }
    Ok(())
}

async fn load_recipe_ingredients(
    pool: &SqlitePool,
    recipe_id: &str,
) -> AppResult<Vec<RecipeIngredientDto>> {
    let rows = sqlx::query(
        r#"
        SELECT id, ingredient_food_id, ingredient_name, amount, portion_label, gram_weight
        FROM recipe_ingredients
        WHERE recipe_id = ?
        "#,
    )
    .bind(recipe_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| RecipeIngredientDto {
            id: r.get("id"),
            ingredient_food_id: r.get("ingredient_food_id"),
            ingredient_name: r.get("ingredient_name"),
            amount: r.get("amount"),
            portion_label: r.get("portion_label"),
            gram_weight: r.get("gram_weight"),
        })
        .collect())
}

fn scale_per_serving(per_100: &NutrientsPer100, serving_g: f64) -> NutrientsPer100 {
    let s = serving_g / 100.0;
    NutrientsPer100 {
        kcal: per_100.kcal * s,
        protein_g: per_100.protein_g * s,
        carbs_g: per_100.carbs_g * s,
        fat_g: per_100.fat_g * s,
        fiber_g: per_100.fiber_g * s,
        sugar_g: per_100.sugar_g * s,
        sodium_mg: per_100.sodium_mg * s,
    }
}
