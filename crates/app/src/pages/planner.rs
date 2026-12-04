//! Set Planner: energy and BPM chart, warnings, ordered track list with energy per track.

use dj_core::db::SetItem;
use dj_core::planner::{self, DEFAULT_ENERGY, Plan};
use dj_core::tempo::fmt_bpm;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Role, Sense, Shape, Stroke,
    Ui, Vec2, WidgetInfo,
};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER, DIVIDER, LABEL, SURFACE_2, TEXT, TEXT_2, TEXT_3, WARNING};
use crate::widgets::{self, Col};

use super::{axis_label, grip, no_collection, one_line, track_picker};

/// UI state of the Set Planner: the set being edited.
#[derive(Default)]
pub struct PlannerView {
    pub name: String,
    /// Id of the saved set this was loaded from or saved as.
    pub set_id: Option<i64>,
    pub items: Vec<SetItem>,
    pub selected: Option<usize>,
    pub query: String,
    pub playlist: Option<String>,
    /// Changed since the last save or load.
    pub dirty: bool,
}

impl PlannerView {
    pub fn load(&mut self, id: i64, name: String, items: Vec<SetItem>) {
        *self = Self {
            name,
            set_id: Some(id),
            items,
            ..Self::default()
        };
    }

    /// Moves the track at `from` to position `to`.
    pub fn move_item(&mut self, from: usize, to: usize) {
        if from == to || from >= self.items.len() || to >= self.items.len() {
            return;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        self.selected = Some(to);
        self.dirty = true;
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.items.len() {
            self.items.remove(i);
            self.selected = None;
            self.dirty = true;
        }
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut PlannerView, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else {
        no_collection(ui, shared, actions);
        return;
    };
    let plan = planner::plan(
        &data.lib,
        &view.items,
        &shared.user.energies,
        &data.config.planner,
    );

    set_bar(ui, shared, view, &plan, actions);

    widgets::grid(ui, 2, 340.0, 24.0, |ui, i| {
        if i == 0 {
            ui.spacing_mut().item_spacing.y = 24.0;
            chart_card(ui, shared, &plan);
            warnings_card(ui, &plan);
        } else {
            ui.spacing_mut().item_spacing.y = 24.0;
            order_card(ui, shared, view, &plan, actions);
            add_card(ui, shared, view);
        }
    });
}

fn set_bar(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut PlannerView,
    plan: &Plan,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
        let resp = widgets::field(ui, "Set name", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut view.name)
                    .id_salt("set-name")
                    .hint_text("For example: Club Night, March")
                    .desired_width(260.0)
                    .margin(Vec2::new(12.0, 10.0)),
            )
        });
        if resp.changed() {
            view.dirty = true;
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new("Saved sets")
                    .font(theme::body(13.0))
                    .color(TEXT_3),
            );
            let current = shared
                .user
                .sets
                .iter()
                .find(|s| Some(s.id) == view.set_id)
                .map_or_else(
                    || {
                        if shared.user.sets.is_empty() {
                            "No saved sets yet".to_string()
                        } else {
                            "Open a saved set".to_string()
                        }
                    },
                    |s| s.name.clone(),
                );
            egui::ComboBox::from_id_salt("saved-sets")
                .selected_text(current)
                .width(220.0)
                .show_ui(ui, |ui| {
                    for s in &shared.user.sets {
                        let text = format!("{} · {} tracks", s.name, s.tracks);
                        if ui
                            .selectable_label(Some(s.id) == view.set_id, text)
                            .clicked()
                        {
                            actions.push(Action::LoadSet(s.id));
                        }
                    }
                });
        });
        ui.vertical(|ui| {
            ui.add_space(19.0);
            ui.horizontal(|ui| {
                if widgets::tertiary_button(ui, "New set").clicked() {
                    actions.push(Action::NewSet);
                }
                if !view.items.is_empty()
                    && widgets::tertiary_button(ui, "Export as text").clicked()
                {
                    let name = if view.name.trim().is_empty() {
                        "set".to_string()
                    } else {
                        view.name.trim().to_string()
                    };
                    actions.push(Action::ExportText {
                        title: "Export set as text".into(),
                        file_name: format!("{name}.txt"),
                        text: planner::export_text(&view.name, plan),
                    });
                }
                if let Some(id) = view.set_id
                    && widgets::link_button(ui, "Delete saved set").clicked()
                {
                    actions.push(Action::DeleteSet(id));
                }
            });
        });
        ui.vertical(|ui| {
            ui.add_space(28.0);
            let status = match (view.set_id.is_some(), view.dirty) {
                (_, true) if !view.items.is_empty() => "Unsaved changes",
                (true, false) => "Saved",
                _ => "",
            };
            ui.label(widgets::muted(status));
        });
    });
}

fn chart_card(ui: &mut Ui, shared: &Shared<'_>, plan: &Plan) {
    widgets::card(ui, |ui| {
        let bpms: Vec<f64> = plan.rows.iter().filter_map(|r| r.bpm).collect();
        let lo = bpms.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = bpms.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let bpm_label = if lo.is_finite() && hi - lo >= 0.5 {
            format!("BPM {}–{}", fmt_bpm(lo), fmt_bpm(hi))
        } else {
            "BPM".to_string()
        };
        // Width of the legend: three samples (18 px + 8 px gap), labels, 2 × 18 px between.
        let text_w: f32 = ["Energy", bpm_label.as_str(), "Warning"]
            .iter()
            .map(|t| {
                ui.painter()
                    .layout_no_wrap((*t).to_string(), theme::body(13.0), TEXT_3)
                    .size()
                    .x
            })
            .sum();
        let legend_w = text_w + 3.0 * 26.0 + 2.0 * 18.0 + 8.0;
        ui.horizontal_wrapped(|ui| {
            widgets::section_label(ui, "Energy and tempo");
            if ui.available_width() < legend_w + 16.0 {
                ui.end_row();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                legend(ui, "Warning", |p, r| {
                    p.circle_stroke(r.center(), 4.0, Stroke::new(2.0, WARNING));
                });
                ui.add_space(10.0);
                legend(ui, &bpm_label, |p, r| {
                    p.extend(Shape::dashed_line(
                        &[r.left_center(), r.right_center()],
                        Stroke::new(2.0, TEXT_3),
                        5.0,
                        3.0,
                    ));
                });
                ui.add_space(10.0);
                let accent = shared.accent;
                legend(ui, "Energy", move |p, r| {
                    p.line_segment(
                        [r.left_center(), r.right_center()],
                        Stroke::new(3.0, accent),
                    );
                });
            });
        });
        if plan.rows.len() < 2 {
            widgets::empty_state(
                ui,
                "No curve yet",
                "Add at least two tracks to see energy and tempo over the set.",
            );
        } else {
            chart(ui, plan, shared.accent);
        }
    });
}

/// Legend entry: a small drawn sample, then the label (right-to-left layout, so label first).
fn legend(ui: &mut Ui, label: &str, sample: impl FnOnce(&egui::Painter, Rect)) {
    ui.label(RichText::new(label).font(theme::body(13.0)).color(TEXT_3));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 12.0), Sense::hover());
    sample(ui.painter(), rect);
}

/// The chart from the mock-up: viewBox 640 × 280, energy E1–E5 grid, BPM as a dashed line.
fn chart(ui: &mut Ui, plan: &Plan, accent: Color32) {
    let width = ui.available_width();
    let height = (width * 280.0 / 640.0).clamp(200.0, 340.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let sx = width / 640.0;
    let sy = height / 280.0;
    let at = |x: f32, y: f32| Pos2::new(rect.left() + x * sx, rect.top() + y * sy);
    let p = ui.painter();

    for (i, y) in [40.0, 90.0, 140.0, 190.0, 240.0].iter().enumerate() {
        p.line_segment([at(40.0, *y), at(620.0, *y)], Stroke::new(1.0, BORDER));
        axis_label(
            ui,
            at(30.0, *y),
            Align2::RIGHT_CENTER,
            &format!("E{}", 5 - i),
            LABEL,
        );
    }
    let n = plan.rows.len();
    let x_of = |i: usize| {
        if n <= 1 {
            320.0
        } else {
            50.0 + 540.0 * i as f32 / (n - 1) as f32
        }
    };
    let energy_y = |e: u8| 240.0 - (f32::from(e.clamp(1, 5)) - 1.0) * 50.0;

    // BPM line, scaled to the set's own range.
    let bpms: Vec<f64> = plan.rows.iter().filter_map(|r| r.bpm).collect();
    let (lo, hi) = bpms
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(*v), b.max(*v))
        });
    let bpm_y = |b: f64| {
        if hi - lo < 0.5 {
            140.0
        } else {
            (230.0 - (b - lo) / (hi - lo) * 172.0) as f32
        }
    };
    let mut segment: Vec<Pos2> = Vec::new();
    let flush = |seg: &mut Vec<Pos2>| {
        if seg.len() > 1 {
            p.extend(Shape::dashed_line(
                seg,
                Stroke::new(2.0, TEXT_3),
                6.0 * sx,
                5.0 * sx,
            ));
        }
        seg.clear();
    };
    for (i, r) in plan.rows.iter().enumerate() {
        match r.bpm {
            Some(b) => segment.push(at(x_of(i), bpm_y(b))),
            None => flush(&mut segment),
        }
    }
    flush(&mut segment);
    // Energy line with dots and warning rings.
    let pts: Vec<Pos2> = plan
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| at(x_of(i), energy_y(r.energy)))
        .collect();
    p.add(Shape::line(pts.clone(), Stroke::new(3.0, accent)));
    for (i, pt) in pts.iter().enumerate() {
        p.circle_filled(*pt, 4.0, accent);
        if plan.warned(i + 1) {
            p.circle_stroke(*pt, 11.0, Stroke::new(3.0, WARNING));
        }
    }
    let step = n.div_ceil(16).max(1);
    for i in (0..n).step_by(step) {
        axis_label(
            ui,
            at(x_of(i), 264.0),
            Align2::CENTER_CENTER,
            &(i + 1).to_string(),
            TEXT_3,
        );
    }

    // Hover: details of the nearest track.
    if let Some(pos) = resp.hover_pos() {
        let i = (0..n)
            .min_by(|a, b| {
                let da = (at(x_of(*a), 0.0).x - pos.x).abs();
                let db = (at(x_of(*b), 0.0).x - pos.x).abs();
                da.total_cmp(&db)
            })
            .unwrap_or(0);
        let r = &plan.rows[i];
        p.circle_stroke(pts[i], 7.0, Stroke::new(2.0, TEXT));
        let text = format!(
            "Track {}: {}\n{} BPM · {} · Energy {}",
            i + 1,
            r.label,
            r.bpm.map_or_else(|| "–".into(), fmt_bpm),
            r.key.map_or_else(|| "–".into(), |k| k.to_string()),
            r.energy
        );
        resp.clone().on_hover_text(text);
    }

    let label = chart_summary(plan);
    resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
}

/// Text for screen readers that states the main finding of the chart.
fn chart_summary(plan: &Plan) -> String {
    let n = plan.rows.len();
    let first = plan.rows.first().map_or(0, |r| r.energy);
    let last = plan.rows.last().map_or(0, |r| r.energy);
    let mut s =
        format!("Energy curve and BPM over {n} tracks. Energy goes from {first} to {last}.");
    let warned: Vec<String> = plan
        .warnings
        .iter()
        .map(|w| w.position.to_string())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if warned.is_empty() {
        s.push_str(" No warnings.");
    } else {
        s.push_str(&format!(" Warnings at tracks {}.", warned.join(", ")));
    }
    s
}

fn warnings_card(ui: &mut Ui, plan: &Plan) {
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        widgets::section_label(ui, "Warnings");
        if plan.warnings.is_empty() {
            ui.label(
                RichText::new(if plan.rows.len() < 2 {
                    "Warnings for tempo jumps, key clashes and energy drops show up here."
                } else {
                    "No jumps, clashes or energy drops. The set flows."
                })
                .font(theme::body(14.0))
                .color(TEXT_2),
            );
        }
        for w in &plan.warnings {
            widgets::warning_row(ui, &format!("Track {}", w.position), &w.message);
        }
    });
}

const GAP: f32 = 10.0;
/// Vertical padding of an order row.
const PAD: f32 = 9.0;

fn order_card(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut PlannerView,
    plan: &Plan,
    actions: &mut Vec<Action>,
) {
    widgets::card_with(
        ui,
        BORDER,
        Margin {
            left: 20,
            right: 20,
            top: 8,
            bottom: 16,
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(16.0);
            widgets::card_header(ui, "Order", &plan.headline());
            ui.add_space(16.0);
            widgets::divider(ui, BORDER);
            if plan.rows.is_empty() {
                widgets::empty_state(
                    ui,
                    "No tracks yet",
                    "Search below to add tracks, add a whole playlist, or open a suggestion from the Auto Sorter or Bridge Builder.",
                );
                return;
            }
            let cols = widgets::col_widths(
                ui.available_width(),
                &[
                    Col::Px(14.0),
                    Col::Px(24.0),
                    Col::Fr(1.0),
                    Col::Px(44.0),
                    Col::Px(40.0),
                    Col::Px(32.0),
                ],
                GAP,
            );
            let mut moved: Option<(usize, usize)> = None;
            for (i, row) in plan.rows.iter().enumerate() {
                let warned = plan.warned(i + 1);
                let selected = view.selected == Some(i);
                let bg = ui.painter().add(Shape::Noop);
                ui.add_space(PAD);
                let rect = widgets::table_row_h(ui, &cols, GAP, 22.0, |ui, c| match c {
                    0 => {
                        let id = ui.scope_id().with(("plan-row", i));
                        let resp = ui
                            .dnd_drag_source(id, i, |ui| {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::new(14.0, 22.0), Sense::hover());
                                grip(ui, r, LABEL);
                            })
                            .response;
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                        }
                    }
                    1 => {
                        let color = if warned { WARNING } else { LABEL };
                        ui.label(
                            RichText::new((i + 1).to_string())
                                .font(theme::mono(14.0))
                                .color(color),
                        );
                    }
                    2 => {
                        let w = ui.available_width();
                        let color = if row.found { TEXT } else { TEXT_3 };
                        let g = one_line(ui, &row.title, theme::body(14.0), color, w);
                        let (r, resp) = ui.allocate_exact_size(
                            Vec2::new(w, g.size().y.max(18.0)),
                            Sense::click(),
                        );
                        ui.painter().galley(
                            Pos2::new(r.left(), r.center().y - g.size().y / 2.0),
                            g,
                            color,
                        );
                        let resp = resp.on_hover_text(format!(
                            "{} · click to edit energy and order",
                            row.label
                        ));
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.has_focus() {
                            widgets::focus_ring(ui, r, shared.accent);
                        }
                        let label = format!("Track {}: {}", i + 1, row.label);
                        resp.widget_info(|| {
                            WidgetInfo::selected(Role::Button, true, selected, &label)
                        });
                        if resp.clicked() {
                            view.selected = if selected { None } else { Some(i) };
                        }
                    }
                    3 => mono(ui, &row.bpm.map_or_else(|| "–".into(), fmt_bpm), TEXT_2),
                    4 => mono(
                        ui,
                        &row.key.map_or_else(|| "–".into(), |k| k.to_string()),
                        TEXT_2,
                    ),
                    _ => {
                        let color = if row.energy_set { shared.accent } else { LABEL };
                        let resp = ui.label(
                            RichText::new(format!("E{}", row.energy))
                                .font(theme::mono(14.0))
                                .color(color),
                        );
                        if !row.energy_set {
                            resp.on_hover_text(format!(
                                "Energy not set yet, counts as {DEFAULT_ENERGY}"
                            ));
                        }
                    }
                });
                ui.add_space(PAD);
                let full = Rect::from_min_max(
                    Pos2::new(rect.left() - 8.0, rect.top() - PAD),
                    Pos2::new(rect.right() + 8.0, rect.bottom() + PAD),
                );
                if warned || selected {
                    ui.painter().set(
                        bg,
                        Shape::rect_filled(full, CornerRadius::same(4), SURFACE_2),
                    );
                }
                if warned {
                    ui.painter().rect_filled(
                        Rect::from_min_size(full.min, Vec2::new(3.0, full.height())),
                        CornerRadius::ZERO,
                        WARNING,
                    );
                }
                // Drag and drop: show where the track lands, move it on release.
                let drop = ui.interact(full, ui.scope_id().with(("plan-drop", i)), Sense::hover());
                if let Some(src) = drop.dnd_hover_payload::<usize>() {
                    let y = if *src > i { full.top() } else { full.bottom() };
                    ui.painter()
                        .hline(full.x_range(), y, Stroke::new(2.0, shared.accent));
                }
                if let Some(src) = drop.dnd_release_payload::<usize>() {
                    moved = Some((*src, i));
                }
                if selected {
                    row_editor(ui, shared, view, row, i, plan.rows.len(), actions);
                }
                if i + 1 < plan.rows.len() {
                    widgets::divider(ui, DIVIDER);
                }
            }
            if let Some((from, to)) = moved {
                view.move_item(from, to);
            }
            ui.add_space(12.0);
            ui.label(widgets::muted(
                "Drag the dots to reorder, or click a title to set its energy and move it.",
            ));
        },
    );
}

fn mono(ui: &mut Ui, text: &str, color: Color32) {
    ui.label(RichText::new(text).font(theme::mono(14.0)).color(color));
}

#[allow(clippy::too_many_arguments)]
fn row_editor(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut PlannerView,
    row: &dj_core::planner::PlanRow,
    i: usize,
    len: usize,
    actions: &mut Vec<Action>,
) {
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(SURFACE_2)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new("Energy")
                        .font(theme::body(13.0))
                        .color(TEXT_3),
                );
                for e in 1..=5u8 {
                    let sel = row.energy_set && row.energy == e;
                    let resp = widgets::choice_chip(ui, &e.to_string(), sel, shared.accent);
                    if resp.clicked() && row.found {
                        actions.push(Action::SetEnergy(row.track_id.clone(), Some(e)));
                    }
                }
                if !row.energy_set {
                    ui.label(widgets::muted(format!(
                        "Not set, counts as {DEFAULT_ENERGY}"
                    )));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                if i > 0 && widgets::link_button(ui, "Move up").clicked() {
                    view.move_item(i, i - 1);
                }
                if i + 1 < len && widgets::link_button(ui, "Move down").clicked() {
                    view.move_item(i, i + 1);
                }
                if widgets::link_button(ui, "Remove from set").clicked() {
                    view.remove(i);
                }
            });
        });
    ui.add_space(8.0);
}

fn add_card(ui: &mut Ui, shared: &Shared<'_>, view: &mut PlannerView) {
    let Some(data) = shared.data else { return };
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        widgets::section_label(ui, "Add tracks");
        if let Some(id) = track_picker(
            ui,
            "planner-add",
            &mut view.query,
            &data.lib,
            shared.accent,
            6,
            false,
        ) && let Some(t) = data.lib.track(&id)
        {
            view.items.push(planner::item_for(t));
            view.dirty = true;
        }
        if data.lib.playlists.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let text = view
                .playlist
                .clone()
                .unwrap_or_else(|| "Choose a playlist".into());
            egui::ComboBox::from_id_salt("planner-playlist")
                .selected_text(text)
                .width(240.0)
                .show_ui(ui, |ui| {
                    for p in &data.lib.playlists {
                        let path = p.full_path();
                        let label = format!("{path} · {} tracks", p.track_ids.len());
                        if ui
                            .selectable_label(
                                view.playlist.as_deref() == Some(path.as_str()),
                                label,
                            )
                            .clicked()
                        {
                            view.playlist = Some(path);
                        }
                    }
                });
            if let Some(name) = view.playlist.clone()
                && widgets::tertiary_button(ui, "Add playlist").clicked()
                && let Some(p) = data.lib.playlist(&name)
            {
                view.items
                    .extend(data.lib.playlist_tracks(p).map(planner::item_for));
                view.dirty = true;
            }
        });
    });
}
