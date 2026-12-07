# Decisions

Decisions made while building, with the reason. Newest phase at the bottom of each section.

## Requirements and scope

- **Two prompts.** The first brief (German) asked for a Swiss-German web UI. It was replaced by `PROMPT.md`
  (English UI, KØVAR design in `design-reference/`). `PROMPT.md` is followed; all UI text, CLI output,
  errors, code and docs are English.
- **Desktop app instead of a web interface.** On request, the toolbox is a native app built with
  `cargo build --release` (`kovar.exe`), not an axum web server. `PROMPT.md` items about axum, templates and
  `127.0.0.1` are therefore replaced: there is no server and no open network port at all. The `web` crate became
  `crates/app`.
- **GUI toolkit: egui/eframe.** Pure Rust, one self-contained `.exe`, no WebView or browser needed, works offline,
  builds on Windows, Linux and macOS. The design is rebuilt with egui painting and an egui theme from the
  `DESIGN.md` tokens. Alternatives: Tauri (would reuse HTML/CSS but is a web UI in a window and needs WebView2 and
  extra tooling), Slint/iced (smaller ecosystems for tables and custom drawing).
- **Renderer.** wgpu first (DirectX 12/Vulkan/Metal); if no suitable GPU driver exists, the app restarts with
  OpenGL (glow). This keeps it working in VMs and on old drivers.
- **Charts** are drawn with egui's painter as vector shapes following `DESIGN.md`
  (instead of server-side SVG).

## Data and storage

- **Crate names.** `core` would clash with Rust's built-in `core` crate, so the package is `dj-core`
  (folder `crates/core`). CLI package `dj-cli` with binary `dj`, app package `kovar-app` with binary `kovar`.
- **Where `dj.db` lives.** CLI and app share one database. Order: `KOVAR_HOME` env var; current folder if it
  holds `dj.db`; the nearest folder above the program that holds `dj.db` or the workspace `Cargo.toml` (so a
  double-clicked `target\release\kovar.exe` uses the project folder); otherwise the folder of the program, so
  the unzipped release keeps one `dj.db` next to `kovar.exe` and `dj.exe` wherever they are started from.
  `dj --db <file>` overrides it. `dj.toml` sits next to `dj.db`.
- **The export is not copied.** Import stores the absolute path of the XML in `dj.db` and reads it again on each
  start (20,000 tracks take about 0.2 s in a release build). Re-exporting to the same path and clicking
  *Read again* picks up changes. The file is only read.
- **Migrations** are SQL files in `migrations/`, embedded at compile time, version in `PRAGMA user_version`.
- **Dates** (backup reminder) use SQLite's `date('now','localtime')`, so no date crate is needed.
- **Ignored findings** are stored as (kind code, rekordbox TrackID). TrackIDs are stable inside one rekordbox
  library, so ignores survive re-imports. They are hidden from tiles, table and CSV unless *Show ignored* is on.
- **Accent color** is stored in `dj.db` (`settings.accent`). Only the four design colors are accepted.

## rekordbox XML (assumptions, NOT yet checked against a real export)

No real export was in `samples/`, so everything below comes from the brief and public knowledge of the format
and is tested only against the synthetic fixture. Please put a real export in `samples/` so it can be verified.

- Structure `DJ_PLAYLISTS/COLLECTION/TRACK` with attributes; `POSITION_MARK` children; playlists as nested
  `NODE` under `PLAYLISTS` with a top node named `ROOT`; `Type="0"` folder, `Type="1"` playlist.
- `KeyType="0"`: playlist entries reference `TrackID`; `KeyType="1"`: they reference `Location`. Both supported.
- `POSITION_MARK`: `Num="-1"` memory cue, `Num` 0–7 hot cue A–H; `Type="4"` loop (with `End`). Colors in
  `Red`/`Green`/`Blue`.
- `Location` is a percent-encoded URL: `file://localhost/C:/…` on Windows, `file://localhost/Users/…` on macOS.
- `Rating` is 0/51/102/153/204/255 for 0–5 stars. `TotalTime` is seconds, `BitRate` kbit/s.
- `Tonality` may be classic (`Am`, `F#m`, `Db`), Camelot (`8A`) or Open Key (`1m`); all are normalized to Camelot.
- All attributes are read as text and converted one by one, so a bad value in one track becomes "missing"
  instead of failing the import. Unknown attributes and elements are ignored. A duplicate TrackID keeps the first
  entry and adds a note.
- MP3 detection uses `Kind` containing "mp3" (also covers localized names like "MP3-Datei") or the file extension.

## Library Check

- **Six tiles, eight checks.** The mock-up has six tiles. "No key / BPM" counts both missing key and BPM 0;
  "Missing tags" counts missing artist and missing genre. Pills keep the specific problem ("No key", "BPM 0").
- **Duplicates**: same normalized title and artist, lengths within 2 s (configurable). Normalizing: lowercase,
  accents removed, punctuation ignored, "(Original Mix)" dropped, artists split at `&`, `,`, `feat.`, `x`, `vs`
  and sorted. Tracks without a length match on title and artist alone. Groups chain neighbours (100 s, 101.5 s,
  103 s form one group).
- **Low quality** only applies to MP3 (default limit 256 kbit/s, `[check] min_bitrate_mp3` in `dj.toml`).
- **File check** can be turned off (exports from another computer would otherwise flag every track).
- Without a filter, the tile with the most findings gets the accent border; *File missing* always uses the
  warning color, never the accent.
- Long lists show 200 rows at a time with *Show more*; the CSV always holds all active findings of the filter.

## Track Prep

- A cue counts for a role if its name contains a keyword as a whole word (keywords of 4+ letters also match the
  start of a word, e.g. "Intro2"), or if its color is within RGB distance 40 of a configured color. Names win
  over colors. Defaults: intro `intro/start/in/mix in` + green `#28E214`, break `break/breakdown/bd/build` + blue
  `#305AFF`, drop `drop/main/peak` + red `#E62828`, outro `outro/end/out/mix out` + orange `#E0641B`.
  The colors are the usual rekordbox hot cue colors but are unchecked against a real export. Change in `dj.toml`.
- The progress bar shows the share of **fully** prepared tracks (as in the mock-up text); the share of all cue
  roles set is shown below it.
- Incomplete tracks are sorted with the most finished first.

## App layout

- Minimum window size 960 × 640. The design's "sidebar stacks above content on narrow windows" is not needed in
  a desktop window with a minimum size.
- Keyboard focus shows a 2 px accent outline; custom widgets report names and states to screen readers
  (AccessKit). Status dots have hover text, a legend and an "n / 4" count. There is no animation.
- Pages of later phases show a styled "Coming in a later phase" empty state.
- Windows release builds hide the console window (`windows_subsystem = "windows"`). The window icon is drawn in
  code; an `.exe` file icon would need a resource build step and is left out for now.

## Phase 2: Track Finder and set planning

- **Camelot compatibility** follows the brief exactly: same key, number ±1 with the same letter (12 ↔ 1 wraps),
  same number with the other letter. "Energy boost" moves (+2, +7) count as clashes. Tests cover all 24 keys.
- **Track Finder score (0–100):** key 45 points (same 100 %, ±1 90 %, A/B swap 80 %, unknown 40 %, clash 0),
  tempo 35 (100 % at equal tempo, 50 % at the tolerance, 0 at twice the tolerance; half-/double-time hits × 0.85),
  genre 10 (unknown counts half), play count 10 (logarithmic, relative to your most played track). More plays
  rank higher because they are proven floor tracks; the weight is small so new tracks still show up.
  A rated transition note adds `(rating − 3) × 3` points. Tracks beyond twice the tolerance are not listed, so
  the "big jump" hint in the mock-up appears between 1× and 2× the tolerance. Several versions of one song
  (same normalized title and artist) are listed once, the best match. Tracks without BPM are never suggested.
- **Track search** (`dj next Kaltfront`, pickers in the app): TrackID first, then every word must appear in
  artist or title (accents and case ignored). Ambiguous words give a list of TrackIDs instead of a guess.
- **Energy is per track, not per set.** A track's energy rarely changes between sets, and the Track Finder can
  show it. It is stored in `dj.db` (`track_energy`). Tracks without energy count as 3 and are shown in the
  label color with a hover note.
- **Planner warnings:** tempo jump above 6 BPM (half-/double-time counts at its matching tempo, so 70 → 140 is
  fine), key clash (only when both keys are known), energy drop of more than 2 levels, track missing from the
  current export. Limits in `dj.toml` under `[planner]`.
- **Saved sets** store TrackIDs and an "Artist - Title" label, so a set still reads well if a track leaves the
  export. Saving under an existing name replaces that set. Export as text includes the warnings.
- **Reordering** in the Set Planner: drag the grip dots, or click a title for Move up / Move down (keyboard and
  screen-reader friendly), energy 1–5 and Remove.
- **Chart:** drawn with egui's painter in the mock-up's 640 × 280 coordinate system, scaled to the card. The BPM
  line uses the set's own range (shown in the legend as "BPM 130–150") instead of a second axis, which would
  crowd the chart. Hovering shows the track; screen readers get a summary with the warned positions.
- **Auto Sorter algorithm** (details in `crates/core/src/sorter.rs`): target tempo per slot on a line from start
  to end BPM; cost = tempo distance + weighted key cost + a falling-tempo penalty that is higher than any key
  cost, so the ramp always rises and keys are optimized within it. Start: per slot the unused track closest to
  the target tempo (keys only break near-ties), sorted by tempo. Then local improvement with swaps, moves
  within 12 slots and replacements from the unused pool until nothing improves (max. 60 passes). A 1000-track
  playlist sorts in well under a second. Deterministic.
  Harmonic priority slider maps to the key weight (0.5 to 5). Default range and length come from the playlist.
- **Bridge Builder:** 2–4 tracks; "Auto" uses steps of about 3 BPM. A dynamic program over the 150 closest
  tracks per slot minimizes squared distance to the even ramp + key cost + a penalty for steps above 6 BPM or
  tempo going backwards. "Find another bridge" leaves out the tracks of earlier suggestions; when no new bridge
  exists it starts over and says so. Uses the whole collection in the app; `dj bridge --within` limits it to a
  playlist.
- **Transition notes** are keyed by (from TrackID, to TrackID): mixing A → B can work while B → A does not. The
  date is set on every save. Shown under the reason in the Track Finder (click a result to edit).
- **Table widths:** the mock-ups give the Finder and Sorter tables a minimum width of 520/500 px. At the default
  1360 px window the cards are narrower, so the minimum is 440 px; below that the table scrolls sideways.
- **Start options** (`--track`, `--set`, `--playlist`, `--from`, `--to`) open a page with data. They make
  screenshots and quick starts easy and are applied once the collection has loaded.

## Phase 3: Recordings and reports

- **Set Report summary** is built from up to three sentences: tempo (rises/falls/stays, the longest flat run of
  at least three tracks within 0.5 BPM, jumps above 6 BPM, dips of more than 1 BPM), energy (only if at least
  two tracks have an energy from the Set Planner; a drop of 2 or more levels is named) and keys (all harmonic,
  where it breaks, or how many clashes). If tempo changes by more than 6 BPM in both directions, the sentence
  says the tempo "moves back and forth" instead of naming a direction. Half-/double-time counts at its matching
  tempo, as in the Set Planner.
- **Key order:** both keys of a clashing change get the amber chip (as in the mock-up), and the caption lists
  the clashes in words, so the meaning does not depend on color.
- **Most played:** top 5 by `PlayCount`, ties in playlist order; a track that is twice in the playlist counts
  once. The bar scale is the top track's count.
- **BPM curve:** grid lines every 5 BPM rounded around the playlist's range (at least 10 BPM tall); missing
  BPM values leave a gap in the line.
- **The Set Report starts with the first playlist** that has tracks; the playlist chooser sits in the page
  header as in the mock-up, next to "Export as text".
- **Tracklist timing:** a track starts at the previous start plus the previous length minus the mix time. The
  mix time is the bar count × 4 beats at the outgoing track's BPM (the incoming track is beatmatched to it);
  if that track has no BPM, the incoming track's BPM is used, otherwise no mix time. The mix time is capped at
  half of either track, so short tracks never get a negative slot. Missing lengths or BPM values are listed
  under the preview.
- **Tracklist format** is a template: `00:00` is the time, `00:00:00` always shows hours, `Artist` and `Title`
  are filled in, everything else is copied (`[00:00] Title by Artist` works). Below one hour times are `MM:SS`,
  from one hour on `H:MM:SS` (Mixcloud and YouTube both accept this). Defaults (32 bars, format) can be set in
  `dj.toml` under `[tracklist]`. Tracks without artist show "(unknown artist)".
- **Loudness measurement** uses `ebur128` (EBU R128 / ITU-R BS.1770): integrated loudness, loudness range,
  true peak (4× oversampling) and short-term loudness once per second for the chart. `hound` reads 8–32-bit
  PCM and 32-bit float WAV. The file is read in one-second blocks (a one-hour recording uses a few MB of
  memory and takes about 10 s on a laptop) on a worker thread with a progress bar. MP3/FLAC are not needed
  because rekordbox records WAV, so `symphonia` is not used; other files get a clear error.
- **Clipping:** a frame clips when any channel reaches full scale (the largest integer value, or 1.0 for float
  files). Clipped frames less than 0.5 s apart are one "clipping moment"; the event shows the frame count and
  the highest level in dBFS (above 0 only possible in float files).
- **Sudden jumps:** the short-term loudness of a 3-second window differs from the window right before it by at
  least 6 LU (`[loudness] jump_lu` in `dj.toml`). Quiet parts below -40 LUFS (gaps) and the first and last
  30 seconds (fade-in, fade-out) are ignored, the largest step of one change is reported, and reports are at
  least 15 s apart. A breakdown can trigger it; the verdict only asks you to listen to those moments.
- **Verdict:** "Fix before upload" for silence or more than 5 clipping moments / 200 clipped frames; otherwise
  "Ready to upload", with notes for clipping, a true peak above 0 dBTP (only when nothing clipped), quiet
  (below -14 LUFS) or very loud (above -6 LUFS) recordings, and jumps. Each note comes with one piece of
  advice. Limits in `dj.toml` under `[loudness]`. The verdict bar uses the accent, except for "Fix before
  upload", which uses the warning color.
- **Loudness chart:** the per-second curve is reduced to at most 580 points (energy mean per bucket). The top
  line is the loudest value rounded up to 2 LU, the bottom at least 8 LU lower (more, in 4 LU steps, if the
  quieter tenth of the recording needs it, at most 24 LU). Events get a warning ring on the curve and a legend.
- **No WAV in `samples/` yet:** the Loudness Check is tested with generated sine and float WAV files in unit
  tests and a synthetic 30-minute mix for the screenshots. Check it with a real rekordbox recording.

## Phase 4: Practice and gig prep

- **Backup reminder** was already built in Phase 1 (confirmation date in `dj.db`, warning on Home and in the
  CLI after 14 days, fixed as in the brief), so Phase 4 adds nothing to it.
- **"Today" comes from SQLite** (`date('now','localtime')`), so the app, the CLI and the tests agree on the
  local date without a date crate. Dates are stored as `YYYY-MM-DD` text; a small `Date` type does the
  calendar arithmetic (days since 1970, weekday, week start).
- **Practice streak:** consecutive days with at least one session, counted back from today. If today has no
  session yet, the streak counts from yesterday, so it does not drop to zero in the morning before you
  practise. Several sessions on one day count as one streak day.
- **Week total** runs from Monday (European week) to today; **sessions this month** is the calendar month.
  The 7-day chart shows today and the six days before, summed per day; the bar scale is the busiest day, at
  least 30 minutes, so one short session does not look like a full bar.
- **Session input:** duration 1–1440 minutes, any valid date (so you can log a session late; the date field
  starts at today), rating 1–5 (default 3). Goal and notes are optional. Sessions can be deleted
  from the expanded row; there is no editing, delete and re-enter instead (rarely needed, keeps the UI small).
- **Wishlist:** only the title is required. BPM 40–250 and the key (Camelot `8A` or classic `Am`, stored as
  Camelot) are checked when given. New entries are "Open"; the status is changed in the expanded row. The
  filter starts at "Open"; clicking the active chip again shows every entry. An entry whose title and artist
  match a track in the collection (same normalization as the duplicate check) gets the note "already in your
  collection", so you notice when you bought it elsewhere.
- **Gig checklist templates** are fixed in code (Club gig with the 16 items of the mock-up, Open decks,
  Private party), each with groups. Ticks are stored per template and item key, so changing the wording of a
  built-in item later keeps the ticks. Your own items are added to a group of one template, can be removed
  again (which also removes the tick), and appear after the built-in items of their group. "Untick all for
  the next gig" clears the ticks of the current template only and keeps your own items.
- **CLI:** `dj practice` and `dj wishlist` show the same data and can add entries; ticking checklist items is
  left to the app, because it is a click-through task.

## Phase 5: Calculators

- **No JavaScript:** the brief asks for "plain JavaScript on the page", but the toolbox is a native app, so the
  page calls the formulas in `dj_core::calc` directly every frame. Results update while you type, and the app
  and the CLI (`dj calc`) use the same tested code.
- **4/4 time** everywhere (4 beats per bar), as in techno and bounce.
- **Input:** decimal point or comma (`136,5`), a leading `+` (`+4`) and fractions for loops (`1/4` beat).
  Tempo 20–400 BPM, bars and beats more than 0 and at most 10 000, pitch between -100 % and +100 % (rekordbox
  "WIDE"); an empty pitch means 0 %. A wrong field shows "–" in the results and an English warning row in the
  card, the other cards keep working.
- **Formats:** "Bars to time" shows `M:SS` (as in the mock-up, `0:57`) and one bar in seconds with two
  decimals. Loop durations below one minute are seconds with two decimals (`6.86 s`), longer ones `M:SS`.
  Loop bars are named as fractions up to 1/16 (`1/4 bar`), otherwise up to two decimals (`2.5 bars`).
- **BPM converter:** "With pitch" is `BPM × (1 + pitch / 100)`. Half-time and double-time are of the track's
  own tempo, as in the mock-up (136 at +4 % shows 68 and 272). The CLI also prints the pitch needed to reach a
  target tempo (`dj calc bpm 136 --to 140` gives +2.94 %).
- The fields start with the mock-up values and are not saved; the calculators need no collection.

## Phase 6: Reels

- **ffmpeg is an external program,** found in this order: `[reels] ffmpeg` in `dj.toml`, `ffmpeg.exe` next to
  the toolbox, `ffmpeg` in `PATH`. It is started with an argument list (no shell, no console window on
  Windows) and only ever reads the two inputs and writes a new file. Only the Clip Builder needs it; Beat
  Markers and Reel Stats are pure Rust. If it is missing, the error says how to install it.
- **Clip Builder timing:** the phone video gives the picture and the clip length. "Clip start" is where the
  phone video starts in the recording (seconds or `30:32`); the sound starts at clip start + audio offset
  (offset can be negative, e.g. `-0.2`; the sum must be inside the recording). The clip ends with the video or
  the recording, whichever ends first. The video's own sound is not used.
- **9:16 output:** the video is scaled to fill 1080 × 1920 and cropped in the middle (no black bars), H.264
  (CRF 20, `yuv420p`, `+faststart` for phones) and AAC 256 kbit/s, 48 kHz. Phone rotation metadata is applied by
  ffmpeg.
- **Title and subtitles** are rendered from one generated ASS subtitle file with ffmpeg's `subtitles` filter
  (libass, included in the common Windows builds): the title in large bold white text with an outline near the
  top for 2 s with a short fade, subtitles near the bottom. The file is written to a temporary folder that is
  deleted afterwards, and ffmpeg runs in that folder so no path needs escaping in the filter. `{`, `}` and `\`
  in texts become `(`, `)` and `/`, because ASS would read them as style codes. Font: Arial (always on Windows;
  libass picks a similar font elsewhere).
- **Subtitle file format:** one subtitle per line, `0:05 Text` or `0:05-0:08 Text`, times from the start of the
  clip; without an end a subtitle lasts until the next one, at most 4 s. Empty lines and `#` comments are
  skipped; errors name the line.
- **Never overwrite:** the output is `<video name>-reel.mp4` next to the video, `-reel-2.mp4` and so on if that
  exists; ffmpeg also runs with `-n`. A chosen output that exists, is an input or is not `.mp4` is refused.
- **Beat Markers** (`dj drops`, Reels page): the recording is mixed to mono and low-passed at 150 Hz (two
  one-pole filters) so only kick and bass count; every 0.5 s gets the band energy in dB. A cut point is where the
  average of the next 4 s is at least 6 dB above the average of the 8 s before (`[reels] marker_db`); 12 dB or
  more is "strong" and labelled "Energy jump, drop", smaller rises are "medium", "Break ends" (as in the
  mock-up). Points are at least 30 s apart (the stronger wins), the first 30 s are skipped (fade-in), and the
  8 s before must not contain silence. Each point suggests a 30 s reel from 8 s before to 22 s after; clicking a
  row on the page puts that start and the WAV into the Clip Builder. A loudness-only detector was not used
  because a DJ mix keeps its loudness through breaks; the bass is what drops. Tested with generated mixes; please
  check with a real recording.
- **Reel Stats:** entries with date, category (free text, suggestions: Mixing clips, Tips, Behind the scenes,
  Gig moments, plus your own), views, new followers and an optional title. Categories are grouped without
  regard to case. The chart shows average views per category, highest first, bar length relative to the top
  category, with count and average new followers in the tooltip; below are the recent reels with "Remove".
  Views accept `1,240`, `1.240` or `1'240`. The "SAMPLE DATA" tag of the mock-up is not shown, because the page
  only shows your own data.
- **Section chips** (Clip Builder, Beat Markers, Reel Stats) scroll to their card instead of hiding the others,
  so the page matches the mock-up, which shows all three at once.
- **The "coming in a later phase" placeholder** was removed: every page of the design now exists.

