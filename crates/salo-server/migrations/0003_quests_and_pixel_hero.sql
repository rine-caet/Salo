-- Salo Quests: Habits, Tasks/Dailies, Tags, Calendar Completions, Pixel Hero, and Tag Reminders

CREATE TABLE IF NOT EXISTS user_tags (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL COLLATE NOCASE,
    color_hex TEXT NOT NULL DEFAULT '#38bdf8',
    created_at TEXT NOT NULL,
    UNIQUE (user_id, name)
);

CREATE TABLE IF NOT EXISTS habits (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    notes TEXT,
    polarity TEXT NOT NULL DEFAULT 'both' CHECK (polarity IN ('positive', 'negative', 'both')),
    positive_count INTEGER NOT NULL DEFAULT 0,
    negative_count INTEGER NOT NULL DEFAULT 0,
    streak INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS habit_logs (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    habit_id TEXT NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
    direction TEXT NOT NULL CHECK (direction IN ('up', 'down')),
    logged_date TEXT NOT NULL,
    xp_delta INTEGER NOT NULL DEFAULT 0,
    hp_delta INTEGER NOT NULL DEFAULT 0,
    coins_delta INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tasks (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('daily', 'todo')),
    title TEXT NOT NULL,
    notes TEXT,
    due_date TEXT,
    recurrence_json TEXT,
    completed INTEGER NOT NULL DEFAULT 0,
    completed_at TEXT,
    archived INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS task_tags (
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES user_tags(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, tag_id)
);

CREATE TABLE IF NOT EXISTS task_completions (
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    completed_date TEXT NOT NULL,
    completed_at TEXT NOT NULL,
    PRIMARY KEY (task_id, completed_date)
);

CREATE TABLE IF NOT EXISTS rpg_profiles (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    hero_name TEXT NOT NULL DEFAULT 'Salo Hero',
    level INTEGER NOT NULL DEFAULT 1,
    xp INTEGER NOT NULL DEFAULT 0,
    coins INTEGER NOT NULL DEFAULT 0,
    hp INTEGER NOT NULL DEFAULT 50,
    max_hp INTEGER NOT NULL DEFAULT 50,
    skin_tone TEXT NOT NULL DEFAULT '#f1c27d',
    hair_style TEXT NOT NULL DEFAULT 'spiky',
    hair_color TEXT NOT NULL DEFAULT '#2b2b2b',
    outfit TEXT NOT NULL DEFAULT 'adventurer_tunic',
    hat TEXT,
    accessory TEXT,
    pet TEXT,
    custom_pixel_grid_json TEXT,
    unlocked_items_json TEXT NOT NULL DEFAULT '["adventurer_tunic"]',
    nutrition_only_mode INTEGER NOT NULL DEFAULT 0,
    enable_hp_penalty INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS rpg_daily_rewards (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    log_date TEXT NOT NULL,
    meal_rewards_claimed INTEGER NOT NULL DEFAULT 0,
    exercise_rewards_claimed INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, log_date)
);

CREATE TABLE IF NOT EXISTS notification_settings (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    enabled INTEGER NOT NULL DEFAULT 1,
    lead_days INTEGER NOT NULL DEFAULT 7,
    remind_tags_json TEXT NOT NULL DEFAULT '["urgent","important"]',
    notify_hour INTEGER NOT NULL DEFAULT 9,
    ntfy_url TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sent_notifications (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    trigger_key TEXT NOT NULL,
    sent_at TEXT NOT NULL,
    UNIQUE (user_id, task_id, trigger_key)
);

CREATE INDEX IF NOT EXISTS idx_habits_user ON habits(user_id, archived);
CREATE INDEX IF NOT EXISTS idx_habit_logs_user_date ON habit_logs(user_id, logged_date);
CREATE INDEX IF NOT EXISTS idx_tasks_user_due ON tasks(user_id, due_date);
CREATE INDEX IF NOT EXISTS idx_tasks_user_kind ON tasks(user_id, kind, archived);
CREATE INDEX IF NOT EXISTS idx_task_completions_date ON task_completions(completed_date);
