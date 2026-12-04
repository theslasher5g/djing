//! Tracklist: settings on the left, timestamped preview with copy and save on the right.

use dj_core::config::TracklistConfig;
use dj_core::tracklist::{self, Template, Tracklist};
use dj_core::{Library, Track};
use eframe::egui::{self, RichText, Ui, Vec2};

use crate::app::{Action, Shared};
use crate::theme::{self, TEXT_2};
use crate::widgets;

use super::{first_playlist, no_collection, playlist_combo};

/// UI state of the Tracklist page.
#[derive(Default)]
pub struct TracklistView {
    pub playlist: Option<String>,
    pub bars: String,
    pub format: String,
    /// Playlist and tracklist of the last run.
    pub result: Option<(String, Tracklist)>,
    pub error: Option<String>,
    /// "Copied" feedback after the copy button.
    pub copied: bool,
}

impl TracklistView {
    /// Fills empty fields with the defaults from `dj.toml`.
    pub fn defaults(&mut self, cfg: &TracklistConfig) {
        if self.bars.trim().is_empty() {
            self.bars = cfg.transition_bars.to_string();
        }
        if self.format.trim().is_empty() {
            self.format = cfg.format.clone();
        }
    }

    /// Builds the tracklist from the fields. Errors are English sentences for the page.
    pub fn generate(&mut self, lib: &Library) {
        self.copied = false;
        let Some(path) = self.playlist.clone() else {
            self.error = Some("Choose a playlist first.".into());
            return;
        };
        let run = || -> Result<Tracklist, String> {
            let bars = tracklist::parse_bars(&self.bars).map_err(|e| e.to_string())?;
            let template = Template::parse(&self.format).map_err(|e| e.to_string())?;
            let pl = lib
                .playlist(&path)
                .ok_or_else(|| format!("The playlist \"{path}\" is not in the export."))?;
            let tracks: Vec<&Track> = lib.playlist_tracks(pl).collect();
            if tracks.is_empty() {
                return Err("This playlist has no tracks in the export.".into());
            }
            Ok(tracklist::build(&tracks, bars, &template))
        };
        match run() {
            Ok(t) => {
                self.result = Some((path, t));
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Median BPM of the chosen playlist, for the hint under the fields.
    fn median_bpm(&self, lib: &Library) -> Option<f64> {
        let pl = lib.playlist(self.playlist.as_deref()?)?;
        let mut bpms: Vec<f64> = lib
            .playlist_tracks(pl)
            .filter_map(Track::bpm_valid)
            .collect();
        bpms.sort_by(f64::total_cmp);
        bpms.get(bpms.len() / 2).copied()
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut TracklistView, actions: &mut Vec<Action>) {
    let Some(data) = shared.data else {
        no_collection(ui, shared, actions);
        return;
    };
    let lib = &data.lib;
    view.defaults(&data.config.tracklist);
    if view
        .playlist
        .as_ref()
        .is_none_or(|p| lib.playlist(p).is_none())
    {
        view.playlist = first_playlist(lib);
        view.result = None;
    }
    widgets::grid(ui, 2, 300.0, 24.0, |ui, i| {
        if i == 0 {
            settings_card(ui, shared, view, lib);
        } else {
            preview_card(ui, shared, view, actions);
        }
    });
}

fn settings_card(ui: &mut Ui, shared: &Shared<'_>, view: &mut TracklistView, lib: &Library) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Settings");
        if lib.playlists.is_empty() {
            ui.label(
                RichText::new(
                    "Your export has no playlists. Make one in rekordbox and export again.",
                )
                .color(TEXT_2),
            );
            return;
        }
        let full = ui.available_width();
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new("Playlist")
                    .font(theme::body(13.0))
                    .color(theme::TEXT_3),
            );
            if let Some(p) = playlist_combo(
                ui,
                "tracklist-playlist",
                lib,
                view.playlist.as_deref(),
                full,
            ) {
                view.playlist = Some(p);
                view.result = None;
                view.error = None;
            }
        });
        widgets::field(ui, "Mix length per transition (bars)", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut view.bars)
                    .id_salt("tracklist-bars")
                    .font(theme::mono(14.0))
                    .desired_width(full)
                    .margin(Vec2::new(12.0, 10.0)),
            )
        });
        widgets::field(ui, "Format", |ui| {
            ui.add(
                egui::TextEdit::singleline(&mut view.format)
                    .id_salt("tracklist-format")
                    .font(theme::mono(14.0))
                    .desired_width(full)
                    .margin(Vec2::new(12.0, 10.0)),
            )
        });
        let bars = tracklist::parse_bars(&view.bars).ok();
        let hint = match bars {
            Some(b) => tracklist::hint(b, view.median_bpm(lib)),
            None => "Mix length is a whole number of bars, for example 32.".into(),
        };
        ui.add(egui::Label::new(widgets::muted(hint)).wrap());
        ui.add(
            egui::Label::new(widgets::muted(
                "Format: 00:00 is the time (00:00:00 always shows hours), Artist and Title are filled in.",
            ))
            .wrap(),
        );
        if let Some(e) = &view.error {
            widgets::warning_row(ui, "Input", e);
        }
        let resp = ui.add_sized(
            [full, 40.0],
            egui::Button::new(
                RichText::new("Generate tracklist")
                    .font(theme::medium(14.0))
                    .color(theme::ON_ACCENT),
            )
            .fill(shared.accent)
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(8)),
        );
        if resp.clicked() {
            view.generate(lib);
        }
    });
}

fn preview_card(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut TracklistView,
    actions: &mut Vec<Action>,
) {
    widgets::card(ui, |ui| {
        let Some((path, tl)) = &view.result else {
            widgets::section_label(ui, "Preview");
            widgets::empty_state(
                ui,
                "No tracklist yet",
                "Choose a playlist, check the mix length and press Generate tracklist.",
            );
            return;
        };
        widgets::card_header(ui, "Preview", &tl.headline());
        let lines: Vec<String> = tl.lines.iter().map(|l| l.text.clone()).collect();
        widgets::code_block(ui, &lines);
        for w in &tl.warnings {
            widgets::warning_row(ui, "Note", w);
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if widgets::primary_button(ui, shared.accent, "Copy tracklist").clicked() {
                ui.ctx().copy_text(tl.text());
                view.copied = true;
            }
            if widgets::tertiary_button(ui, "Save as text file").clicked() {
                actions.push(Action::ExportText {
                    title: "Save tracklist".into(),
                    file_name: format!("{} tracklist.txt", path.replace(" / ", " - ")),
                    text: tl.text(),
                });
            }
            if view.copied {
                ui.label(widgets::muted("Copied to the clipboard."));
            }
        });
    });
}
