//! Tolerant parser for rekordbox XML exports (File > Export Collection in xml format).
//!
//! Expected structure (assumptions, see `docs/DECISIONS.md`):
//!
//! ```text
//! DJ_PLAYLISTS
//! ├─ PRODUCT Name Version
//! ├─ COLLECTION
//! │  └─ TRACK TrackID Name Artist … Location
//! │     ├─ TEMPO …
//! │     └─ POSITION_MARK Name Type Start End Num Red Green Blue
//! └─ PLAYLISTS
//!    └─ NODE Type="0" Name="ROOT"
//!       ├─ NODE Type="0" (folder) …
//!       └─ NODE Type="1" (Playlist) KeyType="0"
//!          └─ TRACK Key="<TrackID>"
//! ```
//!
//! All attributes are first read as text and converted one by one afterwards.
//! An unreadable number in a single track never aborts the whole import; the
//! value is treated as missing instead.

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use crate::camelot::Key;
use crate::error::{Error, Result};
use crate::model::{Library, Marker, MarkerKind, Playlist, Rgb, Track};
use crate::text::location_to_path;

#[derive(Debug, Deserialize)]
struct XmlRoot {
    #[serde(rename = "PRODUCT")]
    product: Option<XmlProduct>,
    #[serde(rename = "COLLECTION")]
    collection: Option<XmlCollection>,
    #[serde(rename = "PLAYLISTS")]
    playlists: Option<XmlPlaylists>,
}

#[derive(Debug, Deserialize)]
struct XmlProduct {
    #[serde(rename = "@Name")]
    name: Option<String>,
    #[serde(rename = "@Version")]
    version: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XmlCollection {
    #[serde(rename = "TRACK", default)]
    tracks: Vec<XmlTrack>,
}

#[derive(Debug, Deserialize)]
struct XmlTrack {
    #[serde(rename = "@TrackID")]
    track_id: Option<String>,
    #[serde(rename = "@Name")]
    name: Option<String>,
    #[serde(rename = "@Artist")]
    artist: Option<String>,
    #[serde(rename = "@Album")]
    album: Option<String>,
    #[serde(rename = "@Genre")]
    genre: Option<String>,
    #[serde(rename = "@Label")]
    label: Option<String>,
    #[serde(rename = "@Remixer")]
    remixer: Option<String>,
    #[serde(rename = "@Comments")]
    comments: Option<String>,
    #[serde(rename = "@Kind")]
    kind: Option<String>,
    #[serde(rename = "@TotalTime")]
    total_time: Option<String>,
    #[serde(rename = "@AverageBpm")]
    average_bpm: Option<String>,
    #[serde(rename = "@Tonality")]
    tonality: Option<String>,
    #[serde(rename = "@BitRate")]
    bit_rate: Option<String>,
    #[serde(rename = "@SampleRate")]
    sample_rate: Option<String>,
    #[serde(rename = "@PlayCount")]
    play_count: Option<String>,
    #[serde(rename = "@Rating")]
    rating: Option<String>,
    #[serde(rename = "@Location")]
    location: Option<String>,
    #[serde(rename = "@DateAdded")]
    date_added: Option<String>,
    #[serde(rename = "POSITION_MARK", default)]
    marks: Vec<XmlMark>,
}

#[derive(Debug, Deserialize)]
struct XmlMark {
    #[serde(rename = "@Name")]
    name: Option<String>,
    #[serde(rename = "@Type")]
    kind: Option<String>,
    #[serde(rename = "@Start")]
    start: Option<String>,
    #[serde(rename = "@End")]
    end: Option<String>,
    #[serde(rename = "@Num")]
    num: Option<String>,
    #[serde(rename = "@Red")]
    red: Option<String>,
    #[serde(rename = "@Green")]
    green: Option<String>,
    #[serde(rename = "@Blue")]
    blue: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XmlPlaylists {
    #[serde(rename = "NODE", default)]
    nodes: Vec<XmlNode>,
}

#[derive(Debug, Deserialize)]
struct XmlNode {
    #[serde(rename = "@Type")]
    kind: Option<String>,
    #[serde(rename = "@Name")]
    name: Option<String>,
    #[serde(rename = "@KeyType")]
    key_type: Option<String>,
    #[serde(rename = "NODE", default)]
    nodes: Vec<XmlNode>,
    #[serde(rename = "TRACK", default)]
    tracks: Vec<XmlPlaylistTrack>,
}

#[derive(Debug, Deserialize)]
struct XmlPlaylistTrack {
    #[serde(rename = "@Key")]
    key: Option<String>,
}

/// Reads a rekordbox XML file from disk. The file is only read, never changed.
pub fn load(path: &Path) -> Result<Library> {
    let bytes = std::fs::read(path).map_err(|e| Error::Read {
        path: path.to_path_buf(),
        source: e,
    })?;
    parse_bytes(&bytes)
}

/// Parses rekordbox XML from bytes (UTF-8, optional BOM).
pub fn parse_bytes(bytes: &[u8]) -> Result<Library> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8)?;
    parse_str(text)
}

/// Parses rekordbox XML from a string.
pub fn parse_str(xml: &str) -> Result<Library> {
    if xml.trim().is_empty() {
        return Err(Error::Xml("The file is empty.".into()));
    }
    let root: XmlRoot = quick_xml::de::from_str(xml).map_err(|e| Error::Xml(e.to_string()))?;
    let collection = root.collection.ok_or(Error::NoCollection)?;

    let mut warnings = Vec::new();
    let mut tracks = Vec::with_capacity(collection.tracks.len());
    let mut seen_ids: HashMap<String, usize> = HashMap::new();
    for (i, xt) in collection.tracks.into_iter().enumerate() {
        let mut track = convert_track(xt);
        if track.id.is_empty() {
            warnings.push(format!(
                "Track no. {} has no TrackID and was given a substitute ID.",
                i + 1
            ));
            track.id = format!("no-id-{}", i + 1);
        }
        if let Some(first) = seen_ids.get(&track.id) {
            warnings.push(format!(
                "TrackID {} appears more than once (entries {} and {}); the later entry is ignored.",
                track.id,
                first + 1,
                i + 1
            ));
            continue;
        }
        seen_ids.insert(track.id.clone(), i);
        tracks.push(track);
    }

    let location_index: HashMap<String, String> = tracks
        .iter()
        .filter_map(|t| t.location_raw.clone().map(|l| (l, t.id.clone())))
        .collect();

    let mut playlists = Vec::new();
    if let Some(pl) = root.playlists {
        for node in pl.nodes {
            // The top node is called "ROOT" and is not part of the path.
            let is_root = node
                .name
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case("root"));
            let folders = if is_root || !is_folder(&node) {
                Vec::new()
            } else {
                vec![node.name.clone().unwrap_or_default()]
            };
            if is_root || is_folder(&node) {
                for child in node.nodes {
                    collect_playlists(child, &folders, &seen_ids, &location_index, &mut playlists);
                }
            } else {
                collect_playlists(node, &[], &seen_ids, &location_index, &mut playlists);
            }
        }
    }
    for p in &playlists {
        if p.unresolved > 0 {
            warnings.push(format!(
                "Playlist \"{}\": {} entries point to tracks that are not in the collection.",
                p.full_path(),
                p.unresolved
            ));
        }
    }

    let product = root.product.and_then(|p| match (p.name, p.version) {
        (Some(n), Some(v)) => Some(format!("{n} {v}")),
        (Some(n), None) => Some(n),
        (None, Some(v)) => Some(v),
        (None, None) => None,
    });

    Ok(Library::new(tracks, playlists, product, warnings))
}

fn is_folder(node: &XmlNode) -> bool {
    match node.kind.as_deref().map(str::trim) {
        Some("0") => true,
        Some("1") => false,
        // Without a Type attribute, nodes with child nodes are folders.
        _ => !node.nodes.is_empty() && node.tracks.is_empty(),
    }
}

fn collect_playlists(
    node: XmlNode,
    folders: &[String],
    ids: &HashMap<String, usize>,
    by_location: &HashMap<String, String>,
    out: &mut Vec<Playlist>,
) {
    let name = node
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "(unnamed)".into());
    if is_folder(&node) {
        let mut sub = folders.to_vec();
        sub.push(name);
        for child in node.nodes {
            collect_playlists(child, &sub, ids, by_location, out);
        }
        return;
    }
    // KeyType 0 = TrackID, 1 = Location.
    let by_loc = node.key_type.as_deref().map(str::trim) == Some("1");
    let mut track_ids = Vec::with_capacity(node.tracks.len());
    let mut unresolved = 0;
    for t in node.tracks {
        let Some(key) = t.key.map(|k| k.trim().to_string()) else {
            unresolved += 1;
            continue;
        };
        let id = if by_loc {
            by_location.get(&key).cloned()
        } else {
            ids.contains_key(&key).then_some(key)
        };
        match id {
            Some(id) => track_ids.push(id),
            None => unresolved += 1,
        }
    }
    out.push(Playlist {
        name,
        folders: folders.to_vec(),
        track_ids,
        unresolved,
    });
}

fn non_empty(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn num<T: std::str::FromStr>(s: &Option<String>) -> Option<T> {
    s.as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .and_then(|v| v.replace(',', ".").parse().ok())
}

fn convert_track(x: XmlTrack) -> Track {
    let bpm = num::<f64>(&x.average_bpm).filter(|b| b.is_finite() && *b >= 0.0);
    let duration_s = num::<f64>(&x.total_time).filter(|d| d.is_finite() && *d >= 0.0);
    let key_raw = non_empty(x.tonality);
    let key = key_raw.as_deref().and_then(Key::parse);
    // The bit rate is usually an integer, rarely a decimal.
    let bitrate = num::<u32>(&x.bit_rate)
        .or_else(|| num::<f64>(&x.bit_rate).map(|b| b.round().clamp(0.0, 1e6) as u32))
        .filter(|b| *b > 0);
    let rating_raw = num::<u32>(&x.rating).unwrap_or(0);
    let rating = rating_to_stars(rating_raw);
    let location_raw = non_empty(x.location);
    let path = location_raw.as_deref().and_then(location_to_path);

    let mut markers: Vec<Marker> = x.marks.into_iter().filter_map(convert_mark).collect();
    markers.sort_by(|a, b| a.start_s.total_cmp(&b.start_s));

    Track {
        id: x.track_id.map(|s| s.trim().to_string()).unwrap_or_default(),
        title: x.name.map(|s| s.trim().to_string()).unwrap_or_default(),
        artist: non_empty(x.artist),
        album: non_empty(x.album),
        genre: non_empty(x.genre),
        label: non_empty(x.label),
        remixer: non_empty(x.remixer),
        comments: non_empty(x.comments),
        kind: non_empty(x.kind),
        duration_s,
        bpm,
        key_raw,
        key,
        bitrate,
        sample_rate: num(&x.sample_rate),
        play_count: num(&x.play_count).unwrap_or(0),
        rating,
        location_raw,
        path,
        date_added: non_empty(x.date_added),
        markers,
    }
}

/// rekordbox stores stars as 0, 51, 102, 153, 204, 255. Small values 0–5 are
/// taken as stars directly.
fn rating_to_stars(raw: u32) -> u8 {
    if raw <= 5 {
        return u8::try_from(raw).unwrap_or(0);
    }
    let stars = (f64::from(raw.min(255)) / 51.0).round();
    stars.clamp(0.0, 5.0) as u8
}

fn convert_mark(m: XmlMark) -> Option<Marker> {
    let start_s = num::<f64>(&m.start).filter(|s| s.is_finite())?;
    let type_raw = num::<u8>(&m.kind).unwrap_or(0);
    let num_raw = num::<i32>(&m.num).unwrap_or(-1);
    let slot = u8::try_from(num_raw).ok();
    let end_s = num::<f64>(&m.end).filter(|e| e.is_finite() && *e > start_s);
    let is_loop = type_raw == 4;
    let kind = match (is_loop, slot.is_some()) {
        (true, true) => MarkerKind::HotLoop,
        (true, false) => MarkerKind::MemoryLoop,
        (false, true) => MarkerKind::HotCue,
        (false, false) => MarkerKind::MemoryCue,
    };
    let color = match (num::<u8>(&m.red), num::<u8>(&m.green), num::<u8>(&m.blue)) {
        (Some(r), Some(g), Some(b)) => Some(Rgb { r, g, b }),
        _ => None,
    };
    Some(Marker {
        name: m.name.map(|n| n.trim().to_string()).unwrap_or_default(),
        kind,
        slot,
        type_raw,
        start_s,
        end_s,
        color,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINI: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<DJ_PLAYLISTS Version="1.0.0">
  <PRODUCT Name="rekordbox" Version="6.8.5" Company="AlphaTheta"/>
  <COLLECTION Entries="2">
    <TRACK TrackID="1" Name="Eins" Artist="A" Genre="Techno" AverageBpm="140.00"
           Tonality="Am" BitRate="320" Kind="MP3 File" TotalTime="300"
           PlayCount="3" Rating="153" Unknown="ignored"
           Location="file://localhost/C:/Music/Eins%20(Mix).mp3">
      <TEMPO Inizio="0.0" Bpm="140.00" Metro="4/4" Battito="1"/>
      <POSITION_MARK Name="Intro" Type="0" Start="0.5" Num="0" Red="40" Green="226" Blue="20"/>
      <POSITION_MARK Name="" Type="0" Start="12.0" Num="-1"/>
      <POSITION_MARK Name="Loop" Type="4" Start="20.0" End="24.0" Num="-1"/>
      <POSITION_MARK Name="HL" Type="4" Start="30.0" End="31.0" Num="2"/>
      <UNKNOWN_CHILD Foo="bar"/>
    </TRACK>
    <TRACK TrackID="2" Name="Zwei" AverageBpm="" Tonality="8B" BitRate="abc" TotalTime="x"/>
  </COLLECTION>
  <PLAYLISTS>
    <NODE Type="0" Name="ROOT" Count="2">
      <NODE Type="0" Name="Gigs" Count="1">
        <NODE Name="Club" Type="1" KeyType="0" Entries="3">
          <TRACK Key="2"/><TRACK Key="1"/><TRACK Key="999"/>
        </NODE>
      </NODE>
      <NODE Name="Empty" Type="1" KeyType="0" Entries="0"/>
    </NODE>
  </PLAYLISTS>
</DJ_PLAYLISTS>"#;

    #[test]
    fn small_export() {
        let lib = parse_str(MINI).unwrap();
        assert_eq!(lib.product.as_deref(), Some("rekordbox 6.8.5"));
        assert_eq!(lib.tracks.len(), 2);
        let t = lib.track("1").unwrap();
        assert_eq!(t.title, "Eins");
        assert_eq!(t.bpm, Some(140.0));
        assert_eq!(t.key.map(|k| k.to_string()).as_deref(), Some("8A"));
        assert_eq!(t.bitrate, Some(320));
        assert_eq!(t.rating, 3);
        assert_eq!(t.play_count, 3);
        assert_eq!(
            t.path.as_deref(),
            Some(Path::new("C:/Music/Eins (Mix).mp3"))
        );
        let kinds: Vec<MarkerKind> = t.markers.iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds,
            [
                MarkerKind::HotCue,
                MarkerKind::MemoryCue,
                MarkerKind::MemoryLoop,
                MarkerKind::HotLoop
            ]
        );
        assert_eq!(t.markers[0].slot_letter(), Some('A'));
        assert_eq!(
            t.markers[0].color,
            Some(Rgb {
                r: 40,
                g: 226,
                b: 20
            })
        );

        let t2 = lib.track("2").unwrap();
        assert_eq!(t2.bpm, None);
        assert_eq!(t2.bitrate, None);
        assert_eq!(t2.duration_s, None);
        assert_eq!(t2.artist, None);
        assert!(t2.markers.is_empty());

        assert_eq!(lib.playlists.len(), 2);
        let club = lib.playlist("Club").unwrap();
        assert_eq!(club.full_path(), "Gigs / Club");
        assert_eq!(club.track_ids, ["2", "1"]);
        assert_eq!(club.unresolved, 1);
        assert_eq!(
            lib.playlist("gigs / club").map(|p| p.name.as_str()),
            Some("Club")
        );
        assert!(lib.warnings.iter().any(|w| w.contains("Club")));
    }

    #[test]
    fn bom_and_empty_file() {
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend_from_slice(MINI.as_bytes());
        assert_eq!(parse_bytes(&bytes).unwrap().tracks.len(), 2);
        assert!(matches!(parse_str("  "), Err(Error::Xml(_))));
        assert!(matches!(
            parse_bytes(&[0xFF, 0xFE, 0x00]),
            Err(Error::NotUtf8)
        ));
    }

    #[test]
    fn without_collection() {
        let r = parse_str("<DJ_PLAYLISTS><PLAYLISTS/></DJ_PLAYLISTS>");
        assert!(matches!(r, Err(Error::NoCollection)));
    }

    #[test]
    fn broken_xml() {
        let r = parse_str("<DJ_PLAYLISTS><COLLECTION><TRACK TrackID=\"1\"></COLLECTION>");
        assert!(matches!(r, Err(Error::Xml(_))), "{r:?}");
    }

    #[test]
    fn duplicate_ids_and_location_playlist() {
        let xml = r#"<DJ_PLAYLISTS><COLLECTION>
            <TRACK TrackID="5" Name="A" Location="file://localhost/x/a.mp3"/>
            <TRACK TrackID="5" Name="B"/>
            <TRACK Name="no id"/>
          </COLLECTION>
          <PLAYLISTS><NODE Type="0" Name="ROOT">
            <NODE Type="1" Name="Paths" KeyType="1">
              <TRACK Key="file://localhost/x/a.mp3"/>
            </NODE>
          </NODE></PLAYLISTS></DJ_PLAYLISTS>"#;
        let lib = parse_str(xml).unwrap();
        assert_eq!(lib.tracks.len(), 2);
        assert_eq!(lib.track("5").unwrap().title, "A");
        assert_eq!(lib.warnings.len(), 2);
        assert_eq!(lib.playlist("Paths").unwrap().track_ids, ["5"]);
    }

    #[test]
    fn rating() {
        assert_eq!(rating_to_stars(0), 0);
        assert_eq!(rating_to_stars(51), 1);
        assert_eq!(rating_to_stars(255), 5);
        assert_eq!(rating_to_stars(4), 4);
        assert_eq!(rating_to_stars(9999), 5);
    }
}
