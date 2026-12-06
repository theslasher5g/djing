//! Calculators: bars to time, loop length and the BPM converter (pitch, half-time, double-time).
//!
//! All results assume 4/4 time (4 beats per bar), as in techno and bounce.

use crate::clock::fmt_length;
use crate::tempo::fmt_bpm;
use crate::{Error, Result};

/// Beats per bar.
pub const BEATS_PER_BAR: f64 = 4.0;
/// Allowed tempo range for inputs.
pub const MIN_BPM: f64 = 20.0;
pub const MAX_BPM: f64 = 400.0;
/// Pitch fader range: rekordbox "WIDE" is ±100 %.
pub const MAX_PITCH: f64 = 100.0;
/// Largest bar or beat count.
pub const MAX_COUNT: f64 = 10_000.0;

/// Reads a number as typed: `136`, `136.5`, `136,5`, `+4`, `-2.5` or a fraction like `1/4`.
/// `name` is used in the error message.
pub fn parse_number(text: &str, name: &str) -> Result<f64> {
    let t = text.trim();
    if t.is_empty() {
        return Err(Error::Input(format!("Enter a value for {name}.")));
    }
    let bad = || Error::Input(format!("{name} must be a number, for example 32 or 1/4."));
    let plain = |s: &str| -> Result<f64> {
        let s = s.trim().replace(',', ".");
        let s = s.strip_prefix('+').unwrap_or(&s);
        s.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(bad)
    };
    match t.split_once('/') {
        Some((a, b)) => {
            let (a, b) = (plain(a)?, plain(b)?);
            if b == 0.0 {
                return Err(bad());
            }
            Ok(a / b)
        }
        None => plain(t),
    }
}

fn check_bpm(bpm: f64, name: &str) -> Result<f64> {
    if (MIN_BPM..=MAX_BPM).contains(&bpm) {
        Ok(bpm)
    } else {
        Err(Error::Input(format!(
            "{name} must be between {MIN_BPM:.0} and {MAX_BPM:.0}."
        )))
    }
}

fn check_count(n: f64, name: &str) -> Result<f64> {
    if n > 0.0 && n <= MAX_COUNT {
        Ok(n)
    } else {
        Err(Error::Input(format!(
            "{name} must be more than 0 and at most {MAX_COUNT:.0}."
        )))
    }
}

/// Seconds per beat at `bpm`.
pub fn beat_seconds(bpm: f64) -> f64 {
    60.0 / bpm
}

/// Result of "bars to time".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarsTime {
    pub seconds: f64,
    pub bar_seconds: f64,
}

impl BarsTime {
    /// Big number: "0:57".
    pub fn duration_text(&self) -> String {
        fmt_length(self.seconds)
    }
    /// "1.79 s".
    pub fn bar_text(&self) -> String {
        fmt_seconds(self.bar_seconds)
    }
}

/// How long `bars` bars of 4/4 last at `bpm`.
pub fn bars_to_time(bpm: f64, bars: f64) -> BarsTime {
    let bar_seconds = beat_seconds(bpm) * BEATS_PER_BAR;
    BarsTime {
        seconds: bar_seconds * bars,
        bar_seconds,
    }
}

/// Parses and checks the fields, then computes [`bars_to_time`].
pub fn bars_to_time_from(bpm: &str, bars: &str) -> Result<BarsTime> {
    let bpm = check_bpm(parse_number(bpm, "BPM")?, "BPM")?;
    let bars = check_count(parse_number(bars, "Bars")?, "Bars")?;
    Ok(bars_to_time(bpm, bars))
}

/// Result of "loop length".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopLength {
    pub seconds: f64,
    pub bars: f64,
}

impl LoopLength {
    /// "6.86 s", from one minute on "1:08".
    pub fn duration_text(&self) -> String {
        fmt_seconds(self.seconds)
    }
    /// "4 bars", "1 bar", "1/4 bar", "2.5 bars".
    pub fn bars_text(&self) -> String {
        fmt_bars(self.bars)
    }
}

/// How long a loop of `beats` beats lasts at `bpm`.
pub fn loop_length(bpm: f64, beats: f64) -> LoopLength {
    LoopLength {
        seconds: beat_seconds(bpm) * beats,
        bars: beats / BEATS_PER_BAR,
    }
}

/// Parses and checks the fields, then computes [`loop_length`].
pub fn loop_length_from(bpm: &str, beats: &str) -> Result<LoopLength> {
    let bpm = check_bpm(parse_number(bpm, "BPM")?, "BPM")?;
    let beats = check_count(parse_number(beats, "Beats")?, "Beats")?;
    Ok(loop_length(bpm, beats))
}

/// Result of the BPM converter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Converted {
    /// Tempo with the pitch fader applied.
    pub pitched: f64,
    /// Half and double of the track's own tempo (as in the mock-up).
    pub half: f64,
    pub double: f64,
}

/// Applies `pitch_pct` (for example +4) to `bpm` and gives half- and double-time of the track.
pub fn convert(bpm: f64, pitch_pct: f64) -> Converted {
    Converted {
        pitched: bpm * (1.0 + pitch_pct / 100.0),
        half: bpm / 2.0,
        double: bpm * 2.0,
    }
}

/// Pitch in percent that brings `from` to `to` (for example 136 → 140 is +2.94 %).
pub fn pitch_for(from: f64, to: f64) -> f64 {
    (to / from - 1.0) * 100.0
}

/// Parses and checks the fields, then computes [`convert`].
pub fn convert_from(bpm: &str, pitch: &str) -> Result<Converted> {
    let bpm = check_bpm(parse_number(bpm, "Track BPM")?, "Track BPM")?;
    let pitch = if pitch.trim().is_empty() {
        0.0
    } else {
        parse_number(pitch, "Pitch")?
    };
    if pitch.abs() >= MAX_PITCH {
        return Err(Error::Input(format!(
            "Pitch must be more than -{m} % and less than +{m} %.",
            m = MAX_PITCH as u32
        )));
    }
    Ok(convert(bpm, pitch))
}

/// BPM text for results: [`fmt_bpm`] ("141.4", "68").
pub fn bpm_text(bpm: f64) -> String {
    fmt_bpm(bpm)
}

/// Seconds below one minute with two decimals ("1.79 s", "6.86 s"), otherwise "1:08".
pub fn fmt_seconds(s: f64) -> String {
    if s < 59.995 {
        format!("{s:.2} s")
    } else {
        fmt_length(s)
    }
}

/// Bar counts: "1 bar", "4 bars", "2.5 bars", "1/2 bar", "1/4 bar", "1/8 bar".
pub fn fmt_bars(bars: f64) -> String {
    for (v, t) in [
        (0.5, "1/2"),
        (0.25, "1/4"),
        (0.125, "1/8"),
        (0.0625, "1/16"),
    ] {
        if (bars - v).abs() < 1e-9 {
            return format!("{t} bar");
        }
    }
    let n = if (bars - bars.round()).abs() < 1e-9 {
        format!("{:.0}", bars.round())
    } else {
        let s = format!("{bars:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if n == "1" {
        "1 bar".into()
    } else {
        format!("{n} bars")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_up_values() {
        let b = bars_to_time_from("134", "32").unwrap();
        assert_eq!(b.duration_text(), "0:57");
        assert_eq!(b.bar_text(), "1.79 s");

        let l = loop_length_from("140", "16").unwrap();
        assert_eq!(l.duration_text(), "6.86 s");
        assert_eq!(l.bars_text(), "4 bars");

        let c = convert_from("136", "+4").unwrap();
        assert_eq!(bpm_text(c.pitched), "141.4");
        assert_eq!(bpm_text(c.half), "68");
        assert_eq!(bpm_text(c.double), "272");
    }

    #[test]
    fn formulas() {
        // 120 BPM: one beat is half a second, one bar two seconds.
        let b = bars_to_time(120.0, 16.0);
        assert!((b.bar_seconds - 2.0).abs() < 1e-12);
        assert!((b.seconds - 32.0).abs() < 1e-12);
        assert_eq!(bars_to_time(140.0, 64.0).duration_text(), "1:50");
        assert_eq!(bars_to_time(130.0, 1024.0).duration_text(), "31:30");
        let l = loop_length(150.0, 0.25);
        assert!((l.seconds - 0.1).abs() < 1e-12);
        assert_eq!(l.bars_text(), "1/16 bar");
        assert_eq!(loop_length(140.0, 4.0).bars_text(), "1 bar");
        assert_eq!(loop_length(140.0, 2.0).bars_text(), "1/2 bar");
        assert_eq!(loop_length(140.0, 10.0).bars_text(), "2.5 bars");
        assert_eq!(loop_length(60.0, 64.0).duration_text(), "1:04");
        let c = convert(140.0, -6.0);
        assert!((c.pitched - 131.6).abs() < 1e-9);
        assert!((pitch_for(136.0, 140.0) - 2.941_176).abs() < 1e-5);
        assert!((pitch_for(140.0, 140.0)).abs() < 1e-12);
    }

    #[test]
    fn parsing() {
        assert_eq!(parse_number(" 136,5 ", "BPM").unwrap(), 136.5);
        assert_eq!(parse_number("+4", "Pitch").unwrap(), 4.0);
        assert_eq!(parse_number("-2.5", "Pitch").unwrap(), -2.5);
        assert_eq!(parse_number("1/4", "Beats").unwrap(), 0.25);
        assert!(parse_number("1/0", "Beats").is_err());
        assert!(parse_number("abc", "BPM").is_err());
        assert!(parse_number("inf", "BPM").is_err());
        let e = parse_number("", "BPM").unwrap_err().to_string();
        assert!(e.contains("Enter a value for BPM"), "{e}");
    }

    #[test]
    fn input_errors_are_clear() {
        let e = bars_to_time_from("5", "32").unwrap_err().to_string();
        assert!(e.contains("between 20 and 400"), "{e}");
        let e = bars_to_time_from("134", "0").unwrap_err().to_string();
        assert!(e.contains("Bars must be more than 0"), "{e}");
        let e = loop_length_from("140", "-4").unwrap_err().to_string();
        assert!(e.contains("Beats"), "{e}");
        let e = convert_from("136", "100").unwrap_err().to_string();
        assert!(e.contains("Pitch must be more than -100 %"), "{e}");
        // An empty pitch means no pitch.
        assert_eq!(convert_from("136", "").unwrap().pitched, 136.0);
        let e = convert_from("", "4").unwrap_err().to_string();
        assert!(e.contains("Track BPM"), "{e}");
    }
}
