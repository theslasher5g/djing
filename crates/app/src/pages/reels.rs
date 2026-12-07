//! Reels: Clip Builder (ffmpeg), Beat Markers and Reel Stats.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};

use dj_core::clip::ClipRequest;
use dj_core::config::ReelsConfig;
use dj_core::markers::{MarkerReport, Strength};
use dj_core::reels::{self, NewReel};
use eframe::egui::{self, Align, CornerRadius, Layout, Rect, RichText, Sense, Ui, Vec2};

use crate::app::{Action, Shared};
use crate::theme::{self, BORDER, DIVIDER, TEXT, TEXT_2, TEXT_3};
use crate::widgets;

/// The three parts of the page, also the chips at the top.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Section {
    Clip,
    Markers,
    Stats,
}

impl Section {
    const ALL: [Section; 3] = [Section::Clip, Section::Markers, Section::Stats];

    fn label(self) -> &'static str {
        match self {
            Section::Clip => "Clip Builder",
            Section::Markers => "Beat Markers",
            Section::Stats => "Reel Stats",
        }
    }
}

/// Which file a picker or a dropped file is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileSlot {
    Video,
    Recording,
    Subtitles,
    /// A WAV to look for cut points in.
    Markers,
}

/// Work running on another thread, with its share done in thousandths.
pub struct Task<T> {
    pub label: String,
    rx: Receiver<Result<T, String>>,
    progress: Arc<AtomicU32>,
}

impl<T: Send + 'static> Task<T> {
    pub fn spawn(
        ctx: &egui::Context,
        label: String,
        work: impl FnOnce(&mut dyn FnMut(f32)) -> Result<T, String> + Send + 'static,
    ) -> Self {
        let (tx, rx) = channel();
        let progress = Arc::new(AtomicU32::new(0));
        let shared = Arc::clone(&progress);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut last = 0;
            let result = work(&mut |f| {
                let permille = (f.clamp(0.0, 1.0) * 1000.0) as u32;
                shared.store(permille, Ordering::Relaxed);
                if permille >= last + 10 {
                    last = permille;
                    ctx.request_repaint();
                }
            });
            // The receiver may be gone if the window closed; nothing to do then.
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        Self {
            label,
            rx,
            progress,
        }
    }

    pub fn progress(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 / 1000.0
    }

    fn try_take(&self) -> Option<Result<T, String>> {
        self.rx.try_recv().ok()
    }

    /// Blocks until the work is done (used by tests).
    #[cfg(test)]
    pub fn wait(&self) -> Option<Result<T, String>> {
        self.rx.recv().ok()
    }
}

/// UI state of the Reels page.
pub struct ReelsView {
    pub section: Section,
    scroll_to: Option<Section>,
    // Clip Builder
    pub video: String,
    pub recording: String,
    pub offset: String,
    pub start: String,
    pub title: String,
    pub subtitles: String,
    pub clip_job: Option<Task<PathBuf>>,
    pub clip_done: Option<PathBuf>,
    pub clip_error: Option<String>,
    // Beat Markers
    pub markers_job: Option<Task<MarkerReport>>,
    pub markers: Option<MarkerReport>,
    pub markers_error: Option<String>,
    // Reel Stats
    pub adding: bool,
    pub day: String,
    pub category: String,
    pub views: String,
    pub followers: String,
    pub reel_title: String,
    pub reel_error: Option<String>,
    pub show_all: bool,
}

impl Default for ReelsView {
    fn default() -> Self {
        Self {
            section: Section::Clip,
            scroll_to: None,
            video: String::new(),
            recording: String::new(),
            offset: "0".into(),
            start: String::new(),
            title: String::new(),
            subtitles: String::new(),
            clip_job: None,
            clip_done: None,
            clip_error: None,
            markers_job: None,
            markers: None,
            markers_error: None,
            adding: false,
            day: String::new(),
            category: String::new(),
            views: String::new(),
            followers: String::new(),
            reel_title: String::new(),
            reel_error: None,
            show_all: false,
        }
    }
}

/// Shown reels before "Show all".
const RECENT: usize = 6;

fn path_text(p: &Path) -> String {
    p.display().to_string()
}

impl ReelsView {
    pub fn start_clip(&mut self, ctx: &egui::Context, req: ClipRequest, cfg: ReelsConfig) {
        if self.clip_job.is_some() {
            return;
        }
        self.clip_error = None;
        self.clip_done = None;
        let label = req
            .video
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.clip_job = Some(Task::spawn(ctx, label, move |p| {
            dj_core::clip::build(&req, &cfg, p).map_err(|e| e.to_string())
        }));
    }

    pub fn start_markers(&mut self, ctx: &egui::Context, path: PathBuf, cfg: ReelsConfig) {
        if self.markers_job.is_some() {
            return;
        }
        self.markers_error = None;
        self.section = Section::Markers;
        self.markers_job = Some(Task::spawn(ctx, path_text(&path), move |p| {
            dj_core::markers::analyze(&path, &cfg, p).map_err(|e| e.to_string())
        }));
    }

    /// Takes finished results of the background work.
    pub fn poll(&mut self) {
        if let Some(r) = self.clip_job.as_ref().and_then(Task::try_take) {
            self.clip_job = None;
            match r {
                Ok(p) => self.clip_done = Some(p),
                Err(e) => self.clip_error = Some(e),
            }
        }
        if let Some(r) = self.markers_job.as_ref().and_then(Task::try_take) {
            self.markers_job = None;
            match r {
                Ok(m) => self.markers = Some(m),
                Err(e) => self.markers_error = Some(e),
            }
        }
    }

    /// Waits for both jobs (used by tests).
    #[cfg(test)]
    pub fn wait(&mut self) {
        if let Some(r) = self.clip_job.take().and_then(|j| j.wait()) {
            match r {
                Ok(p) => self.clip_done = Some(p),
                Err(e) => self.clip_error = Some(e),
            }
        }
        if let Some(r) = self.markers_job.take().and_then(|j| j.wait()) {
            match r {
                Ok(m) => self.markers = Some(m),
                Err(e) => self.markers_error = Some(e),
            }
        }
    }

    /// Puts a chosen or dropped file into its field.
    pub fn set_file(&mut self, slot: FileSlot, path: &Path) {
        let text = path_text(path);
        match slot {
            FileSlot::Video => self.video = text,
            FileSlot::Recording => self.recording = text,
            FileSlot::Subtitles => self.subtitles = text,
            FileSlot::Markers => {}
        }
        self.section = Section::Clip;
    }

    /// The slot for a dropped file: WAV goes to the recording, text to subtitles, else video.
    pub fn slot_for(path: &Path) -> FileSlot {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "wav" | "wave" => FileSlot::Recording,
            "txt" | "srt" => FileSlot::Subtitles,
            _ => FileSlot::Video,
        }
    }

    pub fn clear_reel_form(&mut self) {
        self.adding = false;
        self.category.clear();
        self.views.clear();
        self.followers.clear();
        self.reel_title.clear();
        self.reel_error = None;
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut ReelsView, actions: &mut Vec<Action>) {
    view.poll();
    let accent = shared.accent;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
        for s in Section::ALL {
            if widgets::filter_chip(ui, s.label(), view.section == s, accent).clicked() {
                view.section = s;
                view.scroll_to = Some(s);
            }
        }
    });

    widgets::grid(ui, 2, 320.0, 24.0, |ui, i| {
        let rect = if i == 0 {
            clip_card(ui, shared, view, actions)
        } else {
            markers_card(ui, shared, view, actions)
        };
        let s = if i == 0 {
            Section::Clip
        } else {
            Section::Markers
        };
        scroll_if_asked(ui, view, s, rect);
    });
    let rect = stats_card(ui, shared, view, actions);
    scroll_if_asked(ui, view, Section::Stats, rect);
}

fn scroll_if_asked(ui: &Ui, view: &mut ReelsView, section: Section, rect: Rect) {
    if view.scroll_to == Some(section) {
        ui.scroll_to_rect(rect, Some(Align::TOP));
        view.scroll_to = None;
    }
}

fn text_field(
    ui: &mut Ui,
    value: &mut String,
    salt: &str,
    width: f32,
    hint: &str,
    mono: bool,
) -> egui::Response {
    let font = if mono {
        theme::mono(14.0)
    } else {
        theme::body(14.0)
    };
    ui.add(
        egui::TextEdit::singleline(value)
            .id_salt(salt)
            .font(font)
            .hint_text(hint)
            .desired_width(width)
            .margin(Vec2::new(12.0, 10.0)),
    )
}

/// Labelled path field with a "Choose" button on the right.
fn file_field(
    ui: &mut Ui,
    label: &str,
    value: &mut String,
    salt: &str,
    hint: &str,
    slot: FileSlot,
    actions: &mut Vec<Action>,
) {
    let full = ui.available_width();
    widgets::field(ui, label, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let resp = text_field(ui, value, salt, (full - 92.0).max(120.0), hint, false);
            if widgets::tertiary_button(ui, "Choose")
                .on_hover_text(format!("Choose the {}", label.to_lowercase()))
                .clicked()
            {
                actions.push(Action::ChooseReelFile(slot));
            }
            resp
        })
        .inner
    });
}

fn clip_card(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut ReelsView,
    actions: &mut Vec<Action>,
) -> Rect {
    let accent = shared.accent;
    ui.scope(|ui| {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, "Clip Builder");
        file_field(
            ui,
            "Phone video",
            &mut view.video,
            "reel-video",
            "Choose or drop a phone video",
            FileSlot::Video,
            actions,
        );
        file_field(
            ui,
            "Recording (WAV from rekordbox)",
            &mut view.recording,
            "reel-wav",
            "Choose or drop the WAV recording",
            FileSlot::Recording,
            actions,
        );
        let full = ui.available_width();
        let half = (full - 12.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.allocate_ui(Vec2::new(half, 70.0), |ui| {
                widgets::field(ui, "Audio offset (seconds)", |ui| {
                    text_field(ui, &mut view.offset, "reel-offset", half, "0.42", true)
                })
                .on_hover_text("Added to the clip start. Positive if the music in the clip should start later in the recording.");
            });
            ui.allocate_ui(Vec2::new(half, 70.0), |ui| {
                widgets::field(ui, "Clip start (seconds)", |ui| {
                    text_field(ui, &mut view.start, "reel-start", half, "1832 or 30:32", true)
                })
                .on_hover_text("Where the phone video starts in the recording.");
            });
        });
        widgets::field(ui, "Title text, first 2 seconds", |ui| {
            text_field(
                ui,
                &mut view.title,
                "reel-title",
                full,
                "Bass swap on the drop",
                false,
            )
        });
        file_field(
            ui,
            "Subtitles (optional text file)",
            &mut view.subtitles,
            "reel-subs",
            "Text file, one line per subtitle: 0:05 Text",
            FileSlot::Subtitles,
            actions,
        );
        ui.label(widgets::muted(
            "Output: 1080 by 1920 pixels, 9:16. Needs ffmpeg on this computer.",
        ));

        if let Some(job) = &view.clip_job {
            let p = job.progress();
            widgets::card_header(
                ui,
                &format!("Building {}", job.label),
                &format!("{:.0} %", p * 100.0),
            );
            widgets::progress_bar(ui, p, 8.0, accent, "Building the clip");
        } else {
            let w = ui.available_width();
            let build = ui.add_sized(
                [w, 38.0],
                egui::Button::new(
                    RichText::new("Build clip")
                        .font(theme::medium(14.0))
                        .color(theme::ON_ACCENT),
                )
                .fill(accent)
                .corner_radius(CornerRadius::same(8)),
            );
            if build.clicked() {
                match ClipRequest::from_fields(
                    &view.video,
                    &view.recording,
                    &view.offset,
                    &view.start,
                    &view.title,
                    &view.subtitles,
                ) {
                    Ok(req) => actions.push(Action::BuildClip(req)),
                    Err(e) => {
                        view.clip_error = Some(e.to_string());
                        view.clip_done = None;
                    }
                }
            }
        }
        if let Some(e) = &view.clip_error {
            widgets::warning_row(ui, "Clip", e);
        }
        if let Some(out) = &view.clip_done {
            egui::Frame::new()
                .fill(theme::SURFACE_2)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 6.0;
                    ui.label(
                        RichText::new("Clip saved")
                            .font(theme::medium(15.0))
                            .color(accent),
                    );
                    ui.label(
                        RichText::new(path_text(out))
                            .font(theme::mono(13.0))
                            .color(TEXT_2),
                    );
                    if widgets::link_button(ui, "Copy path").clicked() {
                        ui.ctx().copy_text(path_text(out));
                    }
                });
        }
    });
    })
    .response
    .rect
}

fn markers_card(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut ReelsView,
    actions: &mut Vec<Action>,
) -> Rect {
    let accent = shared.accent;
    ui.scope(|ui| {
    widgets::card_with(ui, BORDER, egui::Margin::same(24), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        widgets::section_label(ui, "Beat Markers · suggested cut points");
        ui.add_space(12.0);
        if let Some(job) = &view.markers_job {
            ui.spacing_mut().item_spacing.y = 10.0;
            widgets::card_header(ui, "Analyzing", &format!("{:.0} %", job.progress() * 100.0));
            ui.label(
                RichText::new(&job.label)
                    .font(theme::body(14.0))
                    .color(TEXT_2),
            );
            widgets::progress_bar(ui, job.progress(), 8.0, accent, "Finding cut points");
            return;
        }
        if let Some(e) = &view.markers_error {
            widgets::warning_row(ui, "Error", e);
            ui.add_space(12.0);
        }
        match &view.markers {
            None => {
                ui.label(widgets::muted(
                    "Choose a WAV recording. The toolbox looks for moments where the kick and bass come back: drops and ends of breaks, good places to cut a reel.",
                ));
                ui.add_space(16.0);
                if widgets::secondary_button(ui, accent, "Analyze a WAV").clicked() {
                    actions.push(Action::ChooseReelFile(FileSlot::Markers));
                }
            }
            Some(r) => {
                let name = r
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                ui.label(widgets::muted(format!(
                    "{name} · {} · {} cut point{}",
                    dj_core::clock::fmt_length(r.duration_s),
                    r.markers.len(),
                    if r.markers.len() == 1 { "" } else { "s" }
                )));
                ui.add_space(4.0);
                if r.markers.is_empty() {
                    ui.add_space(8.0);
                    ui.label(widgets::muted(
                        "No clear energy jumps found. Lower [reels] marker_db in dj.toml to see smaller ones.",
                    ));
                }
                let mut use_start = None;
                let count = r.markers.len();
                for (i, m) in r.markers.iter().enumerate() {
                    let widths = [
                        90.0,
                        (ui.available_width() - 90.0 - 70.0 - 24.0).max(60.0),
                        70.0,
                    ];
                    let rect = widgets::table_row_h(ui, &widths, 12.0, 46.0, |ui, c| match c {
                        0 => {
                            ui.label(
                                RichText::new(m.time_text())
                                    .font(theme::mono(14.0))
                                    .color(TEXT),
                            );
                        }
                        1 => {
                            ui.label(
                                RichText::new(m.description())
                                    .font(theme::body(14.0))
                                    .color(TEXT),
                            );
                        }
                        _ => {
                            let color = if m.strength == Strength::Strong {
                                accent
                            } else {
                                TEXT_2
                            };
                            ui.label(
                                RichText::new(m.strength.label())
                                    .font(theme::mono(14.0))
                                    .color(color),
                            );
                        }
                    });
                    if i + 1 < count {
                        widgets::divider(ui, DIVIDER);
                    }
                    let (a, b) = m.clip_window(r.duration_s);
                    let resp = ui
                        .interact(rect, ui.scope_id().with(("marker", i)), Sense::click())
                        .on_hover_text(format!(
                            "Suggested reel {}–{}. Click to use {} as the clip start.",
                            dj_core::clock::fmt_clock(a, false),
                            dj_core::clock::fmt_clock(b, false),
                            dj_core::clock::fmt_clock(a, false)
                        ));
                    if resp.hovered() {
                        ui.painter().rect_stroke(
                            rect.expand2(Vec2::new(6.0, 0.0)),
                            CornerRadius::same(6),
                            egui::Stroke::new(1.0, theme::BORDER_STRONG),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if resp.has_focus() {
                        widgets::focus_ring(ui, rect, accent);
                    }
                    if resp.clicked() {
                        use_start = Some(a);
                    }
                }
                if let Some(a) = use_start {
                    view.start = format!("{a:.0}");
                    view.recording = path_text(&r.path);
                    view.section = Section::Clip;
                }
                ui.add_space(16.0);
                if widgets::secondary_button(ui, accent, "Analyze another WAV").clicked() {
                    actions.push(Action::ChooseReelFile(FileSlot::Markers));
                }
            }
        }
    });
    })
    .response
    .rect
}

fn stats_card(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut ReelsView,
    actions: &mut Vec<Action>,
) -> Rect {
    let accent = shared.accent;
    let all = &shared.user.reels;
    ui.scope(|ui| {
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section_label(ui, "Reel Stats · average views by category");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !view.adding && widgets::tertiary_button(ui, "Add a reel").clicked() {
                    view.adding = true;
                    if view.day.is_empty() {
                        view.day = shared.user.today.map(|d| d.to_string()).unwrap_or_default();
                    }
                }
            });
        });
        if view.adding {
            reel_form(ui, shared, view, actions);
        }
        let stats = reels::category_stats(all);
        if stats.is_empty() {
            ui.label(widgets::muted(
                "No reels yet. Add each reel with its views and new followers to see which category works best.",
            ));
            return;
        }
        let top = stats.first().map_or(1.0, |s| s.avg_views.max(1.0));
        for s in &stats {
            let w = ui.available_width();
            let bar_w = (w - 130.0 - 90.0 - 24.0).max(40.0);
            let row = ui.allocate_ui_with_layout(
                Vec2::new(w, 22.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(130.0, 20.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(130.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&s.category)
                                        .font(theme::body(14.0))
                                        .color(TEXT),
                                )
                                .truncate(),
                            );
                        },
                    );
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 8.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(rect, CornerRadius::same(4), BORDER);
                    let f = (s.avg_views / top).clamp(0.0, 1.0) as f32;
                    if f > 0.0 {
                        let fill = Rect::from_min_size(
                            rect.min,
                            Vec2::new((rect.width() * f).max(4.0), 8.0),
                        );
                        p.rect_filled(fill, CornerRadius::same(4), accent);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(reels::fmt_count(s.avg_views))
                                .font(theme::mono(14.0))
                                .color(TEXT),
                        );
                    });
                },
            );
            row.response.on_hover_text(format!(
                "{}: {} reel{}, {} views and {:.1} new followers on average",
                s.category,
                s.reels,
                if s.reels == 1 { "" } else { "s" },
                reels::fmt_count(s.avg_views),
                s.avg_followers
            ));
        }
        ui.add_space(4.0);
        widgets::divider(ui, DIVIDER);
        recent_reels(ui, view, all, actions);
    });
    })
    .response
    .rect
}

fn reel_form(ui: &mut Ui, shared: &Shared<'_>, view: &mut ReelsView, actions: &mut Vec<Action>) {
    let mut submit = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
        widgets::field(ui, "Date", |ui| {
            text_field(ui, &mut view.day, "reel-day", 120.0, "2026-12-04", true)
        });
        widgets::field(ui, "Category", |ui| {
            text_field(
                ui,
                &mut view.category,
                "reel-cat",
                180.0,
                "Mixing clips",
                false,
            )
        });
        widgets::field(ui, "Views", |ui| {
            text_field(ui, &mut view.views, "reel-views", 100.0, "1240", true)
        });
        widgets::field(ui, "New followers", |ui| {
            text_field(ui, &mut view.followers, "reel-followers", 100.0, "12", true)
        });
        let r = widgets::field(ui, "Title (optional)", |ui| {
            text_field(
                ui,
                &mut view.reel_title,
                "reel-name",
                200.0,
                "Bass swap",
                false,
            )
        });
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        for c in reels::categories(&shared.user.reels).into_iter().take(8) {
            let selected = view.category.trim().eq_ignore_ascii_case(&c);
            if widgets::choice_chip(ui, &c, selected, shared.accent).clicked() {
                view.category = c;
            }
        }
    });
    ui.horizontal(|ui| {
        if widgets::primary_button(ui, shared.accent, "Add reel").clicked() {
            submit = true;
        }
        if widgets::tertiary_button(ui, "Cancel").clicked() {
            view.clear_reel_form();
        }
    });
    if let Some(e) = &view.reel_error {
        widgets::warning_row(ui, "Input", e);
    }
    if submit {
        match NewReel::from_fields(
            &view.day,
            &view.category,
            &view.views,
            &view.followers,
            &view.reel_title,
        ) {
            Ok(r) => actions.push(Action::AddReel(r)),
            Err(e) => view.reel_error = Some(e.to_string()),
        }
    }
}

fn recent_reels(ui: &mut Ui, view: &mut ReelsView, all: &[reels::Reel], actions: &mut Vec<Action>) {
    widgets::section_label(ui, "Recent reels");
    let shown = if view.show_all {
        all.len()
    } else {
        all.len().min(RECENT)
    };
    for r in &all[..shown] {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.label(
                RichText::new(r.day.short())
                    .font(theme::mono(13.0))
                    .color(TEXT_2),
            );
            let name = if r.title.is_empty() {
                r.category.clone()
            } else {
                format!("{} · {}", r.category, r.title)
            };
            ui.label(RichText::new(name).font(theme::body(14.0)).color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::link_button(ui, "Remove")
                    .on_hover_text("Remove this reel from the stats")
                    .clicked()
                {
                    actions.push(Action::DeleteReel(r.id));
                }
                ui.label(
                    RichText::new(format!(
                        "{} views · +{} followers",
                        reels::fmt_count(r.views as f64),
                        r.followers
                    ))
                    .font(theme::mono(13.0))
                    .color(TEXT_3),
                );
            });
        });
    }
    if all.len() > RECENT
        && !view.show_all
        && widgets::link_button(ui, &format!("Show all {} reels", all.len())).clicked()
    {
        view.show_all = true;
    }
}
