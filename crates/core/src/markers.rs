//! Beat Markers: finds moments where the bass energy jumps (drops, ends of breaks) in a WAV
//! recording and suggests them as cut points for reels.
//!
//! The recording is mixed to mono and low-passed at about 150 Hz (kick and bass). Every half
//! second gets the energy of that band in dB. A cut point is where the average of the next 4 s is
//! clearly above the average of the 8 s before.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::clock::fmt_clock;
use crate::config::ReelsConfig;
use crate::error::{Error, Result};
use crate::loudness::wav_error;

/// Length of one analysis block in seconds.
pub const BLOCK_S: f64 = 0.5;
/// Window before and after a candidate, in blocks.
const BEFORE: usize = 16;
const AFTER: usize = 8;
/// Two cut points are at least this far apart (the stronger one wins).
const GAP_S: f64 = 30.0;
/// No block in the 8 s before a cut point may be silence (full-band level in dBFS).
const SILENCE_DB: f64 = -50.0;
/// The first 30 s are skipped (fade-in at the start of a recording).
const EDGE_S: f64 = 30.0;
/// Corner frequency of the low-pass for the bass band.
const LOWPASS_HZ: f64 = 150.0;
/// Lowest level used for empty blocks.
const FLOOR_DB: f64 = -100.0;
/// Suggested reel around a cut point: from 8 s before to 22 s after (30 s in total).
pub const CLIP_LEAD_S: f64 = 8.0;
pub const CLIP_TAIL_S: f64 = 22.0;

/// How clear a cut point is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Strength {
    Strong,
    Medium,
}

impl Strength {
    pub fn label(self) -> &'static str {
        match self {
            Strength::Strong => "strong",
            Strength::Medium => "medium",
        }
    }
}

/// A suggested cut point.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Marker {
    pub at_s: f64,
    /// Rise of the bass energy in dB.
    pub rise_db: f64,
    pub strength: Strength,
}

impl Marker {
    /// "Energy jump, drop" for strong rises, "Break ends" for medium ones.
    pub fn description(&self) -> &'static str {
        match self.strength {
            Strength::Strong => "Energy jump, drop",
            Strength::Medium => "Break ends",
        }
    }

    /// Suggested reel: start and end in seconds of the recording.
    pub fn clip_window(&self, duration_s: f64) -> (f64, f64) {
        let start = (self.at_s - CLIP_LEAD_S).max(0.0);
        let end = (self.at_s + CLIP_TAIL_S).min(duration_s.max(self.at_s));
        (start, end)
    }

    /// "04:18" (or "1:04:18").
    pub fn time_text(&self) -> String {
        fmt_clock(self.at_s, false)
    }
}

/// Result of [`analyze`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MarkerReport {
    pub path: PathBuf,
    pub duration_s: f64,
    /// Cut points in time order.
    pub markers: Vec<Marker>,
}

impl MarkerReport {
    /// Plain text for the CLI.
    pub fn text(&self) -> String {
        let mut out = format!(
            "{} ({}): {} suggested cut point{}\n",
            self.path.display(),
            fmt_clock(self.duration_s, false),
            self.markers.len(),
            if self.markers.len() == 1 { "" } else { "s" }
        );
        if self.markers.is_empty() {
            out.push_str(
                "No clear energy jumps found. Lower [reels] marker_db in dj.toml to see smaller ones.\n",
            );
        }
        for m in &self.markers {
            let (a, b) = m.clip_window(self.duration_s);
            out.push_str(&format!(
                "{:>8}  {:<18} {:<6}  +{:.0} dB   reel {}–{}\n",
                m.time_text(),
                m.description(),
                m.strength.label(),
                m.rise_db,
                fmt_clock(a, false),
                fmt_clock(b, false)
            ));
        }
        out
    }
}

/// Two cascaded one-pole low-pass filters.
struct LowPass {
    alpha: f64,
    a: f64,
    b: f64,
}

impl LowPass {
    fn new(rate: u32) -> Self {
        let alpha = 1.0 - (-2.0 * std::f64::consts::PI * LOWPASS_HZ / f64::from(rate)).exp();
        Self {
            alpha,
            a: 0.0,
            b: 0.0,
        }
    }

    fn next(&mut self, x: f64) -> f64 {
        self.a += self.alpha * (x - self.a);
        self.b += self.alpha * (self.a - self.b);
        self.b
    }
}

fn to_db(mean_square: f64) -> f64 {
    if mean_square > 0.0 {
        (10.0 * mean_square.log10()).max(FLOOR_DB)
    } else {
        FLOOR_DB
    }
}

/// Analyzes a WAV recording. `progress` gets the share done (0.0–1.0).
pub fn analyze(
    path: &Path,
    cfg: &ReelsConfig,
    progress: &mut dyn FnMut(f32),
) -> Result<MarkerReport> {
    let mut reader = hound::WavReader::open(path).map_err(|e| wav_error(path, e))?;
    let spec = reader.spec();
    if spec.channels == 0 || spec.sample_rate == 0 {
        return Err(Error::Input(format!(
            "{} has no audio channels.",
            path.display()
        )));
    }
    let channels = usize::from(spec.channels);
    let rate = spec.sample_rate;
    let float = spec.sample_format == hound::SampleFormat::Float;
    let scale = if float {
        1.0
    } else {
        if !(8..=32).contains(&spec.bits_per_sample) {
            return Err(Error::Input(format!(
                "{} uses {} bits per sample, which is not supported.",
                path.display(),
                spec.bits_per_sample
            )));
        }
        1.0 / (1_i64 << (spec.bits_per_sample - 1)) as f64
    };
    let total = u64::from(reader.duration()).max(1);
    let block_frames = ((f64::from(rate) * BLOCK_S) as usize).max(1);

    let mut lp = LowPass::new(rate);
    let (mut bass, mut full) = (Vec::new(), Vec::new());
    let (mut sum_bass, mut sum_full) = (0.0_f64, 0.0_f64);
    let mut in_block = 0usize;
    let mut frames: u64 = 0;
    let mut frame_sum = 0.0_f64;
    let mut ch = 0usize;

    let mut push = |x: f64| {
        frame_sum += x;
        ch += 1;
        if ch < channels {
            return;
        }
        let mono = frame_sum / channels as f64;
        frame_sum = 0.0;
        ch = 0;
        let low = lp.next(mono);
        sum_bass += low * low;
        sum_full += mono * mono;
        in_block += 1;
        frames += 1;
        if in_block == block_frames {
            bass.push(to_db(sum_bass / block_frames as f64));
            full.push(to_db(sum_full / block_frames as f64));
            sum_bass = 0.0;
            sum_full = 0.0;
            in_block = 0;
            if bass.len() % 20 == 0 {
                progress((frames as f64 / total as f64).min(1.0) as f32);
            }
        }
    };
    if float {
        for s in reader.samples::<f32>() {
            push(f64::from(s.map_err(|e| wav_error(path, e))?));
        }
    } else {
        for s in reader.samples::<i32>() {
            push(f64::from(s.map_err(|e| wav_error(path, e))?) * scale);
        }
    }
    progress(1.0);

    let markers = find_markers(&bass, &full, cfg.marker_db, cfg.strong_db);
    Ok(MarkerReport {
        path: path.to_path_buf(),
        duration_s: frames as f64 / f64::from(rate),
        markers,
    })
}

fn mean(v: &[f64]) -> f64 {
    if v.is_empty() {
        FLOOR_DB
    } else {
        v.iter().sum::<f64>() / v.len() as f64
    }
}

/// Finds cut points in per-block levels (dB, one value every [`BLOCK_S`]): the bass band must rise
/// by at least `marker_db`; `strong_db` or more is a strong one.
pub fn find_markers(bass: &[f64], full: &[f64], marker_db: f64, strong_db: f64) -> Vec<Marker> {
    let n = bass.len().min(full.len());
    if n < BEFORE + AFTER {
        return Vec::new();
    }
    let first = BEFORE.max((EDGE_S / BLOCK_S) as usize);
    if first > n - AFTER {
        return Vec::new();
    }
    let mut candidates: Vec<(usize, f64)> = (first..=n - AFTER)
        .filter(|&i| full[i - BEFORE..i].iter().all(|&v| v > SILENCE_DB))
        .map(|i| (i, mean(&bass[i..i + AFTER]) - mean(&bass[i - BEFORE..i])))
        .filter(|&(_, rise)| rise >= marker_db)
        .collect();
    // Strongest first; earlier wins ties. Keep only points far enough from a stronger one.
    candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let gap = (GAP_S / BLOCK_S) as usize;
    let mut chosen: Vec<(usize, f64)> = Vec::new();
    for (i, rise) in candidates {
        if chosen.iter().all(|&(j, _)| i.abs_diff(j) >= gap) {
            chosen.push((i, rise));
        }
    }
    chosen.sort_by_key(|&(i, _)| i);
    chosen
        .into_iter()
        .map(|(i, rise)| Marker {
            at_s: i as f64 * BLOCK_S,
            rise_db: rise,
            strength: if rise >= strong_db {
                Strength::Strong
            } else {
                Strength::Medium
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hi-hat (5 kHz) all the time, bass (60 Hz) with amplitude `bass(t)`.
    fn write_wav(path: &Path, secs: f64, bass: impl Fn(f64) -> f64) {
        let rate = 22_050;
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        let tau = std::f64::consts::TAU;
        for i in 0..(secs * f64::from(rate)) as usize {
            let t = i as f64 / f64::from(rate);
            let v = 0.1 * (tau * 5000.0 * t).sin() + bass(t) * (tau * 60.0 * t).sin();
            let s = (v * 32_000.0) as i16;
            w.write_sample(s).unwrap();
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
    }

    #[test]
    fn drop_and_break_end_are_found() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("mix.wav");
        // Break without bass 30–50 s (drop at 50), quiet bass 80–95 s (break ends at 95).
        write_wav(&p, 120.0, |t| {
            if (30.0..50.0).contains(&t) {
                0.0
            } else if (80.0..95.0).contains(&t) {
                0.15
            } else {
                0.5
            }
        });
        let mut last = 0.0;
        let r = analyze(&p, &ReelsConfig::default(), &mut |f| last = f).unwrap();
        assert_eq!(last, 1.0);
        assert!((r.duration_s - 120.0).abs() < 0.01);
        assert_eq!(r.markers.len(), 2, "{:?}", r.markers);
        let (a, b) = (&r.markers[0], &r.markers[1]);
        assert!((a.at_s - 50.0).abs() <= 0.5, "{a:?}");
        assert_eq!(a.strength, Strength::Strong);
        assert_eq!(a.description(), "Energy jump, drop");
        assert!((b.at_s - 95.0).abs() <= 0.5, "{b:?}");
        assert_eq!(b.strength, Strength::Medium);
        assert_eq!(b.description(), "Break ends");
        assert_eq!(a.clip_window(r.duration_s), (42.0, 72.0));
        assert_eq!(b.clip_window(r.duration_s), (87.0, 117.0));
        let t = r.text();
        assert!(t.contains("00:50  Energy jump, drop"), "{t}");
        assert!(t.contains("reel 00:42–01:12"), "{t}");
    }

    #[test]
    fn steady_music_has_no_markers() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("flat.wav");
        write_wav(&p, 40.0, |_| 0.5);
        let r = analyze(&p, &ReelsConfig::default(), &mut |_| {}).unwrap();
        assert!(r.markers.is_empty());
        assert!(r.text().contains("No clear energy jumps"));
    }

    #[test]
    fn rules() {
        // A start from silence (after the first 30 s) is not a cut point.
        let mut bass = vec![FLOOR_DB; 70];
        bass.extend(vec![-10.0; 40]);
        let mut full = vec![FLOOR_DB; 70];
        full.extend(vec![-12.0; 40]);
        assert!(find_markers(&bass, &full, 6.0, 12.0).is_empty());
        // A jump in the first 30 s is skipped (fade-in).
        let mut bass = vec![-30.0; 20];
        bass.extend(vec![-5.0; 60]);
        let full = vec![-15.0; bass.len()];
        assert!(find_markers(&bass, &full, 6.0, 12.0).is_empty());
        // Two jumps 10 s apart: only the stronger one stays.
        let mut bass = vec![-30.0; 40];
        bass.extend(vec![-22.0; 20]);
        bass.extend(vec![-5.0; 40]);
        let full = vec![-15.0; bass.len()];
        let m = find_markers(&bass, &full, 6.0, 12.0);
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m[0].at_s, 30.0);
        // Too short for the windows.
        assert!(find_markers(&[0.0; 10], &[0.0; 10], 6.0, 12.0).is_empty());
    }

    #[test]
    fn bad_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("bad.wav");
        std::fs::write(&p, b"RIFF").unwrap();
        let e = analyze(&p, &ReelsConfig::default(), &mut |_| {})
            .unwrap_err()
            .to_string();
        assert!(e.contains("not a valid WAV"), "{e}");
    }
}
