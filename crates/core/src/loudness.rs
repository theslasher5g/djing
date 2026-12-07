//! Loudness Check for WAV recordings: integrated loudness (EBU R128), loudness range, true peak,
//! clipping moments and sudden level jumps.
//!
//! The file is read in one-second blocks, so a one-hour recording never sits in memory as a whole.
//! The file is only read, never changed.

use std::path::{Path, PathBuf};

use ebur128::{EbuR128, Mode};
use serde::Serialize;

use crate::clock::{count_word, fmt_clock};
use crate::config::LoudnessConfig;
use crate::error::{Error, Result};

/// Short-term values below this count as silence (the absolute gate of EBU R128).
pub const FLOOR_LUFS: f64 = -70.0;
/// Clipped samples closer together than this belong to one clipping moment.
const CLIP_MERGE_S: f64 = 0.5;
/// Short-term windows compared for a sudden jump (seconds apart).
const JUMP_WINDOW_S: usize = 3;
/// Minimum distance between two reported jumps.
const JUMP_GAP_S: usize = 15;
/// Levels below this are ignored for jumps (start, end, silence between tracks).
const JUMP_SILENCE_LUFS: f64 = -40.0;
/// The first and last seconds are not checked for jumps (fade-in and fade-out).
const JUMP_EDGE_S: usize = 30;
/// More clipping moments than this (or more clipped samples than [`MANY_CLIPPED`]) means the
/// recording should be redone.
const MANY_CLIPS: usize = 5;
const MANY_CLIPPED: u64 = 200;

/// What an event is about.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum EventKind {
    /// Samples at or above full scale. `samples` counts frames where any channel clipped.
    Clipping { samples: u64, peak_db: f64 },
    /// Short-term loudness changed by `change_lu` within a few seconds.
    Jump { change_lu: f64 },
}

/// A moment in the recording worth listening to.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LoudnessEvent {
    pub at_s: f64,
    pub kind: EventKind,
}

impl LoudnessEvent {
    pub fn is_clipping(&self) -> bool {
        matches!(self.kind, EventKind::Clipping { .. })
    }

    /// "Clipping, 3 samples" or "Sudden jump" / "Sudden drop".
    pub fn description(&self) -> String {
        match self.kind {
            EventKind::Clipping { samples, .. } => format!(
                "Clipping, {samples} sample{}",
                if samples == 1 { "" } else { "s" }
            ),
            EventKind::Jump { change_lu } if change_lu > 0.0 => "Sudden jump in loudness".into(),
            EventKind::Jump { .. } => "Sudden drop in loudness".into(),
        }
    }

    /// "+0.1 dBFS" or "+7.2 LU".
    pub fn value(&self) -> String {
        match self.kind {
            EventKind::Clipping { peak_db, .. } => format!("{} dBFS", signed(peak_db)),
            EventKind::Jump { change_lu } => format!("{} LU", signed(change_lu)),
        }
    }
}

/// "+0.1", "-6.4", "+0.0".
fn signed(v: f64) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r >= 0.0 {
        format!("+{:.1}", r.abs())
    } else {
        format!("{r:.1}")
    }
}

/// How good the recording is for an upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum VerdictLevel {
    Ready,
    ReadyWithNotes,
    Fix,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verdict {
    pub level: VerdictLevel,
    pub text: String,
}

/// Result of a Loudness Check.
#[derive(Debug, Clone, Serialize)]
pub struct LoudnessReport {
    pub path: PathBuf,
    pub duration_s: f64,
    pub sample_rate: u32,
    pub channels: u16,
    /// Bits per sample; `float` for 32-bit float files.
    pub bits: u16,
    pub float: bool,
    /// Integrated loudness in LUFS. `None` if the recording is silent.
    pub integrated: Option<f64>,
    /// Loudness range in LU.
    pub range: Option<f64>,
    /// Highest true peak of all channels in dBTP. `None` for digital silence.
    pub true_peak_db: Option<f64>,
    /// Highest sample peak in dBFS.
    pub sample_peak_db: Option<f64>,
    /// Short-term loudness (3 s window) at the end of every second, in LUFS, floored at -70.
    pub shortterm: Vec<f64>,
    /// Clipping moments and jumps, in time order.
    pub events: Vec<LoudnessEvent>,
    /// Frames where at least one channel clipped.
    pub clipped_samples: u64,
    /// Limits used for the verdict.
    pub config: LoudnessConfig,
}

impl LoudnessReport {
    pub fn clip_count(&self) -> usize {
        self.events.iter().filter(|e| e.is_clipping()).count()
    }

    pub fn jump_count(&self) -> usize {
        self.events.len() - self.clip_count()
    }

    /// A short verdict: ready, ready with notes, or fix before upload.
    pub fn verdict(&self) -> Verdict {
        let Some(lufs) = self.integrated else {
            return Verdict {
                level: VerdictLevel::Fix,
                text: "The recording is silent. Check the recording input and the master level in rekordbox, then record again.".into(),
            };
        };
        let clips = self.clip_count();
        let clip_times: Vec<String> = self
            .events
            .iter()
            .filter(|e| e.is_clipping())
            .map(|e| fmt_clock(e.at_s, false))
            .collect();
        if clips > MANY_CLIPS || self.clipped_samples > MANY_CLIPPED {
            return Verdict {
                level: VerdictLevel::Fix,
                text: format!(
                    "Fix before upload: {} clipping moments ({} clipped samples) will sound distorted. Lower the master gain and record again, or use a limiter set to -1 dBTP.",
                    clips, self.clipped_samples
                ),
            };
        }

        // Each note comes with its advice.
        let mut notes: Vec<(String, &str)> = Vec::new();
        if clips > 0 {
            notes.push((
                format!(
                    "{} short clipping moment{} ({})",
                    count_word(clips),
                    if clips == 1 { "" } else { "s" },
                    clip_times.join(", ")
                ),
                "lower the master gain a little in the next recording",
            ));
        } else if self.true_peak_db.is_some_and(|tp| tp > 0.0) {
            notes.push((
                "the true peak is above 0 dBTP, so it may distort after MP3 encoding".into(),
                "a limiter at -1 dBTP before upload avoids that",
            ));
        }
        if lufs < self.config.quiet_lufs {
            notes.push((
                format!("it is quiet at {lufs:.1} LUFS and will sound softer than other mixes"),
                "raise the recording level or normalize to about -9 LUFS",
            ));
        } else if lufs > self.config.loud_lufs {
            notes.push((
                format!("it is very loud at {lufs:.1} LUFS, so the drops may sound squashed"),
                "leave more headroom next time",
            ));
        }
        let jumps: Vec<String> = self
            .events
            .iter()
            .filter(|e| !e.is_clipping())
            .map(|e| fmt_clock(e.at_s, false))
            .collect();
        if !jumps.is_empty() {
            notes.push((
                format!(
                    "{} sudden level change{} ({})",
                    count_word(jumps.len()),
                    if jumps.len() == 1 { "" } else { "s" },
                    jumps.join(", ")
                ),
                "listen to those moments before you upload",
            ));
        }

        let text = match notes.as_slice() {
            [] => format!(
                "Ready to upload. Loudness ({lufs:.1} LUFS) and peaks are fine, and there are no sudden jumps."
            ),
            [(note, advice)] => {
                format!(
                    "Ready to upload with one note: {note}. {}.",
                    capitalize(advice)
                )
            }
            many => {
                let mut t = format!("Ready to upload with {} notes.", count_word(many.len()));
                for (note, advice) in many {
                    t.push_str(&format!(" {}: {advice}.", capitalize(note)));
                }
                t
            }
        };
        let level = if notes.is_empty() {
            VerdictLevel::Ready
        } else {
            VerdictLevel::ReadyWithNotes
        };
        Verdict { level, text }
    }

    /// The report as plain text (for the CLI).
    pub fn text(&self) -> String {
        let mut s = String::new();
        let db = |v: Option<f64>, unit: &str| {
            v.map_or_else(|| "–".to_string(), |v| format!("{v:.1} {unit}"))
        };
        s.push_str(&format!(
            "{}\n{} · {} Hz · {} channel{} · {}\n\n",
            self.path.display(),
            fmt_clock(self.duration_s, false),
            self.sample_rate,
            self.channels,
            if self.channels == 1 { "" } else { "s" },
            if self.float {
                "32-bit float".to_string()
            } else {
                format!("{}-bit", self.bits)
            }
        ));
        s.push_str(&format!(
            "Integrated loudness  {}\n",
            db(self.integrated, "LUFS")
        ));
        s.push_str(&format!("Loudness range       {}\n", db(self.range, "LU")));
        s.push_str(&format!(
            "True peak            {}\n",
            db(self.true_peak_db, "dBTP")
        ));
        s.push_str(&format!("Clipping moments     {}\n\n", self.clip_count()));
        s.push_str(&format!("Verdict: {}\n", self.verdict().text));
        if !self.events.is_empty() {
            s.push_str("\nEvents:\n");
            for e in &self.events {
                s.push_str(&format!(
                    "  {:>8}  {:<26} {}\n",
                    fmt_clock(e.at_s, false),
                    e.description(),
                    e.value()
                ));
            }
        }
        s
    }
}

/// First letter in upper case.
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

pub(crate) fn wav_error(path: &Path, e: hound::Error) -> Error {
    let detail = match e {
        // hound reports a file that ends too early as `Other` ("Failed to read enough bytes").
        hound::Error::IoError(io)
            if matches!(
                io.kind(),
                std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::Other
            ) =>
        {
            "it is not a valid WAV file (it ends too early, so it may be damaged or cut off)"
                .to_string()
        }
        hound::Error::IoError(io) => {
            return Error::Read {
                path: path.to_path_buf(),
                source: io,
            };
        }
        hound::Error::FormatError(m) => format!("it is not a valid WAV file ({m})"),
        hound::Error::Unsupported => "this kind of WAV is not supported".to_string(),
        other => other.to_string(),
    };
    Error::Input(format!(
        "Could not read {}: {detail}. Only WAV files (PCM or 32-bit float) are supported. rekordbox records WAV, so use that file.",
        path.display()
    ))
}

fn ebu_error(e: ebur128::Error) -> Error {
    Error::Input(format!("Loudness measurement failed: {e:?}"))
}

/// Measures a WAV file. `progress` gets the share done (0.0–1.0) after every second of audio.
pub fn analyze(
    path: &Path,
    cfg: &LoudnessConfig,
    progress: &mut dyn FnMut(f32),
) -> Result<LoudnessReport> {
    let has_ext = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("wave"));
    if !has_ext && path.extension().is_some() {
        return Err(Error::Input(format!(
            "{} is not a WAV file. The Loudness Check reads WAV recordings, as rekordbox records them.",
            path.display()
        )));
    }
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
    let total_frames = u64::from(reader.duration());
    let float = spec.sample_format == hound::SampleFormat::Float;
    let mut meter = EbuR128::new(
        u32::from(spec.channels),
        rate,
        Mode::I | Mode::LRA | Mode::S | Mode::TRUE_PEAK | Mode::SAMPLE_PEAK,
    )
    .map_err(ebu_error)?;

    // Full scale for integer samples is the largest positive value; float clips at 1.0.
    let (scale, clip_level) = if float {
        (1.0_f32, 0.99999_f32)
    } else {
        if !(8..=32).contains(&spec.bits_per_sample) {
            return Err(Error::Input(format!(
                "{} uses {} bits per sample, which is not supported.",
                path.display(),
                spec.bits_per_sample
            )));
        }
        let full = (1_i64 << (spec.bits_per_sample - 1)) as f32;
        (1.0 / full, (full - 1.0) / full)
    };

    let block = rate as usize * channels;
    let mut buf: Vec<f32> = Vec::with_capacity(block);
    let mut frame: u64 = 0;
    let mut shortterm = Vec::new();
    let mut clips = ClipTracker::new(rate);

    let mut feed = |buf: &mut Vec<f32>,
                    frame: &mut u64,
                    meter: &mut EbuR128,
                    shortterm: &mut Vec<f64>,
                    clips: &mut ClipTracker|
     -> Result<()> {
        for f in buf.chunks(channels) {
            let peak = f.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
            if peak >= clip_level {
                clips.add(*frame, peak);
            }
            *frame += 1;
        }
        meter.add_frames_f32(buf).map_err(ebu_error)?;
        let st = meter.loudness_shortterm().map_err(ebu_error)?;
        shortterm.push(if st.is_finite() {
            st.max(FLOOR_LUFS)
        } else {
            FLOOR_LUFS
        });
        buf.clear();
        if total_frames > 0 {
            progress((*frame as f64 / total_frames as f64).min(1.0) as f32);
        }
        Ok(())
    };

    if float {
        for s in reader.samples::<f32>() {
            buf.push(s.map_err(|e| wav_error(path, e))?);
            if buf.len() == block {
                feed(&mut buf, &mut frame, &mut meter, &mut shortterm, &mut clips)?;
            }
        }
    } else {
        for s in reader.samples::<i32>() {
            buf.push(s.map_err(|e| wav_error(path, e))? as f32 * scale);
            if buf.len() == block {
                feed(&mut buf, &mut frame, &mut meter, &mut shortterm, &mut clips)?;
            }
        }
    }
    // A last partial second (whole frames only).
    buf.truncate(buf.len() - buf.len() % channels);
    if !buf.is_empty() {
        feed(&mut buf, &mut frame, &mut meter, &mut shortterm, &mut clips)?;
    }

    let finite = |v: f64| v.is_finite().then_some(v);
    let integrated = finite(meter.loudness_global().map_err(ebu_error)?);
    let range = integrated.and(finite(meter.loudness_range().map_err(ebu_error)?));
    let mut tp: f64 = 0.0;
    let mut sp: f64 = 0.0;
    for ch in 0..u32::from(spec.channels) {
        tp = tp.max(meter.true_peak(ch).map_err(ebu_error)?);
        sp = sp.max(meter.sample_peak(ch).map_err(ebu_error)?);
    }
    let to_db = |v: f64| (v > 0.0).then(|| 20.0 * v.log10());

    let clipped_samples = clips.total;
    let mut events = clips.finish();
    events.extend(find_jumps(&shortterm, cfg.jump_lu));
    events.sort_by(|a, b| a.at_s.total_cmp(&b.at_s));

    Ok(LoudnessReport {
        path: path.to_path_buf(),
        duration_s: frame as f64 / f64::from(rate),
        sample_rate: rate,
        channels: spec.channels,
        bits: spec.bits_per_sample,
        float,
        integrated,
        range,
        true_peak_db: to_db(tp),
        sample_peak_db: to_db(sp),
        shortterm,
        events,
        clipped_samples,
        config: cfg.clone(),
    })
}

/// Groups clipped frames into clipping moments.
struct ClipTracker {
    rate: f64,
    events: Vec<LoudnessEvent>,
    /// Last clipped frame of the open event.
    last: Option<u64>,
    total: u64,
}

impl ClipTracker {
    fn new(rate: u32) -> Self {
        Self {
            rate: f64::from(rate),
            events: Vec::new(),
            last: None,
            total: 0,
        }
    }

    fn add(&mut self, frame: u64, peak: f32) {
        self.total += 1;
        let peak_db = 20.0 * f64::from(peak).log10();
        let merge = self
            .last
            .is_some_and(|l| (frame - l) as f64 / self.rate <= CLIP_MERGE_S);
        if merge
            && let Some(LoudnessEvent {
                kind:
                    EventKind::Clipping {
                        samples,
                        peak_db: p,
                    },
                ..
            }) = self.events.last_mut()
        {
            *samples += 1;
            *p = p.max(peak_db);
        } else {
            self.events.push(LoudnessEvent {
                at_s: frame as f64 / self.rate,
                kind: EventKind::Clipping {
                    samples: 1,
                    peak_db,
                },
            });
        }
        self.last = Some(frame);
    }

    fn finish(self) -> Vec<LoudnessEvent> {
        self.events
    }
}

/// Sudden jumps: the short-term loudness of a 3-second window differs from the window just before
/// it by at least `threshold` LU. Quiet parts (gaps between tracks) and the first and last 30
/// seconds (fade-in, fade-out) are ignored. Within one change the largest step is reported, and
/// reports are at least 15 seconds apart.
pub fn find_jumps(shortterm: &[f64], threshold: f64) -> Vec<LoudnessEvent> {
    let w = JUMP_WINDOW_S;
    let mut out = Vec::new();
    let mut i = JUMP_EDGE_S + w;
    let end = shortterm.len().saturating_sub(JUMP_EDGE_S);
    let mut last_event: Option<usize> = None;
    while i < end {
        let (a, b) = (shortterm[i - w], shortterm[i]);
        let change = b - a;
        let quiet = a < JUMP_SILENCE_LUFS || b < JUMP_SILENCE_LUFS;
        let too_close = last_event.is_some_and(|l| i - l < JUMP_GAP_S);
        if !quiet && !too_close && change.abs() >= threshold {
            // Largest step of the same direction in the next seconds.
            let mut best = (i, change);
            for j in i + 1..(i + w).min(end) {
                let c = shortterm[j] - shortterm[j - w];
                if c.signum() == change.signum() && c.abs() > best.1.abs() {
                    best = (j, c);
                }
            }
            // Short-term value i covers seconds i-2..i+1, the window before it ends at i-2.
            let at = best.0.saturating_sub(w - 1) as f64;
            out.push(LoudnessEvent {
                at_s: at,
                kind: EventKind::Jump { change_lu: best.1 },
            });
            last_event = Some(best.0);
            i = best.0 + 1;
            continue;
        }
        i += 1;
    }
    out
}

/// Reduces the per-second curve to at most `max` points (mean energy per bucket), as
/// (time in seconds, LUFS) pairs for a chart.
pub fn curve(shortterm: &[f64], max: usize) -> Vec<(f64, f64)> {
    if shortterm.is_empty() || max == 0 {
        return Vec::new();
    }
    let per = shortterm.len().div_ceil(max).max(1);
    shortterm
        .chunks(per)
        .enumerate()
        .map(|(k, c)| {
            let energy = c.iter().map(|v| 10f64.powf(v / 10.0)).sum::<f64>() / c.len() as f64;
            let t = (k * per) as f64 + c.len() as f64 / 2.0;
            (t, (10.0 * energy.log10()).max(FLOOR_LUFS))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a 16-bit stereo WAV: `secs` seconds of a 1 kHz sine with amplitude from `amp(t)`.
    fn write_wav(path: &Path, rate: u32, secs: f64, amp: impl Fn(f64) -> f64) {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        let n = (secs * f64::from(rate)) as u64;
        for i in 0..n {
            let t = i as f64 / f64::from(rate);
            let v = amp(t) * (2.0 * std::f64::consts::PI * 1000.0 * t).sin();
            let s = (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            w.write_sample(s).unwrap();
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
    }

    #[test]
    fn sine_loudness_and_peak() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sine.wav");
        // A 1 kHz sine at -20 dBFS in both channels measures -20 LUFS (EBU reference).
        let amp = 10f64.powf(-20.0 / 20.0);
        write_wav(&p, 48_000, 20.0, |_| amp);
        let mut calls = 0;
        let r = analyze(&p, &LoudnessConfig::default(), &mut |_| calls += 1).unwrap();
        let i = r.integrated.unwrap();
        assert!((i - -20.0).abs() < 0.3, "{i}");
        assert!(r.range.unwrap() < 1.0);
        let tp = r.true_peak_db.unwrap();
        assert!((tp - -20.0).abs() < 0.5, "{tp}");
        assert_eq!(r.events, vec![]);
        assert_eq!(r.shortterm.len(), 20);
        assert_eq!(calls, 20);
        assert!((r.duration_s - 20.0).abs() < 1e-9);
        assert_eq!(r.verdict().level, VerdictLevel::ReadyWithNotes); // -20 LUFS is quiet
        assert!(r.verdict().text.contains("quiet"), "{}", r.verdict().text);
        assert!(
            r.text().contains("Integrated loudness  -20.0 LUFS"),
            "{}",
            r.text()
        );
    }

    #[test]
    fn clipping_moments_are_grouped() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("clip.wav");
        // Loud sine (about -9 LUFS) with two overdriven stretches.
        write_wav(&p, 44_100, 30.0, |t| {
            if (10.0..10.002).contains(&t) || (21.0..21.0005).contains(&t) {
                1.5
            } else {
                0.45
            }
        });
        let r = analyze(&p, &LoudnessConfig::default(), &mut |_| {}).unwrap();
        assert_eq!(r.clip_count(), 2, "{:?}", r.events);
        let first = &r.events[0];
        assert!((first.at_s - 10.0).abs() < 0.01);
        assert!(first.description().starts_with("Clipping, "));
        assert_eq!(first.value(), "+0.0 dBFS");
        let v = r.verdict();
        assert_eq!(v.level, VerdictLevel::ReadyWithNotes);
        assert!(
            v.text.starts_with(
                "Ready to upload with one note: two short clipping moments (00:10, 00:21)."
            ),
            "{}",
            v.text
        );
        assert!(v.text.contains("Lower the master gain"));
    }

    #[test]
    fn sudden_jump_is_found() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("jump.wav");
        // Level steps up by 10 dB at 40 s, then back down at 80 s.
        write_wav(&p, 22_050, 120.0, |t| {
            if (40.0..80.0).contains(&t) { 0.6 } else { 0.19 }
        });
        let r = analyze(&p, &LoudnessConfig::default(), &mut |_| {}).unwrap();
        let jumps: Vec<&LoudnessEvent> = r.events.iter().filter(|e| !e.is_clipping()).collect();
        assert_eq!(jumps.len(), 2, "{:?}", r.events);
        assert!((jumps[0].at_s - 40.0).abs() <= 1.0, "{:?}", jumps[0]);
        assert!((jumps[1].at_s - 80.0).abs() <= 1.0, "{:?}", jumps[1]);
        assert!(matches!(jumps[0].kind, EventKind::Jump { change_lu } if change_lu > 9.0));
        assert_eq!(jumps[0].description(), "Sudden jump in loudness");
        assert!(matches!(jumps[1].kind, EventKind::Jump { change_lu } if change_lu < -9.0));
        let v = r.verdict().text;
        assert!(v.contains("two sudden level changes (00:40, 01:20)"), "{v}");
    }

    #[test]
    fn silence_and_bad_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("silent.wav");
        write_wav(&p, 8_000, 5.0, |_| 0.0);
        let r = analyze(&p, &LoudnessConfig::default(), &mut |_| {}).unwrap();
        assert_eq!(r.integrated, None);
        assert_eq!(r.true_peak_db, None);
        assert_eq!(r.verdict().level, VerdictLevel::Fix);
        assert!(r.verdict().text.contains("silent"));

        let bad = dir.path().join("bad.wav");
        std::fs::write(&bad, b"RIFF0000WAVEnope").unwrap();
        let e = analyze(&bad, &LoudnessConfig::default(), &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("not a valid WAV"), "{e}");
        let mp3 = dir.path().join("mix.mp3");
        std::fs::write(&mp3, b"ID3").unwrap();
        let e = analyze(&mp3, &LoudnessConfig::default(), &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("not a WAV file"), "{e}");
        let e = analyze(
            &dir.path().join("missing.wav"),
            &LoudnessConfig::default(),
            &mut |_| {},
        )
        .unwrap_err();
        assert!(e.to_string().starts_with("Could not read"), "{e}");
    }

    #[test]
    fn float_wav_over_full_scale() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("float.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 8_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&p, spec).unwrap();
        for i in 0..16_000 {
            let v = if i == 8_000 {
                1.2_f32
            } else {
                0.3 * ((i as f32) * 0.7).sin()
            };
            w.write_sample(v).unwrap();
        }
        w.finalize().unwrap();
        let r = analyze(&p, &LoudnessConfig::default(), &mut |_| {}).unwrap();
        assert!(r.float);
        assert_eq!(r.clip_count(), 1);
        assert_eq!(r.events[0].value(), "+1.6 dBFS");
        assert_eq!(r.events[0].description(), "Clipping, 1 sample");
    }

    #[test]
    fn jump_detection_rules() {
        // Silence → music is no jump; a short spike only counts once.
        let mut s = vec![-70.0; 40];
        s.extend(vec![-10.0; 60]);
        assert!(find_jumps(&s, 6.0).is_empty());
        let mut s = vec![-12.0; 50];
        s.extend(vec![-4.0; 3]);
        s.extend(vec![-12.0; 50]);
        let j = find_jumps(&s, 6.0);
        assert_eq!(j.len(), 1, "{j:?}");
        assert_eq!(j[0].value(), "+8.0 LU");
        assert_eq!(j[0].at_s, 48.0);
        // Steps in the first or last 30 seconds (fades) are ignored.
        let mut s = vec![-30.0; 10];
        s.extend(vec![-10.0; 80]);
        s.extend(vec![-25.0; 20]);
        assert!(find_jumps(&s, 6.0).is_empty());
    }

    #[test]
    fn curve_reduction() {
        let s: Vec<f64> = (0..100)
            .map(|i| if i < 50 { -10.0 } else { -20.0 })
            .collect();
        let c = curve(&s, 10);
        assert_eq!(c.len(), 10);
        assert!((c[0].1 - -10.0).abs() < 1e-9);
        assert!((c[9].1 - -20.0).abs() < 1e-9);
        assert!((c[0].0 - 5.0).abs() < 1e-9);
        assert!(curve(&[], 10).is_empty());
        assert_eq!(curve(&s, 500).len(), 100);
    }

    #[test]
    fn verdict_texts() {
        assert_eq!(capitalize("two notes"), "Two notes");
        assert_eq!(capitalize(""), "");
        assert_eq!(signed(-0.04), "+0.0");
        assert_eq!(signed(0.06), "+0.1");
        assert_eq!(signed(-6.44), "-6.4");
    }
}
