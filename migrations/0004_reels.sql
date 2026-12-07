-- Phase 6: Reel Stats.

CREATE TABLE IF NOT EXISTS reels (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    day        TEXT NOT NULL,                      -- YYYY-MM-DD
    category   TEXT NOT NULL,
    views      INTEGER NOT NULL CHECK (views >= 0),
    followers  INTEGER NOT NULL DEFAULT 0 CHECK (followers >= 0),
    title      TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
CREATE INDEX IF NOT EXISTS reels_day ON reels (day);
