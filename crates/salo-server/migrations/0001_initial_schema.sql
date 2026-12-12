-- Salo initial SQLite schema (WAL + FTS5)

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT NOT NULL,
    is_admin INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS refresh_tokens (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at TEXT NOT NULL,
    revoked_at TEXT
);

CREATE TABLE IF NOT EXISTS invite_codes (
    code TEXT PRIMARY KEY,
    created_by TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    used_by TEXT REFERENCES users(id) ON DELETE SET NULL,
    expires_at TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS user_profiles (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    sex TEXT NOT NULL,
    age_years INTEGER NOT NULL,
    height_cm REAL NOT NULL,
    current_weight_kg REAL NOT NULL,
    activity_level TEXT NOT NULL,
    goal_type TEXT NOT NULL,
    weekly_rate_kg REAL NOT NULL,
    macro_preset TEXT NOT NULL,
    custom_macros_json TEXT,
    include_exercise_in_budget INTEGER NOT NULL DEFAULT 0,
    unit_system TEXT NOT NULL DEFAULT 'metric',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS weight_logs (
    id TEXT PRIMARY KEY,
    client_uuid TEXT UNIQUE,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    logged_date TEXT NOT NULL,
    weight_kg REAL NOT NULL,
    note TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_weight_logs_user_date
    ON weight_logs(user_id, logged_date);

CREATE TABLE IF NOT EXISTS foods (
    id TEXT PRIMARY KEY,
    source TEXT NOT NULL,
    external_id TEXT,
    barcode TEXT UNIQUE,
    name TEXT NOT NULL,
    brand TEXT,
    owner_user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
    base_unit TEXT NOT NULL DEFAULT 'gram',
    kcal_per_100 REAL NOT NULL,
    protein_per_100 REAL NOT NULL,
    carbs_per_100 REAL NOT NULL,
    fat_per_100 REAL NOT NULL,
    fiber_per_100 REAL NOT NULL DEFAULT 0.0,
    sugar_per_100 REAL NOT NULL DEFAULT 0.0,
    sodium_mg_per_100 REAL NOT NULL DEFAULT 0.0,
    cached_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_foods_source_ext
    ON foods(source, external_id);
CREATE INDEX IF NOT EXISTS idx_foods_owner
    ON foods(owner_user_id);

CREATE VIRTUAL TABLE IF NOT EXISTS foods_fts USING fts5(
    food_id UNINDEXED,
    name,
    brand
);

CREATE TRIGGER IF NOT EXISTS foods_ai AFTER INSERT ON foods BEGIN
    INSERT INTO foods_fts(food_id, name, brand)
    VALUES (new.id, new.name, COALESCE(new.brand, ''));
END;

CREATE TRIGGER IF NOT EXISTS foods_au AFTER UPDATE ON foods BEGIN
    DELETE FROM foods_fts WHERE food_id = old.id;
    INSERT INTO foods_fts(food_id, name, brand)
    VALUES (new.id, new.name, COALESCE(new.brand, ''));
END;

CREATE TRIGGER IF NOT EXISTS foods_ad AFTER DELETE ON foods BEGIN
    DELETE FROM foods_fts WHERE food_id = old.id;
END;

CREATE TABLE IF NOT EXISTS food_portions (
    id TEXT PRIMARY KEY,
    food_id TEXT NOT NULL REFERENCES foods(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    gram_weight REAL NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_food_portions_food
    ON food_portions(food_id);

CREATE TABLE IF NOT EXISTS recipes (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    food_id TEXT NOT NULL UNIQUE REFERENCES foods(id) ON DELETE CASCADE,
    servings_count REAL NOT NULL,
    total_cooked_weight_g REAL NOT NULL,
    notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS recipe_ingredients (
    id TEXT PRIMARY KEY,
    recipe_id TEXT NOT NULL REFERENCES recipes(id) ON DELETE CASCADE,
    ingredient_food_id TEXT REFERENCES foods(id) ON DELETE SET NULL,
    ingredient_name TEXT NOT NULL,
    amount REAL NOT NULL,
    portion_label TEXT NOT NULL,
    gram_weight REAL NOT NULL
);

CREATE TABLE IF NOT EXISTS diary_entries (
    id TEXT PRIMARY KEY,
    client_uuid TEXT UNIQUE,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    logged_date TEXT NOT NULL,
    meal_slot TEXT NOT NULL,
    food_id TEXT REFERENCES foods(id) ON DELETE SET NULL,
    food_name_snapshot TEXT NOT NULL,
    food_source_snapshot TEXT NOT NULL,
    portion_label TEXT NOT NULL,
    amount REAL NOT NULL,
    gram_weight REAL NOT NULL,
    snapshot_kcal REAL NOT NULL,
    snapshot_protein REAL NOT NULL,
    snapshot_carbs REAL NOT NULL,
    snapshot_fat REAL NOT NULL,
    snapshot_fiber REAL NOT NULL,
    snapshot_sugar REAL NOT NULL,
    snapshot_sodium_mg REAL NOT NULL,
    created_at TEXT NOT NULL,
    deleted_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_diary_entries_user_date
    ON diary_entries(user_id, logged_date);

CREATE TABLE IF NOT EXISTS exercise_entries (
    id TEXT PRIMARY KEY,
    client_uuid TEXT UNIQUE,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    logged_date TEXT NOT NULL,
    activity_name TEXT NOT NULL,
    met_value REAL,
    duration_min REAL NOT NULL,
    calories_burned REAL NOT NULL,
    created_at TEXT NOT NULL,
    deleted_at TEXT
);

CREATE INDEX IF NOT EXISTS idx_exercise_entries_user_date
    ON exercise_entries(user_id, logged_date);

CREATE TABLE IF NOT EXISTS daily_goal_snapshots (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    logged_date TEXT NOT NULL,
    target_kcal REAL NOT NULL,
    target_protein REAL NOT NULL,
    target_carbs REAL NOT NULL,
    target_fat REAL NOT NULL,
    target_fiber REAL NOT NULL,
    target_sugar REAL NOT NULL,
    target_sodium_mg REAL NOT NULL,
    PRIMARY KEY (user_id, logged_date)
);
