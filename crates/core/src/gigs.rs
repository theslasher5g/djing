//! Gig Checklists: built-in templates with grouped items, ticks and your own items.

use std::collections::HashSet;

use rusqlite::params;
use serde::Serialize;

use crate::db::Db;
use crate::error::{Error, Result};

/// A built-in checklist template.
pub struct Template {
    pub key: &'static str,
    pub name: &'static str,
    /// Groups with (item key, text).
    pub groups: &'static [(&'static str, &'static [(&'static str, &'static str)])],
}

pub const TEMPLATES: [Template; 3] = [
    Template {
        key: "club",
        name: "Club gig",
        groups: &[
            (
                "Gear",
                &[
                    ("gear-controller", "Controller and USB cable"),
                    ("gear-headphones", "Headphones"),
                    ("gear-laptop", "Laptop and charger"),
                    ("gear-cables", "Spare cables (RCA, 3.5 mm)"),
                    ("gear-power", "Power strip"),
                ],
            ),
            (
                "Music",
                &[
                    ("music-set", "Set planned and cues checked"),
                    ("music-usb", "Backup copy on USB stick"),
                    ("music-backup", "Library backup confirmed"),
                    ("music-recording", "Recording folder has space"),
                    ("music-spare", "Spare tracks for a longer slot"),
                ],
            ),
            (
                "Before doors",
                &[
                    ("doors-time", "Confirm time and slot length"),
                    ("doors-monitor", "Ask about monitor and gain"),
                    ("doors-soundcheck", "Sound check on the club system"),
                ],
            ),
            (
                "After the set",
                &[
                    ("after-recording", "Save the recording"),
                    ("after-thanks", "Thank the organiser"),
                    ("after-clip", "Post a clip and tag the venue"),
                ],
            ),
        ],
    },
    Template {
        key: "open-decks",
        name: "Open decks",
        groups: &[
            (
                "Gear",
                &[
                    ("gear-headphones", "Headphones"),
                    ("gear-usb", "USB stick with a rekordbox export"),
                    ("gear-usb-backup", "Second USB stick as backup"),
                    ("gear-adapter", "Headphone adapter (6.3 mm)"),
                ],
            ),
            (
                "Music",
                &[
                    ("music-set", "Short set planned for the slot"),
                    ("music-cues", "Cues and loops set on the planned tracks"),
                    ("music-backup", "Library backup confirmed"),
                ],
            ),
            (
                "Before your slot",
                &[
                    ("slot-list", "Name on the list"),
                    ("slot-gear", "Ask which players, mixer and slot length"),
                    (
                        "slot-handover",
                        "Agree on the handover with the DJ before you",
                    ),
                ],
            ),
            (
                "After the set",
                &[
                    ("after-eject", "Take your USB stick back"),
                    ("after-notes", "Write down what worked in the Practice Log"),
                    ("after-thanks", "Thank the host"),
                ],
            ),
        ],
    },
    Template {
        key: "private",
        name: "Private party",
        groups: &[
            (
                "Gear",
                &[
                    ("gear-controller", "Controller and cables"),
                    ("gear-laptop", "Laptop and charger"),
                    ("gear-headphones", "Headphones"),
                    ("gear-pa", "Speakers or PA confirmed"),
                    ("gear-mic", "Microphone for speeches"),
                    ("gear-power", "Extension cord and power strip"),
                ],
            ),
            (
                "Music",
                &[
                    (
                        "music-wishes",
                        "Must-play and do-not-play lists from the host",
                    ),
                    ("music-moments", "Songs for special moments"),
                    ("music-pool", "Wider genre pool than a club set"),
                    ("music-backup", "Library backup confirmed"),
                ],
            ),
            (
                "Before guests arrive",
                &[
                    ("before-times", "Confirm start, end and volume limits"),
                    ("before-setup", "Set up and sound check"),
                    ("before-breaks", "Agree on breaks and food"),
                ],
            ),
            (
                "After the party",
                &[
                    ("after-cables", "Pack all cables"),
                    ("after-feedback", "Ask for feedback"),
                    ("after-invoice", "Send the invoice"),
                ],
            ),
        ],
    },
];

pub fn template(key: &str) -> Option<&'static Template> {
    TEMPLATES.iter().find(|t| t.key == key)
}

/// One of your own items.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CustomItem {
    pub id: i64,
    pub template: String,
    pub group: String,
    pub text: String,
}

impl CustomItem {
    pub fn key(&self) -> String {
        format!("custom-{}", self.id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub key: String,
    pub text: String,
    pub done: bool,
    /// Id of your own item (it can be removed).
    pub custom_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    pub name: String,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checklist {
    pub template: &'static str,
    pub name: &'static str,
    pub groups: Vec<Group>,
}

impl Checklist {
    pub fn done(&self) -> usize {
        self.items().filter(|i| i.done).count()
    }

    pub fn total(&self) -> usize {
        self.items().count()
    }

    fn items(&self) -> impl Iterator<Item = &Item> {
        self.groups.iter().flat_map(|g| g.items.iter())
    }

    /// "9 of 16 done".
    pub fn progress_text(&self) -> String {
        format!("{} of {} done", self.done(), self.total())
    }
}

/// Builds a checklist from a template, the ticked keys and your own items. Own items in a group
/// the template does not have get a group of their own at the end.
pub fn checklist(t: &'static Template, done: &HashSet<String>, custom: &[CustomItem]) -> Checklist {
    let mut groups: Vec<Group> = t
        .groups
        .iter()
        .map(|(name, items)| Group {
            name: (*name).to_string(),
            items: items
                .iter()
                .map(|(key, text)| Item {
                    key: (*key).to_string(),
                    text: (*text).to_string(),
                    done: done.contains(*key),
                    custom_id: None,
                })
                .collect(),
        })
        .collect();
    for c in custom.iter().filter(|c| c.template == t.key) {
        let item = Item {
            key: c.key(),
            text: c.text.clone(),
            done: done.contains(&c.key()),
            custom_id: Some(c.id),
        };
        match groups.iter_mut().find(|g| g.name == c.group) {
            Some(g) => g.items.push(item),
            None => groups.push(Group {
                name: c.group.clone(),
                items: vec![item],
            }),
        }
    }
    Checklist {
        template: t.key,
        name: t.name,
        groups,
    }
}

impl Db {
    /// Ticked item keys of a template.
    pub fn gig_checks(&self, template: &str) -> Result<HashSet<String>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT item FROM gig_checks WHERE template = ?1")?;
        let rows = stmt.query_map(params![template], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_gig_check(&self, template: &str, item: &str, done: bool) -> Result<()> {
        if done {
            self.conn().execute(
                "INSERT OR IGNORE INTO gig_checks (template, item) VALUES (?1, ?2)",
                params![template, item],
            )?;
        } else {
            self.conn().execute(
                "DELETE FROM gig_checks WHERE template = ?1 AND item = ?2",
                params![template, item],
            )?;
        }
        Ok(())
    }

    /// Unticks every item of a template (for the next gig). Your own items stay.
    pub fn reset_gig(&self, template: &str) -> Result<()> {
        self.conn().execute(
            "DELETE FROM gig_checks WHERE template = ?1",
            params![template],
        )?;
        Ok(())
    }

    pub fn add_gig_item(&self, template: &str, group: &str, text: &str) -> Result<i64> {
        let (group, text) = (group.trim(), text.trim());
        if text.is_empty() {
            return Err(Error::Input("Write what the item is about first.".into()));
        }
        if group.is_empty() {
            return Err(Error::Input("Choose a group for the item.".into()));
        }
        if crate::gigs::template(template).is_none() {
            return Err(Error::Input(format!("Unknown checklist \"{template}\".")));
        }
        self.conn().execute(
            "INSERT INTO gig_custom_items (template, grp, text) VALUES (?1, ?2, ?3)",
            params![template, group, text],
        )?;
        Ok(self.conn().last_insert_rowid())
    }

    pub fn delete_gig_item(&self, id: i64) -> Result<()> {
        let template: Option<String> = self
            .conn()
            .query_row(
                "SELECT template FROM gig_custom_items WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .ok();
        self.conn()
            .execute("DELETE FROM gig_custom_items WHERE id = ?1", params![id])?;
        if let Some(t) = template {
            self.set_gig_check(&t, &format!("custom-{id}"), false)?;
        }
        Ok(())
    }

    /// Your own items of all templates, oldest first.
    pub fn gig_items(&self) -> Result<Vec<CustomItem>> {
        let mut stmt = self
            .conn()
            .prepare("SELECT id, template, grp, text FROM gig_custom_items ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok(CustomItem {
                id: r.get(0)?,
                template: r.get(1)?,
                group: r.get(2)?,
                text: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_consistent() {
        assert_eq!(TEMPLATES.len(), 3);
        for t in &TEMPLATES {
            let mut keys = HashSet::new();
            for (_, items) in t.groups {
                for (k, _) in *items {
                    assert!(keys.insert(*k), "duplicate key {k} in {}", t.key);
                }
            }
        }
        // The club template matches the mock-up: 16 items in four groups.
        let c = checklist(template("club").unwrap(), &HashSet::new(), &[]);
        assert_eq!((c.groups.len(), c.total(), c.done()), (4, 16, 0));
    }

    #[test]
    fn ticks_and_own_items() {
        let db = Db::open_in_memory().unwrap();
        db.set_gig_check("club", "gear-headphones", true).unwrap();
        db.set_gig_check("club", "gear-headphones", true).unwrap();
        db.set_gig_check("open-decks", "gear-headphones", true)
            .unwrap();
        let id = db
            .add_gig_item("club", "Music", "Hard drive with all WAVs")
            .unwrap();
        let other = db.add_gig_item("club", "Travel", "Train ticket").unwrap();
        db.set_gig_check("club", &format!("custom-{id}"), true)
            .unwrap();
        assert!(db.add_gig_item("club", "Music", "  ").is_err());
        assert!(db.add_gig_item("nope", "Music", "x").is_err());

        let t = template("club").unwrap();
        let c = checklist(t, &db.gig_checks("club").unwrap(), &db.gig_items().unwrap());
        assert_eq!(c.total(), 18);
        assert_eq!(c.progress_text(), "2 of 18 done");
        let music = c.groups.iter().find(|g| g.name == "Music").unwrap();
        assert_eq!(music.items.last().unwrap().custom_id, Some(id));
        assert_eq!(c.groups.last().unwrap().name, "Travel");

        db.delete_gig_item(id).unwrap();
        db.delete_gig_item(other).unwrap();
        assert_eq!(db.gig_checks("club").unwrap().len(), 1);
        db.reset_gig("club").unwrap();
        assert!(db.gig_checks("club").unwrap().is_empty());
        // Other templates keep their ticks.
        assert_eq!(db.gig_checks("open-decks").unwrap().len(), 1);
    }
}
