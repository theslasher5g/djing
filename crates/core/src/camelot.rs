//! Musical keys in the Camelot system.
//!
//! Depending on its settings, rekordbox writes keys in classic notation (`Am`, `F#m`, `Db`)
//! or alphanumeric (`8A`). Internally everything is normalized to Camelot:
//! number 1–12, letter `A` = minor, `B` = major.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A key in the Camelot system, for example `8A` (A minor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key {
    number: u8,
    minor: bool,
}

impl Key {
    /// Creates a key. `number` must be between 1 and 12.
    pub fn new(number: u8, minor: bool) -> Option<Self> {
        (1..=12).contains(&number).then_some(Self { number, minor })
    }

    /// Camelot number 1–12.
    pub fn number(self) -> u8 {
        self.number
    }

    /// `true` for minor (letter A), `false` for major (letter B).
    pub fn is_minor(self) -> bool {
        self.minor
    }

    /// Letter `A` (minor) or `B` (major).
    pub fn letter(self) -> char {
        if self.minor { 'A' } else { 'B' }
    }

    /// Sort key: 1A, 1B, 2A, 2B, …
    pub fn sort_index(self) -> u8 {
        (self.number - 1) * 2 + u8::from(!self.minor)
    }

    /// Classic notation, using sharps (for example `F#m`; `Db` is shown as `C#`).
    pub fn classic(self) -> &'static str {
        const MINOR: [&str; 12] = [
            "G#m", "D#m", "A#m", "Fm", "Cm", "Gm", "Dm", "Am", "Em", "Bm", "F#m", "C#m",
        ];
        const MAJOR: [&str; 12] = [
            "B", "F#", "C#", "G#", "D#", "A#", "F", "C", "G", "D", "A", "E",
        ];
        let i = usize::from(self.number - 1);
        if self.minor { MINOR[i] } else { MAJOR[i] }
    }

    /// Parses a key in one of the notations used by rekordbox (or other tools):
    /// Camelot (`8A`), Open Key (`1m`, `1d`) or classic (`Am`, `A min`, `F#m`,
    /// `Gb`, `C`, `Cmaj`, German `a-Moll`, `Hm`). Returns `None` for empty or
    /// unknown text.
    pub fn parse(input: &str) -> Option<Self> {
        let s: String = input
            .trim()
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| match c {
                '♯' => '#',
                '♭' => 'b',
                other => other,
            })
            .collect();
        if s.is_empty() {
            return None;
        }
        parse_numeric(&s).or_else(|| parse_classic(&s))
    }
}

fn parse_numeric(s: &str) -> Option<Key> {
    let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 2 {
        return None;
    }
    let rest = &s[digits.len()..];
    let n: u8 = digits.parse().ok()?;
    if !(1..=12).contains(&n) {
        return None;
    }
    match rest {
        "A" | "a" => Key::new(n, true),
        "B" | "b" => Key::new(n, false),
        // Open Key: 1m = A minor = 8A, 1d = C major = 8B.
        "m" | "M" => Key::new((n + 6) % 12 + 1, true),
        "d" | "D" => Key::new((n + 6) % 12 + 1, false),
        _ => None,
    }
}

fn parse_classic(s: &str) -> Option<Key> {
    let mut chars = s.chars();
    let note = chars.next()?.to_ascii_uppercase();
    let mut pc: i32 = match note {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        'H' => 11, // German notation
        _ => return None,
    };
    let mut rest: &str = chars.as_str();
    if let Some(r) = rest.strip_prefix('#') {
        pc += 1;
        rest = r;
    } else if let Some(r) = rest.strip_prefix("is") {
        pc += 1;
        rest = r;
    } else if let Some(r) = rest.strip_prefix('b') {
        // Here `b` is a flat sign (Bb, Eb, …), not a note name.
        pc -= 1;
        rest = r;
    }
    let mode = rest.to_lowercase();
    let minor = match mode.as_str() {
        "m" | "min" | "minor" | "moll" | "mi" => true,
        "" | "maj" | "major" | "dur" | "ma" => false,
        _ => return None,
    };
    let pc = pc.rem_euclid(12);
    // The relative major of a minor key is three semitones higher.
    let major_pc = if minor { (pc + 3) % 12 } else { pc };
    // C major = 8B; every fifth (7 semitones) raises the Camelot number by 1.
    let number = ((major_pc * 7) % 12 + 7) % 12 + 1;
    Key::new(u8::try_from(number).ok()?, minor)
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.number, self.letter())
    }
}

impl FromStr for Key {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Key::parse(s).ok_or_else(|| format!("Unknown key: \"{s}\""))
    }
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(s: &str) -> String {
        Key::parse(s).map(|k| k.to_string()).unwrap_or_default()
    }

    #[test]
    fn camelot_codes() {
        assert_eq!(k("8A"), "8A");
        assert_eq!(k("8a"), "8A");
        assert_eq!(k("12B"), "12B");
        assert_eq!(k("1A"), "1A");
        assert_eq!(k(" 05A "), "5A");
        assert_eq!(k("13A"), "");
        assert_eq!(k("0B"), "");
        assert_eq!(k("8C"), "");
    }

    #[test]
    fn open_key() {
        assert_eq!(k("1m"), "8A");
        assert_eq!(k("1d"), "8B");
        assert_eq!(k("6m"), "1A");
        assert_eq!(k("12m"), "7A");
    }

    #[test]
    fn all_minor_keys() {
        let expected = [
            ("Am", "8A"),
            ("Em", "9A"),
            ("Bm", "10A"),
            ("F#m", "11A"),
            ("C#m", "12A"),
            ("G#m", "1A"),
            ("D#m", "2A"),
            ("A#m", "3A"),
            ("Fm", "4A"),
            ("Cm", "5A"),
            ("Gm", "6A"),
            ("Dm", "7A"),
        ];
        for (classic, camelot) in expected {
            assert_eq!(k(classic), camelot, "{classic}");
        }
    }

    #[test]
    fn all_major_keys() {
        let expected = [
            ("C", "8B"),
            ("G", "9B"),
            ("D", "10B"),
            ("A", "11B"),
            ("E", "12B"),
            ("B", "1B"),
            ("F#", "2B"),
            ("C#", "3B"),
            ("G#", "4B"),
            ("D#", "5B"),
            ("A#", "6B"),
            ("F", "7B"),
        ];
        for (classic, camelot) in expected {
            assert_eq!(k(classic), camelot, "{classic}");
        }
    }

    #[test]
    fn enharmonic_and_other_notations() {
        assert_eq!(k("Bbm"), "3A");
        assert_eq!(k("Ebm"), "2A");
        assert_eq!(k("Abm"), "1A");
        assert_eq!(k("Db"), "3B");
        assert_eq!(k("Gb"), "2B");
        assert_eq!(k("Cb"), "1B");
        assert_eq!(k("A min"), "8A");
        assert_eq!(k("Amin"), "8A");
        assert_eq!(k("a-Moll"), "8A");
        assert_eq!(k("C Dur"), "8B");
        assert_eq!(k("Cmaj"), "8B");
        assert_eq!(k("F♯m"), "11A");
        assert_eq!(k("B♭"), "6B");
        assert_eq!(k("Hm"), "10A");
        assert_eq!(k("Fism"), "11A");
    }

    #[test]
    fn invalid() {
        assert!(Key::parse("").is_none());
        assert!(Key::parse("   ").is_none());
        assert!(Key::parse("X").is_none());
        assert!(Key::parse("Am7").is_none());
        assert!(Key::parse("?").is_none());
    }

    #[test]
    fn classic_round_trip() {
        for n in 1..=12 {
            for minor in [true, false] {
                let key = Key::new(n, minor).unwrap();
                assert_eq!(Key::parse(key.classic()), Some(key));
            }
        }
    }

    #[test]
    fn sorting() {
        let mut keys: Vec<Key> = ["2A", "1B", "12B", "1A"]
            .iter()
            .filter_map(|s| Key::parse(s))
            .collect();
        keys.sort_by_key(|k| k.sort_index());
        let s: Vec<String> = keys.iter().map(ToString::to_string).collect();
        assert_eq!(s, ["1A", "1B", "2A", "12B"]);
    }
}
