//! Application state, background loading, navigation and the page shell.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};

use std::collections::HashMap;

use dj_core::check::{CheckOptions, CheckReport, IssueGroup, IssueKind};
use dj_core::config::Config;
use dj_core::db::{BackupStatus, ImportRecord, SetInfo, SetItem, TransitionNote};
use dj_core::prep::PrepReport;
use dj_core::summary::Summary;
use dj_core::{Library, Workspace, prep, summary};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, Role, Sense,
    Stroke, Ui, Vec2, WidgetInfo,
};

use crate::pages;
use crate::theme::{self, BG, SIDEBAR, SURFACE_2, TEXT, TEXT_3};
use crate::widgets;

/// One screen of the app (see `design-reference/DESIGN.md`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Finder,
    Planner,
    Sorter,
    Bridge,
    Library,
    Prep,
    Wishlist,
    Report,
    Tracklist,
    Loudness,
    Practice,
    Gig,
    Calc,
    Reels,
}

impl Page {
    pub const ALL: [Page; 15] = [
        Page::Home,
        Page::Finder,
        Page::Planner,
        Page::Sorter,
        Page::Bridge,
        Page::Library,
        Page::Prep,
        Page::Wishlist,
        Page::Report,
        Page::Tracklist,
        Page::Loudness,
        Page::Practice,
        Page::Gig,
        Page::Calc,
        Page::Reels,
    ];

    /// Key from `DESIGN.md` (`home`, `finder`, …, `calc`, `reels`).
    pub fn key(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::Finder => "finder",
            Page::Planner => "planner",
            Page::Sorter => "sorter",
            Page::Bridge => "bridge",
            Page::Library => "library",
            Page::Prep => "prep",
            Page::Wishlist => "wishlist",
            Page::Report => "report",
            Page::Tracklist => "tracklist",
            Page::Loudness => "loudness",
            Page::Practice => "practice",
            Page::Gig => "gig",
            Page::Calc => "calc",
            Page::Reels => "reels",
        }
    }

    pub fn from_key(key: &str) -> Option<Page> {
        let k = key.trim().to_lowercase();
        Page::ALL.into_iter().find(|p| p.key() == k)
    }

    pub fn label(self) -> &'static str {
        match self {
            Page::Home => "Home",
            Page::Finder => "Track Finder",
            Page::Planner => "Set Planner",
            Page::Sorter => "Auto Sorter",
            Page::Bridge => "Bridge Builder",
            Page::Library => "Library Check",
            Page::Prep => "Track Prep",
            Page::Wishlist => "Wishlist",
            Page::Report => "Set Report",
            Page::Tracklist => "Tracklist",
            Page::Loudness => "Loudness Check",
            Page::Practice => "Practice Log",
            Page::Gig => "Gig Checklists",
            Page::Calc => "Calculators",
            Page::Reels => "Reels",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Page::Home => "Import your rekordbox export and see what is in your collection.",
            Page::Finder => "Pick a track and see matching next tracks by key and tempo.",
            Page::Planner => "Tracks in order, energy per track, warnings for jumps.",
            Page::Sorter => {
                "Suggests an order for a pool of tracks: rising tempo, as many harmonic transitions as possible."
            }
            Page::Bridge => {
                "Pick a start and an end track. The tool finds tracks in between that raise the tempo evenly and fit harmonically."
            }
            Page::Library => {
                "Duplicates, missing keys and tags, low quality and missing files in your collection."
            }
            Page::Prep => "See which tracks have intro, break, drop and outro cues set.",
            Page::Wishlist => "Tracks you want to buy, with tempo, key and where to find them.",
            Page::Report => "BPM curve, key order and most played tracks for a playlist.",
            Page::Tracklist => {
                "Turn a playlist into a tracklist with timestamps, ready to paste into Mixcloud."
            }
            Page::Loudness => {
                "Check a WAV recording before you upload it: loudness, peaks and sudden jumps."
            }
            Page::Practice => {
                "Log each session with a goal and a short note. Watch your weeks add up."
            }
            Page::Gig => {
                "Templates for before, during and after a gig. Tick items off and add your own."
            }
            Page::Calc => "Small helpers for bars, loops and tempo changes.",
            Page::Reels => {
                "Build a clip from phone video and your recording, find drop moments and track what works."
            }
        }
    }
}

/// Sidebar entries in the order of `pages/Sidebar.dc.html`.
enum Nav {
    Heading(&'static str),
    Link(Page),
}

const NAV: [Nav; 19] = [
    Nav::Link(Page::Home),
    Nav::Heading("SETS"),
    Nav::Link(Page::Finder),
    Nav::Link(Page::Planner),
    Nav::Link(Page::Sorter),
    Nav::Link(Page::Bridge),
    Nav::Heading("LIBRARY"),
    Nav::Link(Page::Library),
    Nav::Link(Page::Prep),
    Nav::Link(Page::Wishlist),
    Nav::Heading("RECORDINGS"),
    Nav::Link(Page::Report),
    Nav::Link(Page::Tracklist),
    Nav::Link(Page::Loudness),
    Nav::Heading("MORE"),
    Nav::Link(Page::Practice),
    Nav::Link(Page::Gig),
    Nav::Link(Page::Calc),
    Nav::Link(Page::Reels),
];

/// Start options from the command line (`kovar --page finder --track Kaltfront`).
#[derive(Clone, Debug, Default)]
pub struct StartOptions {
    pub page: Option<Page>,
    /// Current track of the Track Finder (TrackID or search words).
    pub track: Option<String>,
    /// Saved set to open in the Set Planner.
    pub set: Option<String>,
    /// Source playlist of the Auto Sorter (runs it right away).
    pub playlist: Option<String>,
    /// Start and end track of the Bridge Builder.
    pub from: Option<String>,
    pub to: Option<String>,
    /// WAV file to measure on the Loudness Check page.
    pub wav: Option<PathBuf>,
    /// WAV file to look for cut points in (Reels page).
    pub drops: Option<PathBuf>,
}

/// Everything computed from the current export.
pub struct Loaded {
    pub path: PathBuf,
    pub lib: Library,
    pub config: Config,
    pub summary: Summary,
    pub check: CheckReport,
    pub prep: PrepReport,
}

/// Your own data from `dj.db`: energy levels, transition notes, saved sets.
#[derive(Default)]
pub struct UserData {
    pub energies: HashMap<String, u8>,
    pub notes: Vec<TransitionNote>,
    pub sets: Vec<SetInfo>,
    /// Today's local date (from the database).
    pub today: Option<dj_core::date::Date>,
    pub sessions: Vec<dj_core::practice::Session>,
    pub wishlist: Vec<dj_core::wishlist::WishItem>,
    /// Ticked items per checklist template.
    pub gig_checks: HashMap<String, std::collections::HashSet<String>>,
    pub gig_items: Vec<dj_core::gigs::CustomItem>,
    pub reels: Vec<dj_core::reels::Reel>,
}

impl UserData {
    /// The note for mixing `from` into `to`, if any.
    pub fn note(&self, from: &str, to: &str) -> Option<&TransitionNote> {
        self.notes
            .iter()
            .find(|n| n.from_id == from && n.to_id == to)
    }
}

/// Feedback shown at the top of the main area.
#[derive(Clone, Debug, PartialEq)]
pub enum Flash {
    Notice(String),
    Error(String),
}

/// What the user asked for during a frame; applied after drawing.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Go(Page),
    ChooseFile,
    Import(PathBuf),
    Reload,
    ConfirmBackup,
    SetAccent(String),
    Ignore(IssueKind, String),
    Restore(IssueKind, String),
    ExportCsv,
    DismissFlash,
    SaveNote {
        from: String,
        to: String,
        text: String,
        rating: Option<u8>,
    },
    DeleteNote {
        from: String,
        to: String,
    },
    SetEnergy(String, Option<u8>),
    SaveSet,
    LoadSet(i64),
    DeleteSet(i64),
    NewSet,
    /// Replace the Set Planner's tracks and open it.
    OpenInPlanner {
        name: String,
        items: Vec<SetItem>,
    },
    /// Append one track to the Set Planner.
    AddToSet(String),
    AddSession(dj_core::practice::NewSession),
    DeleteSession(i64),
    AddWish(dj_core::wishlist::NewWish),
    SetWishStatus(i64, dj_core::wishlist::Status),
    DeleteWish(i64),
    /// Tick or untick a checklist item.
    CheckGig {
        template: String,
        item: String,
        done: bool,
    },
    AddGigItem {
        template: String,
        group: String,
        text: String,
    },
    DeleteGigItem(i64),
    /// Untick every item of a checklist.
    ResetGig(String),
    /// Pick a WAV file for the Loudness Check.
    ChooseWav,
    /// Opens a file picker for a field of the Reels page.
    ChooseReelFile(pages::reels::FileSlot),
    /// A chosen or dropped file for the Reels page.
    ReelFile(pages::reels::FileSlot, PathBuf),
    BuildClip(dj_core::clip::ClipRequest),
    FindMarkers(PathBuf),
    AddReel(dj_core::reels::NewReel),
    DeleteReel(i64),
    /// Measure a WAV file (runs in the background).
    AnalyzeWav(PathBuf),
    /// Save text through a file dialog.
    ExportText {
        title: String,
        file_name: String,
        text: String,
    },
}

/// Prep table filter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PrepFilter {
    Incomplete,
    All,
    Complete,
}

/// UI state that is not data: filters, inputs, paging.
pub struct ViewState {
    pub path_input: String,
    pub lib_group: Option<IssueGroup>,
    pub lib_show_ignored: bool,
    pub lib_check_files: bool,
    pub lib_limit: usize,
    pub prep_filter: PrepFilter,
    pub prep_search: String,
    pub prep_limit: usize,
    pub finder: pages::finder::FinderView,
    pub planner: pages::planner::PlannerView,
    pub sorter: pages::sorter::SorterView,
    pub bridge: pages::bridge::BridgeView,
    pub report: pages::report::ReportView,
    pub tracklist: pages::tracklist::TracklistView,
    pub loudness: pages::loudness::LoudnessView,
    pub practice: pages::practice::PracticeView,
    pub wishlist: pages::wishlist::WishlistView,
    pub gig: pages::gig::GigView,
    pub calc: pages::calc::CalcView,
    pub reels: pages::reels::ReelsView,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            path_input: String::new(),
            lib_group: None,
            lib_show_ignored: false,
            lib_check_files: true,
            lib_limit: PAGE_ROWS,
            prep_filter: PrepFilter::Incomplete,
            prep_search: String::new(),
            prep_limit: PAGE_ROWS,
            finder: Default::default(),
            planner: Default::default(),
            sorter: Default::default(),
            bridge: Default::default(),
            report: Default::default(),
            tracklist: Default::default(),
            loudness: Default::default(),
            practice: Default::default(),
            wishlist: Default::default(),
            gig: Default::default(),
            calc: Default::default(),
            reels: Default::default(),
        }
    }
}

/// Rows shown per "Show more" step in long tables.
pub const PAGE_ROWS: usize = 200;

/// Read-only data handed to the page functions.
pub struct Shared<'a> {
    pub accent: Color32,
    pub accent_hex: &'a str,
    pub data: Option<&'a Loaded>,
    pub backup: Option<&'a BackupStatus>,
    pub last_import: Option<&'a ImportRecord>,
    pub busy: Option<&'a str>,
    pub files_hovered: bool,
    pub user: &'a UserData,
    /// Changes whenever the collection or your data changes (for caches in pages).
    pub generation: u64,
    /// WAV file being measured and the share done.
    pub wav_job: Option<(&'a std::path::Path, f32)>,
}

enum Job {
    Import(PathBuf),
    Reload,
}

struct JobOutput {
    result: Result<Loaded, String>,
    imported: bool,
}

/// A Loudness Check running on a worker thread.
struct WavJob {
    path: PathBuf,
    rx: Receiver<Result<dj_core::loudness::LoudnessReport, String>>,
    /// Share done in thousandths.
    progress: Arc<AtomicU32>,
}

pub struct KovarApp {
    pub(crate) ws: Workspace,
    pub(crate) accent_hex: String,
    pub(crate) accent: Color32,
    pub(crate) page: Page,
    pub(crate) flash: Option<Flash>,
    pub(crate) data: Option<Loaded>,
    pub(crate) view: ViewState,
    backup: Option<BackupStatus>,
    last_import: Option<ImportRecord>,
    job: Option<(Receiver<JobOutput>, String)>,
    ctx: egui::Context,
    pub(crate) user: UserData,
    generation: u64,
    /// Start options that need the collection; applied once it is loaded.
    pending: Option<StartOptions>,
    wav_job: Option<WavJob>,
}

impl KovarApp {
    /// Sets up fonts and style, reads settings and starts loading the last export.
    pub fn new(ctx: &egui::Context, ws: Workspace) -> Self {
        theme::install_fonts(ctx);
        let mut app = Self {
            ws,
            accent_hex: dj_core::db::ACCENTS[0].0.to_string(),
            accent: theme::parse_hex(dj_core::db::ACCENTS[0].0),
            page: Page::Home,
            flash: None,
            data: None,
            view: ViewState::default(),
            backup: None,
            last_import: None,
            job: None,
            ctx: ctx.clone(),
            user: UserData::default(),
            generation: 0,
            pending: None,
            wav_job: None,
        };
        match app.ws.db() {
            Ok(db) => {
                if let Ok(a) = db.accent() {
                    app.accent = theme::parse_hex(&a);
                    app.accent_hex = a;
                }
            }
            Err(e) => {
                app.flash = Some(Flash::Error(format!(
                    "Could not open the database {}: {e}",
                    app.ws.db_path.display()
                )));
            }
        }
        theme::apply_style(ctx, app.accent);
        app.refresh_settings();
        if app.last_import.is_some() {
            app.start_job(Job::Reload);
        }
        app
    }

    fn refresh_settings(&mut self) {
        if let Ok(db) = self.ws.db() {
            self.backup = db.backup_status().ok();
            self.last_import = db.last_import().ok().flatten();
        }
        self.refresh_user();
    }

    /// Reloads energy levels, notes and saved sets from `dj.db`.
    fn refresh_user(&mut self) {
        let loaded = self.ws.db().and_then(|db| {
            let mut gig_checks = HashMap::new();
            for t in &dj_core::gigs::TEMPLATES {
                gig_checks.insert(t.key.to_string(), db.gig_checks(t.key)?);
            }
            Ok(UserData {
                energies: db.energies()?,
                notes: db.notes()?,
                sets: db.sets()?,
                today: Some(db.today()?),
                sessions: db.sessions()?,
                wishlist: db.wishlist()?,
                gig_checks,
                gig_items: db.gig_items()?,
                reels: db.reels()?,
            })
        });
        match loaded {
            Ok(u) => self.user = u,
            Err(e) => self.flash = Some(Flash::Error(e.to_string())),
        }
        self.generation += 1;
    }

    fn start_job(&mut self, job: Job) {
        let label = match &job {
            Job::Import(p) => format!("Reading {}", p.display()),
            Job::Reload => "Reading your collection".to_string(),
        };
        let (tx, rx) = channel();
        let ws = self.ws.clone();
        let check_files = self.view.lib_check_files;
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let imported = matches!(job, Job::Import(_));
            let result = compute(&ws, job, check_files).map_err(|e| e.to_string());
            // The receiver may be gone if the window closed; nothing to do then.
            let _ = tx.send(JobOutput { result, imported });
            ctx.request_repaint();
        });
        self.job = Some((rx, label));
    }

    /// Blocks until the running job is done (used by tests).
    #[cfg(test)]
    pub fn wait_for_job(&mut self) {
        if let Some((rx, _)) = self.job.take()
            && let Ok(out) = rx.recv()
        {
            self.finish_job(out);
        }
    }

    fn poll_job(&mut self) {
        let done = match &self.job {
            Some((rx, _)) => rx.try_recv().ok(),
            None => None,
        };
        if let Some(out) = done {
            self.job = None;
            self.finish_job(out);
        }
    }

    fn start_wav_job(&mut self, path: PathBuf) {
        if self.wav_job.is_some() {
            return;
        }
        let cfg = match self.ws.config() {
            Ok(c) => c.loudness,
            Err(e) => {
                self.view.loudness.error = Some(e.to_string());
                return;
            }
        };
        let (tx, rx) = channel();
        let progress = Arc::new(AtomicU32::new(0));
        let shared = Arc::clone(&progress);
        let ctx = self.ctx.clone();
        let p = path.clone();
        std::thread::spawn(move || {
            let mut last = 0;
            let result = dj_core::loudness::analyze(&p, &cfg, &mut |f| {
                let permille = (f * 1000.0) as u32;
                shared.store(permille, Ordering::Relaxed);
                if permille >= last + 10 {
                    last = permille;
                    ctx.request_repaint();
                }
            })
            .map_err(|e| e.to_string());
            // The receiver may be gone if the window closed; nothing to do then.
            let _ = tx.send(result);
            ctx.request_repaint();
        });
        self.view.loudness.error = None;
        self.wav_job = Some(WavJob { path, rx, progress });
    }

    fn poll_wav_job(&mut self) {
        let done = self.wav_job.as_ref().and_then(|j| j.rx.try_recv().ok());
        if let Some(result) = done {
            self.finish_wav_job(result);
        }
    }

    fn finish_wav_job(&mut self, result: Result<dj_core::loudness::LoudnessReport, String>) {
        self.wav_job = None;
        let view = &mut self.view.loudness;
        match result {
            Ok(r) => {
                view.result = Some(r);
                view.error = None;
                view.show_all_events = false;
            }
            Err(e) => view.error = Some(e),
        }
    }

    /// Blocks until the running Loudness Check is done (used by tests).
    #[cfg(test)]
    pub fn wait_for_wav(&mut self) {
        if let Some(job) = self.wav_job.as_ref()
            && let Ok(result) = job.rx.recv()
        {
            self.finish_wav_job(result);
        }
    }

    fn finish_job(&mut self, out: JobOutput) {
        match out.result {
            Ok(loaded) => {
                if out.imported {
                    self.flash = Some(Flash::Notice(format!(
                        "Imported {} tracks and {} playlists from {}.",
                        widgets::thousands(loaded.summary.tracks),
                        widgets::thousands(loaded.summary.playlists),
                        loaded.path.display()
                    )));
                }
                self.view.finder.tolerance = loaded.config.finder.tolerance_pct.clamp(1.0, 10.0);
                self.view.finder.half_double = loaded.config.finder.half_double;
                self.view.tracklist.defaults(&loaded.config.tracklist);
                self.data = Some(loaded);
            }
            Err(e) => self.flash = Some(Flash::Error(e)),
        }
        self.refresh_settings();
        self.apply_pending();
    }

    /// Applies start options. Those that need the collection wait until it is loaded.
    pub fn start_with(&mut self, start: StartOptions) {
        if let Some(p) = start.page {
            self.page = p;
        }
        if let Some(name) = &start.set {
            match self
                .user
                .sets
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(name.trim()))
            {
                Some(s) => {
                    let id = s.id;
                    self.apply(Action::LoadSet(id));
                }
                None => {
                    self.flash = Some(Flash::Error(format!("No saved set \"{name}\".")));
                }
            }
        }
        if let Some(wav) = &start.drops {
            self.apply(Action::FindMarkers(wav.clone()));
            self.page = start.page.unwrap_or(Page::Reels);
        }
        if let Some(wav) = &start.wav {
            self.page = start.page.unwrap_or(Page::Loudness);
            self.start_wav_job(wav.clone());
        }
        self.pending = Some(start);
        if self.data.is_some() {
            self.apply_pending();
        }
    }

    fn apply_pending(&mut self) {
        let (Some(start), Some(data)) = (self.pending.take(), self.data.as_ref()) else {
            return;
        };
        let lib = &data.lib;
        let mut errors = Vec::new();
        let mut resolve = |q: &Option<String>| -> Option<String> {
            let q = q.as_ref()?;
            match lib.resolve(q) {
                Ok(t) => Some(t.id.clone()),
                Err(e) => {
                    errors.push(e.to_string());
                    None
                }
            }
        };
        if let Some(id) = resolve(&start.track) {
            self.view.finder.set_current(id);
        }
        if let Some(id) = resolve(&start.from) {
            self.view.bridge.set(pages::bridge::Side::From, id);
        }
        if let Some(id) = resolve(&start.to) {
            self.view.bridge.set(pages::bridge::Side::To, id);
        }
        if let Some(name) = &start.playlist {
            match lib.playlist(name) {
                Some(p) => {
                    self.view.report.choose(p.full_path());
                    let tracklist = &mut self.view.tracklist;
                    tracklist.playlist = Some(p.full_path());
                    tracklist.defaults(&data.config.tracklist);
                    tracklist.generate(lib);
                    let pool: Vec<&dj_core::Track> = lib.playlist_tracks(p).collect();
                    let sorter = &mut self.view.sorter;
                    sorter.choose(p.full_path(), &pool);
                    if let Ok(opts) = sorter.options() {
                        sorter.result = Some((p.full_path(), dj_core::sorter::sort(&pool, &opts)));
                    }
                }
                None => errors.push(format!("No playlist \"{name}\" in the export.")),
            }
        }
        if !errors.is_empty() {
            self.flash = Some(Flash::Error(errors.join(" ")));
        }
    }

    /// Draws one frame. Separate from [`eframe::App::ui`] so tests can run it headless.
    pub fn draw(&mut self, ui: &mut Ui) {
        self.poll_job();
        self.poll_wav_job();

        // Files dropped anywhere on the window are imported.
        let (dropped, hovering) = ui.ctx().input(|i| {
            (
                i.raw.dropped_files.first().map(|f| f.path().to_path_buf()),
                !i.raw.hovered_files.is_empty(),
            )
        });
        let mut actions = Vec::new();
        if let Some(path) = dropped {
            let is_wav = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wav") || e.eq_ignore_ascii_case("wave"));
            actions.push(if self.page == Page::Reels {
                Action::ReelFile(pages::reels::ReelsView::slot_for(&path), path)
            } else if is_wav {
                Action::AnalyzeWav(path)
            } else {
                Action::Import(path)
            });
        }

        let shared = Shared {
            accent: self.accent,
            accent_hex: &self.accent_hex,
            data: self.data.as_ref(),
            backup: self.backup.as_ref(),
            last_import: self.last_import.as_ref(),
            busy: self.job.as_ref().map(|(_, l)| l.as_str()),
            files_hovered: hovering,
            user: &self.user,
            generation: self.generation,
            wav_job: self.wav_job.as_ref().map(|j| {
                (
                    j.path.as_path(),
                    j.progress.load(Ordering::Relaxed) as f32 / 1000.0,
                )
            }),
        };
        let page = self.page;
        let flash = self.flash.clone();
        let view = &mut self.view;

        egui::Panel::left("sidebar")
            .exact_size(248.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(16, 28)),
            )
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().vline(
                    r.right() + 16.0,
                    r.y_range().expand(28.0),
                    Stroke::new(1.0, theme::BORDER),
                );
                sidebar(ui, page, shared.accent, &mut actions);
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("main", page.key()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        Frame::new()
                            .inner_margin(Margin {
                                left: 40,
                                right: 40,
                                top: 32,
                                bottom: 32,
                            })
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 28.0;
                                page_header(ui, page, &shared, view, &mut actions);
                                if let Some(f) = &flash {
                                    flash_banner(ui, f, &mut actions);
                                }
                                if let Some(label) = shared.busy {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        ui.label(RichText::new(label).color(TEXT_3));
                                    });
                                }
                                match page {
                                    Page::Home => {
                                        pages::home::show(ui, &shared, view, &mut actions)
                                    }
                                    Page::Library => {
                                        pages::library::show(ui, &shared, view, &mut actions)
                                    }
                                    Page::Prep => {
                                        pages::prep::show(ui, &shared, view, &mut actions)
                                    }
                                    Page::Finder => pages::finder::show(
                                        ui,
                                        &shared,
                                        &mut view.finder,
                                        &mut actions,
                                    ),
                                    Page::Planner => pages::planner::show(
                                        ui,
                                        &shared,
                                        &mut view.planner,
                                        &mut actions,
                                    ),
                                    Page::Sorter => pages::sorter::show(
                                        ui,
                                        &shared,
                                        &mut view.sorter,
                                        &mut actions,
                                    ),
                                    Page::Bridge => pages::bridge::show(
                                        ui,
                                        &shared,
                                        &mut view.bridge,
                                        &mut actions,
                                    ),
                                    Page::Report => pages::report::show(
                                        ui,
                                        &shared,
                                        &mut view.report,
                                        &mut actions,
                                    ),
                                    Page::Tracklist => pages::tracklist::show(
                                        ui,
                                        &shared,
                                        &mut view.tracklist,
                                        &mut actions,
                                    ),
                                    Page::Loudness => pages::loudness::show(
                                        ui,
                                        &shared,
                                        &mut view.loudness,
                                        &mut actions,
                                    ),
                                    Page::Practice => pages::practice::show(
                                        ui,
                                        &shared,
                                        &mut view.practice,
                                        &mut actions,
                                    ),
                                    Page::Wishlist => pages::wishlist::show(
                                        ui,
                                        &shared,
                                        &mut view.wishlist,
                                        &mut actions,
                                    ),
                                    Page::Gig => {
                                        pages::gig::show(ui, &shared, &mut view.gig, &mut actions)
                                    }
                                    Page::Calc => pages::calc::show(ui, &shared, &mut view.calc),
                                    Page::Reels => pages::reels::show(
                                        ui,
                                        &shared,
                                        &mut view.reels,
                                        &mut actions,
                                    ),
                                }
                            });
                    });
            });

        for action in actions {
            self.apply(action);
        }
    }

    pub(crate) fn apply(&mut self, action: Action) {
        match action {
            Action::Go(p) => self.page = p,
            Action::ChooseFile => {
                let picked = rfd::FileDialog::new()
                    .set_title("Choose your rekordbox XML export")
                    .add_filter("rekordbox XML", &["xml"])
                    .add_filter("All files", &["*"])
                    .pick_file();
                if let Some(p) = picked {
                    self.apply(Action::Import(p));
                }
            }
            Action::Import(p) => {
                if self.job.is_none() {
                    self.view.path_input = p.display().to_string();
                    self.flash = None;
                    self.start_job(Job::Import(p));
                }
            }
            Action::Reload => {
                if self.job.is_none() {
                    self.flash = None;
                    self.start_job(Job::Reload);
                }
            }
            Action::ConfirmBackup => match self.ws.db().and_then(|db| db.confirm_backup()) {
                Ok(()) => {
                    self.flash = Some(Flash::Notice("Backup confirmed for today.".into()));
                    self.refresh_settings();
                }
                Err(e) => self.flash = Some(Flash::Error(e.to_string())),
            },
            Action::SetAccent(hex) => match self.ws.db().and_then(|db| db.set_accent(&hex)) {
                Ok(()) => {
                    self.accent = theme::parse_hex(&hex);
                    self.accent_hex = hex;
                    theme::apply_style(&self.ctx, self.accent);
                }
                Err(e) => self.flash = Some(Flash::Error(e.to_string())),
            },
            Action::Ignore(kind, id) => {
                let res = self.ws.db().and_then(|db| {
                    db.ignore_finding(kind.code(), &id)?;
                    db.ignored_findings()
                });
                self.update_ignored(res);
            }
            Action::Restore(kind, id) => {
                let res = self.ws.db().and_then(|db| {
                    db.unignore_finding(kind.code(), &id)?;
                    db.ignored_findings()
                });
                self.update_ignored(res);
            }
            Action::ExportCsv => self.export_csv(),
            Action::DismissFlash => self.flash = None,
            Action::SaveNote {
                from,
                to,
                text,
                rating,
            } => {
                let res = self
                    .ws
                    .db()
                    .and_then(|db| db.save_note(&from, &to, &text, rating));
                self.after_db(res, "Note saved.");
            }
            Action::DeleteNote { from, to } => {
                let res = self
                    .ws
                    .db()
                    .and_then(|db| db.delete_note(&from, &to).map(|_| ()));
                self.after_db(res, "Note deleted.");
            }
            Action::SetEnergy(id, energy) => {
                let res = self.ws.db().and_then(|db| db.set_energy(&id, energy));
                if let Err(e) = res {
                    self.flash = Some(Flash::Error(e.to_string()));
                }
                self.refresh_user();
            }
            Action::SaveSet => self.save_set(),
            Action::LoadSet(id) => {
                let res = self.ws.db().and_then(|db| db.set_items(id));
                match res {
                    Ok(items) => {
                        let name = self
                            .user
                            .sets
                            .iter()
                            .find(|s| s.id == id)
                            .map(|s| s.name.clone())
                            .unwrap_or_default();
                        self.view.planner.load(id, name, items);
                        self.flash = None;
                    }
                    Err(e) => self.flash = Some(Flash::Error(e.to_string())),
                }
            }
            Action::DeleteSet(id) => {
                let name = self
                    .user
                    .sets
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
                let res = self.ws.db().and_then(|db| db.delete_set(id));
                if self.view.planner.set_id == Some(id) {
                    self.view.planner.set_id = None;
                    self.view.planner.dirty = true;
                }
                self.after_db(res, &format!("Deleted the saved set \"{name}\"."));
            }
            Action::NewSet => {
                self.view.planner = pages::planner::PlannerView::default();
            }
            Action::OpenInPlanner { name, items } => {
                self.view.planner = pages::planner::PlannerView::default();
                self.view.planner.name = name;
                self.view.planner.items = items;
                self.view.planner.dirty = true;
                self.page = Page::Planner;
            }
            Action::AddToSet(id) => {
                if let Some(t) = self.data.as_ref().and_then(|d| d.lib.track(&id)) {
                    self.view.planner.items.push(dj_core::planner::item_for(t));
                    self.view.planner.dirty = true;
                    self.flash = Some(Flash::Notice(format!(
                        "Added {} to the Set Planner ({} tracks).",
                        t.display_name(),
                        self.view.planner.items.len()
                    )));
                }
            }
            Action::AddSession(n) => {
                let res = self.ws.db().and_then(|db| db.add_session(&n).map(|_| ()));
                let notice = format!(
                    "Saved a {} session on {}.",
                    dj_core::practice::fmt_minutes(n.minutes),
                    n.day.short()
                );
                self.after_db(res, &notice);
                if matches!(self.flash, Some(Flash::Notice(_))) {
                    self.view.practice.clear();
                }
            }
            Action::DeleteSession(id) => {
                let res = self
                    .ws
                    .db()
                    .and_then(|db| db.delete_session(id).map(|_| ()));
                self.view.practice.selected = None;
                self.after_db(res, "Session deleted.");
            }
            Action::AddWish(w) => {
                let title = w.title.clone();
                let res = self.ws.db().and_then(|db| db.add_wish(&w).map(|_| ()));
                self.after_db(res, &format!("Added \"{title}\" to the wishlist."));
                if matches!(self.flash, Some(Flash::Notice(_))) {
                    self.view.wishlist.clear();
                }
            }
            Action::SetWishStatus(id, status) => {
                let res = self.ws.db().and_then(|db| db.set_wish_status(id, status));
                self.after_db(
                    res,
                    &format!("Marked as {}.", status.label().to_lowercase()),
                );
            }
            Action::DeleteWish(id) => {
                let res = self.ws.db().and_then(|db| db.delete_wish(id).map(|_| ()));
                self.view.wishlist.selected = None;
                self.after_db(res, "Removed from the wishlist.");
            }
            Action::CheckGig {
                template,
                item,
                done,
            } => {
                let res = self
                    .ws
                    .db()
                    .and_then(|db| db.set_gig_check(&template, &item, done));
                if let Err(e) = res {
                    self.flash = Some(Flash::Error(e.to_string()));
                }
                self.refresh_user();
            }
            Action::AddGigItem {
                template,
                group,
                text,
            } => {
                let res = self
                    .ws
                    .db()
                    .and_then(|db| db.add_gig_item(&template, &group, &text).map(|_| ()));
                self.after_db(res, &format!("Added \"{}\" to {group}.", text.trim()));
                if matches!(self.flash, Some(Flash::Notice(_))) {
                    self.view.gig.close_form();
                }
            }
            Action::DeleteGigItem(id) => {
                let res = self.ws.db().and_then(|db| db.delete_gig_item(id));
                self.after_db(res, "Item removed.");
            }
            Action::ResetGig(template) => {
                let res = self.ws.db().and_then(|db| db.reset_gig(&template));
                self.after_db(res, "All items unticked. Ready for the next gig.");
            }
            Action::ChooseReelFile(slot) => {
                use pages::reels::FileSlot;
                let dialog = rfd::FileDialog::new();
                let dialog = match slot {
                    FileSlot::Video => dialog
                        .set_title("Choose the phone video")
                        .add_filter("Video", &["mp4", "mov", "m4v", "mkv", "webm", "avi"]),
                    FileSlot::Recording | FileSlot::Markers => dialog
                        .set_title("Choose a WAV recording")
                        .add_filter("WAV audio", &["wav", "wave"]),
                    FileSlot::Subtitles => dialog
                        .set_title("Choose a subtitle text file")
                        .add_filter("Text", &["txt"]),
                };
                if let Some(p) = dialog.add_filter("All files", &["*"]).pick_file() {
                    self.apply(Action::ReelFile(slot, p));
                }
            }
            Action::ReelFile(slot, path) => {
                self.page = Page::Reels;
                if slot == pages::reels::FileSlot::Markers {
                    self.apply(Action::FindMarkers(path));
                } else {
                    self.view.reels.set_file(slot, &path);
                }
            }
            Action::BuildClip(req) => match self.ws.config() {
                Ok(c) => self.view.reels.start_clip(&self.ctx, req, c.reels),
                Err(e) => self.view.reels.clip_error = Some(e.to_string()),
            },
            Action::FindMarkers(path) => {
                self.page = Page::Reels;
                match self.ws.config() {
                    Ok(c) => self.view.reels.start_markers(&self.ctx, path, c.reels),
                    Err(e) => self.view.reels.markers_error = Some(e.to_string()),
                }
            }
            Action::AddReel(r) => {
                let res = self.ws.db().and_then(|db| db.add_reel(&r).map(|_| ()));
                self.after_db(
                    res,
                    &format!(
                        "Added a {} reel with {} views.",
                        r.category,
                        dj_core::reels::fmt_count(r.views as f64)
                    ),
                );
                if matches!(self.flash, Some(Flash::Notice(_))) {
                    self.view.reels.clear_reel_form();
                }
            }
            Action::DeleteReel(id) => {
                let res = self.ws.db().and_then(|db| db.delete_reel(id).map(|_| ()));
                self.after_db(res, "Reel removed from the stats.");
            }
            Action::ChooseWav => {
                let picked = rfd::FileDialog::new()
                    .set_title("Choose a WAV recording")
                    .add_filter("WAV audio", &["wav", "wave"])
                    .add_filter("All files", &["*"])
                    .pick_file();
                if let Some(p) = picked {
                    self.apply(Action::AnalyzeWav(p));
                }
            }
            Action::AnalyzeWav(p) => {
                self.page = Page::Loudness;
                self.start_wav_job(p);
            }
            Action::ExportText {
                title,
                file_name,
                text,
            } => {
                let Some(path) = rfd::FileDialog::new()
                    .set_title(title)
                    .set_file_name(file_name)
                    .add_filter("Text", &["txt"])
                    .save_file()
                else {
                    return;
                };
                self.flash = Some(match std::fs::write(&path, text) {
                    Ok(()) => Flash::Notice(format!("Saved {}", path.display())),
                    Err(e) => Flash::Error(format!("Could not write {}: {e}", path.display())),
                });
            }
        }
    }

    /// Shows the result of a database change and reloads your data.
    fn after_db(&mut self, res: dj_core::Result<()>, notice: &str) {
        self.flash = Some(match res {
            Ok(()) => Flash::Notice(notice.to_string()),
            Err(e) => Flash::Error(e.to_string()),
        });
        self.refresh_user();
    }

    fn save_set(&mut self) {
        let planner = &self.view.planner;
        if planner.name.trim().is_empty() {
            self.flash = Some(Flash::Error(
                "Give the set a name first (field \"Set name\" above the chart).".into(),
            ));
            return;
        }
        if planner.items.is_empty() {
            self.flash = Some(Flash::Error("The set has no tracks yet.".into()));
            return;
        }
        let name = planner.name.trim().to_string();
        let items = planner.items.clone();
        let res = self.ws.db().and_then(|mut db| db.save_set(&name, &items));
        match res {
            Ok(id) => {
                self.view.planner.set_id = Some(id);
                self.view.planner.name = name.clone();
                self.view.planner.dirty = false;
                self.flash = Some(Flash::Notice(format!(
                    "Saved the set \"{name}\" with {} tracks.",
                    items.len()
                )));
            }
            Err(e) => self.flash = Some(Flash::Error(e.to_string())),
        }
        self.refresh_user();
    }

    fn update_ignored(
        &mut self,
        res: dj_core::Result<std::collections::HashSet<(String, String)>>,
    ) {
        match res {
            Ok(set) => {
                if let Some(d) = &mut self.data {
                    d.check.apply_ignored(&set);
                }
            }
            Err(e) => self.flash = Some(Flash::Error(e.to_string())),
        }
    }

    fn export_csv(&mut self) {
        let Some(data) = &self.data else { return };
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export library check as CSV")
            .set_file_name("library-check.csv")
            .add_filter("CSV", &["csv"])
            .save_file()
        else {
            return;
        };
        self.flash = Some(match write_csv(data, self.view.lib_group, &path) {
            Ok(()) => Flash::Notice(format!("Saved {}", path.display())),
            Err(e) => Flash::Error(e),
        });
    }
}

impl eframe::App for KovarApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

/// Writes the active findings (optionally one group) as CSV.
pub fn write_csv(
    data: &Loaded,
    group: Option<IssueGroup>,
    path: &std::path::Path,
) -> Result<(), String> {
    let kinds: Option<Vec<IssueKind>> = group.map(|g| {
        IssueKind::ALL
            .into_iter()
            .filter(|k| k.group() == g)
            .collect()
    });
    let file = std::fs::File::create(path)
        .map_err(|e| format!("Could not create {}: {e}", path.display()))?;
    data.check
        .write_csv(file, kinds.as_deref())
        .map_err(|e| e.to_string())
}

/// Loads (or imports) the collection and runs every check. Runs on a worker thread.
fn compute(ws: &Workspace, job: Job, check_files: bool) -> dj_core::Result<Loaded> {
    let (path, lib) = match job {
        Job::Import(p) => {
            let lib = ws.import(&p)?;
            (ws.xml_path()?, lib)
        }
        Job::Reload => ws.load_library()?,
    };
    let config = ws.config()?;
    let check = ws.check(
        &lib,
        &CheckOptions {
            config: config.check.clone(),
            check_files,
        },
    )?;
    let prep = prep::run(&lib, &config.prep);
    let summary = summary::summarize(&lib);
    Ok(Loaded {
        path,
        lib,
        config,
        summary,
        check,
        prep,
    })
}

fn sidebar(ui: &mut Ui, active: Page, accent: Color32, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if widgets::logo(ui, accent)
                .interact(Sense::click())
                .on_hover_text("Home")
                .clicked()
            {
                actions.push(Action::Go(Page::Home));
            }
        });
    });
    ui.add_space(24.0);
    for item in &NAV {
        match item {
            Nav::Heading(h) => {
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(*h)
                            .font(theme::body(11.0))
                            .extra_letter_spacing(2.75)
                            .color(theme::LABEL),
                    );
                });
                ui.add_space(2.0);
            }
            Nav::Link(p) => {
                if nav_item(ui, p.label(), *p == active, accent).clicked() {
                    actions.push(Action::Go(*p));
                }
            }
        }
    }
}

fn nav_item(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    let painter = ui.painter();
    if active || resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(6), SURFACE_2);
    }
    if active {
        let bar = egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
        painter.rect_filled(
            bar,
            CornerRadius {
                nw: 6,
                sw: 6,
                ne: 0,
                se: 0,
            },
            accent,
        );
    }
    let color = if active || resp.hovered() {
        TEXT
    } else {
        TEXT_3
    };
    painter.text(
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::body(14.0),
        color,
    );
    if resp.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(8),
            Stroke::new(2.0, accent),
            egui::StrokeKind::Outside,
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.widget_info(|| WidgetInfo::selected(Role::Link, true, active, label));
    resp
}

fn page_header(
    ui: &mut Ui,
    page: Page,
    shared: &Shared<'_>,
    view: &mut ViewState,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new(page.label())
                    .font(theme::heading(40.0))
                    .extra_letter_spacing(0.8)
                    .color(TEXT),
            );
            ui.label(
                RichText::new(page.subtitle())
                    .font(theme::body(15.0))
                    .color(TEXT_3),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
            if page == Page::Library
                && widgets::secondary_button(ui, shared.accent, "Import new export").clicked()
            {
                actions.push(Action::Go(Page::Home));
            }
            if page == Page::Planner
                && shared.data.is_some()
                && widgets::primary_button(ui, shared.accent, "Save set").clicked()
            {
                actions.push(Action::SaveSet);
            }
            if page == Page::Report {
                pages::report::header(ui, shared, &mut view.report, actions);
            }
            if page == Page::Loudness
                && shared.wav_job.is_none()
                && (view.loudness.result.is_some() || view.loudness.error.is_some())
                && widgets::secondary_button(ui, shared.accent, "Choose WAV file").clicked()
            {
                actions.push(Action::ChooseWav);
            }
        });
    });
}

fn flash_banner(ui: &mut Ui, flash: &Flash, actions: &mut Vec<Action>) {
    let (color, label, text) = match flash {
        Flash::Notice(t) => (theme::BORDER_STRONG, None, t),
        Flash::Error(t) => (theme::WARNING, Some("Error"), t),
    };
    Frame::new()
        .fill(SURFACE_2)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin {
            left: 16,
            right: 12,
            top: 12,
            bottom: 12,
        })
        .show(ui, |ui| {
            let r = ui.max_rect();
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    Pos2::new(r.left() - 16.0, r.top() - 12.0),
                    Vec2::new(4.0, r.height() + 24.0),
                ),
                CornerRadius::ZERO,
                color,
            );
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                if let Some(l) = label {
                    ui.label(
                        RichText::new(l)
                            .font(theme::mono(13.0))
                            .color(theme::WARNING),
                    );
                }
                ui.add(egui::Label::new(RichText::new(text).color(theme::TEXT_2)).wrap());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::link_button(ui, "Dismiss").clicked() {
                        actions.push(Action::DismissFlash);
                    }
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("tests")
            .join("fixtures")
            .join("rekordbox_sample.xml")
    }

    fn frame(ctx: &egui::Context, app: &mut KovarApp) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(1360.0, 900.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        // Tessellate like a real frame, then drop the texture updates on purpose.
        let _ = ctx.tessellate(std::mem::take(&mut out.shapes), out.pixels_per_point);
        out.textures_delta.clear();
    }

    fn app_in(dir: &Path) -> (egui::Context, KovarApp) {
        let ctx = egui::Context::default();
        let app = KovarApp::new(&ctx, Workspace::in_dir(dir));
        (ctx, app)
    }

    #[test]
    fn page_keys_round_trip() {
        for p in Page::ALL {
            assert_eq!(Page::from_key(p.key()), Some(p));
        }
        assert_eq!(Page::from_key("LIBRARY"), Some(Page::Library));
        assert_eq!(Page::from_key("nope"), None);
    }

    #[test]
    fn every_page_renders_without_a_collection() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app_in(dir.path());
        for page in Page::ALL {
            app.page = page;
            frame(&ctx, &mut app);
            frame(&ctx, &mut app);
        }
        assert!(app.flash.is_none(), "{:?}", app.flash);
    }

    #[test]
    fn import_then_render_every_page() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app_in(dir.path());
        app.apply(Action::Import(fixture()));
        app.wait_for_job();
        assert!(
            matches!(app.flash, Some(Flash::Notice(_))),
            "{:?}",
            app.flash
        );
        let data = app.data.as_ref().unwrap();
        assert_eq!(data.summary.tracks, 37);

        for page in Page::ALL {
            app.page = page;
            frame(&ctx, &mut app);
        }
        // Filters and paging on the data pages.
        app.page = Page::Library;
        for g in IssueGroup::ALL {
            app.view.lib_group = Some(g);
            frame(&ctx, &mut app);
        }
        app.view.lib_show_ignored = true;
        frame(&ctx, &mut app);
        app.page = Page::Prep;
        for f in [
            PrepFilter::All,
            PrepFilter::Complete,
            PrepFilter::Incomplete,
        ] {
            app.view.prep_filter = f;
            frame(&ctx, &mut app);
        }
        app.view.prep_search = "stahl".into();
        frame(&ctx, &mut app);
    }

    #[test]
    fn a_new_app_reloads_the_last_export() {
        let dir = tempfile::tempdir().unwrap();
        {
            let (_ctx, mut app) = app_in(dir.path());
            app.apply(Action::Import(fixture()));
            app.wait_for_job();
        }
        let (_ctx, mut app) = app_in(dir.path());
        app.wait_for_job();
        assert_eq!(app.data.as_ref().map(|d| d.summary.tracks), Some(37));
        // A plain reload shows no notice; only imports do.
        assert!(app.flash.is_none());
    }

    #[test]
    fn ignore_and_restore_persist() {
        let dir = tempfile::tempdir().unwrap();
        let (_ctx, mut app) = app_in(dir.path());
        app.view.lib_check_files = false;
        app.apply(Action::Import(fixture()));
        app.wait_for_job();
        let count = |app: &KovarApp| {
            app.data
                .as_ref()
                .unwrap()
                .check
                .count(IssueKind::LowBitrate)
        };
        assert_eq!(count(&app), 3);
        app.apply(Action::Ignore(IssueKind::LowBitrate, "8".into()));
        assert_eq!(count(&app), 2);
        assert_eq!(app.ws.db().unwrap().ignored_findings().unwrap().len(), 1);
        app.apply(Action::Restore(IssueKind::LowBitrate, "8".into()));
        assert_eq!(count(&app), 3);
    }

    #[test]
    fn broken_file_shows_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("broken.xml");
        std::fs::write(&bad, "<DJ_PLAYLISTS><COLLECTION><TRACK").unwrap();
        let (ctx, mut app) = app_in(dir.path());
        app.apply(Action::Import(bad));
        app.wait_for_job();
        match &app.flash {
            Some(Flash::Error(m)) => assert!(m.contains("damaged"), "{m}"),
            other => panic!("expected an error, got {other:?}"),
        }
        assert!(app.data.is_none());
        frame(&ctx, &mut app);
    }

    #[test]
    fn accent_and_backup_settings() {
        let dir = tempfile::tempdir().unwrap();
        let (_ctx, mut app) = app_in(dir.path());
        app.apply(Action::SetAccent("#3DD6FF".into()));
        assert_eq!(app.accent_hex, "#3DD6FF");
        app.apply(Action::ConfirmBackup);
        let (_ctx2, app2) = app_in(dir.path());
        assert_eq!(app2.accent_hex, "#3DD6FF");
        assert_eq!(app2.backup.as_ref().and_then(|b| b.days_since), Some(0));
    }

    #[test]
    fn csv_export_respects_the_group_filter() {
        let dir = tempfile::tempdir().unwrap();
        let (_ctx, mut app) = app_in(dir.path());
        app.view.lib_check_files = false;
        app.apply(Action::Import(fixture()));
        app.wait_for_job();
        let out = dir.path().join("out.csv");
        write_csv(
            app.data.as_ref().unwrap(),
            Some(IssueGroup::LowQuality),
            &out,
        )
        .unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        assert_eq!(text.lines().count(), 4);
    }

    #[test]
    fn phase_two_pages_render_in_every_state() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app_in(dir.path());
        app.view.lib_check_files = false;
        app.apply(Action::Import(fixture()));
        app.wait_for_job();

        // Track Finder: picker, results, open note editor.
        app.page = Page::Finder;
        frame(&ctx, &mut app);
        app.view.finder.query = "kalt".into();
        frame(&ctx, &mut app);
        app.view.finder.set_current("4".into());
        frame(&ctx, &mut app);
        app.view.finder.open = Some("5".into());
        frame(&ctx, &mut app);
        app.view.finder.set_current("11".into()); // no BPM
        frame(&ctx, &mut app);

        // Set Planner: empty, then a playlist with a selected row.
        app.page = Page::Planner;
        frame(&ctx, &mut app);
        let lib = &app.data.as_ref().unwrap().lib;
        let pl = lib.playlist("Club Night").unwrap();
        let items: Vec<_> = lib
            .playlist_tracks(pl)
            .map(dj_core::planner::item_for)
            .collect();
        app.apply(Action::OpenInPlanner {
            name: "Club Night".into(),
            items,
        });
        assert_eq!(app.page, Page::Planner);
        app.view.planner.selected = Some(2);
        frame(&ctx, &mut app);
        app.view.planner.items.push(dj_core::db::SetItem {
            track_id: "gone".into(),
            label: "Old - Track".into(),
        });
        frame(&ctx, &mut app);

        // Auto Sorter: before and after a run.
        app.page = Page::Sorter;
        frame(&ctx, &mut app);
        let lib = &app.data.as_ref().unwrap().lib;
        let pl = lib.playlist("Techno to Bounce").unwrap();
        let pool: Vec<&dj_core::Track> = lib.playlist_tracks(pl).collect();
        app.view.sorter.choose(pl.full_path(), &pool);
        let opts = app.view.sorter.options().unwrap();
        let result = dj_core::sorter::sort(&pool, &opts);
        app.view.sorter.result = Some((pl.full_path(), result));
        frame(&ctx, &mut app);

        // Bridge Builder: empty, result, another bridge, error.
        app.page = Page::Bridge;
        frame(&ctx, &mut app);
        app.view.bridge.set(pages::bridge::Side::From, "4".into());
        app.view.bridge.set(pages::bridge::Side::To, "24".into());
        frame(&ctx, &mut app);
        assert!(matches!(app.view.bridge.result, Some(Ok(_))));
        app.view.bridge.count = Some(2);
        app.view.bridge.dirty = true;
        frame(&ctx, &mut app);
        app.view.bridge.set(pages::bridge::Side::To, "11".into()); // no BPM
        frame(&ctx, &mut app);
        assert!(matches!(app.view.bridge.result, Some(Err(_))));
        assert!(
            !matches!(app.flash, Some(Flash::Error(_))),
            "{:?}",
            app.flash
        );
    }

    #[test]
    fn notes_energy_and_sets_are_saved() {
        let dir = tempfile::tempdir().unwrap();
        let (_ctx, mut app) = app_in(dir.path());
        app.view.lib_check_files = false;
        app.apply(Action::Import(fixture()));
        app.wait_for_job();

        app.apply(Action::SaveNote {
            from: "4".into(),
            to: "5".into(),
            text: "long blend".into(),
            rating: Some(5),
        });
        assert_eq!(app.user.note("4", "5").map(|n| n.rating), Some(Some(5)));
        app.apply(Action::SetEnergy("4".into(), Some(5)));
        assert_eq!(app.user.energies.get("4"), Some(&5));

        // Saving needs a name.
        app.apply(Action::AddToSet("4".into()));
        app.apply(Action::AddToSet("5".into()));
        app.apply(Action::SaveSet);
        assert!(matches!(app.flash, Some(Flash::Error(_))));
        app.view.planner.name = "Warm-up".into();
        app.apply(Action::SaveSet);
        assert!(
            matches!(app.flash, Some(Flash::Notice(_))),
            "{:?}",
            app.flash
        );
        let id = app.view.planner.set_id.unwrap();
        assert!(!app.view.planner.dirty);
        app.apply(Action::NewSet);
        assert!(app.view.planner.items.is_empty());
        app.apply(Action::LoadSet(id));
        assert_eq!(app.view.planner.items.len(), 2);
        assert_eq!(app.view.planner.name, "Warm-up");

        // Everything is still there after a restart.
        let (_ctx2, app2) = app_in(dir.path());
        assert_eq!(app2.user.sets.len(), 1);
        assert_eq!(app2.user.notes.len(), 1);
        assert_eq!(app2.user.energies.len(), 1);

        app.apply(Action::DeleteNote {
            from: "4".into(),
            to: "5".into(),
        });
        assert!(app.user.note("4", "5").is_none());
        app.apply(Action::DeleteSet(id));
        assert!(app.user.sets.is_empty());
        assert_eq!(app.view.planner.set_id, None);
    }

    #[test]
    fn start_options_wait_for_the_collection() {
        let dir = tempfile::tempdir().unwrap();
        {
            let (_ctx, mut app) = app_in(dir.path());
            app.apply(Action::Import(fixture()));
            app.wait_for_job();
        }
        let (ctx, mut app) = app_in(dir.path());
        app.start_with(StartOptions {
            page: Some(Page::Sorter),
            track: Some("Kaltfront".into()),
            playlist: Some("Techno Warmup".into()),
            from: Some("4".into()),
            to: Some("nothing like this".into()),
            ..Default::default()
        });
        assert_eq!(app.page, Page::Sorter);
        app.wait_for_job();
        assert_eq!(app.view.finder.current.as_deref(), Some("4"));
        assert!(app.view.sorter.result.is_some());
        assert_eq!(app.view.bridge.from.as_deref(), Some("4"));
        assert!(matches!(&app.flash, Some(Flash::Error(m)) if m.contains("No track matches")));
        frame(&ctx, &mut app);
    }

    #[test]
    fn planner_reorders() {
        let mut v = pages::planner::PlannerView::default();
        for id in ["a", "b", "c"] {
            v.items.push(dj_core::db::SetItem {
                track_id: id.into(),
                label: id.into(),
            });
        }
        v.move_item(0, 2);
        let ids: Vec<&str> = v.items.iter().map(|i| i.track_id.as_str()).collect();
        assert_eq!(ids, ["b", "c", "a"]);
        assert_eq!(v.selected, Some(2));
        v.move_item(5, 0);
        v.remove(0);
        assert_eq!(v.items.len(), 2);
        assert!(v.dirty);
    }

    #[test]
    fn sorter_input_is_checked() {
        let mut v = pages::sorter::SorterView {
            start: "130".into(),
            end: "142,5".into(),
            length: "14".into(),
            ..Default::default()
        };
        let o = v.options().unwrap();
        assert_eq!((o.start_bpm, o.end_bpm, o.length), (130.0, 142.5, 14));
        v.length = "0".into();
        assert!(v.options().is_err());
        v.length = "10".into();
        v.start = "fast".into();
        assert!(v.options().unwrap_err().contains("Start BPM"));
        v.start = "20".into();
        assert!(v.options().is_err());
    }

    /// 16-bit stereo WAV: `secs` seconds of a 440 Hz sine, clipped around 5 s.
    fn write_wav(path: &Path, secs: u32) {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 8_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut w = hound::WavWriter::create(path, spec).unwrap();
        for i in 0..secs * 8_000 {
            let t = f64::from(i) / 8_000.0;
            let amp = if (5.0..5.001).contains(&t) { 1.5 } else { 0.3 };
            let v = (amp * (2.0 * std::f64::consts::PI * 440.0 * t).sin()).clamp(-1.0, 1.0);
            let s = (v * 32767.0) as i16;
            w.write_sample(s).unwrap();
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
    }

    #[test]
    fn phase_three_pages_render_in_every_state() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app_in(dir.path());
        // Loudness Check works without a collection.
        app.page = Page::Loudness;
        frame(&ctx, &mut app);
        let wav = dir.path().join("rec.wav");
        write_wav(&wav, 12);
        app.apply(Action::AnalyzeWav(wav.clone()));
        assert_eq!(app.page, Page::Loudness);
        frame(&ctx, &mut app); // progress card
        app.wait_for_wav();
        let r = app.view.loudness.result.as_ref().unwrap();
        assert_eq!(r.clip_count(), 1);
        frame(&ctx, &mut app);
        // A broken file shows an error and keeps the last result.
        let bad = dir.path().join("bad.wav");
        std::fs::write(&bad, b"RIFF").unwrap();
        app.apply(Action::AnalyzeWav(bad));
        app.wait_for_wav();
        assert!(
            app.view
                .loudness
                .error
                .as_deref()
                .unwrap()
                .contains("not a valid WAV")
        );
        assert!(app.view.loudness.result.is_some());
        frame(&ctx, &mut app);

        // Set Report and Tracklist need the collection.
        app.view.lib_check_files = false;
        for page in [Page::Report, Page::Tracklist] {
            app.page = page;
            frame(&ctx, &mut app);
        }
        app.apply(Action::Import(fixture()));
        app.wait_for_job();
        app.page = Page::Report;
        frame(&ctx, &mut app);
        assert!(app.view.report.playlist.is_some());
        app.view.report.choose("Club Night".into());
        frame(&ctx, &mut app);
        frame(&ctx, &mut app);

        app.page = Page::Tracklist;
        frame(&ctx, &mut app);
        assert_eq!(app.view.tracklist.bars, "32");
        app.view.tracklist.playlist = Some("Gigs / 2024 / Club Night".into());
        app.view.tracklist.generate(&app.data.as_ref().unwrap().lib);
        let (_, tl) = app.view.tracklist.result.as_ref().unwrap();
        assert_eq!(tl.lines.len(), 11);
        frame(&ctx, &mut app);
        app.view.tracklist.format = "Artist only".into();
        app.view.tracklist.generate(&app.data.as_ref().unwrap().lib);
        assert!(
            app.view
                .tracklist
                .error
                .as_deref()
                .unwrap()
                .contains("timestamp")
        );
        frame(&ctx, &mut app);
        assert!(
            !matches!(app.flash, Some(Flash::Error(_))),
            "{:?}",
            app.flash
        );
    }

    #[test]
    fn start_options_for_recordings() {
        let dir = tempfile::tempdir().unwrap();
        {
            let (_ctx, mut app) = app_in(dir.path());
            app.apply(Action::Import(fixture()));
            app.wait_for_job();
        }
        let wav = dir.path().join("rec.wav");
        write_wav(&wav, 4);
        let (ctx, mut app) = app_in(dir.path());
        app.start_with(StartOptions {
            playlist: Some("Club Night".into()),
            wav: Some(wav),
            ..Default::default()
        });
        assert_eq!(app.page, Page::Loudness);
        app.wait_for_wav();
        app.wait_for_job();
        assert!(app.view.loudness.result.is_some());
        assert_eq!(
            app.view.report.playlist.as_deref(),
            Some("Gigs / 2024 / Club Night")
        );
        assert!(app.view.tracklist.result.is_some());
        frame(&ctx, &mut app);
    }

    #[test]
    fn phase_four_pages_render_and_persist() {
        use dj_core::practice::NewSession;
        use dj_core::wishlist::{NewWish, Status};
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app_in(dir.path());
        // Empty states work without a collection.
        for page in [Page::Practice, Page::Wishlist, Page::Gig] {
            app.page = page;
            frame(&ctx, &mut app);
        }
        let today = app.user.today.unwrap();

        // Practice Log.
        app.page = Page::Practice;
        app.view.practice.goal = "Long blends".into();
        app.apply(Action::AddSession(
            NewSession::from_fields(&today.to_string(), "45", "Long blends", "Felt good", 4)
                .unwrap(),
        ));
        assert!(app.view.practice.goal.is_empty(), "form is cleared");
        let yesterday = today.add_days(-1).to_string();
        app.apply(Action::AddSession(
            NewSession::from_fields(&yesterday, "30", "", "", 3).unwrap(),
        ));
        assert_eq!(app.user.sessions.len(), 2);
        app.view.practice.selected = Some(app.user.sessions[0].id);
        frame(&ctx, &mut app);
        let stats = dj_core::practice::stats(&app.user.sessions, today);
        assert_eq!(stats.streak_days, 2);
        app.apply(Action::DeleteSession(app.user.sessions[1].id));
        assert_eq!(app.user.sessions.len(), 1);
        frame(&ctx, &mut app);

        // Wishlist.
        app.page = Page::Wishlist;
        app.apply(Action::AddWish(
            NewWish::from_fields("Acid Rain", "Someone", "142", "8A", "Bandcamp").unwrap(),
        ));
        app.apply(Action::AddWish(
            NewWish::from_fields("Second", "", "", "", "").unwrap(),
        ));
        assert_eq!(app.user.wishlist.len(), 2);
        let id = app.user.wishlist[0].id;
        app.view.wishlist.selected = Some(id);
        frame(&ctx, &mut app);
        app.apply(Action::SetWishStatus(id, Status::Bought));
        assert_eq!(dj_core::wishlist::counts(&app.user.wishlist), [1, 1, 0]);
        for filter in [None, Some(Status::Bought), Some(Status::Dropped)] {
            app.view.wishlist.filter = filter;
            frame(&ctx, &mut app);
        }
        app.apply(Action::DeleteWish(id));
        assert_eq!(app.user.wishlist.len(), 1);

        // Gig Checklists.
        app.page = Page::Gig;
        frame(&ctx, &mut app);
        app.apply(Action::CheckGig {
            template: "club".into(),
            item: "gear-headphones".into(),
            done: true,
        });
        app.apply(Action::AddGigItem {
            template: "club".into(),
            group: "Gear".into(),
            text: "Earplugs".into(),
        });
        assert_eq!(app.user.gig_items.len(), 1);
        let custom = app.user.gig_items[0].key();
        app.apply(Action::CheckGig {
            template: "club".into(),
            item: custom,
            done: true,
        });
        assert_eq!(app.user.gig_checks["club"].len(), 2);
        app.view.gig.adding = true;
        frame(&ctx, &mut app);
        for t in dj_core::gigs::TEMPLATES {
            app.view.gig.template = t.key;
            frame(&ctx, &mut app);
        }
        // A blank item is refused and keeps the form open.
        app.apply(Action::AddGigItem {
            template: "club".into(),
            group: "Gear".into(),
            text: "  ".into(),
        });
        assert!(matches!(app.flash, Some(Flash::Error(_))));
        app.apply(Action::DeleteGigItem(app.user.gig_items[0].id));
        assert_eq!(app.user.gig_checks["club"].len(), 1, "removing unticks");
        app.apply(Action::ResetGig("club".into()));
        assert!(app.user.gig_checks.get("club").is_none_or(|s| s.is_empty()));
        frame(&ctx, &mut app);

        // Everything survives a restart.
        let (_ctx, app2) = app_in(dir.path());
        assert_eq!(app2.user.sessions.len(), 1);
        assert_eq!(app2.user.wishlist.len(), 1);
    }

    #[test]
    fn calculators_render_with_good_and_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app_in(dir.path());
        app.page = Page::Calc;
        frame(&ctx, &mut app);
        app.view.calc.bars = "".into();
        app.view.calc.beats = "1/4".into();
        app.view.calc.pitch = "abc".into();
        frame(&ctx, &mut app);
        app.view.calc.bars_bpm = "999".into();
        app.view.calc.track_bpm = "136,5".into();
        app.view.calc.pitch = "-8".into();
        frame(&ctx, &mut app);
        assert!(app.flash.is_none(), "{:?}", app.flash);
    }

    #[test]
    fn reels_page_builds_clips_finds_markers_and_keeps_stats() {
        use dj_core::reels::NewReel;
        use pages::reels::FileSlot;
        let dir = tempfile::tempdir().unwrap();
        let (ctx, mut app) = app_in(dir.path());
        app.page = Page::Reels;
        frame(&ctx, &mut app);

        // Beat Markers on a WAV (silence: no cut points, but a result).
        let wav = dir.path().join("set.wav");
        write_wav(&wav, 40);
        app.apply(Action::ReelFile(FileSlot::Markers, wav.clone()));
        frame(&ctx, &mut app); // progress
        app.view.reels.wait();
        let m = app.view.reels.markers.as_ref().unwrap();
        assert!((m.duration_s - 40.0).abs() < 0.1);
        frame(&ctx, &mut app);
        let bad = dir.path().join("bad.wav");
        std::fs::write(&bad, b"RIFF").unwrap();
        app.apply(Action::FindMarkers(bad));
        app.view.reels.wait();
        assert!(app.view.reels.markers_error.is_some());
        assert!(app.view.reels.markers.is_some(), "keeps the last result");
        frame(&ctx, &mut app);

        // Dropped files go into the fields.
        let video = dir.path().join("PXL_clip.mp4");
        assert_eq!(pages::reels::ReelsView::slot_for(&video), FileSlot::Video);
        app.apply(Action::ReelFile(FileSlot::Video, video.clone()));
        app.apply(Action::ReelFile(
            pages::reels::ReelsView::slot_for(&wav),
            wav.clone(),
        ));
        assert_eq!(app.view.reels.recording, wav.display().to_string());
        app.view.reels.start = "5".into();
        frame(&ctx, &mut app);

        // Building fails clearly for a video that does not exist.
        let req = dj_core::clip::ClipRequest::from_fields(
            &app.view.reels.video,
            &app.view.reels.recording,
            "0",
            "5",
            "Title",
            "",
        )
        .unwrap();
        app.apply(Action::BuildClip(req.clone()));
        frame(&ctx, &mut app);
        app.view.reels.wait();
        assert!(
            app.view
                .reels
                .clip_error
                .as_deref()
                .unwrap()
                .contains("does not exist")
        );
        frame(&ctx, &mut app);

        // With ffmpeg installed, a real clip is built.
        if let Ok(ffmpeg) = dj_core::clip::find_ffmpeg(&Default::default()) {
            let ok = std::process::Command::new(ffmpeg)
                .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
                .arg("testsrc=size=320x240:rate=25:duration=2")
                .args(["-pix_fmt", "yuv420p"])
                .arg(&video)
                .status()
                .unwrap();
            assert!(ok.success());
            app.apply(Action::BuildClip(req));
            app.view.reels.wait();
            let out = app.view.reels.clip_done.clone().unwrap();
            assert!(out.ends_with("PXL_clip-reel.mp4") && out.is_file());
            frame(&ctx, &mut app);
        }

        // Reel Stats.
        app.view.reels.adding = true;
        frame(&ctx, &mut app);
        app.apply(Action::AddReel(
            NewReel::from_fields("2026-12-04", "Mixing clips", "1,240", "12", "Drop").unwrap(),
        ));
        assert!(!app.view.reels.adding, "form closes");
        app.apply(Action::AddReel(
            NewReel::from_fields("2026-12-05", "Tips", "770", "", "").unwrap(),
        ));
        assert_eq!(app.user.reels.len(), 2);
        frame(&ctx, &mut app);
        app.apply(Action::DeleteReel(app.user.reels[0].id));
        assert_eq!(app.user.reels.len(), 1);
        frame(&ctx, &mut app);
        let (_ctx, app2) = app_in(dir.path());
        assert_eq!(app2.user.reels.len(), 1);
    }
}
