//! SQLite storage (`dj.db`) for settings, notes, logs and so on.
//!
//! Migrations are SQL files in `migrations/`, embedded at compile time. The
//! schema version is kept in `PRAGMA user_version`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use include_dir::{Dir, include_dir};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::error::{Error, Result};

static MIGRATIONS: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../migrations");

/// Setting key for the path of the last imported XML.
pub const KEY_XML_PATH: &str = "rekordbox_xml";
/// Setting key for the accent color.
pub const KEY_ACCENT: &str = "accent";
/// Setting key for the date of the last confirmed backup (`YYYY-MM-DD`).
pub const KEY_BACKUP: &str = "backup_confirmed_on";

/// Accent colors offered in the design. The first one is the default.
pub const ACCENTS: [(&str, &str); 4] = [
    ("#FF3D6E", "Pink"),
    ("#C6FF3D", "Lime"),
    ("#3DD6FF", "Cyan"),
    ("#FFB020", "Amber"),
];

/// Days after which the backup reminder turns into a warning.
pub const BACKUP_INTERVAL_DAYS: i64 = 14;

/// Connection to the database.
pub struct Db {
    conn: Connection,
}

/// An entry in the import log.
#[derive(Debug, Clone, Serialize)]
pub struct ImportRecord {
    pub path: String,
    pub tracks: i64,
    pub playlists: i64,
    pub at: String,
}

/// State of the backup reminder.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BackupStatus {
    /// Date of the last confirmed backup, if any.
    pub last: Option<String>,
    /// Whole days since then.
    pub days_since: Option<i64>,
    /// `true` if never confirmed or older than [`BACKUP_INTERVAL_DAYS`].
    pub overdue: bool,
}

impl BackupStatus {
    /// Days until the reminder becomes due (0 if overdue).
    pub fn days_left(&self) -> i64 {
        self.days_since
            .map_or(0, |d| (BACKUP_INTERVAL_DAYS - d).max(0))
    }

    /// Share of the interval used up (0.0–1.0), for the progress bar.
    pub fn used_share(&self) -> f64 {
        self.days_since.map_or(1.0, |d| {
            (d as f64 / BACKUP_INTERVAL_DAYS as f64).clamp(0.0, 1.0)
        })
    }

    /// One-line text, for example "Last backup confirmed 12 days ago".
    pub fn headline(&self) -> String {
        match self.days_since {
            None => "No backup confirmed yet".into(),
            Some(0) => "Last backup confirmed today".into(),
            Some(1) => "Last backup confirmed yesterday".into(),
            Some(d) => format!("Last backup confirmed {d} days ago"),
        }
    }

    /// Short hint, for example "Reminder in 2 days".
    pub fn hint(&self) -> String {
        match (self.days_since, self.overdue) {
            (None, _) => "Back up your music and rekordbox library, then confirm here.".into(),
            (Some(_), true) => {
                format!("Backup is overdue. The reminder starts after {BACKUP_INTERVAL_DAYS} days.")
            }
            (Some(_), false) => match self.days_left() {
                1 => "Reminder in 1 day".into(),
                n => format!("Reminder in {n} days"),
            },
        }
    }
}

impl Db {
    /// Opens (or creates) the database and runs pending migrations.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// In-memory database (for tests).
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    /// Embedded migrations, sorted (version, file name, SQL).
    fn migrations() -> Vec<(u32, String, &'static str)> {
        let mut list: Vec<(u32, String, &'static str)> = MIGRATIONS
            .files()
            .filter_map(|f| {
                let name = f.path().file_name()?.to_str()?.to_string();
                if !name.ends_with(".sql") {
                    return None;
                }
                let version: u32 = name.split('_').next()?.parse().ok()?;
                Some((version, name, f.contents_utf8()?))
            })
            .collect();
        list.sort_by_key(|(v, _, _)| *v);
        list
    }

    fn migrate(&mut self) -> Result<()> {
        let current: u32 = self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?;
        for (version, name, sql) in Self::migrations() {
            if version <= current {
                continue;
            }
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql).map_err(|e| Error::Migration {
                file: name.clone(),
                source: e,
            })?;
            tx.pragma_update(None, "user_version", version)?;
            tx.commit()?;
        }
        Ok(())
    }

    /// Current schema version.
    pub fn schema_version(&self) -> Result<u32> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    /// Direct access for later modules.
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value,
                 updated_at = datetime('now', 'localtime')",
            params![key, value],
        )?;
        Ok(())
    }

    /// Remembers an imported XML and logs the import.
    pub fn record_import(&self, path: &Path, tracks: usize, playlists: usize) -> Result<()> {
        let p = path.to_string_lossy();
        self.set_setting(KEY_XML_PATH, &p)?;
        self.conn.execute(
            "INSERT INTO imports (path, tracks, playlists) VALUES (?1, ?2, ?3)",
            params![p, tracks as i64, playlists as i64],
        )?;
        Ok(())
    }

    /// Path of the last imported XML.
    pub fn xml_path(&self) -> Result<Option<PathBuf>> {
        Ok(self.get_setting(KEY_XML_PATH)?.map(PathBuf::from))
    }

    /// The last import.
    pub fn last_import(&self) -> Result<Option<ImportRecord>> {
        Ok(self
            .conn
            .query_row(
                "SELECT path, tracks, playlists, imported_at FROM imports ORDER BY id DESC LIMIT 1",
                [],
                |r| {
                    Ok(ImportRecord {
                        path: r.get(0)?,
                        tracks: r.get(1)?,
                        playlists: r.get(2)?,
                        at: r.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// Accent color; falls back to the default if nothing (or something invalid) is saved.
    pub fn accent(&self) -> Result<String> {
        let saved = self.get_setting(KEY_ACCENT)?;
        Ok(saved
            .and_then(|s| ACCENTS.iter().find(|(c, _)| c.eq_ignore_ascii_case(&s)))
            .map_or(ACCENTS[0].0, |(c, _)| *c)
            .to_string())
    }

    /// Saves the accent color. Only the colors in [`ACCENTS`] are allowed.
    pub fn set_accent(&self, color: &str) -> Result<()> {
        let Some((c, _)) = ACCENTS
            .iter()
            .find(|(c, _)| c.eq_ignore_ascii_case(color.trim()))
        else {
            let allowed: Vec<&str> = ACCENTS.iter().map(|(c, _)| *c).collect();
            return Err(Error::Input(format!(
                "Unknown accent color \"{color}\". Allowed: {}",
                allowed.join(", ")
            )));
        };
        self.set_setting(KEY_ACCENT, c)
    }

    /// Records a backup for today (local date).
    pub fn confirm_backup(&self) -> Result<()> {
        let today: String = self
            .conn
            .query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?;
        self.set_setting(KEY_BACKUP, &today)
    }

    /// Backup reminder state.
    pub fn backup_status(&self) -> Result<BackupStatus> {
        let last = self.get_setting(KEY_BACKUP)?;
        let days_since: Option<i64> = match &last {
            Some(d) => self.conn.query_row(
                "SELECT CAST(julianday(date('now', 'localtime')) - julianday(?1) AS INTEGER)",
                params![d],
                |r| r.get(0),
            )?,
            None => None,
        };
        Ok(BackupStatus {
            overdue: days_since.is_none_or(|d| d >= BACKUP_INTERVAL_DAYS),
            last,
            days_since,
        })
    }

    /// Marks a library check finding as ignored.
    pub fn ignore_finding(&self, kind: &str, track_id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO ignored_findings (kind, track_id) VALUES (?1, ?2)",
            params![kind, track_id],
        )?;
        Ok(())
    }

    /// Shows a finding again.
    pub fn unignore_finding(&self, kind: &str, track_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM ignored_findings WHERE kind = ?1 AND track_id = ?2",
            params![kind, track_id],
        )?;
        Ok(())
    }

    /// All ignored findings as (kind code, TrackID).
    pub fn ignored_findings(&self) -> Result<HashSet<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT kind, track_id FROM ignored_findings")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrations_and_settings() {
        let db = Db::open_in_memory().unwrap();
        let max = Db::migrations().last().map(|m| m.0).unwrap();
        assert_eq!(db.schema_version().unwrap(), max);
        assert_eq!(db.get_setting("x").unwrap(), None);
        db.set_setting("x", "1").unwrap();
        db.set_setting("x", "2").unwrap();
        assert_eq!(db.get_setting("x").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn import_log() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.last_import().unwrap().is_none());
        let p = Path::new("export").join("rekordbox.xml");
        db.record_import(&p, 30, 4).unwrap();
        assert_eq!(db.xml_path().unwrap(), Some(p));
        assert_eq!(db.last_import().unwrap().unwrap().tracks, 30);
    }

    #[test]
    fn reopen_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dj.db");
        {
            let db = Db::open(&path).unwrap();
            db.set_setting("a", "b").unwrap();
        }
        let db = Db::open(&path).unwrap();
        assert_eq!(db.get_setting("a").unwrap().as_deref(), Some("b"));
    }

    #[test]
    fn accent() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.accent().unwrap(), "#FF3D6E");
        db.set_accent("#c6ff3d").unwrap();
        assert_eq!(db.accent().unwrap(), "#C6FF3D");
        assert!(db.set_accent("#123456").is_err());
        db.set_setting(KEY_ACCENT, "garbage").unwrap();
        assert_eq!(db.accent().unwrap(), "#FF3D6E");
    }

    #[test]
    fn backup_reminder() {
        let db = Db::open_in_memory().unwrap();
        let s = db.backup_status().unwrap();
        assert!(s.overdue);
        assert_eq!(s.headline(), "No backup confirmed yet");

        db.confirm_backup().unwrap();
        let s = db.backup_status().unwrap();
        assert_eq!(s.days_since, Some(0));
        assert!(!s.overdue);
        assert_eq!(s.hint(), "Reminder in 14 days");

        let twelve: String = db
            .conn()
            .query_row("SELECT date('now', 'localtime', '-12 days')", [], |r| {
                r.get(0)
            })
            .unwrap();
        db.set_setting(KEY_BACKUP, &twelve).unwrap();
        let s = db.backup_status().unwrap();
        assert_eq!(s.headline(), "Last backup confirmed 12 days ago");
        assert_eq!(s.hint(), "Reminder in 2 days");
        assert!((s.used_share() - 12.0 / 14.0).abs() < 1e-9);

        let old: String = db
            .conn()
            .query_row("SELECT date('now', 'localtime', '-14 days')", [], |r| {
                r.get(0)
            })
            .unwrap();
        db.set_setting(KEY_BACKUP, &old).unwrap();
        assert!(db.backup_status().unwrap().overdue);
    }

    #[test]
    fn ignored_findings() {
        let db = Db::open_in_memory().unwrap();
        db.ignore_finding("bitrate", "8").unwrap();
        db.ignore_finding("bitrate", "8").unwrap();
        db.ignore_finding("genre", "14").unwrap();
        assert_eq!(db.ignored_findings().unwrap().len(), 2);
        db.unignore_finding("bitrate", "8").unwrap();
        let set = db.ignored_findings().unwrap();
        assert!(set.contains(&("genre".to_string(), "14".to_string())));
        assert_eq!(set.len(), 1);
    }
}
