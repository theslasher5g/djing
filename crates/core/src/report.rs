//! Set Report: summary sentence, BPM curve, key order and most played tracks of a playlist.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde::Serialize;

use crate::Track;
use crate::camelot::{Key, Transition};
use crate::clock::fmt_length;
use crate::tempo::{fmt_bpm, tempo_match};

/// Tempo changes up to this many BPM count as "flat".
const FLAT_BPM: f64 = 0.5;
/// A tempo change above this many BPM is called a jump (same limit as the Set Planner).
const JUMP_BPM: f64 = 6.0;
/// Number of tracks in the "Most played" list.
pub const MOST_PLAYED: usize = 5;

/// One track of the playlist.
#[derive(Debug, Clone, Serialize)]
pub struct ReportRow {
    pub track_id: String,
    pub title: String,
    /// "Artist - Title".
    pub label: String,
    pub bpm: Option<f64>,
    pub key: Option<Key>,
    pub play_count: u32,
    /// Energy level from the Set Planner, if you set one.
    pub energy: Option<u8>,
    pub duration_s: Option<f64>,
}

/// A key in the key order. `breaks` is true for both keys of a clashing change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KeyStep {
    pub key: Option<Key>,
    pub breaks: bool,
}

/// An entry of "Most played".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Played {
    pub track_id: String,
    pub title: String,
    pub label: String,
    pub play_count: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SetReport {
    pub name: String,
    pub rows: Vec<ReportRow>,
    pub keys: Vec<KeyStep>,
    /// Positions (1-based) of tracks whose incoming key change clashes.
    pub clashes: Vec<usize>,
    pub most_played: Vec<Played>,
    pub summary: String,
    pub total_s: f64,
}

impl SetReport {
    /// (lowest, highest) BPM of the playlist.
    pub fn bpm_range(&self) -> Option<(f64, f64)> {
        let mut it = self.rows.iter().filter_map(|r| r.bpm);
        let first = it.next()?;
        Some(it.fold((first, first), |(lo, hi), b| (lo.min(b), hi.max(b))))
    }

    /// "10 tracks · 58:20".
    pub fn headline(&self) -> String {
        let n = self.rows.len();
        let mut s = format!("{n} track{}", if n == 1 { "" } else { "s" });
        if self.total_s > 0.0 {
            s.push_str(&format!(" · {}", fmt_length(self.total_s)));
        }
        s
    }

    /// Text for the chart's screen reader label.
    pub fn curve_label(&self) -> String {
        match self.bpm_range() {
            None => "No BPM values to draw.".into(),
            Some((lo, hi)) => {
                let first = self.rows.iter().find_map(|r| r.bpm).unwrap_or(lo);
                let last = self.rows.iter().rev().find_map(|r| r.bpm).unwrap_or(hi);
                format!(
                    "BPM curve over {} tracks: starts at {}, ends at {}, between {} and {}.",
                    self.rows.len(),
                    fmt_bpm(first),
                    fmt_bpm(last),
                    fmt_bpm(lo),
                    fmt_bpm(hi)
                )
            }
        }
    }
}

/// Builds the report for `tracks` in playlist order.
pub fn report(name: &str, tracks: &[&Track], energies: &HashMap<String, u8>) -> SetReport {
    let rows: Vec<ReportRow> = tracks
        .iter()
        .map(|t| ReportRow {
            track_id: t.id.clone(),
            title: t.title_or_unknown().to_string(),
            label: t.display_name(),
            bpm: t.bpm_valid(),
            key: t.key,
            play_count: t.play_count,
            energy: energies.get(&t.id).copied(),
            duration_s: t.duration_s.filter(|d| *d > 0.0),
        })
        .collect();

    let mut keys: Vec<KeyStep> = rows
        .iter()
        .map(|r| KeyStep {
            key: r.key,
            breaks: false,
        })
        .collect();
    let mut clashes = Vec::new();
    for i in 1..rows.len() {
        if let (Some(a), Some(b)) = (rows[i - 1].key, rows[i].key)
            && a.transition_to(b) == Transition::Clash
        {
            keys[i - 1].breaks = true;
            keys[i].breaks = true;
            clashes.push(i + 1);
        }
    }

    let mut seen = HashSet::new();
    let mut played: Vec<(usize, &ReportRow)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.play_count > 0 && seen.insert(r.track_id.clone()))
        .collect();
    played.sort_by(|a, b| b.1.play_count.cmp(&a.1.play_count).then(a.0.cmp(&b.0)));
    let most_played = played
        .into_iter()
        .take(MOST_PLAYED)
        .map(|(_, r)| Played {
            track_id: r.track_id.clone(),
            title: r.title.clone(),
            label: r.label.clone(),
            play_count: r.play_count,
        })
        .collect();

    let summary = [
        tempo_sentence(&rows),
        energy_sentence(&rows),
        key_sentence(&rows, &clashes),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    let total_s = rows.iter().filter_map(|r| r.duration_s).sum();

    SetReport {
        name: name.to_string(),
        rows,
        keys,
        clashes,
        most_played,
        summary,
        total_s,
    }
}

/// "Tempo rises from 130 to 148 BPM, flat between tracks 4 and 7, with a jump of 8 BPM into
/// track 8." Half-time and double-time count at their matching tempo.
fn tempo_sentence(rows: &[ReportRow]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let bpms: Vec<(usize, f64)> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.bpm.map(|b| (i, b)))
        .collect();
    let (Some(&(_, first)), Some(&(_, last))) = (bpms.first(), bpms.last()) else {
        return Some("No track in this playlist has a BPM, so there is no tempo curve.".into());
    };
    if bpms.len() < 2 {
        return Some(format!("Only one track has a BPM ({}).", fmt_bpm(first)));
    }
    // Steps between neighbouring tracks that both have a BPM.
    let steps: Vec<(usize, f64)> = bpms
        .windows(2)
        .filter(|w| w[1].0 == w[0].0 + 1)
        .map(|w| (w[1].0, tempo_match(w[0].1, w[1].1, true).diff))
        .collect();

    let overall = last - first;
    let mut clauses = Vec::new();
    let big: Vec<(usize, f64)> = steps
        .iter()
        .copied()
        .filter(|(_, d)| d.abs() > JUMP_BPM)
        .collect();
    let positions = |list: &[(usize, f64)]| -> String {
        let p: Vec<String> = list.iter().map(|(i, _)| (i + 1).to_string()).collect();
        join_and(&p)
    };
    // Big changes in both directions: the curve has no clear direction.
    if big.iter().any(|(_, d)| *d > 0.0) && big.iter().any(|(_, d)| *d < 0.0) {
        let lo = bpms.iter().map(|b| b.1).fold(f64::INFINITY, f64::min);
        let hi = bpms.iter().map(|b| b.1).fold(f64::NEG_INFINITY, f64::max);
        return Some(format!(
            "Tempo moves back and forth between {} and {} BPM, with {} changes of more than 6 BPM, into tracks {}.",
            fmt_bpm(lo),
            fmt_bpm(hi),
            big.len(),
            positions(&big)
        ));
    }
    clauses.push(if overall.abs() < 1.0 {
        format!("Tempo stays around {} BPM", fmt_bpm(first))
    } else if overall > 0.0 {
        format!(
            "Tempo rises from {} to {} BPM",
            fmt_bpm(first),
            fmt_bpm(last)
        )
    } else {
        format!(
            "Tempo falls from {} to {} BPM",
            fmt_bpm(first),
            fmt_bpm(last)
        )
    });
    // Longest run of flat steps (at least two steps, not the whole set).
    let mut best: Option<(usize, usize)> = None;
    let mut run_start: Option<usize> = None;
    let mut prev_idx: Option<usize> = None;
    let close = |start: Option<usize>, end: Option<usize>, best: &mut Option<(usize, usize)>| {
        if let (Some(s), Some(e)) = (start, end)
            && e >= s + 2
            && best.is_none_or(|(bs, be)| e - s > be - bs)
        {
            *best = Some((s, e));
        }
    };
    for &(idx, diff) in &steps {
        let contiguous = prev_idx == Some(idx - 1);
        if diff.abs() <= FLAT_BPM {
            if run_start.is_none() || !contiguous {
                close(run_start, prev_idx, &mut best);
                run_start = Some(idx - 1);
            }
            prev_idx = Some(idx);
        } else {
            close(run_start, prev_idx, &mut best);
            run_start = None;
            prev_idx = Some(idx);
        }
    }
    close(run_start, prev_idx, &mut best);
    if let Some((s, e)) = best
        && !(s == 0 && e + 1 == rows.len())
        && overall.abs() >= 1.0
    {
        clauses.push(format!("flat between tracks {} and {}", s + 1, e + 1));
    }

    match big.as_slice() {
        [] => {}
        [(idx, d)] => {
            let word = if *d > 0.0 { "jump" } else { "drop" };
            clauses.push(format!(
                "with a {word} of {} BPM into track {}",
                fmt_bpm(d.abs()),
                idx + 1
            ));
        }
        many => {
            let word = if many[0].1 > 0.0 { "jumps" } else { "drops" };
            clauses.push(format!(
                "with {} {word} of more than 6 BPM, into tracks {}",
                many.len(),
                positions(many)
            ));
        }
    }
    if overall >= 1.0 {
        let falls: Vec<String> = steps
            .iter()
            .filter(|(_, d)| *d < -1.0 && d.abs() <= JUMP_BPM)
            .map(|(i, _)| (i + 1).to_string())
            .collect();
        match falls.len() {
            0 => {}
            1 => clauses.push(format!("and it dips at track {}", falls[0])),
            _ => clauses.push(format!("and it dips at tracks {}", falls.join(", "))),
        }
    }
    let mut s = clauses.join(", ");
    s.push('.');
    Some(s)
}

/// Energy, if you set it for at least two tracks in the Set Planner.
fn energy_sentence(rows: &[ReportRow]) -> Option<String> {
    let known: Vec<(usize, u8)> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.energy.map(|e| (i, e)))
        .collect();
    if known.len() < 2 {
        return None;
    }
    let drop = known
        .windows(2)
        .map(|w| (w[0].0, i16::from(w[0].1) - i16::from(w[1].1)))
        .filter(|(_, d)| *d >= 2)
        .max_by_key(|(_, d)| *d);
    if let Some((i, _)) = drop {
        return Some(format!("Energy falls after track {}.", i + 1));
    }
    let first = known.first().map_or(0, |k| k.1);
    let last = known.last().map_or(0, |k| k.1);
    Some(if last > first {
        format!("Energy builds from {first} to {last}.")
    } else if last < first {
        format!("Energy eases from {first} to {last}.")
    } else {
        let lo = known.iter().map(|k| k.1).min().unwrap_or(first);
        let hi = known.iter().map(|k| k.1).max().unwrap_or(first);
        if lo == hi {
            format!("Energy stays at {lo}.")
        } else {
            format!("Energy moves between {lo} and {hi}.")
        }
    })
}

/// "Every key change is harmonic, from 7A to 4B." or where it breaks.
fn key_sentence(rows: &[ReportRow], clashes: &[usize]) -> Option<String> {
    if rows.len() < 2 {
        return None;
    }
    let keyed: Vec<Key> = rows.iter().filter_map(|r| r.key).collect();
    let missing = rows.len() - keyed.len();
    let (Some(first), Some(last)) = (keyed.first(), keyed.last()) else {
        return Some("No track has a key, so the key order is unknown.".into());
    };
    let mut s = match clashes {
        [] if keyed.len() < 2 => "Too few keys to judge the key order.".to_string(),
        [] if first == last => format!("Every key change is harmonic, around {first}."),
        [] => format!("Every key change is harmonic, from {first} to {last}."),
        [p] => {
            let a = rows[p - 2].key.map(|k| k.to_string()).unwrap_or_default();
            let b = rows[p - 1].key.map(|k| k.to_string()).unwrap_or_default();
            if *p > 2 {
                format!(
                    "Keys mix harmonically until track {}, then {a} to {b} breaks harmonic mixing.",
                    p - 1
                )
            } else {
                format!(
                    "The change from {a} to {b} into track 2 breaks harmonic mixing; after that the keys fit."
                )
            }
        }
        many => {
            let list: Vec<String> = many.iter().map(|p| p.to_string()).collect();
            format!(
                "{} key changes clash, into tracks {}.",
                many.len(),
                join_and(&list)
            )
        }
    };
    if missing > 0 {
        s.push_str(&format!(
            " {missing} track{} no key.",
            if missing == 1 { " has" } else { "s have" }
        ));
    }
    Some(s)
}

fn join_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The report as plain text.
pub fn export_text(r: &SetReport) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "Set Report: {}", r.name);
    let _ = writeln!(s, "{}", r.headline());
    let _ = writeln!(s);
    let _ = writeln!(s, "{}", r.summary);
    let _ = writeln!(s);
    let curve: Vec<String> = r
        .rows
        .iter()
        .map(|row| row.bpm.map_or_else(|| "–".to_string(), fmt_bpm))
        .collect();
    let _ = writeln!(s, "BPM curve:  {}", curve.join(" → "));
    let keys: Vec<String> = r
        .keys
        .iter()
        .map(|k| {
            let text = k.key.map_or_else(|| "–".to_string(), |k| k.to_string());
            if k.breaks { format!("{text}!") } else { text }
        })
        .collect();
    let _ = writeln!(s, "Key order:  {}", keys.join(" "));
    if !r.clashes.is_empty() {
        let _ = writeln!(s, "            (! marks a key change that clashes)");
    }
    let _ = writeln!(s);
    let _ = writeln!(s, "Most played:");
    if r.most_played.is_empty() {
        let _ = writeln!(s, "  No plays recorded for these tracks.");
    }
    let width = r
        .most_played
        .iter()
        .map(|p| p.play_count.to_string().len())
        .max()
        .unwrap_or(1);
    for p in &r.most_played {
        let _ = writeln!(s, "  {:>width$}  {}", p.play_count, p.label);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, bpm: f64, key: &str, plays: u32) -> Track {
        Track {
            id: id.into(),
            title: format!("T{id}"),
            artist: Some("A".into()),
            bpm: (bpm > 0.0).then_some(bpm),
            key: Key::parse(key),
            play_count: plays,
            duration_s: Some(300.0),
            ..Default::default()
        }
    }

    fn build(tracks: &[Track], energies: &[(&str, u8)]) -> SetReport {
        let refs: Vec<&Track> = tracks.iter().collect();
        let e = energies
            .iter()
            .map(|(k, v)| ((*k).to_string(), *v))
            .collect();
        report("Friday", &refs, &e)
    }

    #[test]
    fn mock_up_example() {
        let tracks = vec![
            t("1", 130.0, "7A", 3),
            t("2", 132.0, "8A", 41),
            t("3", 134.0, "8A", 0),
            t("4", 135.0, "9A", 36),
            t("5", 135.0, "9A", 29),
            t("6", 135.0, "10A", 0),
            t("7", 135.2, "10A", 22),
            t("8", 144.0, "11A", 18),
            t("9", 146.0, "4B", 5),
            t("10", 148.0, "4B", 1),
        ];
        let r = build(&tracks, &[("6", 5), ("7", 5), ("8", 2)]);
        assert_eq!(
            r.summary,
            "Tempo rises from 130 to 148 BPM, flat between tracks 4 and 7, with a jump of 8.8 BPM into track 8. \
             Energy falls after track 7. \
             Keys mix harmonically until track 8, then 11A to 4B breaks harmonic mixing."
        );
        assert_eq!(r.clashes, vec![9]);
        let breaks: Vec<bool> = r.keys.iter().map(|k| k.breaks).collect();
        assert_eq!(breaks.iter().filter(|b| **b).count(), 2);
        assert!(breaks[7] && breaks[8]);
        let top: Vec<u32> = r.most_played.iter().map(|p| p.play_count).collect();
        assert_eq!(top, vec![41, 36, 29, 22, 18]);
        assert_eq!(r.bpm_range(), Some((130.0, 148.0)));
        assert_eq!(r.headline(), "10 tracks · 50:00");
        let text = export_text(&r);
        assert!(
            text.contains("Key order:  7A 8A 8A 9A 9A 10A 10A 11A! 4B! 4B"),
            "{text}"
        );
        assert!(text.contains("  41  A - T2"));
        assert!(r.curve_label().contains("starts at 130, ends at 148"));
    }

    #[test]
    fn flat_falling_and_missing_values() {
        let tracks = vec![
            t("1", 140.0, "8A", 0),
            t("2", 140.0, "", 0),
            t("3", 139.6, "3B", 0),
        ];
        let r = build(&tracks, &[]);
        assert_eq!(
            r.summary,
            "Tempo stays around 140 BPM. Every key change is harmonic, from 8A to 3B. 1 track has no key."
        );
        assert!(r.most_played.is_empty());
        assert!(export_text(&r).contains("No plays recorded"));

        let tracks = vec![t("1", 0.0, "8A", 0), t("2", 0.0, "3B", 0)];
        let r = build(&tracks, &[]);
        assert!(r.summary.starts_with("No track in this playlist has a BPM"));
        assert!(r.summary.contains("The change from 8A to 3B into track 2"));
        assert_eq!(r.bpm_range(), None);

        let r = build(&[], &[]);
        assert_eq!(r.summary, "");
        assert_eq!(r.headline(), "0 tracks");
    }

    #[test]
    fn dips_jumps_and_many_clashes() {
        let tracks = vec![
            t("1", 128.0, "1A", 2),
            t("2", 126.0, "6B", 2),
            t("3", 130.0, "1A", 2),
            t("4", 70.0, "6B", 2), // half-time of 140: a jump of 10
            t("5", 140.0, "6B", 2),
        ];
        let r = build(&tracks, &[("1", 2), ("5", 4)]);
        let back_and_forth = vec![
            t("1", 144.0, "4A", 0),
            t("2", 134.0, "4A", 0),
            t("3", 145.0, "4A", 0),
            t("4", 132.0, "4A", 0),
        ];
        assert_eq!(
            build(&back_and_forth, &[]).summary,
            "Tempo moves back and forth between 132 and 145 BPM, with 3 changes of more than 6 BPM, into tracks 2, 3 and 4. \
             Every key change is harmonic, around 4A."
        );
        let two_jumps = vec![
            t("1", 128.0, "", 0),
            t("2", 136.0, "", 0),
            t("3", 144.0, "", 0),
        ];
        assert!(build(&two_jumps, &[]).summary.starts_with(
            "Tempo rises from 128 to 144 BPM, with 2 jumps of more than 6 BPM, into tracks 2 and 3."
        ));
        assert_eq!(
            r.summary,
            "Tempo rises from 128 to 140 BPM, with a jump of 10 BPM into track 4, and it dips at track 2. \
             Energy builds from 2 to 4. \
             3 key changes clash, into tracks 2, 3 and 4."
        );
        // Ties in plays keep the playlist order; a track twice in the list counts once.
        let mut tracks = tracks;
        tracks.push(t("1", 128.0, "1A", 2));
        let r = build(&tracks, &[]);
        let ids: Vec<&str> = r.most_played.iter().map(|p| p.track_id.as_str()).collect();
        assert_eq!(ids, vec!["1", "2", "3", "4", "5"]);
    }
}
