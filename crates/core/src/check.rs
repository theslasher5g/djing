//! Library check: finds duplicates, missing values, low quality and missing files.

use std::collections::{HashMap, HashSet};
use std::io::Write;

use serde::Serialize;

use crate::config::CheckConfig;
use crate::error::Result;
use crate::model::{Library, Track};
use crate::text::{normalize_artist, normalize_title};

/// Kind of finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    Duplicate,
    NoKey,
    NoBpm,
    NoCues,
    LowBitrate,
    NoArtist,
    NoGenre,
    FileMissing,
}

impl IssueKind {
    pub const ALL: [IssueKind; 8] = [
        IssueKind::Duplicate,
        IssueKind::NoKey,
        IssueKind::NoBpm,
        IssueKind::NoCues,
        IssueKind::LowBitrate,
        IssueKind::NoArtist,
        IssueKind::NoGenre,
        IssueKind::FileMissing,
    ];

    /// Label shown in pills and tables.
    pub fn label(self) -> &'static str {
        match self {
            IssueKind::Duplicate => "Duplicate",
            IssueKind::NoKey => "No key",
            IssueKind::NoBpm => "BPM 0",
            IssueKind::NoCues => "No cue points",
            IssueKind::LowBitrate => "Low quality",
            IssueKind::NoArtist | IssueKind::NoGenre => "Missing tag",
            IssueKind::FileMissing => "File missing",
        }
    }

    /// Short code, used for CLI filters (`--only bitrate`), URLs and the database.
    pub fn code(self) -> &'static str {
        match self {
            IssueKind::Duplicate => "duplicate",
            IssueKind::NoKey => "key",
            IssueKind::NoBpm => "bpm",
            IssueKind::NoCues => "cues",
            IssueKind::LowBitrate => "bitrate",
            IssueKind::NoArtist => "artist",
            IssueKind::NoGenre => "genre",
            IssueKind::FileMissing => "file",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let c = code.trim().to_lowercase();
        Self::ALL.into_iter().find(|k| k.code() == c)
    }

    /// The tile (one of six) this finding is counted in.
    pub fn group(self) -> IssueGroup {
        match self {
            IssueKind::Duplicate => IssueGroup::Duplicates,
            IssueKind::NoKey | IssueKind::NoBpm => IssueGroup::NoKey,
            IssueKind::NoCues => IssueGroup::NoCues,
            IssueKind::LowBitrate => IssueGroup::LowQuality,
            IssueKind::NoArtist | IssueKind::NoGenre => IssueGroup::MissingTags,
            IssueKind::FileMissing => IssueGroup::FileMissing,
        }
    }
}

/// The six summary groups shown as tiles on the Library Check page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueGroup {
    Duplicates,
    NoKey,
    NoCues,
    LowQuality,
    MissingTags,
    FileMissing,
}

impl IssueGroup {
    pub const ALL: [IssueGroup; 6] = [
        IssueGroup::Duplicates,
        IssueGroup::NoKey,
        IssueGroup::NoCues,
        IssueGroup::LowQuality,
        IssueGroup::MissingTags,
        IssueGroup::FileMissing,
    ];

    pub fn label(self) -> &'static str {
        match self {
            IssueGroup::Duplicates => "Duplicates",
            IssueGroup::NoKey => "No key / BPM",
            IssueGroup::NoCues => "No cue points",
            IssueGroup::LowQuality => "Low quality",
            IssueGroup::MissingTags => "Missing tags",
            IssueGroup::FileMissing => "File missing",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            IssueGroup::Duplicates => "duplicates",
            IssueGroup::NoKey => "no-key",
            IssueGroup::NoCues => "no-cues",
            IssueGroup::LowQuality => "low-quality",
            IssueGroup::MissingTags => "missing-tags",
            IssueGroup::FileMissing => "file-missing",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        let c = code.trim().to_lowercase();
        Self::ALL.into_iter().find(|g| g.code() == c)
    }

    /// Groups that use the warning color instead of the accent.
    pub fn is_warning(self) -> bool {
        self == IssueGroup::FileMissing
    }
}

/// A finding for one track.
#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub kind: IssueKind,
    pub label: &'static str,
    pub track_id: String,
    pub artist: String,
    pub title: String,
    pub detail: String,
    /// Marked as ignored by the user (stored in the database).
    pub ignored: bool,
}

/// Options for the check.
#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub config: CheckConfig,
    /// Check whether files exist (can be turned off for exports from other computers).
    pub check_files: bool,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            config: CheckConfig::default(),
            check_files: true,
        }
    }
}

/// Result of the check.
#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    pub tracks_checked: usize,
    pub issues: Vec<Issue>,
    /// Groups of duplicates (TrackIDs).
    pub duplicate_groups: Vec<Vec<String>>,
}

impl CheckReport {
    /// Findings of one kind that are not ignored.
    pub fn of_kind(&self, kind: IssueKind) -> impl Iterator<Item = &Issue> {
        self.active().filter(move |i| i.kind == kind)
    }

    /// Findings that are not ignored.
    pub fn active(&self) -> impl Iterator<Item = &Issue> {
        self.issues.iter().filter(|i| !i.ignored)
    }

    /// Number of active findings of a kind.
    pub fn count(&self, kind: IssueKind) -> usize {
        self.of_kind(kind).count()
    }

    /// Number of active findings in a group.
    pub fn group_count(&self, group: IssueGroup) -> usize {
        self.active().filter(|i| i.kind.group() == group).count()
    }

    pub fn ignored_count(&self) -> usize {
        self.issues.iter().filter(|i| i.ignored).count()
    }

    /// Tracks without any active finding.
    pub fn clean_tracks(&self) -> usize {
        let affected: HashSet<&str> = self.active().map(|i| i.track_id.as_str()).collect();
        self.tracks_checked.saturating_sub(affected.len())
    }

    /// Marks findings as ignored. `ignored` holds pairs of (kind code, TrackID).
    pub fn apply_ignored(&mut self, ignored: &HashSet<(String, String)>) {
        for i in &mut self.issues {
            i.ignored = ignored.contains(&(i.kind.code().to_string(), i.track_id.clone()));
        }
    }

    /// Writes the active findings as CSV (comma-separated, header row).
    pub fn write_csv<W: Write>(&self, writer: W, kinds: Option<&[IssueKind]>) -> Result<()> {
        let mut w = csv::Writer::from_writer(writer);
        w.write_record(["Problem", "TrackID", "Artist", "Title", "Detail"])?;
        for i in self.active() {
            if kinds.is_some_and(|k| !k.contains(&i.kind)) {
                continue;
            }
            w.write_record([i.label, &i.track_id, &i.artist, &i.title, &i.detail])?;
        }
        w.flush().map_err(csv::Error::from)?;
        Ok(())
    }
}

fn issue(kind: IssueKind, t: &Track, detail: impl Into<String>) -> Issue {
    Issue {
        kind,
        label: kind.label(),
        track_id: t.id.clone(),
        artist: t.artist.clone().unwrap_or_default(),
        title: t.title.clone(),
        detail: detail.into(),
        ignored: false,
    }
}

/// `m:ss`, for example `6:42`.
pub fn format_duration(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Runs every check on the collection.
pub fn run(lib: &Library, opts: &CheckOptions) -> CheckReport {
    let mut issues = Vec::new();

    let duplicate_groups = find_duplicates(&lib.tracks, opts.config.duplicate_tolerance_s);
    for group in &duplicate_groups {
        for id in group {
            let Some(t) = lib.track(id) else { continue };
            let others: Vec<String> = group
                .iter()
                .filter(|o| *o != id)
                .filter_map(|o| lib.track(o))
                .map(|o| match o.duration_s {
                    Some(d) => format!("#{} ({})", o.id, format_duration(d)),
                    None => format!("#{}", o.id),
                })
                .collect();
            let own = t
                .duration_s
                .map(|d| format!(", length {}", format_duration(d)))
                .unwrap_or_default();
            issues.push(issue(
                IssueKind::Duplicate,
                t,
                format!("Same title and artist as {}{own}", others.join(", ")),
            ));
        }
    }

    for t in &lib.tracks {
        if t.key.is_none() {
            let detail = match &t.key_raw {
                Some(raw) => format!("Key \"{raw}\" not recognized"),
                None => "Key empty".into(),
            };
            let detail = match t.bpm_valid() {
                Some(b) => format!("{detail}, BPM {b:.0}"),
                None => detail,
            };
            issues.push(issue(IssueKind::NoKey, t, detail));
        }
        if t.bpm_valid().is_none() {
            issues.push(issue(IssueKind::NoBpm, t, "BPM missing or 0, not analyzed"));
        }
        if t.markers.is_empty() {
            issues.push(issue(
                IssueKind::NoCues,
                t,
                "No hot cues or memory cues set",
            ));
        }
        if let (true, Some(br)) = (t.is_mp3(), t.bitrate)
            && br < opts.config.min_bitrate_mp3
        {
            issues.push(issue(
                IssueKind::LowBitrate,
                t,
                format!(
                    "MP3 at {br} kbit/s, limit is {}",
                    opts.config.min_bitrate_mp3
                ),
            ));
        }
        if t.artist.is_none() {
            issues.push(issue(IssueKind::NoArtist, t, "Artist empty"));
        }
        if t.genre.is_none() {
            issues.push(issue(IssueKind::NoGenre, t, "Genre empty"));
        }
        if opts.check_files {
            match &t.path {
                Some(p) if !p.exists() => issues.push(issue(
                    IssueKind::FileMissing,
                    t,
                    format!("Not found at the saved path: {}", p.display()),
                )),
                None => issues.push(issue(IssueKind::FileMissing, t, "No file path in the XML")),
                _ => {}
            }
        }
    }

    CheckReport {
        tracks_checked: lib.tracks.len(),
        issues,
        duplicate_groups,
    }
}

/// Duplicates: same normalized title and artist, and lengths within the tolerance.
/// If a track has no length, title and artist alone decide.
pub fn find_duplicates(tracks: &[Track], tolerance_s: f64) -> Vec<Vec<String>> {
    let mut by_key: HashMap<(String, String), Vec<&Track>> = HashMap::new();
    for t in tracks {
        let title = normalize_title(&t.title);
        if title.is_empty() {
            continue;
        }
        let artist = t
            .artist
            .as_deref()
            .map(normalize_artist)
            .unwrap_or_default();
        by_key.entry((artist, title)).or_default().push(t);
    }

    let mut groups = Vec::new();
    for (_, list) in by_key {
        if list.len() < 2 {
            continue;
        }
        let (mut with_len, without_len): (Vec<&Track>, Vec<&Track>) =
            list.into_iter().partition(|t| t.duration_s.is_some());
        // Sort by length, then chain neighbours that are within the tolerance.
        with_len.sort_by(|a, b| {
            a.duration_s
                .unwrap_or(0.0)
                .total_cmp(&b.duration_s.unwrap_or(0.0))
        });
        let mut clusters: Vec<Vec<&Track>> = Vec::new();
        for t in with_len {
            let joins = clusters.last().and_then(|c| c.last()).is_some_and(|prev| {
                (t.duration_s.unwrap_or(0.0) - prev.duration_s.unwrap_or(0.0)).abs() <= tolerance_s
            });
            match clusters.last_mut() {
                Some(c) if joins => c.push(t),
                _ => clusters.push(vec![t]),
            }
        }
        // Tracks without a length join the largest cluster of the same title and artist.
        if !without_len.is_empty() {
            match clusters.iter_mut().max_by_key(|c| c.len()) {
                Some(c) => c.extend(without_len),
                None => clusters.push(without_len),
            }
        }
        for c in clusters {
            if c.len() >= 2 {
                let mut ids: Vec<String> = c.iter().map(|t| t.id.clone()).collect();
                ids.sort_by(|a, b| natural_cmp(a, b));
                groups.push(ids);
            }
        }
    }
    groups.sort_by(|a, b| natural_cmp(&a[0], &b[0]));
    groups
}

/// Compares numeric IDs as numbers, others as text.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        _ => a.cmp(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Marker, MarkerKind};
    use std::path::PathBuf;

    fn t(id: &str, artist: &str, title: &str, len: Option<f64>) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artist: (!artist.is_empty()).then(|| artist.to_string()),
            duration_s: len,
            ..Default::default()
        }
    }

    fn kinds_of(r: &CheckReport, id: &str) -> Vec<IssueKind> {
        r.active()
            .filter(|i| i.track_id == id)
            .map(|i| i.kind)
            .collect()
    }

    #[test]
    fn duplicates_with_length() {
        let tracks = vec![
            t("1", "Kobosil", "Aufbruch", Some(400.0)),
            t("2", "kobosil", "Aufbruch (Original Mix)", Some(401.5)),
            t("3", "Kobosil", "Aufbruch", Some(250.0)),
            t("4", "Other", "Aufbruch", Some(400.0)),
        ];
        assert_eq!(
            find_duplicates(&tracks, 2.0),
            vec![vec!["1".to_string(), "2".to_string()]]
        );
    }

    #[test]
    fn duplicates_boundary_and_missing_length() {
        let tracks = vec![
            t("1", "A & B", "X", Some(300.0)),
            t("2", "B, A", "x", Some(302.0)),
            t("3", "A", "Y", Some(100.0)),
            t("4", "A", "Y", Some(102.1)),
            t("5", "C", "Z", None),
            t("6", "C", "Z", Some(10.0)),
        ];
        assert_eq!(
            find_duplicates(&tracks, 2.0),
            vec![
                vec!["1".to_string(), "2".to_string()],
                vec!["5".to_string(), "6".to_string()]
            ]
        );
    }

    #[test]
    fn chaining() {
        let tracks = vec![
            t("1", "A", "T", Some(100.0)),
            t("2", "A", "T", Some(101.5)),
            t("3", "A", "T", Some(103.0)),
        ];
        assert_eq!(find_duplicates(&tracks, 2.0)[0].len(), 3);
    }

    #[test]
    fn all_checks() {
        let mut ok = t("1", "A", "Good", Some(300.0));
        ok.genre = Some("Techno".into());
        ok.bpm = Some(140.0);
        ok.key = crate::camelot::Key::parse("8A");
        ok.kind = Some("MP3 File".into());
        ok.bitrate = Some(320);
        ok.markers.push(Marker {
            name: String::new(),
            kind: MarkerKind::MemoryCue,
            slot: None,
            type_raw: 0,
            start_s: 0.0,
            end_s: None,
            color: None,
        });
        let mut bad = t("2", "", "Bad", None);
        bad.kind = Some("MP3 File".into());
        bad.bitrate = Some(192);
        bad.bpm = Some(0.0);
        bad.key_raw = Some("??".into());
        bad.path = Some(PathBuf::from("does").join("not").join("exist.mp3"));
        let mut wav = t("3", "A", "Wav", None);
        wav.kind = Some("WAV File".into());
        wav.bitrate = Some(128);

        let lib = Library::new(vec![ok, bad, wav], vec![], None, vec![]);
        let report = run(&lib, &CheckOptions::default());
        // Track 1 has no path, so only "file missing".
        assert_eq!(kinds_of(&report, "1"), [IssueKind::FileMissing]);
        let k2 = kinds_of(&report, "2");
        for k in [
            IssueKind::NoKey,
            IssueKind::NoBpm,
            IssueKind::NoCues,
            IssueKind::LowBitrate,
            IssueKind::NoArtist,
            IssueKind::NoGenre,
            IssueKind::FileMissing,
        ] {
            assert!(k2.contains(&k), "{k:?} missing");
        }
        assert!(!kinds_of(&report, "3").contains(&IssueKind::LowBitrate));
        assert!(report.issues.iter().any(|i| i.detail.contains("\"??\"")));
        assert!(
            report
                .issues
                .iter()
                .any(|i| i.detail == "MP3 at 192 kbit/s, limit is 256")
        );

        let report = run(
            &lib,
            &CheckOptions {
                check_files: false,
                ..Default::default()
            },
        );
        assert!(kinds_of(&report, "1").is_empty());
        assert_eq!(report.clean_tracks(), 1);
        assert_eq!(report.group_count(IssueGroup::MissingTags), 3);
        assert_eq!(report.group_count(IssueGroup::NoKey), 4);
    }

    #[test]
    fn ignoring() {
        let lib = Library::new(vec![t("7", "", "X", None)], vec![], None, vec![]);
        let mut report = run(
            &lib,
            &CheckOptions {
                check_files: false,
                ..Default::default()
            },
        );
        let before = report.count(IssueKind::NoArtist);
        assert_eq!(before, 1);
        let ignored: HashSet<(String, String)> = [("artist".to_string(), "7".to_string())].into();
        report.apply_ignored(&ignored);
        assert_eq!(report.count(IssueKind::NoArtist), 0);
        assert_eq!(report.ignored_count(), 1);
        assert_eq!(report.count(IssueKind::NoGenre), 1);
    }

    #[test]
    fn csv_export() {
        let lib = Library::new(vec![t("7", "", "No, Artist", None)], vec![], None, vec![]);
        let report = run(&lib, &CheckOptions::default());
        let mut buf = Vec::new();
        report
            .write_csv(&mut buf, Some(&[IssueKind::NoArtist]))
            .unwrap();
        let s = String::from_utf8(buf).unwrap();
        let lines: Vec<&str> = s.lines().collect();
        assert_eq!(lines[0], "Problem,TrackID,Artist,Title,Detail");
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains("\"No, Artist\""));
    }

    #[test]
    fn codes() {
        for k in IssueKind::ALL {
            assert_eq!(IssueKind::from_code(k.code()), Some(k));
        }
        for g in IssueGroup::ALL {
            assert_eq!(IssueGroup::from_code(g.code()), Some(g));
        }
        assert_eq!(IssueKind::from_code("BITRATE"), Some(IssueKind::LowBitrate));
        assert_eq!(IssueKind::from_code("x"), None);
    }

    #[test]
    fn durations() {
        assert_eq!(format_duration(402.0), "6:42");
        assert_eq!(format_duration(59.6), "1:00");
        assert_eq!(format_duration(-3.0), "0:00");
    }
}
