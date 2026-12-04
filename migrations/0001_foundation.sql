-- Phase 1: settings, import log and ignored library check findings.

CREATE TABLE IF NOT EXISTS settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

CREATE TABLE IF NOT EXISTS imports (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    path        TEXT NOT NULL,
    tracks      INTEGER NOT NULL,
    playlists   INTEGER NOT NULL,
    imported_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);

-- A finding is identified by its kind code (for example "bitrate") and the rekordbox TrackID.
CREATE TABLE IF NOT EXISTS ignored_findings (
    kind       TEXT NOT NULL,
    track_id   TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    PRIMARY KEY (kind, track_id)
);
