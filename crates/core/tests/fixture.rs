//! Integration tests against the synthetic fixture `tests/fixtures/rekordbox_sample.xml`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use dj_core::check::{self, CheckOptions, IssueGroup, IssueKind};
use dj_core::config::Config;
use std::collections::{HashMap, HashSet};

use dj_core::config::PlannerConfig;
use dj_core::finder::{self, FinderOptions};
use dj_core::sorter::{self, SortOptions};
use dj_core::{Track, Workspace, bridge, planner, prep, rekordbox, summary};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("rekordbox_sample.xml")
}

fn ids(report: &check::CheckReport, kind: IssueKind) -> Vec<String> {
    let mut v: Vec<String> = report.of_kind(kind).map(|i| i.track_id.clone()).collect();
    v.sort_by_key(|s| s.parse::<u32>().unwrap_or(u32::MAX));
    v
}

#[test]
fn import_and_summary() {
    let lib = rekordbox::load(&fixture()).unwrap();
    let s = summary::summarize(&lib);
    assert_eq!(s.tracks, 37);
    assert_eq!(s.playlists, 7);
    assert_eq!(s.product.as_deref(), Some("rekordbox 6.8.5"));
    assert_eq!(s.bpm_min, Some(128.0));
    assert_eq!(s.bpm_max, Some(155.0));
    // Tracks 9 (empty), 10 (attribute missing), 30 ("??") have no key.
    assert_eq!(s.without_key, 3);
    assert_eq!(s.unknown_key_values, ["??"]);
    let am = s.keys.iter().find(|k| k.key == "8A").unwrap();
    assert_eq!(am.count, 4); // 1, 2 (8A), 3, 26
    assert_eq!(s.most_common_key.as_deref(), Some("8A"));

    let club = lib.playlist("Gigs / 2024 / Club Night").unwrap();
    assert_eq!(club.track_ids.len(), 11);
    assert_eq!(lib.playlist("Empty").unwrap().track_ids.len(), 0);
    let errors = lib.playlist("With Errors").unwrap();
    assert_eq!(errors.track_ids, ["1", "4"]);
    assert_eq!(errors.unresolved, 2);
    assert_eq!(lib.playlist("Path Playlist").unwrap().track_ids, ["5"]);

    let t33 = lib.track("33").unwrap();
    assert_eq!(t33.title, "Öl & Wasser");
    assert_eq!(
        t33.path.as_deref(),
        Some(Path::new(
            "C:/Users/dj/Music/Techno/Klangkörper - Öl & Wasser.mp3"
        ))
    );
    assert_eq!(lib.track("16").unwrap().markers.len(), 6);
    assert!(lib.track("37").unwrap().path.is_none());
}

#[test]
fn library_check() {
    let lib = rekordbox::load(&fixture()).unwrap();
    let report = check::run(&lib, &CheckOptions::default());

    assert_eq!(
        report.duplicate_groups,
        vec![
            vec!["1".to_string(), "2".to_string()],
            vec!["6".to_string(), "7".to_string()],
            vec!["24".to_string(), "25".to_string()],
            vec!["34".to_string(), "35".to_string()],
        ]
    );
    assert_eq!(ids(&report, IssueKind::NoKey), ["9", "10", "30"]);
    assert_eq!(ids(&report, IssueKind::NoBpm), ["11", "12"]);
    assert_eq!(ids(&report, IssueKind::NoCues), ["7", "15", "25"]);
    // Track 17 is a WAV and does not count.
    assert_eq!(ids(&report, IssueKind::LowBitrate), ["8", "15", "23"]);
    assert_eq!(ids(&report, IssueKind::NoArtist), ["13"]);
    assert_eq!(ids(&report, IssueKind::NoGenre), ["14"]);
    // The fixture points to C:/Users/dj/…, so every file is missing on this computer;
    // track 37 has no Location at all.
    assert_eq!(report.count(IssueKind::FileMissing), 37);
    assert!(
        report
            .of_kind(IssueKind::FileMissing)
            .any(|i| i.track_id == "37" && i.detail == "No file path in the XML")
    );
    assert_eq!(report.group_count(IssueGroup::Duplicates), 8);
    assert_eq!(report.group_count(IssueGroup::NoKey), 5);
    assert_eq!(report.group_count(IssueGroup::MissingTags), 2);

    let mut cfg = Config::default().check;
    cfg.min_bitrate_mp3 = 320;
    let strict = check::run(
        &lib,
        &CheckOptions {
            config: cfg,
            check_files: false,
        },
    );
    assert_eq!(ids(&strict, IssueKind::LowBitrate), ["5", "8", "15", "23"]);
    assert_eq!(strict.count(IssueKind::FileMissing), 0);

    let mut csv = Vec::new();
    report.write_csv(&mut csv, None).unwrap();
    let text = String::from_utf8(csv).unwrap();
    assert_eq!(text.lines().count(), report.issues.len() + 1);
}

#[test]
fn ignored_findings_are_stored() {
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace {
        db_path: dir.path().join("dj.db"),
        config_path: dir.path().join("dj.toml"),
        xml_override: None,
    };
    let lib = ws.import(&fixture()).unwrap();
    let opts = CheckOptions {
        check_files: false,
        ..Default::default()
    };
    ws.db().unwrap().ignore_finding("bitrate", "8").unwrap();
    let report = ws.check(&lib, &opts).unwrap();
    assert_eq!(ids(&report, IssueKind::LowBitrate), ["15", "23"]);
    assert_eq!(report.ignored_count(), 1);
    // A fresh import keeps the ignore list.
    let lib = ws.import(&fixture()).unwrap();
    assert_eq!(ws.check(&lib, &opts).unwrap().ignored_count(), 1);
}

#[test]
fn existing_file_is_found() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("My Track ü.mp3");
    std::fs::write(&file, b"x").unwrap();
    // Location like rekordbox writes it: forward slashes, percent encoding.
    let mut p = file.to_string_lossy().replace('\\', "/");
    if !p.starts_with('/') {
        p.insert(0, '/');
    }
    let loc = format!(
        "file://localhost{}",
        p.replace(' ', "%20").replace('ü', "%C3%BC")
    );
    let xml = format!(
        r#"<DJ_PLAYLISTS><COLLECTION><TRACK TrackID="1" Name="X" Location="{loc}"/></COLLECTION></DJ_PLAYLISTS>"#
    );
    let lib = rekordbox::parse_str(&xml).unwrap();
    let report = check::run(&lib, &CheckOptions::default());
    assert_eq!(report.count(IssueKind::FileMissing), 0, "{loc}");
}

#[test]
fn track_prep() {
    let lib = rekordbox::load(&fixture()).unwrap();
    let r = prep::run(&lib, &Config::default().prep);
    let get = |id: &str| r.tracks.iter().find(|t| t.track_id == id).unwrap();
    assert!(get("1").is_complete());
    assert!(get("16").is_complete());
    // Colors only: intro (green), break (blue), drop (red).
    assert_eq!(get("5").done, 3);
    assert_eq!(get("5").missing_text(), "Outro");
    // Memory cues named "Start", "Peak", "mix out".
    assert_eq!(get("36").missing_text(), "Break");
    assert_eq!(get("7").done, 0);
    assert_eq!(r.total, 37);
    assert!(r.progress > 0.0 && r.progress < 1.0);
}

#[test]
fn bad_input() {
    let missing = rekordbox::load(Path::new("does/not/exist.xml")).unwrap_err();
    assert!(
        missing.to_string().starts_with("Could not read"),
        "{missing}"
    );

    let full = std::fs::read_to_string(fixture()).unwrap();
    let half = &full[..full.len() / 2];
    let e = rekordbox::parse_str(half).unwrap_err();
    assert!(e.to_string().contains("damaged"), "{e}");

    let e = rekordbox::parse_str("<html><body>Hello</body></html>").unwrap_err();
    assert!(e.to_string().contains("COLLECTION"), "{e}");
}

#[test]
fn track_finder() {
    let lib = rekordbox::load(&fixture()).unwrap();
    let current = lib.resolve("Kaltfront").unwrap();
    assert_eq!(current.id, "4");
    let r = finder::suggest(&lib, current, &FinderOptions::default(), &HashMap::new());
    assert_eq!(
        r[0].track_id,
        "5",
        "{:?}",
        r.iter().map(|s| &s.reason).collect::<Vec<_>>()
    );
    assert_eq!(r[0].reason, "Same key, +1 BPM");
    // Tracks without BPM (11, 12) never show up; nothing beyond twice the tolerance (8 %).
    assert!(r.iter().all(|s| s.track_id != "11" && s.track_id != "12"));
    assert!(r.iter().all(|s| s.tempo.diff_pct.abs() <= 8.0));
}

#[test]
fn auto_sorter_on_a_playlist() {
    let lib = rekordbox::load(&fixture()).unwrap();
    let pl = lib.playlist("Techno Warmup").unwrap();
    let pool: Vec<&Track> = lib.playlist_tracks(pl).collect();
    let opts = SortOptions::for_pool(&pool);
    assert_eq!(
        (opts.start_bpm, opts.end_bpm, opts.length),
        (128.0, 137.0, 9)
    );
    let r = sorter::sort(&pool, &opts);
    assert_eq!(r.order.len(), 9);
    assert!(
        r.order.windows(2).all(|w| w[0].bpm <= w[1].bpm),
        "{}",
        sorter::export_text("x", &r, &lib)
    );
    // All BPMs differ, so a rising order is fixed and 4 of 8 is the best possible.
    assert_eq!(r.harmonic, 4, "{}", r.headline());
    let text = sorter::export_text("Techno Warmup", &r, &lib);
    assert!(
        text.contains("1. Taktgeber - Metronom  [128 BPM · 12B]"),
        "{text}"
    );
}

#[test]
fn bridge_from_techno_to_bounce() {
    let lib = rekordbox::load(&fixture()).unwrap();
    let pool: Vec<&Track> = lib.tracks.iter().collect();
    let from = lib.track("4").unwrap();
    let to = lib.track("24").unwrap();
    let b = bridge::build(&pool, from, to, None, &HashSet::new()).unwrap();
    assert_eq!(b.steps.len(), 4);
    let bpms: Vec<f64> = std::iter::once(b.from_bpm)
        .chain(b.steps.iter().map(|s| s.bpm))
        .chain([b.end.bpm])
        .collect();
    assert!(bpms.windows(2).all(|w| w[1] >= w[0]), "{bpms:?}");
    let (ok, all) = b.harmonic();
    assert!(ok >= 3, "{ok} of {all}");
}

#[test]
fn set_planner_and_storage() {
    let lib = rekordbox::load(&fixture()).unwrap();
    let pl = lib.playlist("Club Night").unwrap();
    let items: Vec<_> = lib.playlist_tracks(pl).map(planner::item_for).collect();
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::in_dir(dir.path());
    let mut db = ws.db().unwrap();
    db.set_energy("16", Some(5)).unwrap();
    db.set_energy("18", Some(1)).unwrap();
    let id = db.save_set("Club Night", &items).unwrap();
    let loaded = db.set_items(id).unwrap();
    let p = planner::plan(
        &lib,
        &loaded,
        &db.energies().unwrap(),
        &PlannerConfig::default(),
    );
    assert_eq!(p.rows.len(), 11);
    assert!(
        p.warnings
            .iter()
            .any(|w| w.position == 7 && w.kind == planner::WarningKind::EnergyDrop)
    );
    let text = planner::export_text("Club Night", &p);
    assert!(text.contains("Warnings:"));
}

fn large_xml(n: usize) -> String {
    let mut s = String::with_capacity(n * 900);
    s.push_str(r#"<?xml version="1.0" encoding="UTF-8"?><DJ_PLAYLISTS Version="1.0.0"><PRODUCT Name="rekordbox" Version="6.8.5"/><COLLECTION>"#);
    for i in 0..n {
        s.push_str(&format!(
            r#"<TRACK TrackID="{i}" Name="Track {i}" Artist="Artist {a}" Composer="" Album="Album" Grouping="" Genre="Techno" Kind="MP3 File" Size="12345678" TotalTime="{d}" DiscNumber="0" TrackNumber="0" Year="2024" AverageBpm="{b}.00" DateModified="2024-01-01" DateAdded="2024-01-01" BitRate="320" SampleRate="44100" Comments="" PlayCount="{p}" Rating="0" Location="file://localhost/C:/Users/dj/Music/Artist%20{a}%20-%20Track%20{i}.mp3" Remixer="" Tonality="Am" Label="" Mix=""><TEMPO Inizio="0.025" Bpm="{b}.00" Metro="4/4" Battito="1"/><POSITION_MARK Name="Intro" Type="0" Start="0.025" Num="0" Red="40" Green="226" Blue="20"/><POSITION_MARK Name="" Type="0" Start="60.0" Num="-1"/><POSITION_MARK Name="Drop" Type="0" Start="120.0" Num="1"/></TRACK>"#,
            a = i % 500,
            d = 300 + i % 200,
            b = 125 + i % 30,
            p = i % 17
        ));
    }
    s.push_str(r#"</COLLECTION><PLAYLISTS><NODE Type="0" Name="ROOT"><NODE Name="All" Type="1" KeyType="0">"#);
    for i in 0..n {
        s.push_str(&format!(r#"<TRACK Key="{i}"/>"#));
    }
    s.push_str("</NODE></NODE></PLAYLISTS></DJ_PLAYLISTS>");
    s
}

/// 20,000 tracks must be read in under 2 seconds. Debug builds are much slower,
/// so they get a generous limit; `cargo test --release` checks the real target.
#[test]
fn large_collection_is_fast() {
    let xml = large_xml(20_000);
    let start = Instant::now();
    let lib = rekordbox::parse_str(&xml).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(lib.tracks.len(), 20_000);
    assert_eq!(lib.playlists[0].track_ids.len(), 20_000);
    let limit = if cfg!(debug_assertions) { 20.0 } else { 2.0 };
    assert!(
        elapsed.as_secs_f64() < limit,
        "20,000 tracks took {elapsed:?}"
    );
    eprintln!("20,000 tracks parsed in {elapsed:?}");
    let start = Instant::now();
    let _ = check::run(
        &lib,
        &CheckOptions {
            check_files: false,
            ..Default::default()
        },
    );
    let _ = prep::run(&lib, &Config::default().prep);
    eprintln!("check and prep took {:?}", start.elapsed());
}

#[test]
fn set_report_and_tracklist() {
    let lib = rekordbox::load(&fixture()).unwrap();
    let pl = lib.playlist("Club Night").unwrap();
    let tracks: Vec<&Track> = lib.playlist_tracks(pl).collect();
    let r = dj_core::report::report(&pl.full_path(), &tracks, &HashMap::new());
    assert_eq!(r.rows.len(), 11);
    assert!(
        r.summary.starts_with("Tempo rises from 130 to 150 BPM."),
        "{}",
        r.summary
    );
    assert_eq!(r.bpm_range(), Some((130.0, 150.0)));
    assert_eq!(r.most_played.len(), dj_core::report::MOST_PLAYED);
    assert!(
        r.most_played
            .windows(2)
            .all(|w| w[0].play_count >= w[1].play_count)
    );
    // Every clash marks both of its keys.
    for p in &r.clashes {
        assert!(r.keys[p - 2].breaks && r.keys[p - 1].breaks);
    }

    let tpl = dj_core::tracklist::Template::parse(dj_core::tracklist::DEFAULT_FORMAT).unwrap();
    let tl = dj_core::tracklist::build(&tracks, 32, &tpl);
    assert_eq!(tl.lines.len(), 11);
    assert!(tl.lines[0].text.starts_with("00:00 "));
    assert!(tl.lines.windows(2).all(|w| w[1].start_s > w[0].start_s));
    let length: f64 = tracks.iter().filter_map(|t| t.duration_s).sum();
    assert!(tl.total_s < length);
    assert!(tl.warnings.is_empty(), "{:?}", tl.warnings);
}
