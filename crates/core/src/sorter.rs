//! Auto Sorter: suggests an order for a pool of tracks with a rising BPM ramp and as many
//! harmonic transitions as possible.
//!
//! # How it works
//!
//! Every slot `i` of the set has a target tempo on a straight line from the start BPM to the
//! end BPM. An order costs:
//!
//! * **tempo:** distance of each track from its slot's target, 1 point per 2 BPM;
//! * **key:** for each transition `(1 - fit) * w`, where fit is 1.0 for the same key, 0.9 for
//!   key ±1, 0.8 for an A/B swap, 0.5 if a key is unknown and 0.0 for a clash. `w` grows from
//!   0.5 to 5 with the harmonic priority, so at high priority one clash weighs as much as being
//!   10 BPM off target;
//! * **falling tempo:** a track slower than the one before costs `3 + 2 * drop`. This is
//!   higher than any key cost, so the ramp keeps rising and keys are optimized within it.
//!
//! Finding the cheapest order is a travelling-salesman-like problem, so it is not solved
//! exactly. Instead:
//!
//! 1. **Greedy:** for each slot take the unused track closest to the slot's target tempo (the
//!    key to the previous pick only breaks near-ties), then put the picks in tempo order. This
//!    follows the ramp closely but ignores most key clashes. An earlier version appended the
//!    cheapest next track including keys; on large pools it drifted ahead of the ramp (to dodge
//!    a clash) and could never come back, because every slower track was then a tempo drop.
//! 2. **Local improvement:** repeatedly try swapping any two slots, moving one track up to 12
//!    slots away (the tracks in between shift by one), and replacing any slot with an unused pool
//!    track. Each change that lowers the total cost is kept. Only the cost around the changed
//!    slots is recomputed. This stops when no change helps (a local
//!    optimum) or after a fixed number of passes, so the run time stays predictable even for
//!    large pools.
//!
//! The result is deterministic: ties are broken by pool order.

use serde::Serialize;

use crate::camelot::{Transition, transition};
use crate::model::Track;
use crate::tempo::tempo_match;

/// Settings for one suggestion.
#[derive(Debug, Clone, PartialEq)]
pub struct SortOptions {
    pub start_bpm: f64,
    pub end_bpm: f64,
    /// Number of tracks in the set (capped at the pool size).
    pub length: usize,
    /// 0.0 (tempo only) to 1.0 (keys matter most).
    pub harmonic_priority: f64,
    pub half_double: bool,
}

impl SortOptions {
    /// Defaults for a pool: its BPM range, every track, high harmonic priority.
    pub fn for_pool(pool: &[&Track]) -> Self {
        let bpms: Vec<f64> = pool.iter().filter_map(|t| t.bpm_valid()).collect();
        let min = bpms.iter().copied().fold(f64::INFINITY, f64::min);
        let max = bpms.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (start, end) = if bpms.is_empty() {
            (130.0, 140.0)
        } else {
            (min.floor(), max.ceil())
        };
        Self {
            start_bpm: start,
            end_bpm: end,
            length: bpms.len(),
            harmonic_priority: 0.8,
            half_double: false,
        }
    }
}

/// One slot of the suggested order.
#[derive(Debug, Clone, Serialize)]
pub struct SortedTrack {
    pub track_id: String,
    /// Tempo as played (after half-time or double-time).
    pub bpm: f64,
    /// Transition to the next track; `None` for the last track or an unknown key.
    pub next: Option<Transition>,
}

/// The suggested order with a short summary.
#[derive(Debug, Clone, Serialize)]
pub struct SortResult {
    pub order: Vec<SortedTrack>,
    /// Transitions without a clash and with both keys known.
    pub harmonic: usize,
    pub transitions: usize,
    /// Tracks left out because they have no BPM.
    pub without_bpm: usize,
    /// Pool tracks with a BPM that did not make it into the set.
    pub unused: usize,
}

impl SortResult {
    /// "12 of 13 transitions harmonic · 130 to 142 BPM".
    pub fn headline(&self) -> String {
        let range = match (self.order.first(), self.order.last()) {
            (Some(a), Some(b)) => format!(
                " · {} to {} BPM",
                crate::tempo::fmt_bpm(a.bpm),
                crate::tempo::fmt_bpm(b.bpm)
            ),
            _ => String::new(),
        };
        format!(
            "{} of {} transitions harmonic{range}",
            self.harmonic, self.transitions
        )
    }
}

const MAX_PASSES: usize = 60;
/// How far one track can move in a single improvement step.
const MOVE_WINDOW: usize = 12;

struct Ctx<'a> {
    pool: Vec<(&'a Track, f64)>,
    targets: Vec<f64>,
    w_key: f64,
    half_double: bool,
}

impl Ctx<'_> {
    /// Tempo of pool track `t` when played in slot `slot`.
    fn bpm_at(&self, t: usize, slot: usize) -> f64 {
        let target = self.targets[slot];
        tempo_match(target, self.pool[t].1, self.half_double).effective
    }

    fn tempo_cost(&self, t: usize, slot: usize) -> f64 {
        (self.bpm_at(t, slot) - self.targets[slot]).abs() / 2.0
    }

    fn edge_cost(&self, a: usize, slot_a: usize, b: usize) -> f64 {
        let key = match transition(self.pool[a].0.key, self.pool[b].0.key) {
            Some(t) => 1.0 - t.fit(),
            None => 0.5,
        };
        let drop = self.bpm_at(a, slot_a) - self.bpm_at(b, slot_a + 1);
        let falling = if drop > 0.25 { 3.0 + 2.0 * drop } else { 0.0 };
        self.w_key * key + falling
    }

    /// Cost that belongs to `slot`: its tempo plus the edge from the previous slot.
    fn slot_cost(&self, seq: &[usize], slot: usize) -> f64 {
        let mut c = self.tempo_cost(seq[slot], slot);
        if slot > 0 {
            c += self.edge_cost(seq[slot - 1], slot - 1, seq[slot]);
        }
        c
    }

    /// Cost of the slots `lo..=hi`.
    fn range_cost(&self, seq: &[usize], lo: usize, hi: usize) -> f64 {
        (lo..=hi).map(|s| self.slot_cost(seq, s)).sum()
    }

    /// Cost of the slots touched when `slots` change (each slot and the one after it).
    fn local_cost(&self, seq: &[usize], slots: &[usize]) -> f64 {
        let mut touched: Vec<usize> = slots
            .iter()
            .flat_map(|&s| [s, s + 1])
            .filter(|&s| s < seq.len())
            .collect();
        touched.sort_unstable();
        touched.dedup();
        touched.iter().map(|&s| self.slot_cost(seq, s)).sum()
    }
}

/// Suggests an order for `pool`. Tracks without a BPM are left out.
pub fn sort(pool: &[&Track], opts: &SortOptions) -> SortResult {
    let with_bpm: Vec<(&Track, f64)> = pool
        .iter()
        .filter_map(|t| t.bpm_valid().map(|b| (*t, b)))
        .collect();
    let without_bpm = pool.len() - with_bpm.len();
    let n = opts.length.min(with_bpm.len());
    if n == 0 {
        return SortResult {
            order: Vec::new(),
            harmonic: 0,
            transitions: 0,
            without_bpm,
            unused: with_bpm.len(),
        };
    }
    let targets: Vec<f64> = (0..n)
        .map(|i| {
            if n == 1 {
                opts.start_bpm
            } else {
                opts.start_bpm + (opts.end_bpm - opts.start_bpm) * i as f64 / (n - 1) as f64
            }
        })
        .collect();
    let ctx = Ctx {
        pool: with_bpm,
        targets,
        w_key: 0.5 + 4.5 * opts.harmonic_priority.clamp(0.0, 1.0),
        half_double: opts.half_double,
    };
    let m = ctx.pool.len();

    // 1. Greedy: for each slot the unused track closest to the slot's target tempo. The key
    //    only breaks near-ties (at most 0.4 points), so the pick never drifts away from the
    //    ramp. The picks are then put in tempo order.
    let mut used = vec![false; m];
    let mut seq: Vec<usize> = Vec::with_capacity(n);
    for slot in 0..n {
        let prev = seq.last().copied();
        let best = (0..m).filter(|&t| !used[t]).min_by(|&a, &b| {
            let cost = |t: usize| {
                let key = prev.map_or(0.0, |p| {
                    match transition(ctx.pool[p].0.key, ctx.pool[t].0.key) {
                        Some(tr) => 1.0 - tr.fit(),
                        None => 0.5,
                    }
                });
                ctx.tempo_cost(t, slot) + 0.4 * key
            };
            cost(a).total_cmp(&cost(b))
        });
        let Some(t) = best else { break };
        used[t] = true;
        seq.push(t);
    }
    let played: Vec<f64> = (0..n).map(|slot| ctx.bpm_at(seq[slot], slot)).collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| played[a].total_cmp(&played[b]));
    let mut seq: Vec<usize> = order.iter().map(|&i| seq[i]).collect();

    // 2. Local improvement: swaps and replacements, first improvement wins.
    for _ in 0..MAX_PASSES {
        let mut improved = false;
        for i in 0..n {
            for j in (i + 1)..n {
                let before = ctx.local_cost(&seq, &[i, j]);
                seq.swap(i, j);
                if ctx.local_cost(&seq, &[i, j]) + 1e-9 < before {
                    improved = true;
                } else {
                    seq.swap(i, j);
                }
            }
            for u in 0..m {
                if used[u] {
                    continue;
                }
                let before = ctx.local_cost(&seq, &[i]);
                let old = seq[i];
                seq[i] = u;
                if ctx.local_cost(&seq, &[i]) + 1e-9 < before {
                    used[u] = true;
                    used[old] = false;
                    improved = true;
                } else {
                    seq[i] = old;
                }
            }
        }
        // Move one track up to MOVE_WINDOW slots away. The slots in between shift, so their
        // targets change: the cost of that range (and the edge after it) is compared.
        for i in 0..n {
            let lo_j = i.saturating_sub(MOVE_WINDOW);
            let hi_j = (i + MOVE_WINDOW).min(n - 1);
            for j in lo_j..=hi_j {
                if i == j {
                    continue;
                }
                let (lo, hi) = (i.min(j), (i.max(j) + 1).min(n - 1));
                let before = ctx.range_cost(&seq, lo, hi);
                let t = seq.remove(i);
                seq.insert(j, t);
                if ctx.range_cost(&seq, lo, hi) + 1e-9 < before {
                    improved = true;
                } else {
                    let t = seq.remove(j);
                    seq.insert(i, t);
                }
            }
        }
        if !improved {
            break;
        }
    }

    let order: Vec<SortedTrack> = seq
        .iter()
        .enumerate()
        .map(|(slot, &t)| SortedTrack {
            track_id: ctx.pool[t].0.id.clone(),
            bpm: ctx.bpm_at(t, slot),
            next: seq
                .get(slot + 1)
                .and_then(|&b| transition(ctx.pool[t].0.key, ctx.pool[b].0.key)),
        })
        .collect();
    let transitions = order.len().saturating_sub(1);
    let harmonic = order
        .iter()
        .filter(|s| s.next.is_some_and(Transition::is_harmonic))
        .count();
    SortResult {
        order,
        harmonic,
        transitions,
        without_bpm,
        unused: m - n,
    }
}

/// The suggested order as plain text.
pub fn export_text(title: &str, result: &SortResult, lib: &crate::model::Library) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    let _ = writeln!(s, "{title}");
    let _ = writeln!(s, "{}", result.headline());
    let _ = writeln!(s);
    let width = result.order.len().to_string().len();
    for (i, st) in result.order.iter().enumerate() {
        let track = lib.track(&st.track_id);
        let name = track.map_or_else(|| st.track_id.clone(), Track::display_name);
        let key = track
            .and_then(|t| t.key)
            .map_or_else(|| "–".to_string(), |k| k.to_string());
        let next = match (st.next, i + 1 < result.order.len()) {
            (Some(t), _) => format!("  → {}", t.label()),
            (None, true) => "  → No key".to_string(),
            (None, false) => String::new(),
        };
        let _ = writeln!(
            s,
            "{:>width$}. {name}  [{} BPM · {key}]{next}",
            i + 1,
            crate::tempo::fmt_bpm(st.bpm)
        );
    }
    s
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

    fn opts(start: f64, end: f64, length: usize) -> SortOptions {
        SortOptions {
            start_bpm: start,
            end_bpm: end,
            length,
            harmonic_priority: 0.8,
            half_double: false,
        }
    }

    #[test]
    fn rising_and_harmonic() {
        // Shuffled pool that has a perfect harmonic ramp 7A 8A 8A 9A 9B 10B.
        let tracks = [
            t("e", 135.0, "9B"),
            t("a", 130.0, "7A"),
            t("d", 134.0, "9A"),
            t("b", 131.0, "8A"),
            t("f", 137.0, "10B"),
            t("c", 132.0, "8A"),
            t("x", 133.0, "3B"),
            t("z", 0.0, "8A"),
        ];
        let pool: Vec<&Track> = tracks.iter().collect();
        let r = sort(&pool, &opts(130.0, 137.0, 6));
        let ids: Vec<&str> = r.order.iter().map(|s| s.track_id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d", "e", "f"]);
        assert_eq!(r.harmonic, 5);
        assert_eq!(r.transitions, 5);
        assert_eq!(r.without_bpm, 1);
        assert_eq!(r.unused, 1);
        assert!(r.order.windows(2).all(|w| w[0].bpm <= w[1].bpm));
        assert_eq!(
            r.order
                .iter()
                .map(|s| s.next.map(Transition::label))
                .collect::<Vec<_>>(),
            [
                Some("Key +1"),
                Some("Same key"),
                Some("Key +1"),
                Some("A/B swap"),
                Some("Key +1"),
                None
            ]
        );
        assert_eq!(r.headline(), "5 of 5 transitions harmonic · 130 to 137 BPM");
    }

    #[test]
    fn local_improvement_beats_greedy() {
        // Greedy starts with "a" (exact start tempo) and then has to clash into 8A.
        // Replacing the first track with "a2" removes the clash.
        let tracks = [
            t("a", 130.0, "3B"),
            t("a2", 131.5, "8A"),
            t("c", 132.0, "8A"),
            t("d", 134.0, "8A"),
        ];
        let pool: Vec<&Track> = tracks.iter().collect();
        let r = sort(&pool, &opts(130.0, 134.0, 3));
        let ids: Vec<&str> = r.order.iter().map(|s| s.track_id.as_str()).collect();
        assert_eq!(ids, ["a2", "c", "d"]);
        assert_eq!(r.harmonic, 2);
        // With no harmonic priority, being on tempo wins.
        let low = sort(
            &pool,
            &SortOptions {
                harmonic_priority: 0.0,
                ..opts(130.0, 134.0, 3)
            },
        );
        assert_eq!(low.order[0].track_id, "a");
    }

    #[test]
    fn half_time_tracks() {
        let tracks = [t("a", 130.0, "8A"), t("b", 66.0, "8A"), t("c", 134.0, "8A")];
        let pool: Vec<&Track> = tracks.iter().collect();
        let r = sort(
            &pool,
            &SortOptions {
                half_double: true,
                ..opts(130.0, 134.0, 3)
            },
        );
        let ids: Vec<&str> = r.order.iter().map(|s| s.track_id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(r.order[1].bpm, 132.0);
    }

    #[test]
    fn empty_and_defaults() {
        let r = sort(&[], &opts(130.0, 140.0, 10));
        assert!(r.order.is_empty());
        assert_eq!(r.headline(), "0 of 0 transitions harmonic");
        let tracks = [t("a", 131.4, "8A"), t("b", 139.6, ""), t("c", 0.0, "")];
        let pool: Vec<&Track> = tracks.iter().collect();
        let o = SortOptions::for_pool(&pool);
        assert_eq!((o.start_bpm, o.end_bpm, o.length), (131.0, 140.0, 2));
    }

    #[test]
    fn large_pool_is_quick() {
        let keys = ["8A", "9A", "3B", "10B", "8B", "1A", "12A"];
        let tracks: Vec<Track> = (0..400)
            .map(|i| {
                t(
                    &i.to_string(),
                    128.0 + f64::from(i % 23),
                    keys[i as usize % keys.len()],
                )
            })
            .collect();
        let pool: Vec<&Track> = tracks.iter().collect();
        let start = std::time::Instant::now();
        let r = sort(&pool, &opts(128.0, 150.0, 30));
        assert_eq!(r.order.len(), 30);
        assert!(r.harmonic >= 25, "{}", r.headline());
        let limit = if cfg!(debug_assertions) { 30.0 } else { 2.0 };
        assert!(start.elapsed().as_secs_f64() < limit);
    }

    #[test]
    fn whole_big_playlist_is_quick() {
        // Default length is the whole pool; a 1,000-track playlist must still finish quickly.
        let keys = ["8A", "9A", "3B", "10B", "8B", "1A", "12A", "5A"];
        let tracks: Vec<Track> = (0..1000)
            .map(|i| {
                t(
                    &i.to_string(),
                    126.0 + f64::from((i * 7) % 29),
                    keys[i as usize % keys.len()],
                )
            })
            .collect();
        let pool: Vec<&Track> = tracks.iter().collect();
        let start = std::time::Instant::now();
        let r = sort(&pool, &SortOptions::for_pool(&pool));
        assert_eq!(r.order.len(), 1000);
        let falls: Vec<(usize, f64, f64)> = r
            .order
            .windows(2)
            .enumerate()
            .filter(|(_, w)| w[0].bpm > w[1].bpm)
            .map(|(i, w)| (i, w[0].bpm, w[1].bpm))
            .collect();
        assert!(falls.is_empty(), "{falls:?}");
        let limit = if cfg!(debug_assertions) { 120.0 } else { 5.0 };
        let secs = start.elapsed().as_secs_f64();
        assert!(secs < limit, "{secs:.1} s");
    }
}
