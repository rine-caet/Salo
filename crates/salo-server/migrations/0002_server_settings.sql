-- Server-wide admin settings persisted in SQLite (e.g., optional USDA API key).

CREATE TABLE IF NOT EXISTS server_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
