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

/// How two keys relate when mixing from one into the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Transition {
    /// Same number and letter.
    SameKey,
    /// Number one higher, same letter (12 wraps to 1).
    Up,
    /// Number one lower, same letter (1 wraps to 12).
    Down,
    /// Same number, other letter (relative major or minor).
    Swap,
    /// Anything else.
    Clash,
}

impl Transition {
    /// `true` for every transition except a clash.
    pub fn is_harmonic(self) -> bool {
        self != Transition::Clash
    }

    /// Short label used in pills, for example "Key +1".
    pub fn label(self) -> &'static str {
        match self {
            Transition::SameKey => "Same key",
            Transition::Up => "Key +1",
            Transition::Down => "Key -1",
            Transition::Swap => "A/B swap",
            Transition::Clash => "Clash",
        }
    }

    /// Wording used in sentences, for example "Major and minor swap".
    pub fn phrase(self) -> &'static str {
        match self {
            Transition::SameKey => "Same key",
            Transition::Up => "Key +1",
            Transition::Down => "Key -1",
            Transition::Swap => "Major and minor swap",
            Transition::Clash => "Key clash",
        }
    }

    /// How well the keys fit, 0.0 (clash) to 1.0 (same key).
    pub fn fit(self) -> f64 {
        match self {
            Transition::SameKey => 1.0,
            Transition::Up | Transition::Down => 0.9,
            Transition::Swap => 0.8,
            Transition::Clash => 0.0,
        }
    }
}

impl Key {
    /// Relation when mixing from `self` into `next`.
    pub fn transition_to(self, next: Key) -> Transition {
        if self.minor == next.minor {
            // Distance on the wheel, so 12 → 1 counts as +1.
            match (i16::from(next.number) - i16::from(self.number)).rem_euclid(12) {
                0 => Transition::SameKey,
                1 => Transition::Up,
                11 => Transition::Down,
                _ => Transition::Clash,
            }
        } else if self.number == next.number {
            Transition::Swap
        } else {
            Transition::Clash
        }
    }

    /// Compatible means: same number, number ±1 with the same letter, or same number with
    /// the other letter.
    pub fn is_compatible(self, next: Key) -> bool {
        self.transition_to(next).is_harmonic()
    }

    /// The keys that are compatible with this one, the key itself first.
    pub fn compatible_keys(self) -> [Key; 4] {
        let up = self.number % 12 + 1;
        let down = (self.number + 10) % 12 + 1;
        [
            self,
            Key { number: up, ..self },
            Key {
                number: down,
                ..self
            },
            Key {
                minor: !self.minor,
                ..self
            },
        ]
    }
}

/// Transition between two optional keys; `None` if one of them is unknown.
pub fn transition(from: Option<Key>, to: Option<Key>) -> Option<Transition> {
    Some(from?.transition_to(to?))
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

    fn key(s: &str) -> Key {
        Key::parse(s).unwrap()
    }

    #[test]
    fn transitions() {
        use Transition::*;
        let cases = [
            ("8A", "8A", SameKey),
            ("8A", "9A", Up),
            ("8A", "7A", Down),
            ("8A", "8B", Swap),
            ("8B", "8A", Swap),
            ("12A", "1A", Up),
            ("1A", "12A", Down),
            ("12B", "1B", Up),
            ("1B", "12B", Down),
            ("12A", "1B", Clash),
            ("1A", "12B", Clash),
            ("8A", "10A", Clash),
            ("8A", "9B", Clash),
            ("8A", "7B", Clash),
            ("11A", "4B", Clash),
            ("6A", "12A", Clash),
        ];
        for (a, b, t) in cases {
            assert_eq!(key(a).transition_to(key(b)), t, "{a} -> {b}");
            assert_eq!(key(a).is_compatible(key(b)), t != Clash);
        }
    }

    #[test]
    fn every_key_has_four_compatible_keys() {
        for n in 1..=12 {
            for minor in [true, false] {
                let k = Key::new(n, minor).unwrap();
                let mut compatible: Vec<Key> = (1..=12)
                    .flat_map(|m| [Key::new(m, true), Key::new(m, false)])
                    .flatten()
                    .filter(|o| k.is_compatible(*o))
                    .collect();
                compatible.sort();
                assert_eq!(compatible.len(), 4, "{k}");
                let mut listed = k.compatible_keys().to_vec();
                listed.sort();
                assert_eq!(listed, compatible, "{k}");
                // Compatibility is symmetric.
                assert!(compatible.iter().all(|o| o.is_compatible(k)));
            }
        }
        let s: Vec<String> = key("12A")
            .compatible_keys()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(s, ["12A", "1A", "11A", "12B"]);
        let s: Vec<String> = key("1B")
            .compatible_keys()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(s, ["1B", "2B", "12B", "1A"]);
    }

    #[test]
    fn unknown_keys_have_no_transition() {
        assert_eq!(transition(None, Some(key("8A"))), None);
        assert_eq!(
            transition(Some(key("8A")), Some(key("9A"))),
            Some(Transition::Up)
        );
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
