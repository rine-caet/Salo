-- v0.3.1: one plain-text journal entry per user per day (at most 700 words, 10,000 characters).
CREATE TABLE IF NOT EXISTS journal_entries (
    user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    date TEXT NOT NULL,
    body TEXT NOT NULL,
    word_count INTEGER NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (user_id, date)
);
