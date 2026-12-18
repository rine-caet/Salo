-- v0.4.0-pre1: drinking water, and the Home tab's layout and teaching state.
CREATE TABLE IF NOT EXISTS water_entries (
    id TEXT PRIMARY KEY,
    client_uuid TEXT UNIQUE,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    entry_date TEXT NOT NULL,
    ml INTEGER NOT NULL CHECK (ml BETWEEN 1 AND 2000),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    deleted_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_water_user_date ON water_entries(user_id, entry_date);

-- Daily water goal and the size of one glass, in millilitres.
ALTER TABLE user_preferences ADD COLUMN water_goal_ml INTEGER NOT NULL DEFAULT 2000;
ALTER TABLE user_preferences ADD COLUMN glass_ml INTEGER NOT NULL DEFAULT 250;
-- JSON [{"id": "...", "shown": bool}], or NULL for the default layout.
ALTER TABLE user_preferences ADD COLUMN home_layout TEXT;
-- JSON ["food", ...]: the areas the person has used, so Home stops teaching them.
ALTER TABLE user_preferences ADD COLUMN home_used TEXT;
