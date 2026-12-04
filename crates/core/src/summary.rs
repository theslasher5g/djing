//! Summary of an imported collection (for `dj import` and the Home page).

use std::collections::BTreeMap;

use serde::Serialize;

use crate::camelot::Key;
use crate::model::Library;

/// Number of tracks per key.
#[derive(Debug, Clone, Serialize)]
pub struct KeyCount {
    /// Camelot code, for example "8A".
    pub key: String,
    /// Classic notation, for example "Am".
    pub classic: String,
    pub count: usize,
}

/// Overview of the collection.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub product: Option<String>,
    pub tracks: usize,
    pub playlists: usize,
    /// Tracks with a valid BPM (> 0).
    pub tracks_with_bpm: usize,
    pub bpm_min: Option<f64>,
    pub bpm_max: Option<f64>,
    pub bpm_median: Option<f64>,
    /// Key distribution in Camelot order (1A, 1B, 2A, …), only keys present.
    pub keys: Vec<KeyCount>,
    /// Tracks without a recognizable key.
    pub without_key: usize,
    /// Key values present in the XML that could not be recognized.
    pub unknown_key_values: Vec<String>,
    /// Most common key (Camelot); ties go to the lower Camelot code.
    pub most_common_key: Option<String>,
    /// Count per file type (`Kind`).
    pub kinds: Vec<(String, usize)>,
    /// Count per BPM band (for example "130–134").
    pub bpm_bands: Vec<(String, usize)>,
    pub warnings: Vec<String>,
}

/// Builds the summary.
pub fn summarize(lib: &Library) -> Summary {
    let mut bpms: Vec<f64> = lib.tracks.iter().filter_map(|t| t.bpm_valid()).collect();
    bpms.sort_by(f64::total_cmp);
    let median = if bpms.is_empty() {
        None
    } else if bpms.len() % 2 == 1 {
        Some(bpms[bpms.len() / 2])
    } else {
        Some((bpms[bpms.len() / 2 - 1] + bpms[bpms.len() / 2]) / 2.0)
    };

    let mut key_map: BTreeMap<u8, (Key, usize)> = BTreeMap::new();
    let mut without_key = 0;
    let mut unknown = Vec::new();
    for t in &lib.tracks {
        match t.key {
            Some(k) => key_map.entry(k.sort_index()).or_insert((k, 0)).1 += 1,
            None => {
                without_key += 1;
                if let Some(raw) = &t.key_raw
                    && !unknown.contains(raw)
                {
                    unknown.push(raw.clone());
                }
            }
        }
    }
    // Highest count wins; on a tie the earlier Camelot code wins.
    let most_common_key = key_map
        .values()
        .fold(None::<(Key, usize)>, |best, (k, n)| match best {
            Some((_, bn)) if bn >= *n => best,
            _ => Some((*k, *n)),
        })
        .map(|(k, _)| k.to_string());
    let keys = key_map
        .into_values()
        .map(|(k, count)| KeyCount {
            key: k.to_string(),
            classic: k.classic().to_string(),
            count,
        })
        .collect();

    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for t in &lib.tracks {
        *kinds
            .entry(t.kind.clone().unwrap_or_else(|| "(unknown)".into()))
            .or_default() += 1;
    }
    let mut kinds: Vec<(String, usize)> = kinds.into_iter().collect();
    kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    // BPM bands of 5 BPM each.
    let mut bands: BTreeMap<i64, usize> = BTreeMap::new();
    for b in &bpms {
        let lower = (b.round() as i64 / 5) * 5;
        *bands.entry(lower).or_default() += 1;
    }
    let bpm_bands = bands
        .into_iter()
        .map(|(lo, n)| (format!("{lo}–{}", lo + 4), n))
        .collect();

    Summary {
        product: lib.product.clone(),
        tracks: lib.tracks.len(),
        playlists: lib.playlists.len(),
        tracks_with_bpm: bpms.len(),
        bpm_min: bpms.first().copied(),
        bpm_max: bpms.last().copied(),
        bpm_median: median,
        keys,
        without_key,
        unknown_key_values: unknown,
        most_common_key,
        kinds,
        bpm_bands,
        warnings: lib.warnings.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Track;

    fn t(id: &str, bpm: Option<f64>, key: &str) -> Track {
        Track {
            id: id.into(),
            bpm,
            key_raw: (!key.is_empty()).then(|| key.to_string()),
            key: Key::parse(key),
            ..Default::default()
        }
    }

    #[test]
    fn summary() {
        let lib = Library::new(
            vec![
                t("1", Some(140.0), "Am"),
                t("2", Some(130.0), "8A"),
                t("3", Some(0.0), "1B"),
                t("4", None, "xyz"),
                t("5", Some(150.0), ""),
            ],
            vec![],
            None,
            vec![],
        );
        let s = summarize(&lib);
        assert_eq!(s.tracks, 5);
        assert_eq!(s.tracks_with_bpm, 3);
        assert_eq!(s.bpm_min, Some(130.0));
        assert_eq!(s.bpm_max, Some(150.0));
        assert_eq!(s.bpm_median, Some(140.0));
        assert_eq!(s.keys.len(), 2);
        assert_eq!(s.keys[0].key, "1B");
        assert_eq!(s.keys[1].key, "8A");
        assert_eq!(s.keys[1].count, 2);
        assert_eq!(s.without_key, 2);
        assert_eq!(s.unknown_key_values, ["xyz"]);
        assert_eq!(s.most_common_key.as_deref(), Some("8A"));
        assert_eq!(s.bpm_bands[0], ("130–134".to_string(), 1));
    }

    #[test]
    fn empty_collection() {
        let s = summarize(&Library::default());
        assert_eq!(s.tracks, 0);
        assert_eq!(s.bpm_median, None);
    }
}
