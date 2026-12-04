//! Data model of an imported collection, independent of the XML format.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::Serialize;

use crate::camelot::Key;

/// Color of a cue point (RGB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    /// Parses `#RRGGBB` or `RRGGBB`.
    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let p = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Self {
            r: p(0)?,
            g: p(2)?,
            b: p(4)?,
        })
    }

    /// Hex notation `#RRGGBB`.
    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Euclidean distance in RGB space (0 to about 442).
    pub fn distance(self, other: Rgb) -> f64 {
        let d = |a: u8, b: u8| (f64::from(a) - f64::from(b)).powi(2);
        (d(self.r, other.r) + d(self.g, other.g) + d(self.b, other.b)).sqrt()
    }
}

/// Kind of marker, derived from `Type` and `Num` of `POSITION_MARK`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum MarkerKind {
    /// `Num="-1"`, not a loop.
    MemoryCue,
    /// `Num` 0–7 (A–H), not a loop.
    HotCue,
    /// `Num="-1"`, `Type="4"`.
    MemoryLoop,
    /// `Num` 0–7, `Type="4"`.
    HotLoop,
}

impl MarkerKind {
    pub fn label(self) -> &'static str {
        match self {
            MarkerKind::MemoryCue => "Memory cue",
            MarkerKind::HotCue => "Hot cue",
            MarkerKind::MemoryLoop => "Memory loop",
            MarkerKind::HotLoop => "Hot loop",
        }
    }
}

/// A cue point or loop (`POSITION_MARK`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marker {
    pub name: String,
    pub kind: MarkerKind,
    /// Hot cue pad 0–7 (A–H), `None` for memory cues.
    pub slot: Option<u8>,
    /// Raw `Type` value (0 = cue, 1 = fade-in, 2 = fade-out, 3 = load, 4 = loop).
    pub type_raw: u8,
    pub start_s: f64,
    pub end_s: Option<f64>,
    pub color: Option<Rgb>,
}

impl Marker {
    /// Hot cue letter A–H, if any.
    pub fn slot_letter(&self) -> Option<char> {
        self.slot.filter(|s| *s < 26).map(|s| char::from(b'A' + s))
    }
}

/// A track of the rekordbox collection.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub label: Option<String>,
    pub remixer: Option<String>,
    pub comments: Option<String>,
    /// `Kind`, for example "MP3 File".
    pub kind: Option<String>,
    pub duration_s: Option<f64>,
    pub bpm: Option<f64>,
    /// Key as written in the XML.
    pub key_raw: Option<String>,
    /// Normalized key (Camelot).
    pub key: Option<Key>,
    /// Bit rate in kbit/s.
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub play_count: u32,
    /// Rating, 0–5 stars.
    pub rating: u8,
    /// Original `Location` value.
    pub location_raw: Option<String>,
    /// Decoded file path.
    pub path: Option<PathBuf>,
    pub date_added: Option<String>,
    pub markers: Vec<Marker>,
}

impl Track {
    /// "Artist - Title", with placeholders for missing values.
    pub fn display_name(&self) -> String {
        format!("{} - {}", self.artist_or_unknown(), self.title_or_unknown())
    }

    pub fn artist_or_unknown(&self) -> &str {
        self.artist.as_deref().unwrap_or("(unknown artist)")
    }

    pub fn title_or_unknown(&self) -> &str {
        if self.title.trim().is_empty() {
            "(untitled)"
        } else {
            &self.title
        }
    }

    /// BPM, if greater than 0.
    pub fn bpm_valid(&self) -> Option<f64> {
        self.bpm.filter(|b| *b > 0.0)
    }

    /// `true` for MP3 files (detected through `Kind` or the file extension).
    pub fn is_mp3(&self) -> bool {
        if let Some(kind) = &self.kind
            && kind.to_lowercase().contains("mp3")
        {
            return true;
        }
        self.path
            .as_ref()
            .and_then(|p| p.extension())
            .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
    }

    /// Number of markers (cues and loops).
    pub fn cue_count(&self) -> usize {
        self.markers.len()
    }
}

/// A playlist with its folder path.
#[derive(Debug, Clone, Serialize)]
pub struct Playlist {
    pub name: String,
    /// Folders containing the playlist (without ROOT).
    pub folders: Vec<String>,
    /// TrackIDs in playlist order (only resolvable ones).
    pub track_ids: Vec<String>,
    /// Entries whose track is not in the collection.
    pub unresolved: usize,
}

impl Playlist {
    /// Full path, for example "Gigs / 2024 / Club X".
    pub fn full_path(&self) -> String {
        let mut parts = self.folders.clone();
        parts.push(self.name.clone());
        parts.join(" / ")
    }
}

/// The imported collection.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Library {
    pub tracks: Vec<Track>,
    pub playlists: Vec<Playlist>,
    /// Name and version of the exporting program (`PRODUCT`).
    pub product: Option<String>,
    /// Notes from reading the file (for example unknown TrackIDs in playlists).
    pub warnings: Vec<String>,
    #[serde(skip)]
    index: HashMap<String, usize>,
    /// Simplified "artist title" per track, for search.
    #[serde(skip)]
    search_keys: Vec<String>,
}

impl Library {
    pub fn new(
        tracks: Vec<Track>,
        playlists: Vec<Playlist>,
        product: Option<String>,
        warnings: Vec<String>,
    ) -> Self {
        let index = tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id.clone(), i))
            .collect();
        let search_keys = tracks
            .iter()
            .map(|t| {
                crate::text::simplify(&format!(
                    "{} {}",
                    t.artist.as_deref().unwrap_or(""),
                    t.title
                ))
            })
            .collect();
        Self {
            tracks,
            playlists,
            product,
            warnings,
            index,
            search_keys,
        }
    }

    /// Tracks whose artist and title contain every word of `query` (case and accents ignored).
    /// Titles that start with the query come first. An empty query returns nothing.
    pub fn search(&self, query: &str, limit: usize) -> Vec<&Track> {
        let q = crate::text::simplify(query);
        if q.is_empty() {
            return Vec::new();
        }
        let words: Vec<&str> = q.split(' ').collect();
        let mut hits: Vec<(bool, usize, &Track)> = self
            .tracks
            .iter()
            .zip(&self.search_keys)
            .filter(|(_, key)| words.iter().all(|w| key.contains(w)))
            .map(|(t, key)| {
                let starts = crate::text::simplify(&t.title).starts_with(&q);
                (!starts, key.len(), t)
            })
            .collect();
        hits.sort_by_key(|a| (a.0, a.1));
        hits.into_iter().take(limit).map(|(_, _, t)| t).collect()
    }

    /// Finds exactly one track by TrackID, "Artist - Title" or search words.
    pub fn resolve(&self, query: &str) -> crate::Result<&Track> {
        let q = query.trim();
        if let Some(t) = self.track(q) {
            return Ok(t);
        }
        let hits = self.search(q, 50);
        let wanted = crate::text::simplify(q);
        let exact: Vec<&Track> = hits
            .iter()
            .copied()
            .filter(|t| {
                crate::text::simplify(&t.display_name()) == wanted
                    || crate::text::simplify(&t.title) == wanted
            })
            .collect();
        match (hits.len(), exact.len()) {
            (0, _) => Err(crate::Error::Input(format!(
                "No track matches \"{q}\". Use a TrackID or words from the artist or title."
            ))),
            (1, _) => Ok(hits[0]),
            (_, 1) => Ok(exact[0]),
            _ => {
                let list: Vec<String> = hits
                    .iter()
                    .take(8)
                    .map(|t| format!("  TrackID {}: {}", t.id, t.display_name()))
                    .collect();
                Err(crate::Error::Input(format!(
                    "\"{q}\" matches {} tracks. Be more specific or use the TrackID:\n{}",
                    hits.len(),
                    list.join("\n")
                )))
            }
        }
    }

    pub fn track(&self, id: &str) -> Option<&Track> {
        self.index.get(id).and_then(|i| self.tracks.get(*i))
    }

    /// Finds a playlist by name or full path (case-insensitive).
    pub fn playlist(&self, name: &str) -> Option<&Playlist> {
        let needle = name.trim().to_lowercase();
        self.playlists
            .iter()
            .find(|p| p.full_path().to_lowercase() == needle)
            .or_else(|| {
                self.playlists
                    .iter()
                    .find(|p| p.name.to_lowercase() == needle)
            })
    }

    /// Tracks of a playlist in order.
    pub fn playlist_tracks<'a>(
        &'a self,
        playlist: &'a Playlist,
    ) -> impl Iterator<Item = &'a Track> {
        playlist.track_ids.iter().filter_map(|id| self.track(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_hex() {
        let c = Rgb::from_hex("#C6FF3D").unwrap();
        assert_eq!((c.r, c.g, c.b), (0xC6, 0xFF, 0x3D));
        assert_eq!(c.hex(), "#C6FF3D");
        assert!(Rgb::from_hex("123").is_none());
        assert!(Rgb::from_hex("GGGGGG").is_none());
    }

    #[test]
    fn mp3_detection() {
        let mut t = Track {
            kind: Some("MP3 File".into()),
            ..Default::default()
        };
        assert!(t.is_mp3());
        t.kind = Some("WAV File".into());
        assert!(!t.is_mp3());
        t.kind = None;
        t.path = Some(PathBuf::from("music").join("track.MP3"));
        assert!(t.is_mp3());
    }

    fn lib() -> Library {
        let t = |id: &str, artist: &str, title: &str| Track {
            id: id.into(),
            artist: Some(artist.into()),
            title: title.into(),
            ..Default::default()
        };
        Library::new(
            vec![
                t("1", "Køvar", "Stahlwerk"),
                t("2", "Kovar", "Stahlwerk (Extended)"),
                t("3", "Other", "Betonraum"),
            ],
            vec![],
            None,
            vec![],
        )
    }

    #[test]
    fn search_and_resolve() {
        let l = lib();
        assert_eq!(l.search("stahl", 10).len(), 2);
        assert_eq!(l.search("kovar stahlwerk ext", 10)[0].id, "2");
        assert!(l.search("  ", 10).is_empty());
        assert_eq!(l.resolve("3").unwrap().id, "3");
        assert_eq!(l.resolve("beton").unwrap().id, "3");
        assert_eq!(l.resolve("Kovar - Stahlwerk").unwrap().id, "1");
        let err = l.resolve("stahl").unwrap_err().to_string();
        assert!(err.contains("matches 2 tracks"), "{err}");
        assert!(l.resolve("nothing").is_err());
    }

    #[test]
    fn display_name_placeholders() {
        let t = Track::default();
        assert_eq!(t.display_name(), "(unknown artist) - (untitled)");
    }
}
