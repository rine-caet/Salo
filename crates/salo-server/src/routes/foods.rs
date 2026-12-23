//! Food search, barcode lookup, external caching, and custom food CRUD.

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::Json;
use chrono::Utc;
use salo_core::{validate_nutrients_per_100, BaseUnit, FoodPortion, NutrientsPer100};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::providers::web_import::{self, ImportedNutritionPreview};
use crate::providers::{cache_external_foods, openfoodfacts, usda};
use crate::routes::settings::get_effective_usda_key;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
    pub include_external: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct FoodDto {
    pub id: String,
    pub source: String,
    pub barcode: Option<String>,
    pub name: String,
    pub brand: Option<String>,
    pub base_unit: String,
    pub owner_user_id: Option<String>,
    pub nutrients_per_100: NutrientsPer100,
    pub portions: Vec<FoodPortion>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCustomFoodRequest {
    pub name: String,
    pub brand: Option<String>,
    pub barcode: Option<String>,
    pub base_unit: BaseUnit,
    pub nutrients_per_100: NutrientsPer100,
    #[serde(default)]
    pub portions: Vec<FoodPortion>,
}

/// Searches local SQLite FTS5 catalog and optionally proxies Open Food Facts + USDA.
pub async fn search_foods(
    auth: AuthUser,
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
) -> AppResult<Json<Vec<FoodDto>>> {
    let raw_q = params.q.unwrap_or_default();
    let trimmed = raw_q.trim();

    if trimmed.is_empty() {
        let initial = fetch_foods_default(&state.pool, &auth.user_id, 40).await?;
        return Ok(Json(initial));
    }

    let mut local = search_local_fts(&state.pool, &auth.user_id, trimmed, 25).await?;
    let include_external = params.include_external.unwrap_or(true);

    if include_external && state.config.external_lookups && trimmed.len() >= 2 && local.len() < 8 {
        let usda_key = get_effective_usda_key(&state.pool, &state.config).await;
        let (off_items, usda_items) = tokio::join!(
            openfoodfacts::search_products(&state.http, trimmed, 8),
            usda::search_foods(&state.http, &usda_key, trimmed, 8)
        );
        let mut combined = off_items;
        combined.extend(usda_items);
        if !combined.is_empty() {
            if let Err(err) = cache_external_foods(&state.pool, &combined).await {
                tracing::warn!(error = %err, "failed to cache external food results");
            } else {
                local = search_local_fts(&state.pool, &auth.user_id, trimmed, 30).await?;
            }
        }
    }

    Ok(Json(local))
}

/// Explicitly queries Open Food Facts & USDA FoodData Central regardless of local matches.
pub async fn search_online_foods(
    _auth: AuthUser,
    State(state): State<AppState>,
    Query(params): Query<SearchQuery>,
) -> AppResult<Json<Vec<FoodDto>>> {
    let trimmed = params.q.unwrap_or_default().trim().to_string();
    if trimmed.len() < 2 || !state.config.external_lookups {
        return Ok(Json(Vec::new()));
    }

    let usda_key = get_effective_usda_key(&state.pool, &state.config).await;
    let (off_items, usda_items) = tokio::join!(
        openfoodfacts::search_products(&state.http, &trimmed, 12),
        usda::search_foods(&state.http, &usda_key, &trimmed, 12)
    );

    let mut combined = off_items;
    combined.extend(usda_items);
    if combined.is_empty() {
        return Ok(Json(Vec::new()));
    }

    let ids: Vec<String> = combined.iter().map(|i| i.id.clone()).collect();
    if let Err(err) = cache_external_foods(&state.pool, &combined).await {
        tracing::warn!(error = %err, "failed to cache online search foods");
        return Ok(Json(Vec::new()));
    }

    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!(
        r#"
        SELECT id, source, barcode, name, brand, base_unit, owner_user_id,
               kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
               fiber_per_100, sugar_per_100, sodium_mg_per_100
        FROM foods
        WHERE id IN ({placeholders})
        "#
    );
    let mut query = sqlx::query(&sql);
    for id in &ids {
        query = query.bind(id);
    }
    let rows = query.fetch_all(&state.pool).await?;
    let mut hydrated = hydrate_food_rows(&state.pool, rows).await?;

    // Preserve interleaved provider order where possible
    let order: HashMap<String, usize> =
        ids.into_iter().enumerate().map(|(i, id)| (id, i)).collect();
    hydrated.sort_by_key(|f| order.get(&f.id).copied().unwrap_or(usize::MAX));

    Ok(Json(hydrated))
}

#[derive(Debug, Deserialize)]
pub struct ImportUrlRequest {
    pub url: String,
}

/// Anonymously fetches a public webpage and extracts structured nutrition metadata.
pub async fn import_food_url(
    _auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<ImportUrlRequest>,
) -> AppResult<Json<ImportedNutritionPreview>> {
    let preview = web_import::fetch_and_extract(&state.public_http, &req.url).await?;
    Ok(Json(preview))
}

/// Resolves a barcode from local cache first, falling back to Open Food Facts.
pub async fn lookup_barcode(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(code): Path<String>,
) -> AppResult<Json<FoodDto>> {
    let trimmed = code.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("barcode cannot be empty".to_string()));
    }

    if let Some(food) = find_by_barcode(&state.pool, &auth.user_id, trimmed).await? {
        return Ok(Json(food));
    }

    if state.config.external_lookups {
        if let Some(external) = openfoodfacts::lookup_barcode(&state.http, trimmed).await {
            cache_external_foods(&state.pool, &[external]).await?;
            if let Some(food) = find_by_barcode(&state.pool, &auth.user_id, trimmed).await? {
                return Ok(Json(food));
            }
        }
    }

    Err(AppError::NotFound(format!(
        "no product found for barcode '{trimmed}'"
    )))
}

/// Returns the user's most recently logged distinct foods for fast 1-tap logging.
pub async fn recent_foods(
    auth: AuthUser,
    State(state): State<AppState>,
) -> AppResult<Json<Vec<FoodDto>>> {
    let rows = sqlx::query(
        r#"
        SELECT f.id, f.source, f.barcode, f.name, f.brand, f.base_unit, f.owner_user_id,
               f.kcal_per_100, f.protein_per_100, f.carbs_per_100, f.fat_per_100,
               f.fiber_per_100, f.sugar_per_100, f.sodium_mg_per_100
        FROM foods f
        JOIN (
            SELECT food_id, MAX(created_at) AS last_used
            FROM diary_entries
            WHERE user_id = ? AND deleted_at IS NULL AND food_id IS NOT NULL
            GROUP BY food_id
            ORDER BY last_used DESC
            LIMIT 20
        ) recent ON recent.food_id = f.id
        ORDER BY recent.last_used DESC
        "#,
    )
    .bind(&auth.user_id)
    .fetch_all(&state.pool)
    .await?;

    let items = hydrate_food_rows(&state.pool, rows).await?;
    Ok(Json(items))
}

/// Creates a custom user-owned food or drink item.
pub async fn create_custom_food(
    auth: AuthUser,
    State(state): State<AppState>,
    Json(req): Json<CreateCustomFoodRequest>,
) -> AppResult<Json<FoodDto>> {
    let (created, _) = create_custom_food_internal(&state.pool, &auth.user_id, None, req).await?;
    Ok(Json(created))
}

/// Checks a client-made id: `prefix` followed by 8 to 64 of `[A-Za-z0-9_-]`.
pub(crate) fn validate_client_id(id: &str, prefix: &str) -> AppResult<()> {
    let valid = id.strip_prefix(prefix).is_some_and(|rest| {
        (8..=64).contains(&rest.len())
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    });
    if valid {
        Ok(())
    } else {
        Err(AppError::BadRequest("invalid client id".to_string()))
    }
}

/// The client id the caller chose (checked against `prefix`), or a fresh server one.
pub(crate) fn client_id_or_new(id: Option<&str>, prefix: &str) -> AppResult<String> {
    match id {
        Some(id) => {
            validate_client_id(id, prefix)?;
            Ok(id.to_string())
        }
        None => Ok(format!("{prefix}{}", Uuid::new_v4().simple())),
    }
}

/// Whether this user already has a food under `id` (a replayed create). An `id` taken by a food
/// that is not theirs is a 409.
async fn food_id_replayed(
    conn: &mut sqlx::SqliteConnection,
    user_id: &str,
    id: &str,
) -> AppResult<bool> {
    let owner: Option<Option<String>> =
        sqlx::query_scalar("SELECT owner_user_id FROM foods WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    match owner {
        None => Ok(false),
        Some(owner) if owner.as_deref() == Some(user_id) => Ok(true),
        Some(_) => Err(AppError::Conflict("food id already exists".to_string())),
    }
}

/// Creates a custom food under the client's `id` (or a new server id). A replay of the same id
/// returns the stored food with `true`.
pub(crate) async fn create_custom_food_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: Option<&str>,
    req: CreateCustomFoodRequest,
) -> AppResult<(FoodDto, bool)> {
    let food_id = client_id_or_new(id, "cust_")?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest("food name is required".to_string()));
    }
    validate_nutrients_per_100(&req.nutrients_per_100)?;
    validate_portions(&req.portions)?;

    let base_unit = base_unit_str(req.base_unit);
    let barcode = clean_opt(req.barcode.as_deref());
    let brand = clean_opt(req.brand.as_deref());
    let now = Utc::now().to_rfc3339();

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let dup = food_id_replayed(&mut tx, user_id, &food_id).await?;
    if !dup {
        sqlx::query(
            r#"
            INSERT INTO foods (
                id, source, external_id, barcode, name, brand, owner_user_id,
                base_unit, kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
                fiber_per_100, sugar_per_100, sodium_mg_per_100, cached_at
            )
            VALUES (?, 'custom', NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&food_id)
        .bind(&barcode)
        .bind(&name)
        .bind(&brand)
        .bind(user_id)
        .bind(base_unit)
        .bind(req.nutrients_per_100.kcal)
        .bind(req.nutrients_per_100.protein_g)
        .bind(req.nutrients_per_100.carbs_g)
        .bind(req.nutrients_per_100.fat_g)
        .bind(req.nutrients_per_100.fiber_g)
        .bind(req.nutrients_per_100.sugar_g)
        .bind(req.nutrients_per_100.sodium_mg)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .map_err(barcode_conflict)?;
        insert_portions(&mut tx, &food_id, &req.portions).await?;
    }
    tx.commit().await?;

    let created = find_food_by_id(pool, user_id, &food_id)
        .await?
        .ok_or_else(|| AppError::Internal("failed to reload created food".to_string()))?;
    Ok((created, dup))
}

/// The sync path's create. Barcodes are unique across users, but a lookup only shows a user their
/// own foods, so a scanned code can already be taken by someone else's. Then the food is created
/// once more without the barcode, under the same id, so the diary entries and recipes queued on
/// it still land. The REST route keeps the 409, since a person is there to see it.
pub(crate) async fn create_custom_food_synced(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: CreateCustomFoodRequest,
) -> AppResult<(FoodDto, bool)> {
    match create_custom_food_internal(pool, user_id, Some(id), req.clone()).await {
        Err(AppError::Conflict(msg)) if msg == BARCODE_TAKEN => {
            let req = CreateCustomFoodRequest {
                barcode: None,
                ..req
            };
            create_custom_food_internal(pool, user_id, Some(id), req).await
        }
        other => other,
    }
}

/// Replaces a custom food's nutrients and portions; only its owner may edit (copy shared foods first).
pub async fn update_custom_food(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<CreateCustomFoodRequest>,
) -> AppResult<Json<FoodDto>> {
    Ok(Json(
        update_custom_food_internal(&state.pool, &auth.user_id, &id, req).await?,
    ))
}

pub(crate) async fn update_custom_food_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
    req: CreateCustomFoodRequest,
) -> AppResult<FoodDto> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest("food name is required".to_string()));
    }
    validate_nutrients_per_100(&req.nutrients_per_100)?;
    validate_portions(&req.portions)?;
    let base_unit = base_unit_str(req.base_unit);
    let barcode = clean_opt(req.barcode.as_deref());
    let brand = clean_opt(req.brand.as_deref());

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let row = sqlx::query("SELECT owner_user_id, source FROM foods WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("food not found".to_string()))?;
    let owner: Option<String> = row.get("owner_user_id");
    let source: String = row.get("source");
    if owner.as_deref() != Some(user_id) || source != "custom" {
        return Err(AppError::Forbidden(
            "only your own custom foods can be edited; copy it first".to_string(),
        ));
    }

    sqlx::query(
        r#"
        UPDATE foods
        SET name = ?, brand = ?, barcode = ?, base_unit = ?, kcal_per_100 = ?,
            protein_per_100 = ?, carbs_per_100 = ?, fat_per_100 = ?, fiber_per_100 = ?,
            sugar_per_100 = ?, sodium_mg_per_100 = ?
        WHERE id = ?
        "#,
    )
    .bind(&name)
    .bind(&brand)
    .bind(&barcode)
    .bind(base_unit)
    .bind(req.nutrients_per_100.kcal)
    .bind(req.nutrients_per_100.protein_g)
    .bind(req.nutrients_per_100.carbs_g)
    .bind(req.nutrients_per_100.fat_g)
    .bind(req.nutrients_per_100.fiber_g)
    .bind(req.nutrients_per_100.sugar_g)
    .bind(req.nutrients_per_100.sodium_mg)
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(barcode_conflict)?;

    sqlx::query("DELETE FROM food_portions WHERE food_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    insert_portions(&mut tx, id, &req.portions).await?;
    tx.commit().await?;

    find_food_by_id(pool, user_id, id)
        .await?
        .ok_or_else(|| AppError::Internal("failed to reload updated food".to_string()))
}

/// Copies any food the user can see into a new owned custom food (no barcode) they may edit.
pub async fn copy_food(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<FoodDto>> {
    let (copy, _) = copy_food_internal(&state.pool, &auth.user_id, &id, None).await?;
    Ok(Json(copy))
}

/// Copies `src_id` into a custom food under the client's `new_id` (or a new server id). A replay
/// of the same `new_id` returns the stored copy with `true`; a source gone is not found.
pub(crate) async fn copy_food_internal(
    pool: &SqlitePool,
    user_id: &str,
    src_id: &str,
    new_id: Option<&str>,
) -> AppResult<(FoodDto, bool)> {
    let new_id = client_id_or_new(new_id, "cust_")?;
    let src = find_food_by_id(pool, user_id, src_id)
        .await?
        .ok_or_else(|| AppError::NotFound("food not found".to_string()))?;
    let now = Utc::now().to_rfc3339();

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let dup = food_id_replayed(&mut tx, user_id, &new_id).await?;
    if !dup {
        sqlx::query(
            r#"
            INSERT INTO foods (
                id, source, external_id, barcode, name, brand, owner_user_id,
                base_unit, kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
                fiber_per_100, sugar_per_100, sodium_mg_per_100, cached_at
            )
            VALUES (?, 'custom', NULL, NULL, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&new_id)
        .bind(&src.name)
        .bind(&src.brand)
        .bind(user_id)
        .bind(&src.base_unit)
        .bind(src.nutrients_per_100.kcal)
        .bind(src.nutrients_per_100.protein_g)
        .bind(src.nutrients_per_100.carbs_g)
        .bind(src.nutrients_per_100.fat_g)
        .bind(src.nutrients_per_100.fiber_g)
        .bind(src.nutrients_per_100.sugar_g)
        .bind(src.nutrients_per_100.sodium_mg)
        .bind(&now)
        .execute(&mut *tx)
        .await?;
        insert_portions(&mut tx, &new_id, &src.portions).await?;
    }
    tx.commit().await?;

    let copy = find_food_by_id(pool, user_id, &new_id)
        .await?
        .ok_or_else(|| AppError::Internal("failed to reload copied food".to_string()))?;
    Ok((copy, dup))
}

fn base_unit_str(unit: BaseUnit) -> &'static str {
    match unit {
        BaseUnit::Gram => "gram",
        BaseUnit::Milliliter => "milliliter",
    }
}

fn clean_opt(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToString::to_string)
}

fn validate_portions(portions: &[FoodPortion]) -> AppResult<()> {
    for p in portions {
        if p.gram_weight <= 0.0 || !p.gram_weight.is_finite() {
            return Err(AppError::BadRequest(
                "portion gram_weight must be positive".to_string(),
            ));
        }
    }
    Ok(())
}

const BARCODE_TAKEN: &str = "a food with this barcode already exists";

fn barcode_conflict(e: sqlx::Error) -> AppError {
    if e.to_string().contains("UNIQUE") {
        AppError::Conflict(BARCODE_TAKEN.to_string())
    } else {
        AppError::Sqlx(e)
    }
}

async fn insert_portions(
    conn: &mut sqlx::SqliteConnection,
    food_id: &str,
    portions: &[FoodPortion],
) -> AppResult<()> {
    for (idx, p) in portions.iter().enumerate() {
        sqlx::query(
            "INSERT INTO food_portions (id, food_id, label, gram_weight) VALUES (?, ?, ?, ?)",
        )
        .bind(format!("{food_id}_p{idx}"))
        .bind(food_id)
        .bind(p.label.trim())
        .bind(p.gram_weight)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Deletes a custom food owned by the current user.
pub async fn delete_custom_food(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    delete_custom_food_internal(&state.pool, &auth.user_id, &id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

/// Deletes one of the user's custom foods; not found when there is none under `id`.
pub(crate) async fn delete_custom_food_internal(
    pool: &SqlitePool,
    user_id: &str,
    id: &str,
) -> AppResult<()> {
    let res =
        sqlx::query("DELETE FROM foods WHERE id = ? AND owner_user_id = ? AND source = 'custom'")
            .bind(id)
            .bind(user_id)
            .execute(pool)
            .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("custom food not found".to_string()));
    }
    Ok(())
}

/// Loads a food item accessible to `user_id` (shared or owned).
pub async fn find_food_by_id(
    pool: &SqlitePool,
    user_id: &str,
    food_id: &str,
) -> AppResult<Option<FoodDto>> {
    let row = sqlx::query(
        r#"
        SELECT id, source, barcode, name, brand, base_unit, owner_user_id,
               kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
               fiber_per_100, sugar_per_100, sodium_mg_per_100
        FROM foods
        WHERE id = ? AND (owner_user_id IS NULL OR owner_user_id = ?)
        "#,
    )
    .bind(food_id)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(r) = row else {
        return Ok(None);
    };
    let mut items = hydrate_food_rows(pool, vec![r]).await?;
    Ok(items.pop())
}

async fn find_by_barcode(
    pool: &SqlitePool,
    user_id: &str,
    barcode: &str,
) -> AppResult<Option<FoodDto>> {
    let row = sqlx::query(
        r#"
        SELECT id, source, barcode, name, brand, base_unit, owner_user_id,
               kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
               fiber_per_100, sugar_per_100, sodium_mg_per_100
        FROM foods
        WHERE barcode = ? AND (owner_user_id IS NULL OR owner_user_id = ?)
        "#,
    )
    .bind(barcode)
    .bind(user_id)
    .fetch_optional(pool)
    .await?;

    let Some(r) = row else {
        return Ok(None);
    };
    let mut items = hydrate_food_rows(pool, vec![r]).await?;
    Ok(items.pop())
}

async fn fetch_foods_default(
    pool: &SqlitePool,
    user_id: &str,
    limit: i64,
) -> AppResult<Vec<FoodDto>> {
    let rows = sqlx::query(
        r#"
        SELECT id, source, barcode, name, brand, base_unit, owner_user_id,
               kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
               fiber_per_100, sugar_per_100, sodium_mg_per_100
        FROM foods
        WHERE owner_user_id IS NULL OR owner_user_id = ?
        ORDER BY CASE source WHEN 'recipe' THEN 0 WHEN 'custom' THEN 1 WHEN 'seed' THEN 2 ELSE 3 END, name ASC
        LIMIT ?
        "#,
    )
    .bind(user_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    hydrate_food_rows(pool, rows).await
}

async fn search_local_fts(
    pool: &SqlitePool,
    user_id: &str,
    query: &str,
    limit: i64,
) -> AppResult<Vec<FoodDto>> {
    // Build prefix-friendly FTS5 query tokens (e.g., "pork sini" -> "pork* sini*").
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| {
            t.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|t| !t.is_empty())
        .map(|t| format!("{t}*"))
        .collect();

    let rows = if tokens.is_empty() {
        let like_pattern = format!("%{query}%");
        sqlx::query(
            r#"
            SELECT id, source, barcode, name, brand, base_unit, owner_user_id,
                   kcal_per_100, protein_per_100, carbs_per_100, fat_per_100,
                   fiber_per_100, sugar_per_100, sodium_mg_per_100
            FROM foods
            WHERE (owner_user_id IS NULL OR owner_user_id = ?)
              AND (name LIKE ? OR COALESCE(brand, '') LIKE ? OR COALESCE(barcode, '') = ?)
            LIMIT ?
            "#,
        )
        .bind(user_id)
        .bind(&like_pattern)
        .bind(&like_pattern)
        .bind(query)
        .bind(limit)
        .fetch_all(pool)
        .await?
    } else {
        let fts_expr = tokens.join(" ");
        sqlx::query(
            r#"
            SELECT f.id, f.source, f.barcode, f.name, f.brand, f.base_unit, f.owner_user_id,
                   f.kcal_per_100, f.protein_per_100, f.carbs_per_100, f.fat_per_100,
                   f.fiber_per_100, f.sugar_per_100, f.sodium_mg_per_100
            FROM foods_fts fts
            JOIN foods f ON f.id = fts.food_id
            WHERE foods_fts MATCH ?
              AND (f.owner_user_id IS NULL OR f.owner_user_id = ?)
            ORDER BY CASE f.source WHEN 'recipe' THEN 0 WHEN 'custom' THEN 1 WHEN 'seed' THEN 2 ELSE 3 END, rank
            LIMIT ?
            "#,
        )
        .bind(&fts_expr)
        .bind(user_id)
        .bind(limit)
        .fetch_all(pool)
        .await?
    };

    hydrate_food_rows(pool, rows).await
}

pub(crate) async fn hydrate_food_rows(
    pool: &SqlitePool,
    rows: Vec<sqlx::sqlite::SqliteRow>,
) -> AppResult<Vec<FoodDto>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<String> = rows.iter().map(|r| r.get::<String, _>("id")).collect();
    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT food_id, label, gram_weight FROM food_portions WHERE food_id IN ({placeholders})"
    );
    let mut query = sqlx::query(&sql);
    for id in &ids {
        query = query.bind(id);
    }
    let portion_rows = query.fetch_all(pool).await?;

    let mut portions_map: HashMap<String, Vec<FoodPortion>> = HashMap::new();
    for pr in portion_rows {
        let fid: String = pr.get("food_id");
        portions_map.entry(fid).or_default().push(FoodPortion {
            label: pr.get("label"),
            gram_weight: pr.get("gram_weight"),
        });
    }

    Ok(rows
        .into_iter()
        .map(|r| {
            let id: String = r.get("id");
            let portions = portions_map.remove(&id).unwrap_or_default();
            FoodDto {
                id,
                source: r.get("source"),
                barcode: r.get("barcode"),
                name: r.get("name"),
                brand: r.get("brand"),
                base_unit: r.get("base_unit"),
                owner_user_id: r.get("owner_user_id"),
                nutrients_per_100: NutrientsPer100 {
                    kcal: r.get("kcal_per_100"),
                    protein_g: r.get("protein_per_100"),
                    carbs_g: r.get("carbs_per_100"),
                    fat_g: r.get("fat_per_100"),
                    fiber_g: r.get("fiber_per_100"),
                    sugar_g: r.get("sugar_per_100"),
                    sodium_mg: r.get("sodium_mg_per_100"),
                },
                portions,
            }
        })
        .collect())
}
