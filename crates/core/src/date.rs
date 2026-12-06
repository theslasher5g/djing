//! Calendar dates without a date library: `YYYY-MM-DD`, day arithmetic, weekdays.

use std::fmt;

use serde::Serialize;

use crate::error::{Error, Result};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// A calendar date (proleptic Gregorian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct Date {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl Date {
    /// Parses `YYYY-MM-DD` and checks that the day exists.
    pub fn parse(s: &str) -> Result<Self> {
        let bad = || {
            Error::Input(format!(
                "\"{}\" is not a date. Use the form 2026-12-04.",
                s.trim()
            ))
        };
        let mut parts = s.trim().splitn(3, '-');
        let (Some(y), Some(m), Some(d)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(bad());
        };
        if y.len() != 4 || m.len() != 2 || d.len() != 2 {
            return Err(bad());
        }
        let year: i32 = y.parse().map_err(|_| bad())?;
        let month: u8 = m.parse().map_err(|_| bad())?;
        let day: u8 = d.parse().map_err(|_| bad())?;
        if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
            return Err(bad());
        }
        Ok(Self { year, month, day })
    }

    /// Days since 1970-01-01 (H. Hinnant's `days_from_civil`).
    pub fn to_days(self) -> i64 {
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = i64::from(self.month);
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The date `days` days after 1970-01-01.
    pub fn from_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Self { year, month, day }
    }

    pub fn add_days(self, n: i64) -> Self {
        Self::from_days(self.to_days() + n)
    }

    /// Days from `other` to `self` (positive if `self` is later).
    pub fn days_since(self, other: Date) -> i64 {
        self.to_days() - other.to_days()
    }

    /// 0 = Monday … 6 = Sunday.
    pub fn weekday(self) -> usize {
        // 1970-01-01 was a Thursday.
        (self.to_days() + 3).rem_euclid(7) as usize
    }

    /// "Mon" … "Sun".
    pub fn weekday_short(self) -> &'static str {
        WEEKDAYS[self.weekday()]
    }

    /// "Dec 03".
    pub fn short(self) -> String {
        format!("{} {:02}", MONTHS[usize::from(self.month - 1)], self.day)
    }

    /// Monday of the same week.
    pub fn week_start(self) -> Self {
        self.add_days(-(self.weekday() as i64))
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format() {
        let d = Date::parse(" 2026-12-04 ").unwrap();
        assert_eq!(d.to_string(), "2026-12-04");
        assert_eq!(d.short(), "Dec 04");
        assert_eq!(d.weekday_short(), "Fri");
        assert!(Date::parse("2026-02-29").is_err());
        assert!(Date::parse("2024-02-29").is_ok());
        assert!(Date::parse("2026-13-01").is_err());
        assert!(Date::parse("4.12.2026").is_err());
        assert!(Date::parse("2026-1-4").is_err());
        assert!(
            Date::parse("")
                .unwrap_err()
                .to_string()
                .contains("2026-12-04")
        );
    }

    #[test]
    fn arithmetic() {
        assert_eq!(Date::parse("1970-01-01").unwrap().to_days(), 0);
        let d = Date::parse("2024-02-28").unwrap();
        assert_eq!(d.add_days(1).to_string(), "2024-02-29");
        assert_eq!(d.add_days(2).to_string(), "2024-03-01");
        assert_eq!(
            Date::parse("2027-01-01").unwrap().add_days(-1).to_string(),
            "2026-12-31"
        );
        for n in [-800_000, -1, 0, 1, 19_000, 2_000_000] {
            assert_eq!(Date::from_days(n).to_days(), n);
        }
        let fri = Date::parse("2026-12-04").unwrap();
        assert_eq!(fri.week_start().to_string(), "2026-11-30");
        assert_eq!(fri.days_since(Date::parse("2026-11-30").unwrap()), 4);
    }
}
