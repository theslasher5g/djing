//! Tracklist: a playlist order and the track lengths become timestamped lines such as
//! `05:48 Artist - Title`.
//!
//! Each track starts when the previous one starts plus its length, minus the mix time of the
//! transition. The mix time is a number of bars (4 beats each) at the outgoing track's BPM, so
//! 32 bars at 134 BPM take about 57 seconds.

use serde::Serialize;

use crate::Track;
use crate::clock::{fmt_clock, fmt_length};
use crate::error::{Error, Result};
use crate::tempo::fmt_bpm;

/// Default line format.
pub const DEFAULT_FORMAT: &str = "00:00 Artist - Title";
/// Highest mix length the tool accepts, in bars.
pub const MAX_BARS: u32 = 256;

/// One piece of a line format.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    Text(String),
    /// `00:00` (hours only when needed) or `00:00:00` (always hours).
    Time {
        hours: bool,
    },
    Artist,
    Title,
}

/// A parsed line format. `00:00` (or `00:00:00`) stands for the timestamp, `Artist` and `Title`
/// for the track. Everything else is copied as it is, so `[00:00] Title by Artist` works too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    parts: Vec<Part>,
}

impl Template {
    pub fn parse(format: &str) -> Result<Self> {
        const TOKENS: [(&str, Part); 4] = [
            ("00:00:00", Part::Time { hours: true }),
            ("00:00", Part::Time { hours: false }),
            ("Artist", Part::Artist),
            ("Title", Part::Title),
        ];
        let mut parts = Vec::new();
        let mut text = String::new();
        let mut rest = format;
        'outer: while !rest.is_empty() {
            for (token, part) in &TOKENS {
                if let Some(r) = rest.strip_prefix(token) {
                    if !text.is_empty() {
                        parts.push(Part::Text(std::mem::take(&mut text)));
                    }
                    parts.push(part.clone());
                    rest = r;
                    continue 'outer;
                }
            }
            let mut chars = rest.chars();
            if let Some(c) = chars.next() {
                text.push(c);
            }
            rest = chars.as_str();
        }
        if !text.is_empty() {
            parts.push(Part::Text(text));
        }
        if !parts.iter().any(|p| matches!(p, Part::Time { .. })) {
            return Err(Error::Input(
                "The format needs a timestamp. Write 00:00 where it should go, for example \"00:00 Artist - Title\".".into(),
            ));
        }
        if !parts
            .iter()
            .any(|p| matches!(p, Part::Artist | Part::Title))
        {
            return Err(Error::Input(
                "The format needs Artist or Title, for example \"00:00 Artist - Title\".".into(),
            ));
        }
        Ok(Self { parts })
    }

    fn render(&self, start_s: f64, artist: &str, title: &str) -> String {
        let mut s = String::new();
        for p in &self.parts {
            match p {
                Part::Text(t) => s.push_str(t),
                Part::Time { hours } => s.push_str(&fmt_clock(start_s, *hours)),
                Part::Artist => s.push_str(artist),
                Part::Title => s.push_str(title),
            }
        }
        s
    }
}

/// Seconds that `bars` bars last at `bpm` (4 beats per bar).
pub fn transition_seconds(bars: u32, bpm: f64) -> f64 {
    if bpm > 0.0 {
        f64::from(bars) * 4.0 * 60.0 / bpm
    } else {
        0.0
    }
}

/// "At 134 BPM, 32 bars last about 57 seconds. The tool uses each track's own BPM."
pub fn hint(bars: u32, bpm: Option<f64>) -> String {
    match bpm {
        Some(b) if b > 0.0 && bars > 0 => {
            let secs = transition_seconds(bars, b).round();
            let time = if secs >= 90.0 {
                format!("{} minutes", fmt_length(secs))
            } else {
                format!("{secs} seconds")
            };
            format!(
                "At {} BPM, {bars} bars last about {time}. The tool uses each track's own BPM.",
                fmt_bpm(b)
            )
        }
        _ if bars == 0 => {
            "With 0 bars, each track starts right when the one before it ends.".into()
        }
        _ => "The mix time is computed from each track's own BPM.".into(),
    }
}

/// One line of the tracklist.
#[derive(Debug, Clone, Serialize)]
pub struct TracklistLine {
    pub track_id: String,
    pub start_s: f64,
    /// Mix time into the next track (0 for the last one).
    pub overlap_s: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Tracklist {
    pub lines: Vec<TracklistLine>,
    /// End of the last track.
    pub total_s: f64,
    /// Missing lengths or BPM values that make timestamps less exact.
    pub warnings: Vec<String>,
}

impl Tracklist {
    /// All lines, one per row, with a final newline.
    pub fn text(&self) -> String {
        let mut s = String::new();
        for l in &self.lines {
            s.push_str(&l.text);
            s.push('\n');
        }
        s
    }

    /// "10 tracks · 58:20".
    pub fn headline(&self) -> String {
        let n = self.lines.len();
        format!(
            "{n} track{} · {}",
            if n == 1 { "" } else { "s" },
            fmt_length(self.total_s)
        )
    }
}

/// Builds the tracklist for `tracks` in this order.
pub fn build(tracks: &[&Track], bars: u32, template: &Template) -> Tracklist {
    let mut lines = Vec::with_capacity(tracks.len());
    let mut warnings = Vec::new();
    let mut start = 0.0;
    for (i, t) in tracks.iter().enumerate() {
        let pos = i + 1;
        let dur = match t.duration_s.filter(|d| *d > 0.0) {
            Some(d) => d,
            None => {
                warnings.push(format!(
                    "Track {pos} ({}) has no length in the export, so the timestamps after it are too early.",
                    t.display_name()
                ));
                0.0
            }
        };
        let overlap = match tracks.get(i + 1) {
            None => 0.0,
            Some(next) => {
                let bpm = t.bpm_valid().or_else(|| next.bpm_valid());
                if bpm.is_none() && bars > 0 {
                    warnings.push(format!(
                        "Tracks {pos} and {} have no BPM, so no mix time is taken off between them.",
                        pos + 1
                    ));
                }
                // Never more than half of either track.
                let next_dur = next.duration_s.filter(|d| *d > 0.0).unwrap_or(dur);
                bpm.map_or(0.0, |b| transition_seconds(bars, b))
                    .min(dur / 2.0)
                    .min(next_dur / 2.0)
            }
        };
        lines.push(TracklistLine {
            track_id: t.id.clone(),
            start_s: start,
            overlap_s: overlap,
            text: template.render(start, t.artist_or_unknown(), t.title_or_unknown()),
        });
        if i + 1 == tracks.len() {
            start += dur;
        } else {
            start += dur - overlap;
        }
    }
    Tracklist {
        lines,
        total_s: start,
        warnings,
    }
}

/// Reads a bar count from a text field.
pub fn parse_bars(text: &str) -> Result<u32> {
    let bars: u32 = text.trim().parse().map_err(|_| {
        Error::Input("Mix length must be a whole number of bars, for example 32.".into())
    })?;
    if bars > MAX_BARS {
        return Err(Error::Input(format!(
            "Mix length must be {MAX_BARS} bars or less."
        )));
    }
    Ok(bars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, title: &str, bpm: Option<f64>, dur: Option<f64>) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artist: Some("Demo".into()),
            bpm,
            duration_s: dur,
            ..Default::default()
        }
    }

    #[test]
    fn timestamps_subtract_the_mix_time() {
        let a = t("1", "Nullpunkt", Some(120.0), Some(360.0));
        let b = t("2", "Betonraum", Some(128.0), Some(400.0));
        let c = t("3", "Nachtschicht", Some(140.0), Some(300.0));
        let tpl = Template::parse(DEFAULT_FORMAT).unwrap();
        let tl = build(&[&a, &b, &c], 32, &tpl);
        // 32 bars at 120 BPM = 64 s; at 128 BPM = 60 s.
        assert_eq!(tl.lines[0].text, "00:00 Demo - Nullpunkt");
        assert_eq!(tl.lines[1].text, "04:56 Demo - Betonraum");
        assert_eq!(tl.lines[2].text, "10:36 Demo - Nachtschicht");
        assert!((tl.lines[0].overlap_s - 64.0).abs() < 1e-9);
        assert!((tl.total_s - (636.0 + 300.0)).abs() < 1e-9);
        assert_eq!(tl.headline(), "3 tracks · 15:36");
        assert!(tl.warnings.is_empty());
        assert_eq!(tl.text().lines().count(), 3);

        // 0 bars: back to back.
        let tl = build(&[&a, &b], 0, &tpl);
        assert_eq!(tl.lines[1].text, "06:00 Demo - Betonraum");
    }

    #[test]
    fn missing_values_give_warnings() {
        let a = t("1", "A", None, Some(300.0));
        let b = t("2", "B", None, None);
        let c = t("3", "C", Some(130.0), Some(20.0));
        let tpl = Template::parse(DEFAULT_FORMAT).unwrap();
        let tl = build(&[&a, &b, &c], 32, &tpl);
        assert_eq!(tl.warnings.len(), 2, "{:?}", tl.warnings);
        assert!(tl.warnings[0].contains("no BPM"));
        assert!(tl.warnings[1].contains("Track 2"));
        assert_eq!(tl.lines[1].start_s, 300.0);
        // Track 2 has no length: the overlap is capped at zero, track 3 starts with it.
        assert_eq!(tl.lines[2].start_s, 300.0);
        assert!(build(&[], 32, &tpl).lines.is_empty());
    }

    #[test]
    fn overlap_never_exceeds_half_a_track() {
        let a = t("1", "A", Some(60.0), Some(100.0));
        let b = t("2", "B", Some(60.0), Some(300.0));
        let tpl = Template::parse(DEFAULT_FORMAT).unwrap();
        let tl = build(&[&a, &b], 64, &tpl);
        assert_eq!(tl.lines[0].overlap_s, 50.0);
    }

    #[test]
    fn templates() {
        let tpl = Template::parse("[00:00:00] Title by Artist").unwrap();
        assert_eq!(tpl.render(65.0, "X", "Y"), "[0:01:05] Y by X");
        let tpl = Template::parse("00:00 - Title").unwrap();
        assert_eq!(tpl.render(3723.0, "X", "Y"), "1:02:03 - Y");
        // The tokens inside a track name are not touched.
        let tpl = Template::parse(DEFAULT_FORMAT).unwrap();
        assert_eq!(
            tpl.render(0.0, "Artist", "Title 00:00"),
            "00:00 Artist - Title 00:00"
        );
        assert!(Template::parse("Artist - Title").is_err());
        assert!(Template::parse("00:00 –").is_err());
        assert!(Template::parse("").is_err());
    }

    #[test]
    fn hints_and_bars() {
        assert_eq!(
            hint(32, Some(134.0)),
            "At 134 BPM, 32 bars last about 57 seconds. The tool uses each track's own BPM."
        );
        assert!(hint(128, Some(128.0)).contains("4:00 minutes"));
        assert!(hint(0, Some(128.0)).starts_with("With 0 bars"));
        assert_eq!(parse_bars(" 16 ").unwrap(), 16);
        assert!(parse_bars("-1").is_err());
        assert!(parse_bars("1000").is_err());
        assert!(parse_bars("abc").is_err());
    }
}
