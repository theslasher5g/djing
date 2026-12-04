//! Library Check: six tiles, findings table with "Ignore", CSV export.

use dj_core::check::{Issue, IssueGroup, IssueKind};
use eframe::egui::{self, Align, Layout, Margin, RichText, Ui, Vec2};

use crate::app::{Action, PAGE_ROWS, Shared, ViewState};
use crate::theme::{self, BORDER, DIVIDER, TEXT, TEXT_2};
use crate::widgets::{self, Tone};

use super::no_collection;

/// Column layout from the mock-up: 1.6fr, 170 px, 2fr, 90 px with 16 px gaps.
const PILL_W: f32 = 170.0;
const ACTION_W: f32 = 90.0;
const GAP: f32 = 16.0;
const MIN_TABLE_W: f32 = 640.0;

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut ViewState, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else {
        no_collection(ui, shared, actions);
        return;
    };
    let report = &data.check;

    // Tiles. Without a filter the group with the most findings is highlighted.
    let busiest = IssueGroup::ALL
        .into_iter()
        .max_by_key(|g| report.group_count(*g))
        .filter(|g| report.group_count(*g) > 0);
    widgets::grid(ui, IssueGroup::ALL.len(), 170.0, 16.0, |ui, i| {
        let g = IssueGroup::ALL[i];
        let n = report.group_count(g);
        let selected = view.lib_group == Some(g);
        let tone = if g.is_warning() && n > 0 {
            Tone::Warning
        } else if selected || (view.lib_group.is_none() && busiest == Some(g)) {
            Tone::Accent
        } else {
            Tone::Neutral
        };
        let resp = widgets::stat_tile(
            ui,
            g.label(),
            &widgets::thousands(n),
            tone,
            selected,
            shared.accent,
            true,
        )
        .on_hover_text("Show only these findings");
        if resp.clicked() {
            view.lib_group = if selected { None } else { Some(g) };
            view.lib_limit = PAGE_ROWS;
        }
    });

    // Options.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 20.0;
        let mut check_files = view.lib_check_files;
        if ui
            .checkbox(
                &mut check_files,
                "Check that files exist at their saved path",
            )
            .changed()
        {
            view.lib_check_files = check_files;
            actions.push(Action::Reload);
        }
        let ignored = report.ignored_count();
        ui.checkbox(
            &mut view.lib_show_ignored,
            format!("Show ignored findings ({ignored})"),
        );
        if let Some(g) = view.lib_group {
            ui.label(RichText::new(format!("Filter: {}", g.label())).color(theme::TEXT_3));
            if widgets::link_button(ui, "Show all").clicked() {
                view.lib_group = None;
            }
        }
    });

    let rows: Vec<&Issue> = report
        .issues
        .iter()
        .filter(|i| view.lib_show_ignored || !i.ignored)
        .filter(|i| view.lib_group.is_none_or(|g| i.kind.group() == g))
        .collect();

    widgets::card_with(
        ui,
        BORDER,
        Margin {
            left: 24,
            right: 24,
            top: 8,
            bottom: 20,
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::horizontal()
                .id_salt("findings")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let width = ui.available_width().max(MIN_TABLE_W);
                    ui.set_min_width(width);
                    let flex = width - PILL_W - ACTION_W - 3.0 * GAP;
                    let cols = [flex * 1.6 / 3.6, PILL_W, flex * 2.0 / 3.6, ACTION_W];

                    ui.add_space(14.0);
                    row(ui, &cols, |ui, c| match c {
                        0 => {
                            ui.label(widgets::table_header_text("Track"));
                        }
                        1 => {
                            ui.label(widgets::table_header_text("Problem"));
                        }
                        2 => {
                            ui.label(widgets::table_header_text("Detail"));
                        }
                        _ => {}
                    });
                    ui.add_space(14.0);
                    widgets::divider(ui, BORDER);

                    if rows.is_empty() {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("Nothing to fix here").font(theme::heading(22.0)),
                            );
                            ui.label(widgets::muted(if view.lib_group.is_some() {
                                "No findings in this group."
                            } else {
                                "Your collection passed every check."
                            }));
                        });
                        ui.add_space(24.0);
                    }
                    for issue in rows.iter().take(view.lib_limit) {
                        ui.add_space(13.0);
                        finding_row(ui, &cols, issue, shared, actions);
                        ui.add_space(13.0);
                        widgets::divider(ui, DIVIDER);
                    }
                });

            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                let shown = rows.len().min(view.lib_limit);
                ui.label(widgets::muted(format!(
                    "Showing {} of {} findings",
                    widgets::thousands(shown),
                    widgets::thousands(rows.len())
                )));
                if rows.len() > view.lib_limit && widgets::link_button(ui, "Show more").clicked() {
                    view.lib_limit += PAGE_ROWS;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::primary_button(ui, shared.accent, "Export list as CSV").clicked() {
                        actions.push(Action::ExportCsv);
                    }
                });
            });
        },
    );
}

/// Lays out one table row with fixed column widths.
fn row(ui: &mut Ui, cols: &[f32; 4], mut cell: impl FnMut(&mut Ui, usize)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (i, w) in cols.iter().enumerate() {
            let layout = if i == 3 {
                Layout::right_to_left(Align::Center)
            } else {
                Layout::top_down(Align::Min)
            };
            ui.allocate_ui_with_layout(Vec2::new(*w, 0.0), layout, |ui| {
                ui.set_width(*w);
                ui.spacing_mut().item_spacing.y = 2.0;
                cell(ui, i);
            });
        }
    });
}

fn finding_row(
    ui: &mut Ui,
    cols: &[f32; 4],
    issue: &Issue,
    shared: &Shared<'_>,
    actions: &mut Vec<Action>,
) {
    let dim = |c: egui::Color32| {
        if issue.ignored {
            c.gamma_multiply(0.55)
        } else {
            c
        }
    };
    row(ui, cols, |ui, c| match c {
        0 => {
            let title = if issue.title.is_empty() {
                "(untitled)"
            } else {
                &issue.title
            };
            ui.add(
                egui::Label::new(
                    RichText::new(title)
                        .font(theme::body(15.0))
                        .color(dim(TEXT)),
                )
                .wrap(),
            );
            let artist = if issue.artist.is_empty() {
                "(unknown artist)"
            } else {
                &issue.artist
            };
            ui.add(egui::Label::new(widgets::muted(artist)).wrap());
        }
        1 => {
            let tone = match issue.kind {
                IssueKind::Duplicate => Tone::Accent,
                IssueKind::FileMissing => Tone::Warning,
                _ => Tone::Neutral,
            };
            widgets::pill(ui, issue.label, tone, shared.accent);
        }
        2 => {
            ui.add(
                egui::Label::new(
                    RichText::new(&issue.detail)
                        .font(theme::body(14.0))
                        .color(dim(TEXT_2)),
                )
                .wrap(),
            );
            if issue.ignored {
                ui.label(widgets::muted("Ignored"));
            }
        }
        _ => {
            if issue.ignored {
                if widgets::link_button(ui, "Restore")
                    .on_hover_text("Show this finding again")
                    .clicked()
                {
                    actions.push(Action::Restore(issue.kind, issue.track_id.clone()));
                }
            } else if widgets::link_button(ui, "Ignore")
                .on_hover_text("Hide this finding for this track. Saved in dj.db.")
                .clicked()
            {
                actions.push(Action::Ignore(issue.kind, issue.track_id.clone()));
            }
        }
    });
}
