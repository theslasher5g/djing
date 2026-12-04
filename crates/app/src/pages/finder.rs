//! Track Finder: current track with options on the left, ranked next tracks on the right.

use std::collections::HashMap;

use dj_core::camelot::Transition;
use dj_core::finder::{self, FinderOptions, Suggestion};
use dj_core::tempo::fmt_bpm;
use eframe::egui::{self, Margin, RichText, Sense, Ui, Vec2};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER, DIVIDER, TEXT, TEXT_2, TEXT_3, WARNING};
use crate::widgets::{self, Col};

use super::{no_collection, track_picker};

const RESULTS: usize = 30;

/// Inputs that decide the result list; results are cached until one changes.
#[derive(Clone, PartialEq)]
struct Key {
    current: String,
    tolerance: u64,
    half_double: bool,
    same_genre: bool,
    generation: u64,
}

/// UI state of the Track Finder.
pub struct FinderView {
    pub current: Option<String>,
    pub tolerance: f64,
    pub half_double: bool,
    pub same_genre: bool,
    pub picking: bool,
    pub query: String,
    /// TrackID of the result whose note editor is open.
    pub open: Option<String>,
    pub note_text: String,
    pub note_rating: Option<u8>,
    cache: Option<(Key, Vec<Suggestion>)>,
}

impl Default for FinderView {
    fn default() -> Self {
        Self {
            current: None,
            tolerance: 4.0,
            half_double: true,
            same_genre: false,
            picking: false,
            query: String::new(),
            open: None,
            note_text: String::new(),
            note_rating: None,
            cache: None,
        }
    }
}

impl FinderView {
    /// Makes `id` the current track and closes the picker.
    pub fn set_current(&mut self, id: String) {
        self.current = Some(id);
        self.picking = false;
        self.query.clear();
        self.open = None;
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut FinderView, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else {
        no_collection(ui, shared, actions);
        return;
    };
    let lib = &data.lib;
    // A track that left the export (after a re-import) is dropped.
    if view
        .current
        .as_ref()
        .is_some_and(|id| lib.track(id).is_none())
    {
        view.current = None;
    }
    let current = view.current.as_ref().and_then(|id| lib.track(id));

    // Results, recomputed only when an input changes.
    let results: Vec<Suggestion> = match current {
        Some(cur) => {
            let key = Key {
                current: cur.id.clone(),
                tolerance: (view.tolerance * 100.0).round() as u64,
                half_double: view.half_double,
                same_genre: view.same_genre,
                generation: shared.generation,
            };
            match &view.cache {
                Some((k, r)) if *k == key => r.clone(),
                _ => {
                    let ratings: HashMap<String, u8> = shared
                        .user
                        .notes
                        .iter()
                        .filter(|n| n.from_id == cur.id)
                        .filter_map(|n| n.rating.map(|r| (n.to_id.clone(), r)))
                        .collect();
                    let opts = FinderOptions {
                        tolerance_pct: view.tolerance,
                        half_double: view.half_double,
                        same_genre: view.same_genre,
                        limit: RESULTS,
                    };
                    let r = finder::suggest(lib, cur, &opts, &ratings);
                    view.cache = Some((key, r.clone()));
                    r
                }
            }
        }
        None => Vec::new(),
    };

    widgets::grid(ui, 2, 300.0, 24.0, |ui, i| {
        if i == 0 {
            current_card(ui, shared, view);
        } else {
            results_card(ui, shared, view, &results, actions);
        }
    });
}

fn current_card(ui: &mut Ui, shared: &Shared<'_>, view: &mut FinderView) {
    let Some(data) = shared.data else { return };
    let lib = &data.lib;
    let current = view.current.as_ref().and_then(|id| lib.track(id)).cloned();
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 22.0;
        widgets::section_label(ui, "Current track");
        match &current {
            Some(t) => {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.add(
                        egui::Label::new(
                            RichText::new(t.title_or_unknown())
                                .font(theme::heading(28.0))
                                .color(TEXT),
                        )
                        .wrap(),
                    );
                    ui.label(
                        RichText::new(t.artist_or_unknown())
                            .font(theme::body(15.0))
                            .color(TEXT_3),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                    let bpm = t
                        .bpm_valid()
                        .map_or_else(|| "No BPM".to_string(), |b| format!("{} BPM", fmt_bpm(b)));
                    widgets::chip(ui, &bpm, false, shared.accent);
                    let key = t
                        .key
                        .map_or_else(|| "No key".to_string(), |k| k.to_string());
                    widgets::chip(ui, &key, t.key.is_some(), shared.accent);
                    if let Some(e) = shared.user.energies.get(&t.id) {
                        widgets::chip(ui, &format!("Energy {e}"), false, shared.accent);
                    }
                });
            }
            None => {
                ui.label(
                    RichText::new("Pick a track to start")
                        .font(theme::heading(24.0))
                        .color(TEXT),
                );
            }
        }
        widgets::divider(ui, BORDER);
        let text = format!("{} %", fmt_tolerance(view.tolerance));
        widgets::slider(
            ui,
            &mut view.tolerance,
            1.0,
            10.0,
            0.5,
            "BPM tolerance",
            &text,
            shared.accent,
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            widgets::checkbox(
                ui,
                &mut view.half_double,
                "Include half-time and double-time",
                shared.accent,
            );
            widgets::checkbox(ui, &mut view.same_genre, "Same genre only", shared.accent);
        });

        if current.is_none() || view.picking {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                if let Some(id) = track_picker(
                    ui,
                    "finder-pick",
                    &mut view.query,
                    lib,
                    shared.accent,
                    8,
                    true,
                ) {
                    view.set_current(id);
                }
                if current.is_some() && widgets::link_button(ui, "Cancel").clicked() {
                    view.picking = false;
                    view.query.clear();
                }
            });
        } else {
            let full = ui.available_width();
            ui.scope(|ui| {
                ui.spacing_mut().button_padding = Vec2::new(16.0, 10.0);
                let resp = ui.add_sized(
                    [full, 40.0],
                    egui::Button::new(
                        RichText::new("Choose another track")
                            .font(theme::medium(14.0))
                            .color(theme::ON_ACCENT),
                    )
                    .fill(shared.accent)
                    .stroke(egui::Stroke::NONE)
                    .corner_radius(egui::CornerRadius::same(8)),
                );
                if resp.clicked() {
                    view.picking = true;
                }
            });
        }
    });
}

fn fmt_tolerance(t: f64) -> String {
    if (t - t.round()).abs() < 0.01 {
        format!("{t:.0}")
    } else {
        format!("{t:.1}")
    }
}

fn results_card(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut FinderView,
    results: &[Suggestion],
    actions: &mut Vec<Action>,
) {
    let Some(data) = shared.data else { return };
    let lib = &data.lib;
    let current = view.current.as_ref().and_then(|id| lib.track(id));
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
            egui::ScrollArea::horizontal()
                .id_salt("finder-results")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    // Narrower than the mock-up's minimum so the table fits next to the settings at
                    // 1360 px; below that it scrolls sideways.
                    let width = ui.available_width().max(440.0);
                    ui.set_width(width);
                    let cols = widgets::col_widths(
                        width,
                        &[Col::Fr(2.0), Col::Px(64.0), Col::Px(56.0), Col::Fr(1.4)],
                        16.0,
                    );
                    ui.add_space(14.0);
                    widgets::table_row(ui, &cols, 16.0, |ui, c| {
                        let h = ["Next track", "BPM", "Key", "Match"][c];
                        ui.label(widgets::table_header_text(h));
                    });
                    ui.add_space(14.0);
                    widgets::divider(ui, BORDER);

                    let Some(cur) = current else {
                        widgets::empty_state(
                            ui,
                            "No track picked yet",
                            "Search for a track on the left to see what fits after it.",
                        );
                        return;
                    };
                    if cur.bpm_valid().is_none() {
                        widgets::empty_state(
                            ui,
                            "This track has no BPM",
                            "Analyze it in rekordbox and export again, or pick another track.",
                        );
                        return;
                    }
                    if results.is_empty() {
                        widgets::empty_state(
                            ui,
                            "No matching tracks",
                            "Raise the BPM tolerance or turn off \"Same genre only\".",
                        );
                        return;
                    }
                    for (i, s) in results.iter().enumerate() {
                        let Some(t) = lib.track(&s.track_id) else {
                            continue;
                        };
                        let note = shared.user.note(&cur.id, &t.id);
                        let open = view.open.as_deref() == Some(t.id.as_str());
                        ui.add_space(13.0);
                        widgets::table_row(ui, &cols, 16.0, |ui, c| match c {
                            0 => {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    let title = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(t.title_or_unknown())
                                                    .font(theme::body(15.0))
                                                    .color(TEXT),
                                            )
                                            .wrap()
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_text(format!(
                                            "{} · click for notes and actions",
                                            t.display_name()
                                        ));
                                    if title.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if title.clicked() {
                                        if open {
                                            view.open = None;
                                        } else {
                                            view.open = Some(t.id.clone());
                                            view.note_text =
                                                note.map(|n| n.text.clone()).unwrap_or_default();
                                            view.note_rating = note.and_then(|n| n.rating);
                                        }
                                    }
                                    ui.add(egui::Label::new(widgets::muted(&s.reason)).wrap());
                                    if let Some(n) = note {
                                        ui.add(
                                            egui::Label::new(widgets::muted(note_line(n))).wrap(),
                                        );
                                    }
                                });
                            }
                            1 => {
                                let b = t.bpm_valid().map_or_else(|| "–".to_string(), fmt_bpm);
                                ui.label(RichText::new(b).font(theme::mono(14.0)).color(TEXT_2));
                            }
                            2 => {
                                let k = t.key.map_or_else(|| "–".to_string(), |k| k.to_string());
                                let color = if s.transition == Some(Transition::Clash) {
                                    WARNING
                                } else {
                                    TEXT_2
                                };
                                ui.label(RichText::new(k).font(theme::mono(14.0)).color(color));
                            }
                            _ => match_bar(ui, s.score, shared.accent),
                        });
                        if open {
                            ui.add_space(12.0);
                            note_editor(ui, shared, view, &cur.id, &t.id, note.is_some(), actions);
                        }
                        ui.add_space(13.0);
                        if i + 1 < results.len() {
                            widgets::divider(ui, DIVIDER);
                        }
                    }
                });
            if current.is_some() && !results.is_empty() {
                ui.add_space(12.0);
                ui.label(widgets::muted(
                    "Click a track to add a transition note, play it next or add it to your set.",
                ));
            }
        },
    );
}

fn note_line(n: &dj_core::db::TransitionNote) -> String {
    let mut s = String::from("Your note");
    if let Some(r) = n.rating {
        s.push_str(&format!(" · {r}/5"));
    }
    s.push_str(&format!(" · {}", n.noted_on));
    if !n.text.is_empty() {
        s.push_str(&format!(" · \"{}\"", n.text));
    }
    s
}

fn match_bar(ui: &mut Ui, score: u8, accent: egui::Color32) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::hover());
    let bar_w = (w - 38.0).max(20.0);
    let bar = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 3.0),
        Vec2::new(bar_w, 6.0),
    );
    let p = ui.painter();
    p.rect_filled(bar, egui::CornerRadius::same(3), BORDER);
    let f = f32::from(score.min(100)) / 100.0;
    p.rect_filled(
        egui::Rect::from_min_size(bar.min, Vec2::new(bar_w * f, 6.0)),
        egui::CornerRadius::same(3),
        accent,
    );
    p.text(
        egui::pos2(rect.right(), rect.center().y),
        egui::Align2::RIGHT_CENTER,
        score.to_string(),
        theme::mono(14.0),
        TEXT,
    );
    let label = format!("Match {score} of 100");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, &label));
}

#[allow(clippy::too_many_arguments)]
fn note_editor(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut FinderView,
    from: &str,
    to: &str,
    has_note: bool,
    actions: &mut Vec<Action>,
) {
    egui::Frame::new()
        .fill(theme::SURFACE_2)
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            widgets::field(ui, "Transition note", |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut view.note_text)
                        .id_salt(("note", to))
                        .hint_text("What works when you mix these two? For example: long blend over the break.")
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .margin(Vec2::new(12.0, 10.0)),
                )
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new("Rating").font(theme::body(13.0)).color(TEXT_3));
                for r in 1..=5u8 {
                    let selected = view.note_rating == Some(r);
                    if widgets::choice_chip(ui, &r.to_string(), selected, shared.accent).clicked() {
                        view.note_rating = if selected { None } else { Some(r) };
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if widgets::primary_button(ui, shared.accent, "Save note").clicked() {
                    actions.push(Action::SaveNote {
                        from: from.to_string(),
                        to: to.to_string(),
                        text: view.note_text.clone(),
                        rating: view.note_rating,
                    });
                }
                if has_note && widgets::tertiary_button(ui, "Delete note").clicked() {
                    actions.push(Action::DeleteNote {
                        from: from.to_string(),
                        to: to.to_string(),
                    });
                    view.note_text.clear();
                    view.note_rating = None;
                }
                if widgets::secondary_button(ui, shared.accent, "Play next").clicked() {
                    view.set_current(to.to_string());
                }
                if widgets::tertiary_button(ui, "Add to set").clicked() {
                    actions.push(Action::AddToSet(to.to_string()));
                }
            });
        });
}
