//! Track Prep: progress, filter chips, cue status per track.

use dj_core::prep::{CueRole, TrackPrep};
use eframe::egui::{self, Align, Layout, Margin, RichText, Ui, Vec2};

use crate::app::{Action, PAGE_ROWS, PrepFilter, Shared, ViewState};
use crate::theme::{self, BORDER, DIVIDER, TEXT_2, TEXT_3};
use crate::widgets;

use super::no_collection;

/// Columns from the mock-up: 1.6fr, 4 × 64 px, 70 px with 12 px gaps.
const DOT_W: f32 = 64.0;
const DONE_W: f32 = 70.0;
const GAP: f32 = 12.0;
const MIN_TABLE_W: f32 = 600.0;

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut ViewState, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else {
        no_collection(ui, shared, actions);
        return;
    };
    let r = &data.prep;

    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            widgets::section_label(ui, "Collection progress");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} of {} tracks fully prepared · {:.0} %",
                        widgets::thousands(r.complete),
                        widgets::thousands(r.total),
                        r.progress * 100.0
                    ))
                    .font(theme::mono(14.0))
                    .color(TEXT_2),
                );
            });
        });
        widgets::progress_bar(
            ui,
            r.progress as f32,
            8.0,
            shared.accent,
            "Share of fully prepared tracks",
        );
        let roles: Vec<String> = r
            .per_role
            .iter()
            .map(|(_, label, n)| format!("{label} {}", widgets::thousands(*n)))
            .collect();
        ui.label(widgets::muted(format!(
            "Cues set per role: {} · {:.0} % of all cue roles set",
            roles.join(" · "),
            r.role_progress * 100.0
        )));
    });

    let incomplete = r.total - r.complete;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        for (filter, label, n) in [
            (PrepFilter::Incomplete, "Incomplete", incomplete),
            (PrepFilter::All, "All", r.total),
            (PrepFilter::Complete, "Complete", r.complete),
        ] {
            let text = format!("{label} {}", widgets::thousands(n));
            if widgets::filter_chip(ui, &text, view.prep_filter == filter, shared.accent).clicked()
            {
                view.prep_filter = filter;
                view.prep_limit = PAGE_ROWS;
            }
        }
        let search = ui.add(
            egui::TextEdit::singleline(&mut view.prep_search)
                .hint_text("Search title or artist")
                .desired_width(220.0)
                .margin(Vec2::new(12.0, 8.0)),
        );
        search.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::SearchInput, true, "Search title or artist")
        });
        if search.changed() {
            view.prep_limit = PAGE_ROWS;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new("Missing")
                    .font(theme::body(13.0))
                    .color(TEXT_3),
            );
            widgets::status_dot(ui, false, shared.accent, "Legend: missing");
            ui.add_space(8.0);
            ui.label(
                RichText::new("Cue set")
                    .font(theme::body(13.0))
                    .color(TEXT_3),
            );
            widgets::status_dot(ui, true, shared.accent, "Legend: cue set");
        });
    });

    let needle = view.prep_search.trim().to_lowercase();
    let mut rows: Vec<&TrackPrep> = r
        .tracks
        .iter()
        .filter(|t| match view.prep_filter {
            PrepFilter::Incomplete => !t.is_complete(),
            PrepFilter::All => true,
            PrepFilter::Complete => t.is_complete(),
        })
        .filter(|t| {
            needle.is_empty()
                || t.title.to_lowercase().contains(&needle)
                || t.artist.to_lowercase().contains(&needle)
        })
        .collect();
    // Almost finished tracks first: that is where a few cues help most.
    rows.sort_by_key(|t| std::cmp::Reverse(t.done));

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
            .id_salt("prep-table")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let width = ui.available_width().max(MIN_TABLE_W);
                ui.set_min_width(width);
                let track_w = width - 4.0 * DOT_W - DONE_W - 5.0 * GAP;

                ui.add_space(14.0);
                row(ui, track_w, |ui, c| {
                    let text = match c {
                        0 => "Track",
                        1 => "Intro",
                        2 => "Break",
                        3 => "Drop",
                        4 => "Outro",
                        _ => "Done",
                    };
                    ui.label(widgets::table_header_text(text));
                });
                ui.add_space(14.0);
                widgets::divider(ui, BORDER);

                if rows.is_empty() {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        let (title, text) = match view.prep_filter {
                            PrepFilter::Incomplete if needle.is_empty() => {
                                ("All tracks prepared", "Every track has intro, break, drop and outro cues.")
                            }
                            PrepFilter::Complete if needle.is_empty() => {
                                ("No track fully prepared yet", "Set intro, break, drop and outro cues in rekordbox, then export again.")
                            }
                            _ => ("No tracks match", "Try another search or filter."),
                        };
                        ui.label(RichText::new(title).font(theme::heading(22.0)));
                        ui.label(widgets::muted(text));
                    });
                    ui.add_space(24.0);
                }
                for t in rows.iter().take(view.prep_limit) {
                    ui.add_space(13.0);
                    row(ui, track_w, |ui, c| match c {
                        0 => {
                            ui.horizontal_wrapped(|ui| {
                                let title = if t.title.is_empty() { "(untitled)" } else { &t.title };
                                ui.label(RichText::new(title).font(theme::body(14.0)).color(theme::TEXT));
                                if !t.artist.is_empty() {
                                    ui.label(widgets::muted(&t.artist));
                                }
                            });
                        }
                        1..=4 => {
                            let role = CueRole::ALL[c - 1];
                            let on = t.has(role);
                            let label = format!("{} {}", role.label(), if on { "set" } else { "missing" });
                            widgets::status_dot(ui, on, shared.accent, &label);
                        }
                        _ => {
                            ui.label(RichText::new(format!("{} / 4", t.done)).font(theme::mono(14.0)).color(TEXT_2));
                        }
                    });
                    ui.add_space(13.0);
                    widgets::divider(ui, DIVIDER);
                }
            });
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.label(widgets::muted(format!(
                    "Showing {} of {} tracks",
                    widgets::thousands(rows.len().min(view.prep_limit)),
                    widgets::thousands(rows.len())
                )));
                if rows.len() > view.prep_limit && widgets::link_button(ui, "Show more").clicked() {
                    view.prep_limit += PAGE_ROWS;
                }
            });
        },
    );
}

fn row(ui: &mut Ui, track_w: f32, mut cell: impl FnMut(&mut Ui, usize)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for c in 0..6 {
            let w = match c {
                0 => track_w,
                5 => DONE_W,
                _ => DOT_W,
            };
            ui.allocate_ui_with_layout(
                Vec2::new(w, 0.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(w);
                    cell(ui, c);
                },
            );
        }
    });
}
