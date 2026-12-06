# KØVAR Toolbox

A local toolbox for DJs who use rekordbox: a desktop app (`kovar.exe`) and a command-line tool (`dj.exe`).
It runs fully offline: no network access, no web server, and it only reads rekordbox exports, never changes them.

## Quick start (Windows 11)

1. Install Rust from <https://rustup.rs> (accept the Visual Studio C++ Build Tools it asks for).
2. Build: `cargo build --release` in this folder.
3. Start the app: double-click `target\release\kovar.exe` (or run `cargo run --release --bin kovar`).
4. In rekordbox: *File > Export Collection in xml format*, save the XML somewhere.
5. On the app's **Home** page, click **Choose file** (or drop the XML onto the window).
6. Open **Library Check** and **Track Prep** in the sidebar.
7. Command line instead: `target\release\dj.exe import C:\path\to\rekordbox.xml`, then `dj check` and `dj prep`.
8. Your data stays in `dj.db` in this folder. Settings for checks go in `dj.toml` (`dj config` prints an example).

## Command line

```text
dj import <file.xml>              read an export and print a summary
dj check [--only bitrate,key] [--csv out.csv] [--skip-files] [--min-bitrate 320] [--all]
dj ignore <kind> <track-id>       hide a finding (kinds: duplicate key bpm cues bitrate artist genre file)
dj unignore <kind> <track-id>     show it again
dj prep [--all] [--min-done 2]    which tracks have intro, break, drop and outro cues
dj backup [--status]              confirm a backup today / show the reminder
dj next <track> [--tolerance 4] [--same-genre] [--no-half-double] [--limit 15]
                                  ranked next tracks (track = TrackID or words from artist/title)
dj sort <playlist> [--start 130] [--end 142] [--length 14] [--harmonic 0.8] [--half-double] [--out set.txt]
dj bridge <from> <to> [--count 2-4] [--within <playlist>] [--alternatives 3]
dj note <from> <to> "text" [--rating 1-5] [--delete]    transition note, shown in the Track Finder
dj notes [<track>]                list transition notes
dj energy <track> [1-5|0]         show or set a track's energy (Set Planner)
dj sets [<name>] [--from-playlist <playlist>] [--out set.txt]   list, create or print saved sets
dj report <playlist> [--out report.txt]          summary, BPM curve, key order, most played
dj tracklist <playlist> [--bars 32] [--format "00:00 Artist - Title"] [--out tracklist.txt]
dj loudness <file.wav> [--out result.txt]        LUFS, loudness range, true peak, clipping, jumps
dj practice [--add 45 --goal "Long blends" --notes "…" --rating 4 --date 2026-12-05]
                                  streak, week total, last 7 days; save a practice session
dj wishlist [--add "Title" --artist … --bpm 142 --key 8A --source Bandcamp] [--status open|bought|dropped|all]
dj calc bars 134 32 | dj calc loop 140 1/4 | dj calc bpm 136 +4 [--to 140]   calculators (4/4)
dj config                         print an example dj.toml
```

Start options of the app: `kovar --page finder --track "Kaltfront"`, `--page planner --set "Club Night"`,
`--page sorter --playlist "Techno Warmup"`, `--page bridge --from 4 --to 24`,
`--page report --playlist "Club Night"`, `--wav C:\path\to\recording.wav` (opens the Loudness Check)
(page keys as in `design-reference/DESIGN.md`). WAV files dropped onto the window go to the Loudness Check.

## Development

```text
cargo test                         all tests (core, CLI, headless app rendering)
cargo test --release -p dj-core    includes the 20,000-track speed check (< 2 s)
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

Workspace: `crates/core` (library, no UI), `crates/cli` (binary `dj`), `crates/app` (desktop app `kovar`, egui).
Test data: `tests/fixtures/rekordbox_sample.xml` (synthetic, 37 tracks), regenerated with
`python3 tests/fixtures/generate_fixture.py > tests/fixtures/rekordbox_sample.xml`.
Decisions and assumptions are recorded in `docs/DECISIONS.md`.

Fonts (Archivo Black, Space Grotesk, JetBrains Mono) are bundled under the SIL Open Font License, see `crates/app/assets/fonts/`.
