# KØVAR Toolbox: design reference

Dark UI for a local DJ toolbox. All UI text is English. The files in `pages/` are design mock-ups (one per screen) written as HTML with a few custom tags (`<x-dc>`, `<dc-import>`, `{{accent}}`). Read them as markup and style reference. Do not try to run them. Copy the structure, spacing and colors, and rebuild each screen as normal HTML and CSS in the web crate. The numbers and track names in the mock-ups are fake sample data. The real app must show real data and needs empty states in the same style.

## Brand

- Name: KØVAR (the Ø is a letter with a stroke, keep it in the logo and titles). In file names, URLs and code use `kovar`.
- Logo in the sidebar: `K`, then `Ø` in the accent color, then `VAR`, in Archivo Black, 22 px, letter-spacing 0.06em. Under it `TOOLBOX` in Space Grotesk, 11 px, letter-spacing 0.3em, color `#9A9A9A`.

## Color tokens

| Token | Value | Use |
| --- | --- | --- |
| `--bg` | `#0B0B0C` | Page background, input background |
| `--sidebar` | `#101012` | Sidebar |
| `--surface` | `#141416` | Cards |
| `--surface-2` | `#1B1B1E` | Chips, active nav item, hover, result tiles |
| `--border` | `#2A2A2E` | Card borders, bar tracks, input borders |
| `--divider` | `#222226` | Row dividers inside tables |
| `--border-strong` | `#5A5A5E` | Pills, dashed dropzone, secondary buttons, checkbox border |
| `--text` | `#F2F1EC` | Main text |
| `--text-2` | `#D8D7D2` | Body text in rows |
| `--text-3` | `#B5B5B0` | Subtitles, secondary text |
| `--muted` | `#9A9A9A` | Hints, small captions |
| `--label` | `#8A8A86` | Section labels, table headers, row numbers |
| `--accent` | `#FF3D6E` | Accent (default). Must be one CSS variable so it can be changed in one place |
| `--on-accent` | `#0B0B0C` | Text on accent-filled buttons and chips |
| `--warning` | `#FFB020` | Warnings, conflicts, missing files. Never use the accent for warnings |

Accent options used in the design tweaks: `#FF3D6E` (default), `#C6FF3D`, `#3DD6FF`, `#FFB020`. Provide a setting that stores the choice in the database.

## Typography

- Headings and big numbers: Archivo Black, weight 400. Page title (`h1`) 40 px, letter-spacing 0.02em. Stat numbers 30–36 px. Card titles in cards 24–28 px.
- Body: Space Grotesk 400 and 500. Body 14–15 px, subtitle under the title 15 px in `--text-3`, captions 13 px in `--muted`.
- Numbers (BPM, key, energy, timestamps, durations, counts): JetBrains Mono 500.
- Section labels: 12 px, uppercase, letter-spacing 0.25em, color `--label`. In stat tiles use 12 px, letter-spacing 0.2em, color `--text-3`.
- Table headers: 11 px, uppercase, letter-spacing 0.2em, color `--label`.
- Load fonts locally (bundle the font files with the app) so the app works offline.

## Layout

- Page shell: sidebar 248 px wide on the left, main area on the right. On narrow windows the sidebar stacks above the main area (flex-wrap). Main area has minimum width 560 px, padding 32 px top and bottom and 40 px left and right, and a 28 px gap between blocks.
- Page header: title and subtitle on the left, optional actions on the right, wraps on small widths.
- Cards: padding 24 px, radius 10 px, 1 px border `--border`, background `--surface`, 16 px gap inside.
- Card grids: CSS grid with `repeat(auto-fit, minmax(300px, 1fr))` (340 px for the Set Planner and Set Report, 170–190 px for stat tiles), 24 px gap (16 px for stat tiles).
- Tables are built from CSS grid rows, not `<table>`, but use real table semantics in the app if you can (`role="table"`). Row padding 12–14 px, divider `--divider`. Wide tables scroll horizontally inside their card.

## Components

- **Sidebar:** logo, then nav with group headings (SETS, LIBRARY, RECORDINGS, MORE) in 11 px uppercase `--label`. Nav items 14 px, padding 9 px 12 px, radius 6 px, color `--text-3`, hover background `--surface-2`. Active item: background `--surface-2`, text `--text`, an inset 3 px accent bar on the left.
- **Primary button:** accent background, `--on-accent` text, radius 8 px, padding 10 px 16 px, weight 500.
- **Secondary button:** transparent, 1 px accent border, accent text.
- **Tertiary button:** transparent, 1 px `--border-strong` border, `--text-2` text.
- **Field:** background `--bg`, 1 px `--border`, radius 8 px, padding 11 px 12 px, label above in 13 px `--text-3`. Numeric fields use the mono font.
- **Checkbox:** 18–20 px square, radius 4–5 px, 1 px `--border-strong`. Checked: accent fill and border. Needs a real `<input type="checkbox">` with a visible label in the app.
- **Slider/bar:** 6 px high (8 px for progress), radius 3–4 px, track `--border`, fill accent.
- **Chip:** padding 8 px 12 px, radius 6 px, background `--surface-2`, mono text. Highlighted chip: accent fill and `--on-accent` text.
- **Pill:** radius 999 px, 1 px border, 13 px text. Neutral: `--border-strong` and `--text-2`. Positive or selected: accent border and text. Warning: `--warning` border and text.
- **Filter chip:** like a pill with padding 8 px 14 px. Selected: accent border and text.
- **Stat tile:** card with label on top and a big Archivo Black number. The tile that is selected or most important gets an accent border and accent number. Warning tiles use `--warning`.
- **Match bar:** bar plus a mono score, accent fill.
- **Warning row:** `--surface-2` background, 4 px left border `--warning`, mono "Track N" label in `--warning`, then the message.
- **Key chip:** mono, `--surface-2`. A harmonic clash gets a `--warning` border and text.
- **Dropzone:** dashed 1 px `--border-strong`, centered text, primary button.
- **Code/preview block:** background `--bg`, 1 px `--border`, radius 8 px, mono 14 px, line height 1.8.
- **"SAMPLE DATA" tag:** appears only in the mock-ups. Do not ship it.

## Charts

SVG, drawn on the server or in the browser. Grid lines `--border`, axis labels mono 12 px `--label` (x labels `--text-3`). Energy line: accent, 3 px, round joins, with 4 px dots. BPM line: `#B5B5B0`, 2 px, dashed `6 5`. Warnings: 3 px `--warning` ring, radius 11, around the point. Bar charts use accent bars with the value above in mono 13 px. Every chart has `role="img"` and an `aria-label` that states the main finding, and a legend that does not rely on color alone (line style and labels).

## Accessibility rules

- Do not rely on color alone. Warnings have text and a label as well as the amber color. Prep status dots have a legend and a "n / 4" count next to them.
- All text must keep at least 4.5:1 contrast on its background. The palette above was chosen for that. Do not lighten `--label` or `--muted` less than shown.
- Every control has a label. Focus rings: 2 px outline in the accent color with 2 px offset.
- Respect `prefers-reduced-motion`. The design has no animation. Keep it that way, except for a short fade on page change if you want one.

## Screens, routes and source files

| Screen | Route | Mock-up file | Main content |
| --- | --- | --- | --- |
| Home | `/` | `pages/Home.dc.html` | Dropzone for the rekordbox XML, collection stat tiles, backup reminder, quick links |
| Track Finder | `/finder` | `pages/Main.dc.html` | Current track card with BPM tolerance and options, ranked next tracks with match bars and reasons |
| Set Planner | `/planner` | `pages/SetPlanner.dc.html` | Energy and BPM chart, warnings, ordered track list with energy per track |
| Auto Sorter | `/sorter` | `pages/AutoSorter.dc.html` | Settings, suggested order with transition pills |
| Bridge Builder | `/bridge` | `pages/Bridge.dc.html` | From and to track, bridge tracks, tempo ramp |
| Library Check | `/library` | `pages/Library.dc.html` | Six stat tiles, findings table, CSV export |
| Track Prep | `/prep` | `pages/TrackPrep.dc.html` | Progress bar, filter chips, cue-status table |
| Wishlist | `/wishlist` | `pages/Wishlist.dc.html` | Add form, status filter chips, table |
| Set Report | `/report` | `pages/SetReport.dc.html` | Summary, BPM curve, key order, most played |
| Tracklist | `/tracklist` | `pages/Tracklist.dc.html` | Settings, timestamped preview, copy and save |
| Loudness Check | `/loudness` | `pages/Loudness.dc.html` | Four stat tiles, verdict, loudness chart, event list |
| Practice Log | `/practice` | `pages/Practice.dc.html` | Streak and week tiles, new-session form, 7-day bars, recent sessions |
| Gig Checklists | `/gig` | `pages/GigChecklist.dc.html` | Template chips, progress, grouped checklist, add item |
| Calculators | `/calculators` | `pages/Calculators.dc.html` | Bars to time, loop length, BPM converter |
| Reels | `/reels` | `pages/Reels.dc.html` | Clip builder, beat markers, reel stats |
| Sidebar | all pages | `pages/Sidebar.dc.html` | Shared navigation, build it once as a template partial |

`Sidebar.dc.html` shows how the active item is chosen: a prop `active` with the keys `home`, `finder`, `planner`, `sorter`, `bridge`, `library`, `prep`, `wishlist`, `report`, `tracklist`, `loudness`, `practice`, `gig`, `calc`, `reels`.
