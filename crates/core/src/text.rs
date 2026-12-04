//! Helpers for text normalization and paths.

use std::path::PathBuf;

/// Replaces common accented letters with their base letter (ä → a, é → e, ß → ss).
pub(crate) fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let r = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => {
                "a"
            }
            'ç' | 'Ç' => "c",
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => "e",
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => "i",
            'ñ' | 'Ñ' => "n",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => {
                "o"
            }
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => "u",
            'ý' | 'ÿ' | 'Ý' => "y",
            'ß' => "ss",
            _ => {
                out.extend(c.to_lowercase());
                continue;
            }
        };
        out.push_str(r);
    }
    out
}

/// Lowercase, strip accents, turn punctuation into spaces, collapse whitespace.
pub(crate) fn simplify(s: &str) -> String {
    let folded = fold(s);
    let cleaned: String = folded
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalized title for duplicate search. "(Original Mix)" is removed because
/// collections use it inconsistently.
pub(crate) fn normalize_title(title: &str) -> String {
    let s = simplify(title);
    let mut words: Vec<&str> = s.split(' ').filter(|w| !w.is_empty()).collect();
    for suffix in [&["original", "mix"][..], &["original"][..]] {
        if words.len() > suffix.len() && words.ends_with(suffix) {
            words.truncate(words.len() - suffix.len());
            break;
        }
    }
    words.join(" ")
}

/// Normalized artist: names are split and sorted so that "A & B" and "B, A" are equal.
pub(crate) fn normalize_artist(artist: &str) -> String {
    let lower = format!(" {} ", fold(artist));
    let mut s = lower;
    for sep in [
        " feat. ",
        " feat ",
        " ft. ",
        " ft ",
        " featuring ",
        " vs. ",
        " vs ",
        " x ",
        " and ",
        " und ",
        "&",
        ",",
        ";",
        "/",
        "+",
    ] {
        s = s.replace(sep, "|");
    }
    let mut names: Vec<String> = s
        .split('|')
        .map(simplify)
        .filter(|n| !n.is_empty())
        .collect();
    names.sort();
    names.dedup();
    names.join("|")
}

/// Decodes percent encoding (`%20` → space, UTF-8 sequences).
pub(crate) fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Turns a rekordbox `Location` value into a file path.
///
/// Examples:
/// * `file://localhost/C:/Users/dj/Music/a%20b.mp3` → `C:/Users/dj/Music/a b.mp3`
/// * `file://localhost/Users/dj/Music/a.mp3` → `/Users/dj/Music/a.mp3`
/// * `file:///home/dj/a.mp3` → `/home/dj/a.mp3`
pub(crate) fn location_to_path(location: &str) -> Option<PathBuf> {
    let loc = location.trim();
    if loc.is_empty() {
        return None;
    }
    let rest = loc
        .strip_prefix("file://localhost")
        .or_else(|| loc.strip_prefix("file://"))
        .unwrap_or(loc);
    let decoded = percent_decode(rest);
    // Windows drive: "/C:/…" → "C:/…"
    let b = decoded.as_bytes();
    let path = if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        decoded[1..].to_string()
    } else {
        decoded
    };
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_titles() {
        assert_eq!(
            normalize_title("Hyper  Drive (Original Mix)"),
            "hyper drive"
        );
        assert_eq!(normalize_title("Hyper Drive"), "hyper drive");
        assert_eq!(
            normalize_title("Hyper Drive (Extended Mix)"),
            "hyper drive extended mix"
        );
        assert_eq!(normalize_title("Öl & Wasser!"), "ol wasser");
        assert_eq!(normalize_title("Original"), "original");
    }

    #[test]
    fn normalize_artists() {
        assert_eq!(normalize_artist("A & B"), normalize_artist("B, A"));
        assert_eq!(normalize_artist("DJ Ä feat. MC B"), "dj a|mc b");
        assert_eq!(
            normalize_artist("Tom x Jerry"),
            normalize_artist("Jerry & Tom")
        );
        assert_ne!(normalize_artist("Alex"), normalize_artist("Alexander"));
    }

    #[test]
    fn decode_percent() {
        assert_eq!(percent_decode("a%20b"), "a b");
        assert_eq!(percent_decode("M%C3%BCller"), "Müller");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
        assert_eq!(percent_decode("x%4"), "x%4");
    }

    #[test]
    fn location_windows_and_mac() {
        assert_eq!(
            location_to_path("file://localhost/C:/Users/dj/Music/a%20b.mp3"),
            Some(PathBuf::from("C:/Users/dj/Music/a b.mp3"))
        );
        assert_eq!(
            location_to_path("file://localhost/Users/dj/a.mp3"),
            Some(PathBuf::from("/Users/dj/a.mp3"))
        );
        assert_eq!(
            location_to_path("file:///home/dj/a.mp3"),
            Some(PathBuf::from("/home/dj/a.mp3"))
        );
        assert_eq!(location_to_path(""), None);
        assert_eq!(location_to_path("file://localhost"), None);
    }
}
