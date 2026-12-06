-- Phase 4: practice sessions, wishlist and gig checklists.

CREATE TABLE IF NOT EXISTS practice_sessions (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    day        TEXT NOT NULL,                      -- YYYY-MM-DD
    minutes    INTEGER NOT NULL CHECK (minutes BETWEEN 1 AND 1440),
    goal       TEXT NOT NULL DEFAULT '',
    notes      TEXT NOT NULL DEFAULT '',
    rating     INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 5),
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
CREATE INDEX IF NOT EXISTS practice_sessions_day ON practice_sessions (day);

CREATE TABLE IF NOT EXISTS wishlist (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    title      TEXT NOT NULL,
    artist     TEXT NOT NULL DEFAULT '',
    bpm        REAL,
    key        TEXT,                               -- Camelot, for example 8A
    source     TEXT NOT NULL DEFAULT '',
    status     TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'bought', 'dropped')),
    added_on   TEXT NOT NULL DEFAULT (date('now', 'localtime')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- Ticked items per template. Built-in items have a fixed key, own items the key "custom-<id>".
CREATE TABLE IF NOT EXISTS gig_checks (
    template TEXT NOT NULL,
    item     TEXT NOT NULL,
    PRIMARY KEY (template, item)
);

CREATE TABLE IF NOT EXISTS gig_custom_items (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    template   TEXT NOT NULL,
    grp        TEXT NOT NULL,
    text       TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
