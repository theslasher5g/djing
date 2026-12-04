//! Home: import, collection tiles, backup reminder, quick links, accent color.

use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, Pos2, RichText, Role, Sense, Stroke, Ui, Vec2, WidgetInfo,
};

use crate::app::{Action, Page, Shared, ViewState};
use crate::theme::{self, TEXT, TEXT_3, WARNING};
use crate::widgets::{self, Tone};

/// A card on Home, drawn later inside the responsive grid.
type CardFn<'a> = Box<dyn FnOnce(&mut Ui, &mut Vec<Action>) + 'a>;

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut ViewState, actions: &mut Vec<Action>) {
    dropzone(ui, shared, view, actions);
    tiles(ui, shared);

    let mut cards: Vec<CardFn<'_>> = vec![
        Box::new(|ui, a| backup_card(ui, shared, a)),
        Box::new(|ui, a| quick_links(ui, shared, a)),
        Box::new(|ui, a| accent_card(ui, shared, a)),
    ];
    if let Some(d) = shared.data
        && !d.summary.warnings.is_empty()
    {
        cards.push(Box::new(|ui, _| import_notes(ui, &d.summary.warnings)));
    }
    let mut cards: Vec<Option<_>> = cards.into_iter().map(Some).collect();
    let n = cards.len();
    widgets::grid(ui, n, 320.0, 24.0, |ui, i| {
        if let Some(card) = cards[i].take() {
            card(ui, actions);
        }
    });
}

fn dropzone(ui: &mut Ui, shared: &Shared<'_>, view: &mut ViewState, actions: &mut Vec<Action>) {
    let border = if shared.files_hovered {
        shared.accent
    } else {
        theme::BORDER_STRONG
    };
    widgets::dashed_frame(ui, border, |ui| {
        let title = if shared.files_hovered {
            "Drop to import"
        } else {
            "Drop your rekordbox XML here"
        };
        ui.label(RichText::new(title).font(theme::heading(24.0)).color(TEXT));
        ui.label(widgets::muted(
            "The file is read on this computer and never changed. Nothing leaves your laptop.",
        ));
        ui.add_enabled_ui(shared.busy.is_none(), |ui| {
            if widgets::primary_button(ui, shared.accent, "Choose file").clicked() {
                actions.push(Action::ChooseFile);
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let field_w = (ui.available_width() - 150.0).clamp(200.0, 560.0);
            let pad = ((ui.available_width() - field_w - 150.0) / 2.0).max(0.0);
            ui.add_space(pad);
            let field = ui.add(
                egui::TextEdit::singleline(&mut view.path_input)
                    .hint_text("…or paste the full path to the XML file")
                    .desired_width(field_w)
                    .margin(Vec2::new(12.0, 11.0)),
            );
            field.widget_info(|| {
                WidgetInfo::labeled(Role::TextInput, true, "Path to the rekordbox XML file")
            });
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui
                .add_enabled_ui(shared.busy.is_none(), |ui| {
                    widgets::tertiary_button(ui, "Import path").clicked()
                })
                .inner;
            let path = view.path_input.trim().trim_matches('"').to_string();
            if (enter || clicked) && !path.is_empty() {
                actions.push(Action::Import(PathBuf::from(path)));
            }
        });

        if let Some(last) = shared.last_import {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(widgets::muted(format!(
                    "Current export: {} · {} tracks · imported {}",
                    last.path,
                    widgets::thousands(usize::try_from(last.tracks).unwrap_or(0)),
                    last.at
                )));
                ui.add_enabled_ui(shared.busy.is_none(), |ui| {
                    if widgets::link_button(ui, "Read again").clicked() {
                        actions.push(Action::Reload);
                    }
                });
            });
        }
    });
}

fn tiles(ui: &mut Ui, shared: &Shared<'_>) {
    let s = shared.data.map(|d| &d.summary);
    let dash = "–".to_string();
    let bpm_range = s
        .and_then(|s| Some(format!("{:.0}–{:.0}", s.bpm_min?, s.bpm_max?)))
        .unwrap_or_else(|| dash.clone());
    let values = [
        (
            "Tracks",
            s.map_or(dash.clone(), |s| widgets::thousands(s.tracks)),
            Tone::Neutral,
        ),
        (
            "Playlists",
            s.map_or(dash.clone(), |s| widgets::thousands(s.playlists)),
            Tone::Neutral,
        ),
        ("BPM range", bpm_range, Tone::Neutral),
        (
            "Most common key",
            s.and_then(|s| s.most_common_key.clone()).unwrap_or(dash),
            Tone::Accent,
        ),
    ];
    widgets::grid(ui, values.len(), 170.0, 16.0, |ui, i| {
        let (label, value, tone) = &values[i];
        let tone = if shared.data.is_none() {
            Tone::Neutral
        } else {
            *tone
        };
        widgets::stat_tile(ui, label, value, tone, false, shared.accent, false);
    });
}

fn backup_card(ui: &mut Ui, shared: &Shared<'_>, actions: &mut Vec<Action>) {
    let overdue = shared.backup.is_none_or(|b| b.overdue);
    let border = if overdue { WARNING } else { theme::BORDER };
    widgets::card_with(ui, border, egui::Margin::same(24), |ui| {
        ui.horizontal(|ui| {
            widgets::section_label(ui, "Backup reminder");
            if overdue {
                widgets::pill(ui, "Backup due", Tone::Warning, shared.accent);
            }
        });
        let (headline, hint, share) = match shared.backup {
            Some(b) => (b.headline(), b.hint(), b.used_share() as f32),
            None => ("Backup status unknown".to_string(), String::new(), 1.0),
        };
        ui.label(RichText::new(headline).font(theme::body(16.0)).color(TEXT));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let color = if overdue { WARNING } else { shared.accent };
            widgets::progress_bar(ui, share, 6.0, color, "Days since the last backup");
            ui.label(widgets::muted(hint));
        });
        if widgets::secondary_button(ui, shared.accent, "I made a backup today").clicked() {
            actions.push(Action::ConfirmBackup);
        }
    });
}

fn quick_links(ui: &mut Ui, shared: &Shared<'_>, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Start here");
        ui.spacing_mut().item_spacing.y = 10.0;
        for (text, page) in [
            ("Find the next track", Page::Finder),
            ("Plan a set", Page::Planner),
            ("Check my library", Page::Library),
            ("Check a recording", Page::Loudness),
        ] {
            if widgets::quick_link(ui, text, shared.accent).clicked() {
                actions.push(Action::Go(page));
            }
        }
    });
}

fn accent_card(ui: &mut Ui, shared: &Shared<'_>, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Appearance");
        ui.label(
            RichText::new("Accent color")
                .font(theme::body(16.0))
                .color(TEXT),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            for (hex, name) in dj_core::db::ACCENTS {
                let selected = hex.eq_ignore_ascii_case(shared.accent_hex);
                if swatch(ui, theme::parse_hex(hex), name, selected).clicked() && !selected {
                    actions.push(Action::SetAccent(hex.to_string()));
                }
            }
        });
        ui.label(widgets::muted(
            "Saved on this computer and used on every screen.",
        ));
    });
}

/// Round color button with its name below; the selected one has a ring and says so.
fn swatch(ui: &mut Ui, color: Color32, name: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(56.0, 62.0), Sense::click());
    let center = Pos2::new(rect.center().x, rect.top() + 18.0);
    if selected {
        ui.painter()
            .circle_stroke(center, 17.0, Stroke::new(2.0, TEXT));
    }
    ui.painter().circle_filled(center, 13.0, color);
    let label = if selected {
        format!("{name} ✔")
    } else {
        name.to_string()
    };
    ui.painter().text(
        Pos2::new(rect.center().x, rect.bottom() - 6.0),
        Align2::CENTER_BOTTOM,
        &label,
        theme::body(12.0),
        if selected { TEXT } else { TEXT_3 },
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(8),
            Stroke::new(2.0, color),
            egui::StrokeKind::Outside,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.widget_info(|| {
        WidgetInfo::selected(Role::RadioButton, true, selected, format!("Accent {name}"))
    });
    resp
}

fn import_notes(ui: &mut Ui, warnings: &[String]) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Notes from the last import");
        ui.spacing_mut().item_spacing.y = 8.0;
        for w in warnings.iter().take(8) {
            ui.add(
                egui::Label::new(
                    RichText::new(w)
                        .font(theme::body(14.0))
                        .color(theme::TEXT_2),
                )
                .wrap(),
            );
        }
        if warnings.len() > 8 {
            ui.label(widgets::muted(format!("…and {} more", warnings.len() - 8)));
        }
    });
}
