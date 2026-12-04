//! Bridge Builder: start and end track, suggested bridge tracks, tempo ramp.

use std::collections::HashSet;

use dj_core::bridge::{self, Bridge};
use dj_core::camelot::Transition;
use dj_core::tempo::{fmt_bpm, fmt_delta};
use dj_core::{Library, Track};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Frame, Margin, Pos2, Rect, RichText, Role, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER_STRONG, MUTED, SURFACE_2, TEXT, TEXT_3, WARNING};
use crate::widgets;

use super::{no_collection, track_picker};

/// Which end the track picker fills.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    From,
    To,
}

/// UI state of the Bridge Builder.
#[derive(Default)]
pub struct BridgeView {
    pub from: Option<String>,
    pub to: Option<String>,
    pub picking: Option<Side>,
    pub query: String,
    /// Tracks in between; `None` picks a number from the tempo gap.
    pub count: Option<usize>,
    /// Tracks of earlier suggestions, left out when asking for another bridge.
    pub exclude: HashSet<String>,
    pub result: Option<Result<Bridge, String>>,
    /// Inputs changed, compute again.
    pub dirty: bool,
    /// Shown after the alternatives ran out.
    pub wrapped: bool,
}

impl BridgeView {
    pub fn set(&mut self, side: Side, id: String) {
        match side {
            Side::From => self.from = Some(id),
            Side::To => self.to = Some(id),
        }
        self.picking = None;
        self.query.clear();
        self.exclude.clear();
        self.dirty = true;
    }

    fn compute(&mut self, lib: &Library) {
        self.dirty = false;
        let (Some(from), Some(to)) = (
            self.from.as_ref().and_then(|id| lib.track(id)),
            self.to.as_ref().and_then(|id| lib.track(id)),
        ) else {
            self.result = None;
            return;
        };
        let pool: Vec<&Track> = lib.tracks.iter().collect();
        let mut res = bridge::build(&pool, from, to, self.count, &self.exclude);
        self.wrapped = false;
        if res.is_err() && !self.exclude.is_empty() {
            // Alternatives ran out: start over with every track.
            self.exclude.clear();
            self.wrapped = true;
            res = bridge::build(&pool, from, to, self.count, &self.exclude);
        }
        self.result = Some(res.map_err(|e| e.to_string()));
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut BridgeView, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else {
        no_collection(ui, shared, actions);
        return;
    };
    let lib = &data.lib;
    for id in [&mut view.from, &mut view.to] {
        if id.as_ref().is_some_and(|i| lib.track(i).is_none()) {
            *id = None;
            view.dirty = true;
        }
    }
    if view.dirty {
        view.compute(lib);
    }

    widgets::grid(ui, 2, 300.0, 24.0, |ui, i| {
        let side = if i == 0 { Side::From } else { Side::To };
        end_card(ui, shared, view, side);
    });

    match view.result.clone() {
        None => {
            widgets::card(ui, |ui| {
                widgets::section_label(ui, "Suggested bridge");
                widgets::empty_state(
                    ui,
                    "Pick a start and an end track",
                    "For example the last techno track of your warm-up and the first bounce track of your peak.",
                );
            });
        }
        Some(Err(e)) => {
            widgets::card(ui, |ui| {
                widgets::section_label(ui, "Suggested bridge");
                widgets::warning_row(ui, "No bridge", &e);
                count_chips(ui, shared, view);
            });
        }
        Some(Ok(b)) => {
            bridge_card(ui, shared, view, lib, &b, actions);
            ramp_card(ui, shared, lib, &b);
        }
    }
}

fn end_card(ui: &mut Ui, shared: &Shared<'_>, view: &mut BridgeView, side: Side) {
    let Some(data) = shared.data else { return };
    let lib = &data.lib;
    let id = match side {
        Side::From => &view.from,
        Side::To => &view.to,
    };
    let track = id.as_ref().and_then(|i| lib.track(i)).cloned();
    widgets::card(ui, |ui| {
        let base = match side {
            Side::From => "From",
            Side::To => "To",
        };
        let label = match track.as_ref().and_then(|t| t.genre.as_deref()) {
            Some(g) if !g.trim().is_empty() => format!("{base} ({})", g.trim().to_lowercase()),
            _ => base.to_string(),
        };
        widgets::section_label(ui, &label);
        match &track {
            Some(t) => {
                ui.add(
                    egui::Label::new(
                        RichText::new(t.title_or_unknown())
                            .font(theme::heading(24.0))
                            .color(TEXT),
                    )
                    .wrap(),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let bpm = t
                        .bpm_valid()
                        .map_or_else(|| "No BPM".into(), |b| format!("{} BPM", fmt_bpm(b)));
                    widgets::chip(ui, &bpm, false, shared.accent);
                    let key = t.key.map_or_else(|| "No key".into(), |k| k.to_string());
                    widgets::chip(ui, &key, false, shared.accent);
                    ui.label(widgets::muted(t.artist_or_unknown()));
                });
            }
            None => {
                ui.label(
                    RichText::new(match side {
                        Side::From => "Pick a start track",
                        Side::To => "Pick an end track",
                    })
                    .font(theme::heading(22.0))
                    .color(TEXT_3),
                );
            }
        }
        if view.picking == Some(side) || track.is_none() && view.picking.is_none() {
            let salt = format!("bridge-pick-{base}");
            let autofocus = view.picking == Some(side);
            if let Some(id) =
                track_picker(ui, &salt, &mut view.query, lib, shared.accent, 6, autofocus)
            {
                view.set(side, id);
            }
            if view.picking == Some(side) && widgets::link_button(ui, "Cancel").clicked() {
                view.picking = None;
                view.query.clear();
            }
        } else if view.picking.is_none()
            && widgets::tertiary_button(ui, "Choose another track").clicked()
        {
            view.picking = Some(side);
            view.query.clear();
        }
    });
}

fn count_chips(ui: &mut Ui, shared: &Shared<'_>, view: &mut BridgeView) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new("Tracks in between")
                .font(theme::body(13.0))
                .color(TEXT_3),
        );
        for (label, value) in [
            ("Auto", None),
            ("2", Some(2)),
            ("3", Some(3)),
            ("4", Some(4)),
        ] {
            if widgets::choice_chip(ui, label, view.count == value, shared.accent).clicked()
                && view.count != value
            {
                view.count = value;
                view.exclude.clear();
                view.dirty = true;
            }
        }
    });
}

fn bridge_card(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut BridgeView,
    lib: &Library,
    b: &Bridge,
    actions: &mut Vec<Action>,
) {
    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            let n = b.steps.len();
            widgets::section_label(
                ui,
                &format!(
                    "Suggested bridge · {n} track{} in between",
                    if n == 1 { "" } else { "s" }
                ),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::primary_button(ui, shared.accent, "Find another bridge").clicked() {
                    view.exclude
                        .extend(b.steps.iter().map(|s| s.track_id.clone()));
                    view.dirty = true;
                }
            });
        });
        count_chips(ui, shared, view);
        if view.wrapped {
            ui.label(widgets::muted(
                "No more different bridges, so this starts again from the best one.",
            ));
        }

        // Tiles: start, bridge tracks, end.
        let mut tiles: Vec<(String, &str, f64, Option<Transition>, bool)> = Vec::new();
        tiles.push(("Start".into(), b.from_id.as_str(), b.from_bpm, None, false));
        for (i, s) in b.steps.iter().enumerate() {
            tiles.push((
                format!("Bridge {} · {}", i + 1, fmt_delta(s.delta)),
                s.track_id.as_str(),
                s.bpm,
                s.transition,
                true,
            ));
        }
        tiles.push((
            format!("End · {}", fmt_delta(b.end.delta)),
            b.end.track_id.as_str(),
            b.end.bpm,
            b.end.transition,
            false,
        ));
        let count = tiles.len();
        widgets::grid(ui, count, 150.0, 12.0, |ui, i| {
            let (caption, id, bpm, trans, is_bridge) = &tiles[i];
            tile(
                ui,
                shared.accent,
                lib,
                caption,
                id,
                *bpm,
                *trans,
                *is_bridge,
                i > 0,
            );
        });

        let (ok, all) = b.harmonic();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(widgets::muted(format!(
                "{ok} of {all} transitions harmonic"
            )));
            if widgets::secondary_button(ui, shared.accent, "Open in Set Planner").clicked() {
                let items = b
                    .track_ids()
                    .iter()
                    .filter_map(|id| lib.track(id))
                    .map(dj_core::planner::item_for)
                    .collect();
                actions.push(Action::OpenInPlanner {
                    name: "Bridge".into(),
                    items,
                });
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn tile(
    ui: &mut Ui,
    accent: Color32,
    lib: &Library,
    caption: &str,
    id: &str,
    bpm: f64,
    trans: Option<Transition>,
    is_bridge: bool,
    show_transition: bool,
) {
    let t = lib.track(id);
    let inner = Frame::new()
        .fill(SURFACE_2)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            let cap_color = if is_bridge { accent } else { MUTED };
            ui.label(
                RichText::new(caption)
                    .font(theme::body(13.0))
                    .color(cap_color),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(t.map_or("(not in the export)", |t| t.title_or_unknown()))
                        .font(theme::body(16.0))
                        .color(TEXT),
                )
                .truncate(),
            );
            let key = t
                .and_then(|t| t.key)
                .map_or_else(|| "–".into(), |k| k.to_string());
            ui.label(
                RichText::new(format!("{} · {key}", fmt_bpm(bpm)))
                    .font(theme::mono(13.0))
                    .color(TEXT),
            );
            if show_transition {
                let (text, color) = match trans {
                    Some(Transition::Clash) => ("Clash", WARNING),
                    Some(t) => (t.label(), TEXT_3),
                    None => ("No key", TEXT_3),
                };
                ui.label(RichText::new(text).font(theme::mono(12.0)).color(color));
            } else {
                // Same height as the other tiles.
                ui.label(RichText::new(" ").font(theme::mono(12.0)));
            }
        });
    if is_bridge {
        ui.painter().rect_stroke(
            inner.response.rect,
            CornerRadius::same(8),
            Stroke::new(1.0, accent),
            StrokeKind::Inside,
        );
    }
    if let Some(t) = t {
        inner.response.on_hover_text(t.display_name());
    }
}

fn ramp_card(ui: &mut Ui, shared: &Shared<'_>, lib: &Library, b: &Bridge) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Tempo ramp");
        let bpms: Vec<f64> = std::iter::once(b.from_bpm)
            .chain(b.steps.iter().map(|s| s.bpm))
            .chain([b.end.bpm])
            .collect();
        let lo_raw = bpms.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = bpms.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let lo = lo_raw - (hi - lo_raw).max(4.0) * 0.8;
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 190.0), Sense::hover());
        let n = bpms.len();
        let gap = 16.0;
        let bar_w = ((width - gap * (n as f32 - 1.0)) / n as f32).max(8.0);
        let p = ui.painter();
        for (i, bpm) in bpms.iter().enumerate() {
            let h = (168.0 * (bpm - lo) / (hi - lo).max(0.1)).clamp(12.0, 168.0) as f32;
            let x = rect.left() + i as f32 * (bar_w + gap);
            let bar = Rect::from_min_max(
                Pos2::new(x, rect.bottom() - h),
                Pos2::new(x + bar_w, rect.bottom()),
            );
            let edge = i == 0 || i + 1 == n;
            let color = if edge { BORDER_STRONG } else { shared.accent };
            p.rect_filled(
                bar,
                CornerRadius {
                    nw: 4,
                    ne: 4,
                    sw: 0,
                    se: 0,
                },
                color,
            );
            p.text(
                Pos2::new(bar.center().x, bar.top() - 8.0),
                Align2::CENTER_BOTTOM,
                fmt_bpm(*bpm),
                theme::mono(13.0),
                TEXT,
            );
        }
        let names: Vec<String> = b
            .track_ids()
            .iter()
            .zip(&bpms)
            .map(|(id, bpm)| {
                let name = lib.track(id).map_or("?", |t| t.title_or_unknown());
                format!("{name} {}", fmt_bpm(*bpm))
            })
            .collect();
        let label = format!(
            "Tempo ramp from {} to {} BPM: {}.",
            fmt_bpm(b.from_bpm),
            fmt_bpm(b.end.bpm),
            names.join(", ")
        );
        resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (r, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
            ui.painter()
                .rect_filled(r, CornerRadius::same(2), BORDER_STRONG);
            ui.label(widgets::muted("Start and end"));
            ui.add_space(10.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
            ui.painter()
                .rect_filled(r, CornerRadius::same(2), shared.accent);
            ui.label(widgets::muted("Bridge tracks"));
        });
    });
}
