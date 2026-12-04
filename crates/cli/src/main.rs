//! `dj`: command-line tool of the KØVAR toolbox.

mod output;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use dj_core::Workspace;
use dj_core::check::{CheckOptions, IssueKind};
use dj_core::config::Config;
use dj_core::{prep, summary};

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
    /// Print an example config (dj.toml) with every default value.
    Config,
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

    if !matches!(cli.command, Command::Config | Command::Backup { .. }) {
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
        Command::Config => {
            println!("# dj.toml: every value is optional.");
            print!("{}", Config::example_toml());
            Ok(())
        }
    }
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
