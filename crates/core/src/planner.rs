//! Set Planner: analysis of a track order with energy levels, and text export.

use std::collections::HashMap;
use std::fmt::Write as _;

use serde::Serialize;

use crate::camelot::{Key, Transition};
use crate::config::PlannerConfig;
use crate::db::SetItem;
use crate::model::{Library, Track};
use crate::tempo::{fmt_bpm, tempo_match};

/// Energy used for tracks that have none set yet.
pub const DEFAULT_ENERGY: u8 = 3;

/// One track of a planned set.
#[derive(Debug, Clone, Serialize)]
pub struct PlanRow {
    pub track_id: String,
    /// "Artist - Title" (from the export, or the saved label if the track is missing).
    pub label: String,
    pub title: String,
    pub bpm: Option<f64>,
    pub key: Option<Key>,
    pub duration_s: Option<f64>,
    pub energy: u8,
    /// `false` if [`DEFAULT_ENERGY`] is used.
    pub energy_set: bool,
    /// `false` if the track is not in the current export.
    pub found: bool,
}

/// What a warning is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum WarningKind {
    BpmJump,
    KeyClash,
    EnergyDrop,
    MissingTrack,
}

/// A warning for one position (1-based) of the set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlanWarning {
    pub position: usize,
    pub kind: WarningKind,
    pub message: String,
}

/// A set with its analysis.
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub rows: Vec<PlanRow>,
    pub warnings: Vec<PlanWarning>,
    /// Sum of the known track lengths in seconds.
    pub total_s: f64,
}

impl Plan {
    /// `true` if any warning points at this 1-based position.
    pub fn warned(&self, position: usize) -> bool {
        self.warnings.iter().any(|w| w.position == position)
    }

    /// "10 tracks · 58 min".
    pub fn headline(&self) -> String {
        let n = self.rows.len();
        format!(
            "{n} track{} · {} min",
            if n == 1 { "" } else { "s" },
            (self.total_s / 60.0).round()
        )
    }
}

/// "Artist - Title" label for saving a track in a set.
pub fn item_for(track: &Track) -> SetItem {
    SetItem {
        track_id: track.id.clone(),
        label: track.display_name(),
    }
}

/// Builds the rows for `items` and checks every transition.
pub fn plan(
    lib: &Library,
    items: &[SetItem],
    energies: &HashMap<String, u8>,
    cfg: &PlannerConfig,
) -> Plan {
    let rows: Vec<PlanRow> = items
        .iter()
        .map(|item| {
            let track = lib.track(&item.track_id);
            let stored = energies.get(&item.track_id).copied();
            PlanRow {
                track_id: item.track_id.clone(),
                label: track.map_or_else(|| item.label.clone(), Track::display_name),
                title: track
                    .map_or_else(|| item.label.clone(), |t| t.title_or_unknown().to_string()),
                bpm: track.and_then(Track::bpm_valid),
                key: track.and_then(|t| t.key),
                duration_s: track.and_then(|t| t.duration_s),
                energy: stored.unwrap_or(DEFAULT_ENERGY),
                energy_set: stored.is_some(),
                found: track.is_some(),
            }
        })
        .collect();
    let warnings = analyze(&rows, cfg);
    let total_s = rows.iter().filter_map(|r| r.duration_s).sum();
    Plan {
        rows,
        warnings,
        total_s,
    }
}

/// Warnings for a BPM jump above the limit, a key clash and an energy drop of more than the
/// limit. Half-time and double-time count at their matching tempo, so 70 → 140 is no jump.
pub fn analyze(rows: &[PlanRow], cfg: &PlannerConfig) -> Vec<PlanWarning> {
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let pos = i + 1;
        if !row.found {
            out.push(PlanWarning {
                position: pos,
                kind: WarningKind::MissingTrack,
                message: format!(
                    "\"{}\" is not in the current export. Remove it or import a newer export.",
                    row.label
                ),
            });
        }
        let Some(prev) = i.checked_sub(1).and_then(|p| rows.get(p)) else {
            continue;
        };
        if let (Some(a), Some(b)) = (prev.bpm, row.bpm) {
            let m = tempo_match(a, b, true);
            if m.diff.abs() > cfg.max_bpm_jump {
                out.push(PlanWarning {
                    position: pos,
                    kind: WarningKind::BpmJump,
                    message: format!(
                        "Tempo jumps by {} BPM ({} to {}). Add a bridge track or spread the change over a few tracks.",
                        fmt_bpm(m.diff.abs()),
                        fmt_bpm(a),
                        fmt_bpm(b)
                    ),
                });
            }
        }
        if let (Some(a), Some(b)) = (prev.key, row.key)
            && a.transition_to(b) == Transition::Clash
        {
            out.push(PlanWarning {
                position: pos,
                kind: WarningKind::KeyClash,
                message: format!(
                    "Key clash: {a} to {b} does not fit. Use a bridge track or change key during a break."
                ),
            });
        }
        let drop = prev.energy.saturating_sub(row.energy);
        if drop > cfg.max_energy_drop {
            out.push(PlanWarning {
                position: pos,
                kind: WarningKind::EnergyDrop,
                message: format!(
                    "Energy drops by {drop} levels. Plan a break or put an energy {} track before it.",
                    prev.energy - 1
                ),
            });
        }
    }
    out
}

/// The set as plain text, for example to print or paste into notes.
pub fn export_text(name: &str, plan: &Plan) -> String {
    let mut s = String::new();
    let title = if name.trim().is_empty() {
        "Untitled set"
    } else {
        name.trim()
    };
    let _ = writeln!(s, "{title}");
    let _ = writeln!(s, "{}", plan.headline());
    let _ = writeln!(s);
    let width = plan.rows.len().to_string().len();
    for (i, r) in plan.rows.iter().enumerate() {
        let bpm = r.bpm.map_or_else(|| "–".to_string(), fmt_bpm);
        let key = r.key.map_or_else(|| "–".to_string(), |k| k.to_string());
        let _ = writeln!(
            s,
            "{:>width$}. {}  [{} BPM · {} · E{}]",
            i + 1,
            r.label,
            bpm,
            key,
            r.energy
        );
    }
    if !plan.warnings.is_empty() {
        let _ = writeln!(s);
        let _ = writeln!(s, "Warnings:");
        for w in &plan.warnings {
            let _ = writeln!(s, "  Track {}: {}", w.position, w.message);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib() -> Library {
        let t = |id: &str, bpm: f64, key: &str| Track {
            id: id.into(),
            title: format!("T{id}"),
            artist: Some("A".into()),
            bpm: Some(bpm),
            key: Key::parse(key),
            duration_s: Some(360.0),
            ..Default::default()
        };
        Library::new(
            vec![
                t("1", 130.0, "7A"),
                t("2", 132.0, "8A"),
                t("3", 140.0, "8A"),
                t("4", 141.0, "3B"),
                t("5", 70.0, "3B"),
            ],
            vec![],
            None,
            vec![],
        )
    }

    fn items(ids: &[&str]) -> Vec<SetItem> {
        ids.iter()
            .map(|id| SetItem {
                track_id: (*id).into(),
                label: format!("Saved {id}"),
            })
            .collect()
    }

    #[test]
    fn warnings() {
        let mut energies = HashMap::new();
        energies.insert("1".to_string(), 2);
        energies.insert("2".to_string(), 5);
        energies.insert("3".to_string(), 2);
        let p = plan(
            &lib(),
            &items(&["1", "2", "3", "4", "5", "99"]),
            &energies,
            &PlannerConfig::default(),
        );
        let kinds: Vec<(usize, WarningKind)> =
            p.warnings.iter().map(|w| (w.position, w.kind)).collect();
        assert_eq!(
            kinds,
            vec![
                (3, WarningKind::BpmJump),
                (3, WarningKind::EnergyDrop),
                (4, WarningKind::KeyClash),
                (6, WarningKind::MissingTrack),
            ]
        );
        assert!(p.warnings[1].message.contains("drops by 3 levels"));
        assert!(p.warnings[1].message.contains("energy 4 track"));
        assert!(p.warnings[2].message.contains("8A to 3B"));
        assert!(p.warned(3));
        assert!(!p.warned(2));
        // 141 → 70 is half-time, no jump. Missing track keeps its saved label.
        assert_eq!(p.rows[5].label, "Saved 99");
        assert!(!p.rows[5].found);
        assert_eq!(p.rows[3].energy, DEFAULT_ENERGY);
        assert!(!p.rows[3].energy_set);
        assert_eq!(p.headline(), "6 tracks · 30 min");
    }

    #[test]
    fn energy_drop_of_two_is_fine() {
        let mut energies = HashMap::new();
        energies.insert("1".to_string(), 5);
        energies.insert("2".to_string(), 3);
        let p = plan(
            &lib(),
            &items(&["1", "2"]),
            &energies,
            &PlannerConfig::default(),
        );
        assert!(p.warnings.is_empty());
    }

    #[test]
    fn text_export() {
        let p = plan(
            &lib(),
            &items(&["1", "2"]),
            &HashMap::new(),
            &PlannerConfig::default(),
        );
        let text = export_text("Club Night", &p);
        assert!(text.starts_with("Club Night\n2 tracks · 12 min\n"));
        assert!(text.contains("1. A - T1  [130 BPM · 7A · E3]"));
        assert!(!text.contains("Warnings"));
        assert!(export_text(" ", &p).starts_with("Untitled set"));
    }
}
