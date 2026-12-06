//! Practice Log: sessions with date, duration, goal, notes and a self rating; streak and totals.

use rusqlite::params;
use serde::Serialize;

use crate::date::Date;
use crate::db::Db;
use crate::error::{Error, Result};

/// A logged practice session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Session {
    pub id: i64,
    pub day: Date,
    pub minutes: u32,
    pub goal: String,
    pub notes: String,
    pub rating: u8,
}

/// Input of the "New session" form, checked by [`NewSession::validate`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewSession {
    pub day: Date,
    pub minutes: u32,
    pub goal: String,
    pub notes: String,
    pub rating: u8,
}

impl NewSession {
    /// Reads the form fields. Messages are English sentences for the page.
    pub fn from_fields(
        day: &str,
        minutes: &str,
        goal: &str,
        notes: &str,
        rating: u8,
    ) -> Result<Self> {
        let day = Date::parse(day)?;
        let minutes: u32 = minutes.trim().parse().map_err(|_| {
            Error::Input("Duration must be a whole number of minutes, for example 45.".into())
        })?;
        let s = Self {
            day,
            minutes,
            goal: goal.trim().to_string(),
            notes: notes.trim().to_string(),
            rating,
        };
        s.validate()?;
        Ok(s)
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=1440).contains(&self.minutes) {
            return Err(Error::Input(
                "Duration must be between 1 and 1440 minutes.".into(),
            ));
        }
        if !(1..=5).contains(&self.rating) {
            return Err(Error::Input("Self rating must be 1 to 5.".into()));
        }
        Ok(())
    }
}

/// Numbers for the tiles and the 7-day chart.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PracticeStats {
    /// Days in a row with at least one session, ending today (or yesterday if today has none yet).
    pub streak_days: u32,
    /// Minutes since Monday of this week.
    pub week_minutes: u32,
    /// Sessions in this calendar month.
    pub month_sessions: u32,
    /// Minutes per day, oldest first, ending today.
    pub last7: Vec<(Date, u32)>,
}

/// Computes the stats for `today` from all sessions.
pub fn stats(sessions: &[Session], today: Date) -> PracticeStats {
    let minutes_on = |d: Date| -> u32 {
        sessions
            .iter()
            .filter(|s| s.day == d)
            .map(|s| s.minutes)
            .sum()
    };
    let practiced = |d: Date| sessions.iter().any(|s| s.day == d);

    let mut day = if practiced(today) {
        today
    } else {
        today.add_days(-1)
    };
    let mut streak = 0;
    while practiced(day) {
        streak += 1;
        day = day.add_days(-1);
    }

    let monday = today.week_start();
    let week_minutes = sessions
        .iter()
        .filter(|s| s.day >= monday && s.day <= today)
        .map(|s| s.minutes)
        .sum();
    let month_sessions = sessions
        .iter()
        .filter(|s| s.day.year == today.year && s.day.month == today.month && s.day <= today)
        .count() as u32;
    let last7 = (0..7)
        .rev()
        .map(|back| {
            let d = today.add_days(-back);
            (d, minutes_on(d))
        })
        .collect();

    PracticeStats {
        streak_days: streak,
        week_minutes,
        month_sessions,
        last7,
    }
}

/// "4 h 20 min", "45 min", "2 h".
pub fn fmt_minutes(m: u32) -> String {
    match (m / 60, m % 60) {
        (0, min) => format!("{min} min"),
        (h, 0) => format!("{h} h"),
        (h, min) => format!("{h} h {min} min"),
    }
}

/// "1 day", "5 days".
pub fn fmt_days(n: u32) -> String {
    format!("{n} day{}", if n == 1 { "" } else { "s" })
}

impl Db {
    /// Today's local date (from SQLite, so it matches the dates stored by the database).
    pub fn today(&self) -> Result<Date> {
        let s: String = self
            .conn()
            .query_row("SELECT date('now', 'localtime')", [], |r| r.get(0))?;
        Date::parse(&s)
    }

    pub fn add_session(&self, s: &NewSession) -> Result<i64> {
        s.validate()?;
        self.conn().execute(
            "INSERT INTO practice_sessions (day, minutes, goal, notes, rating)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![s.day.to_string(), s.minutes, s.goal, s.notes, s.rating],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn delete_session(&self, id: i64) -> Result<bool> {
        Ok(self
            .conn()
            .execute("DELETE FROM practice_sessions WHERE id = ?1", params![id])?
            > 0)
    }

    /// All sessions, newest first.
    pub fn sessions(&self) -> Result<Vec<Session>> {
        let mut stmt = self.conn().prepare(
            "SELECT id, day, minutes, goal, notes, rating FROM practice_sessions
             ORDER BY day DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, u32>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, u8>(5)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, day, minutes, goal, notes, rating) = row?;
            // A row with a broken date (edited by hand) is skipped rather than failing the page.
            if let Ok(day) = Date::parse(&day) {
                out.push(Session {
                    id,
                    day,
                    minutes,
                    goal,
                    notes,
                    rating,
                });
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(day: &str, minutes: u32) -> Session {
        Session {
            id: 0,
            day: Date::parse(day).unwrap(),
            minutes,
            goal: String::new(),
            notes: String::new(),
            rating: 3,
        }
    }

    #[test]
    fn streak_week_month_and_chart() {
        let today = Date::parse("2026-12-04").unwrap(); // Friday
        let sessions = vec![
            s("2026-12-04", 45),
            s("2026-12-03", 30),
            s("2026-12-03", 20),
            s("2026-12-02", 60),
            s("2026-11-30", 40), // Monday; the 1st has no session
            s("2026-11-29", 90), // last week, last month
        ];
        let st = stats(&sessions, today);
        assert_eq!(st.streak_days, 3);
        assert_eq!(st.week_minutes, 45 + 50 + 60 + 40);
        assert_eq!(st.month_sessions, 4);
        let mins: Vec<u32> = st.last7.iter().map(|d| d.1).collect();
        assert_eq!(mins, vec![0, 90, 40, 0, 60, 50, 45]);
        assert_eq!(st.last7[0].0.weekday_short(), "Sat");

        // No session today yet: the streak still counts up to yesterday.
        let st = stats(&sessions[1..], today);
        assert_eq!(st.streak_days, 2);
        // A gap ends it.
        let st = stats(&sessions, today.add_days(2));
        assert_eq!(st.streak_days, 0);
        assert_eq!(stats(&[], today).streak_days, 0);
    }

    #[test]
    fn form_and_formats() {
        let n = NewSession::from_fields("2026-12-04", " 45 ", " Bass swap ", "", 3).unwrap();
        assert_eq!((n.minutes, n.goal.as_str()), (45, "Bass swap"));
        assert!(NewSession::from_fields("2026-12-04", "0", "", "", 3).is_err());
        assert!(NewSession::from_fields("2026-12-04", "1h", "", "", 3).is_err());
        assert!(NewSession::from_fields("yesterday", "30", "", "", 3).is_err());
        assert!(NewSession::from_fields("2026-12-04", "30", "", "", 6).is_err());
        assert_eq!(fmt_minutes(260), "4 h 20 min");
        assert_eq!(fmt_minutes(45), "45 min");
        assert_eq!(fmt_minutes(120), "2 h");
        assert_eq!(fmt_days(1), "1 day");
        assert_eq!(fmt_days(5), "5 days");
    }

    #[test]
    fn storage() {
        let db = Db::open_in_memory().unwrap();
        let today = db.today().unwrap();
        let n = NewSession {
            day: today,
            minutes: 45,
            goal: "Phrasing".into(),
            notes: "Late on the second try".into(),
            rating: 4,
        };
        let id = db.add_session(&n).unwrap();
        db.add_session(&NewSession {
            day: today.add_days(-1),
            ..n.clone()
        })
        .unwrap();
        let all = db.sessions().unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, id);
        assert_eq!(all[0].notes, "Late on the second try");
        assert_eq!(stats(&all, today).streak_days, 2);
        assert!(db.delete_session(id).unwrap());
        assert!(!db.delete_session(id).unwrap());
        assert!(db.add_session(&NewSession { minutes: 0, ..n }).is_err());
    }
}
