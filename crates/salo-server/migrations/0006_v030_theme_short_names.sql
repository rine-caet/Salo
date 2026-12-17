-- v0.3.0: theme preference, eight-phase light modes, routine short names.
ALTER TABLE user_preferences ADD COLUMN theme TEXT NOT NULL DEFAULT 'walnut';
UPDATE user_preferences SET theme = 'sandstone', light_mode = 'auto' WHERE light_mode = 'sandstone';
UPDATE user_preferences SET light_mode = 'morning' WHERE light_mode = 'dawn';
UPDATE user_preferences SET light_mode = 'midday' WHERE light_mode = 'day';
UPDATE user_preferences SET light_mode = 'golden' WHERE light_mode = 'dusk';
-- Filled by db::backfill_short_names at startup (dedupe needs Rust).
ALTER TABLE workout_routines ADD COLUMN short_name TEXT;
