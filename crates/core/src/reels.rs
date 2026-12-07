//! Reel Stats: reel entries (date, category, views, new followers) and averages per category.

use std::collections::HashMap;

use rusqlite::params;
use serde::Serialize;

use crate::date::Date;
use crate::db::Db;
use crate::error::{Error, Result};

/// Suggested categories for the form (any text works).
pub const SUGGESTED_CATEGORIES: [&str; 4] =
    ["Mixing clips", "Tips", "Behind the scenes", "Gig moments"];

/// Largest accepted view count.
const MAX_VIEWS: u64 = 10_000_000_000;

/// A saved reel.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reel {
    pub id: i64,
    pub day: Date,
    pub category: String,
    pub views: u64,
    pub followers: u64,
    pub title: String,
}

/// Input of the "Add a reel" form.
#[derive(Debug, Clone, PartialEq)]
pub struct NewReel {
    pub day: Date,
    pub category: String,
    pub views: u64,
    pub followers: u64,
    pub title: String,
}

/// Reads a whole number with optional thousands separators: `1240`, `1,240`, `1.240`, `1 240`, `1'240`.
pub fn parse_count(text: &str, name: &str) -> Result<u64> {
    let t: String = text
        .trim()
        .chars()
        .filter(|c| !matches!(c, ',' | '.' | ' ' | '\'' | '\u{a0}' | '\u{202f}'))
        .collect();
    if t.is_empty() {
        return Err(Error::Input(format!("Enter a number for {name}.")));
    }
    let n: u64 = t.parse().map_err(|_| {
        Error::Input(format!(
            "{name} must be a whole number of 0 or more, for example 1240."
        ))
    })?;
    if n > MAX_VIEWS {
        return Err(Error::Input(format!("{name} is too large.")));
    }
    Ok(n)
}

impl NewReel {
    /// Reads the form fields. An empty follower field means 0.
    pub fn from_fields(
        day: &str,
        category: &str,
        views: &str,
        followers: &str,
        title: &str,
    ) -> Result<Self> {
        let day = Date::parse(day)?;
        let category = category.split_whitespace().collect::<Vec<_>>().join(" ");
        if category.is_empty() {
            return Err(Error::Input(
                "Choose or type a category, for example Mixing clips.".into(),
            ));
        }
        if category.chars().count() > 60 {
            return Err(Error::Input(
                "The category is too long (60 characters at most).".into(),
            ));
        }
        let views = parse_count(views, "Views")?;
        let followers = if followers.trim().is_empty() {
            0
        } else {
            parse_count(followers, "New followers")?
        };
        Ok(Self {
            day,
            category,
            views,
            followers,
            title: title.trim().to_string(),
        })
    }
}

/// Averages of one category, for the bar chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CategoryStat {
    pub category: String,
    pub reels: usize,
    pub avg_views: f64,
    pub avg_followers: f64,
}

/// Average views and new followers per category, highest average views first. Categories are
/// grouped without regard to case; the spelling of the newest reel is shown.
pub fn category_stats(reels: &[Reel]) -> Vec<CategoryStat> {
    // (display name, count, views, followers); reels come newest first.
    let mut groups: HashMap<String, (String, usize, u64, u64)> = HashMap::new();
    for r in reels {
        let g = groups
            .entry(r.category.to_lowercase())
            .or_insert_with(|| (r.category.clone(), 0, 0, 0));
        g.1 += 1;
        g.2 += r.views;
        g.3 += r.followers;
    }
    let mut out: Vec<CategoryStat> = groups
        .into_values()
        .map(|(category, n, views, followers)| CategoryStat {
            category,
            reels: n,
            avg_views: views as f64 / n as f64,
            avg_followers: followers as f64 / n as f64,
        })
        .collect();
    out.sort_by(|a, b| {
        b.avg_views
            .total_cmp(&a.avg_views)
            .then_with(|| a.category.to_lowercase().cmp(&b.category.to_lowercase()))
    });
    out
}

/// Categories for the form: those already used (newest first), then the suggestions.
pub fn categories(reels: &[Reel]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let known = |out: &Vec<String>, c: &str| out.iter().any(|o| o.eq_ignore_ascii_case(c));
    for r in reels {
        if !known(&out, &r.category) {
            out.push(r.category.clone());
        }
    }
    for c in SUGGESTED_CATEGORIES {
        if !known(&out, c) {
            out.push(c.to_string());
        }
    }
    out
}

/// "1,240": whole numbers with a comma every three digits.
pub fn fmt_count(n: f64) -> String {
    let n = if n.is_finite() && n > 0.0 {
        n.round() as u64
    } else {
        0
    };
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

impl Db {
    pub fn add_reel(&self, r: &NewReel) -> Result<i64> {
        self.conn().execute(
            "INSERT INTO reels (day, category, views, followers, title) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                r.day.to_string(),
                r.category,
                r.views as i64,
                r.followers as i64,
                r.title
            ],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn delete_reel(&self, id: i64) -> Result<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM reels WHERE id = ?1", params![id])?
            > 0)
    }

    /// All reels, newest first.
    pub fn reels(&self) -> Result<Vec<Reel>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, day, category, views, followers, title FROM reels
             ORDER BY day DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, day, category, views, followers, title) = row?;
            // A row with a broken date (edited by hand) is skipped rather than failing the page.
            if let Ok(day) = Date::parse(&day) {
                out.push(Reel {
                    id,
                    day,
                    category,
                    views: views.max(0) as u64,
                    followers: followers.max(0) as u64,
                    title,
                });
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reel(category: &str, views: u64, followers: u64) -> Reel {
        Reel {
            id: 0,
            day: Date::parse("2026-12-01").unwrap(),
            category: category.into(),
            views,
            followers,
            title: String::new(),
        }
    }

    #[test]
    fn counts_are_parsed() {
        assert_eq!(parse_count("1,240", "Views").unwrap(), 1240);
        assert_eq!(parse_count(" 1.240 ", "Views").unwrap(), 1240);
        assert_eq!(parse_count("1'240", "Views").unwrap(), 1240);
        assert_eq!(parse_count("0", "Views").unwrap(), 0);
        let e = parse_count("-5", "Views").unwrap_err().to_string();
        assert!(e.contains("whole number of 0 or more"), "{e}");
        assert!(parse_count("", "Views").is_err());
        assert!(parse_count("12k", "Views").is_err());
    }

    #[test]
    fn form_fields() {
        let r = NewReel::from_fields("2026-12-04", "  Mixing   clips ", "1,240", "", "Bass swap")
            .unwrap();
        assert_eq!(r.category, "Mixing clips");
        assert_eq!((r.views, r.followers), (1240, 0));
        assert!(NewReel::from_fields("2026-12-04", " ", "10", "", "").is_err());
        assert!(NewReel::from_fields("04.12.2026", "Tips", "10", "", "").is_err());
        assert!(NewReel::from_fields("2026-12-04", "Tips", "ten", "", "").is_err());
    }

    #[test]
    fn averages_per_category() {
        let reels = [
            reel("Tips", 700, 4),
            reel("Mixing clips", 1400, 20),
            reel("tips", 840, 6),
            reel("Mixing clips", 1080, 10),
            reel("Basel scene", 430, 1),
        ];
        let s = category_stats(&reels);
        let names: Vec<_> = s.iter().map(|c| c.category.as_str()).collect();
        assert_eq!(names, ["Mixing clips", "Tips", "Basel scene"]);
        assert_eq!(s[0].avg_views, 1240.0);
        assert_eq!(s[0].avg_followers, 15.0);
        assert_eq!(s[1].reels, 2);
        assert_eq!(s[1].avg_views, 770.0);
        assert!(category_stats(&[]).is_empty());

        let c = categories(&reels);
        assert_eq!(&c[..3], ["Tips", "Mixing clips", "Basel scene"]);
        assert!(c.contains(&"Behind the scenes".to_string()));
        assert_eq!(
            c.iter().filter(|x| x.eq_ignore_ascii_case("tips")).count(),
            1
        );
    }

    #[test]
    fn count_format() {
        assert_eq!(fmt_count(1240.0), "1,240");
        assert_eq!(fmt_count(595.4), "595");
        assert_eq!(fmt_count(1_234_567.0), "1,234,567");
        assert_eq!(fmt_count(0.0), "0");
    }

    #[test]
    fn database_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("dj.db")).unwrap();
        let a = db
            .add_reel(&NewReel::from_fields("2026-12-01", "Tips", "770", "3", "").unwrap())
            .unwrap();
        db.add_reel(
            &NewReel::from_fields("2026-12-04", "Mixing clips", "1240", "12", "Drop").unwrap(),
        )
        .unwrap();
        let all = db.reels().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].title, "Drop");
        assert!(db.delete_reel(a).unwrap());
        assert!(!db.delete_reel(a).unwrap());
        assert_eq!(db.reels().unwrap().len(), 1);
    }
}
