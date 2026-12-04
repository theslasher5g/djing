//! Set Report: summary, BPM curve, key order and most played tracks of a playlist.

use dj_core::report::{self, SetReport};
use dj_core::tempo::fmt_bpm;
use dj_core::{Library, Track};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Pos2, Rect, RichText, Role, Sense, Shape, Stroke, Ui,
    Vec2, WidgetInfo,
};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER, LABEL, TEXT, TEXT_2, TEXT_3};
use crate::widgets::{self, Col};

use super::{axis_label, first_playlist, no_collection, one_line, playlist_combo};

/// UI state of the Set Report.
#[derive(Default)]
pub struct ReportView {
    /// Full path of the playlist.
    pub playlist: Option<String>,
    /// Report for (playlist, data generation).
    cache: Option<(String, u64, SetReport)>,
}

impl ReportView {
    pub fn choose(&mut self, path: String) {
        self.playlist = Some(path);
        self.cache = None;
    }

    /// The report for the chosen playlist, computed once per data change.
    fn report(&mut self, lib: &Library, shared: &Shared<'_>) -> Option<&SetReport> {
        let path = self.playlist.clone()?;
        let fresh = matches!(&self.cache, Some((p, g, _)) if *p == path && *g == shared.generation);
        if !fresh {
            let pl = lib.playlist(&path)?;
            let tracks: Vec<&Track> = lib.playlist_tracks(pl).collect();
            let r = report::report(&path, &tracks, &shared.user.energies);
            self.cache = Some((path, shared.generation, r));
        }
        self.cache.as_ref().map(|(_, _, r)| r)
    }
}

/// Playlist chooser in the page header (as in the mock-up).
pub fn header(ui: &mut Ui, shared: &Shared<'_>, view: &mut ReportView, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else { return };
    if data.lib.playlists.is_empty() {
        return;
    }
    if let Some(r) = view.cache.as_ref().map(|c| &c.2)
        && widgets::tertiary_button(ui, "Export as text").clicked()
    {
        actions.push(Action::ExportText {
            title: "Export set report as text".into(),
            file_name: format!("{} report.txt", r.name.replace(" / ", " - ")),
            text: report::export_text(r),
        });
    }
    if let Some(p) = playlist_combo(
        ui,
        "report-playlist",
        &data.lib,
        view.playlist.as_deref(),
        260.0,
    ) {
        view.choose(p);
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut ReportView, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else {
        no_collection(ui, shared, actions);
        return;
    };
    let lib = &data.lib;
    if view
        .playlist
        .as_ref()
        .is_none_or(|p| lib.playlist(p).is_none())
    {
        view.playlist = first_playlist(lib);
        view.cache = None;
    }
    let accent = shared.accent;
    let Some(r) = view.report(lib, shared) else {
        widgets::card(ui, |ui| {
            widgets::empty_state(
                ui,
                "No playlists",
                "Your export has no playlists with tracks. Make one in rekordbox and export again.",
            );
        });
        return;
    };
    if r.rows.is_empty() {
        widgets::card(ui, |ui| {
            widgets::empty_state(
                ui,
                "Empty playlist",
                "This playlist has no tracks in the export. Choose another one above.",
            );
        });
        return;
    }

    widgets::bar_card(ui, accent, |ui| {
        widgets::card_header(ui, "Summary", &r.headline());
        ui.add(
            egui::Label::new(
                RichText::new(&r.summary)
                    .font(theme::body(17.0))
                    .color(TEXT),
            )
            .wrap(),
        );
    });

    widgets::grid(ui, 2, 340.0, 24.0, |ui, i| {
        if i == 0 {
            widgets::card(ui, |ui| {
                widgets::section_label(ui, "BPM curve");
                bpm_curve(ui, r, accent);
            });
        } else {
            key_card(ui, r);
        }
    });

    most_played(ui, r, accent);
}

/// The curve from the mock-up: viewBox 640 × 220, three grid lines, x labels per track.
fn bpm_curve(ui: &mut Ui, r: &SetReport, accent: Color32) {
    let Some((lo, hi)) = r.bpm_range() else {
        widgets::empty_state(
            ui,
            "No BPM values",
            "None of these tracks has a BPM. Analyze them in rekordbox first.",
        );
        return;
    };
    // Grid in steps of 5 BPM with at least 10 BPM between the top and bottom line.
    let mut bottom = (lo / 5.0).floor() * 5.0;
    let mut top = (hi / 5.0).ceil() * 5.0;
    while top - bottom < 10.0 {
        top += 5.0;
        if top - bottom < 10.0 {
            bottom -= 5.0;
        }
    }
    let width = ui.available_width();
    let height = (width * 220.0 / 640.0).clamp(150.0, 280.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let sx = width / 640.0;
    let sy = height / 220.0;
    let at = |x: f32, y: f32| Pos2::new(rect.left() + x * sx, rect.top() + y * sy);
    let p = ui.painter();
    let mid = (top + bottom) / 2.0;
    for (v, y) in [(top, 15.0), (mid, 90.0), (bottom, 165.0)] {
        p.line_segment([at(40.0, y), at(620.0, y)], Stroke::new(1.0, BORDER));
        axis_label(ui, at(32.0, y), Align2::RIGHT_CENTER, &fmt_bpm(v), LABEL);
    }
    let n = r.rows.len();
    let x_of = |i: usize| {
        if n <= 1 {
            320.0
        } else {
            50.0 + 540.0 * i as f32 / (n - 1) as f32
        }
    };
    let y_of = |b: f64| (165.0 - (b - bottom) / (top - bottom) * 150.0) as f32;
    // Segments between tracks with a BPM; a missing BPM leaves a gap.
    let mut seg: Vec<Pos2> = Vec::new();
    let mut dots = Vec::new();
    for (i, row) in r.rows.iter().enumerate() {
        match row.bpm {
            Some(b) => {
                let pt = at(x_of(i), y_of(b));
                seg.push(pt);
                dots.push((i, pt));
            }
            None => {
                if seg.len() > 1 {
                    p.add(Shape::line(
                        std::mem::take(&mut seg),
                        Stroke::new(3.0, accent),
                    ));
                }
                seg.clear();
            }
        }
    }
    if seg.len() > 1 {
        p.add(Shape::line(seg, Stroke::new(3.0, accent)));
    }
    for (_, pt) in &dots {
        p.circle_filled(*pt, 4.0, accent);
    }
    let step = n.div_ceil(16).max(1);
    for i in (0..n).step_by(step) {
        axis_label(
            ui,
            at(x_of(i), 200.0),
            Align2::CENTER_CENTER,
            &(i + 1).to_string(),
            TEXT_3,
        );
    }
    if let Some(pos) = resp.hover_pos()
        && let Some(&(i, pt)) = dots
            .iter()
            .min_by(|a, b| (a.1.x - pos.x).abs().total_cmp(&(b.1.x - pos.x).abs()))
    {
        let row = &r.rows[i];
        p.circle_stroke(pt, 7.0, Stroke::new(2.0, TEXT));
        resp.clone().on_hover_text(format!(
            "Track {}: {}\n{} BPM",
            i + 1,
            row.label,
            row.bpm.map_or_else(|| "–".into(), fmt_bpm)
        ));
    }
    let label = r.curve_label();
    resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
}

fn key_card(ui: &mut Ui, r: &SetReport) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Key order");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for (i, k) in r.keys.iter().enumerate() {
                let text = k.key.map_or_else(|| "–".to_string(), |k| k.to_string());
                let resp = widgets::key_chip(ui, &text, k.breaks);
                resp.on_hover_text(format!("Track {}: {}", i + 1, r.rows[i].label));
            }
        });
        let caption = if r.clashes.is_empty() {
            "Every neighbouring pair fits harmonically. Amber would mark a change that breaks harmonic mixing.".to_string()
        } else {
            let list: Vec<String> = r
                .clashes
                .iter()
                .map(|p| {
                    let k = |i: usize| r.keys[i].key.map(|k| k.to_string()).unwrap_or_default();
                    format!("{} to {} (track {p})", k(p - 2), k(p - 1))
                })
                .collect();
            format!(
                "Amber marks the change that breaks harmonic mixing: {}.",
                list.join(", ")
            )
        };
        ui.add(egui::Label::new(widgets::muted(caption)).wrap());
    });
}

fn most_played(ui: &mut Ui, r: &SetReport, accent: Color32) {
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 16.0;
        widgets::section_label(ui, "Most played");
        if r.most_played.is_empty() {
            ui.label(
                RichText::new("rekordbox has no plays recorded for these tracks yet.")
                    .font(theme::body(14.0))
                    .color(TEXT_2),
            );
            return;
        }
        let max = r.most_played.first().map_or(1, |p| p.play_count.max(1));
        let width = ui.available_width();
        let title_w = (width * 0.28).clamp(110.0, 260.0);
        let cols = widgets::col_widths(
            width,
            &[Col::Px(title_w), Col::Fr(1.0), Col::Px(36.0)],
            12.0,
        );
        for p in &r.most_played {
            widgets::table_row_h(ui, &cols, 12.0, 20.0, |ui, c| match c {
                0 => {
                    let w = ui.available_width();
                    let g = one_line(ui, &p.title, theme::body(14.0), TEXT, w);
                    ui.label(g).on_hover_text(&p.label);
                }
                1 => {
                    let w = ui.available_width();
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(4), BORDER);
                    let f = p.play_count as f32 / max as f32;
                    let fill = Rect::from_min_size(rect.min, Vec2::new(rect.width() * f, 8.0));
                    ui.painter()
                        .rect_filled(fill, CornerRadius::same(4), accent);
                }
                _ => {
                    ui.label(
                        RichText::new(p.play_count.to_string())
                            .font(theme::mono(14.0))
                            .color(TEXT),
                    )
                    .on_hover_text(format!("Played {} times", p.play_count));
                }
            });
        }
    });
}
