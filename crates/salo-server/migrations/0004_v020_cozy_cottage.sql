-- Salo v0.2.0 (cozy cottage): workouts, pantry, milestones, reward ledger, bosses, preferences.

CREATE TABLE IF NOT EXISTS workout_routines (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_workout_routines_user_archived
    ON workout_routines(user_id, archived);

CREATE TABLE IF NOT EXISTS workout_routine_schedules (
    routine_id TEXT NOT NULL REFERENCES workout_routines(id) ON DELETE CASCADE,
    effective_from TEXT NOT NULL,
    weekday_mask INTEGER NOT NULL,
    PRIMARY KEY (routine_id, effective_from)
);

CREATE TABLE IF NOT EXISTS workout_routine_exercises (
    id TEXT PRIMARY KEY,
    routine_id TEXT NOT NULL REFERENCES workout_routines(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    target_sets INTEGER NOT NULL,
    target_reps INTEGER NOT NULL,
    weight_kg REAL,
    rest_sec INTEGER
);

CREATE TABLE IF NOT EXISTS workout_day_overrides (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    date TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('routine', 'rest')),
    routine_id TEXT REFERENCES workout_routines(id),
    swapped_with_date TEXT,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (user_id, date)
);
CREATE INDEX IF NOT EXISTS idx_workout_day_overrides_user_date
    ON workout_day_overrides(user_id, date);

CREATE TABLE IF NOT EXISTS workout_sessions (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    date TEXT NOT NULL,
    routine_id TEXT REFERENCES workout_routines(id),
    routine_name TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('not_started', 'in_progress', 'done', 'rest')),
    started_at TEXT,
    completed_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (user_id, date)
);

-- An offline start on a date that already has a session joins it; the client's own session id
-- then names that session for its later complete, reopen, save-weights and add-exercise calls.
CREATE TABLE IF NOT EXISTS workout_session_aliases (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    client_session_id TEXT NOT NULL,
    session_id TEXT NOT NULL REFERENCES workout_sessions(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, client_session_id)
);

CREATE TABLE IF NOT EXISTS workout_session_exercises (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL REFERENCES workout_sessions(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    name TEXT NOT NULL,
    target_sets INTEGER NOT NULL,
    target_reps INTEGER NOT NULL,
    weight_kg REAL,
    rest_sec INTEGER,
    source_routine_exercise_id TEXT
);

CREATE TABLE IF NOT EXISTS workout_sets (
    id TEXT PRIMARY KEY,
    session_exercise_id TEXT NOT NULL REFERENCES workout_session_exercises(id) ON DELETE CASCADE,
    set_index INTEGER NOT NULL,
    weight_kg REAL,
    reps INTEGER NOT NULL,
    logged_at TEXT NOT NULL
);

ALTER TABLE diary_entries ADD COLUMN portion_unit TEXT;
ALTER TABLE diary_entries ADD COLUMN macros_overridden INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS pantry_items (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    food_id TEXT NOT NULL REFERENCES foods(id) ON DELETE CASCADE,
    added_at TEXT NOT NULL,
    PRIMARY KEY (user_id, food_id)
);

CREATE TABLE IF NOT EXISTS weight_milestones (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    label TEXT NOT NULL,
    target_kg REAL NOT NULL,
    start_kg REAL NOT NULL,
    start_date TEXT NOT NULL,
    target_date TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_weight_milestones_user
    ON weight_milestones(user_id);

-- A weigh-in POSTed on a date that already has an entry merges into it; its client id then
-- names that entry, so later edits and deletes sent with it reach the right row.
CREATE TABLE IF NOT EXISTS weight_log_aliases (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    client_uuid TEXT NOT NULL,
    weight_log_id TEXT NOT NULL REFERENCES weight_logs(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, client_uuid)
);

ALTER TABLE habits ADD COLUMN reset_frequency TEXT NOT NULL DEFAULT 'daily'
    CHECK (reset_frequency IN ('daily', 'weekly', 'monthly'));
ALTER TABLE habits ADD COLUMN streak_protection INTEGER NOT NULL DEFAULT 0;
-- The client's local date the habit was created on; NULL for habits made before 0.2.0, which
-- fall back to the UTC date of `created_at`.
ALTER TABLE habits ADD COLUMN start_date TEXT;

CREATE TABLE IF NOT EXISTS habit_tags (
    habit_id TEXT NOT NULL REFERENCES habits(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES user_tags(id) ON DELETE CASCADE,
    PRIMARY KEY (habit_id, tag_id)
);

ALTER TABLE tasks ADD COLUMN priority TEXT NOT NULL DEFAULT 'normal'
    CHECK (priority IN ('normal', 'urgent'));
ALTER TABLE tasks ADD COLUMN streak_protection INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS task_recurrence_history (
    task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    effective_from TEXT NOT NULL,
    recurrence_json TEXT NOT NULL,
    PRIMARY KEY (task_id, effective_from)
);

ALTER TABLE rpg_profiles ADD COLUMN tapestry_json TEXT;

CREATE TABLE IF NOT EXISTS reward_events (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    event_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    occurred_on TEXT NOT NULL,
    xp INTEGER NOT NULL DEFAULT 0,
    coins INTEGER NOT NULL DEFAULT 0,
    hp INTEGER NOT NULL DEFAULT 0,
    boss_damage INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    reversed_at TEXT,
    UNIQUE (user_id, event_key)
);
CREATE INDEX IF NOT EXISTS idx_reward_events_user_date
    ON reward_events(user_id, occurred_on);

CREATE TABLE IF NOT EXISTS weekly_bosses (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    week_start TEXT NOT NULL,
    boss_key TEXT NOT NULL,
    max_hp INTEGER NOT NULL,
    defeated_at TEXT,
    PRIMARY KEY (user_id, week_start)
);

CREATE TABLE IF NOT EXISTS boss_badges (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    week_start TEXT NOT NULL,
    badge_key TEXT NOT NULL,
    earned_at TEXT NOT NULL,
    PRIMARY KEY (user_id, week_start)
);

CREATE TABLE IF NOT EXISTS daily_recaps (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    date TEXT NOT NULL,
    note TEXT,
    hearth_claimed_at TEXT,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (user_id, date)
);

CREATE TABLE IF NOT EXISTS user_preferences (
    user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    light_mode TEXT NOT NULL DEFAULT 'auto',
    window_light INTEGER NOT NULL DEFAULT 1,
    default_rest_sec INTEGER NOT NULL DEFAULT 90,
    goal_weight_kg REAL,
    updated_at TEXT NOT NULL
);

-- Data steps: freeze each daily's current schedule as its first history row,
-- and promote tasks tagged "urgent" (any case) to priority 'urgent'. The tag stays.
INSERT OR IGNORE INTO task_recurrence_history (task_id, effective_from, recurrence_json)
SELECT id, substr(created_at, 1, 10), recurrence_json
FROM tasks
WHERE kind = 'daily' AND recurrence_json IS NOT NULL;

-- A daily archived under 0.1.x has no archive row: stop it from being due from its last update on.
INSERT OR REPLACE INTO task_recurrence_history (task_id, effective_from, recurrence_json)
SELECT id, substr(updated_at, 1, 10), '{"type":"weekdays","days":[]}'
FROM tasks WHERE kind = 'daily' AND archived = 1 AND recurrence_json IS NOT NULL;

UPDATE tasks SET priority = 'urgent'
WHERE id IN (
    SELECT tt.task_id FROM task_tags tt
    JOIN user_tags ut ON ut.id = tt.tag_id
    WHERE ut.name = 'urgent' COLLATE NOCASE
);
