-- Salo v0.2.0 Plan 5: two devices that start the same routine on one day share its exercise rows.

-- An offline start that joins the day's session started on another device brings its own
-- exercise ids. One that comes from the same routine exercise as a row already in the session
-- merges into that row; its client id then names that row for later sets and edits sent with it.
CREATE TABLE IF NOT EXISTS workout_session_exercise_aliases (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    client_exercise_id TEXT NOT NULL,
    session_exercise_id TEXT NOT NULL REFERENCES workout_session_exercises(id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, client_exercise_id)
);
-- Deleting a session exercise cascades to its aliases; this index serves that lookup.
CREATE INDEX IF NOT EXISTS idx_workout_session_exercise_aliases_exercise
    ON workout_session_exercise_aliases(session_exercise_id);
