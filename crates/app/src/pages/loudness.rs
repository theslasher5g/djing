//! Loudness Check: four stat tiles, verdict, loudness-over-time chart, event list.

use dj_core::clock::{fmt_clock, fmt_length};
use dj_core::loudness::{self, FLOOR_LUFS, LoudnessReport, VerdictLevel};
use eframe::egui::{
    self, Align2, Color32, Pos2, RichText, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER, BORDER_STRONG, DIVIDER, LABEL, TEXT, TEXT_2, TEXT_3, WARNING};
use crate::widgets::{self, Col, Tone};

use super::{axis_label, legend};

/// Events shown before "Show all".
const EVENT_ROWS: usize = 50;

/// UI state of the Loudness Check.
#[derive(Default)]
pub struct LoudnessView {
    pub result: Option<LoudnessReport>,
    /// File and message of the last failed analysis.
    pub error: Option<String>,
    pub show_all_events: bool,
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut LoudnessView, actions: &mut Vec<Action>) {
    if let Some((path, progress)) = shared.wav_job {
        widgets::card(ui, |ui| {
            widgets::card_header(ui, "Measuring", &format!("{:.0} %", progress * 100.0));
            ui.label(
                RichText::new(path.display().to_string())
                    .font(theme::body(14.0))
                    .color(TEXT_2),
            );
            widgets::progress_bar(ui, progress, 8.0, shared.accent, "Loudness measurement");
            ui.label(widgets::muted(
                "The whole file is read once. A one-hour recording takes a few seconds.",
            ));
        });
    }
    if let Some(e) = &view.error {
        widgets::warning_row(ui, "Error", e);
    }
    let Some(r) = &view.result else {
        if shared.wav_job.is_none() {
            dropzone(ui, shared, actions);
        }
        return;
    };

    let accent = shared.accent;
    let clips = r.clip_count();
    widgets::grid(ui, 4, 190.0, 16.0, |ui, i| {
        let db = |v: Option<f64>| v.map_or_else(|| "–".to_string(), |v| format!("{v:.1}"));
        match i {
            0 => widgets::metric_tile(
                ui,
                "Integrated loudness",
                &db(r.integrated),
                "LUFS",
                Tone::Accent,
                accent,
            ),
            1 => widgets::metric_tile(
                ui,
                "Loudness range",
                &db(r.range),
                "LU",
                Tone::Neutral,
                accent,
            ),
            2 => {
                let tone = if r.true_peak_db.is_some_and(|tp| tp > 0.0) {
                    Tone::Warning
                } else {
                    Tone::Neutral
                };
                widgets::metric_tile(ui, "True peak", &db(r.true_peak_db), "dBTP", tone, accent)
            }
            _ => {
                let tone = if clips > 0 {
                    Tone::Warning
                } else {
                    Tone::Neutral
                };
                widgets::metric_tile(
                    ui,
                    "Clipping moments",
                    &clips.to_string(),
                    "found",
                    tone,
                    accent,
                )
            }
        };
    });

    let verdict = r.verdict();
    let bar = if verdict.level == VerdictLevel::Fix {
        WARNING
    } else {
        accent
    };
    widgets::bar_card(ui, bar, |ui| {
        widgets::section_label(ui, "Verdict");
        ui.add(
            egui::Label::new(
                RichText::new(&verdict.text)
                    .font(theme::body(17.0))
                    .color(TEXT),
            )
            .wrap(),
        );
        let name = r.path.file_name().map_or_else(
            || r.path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let format = if r.float {
            "32-bit float".to_string()
        } else {
            format!("{}-bit", r.bits)
        };
        let channels = match r.channels {
            1 => "mono".to_string(),
            2 => "stereo".to_string(),
            n => format!("{n} channels"),
        };
        ui.label(widgets::muted(format!(
            "{name} · {} · {:.1} kHz · {format} {channels}",
            fmt_length(r.duration_s),
            f64::from(r.sample_rate) / 1000.0
        )))
        .on_hover_text(r.path.display().to_string());
    });

    widgets::card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            widgets::section_label(ui, "Loudness over time");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                legend(ui, "Event", |p, rect| {
                    p.circle_stroke(rect.center(), 4.0, Stroke::new(2.0, WARNING));
                });
                ui.add_space(10.0);
                legend(ui, "Short-term LUFS", move |p, rect| {
                    p.line_segment(
                        [rect.left_center(), rect.right_center()],
                        Stroke::new(2.5, accent),
                    );
                });
            });
        });
        chart(ui, r, accent);
    });

    events_card(ui, r, &mut view.show_all_events);
}

fn dropzone(ui: &mut Ui, shared: &Shared<'_>, actions: &mut Vec<Action>) {
    let border = if shared.files_hovered {
        shared.accent
    } else {
        BORDER_STRONG
    };
    widgets::dashed_frame(ui, border, |ui| {
        ui.label(
            RichText::new("Check a recording")
                .font(theme::heading(24.0))
                .color(TEXT),
        );
        ui.label(
            RichText::new(
                "Drop a WAV file here, or choose one. rekordbox saves its recordings as WAV.",
            )
            .font(theme::body(15.0))
            .color(TEXT_3),
        );
        if widgets::primary_button(ui, shared.accent, "Choose WAV file").clicked() {
            actions.push(Action::ChooseWav);
        }
        ui.label(widgets::muted(
            "The file is only read, never changed, and nothing leaves your computer.",
        ));
    });
}

/// viewBox 640 × 200 as in the mock-up: three grid lines, curve from x 40 to 620.
fn chart(ui: &mut Ui, r: &LoudnessReport, accent: Color32) {
    let points = loudness::curve(&r.shortterm, 580);
    let audible: Vec<f64> = points.iter().map(|p| p.1).filter(|v| *v > -40.0).collect();
    if audible.is_empty() {
        widgets::empty_state(
            ui,
            "Nothing to draw",
            "The recording is silent or too short.",
        );
        return;
    }
    // Top line at the loudest value (rounded up to 2 LU), at least 8 LU down to the bottom line,
    // more if the quieter tenth of the recording needs it. Steps of 4 LU.
    let max = audible.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut sorted = audible.clone();
    sorted.sort_by(f64::total_cmp);
    let low = sorted[sorted.len() / 10];
    let top = (max / 2.0).ceil() * 2.0;
    let mut bottom = top - 8.0;
    while bottom > low && bottom > top - 24.0 {
        bottom -= 4.0;
    }

    let width = ui.available_width();
    let height = (width * 200.0 / 640.0).clamp(150.0, 260.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let sx = width / 640.0;
    let sy = height / 200.0;
    let at = |x: f32, y: f32| Pos2::new(rect.left() + x * sx, rect.top() + y * sy);
    let p = ui.painter();
    let mid = (top + bottom) / 2.0;
    for (v, y) in [(top, 30.0), (mid, 80.0), (bottom, 130.0)] {
        p.line_segment([at(40.0, y), at(620.0, y)], Stroke::new(1.0, BORDER));
        axis_label(
            ui,
            at(32.0, y),
            Align2::RIGHT_CENTER,
            &format!("{v:.0}"),
            LABEL,
        );
    }
    let dur = r.duration_s.max(1.0);
    let x_of = |t: f64| 40.0 + (t / dur).clamp(0.0, 1.0) as f32 * 580.0;
    let y_of = |v: f64| {
        (30.0 + (top - v.max(FLOOR_LUFS)) / (top - bottom) * 100.0).clamp(16.0, 168.0) as f32
    };
    let pts: Vec<Pos2> = points.iter().map(|(t, v)| at(x_of(*t), y_of(*v))).collect();
    p.add(Shape::line(pts.clone(), Stroke::new(2.5, accent)));
    // Rings at events, on the curve.
    let value_at = |t: f64| {
        let i = (t.floor() as usize).min(r.shortterm.len().saturating_sub(1));
        r.shortterm.get(i).copied().unwrap_or(FLOOR_LUFS)
    };
    for e in &r.events {
        let pos = at(x_of(e.at_s), y_of(value_at(e.at_s + 1.0)));
        p.circle_stroke(pos, 9.0, Stroke::new(3.0, WARNING));
    }
    for (t, align) in [
        (0.0, Align2::LEFT_CENTER),
        (dur / 2.0, Align2::CENTER_CENTER),
        (dur, Align2::RIGHT_CENTER),
    ] {
        let x = x_of(t);
        axis_label(ui, at(x, 188.0), align, &fmt_clock(t, false), TEXT_3);
    }
    if let Some(pos) = resp.hover_pos() {
        let t = (((pos.x - rect.left()) / sx - 40.0) / 580.0).clamp(0.0, 1.0) as f64 * dur;
        let v = value_at(t);
        p.line_segment(
            [
                Pos2::new(pos.x, at(0.0, 20.0).y),
                Pos2::new(pos.x, at(0.0, 170.0).y),
            ],
            Stroke::new(1.0, BORDER_STRONG),
        );
        resp.clone().on_hover_text(format!(
            "{}  {}",
            fmt_clock(t, false),
            if v <= FLOOR_LUFS {
                "silence".to_string()
            } else {
                format!("{v:.1} LUFS")
            }
        ));
    }
    let label = chart_label(r, low, max);
    resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, &label));
}

/// "Short-term loudness over a 58 minute recording, mostly between -11 and -7 LUFS, 2 events."
fn chart_label(r: &LoudnessReport, low: f64, max: f64) -> String {
    format!(
        "Short-term loudness over a {} recording, mostly between {low:.0} and {max:.0} LUFS, with {} marked event{}.",
        fmt_length(r.duration_s),
        r.events.len(),
        if r.events.len() == 1 { "" } else { "s" }
    )
}

fn events_card(ui: &mut Ui, r: &LoudnessReport, show_all: &mut bool) {
    widgets::card_with(
        ui,
        BORDER,
        egui::Margin {
            left: 24,
            right: 24,
            top: 8,
            bottom: 16,
        },
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(16.0);
            widgets::card_header(ui, "Events", &format!("{}", r.events.len()));
            ui.add_space(16.0);
            if r.events.is_empty() {
                widgets::divider(ui, DIVIDER);
                ui.add_space(12.0);
                ui.label(
                    RichText::new("No clipping and no sudden jumps.")
                        .font(theme::body(14.0))
                        .color(TEXT_2),
                );
                return;
            }
            let width = ui.available_width();
            let cols =
                widgets::col_widths(width, &[Col::Px(90.0), Col::Fr(1.0), Col::Px(120.0)], 14.0);
            let limit = if *show_all { usize::MAX } else { EVENT_ROWS };
            for e in r.events.iter().take(limit) {
                widgets::divider(ui, DIVIDER);
                ui.add_space(12.0);
                widgets::table_row_h(ui, &cols, 14.0, 20.0, |ui, c| match c {
                    0 => {
                        ui.label(
                            RichText::new(fmt_clock(e.at_s, false))
                                .font(theme::mono(14.0))
                                .color(TEXT),
                        );
                    }
                    1 => {
                        ui.label(
                            RichText::new(e.description())
                                .font(theme::body(14.0))
                                .color(TEXT_2),
                        );
                    }
                    _ => {
                        ui.label(
                            RichText::new(e.value())
                                .font(theme::mono(14.0))
                                .color(WARNING),
                        );
                    }
                });
                ui.add_space(12.0);
            }
            if r.events.len() > limit {
                widgets::divider(ui, DIVIDER);
                ui.add_space(12.0);
                if widgets::link_button(ui, &format!("Show all {} events", r.events.len()))
                    .clicked()
                {
                    *show_all = true;
                }
            }
        },
    );
}
