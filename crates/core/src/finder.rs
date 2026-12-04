//! Track Finder: ranked next tracks for a current track.
//!
//! The match score (0–100) adds four parts:
//!
//! | Part | Points | How |
//! | --- | --- | --- |
//! | Key | 45 | Same key 100 %, key ±1 90 %, A/B swap 80 %, unknown key 40 %, clash 0 % |
//! | Tempo | 35 | 100 % at equal tempo, 50 % at the tolerance, 0 % at twice the tolerance; half-time and double-time hits get 85 % of that |
//! | Genre | 10 | Same genre 100 %, unknown 50 %, other 0 % |
//! | Plays | 10 | Play count relative to the most played track (logarithmic) |
//!
//! A note on the transition adds `(rating - 3) * 3` points, so pairs that worked before rise
//! and pairs that did not sink. Tracks further away than twice the tolerance are left out, and
//! of several versions of one song only the best match is listed.

use std::collections::HashMap;

use serde::Serialize;

use crate::camelot::{Transition, transition};
use crate::model::{Library, Track};
use crate::tempo::{TempoMatch, fmt_bpm, fmt_delta, tempo_match};
use crate::text::{normalize_artist, normalize_title, simplify};

/// Settings for one search.
#[derive(Debug, Clone, PartialEq)]
pub struct FinderOptions {
    /// BPM tolerance in percent.
    pub tolerance_pct: f64,
    pub half_double: bool,
    pub same_genre: bool,
    pub limit: usize,
}

impl Default for FinderOptions {
    fn default() -> Self {
        Self {
            tolerance_pct: 4.0,
            half_double: true,
            same_genre: false,
            limit: 25,
        }
    }
}

/// One suggested next track.
#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    pub track_id: String,
    /// 0–100.
    pub score: u8,
    /// `None` if one of the keys is unknown.
    pub transition: Option<Transition>,
    pub tempo: TempoMatch,
    /// Outside the tolerance (but within twice of it).
    pub big_jump: bool,
    /// One sentence, for example "Key +1, -1 BPM".
    pub reason: String,
}

const W_KEY: f64 = 45.0;
const W_TEMPO: f64 = 35.0;
const W_GENRE: f64 = 10.0;
const W_PLAYS: f64 = 10.0;

/// Ranks the tracks of `lib` as next tracks after `current`. `note_ratings` maps a TrackID to the
/// rating of the note "current → that track".
pub fn suggest(
    lib: &Library,
    current: &Track,
    opts: &FinderOptions,
    note_ratings: &HashMap<String, u8>,
) -> Vec<Suggestion> {
    let Some(bpm) = current.bpm_valid() else {
        return Vec::new();
    };
    let tolerance = opts.tolerance_pct.max(0.1);
    let max_plays = lib.tracks.iter().map(|t| t.play_count).max().unwrap_or(0);
    let genre = current
        .genre
        .as_deref()
        .map(simplify)
        .filter(|g| !g.is_empty());
    let same_song = (
        normalize_title(&current.title),
        current
            .artist
            .as_deref()
            .map(normalize_artist)
            .unwrap_or_default(),
    );

    let mut out: Vec<Suggestion> = lib
        .tracks
        .iter()
        .filter(|t| t.id != current.id)
        .filter_map(|t| {
            let cand_bpm = t.bpm_valid()?;
            let tempo = tempo_match(bpm, cand_bpm, opts.half_double);
            let rel = tempo.diff_pct.abs() / tolerance;
            if rel > 2.0 {
                return None;
            }
            let cand_genre = t.genre.as_deref().map(simplify).filter(|g| !g.is_empty());
            let genre_fit = match (&genre, &cand_genre) {
                (Some(a), Some(b)) if a == b => 1.0,
                (Some(_), Some(_)) => 0.0,
                _ => 0.5,
            };
            if opts.same_genre && genre_fit < 1.0 {
                return None;
            }
            // The same song in another version is not a useful next track.
            let song = (
                normalize_title(&t.title),
                t.artist
                    .as_deref()
                    .map(normalize_artist)
                    .unwrap_or_default(),
            );
            if !song.0.is_empty() && song == same_song {
                return None;
            }

            let trans = transition(current.key, t.key);
            let key_fit = trans.map_or(0.4, Transition::fit);
            let mut tempo_fit = if rel <= 1.0 {
                1.0 - 0.5 * rel * rel
            } else {
                0.5 * (2.0 - rel)
            };
            if tempo.is_half_or_double() {
                tempo_fit *= 0.85;
            }
            let plays_fit = if max_plays == 0 {
                0.5
            } else {
                f64::from(t.play_count).ln_1p() / f64::from(max_plays).ln_1p()
            };
            let note_bonus = note_ratings
                .get(&t.id)
                .map_or(0.0, |r| (f64::from(*r) - 3.0) * 3.0);
            let score = W_KEY * key_fit
                + W_TEMPO * tempo_fit
                + W_GENRE * genre_fit
                + W_PLAYS * plays_fit
                + note_bonus;
            let big_jump = rel > 1.0;
            Some(Suggestion {
                track_id: t.id.clone(),
                score: score.round().clamp(0.0, 100.0) as u8,
                transition: trans,
                tempo,
                big_jump,
                reason: reason(current, t, trans, &tempo, big_jump),
            })
        })
        .collect();

    out.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then(a.tempo.diff.abs().total_cmp(&b.tempo.diff.abs()))
            .then(a.track_id.cmp(&b.track_id))
    });
    // Several versions of one song (for example "Extended Mix") show up once, best first.
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| {
        lib.track(&s.track_id).is_none_or(|t| {
            let title = normalize_title(&t.title);
            title.is_empty()
                || seen.insert((
                    title,
                    t.artist
                        .as_deref()
                        .map(normalize_artist)
                        .unwrap_or_default(),
                ))
        })
    });
    out.truncate(opts.limit);
    out
}

/// One sentence explaining the match, in the style of the mock-up.
fn reason(
    current: &Track,
    next: &Track,
    trans: Option<Transition>,
    tempo: &TempoMatch,
    big_jump: bool,
) -> String {
    let key_part = match (current.key, next.key) {
        (Some(a), Some(b)) => match a.transition_to(b) {
            Transition::Clash => format!("Key clash ({a} to {b})"),
            t => t.phrase().to_string(),
        },
        (None, _) => "Current track has no key".to_string(),
        (_, None) => "No key in the XML".to_string(),
    };
    if tempo.is_half_or_double() {
        let kind = if tempo.factor > 1.0 {
            "Half-time"
        } else {
            "Double-time"
        };
        let raw = next.bpm.unwrap_or(0.0);
        let mut s = format!(
            "{kind}: {} BPM equals {}",
            fmt_bpm(raw),
            fmt_bpm(tempo.effective)
        );
        if trans != Some(Transition::SameKey) {
            s.push_str(", ");
            s.push_str(&lower_first(&key_part));
        }
        return s;
    }
    let delta = fmt_delta(tempo.diff);
    if big_jump {
        format!("{key_part}, but {delta}, big jump")
    } else {
        format!("{key_part}, {delta}")
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camelot::Key;

    fn t(id: &str, title: &str, bpm: f64, key: &str, genre: &str, plays: u32) -> Track {
        Track {
            id: id.into(),
            title: title.into(),
            artist: Some(format!("Artist {id}")),
            bpm: Some(bpm),
            key: Key::parse(key),
            genre: (!genre.is_empty()).then(|| genre.to_string()),
            play_count: plays,
            ..Default::default()
        }
    }

    fn lib() -> Library {
        Library::new(
            vec![
                t("1", "Nachtschicht", 136.0, "8A", "Techno", 10),
                t("2", "Betonraum", 138.0, "8A", "Techno", 10),
                t("3", "Stahlwerk", 135.0, "9A", "Techno", 5),
                t("4", "Rotorblatt", 140.0, "8B", "Techno", 3),
                t("5", "Schichtwechsel", 68.0, "8A", "Techno", 1),
                t("6", "Nullpunkt", 134.0, "7A", "Techno", 2),
                t("7", "Flutlicht", 142.0, "9A", "Bounce", 0),
                t("8", "Fremd", 136.0, "3B", "Techno", 0),
                t("9", "Weit weg", 160.0, "8A", "Techno", 0),
                t("10", "Ohne BPM", 0.0, "8A", "Techno", 0),
                t("11", "Ohne Key", 136.0, "", "", 0),
            ],
            vec![],
            None,
            vec![],
        )
    }

    fn run(opts: &FinderOptions) -> Vec<Suggestion> {
        let l = lib();
        let cur = l.track("1").unwrap().clone();
        suggest(&l, &cur, opts, &HashMap::new())
    }

    #[test]
    fn ranking_and_reasons() {
        let r = run(&FinderOptions::default());
        let ids: Vec<&str> = r.iter().map(|s| s.track_id.as_str()).collect();
        assert_eq!(ids[0], "2", "{ids:?}");
        assert!(!ids.contains(&"1"));
        assert!(!ids.contains(&"9"), "160 BPM is far outside");
        assert!(!ids.contains(&"10"), "BPM 0 cannot be matched");
        let by = |id: &str| r.iter().find(|s| s.track_id == id).unwrap();
        assert_eq!(by("2").reason, "Same key, +2 BPM");
        assert_eq!(by("3").reason, "Key +1, -1 BPM");
        assert_eq!(by("4").reason, "Major and minor swap, +4 BPM");
        assert_eq!(by("5").reason, "Half-time: 68 BPM equals 136");
        assert_eq!(by("6").reason, "Key -1, -2 BPM");
        assert_eq!(by("7").reason, "Key +1, but +6 BPM, big jump");
        assert_eq!(by("8").reason, "Key clash (8A to 3B), same tempo");
        assert_eq!(by("11").reason, "No key in the XML, same tempo");
        assert!(by("7").big_jump);
        assert!(by("8").score < by("3").score);
        // Sorted by score.
        assert!(r.windows(2).all(|w| w[0].score >= w[1].score));
        assert!(r.iter().all(|s| s.score <= 100));
    }

    #[test]
    fn options() {
        let r = run(&FinderOptions {
            half_double: false,
            ..Default::default()
        });
        assert!(!r.iter().any(|s| s.track_id == "5"));
        let r = run(&FinderOptions {
            same_genre: true,
            ..Default::default()
        });
        assert!(!r.iter().any(|s| s.track_id == "7" || s.track_id == "11"));
        let r = run(&FinderOptions {
            tolerance_pct: 1.0,
            ..Default::default()
        });
        assert!(r.iter().all(|s| s.tempo.diff_pct.abs() <= 2.0));
        let r = run(&FinderOptions {
            limit: 2,
            ..Default::default()
        });
        assert_eq!(r.len(), 2);
    }

    #[test]
    fn notes_move_results() {
        let l = lib();
        let cur = l.track("1").unwrap().clone();
        let base = suggest(&l, &cur, &FinderOptions::default(), &HashMap::new());
        let score = |r: &[Suggestion], id: &str| r.iter().find(|s| s.track_id == id).unwrap().score;
        let mut notes = HashMap::new();
        notes.insert("6".to_string(), 5u8);
        notes.insert("3".to_string(), 1u8);
        let with = suggest(&l, &cur, &FinderOptions::default(), &notes);
        assert_eq!(score(&with, "6"), score(&base, "6") + 6);
        assert_eq!(score(&with, "3"), score(&base, "3") - 6);
    }

    #[test]
    fn current_without_bpm_gives_nothing() {
        let l = lib();
        let cur = l.track("10").unwrap().clone();
        assert!(suggest(&l, &cur, &FinderOptions::default(), &HashMap::new()).is_empty());
    }

    #[test]
    fn other_versions_are_skipped() {
        let mut tracks = vec![
            t("1", "Song", 136.0, "8A", "", 0),
            t("2", "Song (Original Mix)", 136.0, "8A", "", 0),
        ];
        tracks[1].artist = tracks[0].artist.clone();
        let l = Library::new(tracks, vec![], None, vec![]);
        let cur = l.track("1").unwrap().clone();
        assert!(suggest(&l, &cur, &FinderOptions::default(), &HashMap::new()).is_empty());
    }
}
