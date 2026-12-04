//! Bridge Builder: 2–4 tracks between a start and an end track that change the tempo in even
//! steps and fit harmonically.
//!
//! The in-between slots get target tempos on a straight line from the start to the end BPM.
//! For each slot the closest tracks by tempo are candidates. A small dynamic program then picks
//! one candidate per slot so that the sum of these costs is lowest:
//!
//! * tempo: the squared distance from the slot's target in half steps, so one big miss costs
//!   more than two small ones;
//! * key: 3 points for a clash, 1.5 if a key is unknown, less for close keys;
//! * a step above 6 BPM (the Set Planner's warning limit) or tempo going the wrong way.
//!
//! A track is used at most once per bridge.

use std::collections::HashSet;

use serde::Serialize;

use crate::camelot::{Transition, transition};
use crate::error::{Error, Result};
use crate::model::Track;
use crate::tempo::fmt_bpm;

/// Candidates per slot. Keeps the dynamic program small for big collections.
const CANDIDATES: usize = 150;
/// Key cost weight: one clash weighs as much as being three steps off target.
const W_KEY: f64 = 3.0;
/// Steps above this many BPM are penalized (same limit as the Set Planner warning).
const MAX_STEP: f64 = 6.0;

/// One track of a bridge (or the end track).
#[derive(Debug, Clone, Serialize)]
pub struct BridgeStep {
    pub track_id: String,
    pub bpm: f64,
    /// Tempo change from the previous track.
    pub delta: f64,
    /// Key transition from the previous track; `None` if a key is unknown.
    pub transition: Option<Transition>,
}

/// A suggested bridge.
#[derive(Debug, Clone, Serialize)]
pub struct Bridge {
    pub from_id: String,
    pub from_bpm: f64,
    /// The tracks in between.
    pub steps: Vec<BridgeStep>,
    /// The end track, with the step from the last bridge track.
    pub end: BridgeStep,
}

impl Bridge {
    /// Transitions with both keys known and no clash, out of all transitions.
    pub fn harmonic(&self) -> (usize, usize) {
        let all: Vec<&BridgeStep> = self.steps.iter().chain([&self.end]).collect();
        let ok = all
            .iter()
            .filter(|s| s.transition.is_some_and(Transition::is_harmonic))
            .count();
        (ok, all.len())
    }

    /// TrackIDs from start to end.
    pub fn track_ids(&self) -> Vec<String> {
        std::iter::once(self.from_id.clone())
            .chain(self.steps.iter().map(|s| s.track_id.clone()))
            .chain([self.end.track_id.clone()])
            .collect()
    }
}

/// Number of bridge tracks used when none is given: steps of about 3 BPM, 2 to 4 tracks.
pub fn auto_count(from_bpm: f64, to_bpm: f64) -> usize {
    let steps = ((to_bpm - from_bpm).abs() / 3.0).ceil() as usize;
    steps.saturating_sub(1).clamp(2, 4)
}

/// Finds a bridge from `from` to `to` using tracks of `pool`. `count` is the number of tracks in
/// between (2–4, `None` picks one). Tracks in `exclude` are not used, which gives alternatives.
pub fn build(
    pool: &[&Track],
    from: &Track,
    to: &Track,
    count: Option<usize>,
    exclude: &HashSet<String>,
) -> Result<Bridge> {
    let from_bpm = from.bpm_valid().ok_or_else(|| {
        Error::Input(format!(
            "\"{}\" has no BPM, so no tempo ramp can start there.",
            from.display_name()
        ))
    })?;
    let to_bpm = to.bpm_valid().ok_or_else(|| {
        Error::Input(format!(
            "\"{}\" has no BPM, so no tempo ramp can end there.",
            to.display_name()
        ))
    })?;
    if from.id == to.id {
        return Err(Error::Input(
            "Start and end are the same track. Pick two different tracks.".into(),
        ));
    }
    let k = count
        .unwrap_or_else(|| auto_count(from_bpm, to_bpm))
        .clamp(2, 4);
    let step = (to_bpm - from_bpm) / (k + 1) as f64;
    let scale = (step.abs() * 0.5).max(1.0);
    let rising = to_bpm >= from_bpm;
    let targets: Vec<f64> = (1..=k).map(|j| from_bpm + step * j as f64).collect();

    let usable: Vec<(&Track, f64)> = pool
        .iter()
        .filter(|t| t.id != from.id && t.id != to.id && !exclude.contains(&t.id))
        .filter_map(|t| t.bpm_valid().map(|b| (*t, b)))
        .collect();

    let key_cost = |a: &Track, b: &Track| match transition(a.key, b.key) {
        Some(t) => W_KEY * (1.0 - t.fit()),
        None => W_KEY * 0.5,
    };
    let wrong_way = |a: f64, b: f64| {
        let back = if rising { a - b } else { b - a };
        let wrong = if back > 0.25 { 2.0 + back } else { 0.0 };
        let jump = (b - a).abs();
        wrong
            + if jump > MAX_STEP {
                4.0 + (jump - MAX_STEP)
            } else {
                0.0
            }
    };

    // Candidates per slot: the closest tracks by tempo.
    let mut slots: Vec<Vec<(&Track, f64)>> = Vec::with_capacity(k);
    for &target in &targets {
        let mut c: Vec<(&Track, f64)> = usable
            .iter()
            .copied()
            .filter(|(_, b)| (b - target).abs() <= step.abs().max(2.0) * 1.5)
            .collect();
        c.sort_by(|a, b| (a.1 - target).abs().total_cmp(&(b.1 - target).abs()));
        c.truncate(CANDIDATES);
        if c.is_empty() {
            return Err(Error::Input(format!(
                "No track near {} BPM to bridge from {} to {} BPM{}.",
                fmt_bpm(target),
                fmt_bpm(from_bpm),
                fmt_bpm(to_bpm),
                if exclude.is_empty() {
                    ""
                } else {
                    " without repeating earlier suggestions"
                }
            )));
        }
        slots.push(c);
    }

    // cost[j][c] = best cost of a path ending with candidate c in slot j; back[j][c] = previous.
    let mut cost: Vec<Vec<f64>> = Vec::with_capacity(k);
    let mut back: Vec<Vec<usize>> = Vec::with_capacity(k);
    for (j, cands) in slots.iter().enumerate() {
        let mut cj = Vec::with_capacity(cands.len());
        let mut bj = Vec::with_capacity(cands.len());
        for &(t, b) in cands {
            let tempo = ((b - targets[j]) / scale).powi(2);
            if j == 0 {
                cj.push(tempo + key_cost(from, t) + wrong_way(from_bpm, b));
                bj.push(usize::MAX);
                continue;
            }
            let mut best = (f64::INFINITY, usize::MAX);
            for (p, &(pt, pb)) in slots[j - 1].iter().enumerate() {
                if !cost[j - 1][p].is_finite() || path_contains(&slots, &back, j - 1, p, &t.id) {
                    continue;
                }
                let c = cost[j - 1][p] + key_cost(pt, t) + wrong_way(pb, b);
                if c < best.0 {
                    best = (c, p);
                }
            }
            cj.push(best.0 + tempo);
            bj.push(best.1);
        }
        cost.push(cj);
        back.push(bj);
    }

    // Close with the end track.
    let last = k - 1;
    let best_last = slots[last]
        .iter()
        .enumerate()
        .filter(|(c, _)| cost[last][*c].is_finite())
        .map(|(c, &(t, b))| (cost[last][c] + key_cost(t, to) + wrong_way(b, to_bpm), c))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, c)| c)
        .ok_or_else(|| Error::Input("Not enough different tracks for this bridge.".into()))?;

    let mut picks = vec![best_last; k];
    for j in (1..k).rev() {
        picks[j - 1] = back[j][picks[j]];
    }

    let mut steps = Vec::with_capacity(k);
    let (mut prev_t, mut prev_b) = (from, from_bpm);
    for (j, &c) in picks.iter().enumerate() {
        let (t, b) = slots[j][c];
        steps.push(BridgeStep {
            track_id: t.id.clone(),
            bpm: b,
            delta: b - prev_b,
            transition: transition(prev_t.key, t.key),
        });
        prev_t = t;
        prev_b = b;
    }
    let end = BridgeStep {
        track_id: to.id.clone(),
        bpm: to_bpm,
        delta: to_bpm - prev_b,
        transition: transition(prev_t.key, to.key),
    };
    Ok(Bridge {
        from_id: from.id.clone(),
        from_bpm,
        steps,
        end,
    })
}

/// `true` if the best path ending at candidate `c` of slot `j` already uses track `id`.
fn path_contains(
    slots: &[Vec<(&Track, f64)>],
    back: &[Vec<usize>],
    j: usize,
    c: usize,
    id: &str,
) -> bool {
    let (mut j, mut c) = (j, c);
    loop {
        if slots[j][c].0.id == id {
            return true;
        }
        if j == 0 {
            return false;
        }
        c = back[j][c];
        if c == usize::MAX {
            return false;
        }
        j -= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camelot::Key;

    fn t(id: &str, bpm: f64, key: &str) -> Track {
        Track {
            id: id.into(),
            title: format!("T{id}"),
            bpm: Some(bpm),
            key: Key::parse(key),
            ..Default::default()
        }
    }

    fn tracks() -> Vec<Track> {
        vec![
            t("from", 136.0, "8A"),
            t("to", 148.0, "9A"),
            t("b1", 139.0, "8A"),
            t("b2", 142.0, "9A"),
            t("b3", 145.0, "9A"),
            t("x1", 139.5, "3B"),
            t("x2", 142.0, "4B"),
            t("y2", 141.0, "8A"),
            t("y3", 144.0, "9A"),
            t("nobpm", 0.0, "9A"),
        ]
    }

    #[test]
    fn even_harmonic_ramp() {
        let all = tracks();
        let pool: Vec<&Track> = all.iter().collect();
        let b = build(&pool, &all[0], &all[1], None, &HashSet::new()).unwrap();
        assert_eq!(auto_count(136.0, 148.0), 3);
        let ids: Vec<&str> = b.steps.iter().map(|s| s.track_id.as_str()).collect();
        assert_eq!(ids, ["b1", "b2", "b3"]);
        assert!(b.steps.iter().all(|s| (s.delta - 3.0).abs() < 1e-9));
        assert!((b.end.delta - 3.0).abs() < 1e-9);
        assert_eq!(b.harmonic(), (4, 4));
        assert_eq!(b.track_ids().len(), 5);
    }

    #[test]
    fn alternatives_and_counts() {
        let all = tracks();
        let pool: Vec<&Track> = all.iter().collect();
        let first = build(&pool, &all[0], &all[1], Some(2), &HashSet::new()).unwrap();
        assert_eq!(first.steps.len(), 2);
        let used: HashSet<String> = first.steps.iter().map(|s| s.track_id.clone()).collect();
        let second = build(&pool, &all[0], &all[1], Some(2), &used).unwrap();
        assert!(second.steps.iter().all(|s| !used.contains(&s.track_id)));
        // Ask for 9 tracks: capped at 4. Not enough distinct tracks near the targets → error
        // or a valid bridge, never a repeated track.
        if let Ok(b) = build(&pool, &all[0], &all[1], Some(9), &HashSet::new()) {
            assert_eq!(b.steps.len(), 4);
            let ids: HashSet<&str> = b.steps.iter().map(|s| s.track_id.as_str()).collect();
            assert_eq!(ids.len(), 4);
        }
    }

    #[test]
    fn falling_tempo_works_too() {
        let all = tracks();
        let pool: Vec<&Track> = all.iter().collect();
        let b = build(&pool, &all[1], &all[0], Some(3), &HashSet::new()).unwrap();
        assert!(b.steps.windows(2).all(|w| w[1].bpm <= w[0].bpm));
    }

    #[test]
    fn errors() {
        let all = tracks();
        let pool: Vec<&Track> = all.iter().collect();
        let err = build(&pool, &all[9], &all[1], None, &HashSet::new()).unwrap_err();
        assert!(err.to_string().contains("has no BPM"));
        assert!(build(&pool, &all[0], &all[0], None, &HashSet::new()).is_err());
        let far = t("far", 200.0, "8A");
        let err = build(&pool, &all[0], &far, None, &HashSet::new()).unwrap_err();
        assert!(err.to_string().contains("No track near"), "{err}");
    }
}
