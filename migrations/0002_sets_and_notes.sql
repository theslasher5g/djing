-- Phase 2: transition notes, energy per track and saved sets.

-- Free text, rating and date for mixing one track into another.
CREATE TABLE IF NOT EXISTS transition_notes (
    from_id    TEXT NOT NULL,
    to_id      TEXT NOT NULL,
    note       TEXT NOT NULL DEFAULT '',
    rating     INTEGER CHECK (rating BETWEEN 1 AND 5),
    noted_on   TEXT NOT NULL DEFAULT (date('now', 'localtime')),
    PRIMARY KEY (from_id, to_id)
);

-- Energy 1–5 per rekordbox TrackID, set in the Set Planner.
CREATE TABLE IF NOT EXISTS track_energy (
    track_id   TEXT PRIMARY KEY NOT NULL,
    energy     INTEGER NOT NULL CHECK (energy BETWEEN 1 AND 5),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

CREATE TABLE IF NOT EXISTS sets (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL UNIQUE,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- The label ("Artist - Title") is kept so a set still reads well if a track leaves the export.
CREATE TABLE IF NOT EXISTS set_tracks (
    set_id   INTEGER NOT NULL REFERENCES sets(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    track_id TEXT NOT NULL,
    label    TEXT NOT NULL,
    PRIMARY KEY (set_id, position)
);
