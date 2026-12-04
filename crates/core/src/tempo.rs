//! Tempo comparison, including half-time and double-time matches.

use serde::Serialize;

/// How a candidate tempo relates to a reference tempo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TempoMatch {
    /// Factor applied to the candidate: 1.0, 2.0 (half-time track) or 0.5 (double-time track).
    pub factor: f64,
    /// Candidate tempo after applying the factor.
    pub effective: f64,
    /// `effective - reference` in BPM.
    pub diff: f64,
    /// `diff` in percent of the reference.
    pub diff_pct: f64,
}

impl TempoMatch {
    /// `true` if the match only works at half or double time.
    pub fn is_half_or_double(&self) -> bool {
        self.factor != 1.0
    }
}

/// Compares `candidate` with `reference`. With `half_double`, a candidate at half or double the
/// tempo counts at its doubled or halved value if that is closer.
pub fn tempo_match(reference: f64, candidate: f64, half_double: bool) -> TempoMatch {
    let factors: &[f64] = if half_double {
        &[1.0, 2.0, 0.5]
    } else {
        &[1.0]
    };
    let mut best = make(reference, candidate, 1.0);
    for &f in &factors[1..] {
        let m = make(reference, candidate, f);
        // A clear improvement is needed, so 1.0 wins ties.
        if m.diff.abs() + 0.01 < best.diff.abs() {
            best = m;
        }
    }
    best
}

fn make(reference: f64, candidate: f64, factor: f64) -> TempoMatch {
    let effective = candidate * factor;
    let diff = effective - reference;
    let diff_pct = if reference > 0.0 {
        diff / reference * 100.0
    } else {
        0.0
    };
    TempoMatch {
        factor,
        effective,
        diff,
        diff_pct,
    }
}

/// BPM as text: whole numbers without decimals, otherwise one decimal (`136`, `128.5`).
pub fn fmt_bpm(bpm: f64) -> String {
    if (bpm - bpm.round()).abs() < 0.05 {
        format!("{:.0}", bpm.round())
    } else {
        format!("{bpm:.1}")
    }
}

/// Tempo difference as text: `+2 BPM`, `-1.5 BPM` or `same tempo`.
pub fn fmt_delta(diff: f64) -> String {
    if diff.abs() < 0.05 {
        "same tempo".to_string()
    } else if diff > 0.0 {
        format!("+{} BPM", fmt_bpm(diff))
    } else {
        format!("-{} BPM", fmt_bpm(-diff))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_and_half_time() {
        let m = tempo_match(136.0, 138.0, true);
        assert_eq!(m.factor, 1.0);
        assert!((m.diff - 2.0).abs() < 1e-9);
        let m = tempo_match(136.0, 68.0, true);
        assert_eq!(m.factor, 2.0);
        assert!(m.diff.abs() < 1e-9);
        assert!(m.is_half_or_double());
        let m = tempo_match(70.0, 140.0, true);
        assert_eq!(m.factor, 0.5);
        let m = tempo_match(136.0, 68.0, false);
        assert_eq!(m.factor, 1.0);
        assert!((m.diff_pct + 50.0).abs() < 1e-9);
    }

    #[test]
    fn formatting() {
        assert_eq!(fmt_bpm(136.0), "136");
        assert_eq!(fmt_bpm(136.02), "136");
        assert_eq!(fmt_bpm(128.5), "128.5");
        assert_eq!(fmt_delta(2.0), "+2 BPM");
        assert_eq!(fmt_delta(-1.5), "-1.5 BPM");
        assert_eq!(fmt_delta(0.01), "same tempo");
    }
}
