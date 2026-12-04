# Prompt for Claude Code: KØVAR Toolbox in Rust

Copy everything below the line into Claude Code, started in the folder that contains this file. The folder should also contain `design-reference/` (design mock-ups and `DESIGN.md`). Before you start, export your rekordbox collection as XML and put it in `samples/`, together with one short WAV recording.

---

## Task

Build a local toolbox for me as a DJ in Rust. I play techno and bounce (130–150 BPM) on a Pioneer DDJ-FLX4 with rekordbox, on Windows 11. Everything runs offline on my laptop. My data never leaves the computer, and there are no network calls except the local web server on 127.0.0.1.

The app has a command-line tool (`dj`) and a local web interface that follows the design in `design-reference/`. The user interface is in English.

Work in phases. Commit after each phase with a clear message. Before the next phase, run `cargo test`, `cargo clippy -- -D warnings` and `cargo fmt --check`. Ask me only when a decision cannot be undone or the data contradicts itself. Otherwise decide yourself and write the decision into `docs/DECISIONS.md`.

## Read this first

1. `design-reference/DESIGN.md`: colors, fonts, spacing, components, charts, accessibility rules, and the list of screens with routes.
2. The files in `design-reference/pages/`: one mock-up per screen. They use custom tags (`<x-dc>`, `<dc-import>`, `{{accent}}`), so treat them as markup and style reference and rebuild each screen as normal HTML and CSS. The track names and numbers in them are fake sample data. Do not copy the "SAMPLE DATA" tag into the app.
3. The sample rekordbox XML in `samples/`. If there is none, build a synthetic fixture first and tell me the format assumptions are unchecked.

## Technical requirements

- **Workspace** with the crates `core` (library, no UI), `cli` (binary `dj`) and `web` (local web interface).
- **Rekordbox XML:** `quick-xml` with `serde`. Be tolerant: ignore unknown attributes, treat missing fields as `Option`, read collections of more than 20,000 tracks in under 2 seconds.
- **Storage:** SQLite through `rusqlite` (feature `bundled`) for notes, logs, wishlist, checklists, settings. One file, `dj.db`, in the project folder. Migrations in `migrations/`.
- **Web:** `axum` serving embedded static files (`rust-embed` or `include_dir`) and server-rendered HTML templates (`askama` or `maud`). Plain CSS and a small amount of plain JavaScript, no build step. Dark theme exactly as in `DESIGN.md`. The accent color is one CSS variable, set from a saved setting. Fonts (Archivo Black, Space Grotesk, JetBrains Mono) are bundled with the app, not loaded from the internet.
- **Charts:** SVG drawn as described in `DESIGN.md`, generated on the server.
- **Audio:** `hound` for WAV, `ebur128` for loudness, `symphonia` only if needed for MP3 or FLAC.
- **External program:** only `ffmpeg`, through `std::process::Command`, and only in phase 6. Check at startup whether it exists and print a clear message if it does not.
- **Errors:** `thiserror` in `core`, `anyhow` in `cli` and `web`. No `unwrap()` outside tests.
- **Tests:** unit tests for all logic, integration tests with a small XML in `tests/fixtures/`. Include a synthetic fixture with at least 30 tracks covering the special cases (missing key, duplicates, low bitrate, no cue points, missing file).
- **Platform:** Windows 11 first, but it should also build on Linux and macOS. Use `std::path` everywhere.
- **Safety:** The toolbox only reads exports. It never changes my rekordbox files. The web server binds to 127.0.0.1 only.
- **Text:** All UI text, CLI output and error messages in English. Code, comments and docs in English.

## About the rekordbox XML (check against my real file)

- The collection is under `DJ_PLAYLISTS/COLLECTION` as `TRACK` elements with attributes such as `TrackID`, `Name`, `Artist`, `Genre`, `AverageBpm`, `Tonality`, `BitRate`, `Kind`, `TotalTime`, `PlayCount`, `Rating`, `Location`.
- Cue points are `POSITION_MARK` children of a `TRACK`. Tell memory cues, hot cues and loops apart through `Type` and `Num`.
- Playlists are nested `NODE` elements under `DJ_PLAYLISTS/PLAYLISTS` with `TRACK Key="<TrackID>"`.
- `Tonality` can be classic (for example `Am`, `F#m`) or Camelot, depending on the export. Support both and normalize to Camelot (`8A`, `8B`) internally.
- If my real file differs from this description, follow the real file and record the difference in `docs/DECISIONS.md`.

## Phase 1: Foundation, shell and library

1. Workspace, `README.md` with install and usage, `docs/DECISIONS.md`.
2. **Web shell:** layout, sidebar partial, design tokens as CSS variables, all routes from `DESIGN.md` (pages not built yet show a styled "Coming in a later phase" empty state). Active nav item set per route.
3. **Home** (`/`): upload or choose the XML (read on the server from the chosen file, nothing leaves the computer), summary tiles (tracks, playlists, BPM range, most common key), backup reminder (warn after 14 days), quick links. CLI: `dj import <file.xml>`.
4. **Library Check** (`/library`, `dj check`): finds duplicates (normalized title plus artist, and equal length within 2 seconds), tracks without key or with BPM 0, tracks without cue points, low quality (bitrate under 256 kbit/s for MP3, configurable), missing tags (artist, genre), files that do not exist at the stored path. Six tiles, findings table, per-row "Ignore" (stored in the database), CSV export.
5. **Track Prep** (`/prep`): per track, whether intro, break, drop and outro cues are set (detected by cue name or color, configurable), progress bar, filter chips (Incomplete, All, Complete).

## Phase 2: Track Finder and set planning

1. **Camelot logic** in `core`: compatible means same number, number ±1 with the same letter, same number with the other letter. Test all edge cases (12 to 1).
2. **Track Finder** (`/finder`, `dj next <track>`): ranked next tracks by harmonic fit, BPM distance (tolerance adjustable, default 4 %, plus half-time and double-time hits), genre, and how often I played them. Each result has a one-sentence reason and a match score as in the mock-up.
3. **Set Planner** (`/planner`): drag tracks into an order, set energy 1–5 per track. Draw the BPM and energy chart. Warnings for a BPM jump above 6, a key clash and an energy drop of more than 2 levels. Save, load and export sets as text.
4. **Auto Sorter** (`/sorter`, `dj sort`): from a pool (playlist) suggest an order with a rising BPM ramp and as many harmonic transitions as possible. Greedy plus local improvement, explain the choice in a code comment. Show transition pills (Same key, Key +1, A/B swap, Clash).
5. **Bridge Builder** (`/bridge`, `dj bridge <from> <to>`): choose 2–4 tracks in between that raise the tempo evenly and fit harmonically. Show the tempo ramp.
6. **Transition notes:** per track pair free text, rating 1–5 and date. Shown next to results in the Track Finder.

## Phase 3: Recordings and reports

1. **Set Report** (`/report`, `dj report <playlist>`): summary sentence, BPM curve, key order, most played tracks (from `PlayCount`).
2. **Tracklist** (`/tracklist`): a playlist order and track lengths become a tracklist with timestamps in the format `00:00 Artist - Title`, copy button and save-as-text. Transition length adjustable (default 32 bars, computed from each track's BPM).
3. **Loudness Check** (`/loudness`, `dj loudness <file.wav>`): integrated loudness (LUFS), loudness range, true peak, clipping moments and sudden jumps, a short verdict, loudness-over-time chart, event list.

## Phase 4: Practice, wishlist, gigs

1. **Practice Log** (`/practice`): session form (date, duration, goal, notes, self rating 1–5), streak, week total, 7-day bar chart, recent sessions.
2. **Wishlist** (`/wishlist`): title, artist, BPM, key, source (text), status (Open, Bought, Dropped), filter chips with counts.
3. **Backup reminder:** saved confirmation date, warning on Home after 14 days.
4. **Gig Checklists** (`/gig`): templates (Club gig, Open decks, Private party) with grouped, tickable items, progress bar, custom items.

## Phase 5: Calculators

`/calculators`: bars to time, loop length, BPM converter (pitch percent, half-time, double-time). Live results as you type (plain JavaScript on the page, same formulas as in `core`, covered by tests in `core`).

## Phase 6: Reels (needs ffmpeg)

1. **Clip Builder** (`/reels`, `dj clip`): phone video plus rekordbox WAV into a 9:16 clip (1080 by 1920). Sync with an audio offset in seconds. Optional title text for the first 2 seconds and subtitles from a plain text file with timestamps.
2. **Beat Markers** (`dj drops <file.wav>`): finds energy jumps and prints cut-point suggestions.
3. **Reel Stats:** reel entries (date, category, views, new followers), bar chart of average views per category.

## Quality requirements

- Every feature runs on the fixture and on my real XML without crashing. Bad input gives a clear English error message.
- Each screen matches its mock-up in layout, spacing, colors, type and components. Where the mock-up has no empty or error state, design one in the same style.
- Meet the accessibility rules in `DESIGN.md` (labels, contrast, no color-only meaning, focus rings).
- `README.md` explains in 10 lines how to build (`cargo build --release`), start (`dj web`) and import the first export.
- At the end: a short report of what is done, what is not, and which assumptions about the rekordbox XML held or changed.

## Order

Start with phase 1 and show me briefly what works after each phase. If my real XML is missing, build the synthetic fixture first and tell me the format assumptions are unchecked.
