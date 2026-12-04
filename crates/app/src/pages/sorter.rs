//! Auto Sorter: settings on the left, suggested order with transition pills on the right.

use dj_core::Track;
use dj_core::camelot::Transition;
use dj_core::sorter::{self, SortOptions, SortResult};
use dj_core::tempo::fmt_bpm;
use eframe::egui::{self, Margin, RichText, Ui, Vec2};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER, DIVIDER, LABEL, TEXT, TEXT_2, TEXT_3};
use crate::widgets::{self, Col, Tone};

use super::{no_collection, one_line};

/// UI state of the Auto Sorter.
pub struct SorterView {
    /// Full path of the source playlist.
    pub playlist: Option<String>,
    pub start: String,
    pub end: String,
    pub length: String,
    pub priority: f64,
    pub half_double: bool,
    /// Playlist path and result of the last run.
    pub result: Option<(String, SortResult)>,
    pub error: Option<String>,
}

impl Default for SorterView {
    fn default() -> Self {
        Self {
            playlist: None,
            start: String::new(),
            end: String::new(),
            length: String::new(),
            priority: 0.8,
            half_double: false,
            result: None,
            error: None,
        }
    }
}

impl SorterView {
    /// Picks a playlist and fills the fields with its defaults.
    pub fn choose(&mut self, path: String, pool: &[&Track]) {
        let o = SortOptions::for_pool(pool);
        self.start = fmt_bpm(o.start_bpm);
        self.end = fmt_bpm(o.end_bpm);
        self.length = o.length.to_string();
        self.playlist = Some(path);
        self.result = None;
        self.error = None;
    }

    /// Reads the fields. Returns an English message for bad input.
    pub fn options(&self) -> Result<SortOptions, String> {
        let num = |s: &str, what: &str| -> Result<f64, String> {
            let v: f64 = s
                .trim()
                .replace(',', ".")
                .parse()
                .map_err(|_| format!("{what} must be a number, for example 130."))?;
            if (40.0..=250.0).contains(&v) {
                Ok(v)
            } else {
                Err(format!("{what} must be between 40 and 250 BPM."))
            }
        };
        let length: usize = self
            .length
            .trim()
            .parse()
            .map_err(|_| "Set length must be a whole number of tracks.".to_string())?;
        if length == 0 {
            return Err("Set length must be at least 1 track.".into());
        }
        Ok(SortOptions {
            start_bpm: num(&self.start, "Start BPM")?,
            end_bpm: num(&self.end, "End BPM")?,
            length,
            harmonic_priority: self.priority,
            half_double: self.half_double,
        })
    }
}

fn priority_text(p: f64) -> &'static str {
    if p < 0.34 {
        "Low"
    } else if p < 0.67 {
        "Medium"
    } else {
        "High"
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut SorterView, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else {
        no_collection(ui, shared, actions);
        return;
    };
    // A playlist that is gone after a re-import is dropped.
    if view
        .playlist
        .as_ref()
        .is_some_and(|p| data.lib.playlist(p).is_none())
    {
        *view = SorterView::default();
    }
    widgets::grid(ui, 2, 300.0, 24.0, |ui, i| {
        if i == 0 {
            settings_card(ui, shared, view);
        } else {
            result_card(ui, shared, view, actions);
        }
    });
}

fn settings_card(ui: &mut Ui, shared: &Shared<'_>, view: &mut SorterView) {
    let Some(data) = shared.data else { return };
    let lib = &data.lib;
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Settings");
        if lib.playlists.is_empty() {
            ui.label(
                RichText::new("Your export has no playlists. Make a pool playlist in rekordbox and export again.")
                    .color(TEXT_2),
            );
            return;
        }
        let mut chosen: Option<String> = None;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new("Source playlist")
                    .font(theme::body(13.0))
                    .color(TEXT_3),
            );
            let text = view.playlist.as_ref().map_or_else(
                || "Choose a playlist".to_string(),
                |p| {
                    let n = lib.playlist(p).map_or(0, |p| p.track_ids.len());
                    format!("{p} · {n} tracks")
                },
            );
            let width = ui.available_width();
            egui::ComboBox::from_id_salt("sorter-playlist")
                .selected_text(text)
                .width(width)
                .show_ui(ui, |ui| {
                    for p in &lib.playlists {
                        let path = p.full_path();
                        let label = format!("{path} · {} tracks", p.track_ids.len());
                        if ui
                            .selectable_label(
                                view.playlist.as_deref() == Some(path.as_str()),
                                label,
                            )
                            .clicked()
                        {
                            chosen = Some(path);
                        }
                    }
                });
        });
        if let Some(path) = chosen
            && let Some(p) = lib.playlist(&path)
        {
            let pool: Vec<&Track> = lib.playlist_tracks(p).collect();
            view.choose(path, &pool);
        }
        if view.playlist.is_none() {
            ui.label(widgets::muted(
                "The fields fill in with the playlist's tempo range and size.",
            ));
            return;
        }
        let half = (ui.available_width() - 12.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (label, value) in [("Start BPM", &mut view.start), ("End BPM", &mut view.end)] {
                ui.allocate_ui(Vec2::new(half, 70.0), |ui| {
                    widgets::field(ui, label, |ui| number_field(ui, value, half));
                });
            }
        });
        let full = ui.available_width();
        widgets::field(ui, "Set length (tracks)", |ui| {
            number_field(ui, &mut view.length, full)
        });
        let text = priority_text(view.priority);
        widgets::slider(
            ui,
            &mut view.priority,
            0.0,
            1.0,
            0.05,
            "Harmonic priority",
            text,
            shared.accent,
        );
        widgets::checkbox(
            ui,
            &mut view.half_double,
            "Allow half-time and double-time",
            shared.accent,
        );
        if let Some(e) = &view.error {
            widgets::warning_row(ui, "Input", e);
        }
        let resp = ui.add_sized(
            [full, 40.0],
            egui::Button::new(
                RichText::new("Suggest order")
                    .font(theme::medium(14.0))
                    .color(theme::ON_ACCENT),
            )
            .fill(shared.accent)
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(8)),
        );
        if resp.clicked()
            && let Some(path) = view.playlist.clone()
        {
            match view.options() {
                Ok(opts) => {
                    if let Some(p) = lib.playlist(&path) {
                        let pool: Vec<&Track> = lib.playlist_tracks(p).collect();
                        view.result = Some((path, sorter::sort(&pool, &opts)));
                        view.error = None;
                    }
                }
                Err(e) => view.error = Some(e),
            }
        }
    });
}

fn number_field(ui: &mut Ui, value: &mut String, width: f32) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .font(theme::mono(14.0))
            .desired_width(width)
            .margin(Vec2::new(12.0, 10.0)),
    )
}

fn result_card(ui: &mut Ui, shared: &Shared<'_>, view: &SorterView, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else { return };
    let lib = &data.lib;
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
            let Some((path, result)) = &view.result else {
                ui.add_space(16.0);
                widgets::section_label(ui, "Suggested order");
                ui.add_space(16.0);
                widgets::divider(ui, BORDER);
                widgets::empty_state(
                    ui,
                    "No order yet",
                    "Pick a source playlist, check the settings and press Suggest order.",
                );
                return;
            };
            egui::ScrollArea::horizontal()
                .id_salt("sorter-table")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    // Narrower than the mock-up's minimum so the table fits next to the settings at
                    // 1360 px; below that it scrolls sideways.
                    let width = ui.available_width().max(440.0);
                    ui.set_width(width);
                    ui.add_space(16.0);
                    widgets::card_header(ui, "Suggested order", &result.headline());
                    ui.add_space(16.0);
                    widgets::divider(ui, BORDER);
                    if result.order.is_empty() {
                        widgets::empty_state(
                            ui,
                            "Nothing to sort",
                            "None of the tracks in this playlist has a BPM. Analyze them in rekordbox first.",
                        );
                        return;
                    }
                    let cols = widgets::col_widths(
                        width,
                        &[
                            Col::Px(28.0),
                            Col::Fr(1.5),
                            Col::Px(52.0),
                            Col::Px(44.0),
                            Col::Px(130.0),
                        ],
                        12.0,
                    );
                    ui.add_space(14.0);
                    widgets::table_row(ui, &cols, 12.0, |ui, c| {
                        let h = ["#", "Track", "BPM", "Key", "Next"][c];
                        ui.label(widgets::table_header_text(h));
                    });
                    ui.add_space(14.0);
                    widgets::divider(ui, BORDER);
                    let n = result.order.len();
                    for (i, st) in result.order.iter().enumerate() {
                        let t = lib.track(&st.track_id);
                        ui.add_space(12.0);
                        widgets::table_row_h(ui, &cols, 12.0, 28.0, |ui, c| match c {
                            0 => {
                                ui.label(
                                    RichText::new((i + 1).to_string())
                                        .font(theme::mono(14.0))
                                        .color(LABEL),
                                );
                            }
                            1 => {
                                let title = t.map_or("(not in the export)", |t| t.title_or_unknown());
                                let w = ui.available_width();
                                let g = one_line(ui, title, theme::body(14.0), TEXT, w);
                                let resp = ui.label(g);
                                if let Some(t) = t {
                                    resp.on_hover_text(t.display_name());
                                }
                            }
                            2 => {
                                ui.label(
                                    RichText::new(fmt_bpm(st.bpm))
                                        .font(theme::mono(14.0))
                                        .color(TEXT_2),
                                );
                            }
                            3 => {
                                let k = t
                                    .and_then(|t| t.key)
                                    .map_or_else(|| "–".to_string(), |k| k.to_string());
                                ui.label(RichText::new(k).font(theme::mono(14.0)).color(TEXT_2));
                            }
                            _ => {
                                if i + 1 < n {
                                    transition_pill(ui, st.next, shared.accent);
                                }
                            }
                        });
                        ui.add_space(12.0);
                        if i + 1 < n {
                            widgets::divider(ui, DIVIDER);
                        }
                    }
                });
            ui.add_space(4.0);
            let mut notes = Vec::new();
            if result.without_bpm > 0 {
                notes.push(format!("{} without BPM left out", result.without_bpm));
            }
            if result.unused > 0 {
                notes.push(format!("{} not used (set length)", result.unused));
            }
            if !notes.is_empty() {
                ui.add_space(8.0);
                ui.label(widgets::muted(notes.join(" · ")));
            }
            ui.add_space(12.0);
            widgets::divider(ui, BORDER);
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if !result.order.is_empty()
                    && widgets::primary_button(ui, shared.accent, "Open in Set Planner").clicked()
                {
                    let items = result
                        .order
                        .iter()
                        .filter_map(|s| lib.track(&s.track_id))
                        .map(dj_core::planner::item_for)
                        .collect();
                    actions.push(Action::OpenInPlanner {
                        name: format!("{path} (sorted)"),
                        items,
                    });
                }
                if widgets::tertiary_button(ui, "Export as text").clicked() {
                    let file = path.replace(" / ", " - ");
                    actions.push(Action::ExportText {
                        title: "Export order as text".into(),
                        file_name: format!("{file} sorted.txt"),
                        text: sorter::export_text(path, result, lib),
                    });
                }
            });
        },
    );
}

/// Pill for a transition: harmonic ones in the accent, a clash in the warning color.
pub fn transition_pill(ui: &mut Ui, t: Option<Transition>, accent: egui::Color32) {
    match t {
        Some(Transition::Clash) => widgets::pill(ui, "Clash", Tone::Warning, accent),
        Some(t) => widgets::pill(ui, t.label(), Tone::Accent, accent),
        None => widgets::pill(ui, "No key", Tone::Neutral, accent),
    };
}
