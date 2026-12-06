//! Wishlist: tracks you want to buy, with tempo, key, source and status.

use std::collections::HashSet;

use rusqlite::params;
use serde::Serialize;

use crate::camelot::Key;
use crate::db::Db;
use crate::error::{Error, Result};
use crate::model::Library;
use crate::text::{normalize_artist, normalize_title};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Status {
    Open,
    Bought,
    Dropped,
}

impl Status {
    pub const ALL: [Status; 3] = [Status::Open, Status::Bought, Status::Dropped];

    pub fn code(self) -> &'static str {
        match self {
            Status::Open => "open",
            Status::Bought => "bought",
            Status::Dropped => "dropped",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Open => "Open",
            Status::Bought => "Bought",
            Status::Dropped => "Dropped",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let c = code.trim().to_lowercase();
        Self::ALL.into_iter().find(|s| s.code() == c)
    }
}

/// A wishlist entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WishItem {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key: Option<Key>,
    pub source: String,
    pub status: Status,
    pub added_on: String,
}

/// Input of the "Add a track" form.
#[derive(Debug, Clone, PartialEq)]
pub struct NewWish {
    pub title: String,
    pub artist: String,
    pub bpm: Option<f64>,
    pub key: Option<Key>,
    pub source: String,
}

impl NewWish {
    /// Reads the form fields. BPM and key may be empty; a key can be Camelot (8A) or classic (Am).
    pub fn from_fields(
        title: &str,
        artist: &str,
        bpm: &str,
        key: &str,
        source: &str,
    ) -> Result<Self> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Error::Input("The track needs a title.".into()));
        }
        let bpm = match bpm.trim() {
            "" => None,
            b => {
                let v: f64 = b.replace(',', ".").parse().map_err(|_| {
                    Error::Input(format!("BPM \"{b}\" is not a number, for example 140."))
                })?;
                if !(40.0..=250.0).contains(&v) {
                    return Err(Error::Input("BPM must be between 40 and 250.".into()));
                }
                Some(v)
            }
        };
        let key = match key.trim() {
            "" => None,
            k => Some(Key::parse(k).ok_or_else(|| {
                Error::Input(format!(
                    "Key \"{k}\" is not a key. Use Camelot (8A) or classic notation (Am)."
                ))
            })?),
        };
        Ok(Self {
            title: title.to_string(),
            artist: artist.trim().to_string(),
            bpm,
            key,
            source: source.trim().to_string(),
        })
    }
}

/// Count of entries per status, in [`Status::ALL`] order.
pub fn counts(items: &[WishItem]) -> [usize; 3] {
    let mut c = [0; 3];
    for i in items {
        let idx = Status::ALL.iter().position(|s| *s == i.status).unwrap_or(0);
        c[idx] += 1;
    }
    c
}

/// Ids of entries that are already in the collection (same normalized title and artist).
pub fn in_collection(items: &[WishItem], lib: &Library) -> HashSet<i64> {
    let have: HashSet<(String, String)> = lib
        .tracks
        .iter()
        .map(|t| {
            (
                normalize_title(&t.title),
                normalize_artist(t.artist.as_deref().unwrap_or("")),
            )
        })
        .collect();
    items
        .iter()
        .filter(|i| have.contains(&(normalize_title(&i.title), normalize_artist(&i.artist))))
        .map(|i| i.id)
        .collect()
}

impl Db {
    pub fn add_wish(&self, w: &NewWish) -> Result<i64> {
        self.conn().execute(
            "INSERT INTO wishlist (title, artist, bpm, key, source) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                w.title,
                w.artist,
                w.bpm,
                w.key.map(|k| k.to_string()),
                w.source
            ],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn set_wish_status(&self, id: i64, status: Status) -> Result<()> {
        let n = self.conn().execute(
            "UPDATE wishlist SET status = ?2, updated_at = datetime('now', 'localtime') WHERE id = ?1",
            params![id, status.code()],
        )?;
        if n == 0 {
            return Err(Error::Input(format!("No wishlist entry with id {id}.")));
        }
        Ok(())
    }

    pub fn delete_wish(&self, id: i64) -> Result<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM wishlist WHERE id = ?1", params![id])?
            > 0)
    }

    /// All entries, newest first.
    pub fn wishlist(&self) -> Result<Vec<WishItem>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, title, artist, bpm, key, source, status, added_on FROM wishlist
             ORDER BY id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let key: Option<String> = r.get(4)?;
            let status: String = r.get(6)?;
            Ok(WishItem {
                id: r.get(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                bpm: r.get(3)?,
                key: key.as_deref().and_then(Key::parse),
                source: r.get(5)?,
                status: Status::from_code(&status).unwrap_or(Status::Open),
                added_on: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Track;

    #[test]
    fn form() {
        let w = NewWish::from_fields(" Hochofen ", "Demo", "138,5", "Am", "Store link").unwrap();
        assert_eq!(w.title, "Hochofen");
        assert_eq!(w.bpm, Some(138.5));
        assert_eq!(w.key.map(|k| k.to_string()).as_deref(), Some("8A"));
        let w = NewWish::from_fields("X", "", "", "", "").unwrap();
        assert_eq!((w.bpm, w.key), (None, None));
        assert!(NewWish::from_fields(" ", "", "", "", "").is_err());
        assert!(NewWish::from_fields("X", "", "fast", "", "").is_err());
        assert!(NewWish::from_fields("X", "", "500", "", "").is_err());
        let e = NewWish::from_fields("X", "", "", "13C", "").unwrap_err();
        assert!(e.to_string().contains("Camelot"));
    }

    #[test]
    fn storage_counts_and_collection() {
        let db = Db::open_in_memory().unwrap();
        let a = db
            .add_wish(&NewWish::from_fields("Hochofen", "Demo", "138", "10A", "Store").unwrap())
            .unwrap();
        let b = db
            .add_wish(
                &NewWish::from_fields("Stahlwerk (Original Mix)", "Alarmstufe", "", "", "")
                    .unwrap(),
            )
            .unwrap();
        db.set_wish_status(b, Status::Bought).unwrap();
        assert!(db.set_wish_status(999, Status::Bought).is_err());
        let items = db.wishlist().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, b);
        assert_eq!(items[1].key.map(|k| k.to_string()).as_deref(), Some("10A"));
        assert_eq!(counts(&items), [1, 1, 0]);

        let lib = Library::new(
            vec![Track {
                id: "1".into(),
                title: "Stahlwerk".into(),
                artist: Some("Alarmstufe".into()),
                ..Default::default()
            }],
            vec![],
            None,
            vec![],
        );
        let found = in_collection(&items, &lib);
        assert!(found.contains(&b) && !found.contains(&a));

        assert!(db.delete_wish(a).unwrap());
        assert_eq!(db.wishlist().unwrap().len(), 1);
        assert_eq!(Status::from_code("DROPPED"), Some(Status::Dropped));
    }
}
