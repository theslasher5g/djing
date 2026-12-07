//! `dj`: command-line tool of the KØVAR toolbox.

mod output;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use dj_core::Workspace;
use dj_core::check::{CheckOptions, IssueKind};
use dj_core::config::Config;
use dj_core::{
    Library, Track, bridge, finder, loudness, planner, prep, report, sorter, summary, tracklist,
};
use std::collections::{HashMap, HashSet};

#[derive(Parser)]
#[command(
    name = "dj",
    version,
    about = "KØVAR toolbox: check your rekordbox library, plan sets, analyze recordings. Fully offline.",
    disable_help_subcommand = true
)]
struct Cli {
    /// Database file (default: dj.db in the project folder).
    #[arg(long, global = true, value_name = "FILE")]
    db: Option<PathBuf>,
    /// Config file (default: dj.toml next to the database).
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
    /// Use another rekordbox XML for this run instead of the last imported one.
    #[arg(long, global = true, value_name = "FILE")]
    xml: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Read a rekordbox XML export and show a summary.
    Import {
        /// Export from rekordbox (File > Export Collection in xml format).
        file: PathBuf,
    },
    /// Check the library: duplicates, missing key/BPM/cues/tags, bit rate, missing files.
    Check {
        /// Also save the findings as CSV.
        #[arg(long, value_name = "FILE")]
        csv: Option<PathBuf>,
        /// Show only some checks (comma-separated):
        /// duplicate, key, bpm, cues, bitrate, artist, genre, file.
        #[arg(long, value_delimiter = ',', value_name = "KINDS")]
        only: Vec<String>,
        /// Minimum MP3 bit rate in kbit/s (default from dj.toml, or 256).
        #[arg(long, value_name = "KBPS")]
        min_bitrate: Option<u32>,
        /// Do not check whether the files exist.
        #[arg(long)]
        skip_files: bool,
        /// Show every finding instead of at most 25 per check.
        #[arg(long)]
        all: bool,
    },
    /// Hide a library check finding for one track (stored in dj.db).
    Ignore {
        /// Kind of finding: duplicate, key, bpm, cues, bitrate, artist, genre, file.
        kind: String,
        /// rekordbox TrackID.
        track_id: String,
    },
    /// Show an ignored finding again.
    Unignore { kind: String, track_id: String },
    /// Track Prep: are intro, break, drop and outro cues set?
    Prep {
        /// Show every incomplete track instead of at most 40.
        #[arg(long)]
        all: bool,
        /// Only show tracks with at least this many roles set (0–3).
        #[arg(long, value_name = "N")]
        min_done: Option<u8>,
    },
    /// Confirm that you made a backup today, or show the reminder status.
    Backup {
        /// Only show the status, do not confirm.
        #[arg(long)]
        status: bool,
    },
    /// Track Finder: ranked next tracks by key, tempo, genre and play count.
    Next {
        /// TrackID, "Artist - Title" or words from artist and title.
        track: String,
        /// BPM tolerance in percent (default from dj.toml, or 4).
        #[arg(long, value_name = "PCT")]
        tolerance: Option<f64>,
        /// Do not count half-time and double-time tracks as matches.
        #[arg(long)]
        no_half_double: bool,
        /// Only tracks of the same genre.
        #[arg(long)]
        same_genre: bool,
        /// Number of results.
        #[arg(long, default_value_t = 15, value_name = "N")]
        limit: usize,
    },
    /// Auto Sorter: suggest an order for a playlist with a rising tempo and harmonic transitions.
    Sort {
        /// Playlist name or full path (for example "Gigs / 2024 / Club Night").
        playlist: String,
        /// Start tempo (default: slowest track of the playlist).
        #[arg(long, value_name = "BPM")]
        start: Option<f64>,
        /// End tempo (default: fastest track of the playlist).
        #[arg(long, value_name = "BPM")]
        end: Option<f64>,
        /// Number of tracks in the set (default: every track with a BPM).
        #[arg(long, value_name = "N")]
        length: Option<usize>,
        /// Harmonic priority from 0 (tempo only) to 1 (keys matter most).
        #[arg(long, default_value_t = 0.8, value_name = "0-1")]
        harmonic: f64,
        /// Allow half-time and double-time tracks.
        #[arg(long)]
        half_double: bool,
        /// Also save the order as a text file.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Bridge Builder: 2–4 tracks that move the tempo evenly from one track to another.
    Bridge {
        /// Start track (TrackID or search words).
        from: String,
        /// End track (TrackID or search words).
        to: String,
        /// Number of tracks in between, 2–4 (default: about 3 BPM per step).
        #[arg(long, value_name = "N")]
        count: Option<usize>,
        /// Only use tracks from this playlist.
        #[arg(long, value_name = "PLAYLIST")]
        within: Option<String>,
        /// Show this many different bridges (each without the tracks of the ones before).
        #[arg(long, default_value_t = 1, value_name = "N")]
        alternatives: usize,
    },
    /// Write a note on mixing one track into another (shown in the Track Finder).
    Note {
        /// Track you mix out of.
        from: String,
        /// Track you mix into.
        to: String,
        /// The note.
        #[arg(default_value = "")]
        text: String,
        /// Rating 1–5.
        #[arg(long, value_name = "1-5")]
        rating: Option<u8>,
        /// Delete the note instead.
        #[arg(long)]
        delete: bool,
    },
    /// List transition notes, optionally only those from or to one track.
    Notes {
        /// TrackID or search words.
        track: Option<String>,
    },
    /// Show or set the energy (1–5) of a track, used by the Set Planner.
    Energy {
        /// TrackID or search words.
        track: String,
        /// New energy 1–5; 0 removes it.
        level: Option<u8>,
    },
    /// List saved sets, or print one as text.
    Sets {
        /// Name of a saved set to print.
        name: Option<String>,
        /// Save the printed set to a text file.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
        /// Create (or replace) the set NAME from this playlist's order first.
        #[arg(long, value_name = "PLAYLIST", requires = "name")]
        from_playlist: Option<String>,
    },
    /// Set Report: summary, BPM curve, key order and most played tracks of a playlist.
    Report {
        /// Playlist name or full path.
        playlist: String,
        /// Also save the report as a text file.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Tracklist with timestamps for a playlist ("00:00 Artist - Title").
    Tracklist {
        /// Playlist name or full path.
        playlist: String,
        /// Mix length per transition in bars (default from dj.toml, or 32).
        #[arg(long, value_name = "N")]
        bars: Option<u32>,
        /// Line format: 00:00 (or 00:00:00) for the time, Artist, Title.
        #[arg(long, value_name = "FORMAT")]
        format: Option<String>,
        /// Also save the tracklist as a text file.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Loudness Check of a WAV recording: LUFS, loudness range, true peak, clipping, jumps.
    Loudness {
        /// WAV file, for example a rekordbox recording.
        file: PathBuf,
        /// Also save the result as a text file.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Practice Log: streak, week total and recent sessions, or save a session.
    Practice {
        /// Save a session of this many minutes.
        #[arg(long, value_name = "MINUTES")]
        add: Option<String>,
        /// Day of the session (YYYY-MM-DD, default today).
        #[arg(long, value_name = "DATE", requires = "add")]
        date: Option<String>,
        /// What you practised.
        #[arg(long, default_value = "", requires = "add")]
        goal: String,
        /// Notes for the session.
        #[arg(long, default_value = "", requires = "add")]
        notes: String,
        /// Self rating 1–5.
        #[arg(long, default_value_t = 3, requires = "add")]
        rating: u8,
    },
    /// Wishlist: tracks you want to buy, or add one.
    Wishlist {
        /// Add a track with this title.
        #[arg(long, value_name = "TITLE")]
        add: Option<String>,
        #[arg(long, default_value = "", requires = "add")]
        artist: String,
        #[arg(long, default_value = "", requires = "add")]
        bpm: String,
        /// Key, Camelot (8A) or classic (Am).
        #[arg(long, default_value = "", requires = "add")]
        key: String,
        /// Where you found it (shop, mix, set).
        #[arg(long, default_value = "", requires = "add")]
        source: String,
        /// Show only one status: open, bought, dropped or all.
        #[arg(long, default_value = "open")]
        status: String,
    },
    /// Clip Builder: phone video plus WAV recording into a 9:16 reel (1080 × 1920), needs ffmpeg.
    Clip {
        /// Phone video.
        video: PathBuf,
        /// Recording (WAV from rekordbox).
        wav: PathBuf,
        /// Where the phone video starts in the recording: seconds or a time like 30:32.
        #[arg(long, allow_hyphen_values = true)]
        start: String,
        /// Audio offset in seconds, added to the start (for fine sync).
        #[arg(long, default_value = "0", allow_hyphen_values = true)]
        offset: String,
        /// Title text for the first 2 seconds.
        #[arg(long, default_value = "")]
        title: String,
        /// Subtitles: a text file with one "0:05 Text" or "0:05-0:08 Text" per line.
        #[arg(long, value_name = "FILE")]
        subs: Option<PathBuf>,
        /// Output file (default: <video>-reel.mp4 next to the video; never overwritten).
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Beat Markers: energy jumps in a WAV recording as cut points for reels.
    Drops {
        /// WAV file.
        file: PathBuf,
    },
    /// Reel Stats: average views per category, or add a reel.
    Reels {
        /// Add a reel of this category.
        #[arg(long, value_name = "CATEGORY")]
        add: Option<String>,
        #[arg(long, default_value = "", requires = "add")]
        views: String,
        /// New followers from the reel.
        #[arg(long, default_value = "", requires = "add")]
        followers: String,
        /// Day it was posted (YYYY-MM-DD, default today).
        #[arg(long, value_name = "DATE", requires = "add")]
        date: Option<String>,
        #[arg(long, default_value = "", requires = "add")]
        title: String,
    },
    /// Calculators: bars to time, loop length, BPM with pitch (4/4 time).
    Calc {
        #[command(subcommand)]
        what: CalcCommand,
    },
    /// Print an example config (dj.toml) with every default value.
    Config,
}

#[derive(Subcommand)]
enum CalcCommand {
    /// How long a number of bars lasts: `dj calc bars 134 32`.
    Bars { bpm: String, bars: String },
    /// How long a loop of N beats lasts: `dj calc loop 140 16` (fractions like 1/4 work).
    Loop { bpm: String, beats: String },
    /// Tempo with the pitch fader, plus half- and double-time: `dj calc bpm 136 +4`.
    Bpm {
        bpm: String,
        /// Pitch in percent, for example +4 or -2.5.
        #[arg(allow_hyphen_values = true, default_value = "0")]
        pitch: String,
        /// Also show the pitch needed to reach this tempo.
        #[arg(long, value_name = "BPM")]
        to: Option<String>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            for cause in e.chain().skip(1) {
                eprintln!("  Cause: {cause}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let mut ws = match &cli.db {
        Some(db) => Workspace::in_dir(db.parent().unwrap_or(Path::new("."))),
        None => Workspace::discover(),
    };
    if let Some(db) = cli.db {
        ws.db_path = db;
    }
    if let Some(c) = cli.config {
        ws.config_path = c;
    }
    ws.xml_override = cli.xml;

    if !matches!(
        cli.command,
        Command::Config
            | Command::Backup { .. }
            | Command::Loudness { .. }
            | Command::Practice { .. }
            | Command::Wishlist { .. }
            | Command::Calc { .. }
            | Command::Clip { .. }
            | Command::Drops { .. }
            | Command::Reels { .. }
    ) {
        warn_if_backup_due(&ws);
    }
    match cli.command {
        Command::Import { file } => cmd_import(&ws, &file),
        Command::Check {
            csv,
            only,
            min_bitrate,
            skip_files,
            all,
        } => cmd_check(&ws, csv, &only, min_bitrate, skip_files, all),
        Command::Ignore { kind, track_id } => {
            let kind = parse_kind(&kind)?;
            ws.db()?.ignore_finding(kind.code(), &track_id)?;
            println!(
                "Ignoring \"{}\" for TrackID {track_id}. Undo with `dj unignore {} {track_id}`.",
                kind.label(),
                kind.code()
            );
            Ok(())
        }
        Command::Unignore { kind, track_id } => {
            let kind = parse_kind(&kind)?;
            ws.db()?.unignore_finding(kind.code(), &track_id)?;
            println!(
                "\"{}\" for TrackID {track_id} is shown again.",
                kind.label()
            );
            Ok(())
        }
        Command::Prep { all, min_done } => cmd_prep(&ws, all, min_done),
        Command::Backup { status } => {
            let db = ws.db()?;
            if !status {
                db.confirm_backup()?;
            }
            let s = db.backup_status()?;
            println!("{}. {}", s.headline(), s.hint());
            Ok(())
        }
        Command::Next {
            track,
            tolerance,
            no_half_double,
            same_genre,
            limit,
        } => cmd_next(&ws, &track, tolerance, !no_half_double, same_genre, limit),
        Command::Sort {
            playlist,
            start,
            end,
            length,
            harmonic,
            half_double,
            out,
        } => cmd_sort(
            &ws,
            &playlist,
            SortArgs {
                start,
                end,
                length,
                harmonic,
                half_double,
            },
            out,
        ),
        Command::Bridge {
            from,
            to,
            count,
            within,
            alternatives,
        } => cmd_bridge(&ws, &from, &to, count, within.as_deref(), alternatives),
        Command::Note {
            from,
            to,
            text,
            rating,
            delete,
        } => cmd_note(&ws, &from, &to, &text, rating, delete),
        Command::Notes { track } => cmd_notes(&ws, track.as_deref()),
        Command::Energy { track, level } => cmd_energy(&ws, &track, level),
        Command::Sets {
            name,
            out,
            from_playlist,
        } => cmd_sets(&ws, name.as_deref(), out, from_playlist.as_deref()),
        Command::Report { playlist, out } => cmd_report(&ws, &playlist, out),
        Command::Tracklist {
            playlist,
            bars,
            format,
            out,
        } => cmd_tracklist(&ws, &playlist, bars, format, out),
        Command::Loudness { file, out } => cmd_loudness(&ws, &file, out),
        Command::Practice {
            add,
            date,
            goal,
            notes,
            rating,
        } => cmd_practice(&ws, add, date, &goal, &notes, rating),
        Command::Wishlist {
            add,
            artist,
            bpm,
            key,
            source,
            status,
        } => cmd_wishlist(&ws, add, [&artist, &bpm, &key, &source], &status),
        Command::Calc { what } => cmd_calc(what),
        Command::Clip {
            video,
            wav,
            start,
            offset,
            title,
            subs,
            out,
        } => cmd_clip(&ws, video, wav, &start, &offset, title, subs, out),
        Command::Drops { file } => {
            let cfg = ws.config()?.reels;
            let r = dj_core::markers::analyze(&file, &cfg, &mut |_| {})?;
            print!("{}", r.text());
            Ok(())
        }
        Command::Reels {
            add,
            views,
            followers,
            date,
            title,
        } => cmd_reels(&ws, add, &views, &followers, date, &title),
        Command::Config => {
            println!("# dj.toml: every value is optional.");
            print!("{}", Config::example_toml());
            Ok(())
        }
    }
}

fn cmd_practice(
    ws: &Workspace,
    add: Option<String>,
    date: Option<String>,
    goal: &str,
    notes: &str,
    rating: u8,
) -> Result<()> {
    use dj_core::practice::{NewSession, fmt_days, fmt_minutes, stats};
    let db = ws.db()?;
    let today = db.today()?;
    if let Some(minutes) = add {
        let day = date.unwrap_or_else(|| today.to_string());
        let n = NewSession::from_fields(&day, &minutes, goal, notes, rating)?;
        db.add_session(&n)?;
        println!(
            "Saved a {} session on {}.",
            fmt_minutes(n.minutes),
            n.day.short()
        );
    }
    let sessions = db.sessions()?;
    let st = stats(&sessions, today);
    println!(
        "Streak: {}. This week: {}. Sessions this month: {}.",
        fmt_days(st.streak_days),
        fmt_minutes(st.week_minutes),
        st.month_sessions
    );
    let top = st.last7.iter().map(|d| d.1).max().unwrap_or(0).max(30);
    for (day, minutes) in &st.last7 {
        println!(
            "  {} {}  {:>4} min {}",
            day.weekday_short(),
            day.short(),
            minutes,
            output::bar(f64::from(*minutes) / f64::from(top), 20)
        );
    }
    if sessions.is_empty() {
        println!("No sessions yet. Save one with `dj practice --add 45 --goal \"Long blends\"`.");
    }
    for s in sessions.iter().take(8) {
        let goal = if s.goal.is_empty() {
            "No goal"
        } else {
            &s.goal
        };
        println!(
            "{}  {:>9}  {}/5  {goal}",
            s.day,
            fmt_minutes(s.minutes),
            s.rating
        );
    }
    Ok(())
}

fn cmd_wishlist(
    ws: &Workspace,
    add: Option<String>,
    [artist, bpm, key, source]: [&str; 4],
    status: &str,
) -> Result<()> {
    use dj_core::wishlist::{NewWish, Status, counts};
    let filter = match status {
        "all" => None,
        code => Some(Status::from_code(code).with_context(|| {
            format!("Unknown status \"{code}\". Possible: open, bought, dropped, all")
        })?),
    };
    let db = ws.db()?;
    if let Some(title) = add {
        let w = NewWish::from_fields(&title, artist, bpm, key, source)?;
        db.add_wish(&w)?;
        println!("Added \"{}\" to the wishlist.", w.title);
    }
    let items = db.wishlist()?;
    let c = counts(&items);
    println!("Open {} · Bought {} · Dropped {}", c[0], c[1], c[2]);
    for w in items
        .iter()
        .filter(|w| filter.is_none_or(|f| w.status == f))
    {
        let bpm = w
            .bpm
            .map(|b| format!("{b:.0}"))
            .unwrap_or_else(|| "–".into());
        let key = w.key.map(|k| k.to_string()).unwrap_or_else(|| "–".into());
        let artist = if w.artist.is_empty() {
            String::new()
        } else {
            format!("{} - ", w.artist)
        };
        println!(
            "{:<8} {artist}{}  {bpm} BPM  {key}  {}",
            w.status.label(),
            w.title,
            w.source
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_clip(
    ws: &Workspace,
    video: PathBuf,
    wav: PathBuf,
    start: &str,
    offset: &str,
    title: String,
    subs: Option<PathBuf>,
    out: Option<PathBuf>,
) -> Result<()> {
    use dj_core::clip::{ClipRequest, build, parse_seconds};
    use std::io::Write;
    let cfg = ws.config()?.reels;
    let req = ClipRequest {
        video,
        audio: wav,
        offset_s: parse_seconds(offset, "Audio offset")?,
        start_s: parse_seconds(start, "Clip start")?,
        title,
        subtitles: subs,
        out,
    };
    let mut shown = -1;
    let out = build(&req, &cfg, &mut |f| {
        let pct = (f * 100.0) as i32;
        if pct / 10 != shown / 10 {
            shown = pct;
            eprint!("\rBuilding clip: {pct:>3} %");
            let _ = std::io::stderr().flush();
        }
    })?;
    eprintln!();
    println!("Saved the clip to {} (1080 × 1920, 9:16).", out.display());
    Ok(())
}

fn cmd_reels(
    ws: &Workspace,
    add: Option<String>,
    views: &str,
    followers: &str,
    date: Option<String>,
    title: &str,
) -> Result<()> {
    use dj_core::reels::{NewReel, category_stats, fmt_count};
    let db = ws.db()?;
    if let Some(category) = add {
        let day = match date {
            Some(d) => d,
            None => db.today()?.to_string(),
        };
        let r = NewReel::from_fields(&day, &category, views, followers, title)?;
        db.add_reel(&r)?;
        println!(
            "Added a {} reel with {} views.",
            r.category,
            fmt_count(r.views as f64)
        );
    }
    let reels = db.reels()?;
    let stats = category_stats(&reels);
    if stats.is_empty() {
        println!(
            "No reels yet. Add one with `dj reels --add \"Mixing clips\" --views 1240 --followers 12`."
        );
        return Ok(());
    }
    println!("Average views by category ({} reels):", reels.len());
    let top = stats.first().map_or(1.0, |s| s.avg_views.max(1.0));
    for s in &stats {
        println!(
            "  {:<20} {} {:>7}  ({} reel{}, +{:.1} followers)",
            s.category,
            output::bar(s.avg_views / top, 20),
            fmt_count(s.avg_views),
            s.reels,
            if s.reels == 1 { "" } else { "s" },
            s.avg_followers
        );
    }
    Ok(())
}

fn cmd_calc(what: CalcCommand) -> Result<()> {
    use dj_core::calc;
    match what {
        CalcCommand::Bars { bpm, bars } => {
            let r = calc::bars_to_time_from(&bpm, &bars)?;
            println!("Duration: {}", r.duration_text());
            println!("One bar:  {}", r.bar_text());
        }
        CalcCommand::Loop { bpm, beats } => {
            let r = calc::loop_length_from(&bpm, &beats)?;
            println!("Duration: {}", r.duration_text());
            println!("In bars:  {}", r.bars_text());
        }
        CalcCommand::Bpm { bpm, pitch, to } => {
            let r = calc::convert_from(&bpm, &pitch)?;
            println!("With pitch:  {}", calc::bpm_text(r.pitched));
            println!("Half-time:   {}", calc::bpm_text(r.half));
            println!("Double-time: {}", calc::bpm_text(r.double));
            if let Some(to) = to {
                let target = calc::convert_from(&to, "")?.pitched;
                let from = r.half * 2.0;
                println!(
                    "Pitch to reach {}: {:+.2} %",
                    calc::bpm_text(target),
                    calc::pitch_for(from, target)
                );
            }
        }
    }
    Ok(())
}

fn warn_if_backup_due(ws: &Workspace) {
    if let Ok(s) = ws.db().and_then(|db| db.backup_status())
        && s.overdue
    {
        eprintln!(
            "Warning: {}. Back up your music and rekordbox library, then run `dj backup`.",
            s.headline()
        );
    }
}

fn parse_kind(code: &str) -> Result<IssueKind> {
    IssueKind::from_code(code).with_context(|| {
        format!(
            "Unknown check \"{code}\". Possible: {}",
            IssueKind::ALL.map(|k| k.code()).join(", ")
        )
    })
}

fn cmd_import(ws: &Workspace, file: &Path) -> Result<()> {
    let start = std::time::Instant::now();
    let lib = ws
        .import(file)
        .with_context(|| format!("Import of {} failed", file.display()))?;
    let s = summary::summarize(&lib);
    println!(
        "Imported {} in {:.2} s",
        file.display(),
        start.elapsed().as_secs_f64()
    );
    output::print_summary(&s);
    println!();
    println!("The path is saved. Next: `dj check` or `dj prep`, or open the KØVAR app.");
    Ok(())
}

fn cmd_check(
    ws: &Workspace,
    csv: Option<PathBuf>,
    only: &[String],
    min_bitrate: Option<u32>,
    skip_files: bool,
    all: bool,
) -> Result<()> {
    let kinds = only
        .iter()
        .map(|c| parse_kind(c))
        .collect::<Result<Vec<_>>>()?;
    let filter = (!kinds.is_empty()).then_some(kinds.as_slice());

    let mut config = ws.config()?.check;
    if let Some(b) = min_bitrate {
        if b == 0 {
            bail!("--min-bitrate must be greater than 0");
        }
        config.min_bitrate_mp3 = b;
    }
    let (path, lib) = ws.load_library()?;
    let report = ws.check(
        &lib,
        &CheckOptions {
            config,
            check_files: !skip_files,
        },
    )?;
    println!(
        "Collection: {} ({} tracks)",
        path.display(),
        report.tracks_checked
    );
    output::print_check(&report, filter, if all { usize::MAX } else { 25 });

    if let Some(csv_path) = csv {
        let file = std::fs::File::create(&csv_path)
            .with_context(|| format!("Could not create {}", csv_path.display()))?;
        report.write_csv(file, filter)?;
        println!("CSV saved: {}", csv_path.display());
    }
    Ok(())
}

fn cmd_prep(ws: &Workspace, all: bool, min_done: Option<u8>) -> Result<()> {
    let cfg = ws.config()?.prep;
    let (_, lib) = ws.load_library()?;
    let report = prep::run(&lib, &cfg);
    output::print_prep(
        &report,
        if all { usize::MAX } else { 40 },
        min_done.unwrap_or(0),
    );
    Ok(())
}

fn cmd_next(
    ws: &Workspace,
    query: &str,
    tolerance: Option<f64>,
    half_double: bool,
    same_genre: bool,
    limit: usize,
) -> Result<()> {
    let cfg = ws.config()?.finder;
    let tolerance = tolerance.unwrap_or(cfg.tolerance_pct);
    if !(tolerance > 0.0 && tolerance <= 50.0) {
        bail!("--tolerance must be between 0 and 50 percent");
    }
    let (_, lib) = ws.load_library()?;
    let current = lib.resolve(query)?;
    if current.bpm_valid().is_none() {
        bail!(
            "\"{}\" has no BPM in the export, so no tempo match is possible. Analyze it in rekordbox first.",
            current.display_name()
        );
    }
    let notes = ws.db()?.notes()?;
    let ratings: HashMap<String, u8> = notes
        .iter()
        .filter(|n| n.from_id == current.id)
        .filter_map(|n| n.rating.map(|r| (n.to_id.clone(), r)))
        .collect();
    let opts = finder::FinderOptions {
        tolerance_pct: tolerance,
        half_double: half_double && cfg.half_double,
        same_genre,
        limit,
    };
    let results = finder::suggest(&lib, current, &opts, &ratings);
    output::print_next(&lib, current, &results, &notes, tolerance);
    Ok(())
}

struct SortArgs {
    start: Option<f64>,
    end: Option<f64>,
    length: Option<usize>,
    harmonic: f64,
    half_double: bool,
}

fn cmd_sort(ws: &Workspace, playlist: &str, a: SortArgs, out: Option<PathBuf>) -> Result<()> {
    if !(0.0..=1.0).contains(&a.harmonic) {
        bail!("--harmonic must be between 0 and 1");
    }
    let (_, lib) = ws.load_library()?;
    let pl = find_playlist(&lib, playlist)?;
    let pool: Vec<&Track> = lib.playlist_tracks(pl).collect();
    let mut opts = sorter::SortOptions::for_pool(&pool);
    if let Some(s) = a.start {
        opts.start_bpm = s;
    }
    if let Some(e) = a.end {
        opts.end_bpm = e;
    }
    if let Some(l) = a.length {
        if l == 0 {
            bail!("--length must be at least 1");
        }
        opts.length = l;
    }
    opts.harmonic_priority = a.harmonic;
    opts.half_double = a.half_double;
    let result = sorter::sort(&pool, &opts);
    if result.order.is_empty() {
        bail!("\"{}\" has no tracks with a BPM to sort.", pl.full_path());
    }
    let text = sorter::export_text(&pl.full_path(), &result, &lib);
    print!("{text}");
    if result.without_bpm > 0 {
        println!("Left out (no BPM): {}", result.without_bpm);
    }
    if result.unused > 0 {
        println!("Not used (set length): {}", result.unused);
    }
    if let Some(path) = out {
        write_text(&path, &text)?;
    }
    Ok(())
}

fn find_playlist<'a>(lib: &'a Library, name: &str) -> Result<&'a dj_core::Playlist> {
    lib.playlist(name).with_context(|| {
        let names: Vec<String> = lib
            .playlists
            .iter()
            .take(15)
            .map(|p| p.full_path())
            .collect();
        format!(
            "No playlist \"{name}\". Playlists in the export: {}",
            names.join(", ")
        )
    })
}

fn write_text(path: &Path, text: &str) -> Result<()> {
    std::fs::write(path, text).with_context(|| format!("Could not write {}", path.display()))?;
    println!("Saved {}", path.display());
    Ok(())
}

fn cmd_bridge(
    ws: &Workspace,
    from: &str,
    to: &str,
    count: Option<usize>,
    within: Option<&str>,
    alternatives: usize,
) -> Result<()> {
    if let Some(c) = count
        && !(2..=4).contains(&c)
    {
        bail!("--count must be 2, 3 or 4");
    }
    let (_, lib) = ws.load_library()?;
    let from = lib.resolve(from)?;
    let to = lib.resolve(to)?;
    let pool: Vec<&Track> = match within {
        Some(name) => lib.playlist_tracks(find_playlist(&lib, name)?).collect(),
        None => lib.tracks.iter().collect(),
    };
    let mut exclude = HashSet::new();
    for n in 0..alternatives.max(1) {
        match bridge::build(&pool, from, to, count, &exclude) {
            Ok(b) => {
                if n > 0 {
                    println!();
                }
                output::print_bridge(&lib, &b, n + 1);
                exclude.extend(b.steps.iter().map(|s| s.track_id.clone()));
            }
            Err(e) if n > 0 => {
                println!();
                println!("No more alternatives: {e}");
                break;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn cmd_note(
    ws: &Workspace,
    from: &str,
    to: &str,
    text: &str,
    rating: Option<u8>,
    delete: bool,
) -> Result<()> {
    let (_, lib) = ws.load_library()?;
    let from = lib.resolve(from)?;
    let to = lib.resolve(to)?;
    let db = ws.db()?;
    if delete {
        if db.delete_note(&from.id, &to.id)? {
            println!(
                "Deleted the note {} → {}.",
                from.display_name(),
                to.display_name()
            );
        } else {
            println!(
                "There was no note {} → {}.",
                from.display_name(),
                to.display_name()
            );
        }
        return Ok(());
    }
    if text.trim().is_empty() && rating.is_none() {
        bail!("Give a note text, a --rating, or both (or --delete).");
    }
    db.save_note(&from.id, &to.id, text, rating)?;
    println!(
        "Saved the note {} → {}.",
        from.display_name(),
        to.display_name()
    );
    Ok(())
}

fn cmd_notes(ws: &Workspace, track: Option<&str>) -> Result<()> {
    let (_, lib) = ws.load_library()?;
    let filter = track.map(|q| lib.resolve(q)).transpose()?;
    let notes: Vec<_> = ws
        .db()?
        .notes()?
        .into_iter()
        .filter(|n| filter.is_none_or(|t| n.from_id == t.id || n.to_id == t.id))
        .collect();
    output::print_notes(&lib, &notes);
    Ok(())
}

fn cmd_energy(ws: &Workspace, query: &str, level: Option<u8>) -> Result<()> {
    let (_, lib) = ws.load_library()?;
    let track = lib.resolve(query)?;
    let db = ws.db()?;
    match level {
        Some(0) => {
            db.set_energy(&track.id, None)?;
            println!("Removed the energy of {}.", track.display_name());
        }
        Some(l) => {
            db.set_energy(&track.id, Some(l))?;
            println!("Energy of {} is now {l}.", track.display_name());
        }
        None => match db.energies()?.get(&track.id) {
            Some(e) => println!("Energy of {}: {e}", track.display_name()),
            None => println!(
                "{} has no energy set (the Set Planner uses {}).",
                track.display_name(),
                planner::DEFAULT_ENERGY
            ),
        },
    }
    Ok(())
}

fn cmd_sets(
    ws: &Workspace,
    name: Option<&str>,
    out: Option<PathBuf>,
    from_playlist: Option<&str>,
) -> Result<()> {
    let mut db = ws.db()?;
    if let (Some(name), Some(pl)) = (name, from_playlist) {
        let (_, lib) = ws.load_library()?;
        let p = find_playlist(&lib, pl)?;
        let items: Vec<_> = lib.playlist_tracks(p).map(planner::item_for).collect();
        db.save_set(name, &items)?;
        println!(
            "Saved the set \"{}\" with {} tracks from {}.",
            name.trim(),
            items.len(),
            p.full_path()
        );
        println!();
    }
    let Some(name) = name else {
        let sets = db.sets()?;
        if sets.is_empty() {
            println!("No saved sets yet. Build one in the Set Planner of the KØVAR app.");
        }
        for s in sets {
            println!("{}  ({} tracks, saved {})", s.name, s.tracks, s.updated_at);
        }
        return Ok(());
    };
    let info = db
        .set_by_name(name)?
        .with_context(|| format!("No saved set \"{name}\". `dj sets` lists them."))?;
    let items = db.set_items(info.id)?;
    let (_, lib) = ws.load_library()?;
    let plan = planner::plan(&lib, &items, &db.energies()?, &ws.config()?.planner);
    let text = planner::export_text(&info.name, &plan);
    print!("{text}");
    if let Some(path) = out {
        write_text(&path, &text)?;
    }
    Ok(())
}

fn cmd_report(ws: &Workspace, playlist: &str, out: Option<PathBuf>) -> Result<()> {
    let (_, lib) = ws.load_library()?;
    let pl = find_playlist(&lib, playlist)?;
    let tracks: Vec<&Track> = lib.playlist_tracks(pl).collect();
    if tracks.is_empty() {
        bail!("\"{}\" has no tracks.", pl.full_path());
    }
    let r = report::report(&pl.full_path(), &tracks, &ws.db()?.energies()?);
    let text = report::export_text(&r);
    print!("{text}");
    if let Some(path) = out {
        write_text(&path, &text)?;
    }
    Ok(())
}

fn cmd_tracklist(
    ws: &Workspace,
    playlist: &str,
    bars: Option<u32>,
    format: Option<String>,
    out: Option<PathBuf>,
) -> Result<()> {
    let cfg = ws.config()?.tracklist;
    let bars = bars.unwrap_or(cfg.transition_bars);
    if bars > tracklist::MAX_BARS {
        bail!("--bars must be {} or less", tracklist::MAX_BARS);
    }
    let template = tracklist::Template::parse(format.as_deref().unwrap_or(&cfg.format))?;
    let (_, lib) = ws.load_library()?;
    let pl = find_playlist(&lib, playlist)?;
    let tracks: Vec<&Track> = lib.playlist_tracks(pl).collect();
    if tracks.is_empty() {
        bail!("\"{}\" has no tracks.", pl.full_path());
    }
    let tl = tracklist::build(&tracks, bars, &template);
    let text = tl.text();
    print!("{text}");
    eprintln!();
    eprintln!("{} · {bars} bars per transition", tl.headline());
    for w in &tl.warnings {
        eprintln!("Note: {w}");
    }
    if let Some(path) = out {
        write_text(&path, &text)?;
    }
    Ok(())
}

fn cmd_loudness(ws: &Workspace, file: &Path, out: Option<PathBuf>) -> Result<()> {
    let cfg = ws.config()?.loudness;
    let start = std::time::Instant::now();
    eprintln!("Measuring {} …", file.display());
    let mut next = 0.25;
    let r = loudness::analyze(file, &cfg, &mut |p| {
        if p >= next {
            eprintln!("  {:.0} %", p * 100.0);
            next += 0.25;
        }
    })?;
    eprintln!("Done in {:.1} s.", start.elapsed().as_secs_f64());
    eprintln!();
    let text = r.text();
    print!("{text}");
    if let Some(path) = out {
        write_text(&path, &text)?;
    }
    Ok(())
}
