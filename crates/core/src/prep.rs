//! Track Prep check: are intro, break, drop and outro cues set?
//!
//! A cue counts for a role if its name contains a configured keyword or its
//! color is close to a configured color.

use serde::Serialize;

use crate::config::{CueRule, PrepConfig};
use crate::model::{Library, Marker, Rgb, Track};
use crate::text::simplify;

/// The four roles a prepared track should have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CueRole {
    Intro,
    Break,
    Drop,
    Outro,
}

impl CueRole {
    pub const ALL: [CueRole; 4] = [
        CueRole::Intro,
        CueRole::Break,
        CueRole::Drop,
        CueRole::Outro,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CueRole::Intro => "Intro",
            CueRole::Break => "Break",
            CueRole::Drop => "Drop",
            CueRole::Outro => "Outro",
        }
    }
}

/// Compiled rules (colors already parsed).
#[derive(Debug, Clone)]
pub struct Matcher {
    rules: Vec<(CueRole, Vec<String>, Vec<Rgb>)>,
    tolerance: f64,
}

impl Matcher {
    pub fn new(cfg: &PrepConfig) -> Self {
        let prep = |role: CueRole, r: &CueRule| {
            (
                role,
                r.names
                    .iter()
                    .map(|n| simplify(n))
                    .filter(|n| !n.is_empty())
                    .collect(),
                r.colors.iter().filter_map(|c| Rgb::from_hex(c)).collect(),
            )
        };
        Self {
            rules: vec![
                prep(CueRole::Intro, &cfg.intro),
                prep(CueRole::Break, &cfg.break_),
                prep(CueRole::Drop, &cfg.drop),
                prep(CueRole::Outro, &cfg.outro),
            ],
            tolerance: cfg.color_tolerance,
        }
    }

    /// Roles a marker fulfils. Names win: if the cue name matches a role,
    /// the color is not looked at.
    pub fn roles_of(&self, m: &Marker) -> Vec<CueRole> {
        let name = simplify(&m.name);
        let by_name: Vec<CueRole> = self
            .rules
            .iter()
            .filter(|(_, names, _)| names.iter().any(|kw| name_matches(&name, kw)))
            .map(|(r, _, _)| *r)
            .collect();
        if !by_name.is_empty() {
            return by_name;
        }
        let Some(color) = m.color else {
            return Vec::new();
        };
        self.rules
            .iter()
            .filter(|(_, _, colors)| colors.iter().any(|c| c.distance(color) <= self.tolerance))
            .map(|(r, _, _)| *r)
            .collect()
    }
}

/// A keyword matches if it appears as a whole word (or phrase) in the name.
/// Keywords of 4 or more letters also match the start of a word ("Intro2").
fn name_matches(name: &str, keyword: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let padded = format!(" {name} ");
    if padded.contains(&format!(" {keyword} ")) {
        return true;
    }
    keyword.len() >= 4 && name.split(' ').any(|w| w.starts_with(keyword))
}

/// Prep status of one track.
#[derive(Debug, Clone, Serialize)]
pub struct TrackPrep {
    pub track_id: String,
    pub artist: String,
    pub title: String,
    pub intro: bool,
    #[serde(rename = "break")]
    pub break_: bool,
    pub drop: bool,
    pub outro: bool,
    /// Number of roles set (0–4).
    pub done: u8,
    pub marker_count: usize,
}

impl TrackPrep {
    pub fn has(&self, role: CueRole) -> bool {
        match role {
            CueRole::Intro => self.intro,
            CueRole::Break => self.break_,
            CueRole::Drop => self.drop,
            CueRole::Outro => self.outro,
        }
    }

    pub fn is_complete(&self) -> bool {
        self.done == 4
    }

    /// Missing roles as text, for example "Break, Outro".
    pub fn missing_text(&self) -> String {
        CueRole::ALL
            .iter()
            .filter(|r| !self.has(**r))
            .map(|r| r.label())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Prep status of the whole collection.
#[derive(Debug, Clone, Serialize)]
pub struct PrepReport {
    pub tracks: Vec<TrackPrep>,
    pub total: usize,
    pub complete: usize,
    pub untouched: usize,
    /// Share of roles set across all tracks (0.0–1.0).
    pub role_progress: f64,
    /// Share of fully prepared tracks (0.0–1.0).
    pub progress: f64,
    /// Number of tracks per role.
    pub per_role: Vec<(CueRole, &'static str, usize)>,
}

/// Checks one track.
pub fn check_track(t: &Track, matcher: &Matcher) -> TrackPrep {
    let mut found = [false; 4];
    for m in &t.markers {
        for role in matcher.roles_of(m) {
            if let Some(i) = CueRole::ALL.iter().position(|r| *r == role) {
                found[i] = true;
            }
        }
    }
    TrackPrep {
        track_id: t.id.clone(),
        artist: t.artist.clone().unwrap_or_default(),
        title: t.title.clone(),
        intro: found[0],
        break_: found[1],
        drop: found[2],
        outro: found[3],
        done: found.iter().map(|b| u8::from(*b)).sum(),
        marker_count: t.markers.len(),
    }
}

/// Checks the whole collection.
pub fn run(lib: &Library, cfg: &PrepConfig) -> PrepReport {
    let matcher = Matcher::new(cfg);
    let tracks: Vec<TrackPrep> = lib
        .tracks
        .iter()
        .map(|t| check_track(t, &matcher))
        .collect();
    let total = tracks.len();
    let done_sum: usize = tracks.iter().map(|t| usize::from(t.done)).sum();
    let per_role = CueRole::ALL
        .iter()
        .map(|r| (*r, r.label(), tracks.iter().filter(|t| t.has(*r)).count()))
        .collect();
    let complete = tracks.iter().filter(|t| t.is_complete()).count();
    let share = |n: usize, d: usize| if d == 0 { 0.0 } else { n as f64 / d as f64 };
    PrepReport {
        complete,
        untouched: tracks.iter().filter(|t| t.done == 0).count(),
        role_progress: share(done_sum, total * 4),
        progress: share(complete, total),
        per_role,
        total,
        tracks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MarkerKind;

    fn m(name: &str, color: Option<&str>) -> Marker {
        Marker {
            name: name.into(),
            kind: MarkerKind::HotCue,
            slot: Some(0),
            type_raw: 0,
            start_s: 0.0,
            end_s: None,
            color: color.and_then(Rgb::from_hex),
        }
    }

    #[test]
    fn names() {
        let mt = Matcher::new(&PrepConfig::default());
        assert_eq!(mt.roles_of(&m("Intro", None)), [CueRole::Intro]);
        assert_eq!(mt.roles_of(&m("intro2", None)), [CueRole::Intro]);
        assert_eq!(mt.roles_of(&m("BREAKDOWN 1", None)), [CueRole::Break]);
        assert_eq!(mt.roles_of(&m("Drop!", None)), [CueRole::Drop]);
        assert_eq!(mt.roles_of(&m("Mix Out", None)), [CueRole::Outro]);
        // "in" only as a whole word, not inside "Inside".
        assert!(mt.roles_of(&m("Inside", None)).is_empty());
        assert!(mt.roles_of(&m("Vocal", None)).is_empty());
    }

    #[test]
    fn colors() {
        let mt = Matcher::new(&PrepConfig::default());
        assert_eq!(mt.roles_of(&m("", Some("#28E214"))), [CueRole::Intro]);
        assert_eq!(mt.roles_of(&m("", Some("#2AE016"))), [CueRole::Intro]);
        assert_eq!(mt.roles_of(&m("", Some("#E62828"))), [CueRole::Drop]);
        assert!(mt.roles_of(&m("", Some("#FFFFFF"))).is_empty());
        // The name wins over the color.
        assert_eq!(mt.roles_of(&m("Outro", Some("#28E214"))), [CueRole::Outro]);
    }

    #[test]
    fn collection() {
        let mut full = Track {
            id: "1".into(),
            ..Default::default()
        };
        full.markers = vec![
            m("Intro", None),
            m("Break", None),
            m("Drop", None),
            m("Outro", None),
        ];
        let mut half = Track {
            id: "2".into(),
            ..Default::default()
        };
        half.markers = vec![m("Intro", None), m("", Some("#E62828"))];
        let none = Track {
            id: "3".into(),
            ..Default::default()
        };
        let lib = Library::new(vec![full, half, none], vec![], None, vec![]);
        let r = run(&lib, &PrepConfig::default());
        assert_eq!(r.total, 3);
        assert_eq!(r.complete, 1);
        assert_eq!(r.untouched, 1);
        assert!((r.role_progress - 0.5).abs() < 1e-9);
        assert!((r.progress - 1.0 / 3.0).abs() < 1e-9);
        assert_eq!(r.tracks[1].missing_text(), "Break, Outro");
        assert_eq!(r.per_role[0].2, 2);
    }

    #[test]
    fn empty() {
        let r = run(&Library::default(), &PrepConfig::default());
        assert_eq!(r.progress, 0.0);
    }
}
