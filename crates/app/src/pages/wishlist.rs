//! Wishlist: add form, status filter chips with counts, table with status pills.

use dj_core::tempo::fmt_bpm;
use dj_core::wishlist::{self, NewWish, Status, WishItem};
use eframe::egui::{
    self, CornerRadius, Margin, Pos2, Rect, RichText, Role, Sense, Ui, Vec2, WidgetInfo,
};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER, DIVIDER, LABEL, MUTED, SURFACE_2, TEXT, TEXT_2};
use crate::widgets::{self, Col, Tone};

use super::one_line;

/// UI state of the Wishlist.
pub struct WishlistView {
    pub title: String,
    pub artist: String,
    pub bpm: String,
    pub key: String,
    pub source: String,
    /// `None` shows every entry.
    pub filter: Option<Status>,
    pub error: Option<String>,
    pub selected: Option<i64>,
}

impl Default for WishlistView {
    fn default() -> Self {
        Self {
            title: String::new(),
            artist: String::new(),
            bpm: String::new(),
            key: String::new(),
            source: String::new(),
            filter: Some(Status::Open),
            error: None,
            selected: None,
        }
    }
}

impl WishlistView {
    /// Empties the form after an add; the filter stays.
    pub fn clear(&mut self) {
        *self = Self {
            filter: self.filter,
            ..Self::default()
        };
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut WishlistView, actions: &mut Vec<Action>) {
    add_card(ui, shared, view, actions);

    let items = &shared.user.wishlist;
    let counts = wishlist::counts(items);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
        for (i, s) in Status::ALL.into_iter().enumerate() {
            let selected = view.filter == Some(s);
            if widgets::filter_chip(
                ui,
                &format!("{} · {}", s.label(), counts[i]),
                selected,
                shared.accent,
            )
            .clicked()
            {
                // Clicking the active chip again shows every entry.
                view.filter = if selected { None } else { Some(s) };
                view.selected = None;
            }
        }
        if view.filter.is_none() {
            ui.label(widgets::muted(format!("Showing all {}", items.len())));
        }
    });

    table_card(ui, shared, view, actions);
}

fn add_card(ui: &mut Ui, shared: &Shared<'_>, view: &mut WishlistView, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Add a track");
        let mut submit = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
            let full = ui.available_width();
            // Title gets the most room; on narrow cards the fields wrap.
            let unit = ((full - 5.0 * 12.0 - 70.0) / 6.5).clamp(110.0, 220.0);
            let fields: [(&str, &mut String, f32, bool, &str); 5] = [
                ("Title", &mut view.title, unit * 2.0, false, "Track title"),
                ("Artist", &mut view.artist, unit * 1.4, false, ""),
                ("BPM", &mut view.bpm, 76.0, true, "140"),
                ("Key", &mut view.key, 76.0, true, "8A"),
                (
                    "Source",
                    &mut view.source,
                    unit * 1.4,
                    false,
                    "Store, promo pool…",
                ),
            ];
            for (label, value, width, mono, hint) in fields {
                let resp = widgets::field(ui, label, |ui| {
                    let mut edit = egui::TextEdit::singleline(value)
                        .id_salt(("wish", label))
                        .hint_text(hint)
                        .desired_width(width)
                        .margin(Vec2::new(12.0, 10.0));
                    if mono {
                        edit = edit.font(theme::mono(14.0));
                    }
                    ui.add(edit)
                });
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
            }
            ui.vertical(|ui| {
                ui.add_space(19.0);
                if widgets::primary_button(ui, shared.accent, "Add").clicked() {
                    submit = true;
                }
            });
        });
        if let Some(e) = &view.error {
            widgets::warning_row(ui, "Input", e);
        }
        if submit {
            match NewWish::from_fields(
                &view.title,
                &view.artist,
                &view.bpm,
                &view.key,
                &view.source,
            ) {
                Ok(w) => {
                    view.error = None;
                    actions.push(Action::AddWish(w));
                }
                Err(e) => view.error = Some(e.to_string()),
            }
        }
    });
}

fn table_card(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut WishlistView,
    actions: &mut Vec<Action>,
) {
    let items: Vec<&WishItem> = shared
        .user
        .wishlist
        .iter()
        .filter(|i| view.filter.is_none_or(|f| i.status == f))
        .collect();
    let owned = shared
        .data
        .map(|d| wishlist::in_collection(&shared.user.wishlist, &d.lib))
        .unwrap_or_default();
    let accent = shared.accent;
    widgets::card_with(
        ui,
        BORDER,
        Margin {
            left: 24,
            right: 24,
            top: 8,
            bottom: 16,
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if items.is_empty() {
                ui.add_space(16.0);
                let (title, text) = match (shared.user.wishlist.is_empty(), view.filter) {
                    (true, _) => (
                        "Your wishlist is empty",
                        "Add tracks you hear in sets or find in stores, with tempo and key.",
                    ),
                    (false, Some(Status::Open)) => (
                        "Nothing open",
                        "Every track on your list is bought or dropped.",
                    ),
                    (false, _) => (
                        "Nothing here",
                        "No track has this status. Choose another filter above.",
                    ),
                };
                widgets::empty_state(ui, title, text);
                return;
            }
            egui::ScrollArea::horizontal()
                .id_salt("wishlist-table")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let width = ui.available_width().max(600.0);
                    ui.set_width(width);
                    let cols = widgets::col_widths(
                        width,
                        &[
                            Col::Fr(2.0),
                            Col::Px(60.0),
                            Col::Px(52.0),
                            Col::Fr(1.0),
                            Col::Px(110.0),
                        ],
                        14.0,
                    );
                    ui.add_space(14.0);
                    widgets::table_row(ui, &cols, 14.0, |ui, c| {
                        ui.label(widgets::table_header_text(
                            ["Track", "BPM", "Key", "Source", "Status"][c],
                        ));
                    });
                    ui.add_space(14.0);
                    widgets::divider(ui, BORDER);
                    for (n, item) in items.iter().enumerate() {
                        if n > 0 {
                            widgets::divider(ui, DIVIDER);
                        }
                        let open = view.selected == Some(item.id);
                        let top = ui.cursor().top();
                        ui.add_space(13.0);
                        let row = widgets::table_row_h(ui, &cols, 14.0, 38.0, |ui, c| match c {
                            0 => {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    let w = ui.available_width();
                                    let g = one_line(ui, &item.title, theme::body(15.0), TEXT, w);
                                    ui.label(g);
                                    let mut sub = if item.artist.is_empty() {
                                        "(no artist)".to_string()
                                    } else {
                                        item.artist.clone()
                                    };
                                    if owned.contains(&item.id) {
                                        sub.push_str(" · already in your collection");
                                    }
                                    let g = one_line(ui, &sub, theme::body(13.0), MUTED, w);
                                    ui.label(g);
                                });
                            }
                            1 => {
                                let t = item.bpm.map_or_else(|| "–".to_string(), fmt_bpm);
                                ui.label(RichText::new(t).font(theme::mono(14.0)).color(TEXT_2));
                            }
                            2 => {
                                let t = item.key.map_or_else(|| "–".to_string(), |k| k.to_string());
                                ui.label(RichText::new(t).font(theme::mono(14.0)).color(TEXT_2));
                            }
                            3 => {
                                let w = ui.available_width();
                                let text = if item.source.is_empty() {
                                    "–"
                                } else {
                                    item.source.as_str()
                                };
                                let g = one_line(ui, text, theme::body(13.0), MUTED, w);
                                ui.label(g).on_hover_text(&item.source);
                            }
                            _ => status_pill(ui, item.status, accent),
                        });
                        ui.add_space(13.0);
                        let hit = Rect::from_min_max(
                            Pos2::new(row.left(), top),
                            Pos2::new(row.right(), row.bottom() + 13.0),
                        );
                        let resp =
                            ui.interact(hit, ui.scope_id().with(("wish", item.id)), Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.has_focus() {
                            widgets::focus_ring(ui, hit, accent);
                        }
                        let label =
                            format!("{} by {}, {}", item.title, item.artist, item.status.label());
                        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, open, &label));
                        if resp.clicked() {
                            view.selected = if open { None } else { Some(item.id) };
                        }
                        if open {
                            row_editor(ui, item, accent, actions);
                            ui.add_space(12.0);
                        }
                    }
                });
        },
    );
}

fn status_pill(ui: &mut Ui, status: Status, accent: egui::Color32) {
    match status {
        Status::Open => {
            widgets::pill(ui, "Open", Tone::Accent, accent);
        }
        Status::Bought => {
            widgets::pill(ui, "Bought", Tone::Neutral, accent);
        }
        Status::Dropped => {
            egui::Frame::new()
                .stroke(egui::Stroke::new(1.0, theme::BORDER_STRONG))
                .corner_radius(CornerRadius::same(255))
                .inner_margin(Margin::symmetric(10, 4))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Dropped")
                            .font(theme::body(13.0))
                            .color(LABEL),
                    );
                });
        }
    }
}

fn row_editor(ui: &mut Ui, item: &WishItem, accent: egui::Color32, actions: &mut Vec<Action>) {
    egui::Frame::new()
        .fill(SURFACE_2)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                ui.label(
                    RichText::new("Status")
                        .font(theme::body(13.0))
                        .color(theme::TEXT_3),
                );
                for s in Status::ALL {
                    if widgets::choice_chip(ui, s.label(), item.status == s, accent).clicked()
                        && item.status != s
                    {
                        actions.push(Action::SetWishStatus(item.id, s));
                    }
                }
                ui.add_space(12.0);
                if widgets::link_button(ui, "Remove from wishlist").clicked() {
                    actions.push(Action::DeleteWish(item.id));
                }
                ui.add_space(12.0);
                ui.label(widgets::muted(format!("Added {}", item.added_on)));
            });
        });
}
