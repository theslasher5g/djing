//! Time formatting for tracklists, events and set lengths.

/// "05:48" below one hour, "1:02:03" from one hour on. With `hours`, always "0:05:48".
pub fn fmt_clock(seconds: f64, hours: bool) -> String {
    let total = if seconds.is_finite() && seconds > 0.0 {
        seconds.round() as u64
    } else {
        0
    };
    let (h, m, s) = (total / 3600, (total / 60) % 60, total % 60);
    if hours || h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Like [`fmt_clock`], but minutes without a leading zero ("5:48", "58:20", "1:02:03").
pub fn fmt_length(seconds: f64) -> String {
    let c = fmt_clock(seconds, false);
    match c.strip_prefix('0') {
        Some(rest) if rest.len() == 4 => rest.to_string(),
        _ => c,
    }
}

/// "one" to "ten", then digits. For sentences like "two short clipping moments".
pub fn count_word(n: usize) -> String {
    const WORDS: [&str; 11] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| (*w).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock() {
        assert_eq!(fmt_clock(0.0, false), "00:00");
        assert_eq!(fmt_clock(348.4, false), "05:48");
        assert_eq!(fmt_clock(3500.0, false), "58:20");
        assert_eq!(fmt_clock(3723.0, false), "1:02:03");
        assert_eq!(fmt_clock(348.0, true), "0:05:48");
        assert_eq!(fmt_clock(-3.0, false), "00:00");
        assert_eq!(fmt_clock(f64::NAN, false), "00:00");
        assert_eq!(fmt_length(348.0), "5:48");
        assert_eq!(fmt_length(3500.0), "58:20");
        assert_eq!(fmt_length(3723.0), "1:02:03");
        assert_eq!(count_word(2), "two");
        assert_eq!(count_word(12), "12");
    }
}
