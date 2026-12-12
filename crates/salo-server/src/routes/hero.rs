//! RPG hero profile, pixel appearance & custom 16x16 grid, gear shop, and XP/coin awards.

use axum::extract::State;
use axum::Json;
use chrono::Utc;
use salo_core::{
    apply_hp_damage, apply_reward, find_shop_item, xp_for_next_level, PixelShopItem,
    RpgDeltaResult, EXERCISE_COINS, EXERCISE_XP, MAX_EXERCISE_REWARDS_PER_DAY,
    MAX_MEAL_REWARDS_PER_DAY, MEAL_COINS, MEAL_XP, PIXEL_SHOP_CATALOG,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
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

fn validate_pixel_grid(grid: &[Vec<Option<String>>]) -> AppResult<Vec<Vec<Option<String>>>> {
    if grid.len() != 16 {
        return Err(AppError::BadRequest(
            "custom_pixel_grid must have 16 rows".to_string(),
        ));
    }
    let mut normalized = Vec::with_capacity(16);
    for row in grid {
        if row.len() != 16 {
            return Err(AppError::BadRequest(
                "each custom_pixel_grid row must have 16 pixels".to_string(),
            ));
        }
        let mut norm_row = Vec::with_capacity(16);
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

pub async fn ensure_rpg_profile(pool: &SqlitePool, user_id: &str) -> AppResult<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO rpg_profiles (user_id, updated_at)
        VALUES (?, ?)
        "#,
    )
    .bind(user_id)
    .bind(&now)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn load_rpg_profile(pool: &SqlitePool, user_id: &str) -> AppResult<HeroProfileDto> {
    ensure_rpg_profile(pool, user_id).await?;
    let row = sqlx::query(
        r#"
        SELECT user_id, hero_name, level, xp, coins, hp, max_hp,
               skin_tone, hair_style, hair_color, outfit, hat, accessory, pet,
               custom_pixel_grid_json, unlocked_items_json,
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
    let unlocked_raw: String = row.get("unlocked_items_json");
    let unlocked_items =
        serde_json::from_str::<Vec<String>>(&unlocked_raw).unwrap_or_else(|_| vec!["adventurer_tunic".to_string()]);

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
        unlocked_items,
        nutrition_only_mode: row.get::<i64, _>("nutrition_only_mode") != 0,
        enable_hp_penalty: row.get::<i64, _>("enable_hp_penalty") != 0,
        updated_at: row.get("updated_at"),
    })
}

pub async fn award_rpg_progress(
    pool: &SqlitePool,
    user_id: &str,
    xp_gain: i64,
    coin_gain: i64,
) -> AppResult<RpgDeltaResult> {
    ensure_rpg_profile(pool, user_id).await?;
    let row = sqlx::query(
        "SELECT level, xp, coins, hp, max_hp FROM rpg_profiles WHERE user_id = ?",
    )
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

pub async fn award_hp_damage_if_enabled(
    pool: &SqlitePool,
    user_id: &str,
    damage: i64,
) -> AppResult<RpgDeltaResult> {
    ensure_rpg_profile(pool, user_id).await?;
    let row = sqlx::query(
        "SELECT level, xp, coins, hp, max_hp, enable_hp_penalty FROM rpg_profiles WHERE user_id = ?",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    let enabled: i64 = row.get("enable_hp_penalty");
    let effective_damage = if enabled != 0 { damage } else { 0 };
    let delta = apply_hp_damage(
        row.get("level"),
        row.get("xp"),
        row.get("coins"),
        row.get("hp"),
        row.get("max_hp"),
        effective_damage,
    );

    if effective_damage > 0 {
        let now = Utc::now().to_rfc3339();
        sqlx::query("UPDATE rpg_profiles SET hp = ?, updated_at = ? WHERE user_id = ?")
            .bind(delta.hp)
            .bind(&now)
            .bind(user_id)
            .execute(pool)
            .await?;
    }

    Ok(delta)
}

pub async fn award_nutrition_reward(
    pool: &SqlitePool,
    user_id: &str,
    log_date: &str,
    kind: NutritionRewardKind,
) -> AppResult<Option<RpgDeltaResult>> {
    ensure_rpg_profile(pool, user_id).await?;
    sqlx::query(
        r#"
        INSERT OR IGNORE INTO rpg_daily_rewards (user_id, log_date, meal_rewards_claimed, exercise_rewards_claimed)
        VALUES (?, ?, 0, 0)
        "#,
    )
    .bind(user_id)
    .bind(log_date)
    .execute(pool)
    .await?;

    let row = sqlx::query(
        "SELECT meal_rewards_claimed, exercise_rewards_claimed FROM rpg_daily_rewards WHERE user_id = ? AND log_date = ?",
    )
    .bind(user_id)
    .bind(log_date)
    .fetch_one(pool)
    .await?;

    let meals: i64 = row.get("meal_rewards_claimed");
    let exercises: i64 = row.get("exercise_rewards_claimed");

    let (xp, coins) = match kind {
        NutritionRewardKind::Meal => {
            if meals >= MAX_MEAL_REWARDS_PER_DAY {
                return Ok(None);
            }
            sqlx::query(
                "UPDATE rpg_daily_rewards SET meal_rewards_claimed = meal_rewards_claimed + 1 WHERE user_id = ? AND log_date = ?",
            )
            .bind(user_id)
            .bind(log_date)
            .execute(pool)
            .await?;
            (MEAL_XP, MEAL_COINS)
        }
        NutritionRewardKind::Exercise => {
            if exercises >= MAX_EXERCISE_REWARDS_PER_DAY {
                return Ok(None);
            }
            sqlx::query(
                "UPDATE rpg_daily_rewards SET exercise_rewards_claimed = exercise_rewards_claimed + 1 WHERE user_id = ? AND log_date = ?",
            )
            .bind(user_id)
            .bind(log_date)
            .execute(pool)
            .await?;
            (EXERCISE_XP, EXERCISE_COINS)
        }
    };

    let delta = award_rpg_progress(pool, user_id, xp, coins).await?;
    Ok(Some(delta))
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
            if trimmed.is_empty() || trimmed.len() > 40 {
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
            if trimmed.is_empty() || trimmed.len() > 32 {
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
            let validated = validate_pixel_grid(&grid)?;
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
    let Some(item) = find_shop_item(req.item_id.trim()) else {
        return Err(AppError::NotFound(format!(
            "shop item '{}' not found",
            req.item_id
        )));
    };

    let current = load_rpg_profile(&state.pool, &user.user_id).await?;
    let mut unlocked = current.unlocked_items.clone();
    if unlocked.iter().any(|id| id == item.id) {
        return Err(AppError::Conflict(format!(
            "item '{}' is already unlocked",
            item.name
        )));
    }
    if current.coins < item.price {
        return Err(AppError::BadRequest(format!(
            "not enough coins: need {}, have {}",
            item.price, current.coins
        )));
    }

    unlocked.push(item.id.to_string());
    let unlocked_json =
        serde_json::to_string(&unlocked).map_err(|e| AppError::Internal(e.to_string()))?;
    let new_coins = current.coins - item.price;
    let now = Utc::now().to_rfc3339();

    let equip = req.equip.unwrap_or(false);
    let mut outfit = current.outfit;
    let mut hat = current.hat;
    let mut accessory = current.accessory;
    let mut pet = current.pet;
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
        SET coins = ?, unlocked_items_json = ?, outfit = ?, hat = ?, accessory = ?, pet = ?, updated_at = ?
        WHERE user_id = ?
        "#,
    )
    .bind(new_coins)
    .bind(&unlocked_json)
    .bind(&outfit)
    .bind(&hat)
    .bind(&accessory)
    .bind(&pet)
    .bind(&now)
    .bind(&user.user_id)
    .execute(&state.pool)
    .await?;

    Ok(Json(load_rpg_profile(&state.pool, &user.user_id).await?))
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
            if trimmed.is_empty() || trimmed.len() > 40 {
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
