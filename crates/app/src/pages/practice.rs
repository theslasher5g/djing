//! Practice Log: streak and week tiles, new-session form, 7-day bars, recent sessions.

use dj_core::practice::{self, NewSession, PracticeStats, Session, fmt_days, fmt_minutes};
use eframe::egui::{
    self, Align2, CornerRadius, Margin, Pos2, Rect, RichText, Role, Sense, Ui, Vec2, WidgetInfo,
};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER, DIVIDER, MUTED, SURFACE_2, TEXT, TEXT_2};
use crate::widgets::{self, Col};

/// Sessions shown before "Show all".
const RECENT: usize = 8;

/// UI state of the Practice Log.
pub struct PracticeView {
    pub date: String,
    pub minutes: String,
    pub goal: String,
    pub notes: String,
    pub rating: u8,
    pub error: Option<String>,
    /// Session whose details are open.
    pub selected: Option<i64>,
    pub show_all: bool,
}

impl Default for PracticeView {
    fn default() -> Self {
        Self {
            date: String::new(),
            minutes: "45".into(),
            goal: String::new(),
            notes: String::new(),
            rating: 3,
            error: None,
            selected: None,
            show_all: false,
        }
    }
}

impl PracticeView {
    /// Empties the form after a save (the date stays, so several sessions of a day are quick).
    pub fn clear(&mut self) {
        let date = std::mem::take(&mut self.date);
        *self = Self {
            date,
            show_all: self.show_all,
            ..Self::default()
        };
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut PracticeView, actions: &mut Vec<Action>) {
    let user = shared.user;
    let Some(today) = user.today else {
        widgets::card(ui, |ui| {
            widgets::empty_state(
                ui,
                "Database not available",
                "The Practice Log needs dj.db. See the message above.",
            );
        });
        return;
    };
    if view.date.trim().is_empty() {
        view.date = today.to_string();
    }
    let st = practice::stats(&user.sessions, today);
    let accent = shared.accent;

    widgets::grid(ui, 3, 190.0, 16.0, |ui, i| {
        match i {
            0 => widgets::value_tile(
                ui,
                "Current streak",
                &fmt_days(st.streak_days),
                true,
                accent,
            ),
            1 => widgets::value_tile(
                ui,
                "This week",
                &fmt_minutes(st.week_minutes),
                false,
                accent,
            ),
            _ => widgets::value_tile(
                ui,
                "Sessions this month",
                &st.month_sessions.to_string(),
                false,
                accent,
            ),
        };
    });

    widgets::grid(ui, 2, 320.0, 24.0, |ui, i| {
        if i == 0 {
            form_card(ui, shared, view, actions);
        } else {
            ui.spacing_mut().item_spacing.y = 24.0;
            chart_card(ui, &st, shared);
            recent_card(ui, &user.sessions, view, actions, accent);
        }
    });
}

fn form_card(ui: &mut Ui, shared: &Shared<'_>, view: &mut PracticeView, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "New session");
        let full = ui.available_width();
        let half = (full - 12.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui(Vec2::new(half, 70.0), |ui| {
                widgets::field(ui, "Date", |ui| {
                    mono_field(ui, &mut view.date, "practice-date", half, "2026-12-04")
                });
            });
            ui.allocate_ui(Vec2::new(half, 70.0), |ui| {
                widgets::field(ui, "Duration (min)", |ui| {
                    mono_field(ui, &mut view.minutes, "practice-minutes", half, "45")
                });
            });
        });
        widgets::field(ui, "Goal", |ui| {
            text_field(
                ui,
                &mut view.goal,
                "practice-goal",
                full,
                "For example: bass swap on the phrase",
            )
        });
        widgets::field(ui, "Notes", |ui| {
            text_field(
                ui,
                &mut view.notes,
                "practice-notes",
                full,
                "What went well, what to try next",
            )
        });
        widgets::rating_bar(ui, "Self rating", &mut view.rating, shared.accent);
        if let Some(e) = &view.error {
            widgets::warning_row(ui, "Input", e);
        }
        let resp = ui.add_sized(
            [full, 40.0],
            egui::Button::new(
                RichText::new("Save session")
                    .font(theme::medium(14.0))
                    .color(theme::ON_ACCENT),
            )
            .fill(shared.accent)
            .stroke(egui::Stroke::NONE)
            .corner_radius(CornerRadius::same(8)),
        );
        if resp.clicked() {
            match NewSession::from_fields(
                &view.date,
                &view.minutes,
                &view.goal,
                &view.notes,
                view.rating,
            ) {
                Ok(n) => {
                    view.error = None;
                    actions.push(Action::AddSession(n));
                }
                Err(e) => view.error = Some(e.to_string()),
            }
        }
    });
}

fn mono_field(
    ui: &mut Ui,
    value: &mut String,
    salt: &str,
    width: f32,
    hint: &str,
) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .id_salt(salt)
            .font(theme::mono(14.0))
            .hint_text(hint)
            .desired_width(width)
            .margin(Vec2::new(12.0, 10.0)),
    )
}

fn text_field(
    ui: &mut Ui,
    value: &mut String,
    salt: &str,
    width: f32,
    hint: &str,
) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .id_salt(salt)
            .hint_text(hint)
            .desired_width(width)
            .margin(Vec2::new(12.0, 10.0)),
    )
}

/// Bars as in the mock-up: value above each bar, weekday below, 0 as a thin line.
fn chart_card(ui: &mut Ui, st: &PracticeStats, shared: &Shared<'_>) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Minutes per day, last 7 days");
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 200.0), Sense::hover());
        let gap = 12.0;
        let col = (width - gap * 6.0) / 7.0;
        let max = st.last7.iter().map(|d| d.1).max().unwrap_or(0).max(30) as f32;
        let bars_bottom = rect.bottom() - 30.0;
        let tallest = 120.0;
        let p = ui.painter();
        for (i, (day, minutes)) in st.last7.iter().enumerate() {
            let x = rect.left() + i as f32 * (col + gap);
            let h = if *minutes == 0 {
                3.0
            } else {
                (*minutes as f32 / max * tallest).max(6.0)
            };
            let bar = Rect::from_min_max(
                Pos2::new(x, bars_bottom - h),
                Pos2::new(x + col, bars_bottom),
            );
            if *minutes == 0 {
                p.rect_filled(bar, CornerRadius::ZERO, BORDER);
            } else {
                p.rect_filled(
                    bar,
                    CornerRadius {
                        nw: 4,
                        ne: 4,
                        sw: 0,
                        se: 0,
                    },
                    shared.accent,
                );
            }
            p.text(
                Pos2::new(x + col / 2.0, bar.top() - 8.0),
                Align2::CENTER_BOTTOM,
                minutes.to_string(),
                theme::mono(13.0),
                MUTED,
            );
            p.text(
                Pos2::new(x + col / 2.0, rect.bottom() - 8.0),
                Align2::CENTER_CENTER,
                day.weekday_short(),
                theme::mono(13.0),
                MUTED,
            );
        }
        let label = format!(
            "Minutes per day, last 7 days: {}.",
            st.last7
                .iter()
                .map(|(d, m)| format!("{} {m}", d.weekday_short()))
                .collect::<Vec<_>>()
                .join(", ")
        );
        resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
    });
}

fn recent_card(
    ui: &mut Ui,
    sessions: &[Session],
    view: &mut PracticeView,
    actions: &mut Vec<Action>,
    accent: egui::Color32,
) {
    widgets::card_with(
        ui,
        BORDER,
        Margin {
            left: 24,
            right: 24,
            top: 8,
            bottom: 12,
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(16.0);
            widgets::section_label(ui, "Recent sessions");
            ui.add_space(16.0);
            if sessions.is_empty() {
                widgets::divider(ui, DIVIDER);
                ui.add_space(12.0);
                ui.label(
                    RichText::new("No sessions yet. Log your first one on the left.")
                        .font(theme::body(14.0))
                        .color(TEXT_2),
                );
                ui.add_space(4.0);
                return;
            }
            let width = ui.available_width();
            let cols = widgets::col_widths(
                width,
                &[Col::Px(70.0), Col::Px(70.0), Col::Fr(1.0), Col::Px(24.0)],
                12.0,
            );
            let limit = if view.show_all { usize::MAX } else { RECENT };
            for (n, s) in sessions.iter().take(limit).enumerate() {
                if n > 0 {
                    widgets::divider(ui, DIVIDER);
                }
                let open = view.selected == Some(s.id);
                let top = ui.cursor().top();
                ui.add_space(12.0);
                let row = widgets::table_row_h(ui, &cols, 12.0, 20.0, |ui, c| match c {
                    0 => {
                        ui.label(
                            RichText::new(s.day.short())
                                .font(theme::mono(14.0))
                                .color(TEXT),
                        );
                    }
                    1 => {
                        ui.label(
                            RichText::new(format!("{} min", s.minutes))
                                .font(theme::mono(14.0))
                                .color(TEXT),
                        );
                    }
                    2 => {
                        let w = ui.available_width();
                        let (text, color) = if s.goal.is_empty() {
                            ("(no goal)", MUTED)
                        } else {
                            (s.goal.as_str(), TEXT_2)
                        };
                        let g = super::one_line(ui, text, theme::body(14.0), color, w);
                        ui.label(g);
                    }
                    _ => {
                        ui.label(
                            RichText::new(s.rating.to_string())
                                .font(theme::mono(14.0))
                                .color(accent),
                        )
                        .on_hover_text(format!("Self rating {} of 5", s.rating));
                    }
                });
                ui.add_space(12.0);
                let hit = Rect::from_min_max(
                    Pos2::new(row.left(), top),
                    Pos2::new(row.right(), row.bottom() + 12.0),
                );
                let resp = ui.interact(hit, ui.scope_id().with(("session", s.id)), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.has_focus() {
                    widgets::focus_ring(ui, hit, accent);
                }
                let label = format!(
                    "{}, {} minutes, {}, rating {}",
                    s.day.short(),
                    s.minutes,
                    s.goal,
                    s.rating
                );
                resp.widget_info(|| WidgetInfo::selected(Role::Button, true, open, &label));
                if resp.clicked() {
                    view.selected = if open { None } else { Some(s.id) };
                }
                if open {
                    egui::Frame::new()
                        .fill(SURFACE_2)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 10.0;
                            ui.label(widgets::muted(format!(
                                "{} · {} min · rating {} / 5",
                                s.day, s.minutes, s.rating
                            )));
                            let notes = if s.notes.is_empty() {
                                "No notes."
                            } else {
                                s.notes.as_str()
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(notes).font(theme::body(14.0)).color(TEXT_2),
                                )
                                .wrap(),
                            );
                            if widgets::link_button(ui, "Delete session").clicked() {
                                actions.push(Action::DeleteSession(s.id));
                            }
                        });
                    ui.add_space(12.0);
                }
            }
            if sessions.len() > limit {
                widgets::divider(ui, DIVIDER);
                ui.add_space(12.0);
                if widgets::link_button(ui, &format!("Show all {} sessions", sessions.len()))
                    .clicked()
                {
                    view.show_all = true;
                }
            }
        },
    );
}
