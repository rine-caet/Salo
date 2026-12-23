//! RPG hero profile, pixel appearance & custom 16x16 grid, gear shop, and XP/coin awards.

use axum::extract::State;
use axum::Json;
use chrono::Utc;
use salo_core::{
    apply_reward, find_shop_item, xp_for_next_level, PixelShopItem, RewardKind, RpgDeltaResult,
    PIXEL_SHOP_CATALOG,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteExecutor, SqlitePool};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::ledger;
use crate::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct HeroProfileDto {
    pub user_id: String,
    pub hero_name: String,
    pub level: i64,
    pub xp: i64,
    pub xp_to_next: i64,
    pub coins: i64,
    pub hp: i64,
    pub max_hp: i64,
    pub skin_tone: String,
    pub hair_style: String,
    pub hair_color: String,
    pub outfit: String,
    pub hat: Option<String>,
    pub accessory: Option<String>,
    pub pet: Option<String>,
    pub custom_pixel_grid: Option<Vec<Vec<Option<String>>>>,
    pub tapestry: Option<Vec<Vec<Option<String>>>>,
    pub unlocked_items: Vec<String>,
    pub nutrition_only_mode: bool,
    pub enable_hp_penalty: bool,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct HeroResponse {
    pub profile: HeroProfileDto,
    pub shop_catalog: &'static [PixelShopItem],
}

pub(crate) fn deserialize_double_option<'de, T, D>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Deserialize::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
pub struct UpdateAvatarRequest {
    pub hero_name: Option<String>,
    pub skin_tone: Option<String>,
    pub hair_style: Option<String>,
    pub hair_color: Option<String>,
    pub outfit: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub hat: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub accessory: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub pet: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub custom_pixel_grid: Option<Option<Vec<Vec<Option<String>>>>>,
}

#[derive(Debug, Deserialize)]
pub struct BuyShopItemRequest {
    pub item_id: String,
    pub equip: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateHeroSettingsRequest {
    pub hero_name: Option<String>,
    pub nutrition_only_mode: Option<bool>,
    pub enable_hp_penalty: Option<bool>,
}

#[derive(Debug, Clone, Copy)]
pub enum NutritionRewardKind {
    Meal,
    Exercise,
}

pub fn validate_hex_color(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or("");
    if (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(trimmed.to_lowercase())
    } else {
        Err(AppError::BadRequest(format!(
            "invalid hex color '{raw}' (expected #rrggbb)"
        )))
    }
}

/// Checks a square `size`×`size` grid of optional hex colours; `name` labels the errors.
fn validate_pixel_grid(
    grid: &[Vec<Option<String>>],
    size: usize,
    name: &str,
) -> AppResult<Vec<Vec<Option<String>>>> {
    if grid.len() != size {
        return Err(AppError::BadRequest(format!(
            "{name} must have {size} rows"
        )));
    }
    let mut normalized = Vec::with_capacity(size);
    for row in grid {
        if row.len() != size {
            return Err(AppError::BadRequest(format!(
                "each {name} row must have {size} pixels"
            )));
        }
        let mut norm_row = Vec::with_capacity(size);
        for cell in row {
            match cell {
                None => norm_row.push(None),
                Some(color) if color.trim().is_empty() => norm_row.push(None),
                Some(color) => norm_row.push(Some(validate_hex_color(color)?)),
            }
        }
        normalized.push(norm_row);
    }
    Ok(normalized)
}

#[derive(Debug, Deserialize)]
pub struct UpdateTapestryRequest {
    pub grid: Option<Vec<Vec<Option<String>>>>,
}

/// `PUT /api/v1/hero/tapestry`
pub async fn put_tapestry(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<UpdateTapestryRequest>,
) -> AppResult<Json<HeroProfileDto>> {
    Ok(Json(
        update_tapestry_internal(&state.pool, &user.user_id, req).await?,
    ))
}

pub(crate) async fn update_tapestry_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: UpdateTapestryRequest,
) -> AppResult<HeroProfileDto> {
    ensure_rpg_profile(pool, user_id).await?;
    let json = match req.grid {
        Some(grid) => {
            let validated = validate_pixel_grid(&grid, 12, "tapestry")?;
            Some(serde_json::to_string(&validated).map_err(|e| AppError::Internal(e.to_string()))?)
        }
        None => None,
    };
    sqlx::query("UPDATE rpg_profiles SET tapestry_json = ?, updated_at = ? WHERE user_id = ?")
        .bind(&json)
        .bind(Utc::now().to_rfc3339())
        .bind(user_id)
        .execute(pool)
        .await?;
    load_rpg_profile(pool, user_id).await
}

pub async fn ensure_rpg_profile<'e, E: SqliteExecutor<'e>>(
    executor: E,
    user_id: &str,
) -> AppResult<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO rpg_profiles (user_id, updated_at)
        VALUES (?, ?)
        "#,
    )
    .bind(user_id)
    .bind(&now)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn load_rpg_profile(pool: &SqlitePool, user_id: &str) -> AppResult<HeroProfileDto> {
    ensure_rpg_profile(pool, user_id).await?;
    let row = sqlx::query(
        r#"
        SELECT user_id, hero_name, level, xp, coins, hp, max_hp,
               skin_tone, hair_style, hair_color, outfit, hat, accessory, pet,
               custom_pixel_grid_json, tapestry_json, unlocked_items_json,
               nutrition_only_mode, enable_hp_penalty, updated_at
        FROM rpg_profiles
        WHERE user_id = ?
        "#,
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let level: i64 = row.get("level");
    let custom_grid_raw: Option<String> = row.get("custom_pixel_grid_json");
    let custom_pixel_grid = custom_grid_raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<Vec<Vec<Option<String>>>>(s).ok());
    let tapestry = row
        .get::<Option<String>, _>("tapestry_json")
        .as_deref()
        .and_then(|s| serde_json::from_str::<Vec<Vec<Option<String>>>>(s).ok());
    let unlocked_raw: String = row.get("unlocked_items_json");
    let unlocked_items = serde_json::from_str::<Vec<String>>(&unlocked_raw)
        .unwrap_or_else(|_| vec!["adventurer_tunic".to_string()]);

    Ok(HeroProfileDto {
        user_id: row.get("user_id"),
        hero_name: row.get("hero_name"),
        level,
        xp: row.get("xp"),
        xp_to_next: xp_for_next_level(level),
        coins: row.get("coins"),
        hp: row.get("hp"),
        max_hp: row.get("max_hp"),
        skin_tone: row.get("skin_tone"),
        hair_style: row.get("hair_style"),
        hair_color: row.get("hair_color"),
        outfit: row.get("outfit"),
        hat: row.get("hat"),
        accessory: row.get("accessory"),
        pet: row.get("pet"),
        custom_pixel_grid,
        tapestry,
        unlocked_items,
        nutrition_only_mode: row.get::<i64, _>("nutrition_only_mode") != 0,
        enable_hp_penalty: row.get::<i64, _>("enable_hp_penalty") != 0,
        updated_at: row.get("updated_at"),
    })
}

/// Applies XP and coins to the profile directly, with no ledger event, so nothing can reverse or
/// de-duplicate it. Not for rewards: every reward path goes through `ledger::award` and
/// `ledger::reverse`, which keep one event per key.
pub async fn award_rpg_progress(
    pool: &SqlitePool,
    user_id: &str,
    xp_gain: i64,
    coin_gain: i64,
) -> AppResult<RpgDeltaResult> {
    ensure_rpg_profile(pool, user_id).await?;
    let row =
        sqlx::query("SELECT level, xp, coins, hp, max_hp FROM rpg_profiles WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(pool)
            .await?;

    let delta = apply_reward(
        row.get("level"),
        row.get("xp"),
        row.get("coins"),
        row.get("hp"),
        row.get("max_hp"),
        xp_gain,
        coin_gain,
    );
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE rpg_profiles
        SET level = ?, xp = ?, coins = ?, hp = ?, updated_at = ?
        WHERE user_id = ?
        "#,
    )
    .bind(delta.level)
    .bind(delta.xp)
    .bind(delta.coins)
    .bind(delta.hp)
    .bind(&now)
    .bind(user_id)
    .execute(pool)
    .await?;

    Ok(delta)
}

/// Rewards logging one diary (`Meal`) or exercise (`Cardio`) entry, once per `entry_id`,
/// within the kind's daily cap for `log_date`.
pub async fn award_nutrition_reward(
    pool: &SqlitePool,
    user_id: &str,
    entry_id: &str,
    log_date: &str,
    kind: NutritionRewardKind,
) -> AppResult<Option<RpgDeltaResult>> {
    let kind = match kind {
        NutritionRewardKind::Meal => RewardKind::Meal,
        NutritionRewardKind::Exercise => RewardKind::Cardio,
    };
    ledger::award(pool, user_id, kind, entry_id, log_date).await
}

fn ensure_slot_unlocked(
    item_id: &str,
    expected_slot: &str,
    unlocked: &[String],
) -> AppResult<String> {
    let Some(item) = find_shop_item(item_id) else {
        return Err(AppError::BadRequest(format!("unknown item '{item_id}'")));
    };
    if item.slot != expected_slot {
        return Err(AppError::BadRequest(format!(
            "item '{item_id}' belongs to slot '{}', not '{expected_slot}'",
            item.slot
        )));
    }
    if item.price > 0 && !unlocked.iter().any(|id| id == item_id) {
        return Err(AppError::BadRequest(format!(
            "item '{item_id}' is not unlocked yet"
        )));
    }
    Ok(item.id.to_string())
}

/// `GET /api/v1/hero`
pub async fn get_hero(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<HeroResponse>> {
    let profile = load_rpg_profile(&state.pool, &user.user_id).await?;
    Ok(Json(HeroResponse {
        profile,
        shop_catalog: PIXEL_SHOP_CATALOG,
    }))
}

/// `PUT /api/v1/hero/avatar`
pub async fn put_avatar(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<UpdateAvatarRequest>,
) -> AppResult<Json<HeroProfileDto>> {
    Ok(Json(
        update_avatar_internal(&state.pool, &user.user_id, req).await?,
    ))
}

pub(crate) async fn update_avatar_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: UpdateAvatarRequest,
) -> AppResult<HeroProfileDto> {
    let current = load_rpg_profile(pool, user_id).await?;

    let hero_name = match req.hero_name {
        Some(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 40 {
                return Err(AppError::BadRequest(
                    "hero_name must be 1..=40 characters".to_string(),
                ));
            }
            trimmed.to_string()
        }
        None => current.hero_name,
    };

    let skin_tone = match req.skin_tone {
        Some(c) => validate_hex_color(&c)?,
        None => current.skin_tone,
    };

    let hair_style = match req.hair_style {
        Some(style) => {
            let trimmed = style.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 32 {
                return Err(AppError::BadRequest(
                    "hair_style must be 1..=32 characters".to_string(),
                ));
            }
            trimmed.to_string()
        }
        None => current.hair_style,
    };

    let hair_color = match req.hair_color {
        Some(c) => validate_hex_color(&c)?,
        None => current.hair_color,
    };

    let outfit = match req.outfit {
        Some(id) => ensure_slot_unlocked(&id, "outfit", &current.unlocked_items)?,
        None => current.outfit,
    };

    let hat = match req.hat {
        Some(Some(id)) => Some(ensure_slot_unlocked(&id, "hat", &current.unlocked_items)?),
        Some(None) => None,
        None => current.hat,
    };

    let accessory = match req.accessory {
        Some(Some(id)) => Some(ensure_slot_unlocked(
            &id,
            "accessory",
            &current.unlocked_items,
        )?),
        Some(None) => None,
        None => current.accessory,
    };

    let pet = match req.pet {
        Some(Some(id)) => Some(ensure_slot_unlocked(&id, "pet", &current.unlocked_items)?),
        Some(None) => None,
        None => current.pet,
    };

    let custom_grid_json = match req.custom_pixel_grid {
        Some(Some(grid)) => {
            let validated = validate_pixel_grid(&grid, 16, "custom_pixel_grid")?;
            Some(serde_json::to_string(&validated).map_err(|e| AppError::Internal(e.to_string()))?)
        }
        Some(None) => None,
        None => current
            .custom_pixel_grid
            .as_ref()
            .and_then(|g| serde_json::to_string(g).ok()),
    };

    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE rpg_profiles
        SET hero_name = ?, skin_tone = ?, hair_style = ?, hair_color = ?,
            outfit = ?, hat = ?, accessory = ?, pet = ?,
            custom_pixel_grid_json = ?, updated_at = ?
        WHERE user_id = ?
        "#,
    )
    .bind(&hero_name)
    .bind(&skin_tone)
    .bind(&hair_style)
    .bind(&hair_color)
    .bind(&outfit)
    .bind(&hat)
    .bind(&accessory)
    .bind(&pet)
    .bind(&custom_grid_json)
    .bind(&now)
    .bind(user_id)
    .execute(pool)
    .await?;

    load_rpg_profile(pool, user_id).await
}

/// `POST /api/v1/hero/shop/buy`
pub async fn buy_shop_item(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<BuyShopItemRequest>,
) -> AppResult<Json<HeroProfileDto>> {
    Ok(Json(
        buy_shop_item_internal(&state.pool, &user.user_id, req).await?,
    ))
}

/// Buys a shop item: the read, the checks and the write run in one `BEGIN IMMEDIATE`
/// transaction, and the price comes off with a relative `coins = coins - price`, so a reward
/// landing meanwhile is never overwritten.
///
/// Purchases are spends, deliberately outside the reward ledger: they have no event key and no
/// reversal, and the unlock check (409 on a re-buy) already makes them idempotent.
pub(crate) async fn buy_shop_item_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: BuyShopItemRequest,
) -> AppResult<HeroProfileDto> {
    let Some(item) = find_shop_item(req.item_id.trim()) else {
        return Err(AppError::NotFound(format!(
            "shop item '{}' not found",
            req.item_id
        )));
    };

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    ensure_rpg_profile(&mut *tx, user_id).await?;
    let row = sqlx::query(
        "SELECT coins, unlocked_items_json, outfit, hat, accessory, pet FROM rpg_profiles WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;
    let coins: i64 = row.get("coins");
    let unlocked_raw: String = row.get("unlocked_items_json");
    let mut unlocked = serde_json::from_str::<Vec<String>>(&unlocked_raw)
        .unwrap_or_else(|_| vec!["adventurer_tunic".to_string()]);
    if unlocked.iter().any(|id| id == item.id) {
        return Err(AppError::Conflict(format!(
            "item '{}' is already unlocked",
            item.name
        )));
    }
    if coins < item.price {
        return Err(AppError::BadRequest(format!(
            "not enough coins: need {}, have {}",
            item.price, coins
        )));
    }

    unlocked.push(item.id.to_string());
    let unlocked_json =
        serde_json::to_string(&unlocked).map_err(|e| AppError::Internal(e.to_string()))?;
    let now = Utc::now().to_rfc3339();

    let equip = req.equip.unwrap_or(false);
    let mut outfit: String = row.get("outfit");
    let mut hat: Option<String> = row.get("hat");
    let mut accessory: Option<String> = row.get("accessory");
    let mut pet: Option<String> = row.get("pet");
    if equip {
        match item.slot {
            "outfit" => outfit = item.id.to_string(),
            "hat" => hat = Some(item.id.to_string()),
            "accessory" => accessory = Some(item.id.to_string()),
            "pet" => pet = Some(item.id.to_string()),
            _ => {}
        }
    }

    sqlx::query(
        r#"
        UPDATE rpg_profiles
        SET coins = coins - ?, unlocked_items_json = ?, outfit = ?, hat = ?, accessory = ?, pet = ?, updated_at = ?
        WHERE user_id = ?
        "#,
    )
    .bind(item.price)
    .bind(&unlocked_json)
    .bind(&outfit)
    .bind(&hat)
    .bind(&accessory)
    .bind(&pet)
    .bind(&now)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    load_rpg_profile(pool, user_id).await
}

/// `PUT /api/v1/hero/settings`
pub async fn put_hero_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<UpdateHeroSettingsRequest>,
) -> AppResult<Json<HeroProfileDto>> {
    Ok(Json(
        update_hero_settings_internal(&state.pool, &user.user_id, req).await?,
    ))
}

pub(crate) async fn update_hero_settings_internal(
    pool: &SqlitePool,
    user_id: &str,
    req: UpdateHeroSettingsRequest,
) -> AppResult<HeroProfileDto> {
    let current = load_rpg_profile(pool, user_id).await?;
    let hero_name = match req.hero_name {
        Some(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 40 {
                return Err(AppError::BadRequest(
                    "hero_name must be 1..=40 characters".to_string(),
                ));
            }
            trimmed.to_string()
        }
        None => current.hero_name,
    };
    let nutrition_only_mode = req
        .nutrition_only_mode
        .unwrap_or(current.nutrition_only_mode);
    let enable_hp_penalty = req.enable_hp_penalty.unwrap_or(current.enable_hp_penalty);
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE rpg_profiles
        SET hero_name = ?, nutrition_only_mode = ?, enable_hp_penalty = ?, updated_at = ?
        WHERE user_id = ?
        "#,
    )
    .bind(&hero_name)
    .bind(if nutrition_only_mode { 1_i64 } else { 0_i64 })
    .bind(if enable_hp_penalty { 1_i64 } else { 0_i64 })
    .bind(&now)
    .bind(user_id)
    .execute(pool)
    .await?;

    load_rpg_profile(pool, user_id).await
}
