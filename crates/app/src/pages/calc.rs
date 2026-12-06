//! Calculators: bars to time, loop length, BPM converter. Results update as you type.

use dj_core::calc;
use eframe::egui::{self, Color32, Ui, Vec2};

use crate::app::Shared;
use crate::{theme, widgets};

/// The six input fields, as typed. Starts with the values of the mock-up.
pub struct CalcView {
    pub bars_bpm: String,
    pub bars: String,
    pub loop_bpm: String,
    pub beats: String,
    pub track_bpm: String,
    pub pitch: String,
}

impl Default for CalcView {
    fn default() -> Self {
        Self {
            bars_bpm: "134".into(),
            bars: "32".into(),
            loop_bpm: "140".into(),
            beats: "16".into(),
            track_bpm: "136".into(),
            pitch: "+4".into(),
        }
    }
}

const EMPTY: &str = "–";

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut CalcView) {
    let accent = shared.accent;
    widgets::grid(ui, 3, 280.0, 24.0, |ui, i| match i {
        0 => bars_card(ui, view, accent),
        1 => loop_card(ui, view, accent),
        _ => bpm_card(ui, view, accent),
    });
}

fn bars_card(ui: &mut Ui, view: &mut CalcView, accent: Color32) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Bars to time");
        two_fields(
            ui,
            ("BPM", &mut view.bars_bpm, "calc-bars-bpm", "134"),
            ("Bars", &mut view.bars, "calc-bars", "32"),
        );
        let r = calc::bars_to_time_from(&view.bars_bpm, &view.bars);
        let (dur, bar) = match &r {
            Ok(b) => (b.duration_text(), b.bar_text()),
            Err(_) => (EMPTY.into(), EMPTY.into()),
        };
        widgets::result_row(ui, "Duration", &dur, Some(accent));
        widgets::result_row(ui, "One bar", &bar, None);
        error_row(ui, r.err());
    });
}

fn loop_card(ui: &mut Ui, view: &mut CalcView, accent: Color32) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Loop length");
        two_fields(
            ui,
            ("BPM", &mut view.loop_bpm, "calc-loop-bpm", "140"),
            ("Beats", &mut view.beats, "calc-beats", "16"),
        );
        let r = calc::loop_length_from(&view.loop_bpm, &view.beats);
        let (dur, bars) = match &r {
            Ok(l) => (l.duration_text(), l.bars_text()),
            Err(_) => (EMPTY.into(), EMPTY.into()),
        };
        widgets::result_row(ui, "Duration", &dur, Some(accent));
        widgets::result_row(ui, "In bars", &bars, None);
        error_row(ui, r.err());
    });
}

fn bpm_card(ui: &mut Ui, view: &mut CalcView, accent: Color32) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "BPM converter");
        two_fields(
            ui,
            ("Track BPM", &mut view.track_bpm, "calc-track-bpm", "136"),
            ("Pitch (%)", &mut view.pitch, "calc-pitch", "+4"),
        );
        let r = calc::convert_from(&view.track_bpm, &view.pitch);
        let [pitched, half, double] = match &r {
            Ok(c) => [c.pitched, c.half, c.double].map(calc::bpm_text),
            Err(_) => [EMPTY; 3].map(String::from),
        };
        widgets::result_row(ui, "With pitch", &pitched, Some(accent));
        widgets::result_row(ui, "Half-time", &half, None);
        widgets::result_row(ui, "Double-time", &double, None);
        error_row(ui, r.err());
    });
}

type FieldSpec<'a> = (&'a str, &'a mut String, &'a str, &'a str);

/// Two labelled mono inputs side by side (1fr 1fr, 12 px gap).
fn two_fields(ui: &mut Ui, a: FieldSpec<'_>, b: FieldSpec<'_>) {
    let half = (ui.available_width() - 12.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for (label, value, salt, hint) in [a, b] {
            ui.allocate_ui(Vec2::new(half, 70.0), |ui| {
                widgets::field(ui, label, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(value)
                            .id_salt(salt)
                            .font(theme::mono(14.0))
                            .hint_text(hint)
                            .desired_width(half)
                            .margin(Vec2::new(12.0, 10.0)),
                    )
                });
            });
        }
    });
}

fn error_row(ui: &mut Ui, err: Option<dj_core::Error>) {
    if let Some(e) = err {
        widgets::warning_row(ui, "Input", &e.to_string());
    }
}
