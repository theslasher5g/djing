//! One module per screen, plus helpers shared by several screens.

pub mod bridge;
pub mod calc;
pub mod finder;
pub mod gig;
pub mod home;
pub mod library;
pub mod loudness;
pub mod placeholder;
pub mod planner;
pub mod practice;
pub mod prep;
pub mod report;
pub mod sorter;
pub mod tracklist;
pub mod wishlist;

use std::sync::Arc;

use dj_core::tempo::fmt_bpm;
use dj_core::{Library, Track};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Galley, Pos2, Rect, Role, Sense, Ui, Vec2,
    WidgetInfo,
};

use crate::app::{Action, Page, Shared};
use crate::theme::{self, MUTED, SURFACE_2, TEXT, TEXT_3};
use crate::widgets;

/// Shown on data pages before the first import.
pub fn no_collection(ui: &mut Ui, shared: &Shared<'_>, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(16.0);
            ui.label(
                eframe::egui::RichText::new("No collection imported yet")
                    .font(crate::theme::heading(24.0)),
            );
            ui.label(widgets::muted(
                "Export your collection from rekordbox (File > Export Collection in xml format) and import it on Home.",
            ));
            ui.add_space(4.0);
            if widgets::primary_button(ui, shared.accent, "Go to Home").clicked() {
                actions.push(Action::Go(Page::Home));
            }
            ui.add_space(16.0);
        });
    });
}

/// Lays out text on one line, cut with "…" if wider than `max_width`.
pub fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(10.0));
    ui.painter().layout_job(job)
}

/// "136 · 8A" for a track (dashes for missing values).
pub fn bpm_key(t: &Track) -> String {
    format!(
        "{} · {}",
        t.bpm_valid().map_or_else(|| "–".to_string(), fmt_bpm),
        t.key.map_or_else(|| "–".to_string(), |k| k.to_string())
    )
}

/// Search field with up to `limit` matching tracks below. Returns the TrackID that was clicked.
/// With `autofocus`, the field takes the keyboard focus when nothing else has it.
pub fn track_picker(
    ui: &mut Ui,
    salt: &str,
    query: &mut String,
    lib: &Library,
    accent: Color32,
    limit: usize,
    autofocus: bool,
) -> Option<String> {
    let resp = ui.add(
        egui::TextEdit::singleline(query)
            .id_salt(salt)
            .hint_text("Search title or artist")
            .desired_width(f32::INFINITY)
            .margin(Vec2::new(12.0, 10.0)),
    );
    resp.widget_info(|| WidgetInfo::labeled(Role::SearchInput, true, "Search tracks"));
    // Focus the field when the picker opens (nothing else has focus yet).
    if autofocus && query.is_empty() && ui.memory(|m| m.focused().is_none()) {
        resp.request_focus();
    }

    if query.trim().is_empty() {
        ui.label(widgets::muted(format!(
            "Type part of a title or artist. {} tracks in your collection.",
            widgets::thousands(lib.tracks.len())
        )));
        return None;
    }
    let hits = lib.search(query, limit);
    if hits.is_empty() {
        ui.label(widgets::muted("No track matches."));
        return None;
    }
    let mut picked = None;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for t in hits {
            if track_row(ui, t, accent).clicked() {
                picked = Some(t.id.clone());
            }
        }
    });
    picked
}

/// A clickable search result: title and artist on the left, BPM and key on the right.
fn track_row(ui: &mut Ui, t: &Track, accent: Color32) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 50.0), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(8), SURFACE_2);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let right = bpm_key(t);
    let right_g = ui
        .painter()
        .layout_no_wrap(right.clone(), theme::mono(13.0), TEXT_3);
    let text_w = width - right_g.size().x - 36.0;
    let title = one_line(ui, t.title_or_unknown(), theme::body(15.0), TEXT, text_w);
    let artist = one_line(ui, t.artist_or_unknown(), theme::body(13.0), MUTED, text_w);
    let x = rect.left() + 12.0;
    ui.painter()
        .galley(Pos2::new(x, rect.top() + 7.0), title, TEXT);
    ui.painter()
        .galley(Pos2::new(x, rect.top() + 28.0), artist, MUTED);
    ui.painter().galley(
        Pos2::new(
            rect.right() - 12.0 - right_g.size().x,
            rect.center().y - right_g.size().y / 2.0,
        ),
        right_g,
        TEXT_3,
    );
    if resp.has_focus() {
        widgets::focus_ring(ui, rect, accent);
    }
    let label = format!("{}, {}", t.display_name(), right);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
    resp
}

/// Paints small grip dots (drag handle) centered in `rect`.
pub fn grip(ui: &Ui, rect: Rect, color: Color32) {
    let c = rect.center();
    for dx in [-2.5, 2.5] {
        for dy in [-5.0, 0.0, 5.0] {
            ui.painter()
                .circle_filled(c + Vec2::new(dx, dy), 1.3, color);
        }
    }
}

/// Text centered at `pos` in the label color, mono 12 px (chart axis labels).
pub fn axis_label(ui: &Ui, pos: Pos2, align: Align2, text: &str, color: Color32) {
    ui.painter()
        .text(pos, align, text, theme::mono(12.0), color);
}

/// Legend entry: a small drawn sample, then the label (right-to-left layout, so label first).
pub fn legend(ui: &mut Ui, label: &str, sample: impl FnOnce(&egui::Painter, Rect)) {
    ui.label(
        egui::RichText::new(label)
            .font(theme::body(13.0))
            .color(TEXT_3),
    );
    let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 12.0), Sense::hover());
    sample(ui.painter(), rect);
}

/// Playlist chooser ("Gigs / Club Night · 11 tracks"). Returns the full path that was picked.
pub fn playlist_combo(
    ui: &mut Ui,
    salt: &str,
    lib: &Library,
    current: Option<&str>,
    width: f32,
) -> Option<String> {
    let text = current.map_or_else(
        || "Choose a playlist".to_string(),
        |p| {
            let n = lib.playlist(p).map_or(0, |p| p.track_ids.len());
            format!("{p} · {n} tracks")
        },
    );
    let mut chosen = None;
    let resp = egui::ComboBox::from_id_salt(salt)
        .selected_text(text)
        .width(width)
        .show_ui(ui, |ui| {
            for p in &lib.playlists {
                let path = p.full_path();
                let label = format!("{path} · {} tracks", p.track_ids.len());
                if ui
                    .selectable_label(current == Some(path.as_str()), label)
                    .clicked()
                {
                    chosen = Some(path);
                }
            }
        });
    resp.response
        .widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, "Playlist"));
    chosen
}

/// The first playlist with tracks, used as a starting point.
pub fn first_playlist(lib: &Library) -> Option<String> {
    lib.playlists
        .iter()
        .find(|p| !p.track_ids.is_empty())
        .map(|p| p.full_path())
}
