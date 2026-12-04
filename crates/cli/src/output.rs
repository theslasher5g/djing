//! Tables and bars for the terminal.

use comfy_table::presets::UTF8_FULL_CONDENSED;
use comfy_table::{Cell, CellAlignment, ContentArrangement, Table};
use dj_core::check::{CheckReport, IssueGroup, IssueKind};
use dj_core::prep::{CueRole, PrepReport};
use dj_core::summary::Summary;

fn table(header: &[&str]) -> Table {
    let mut t = Table::new();
    t.load_style(UTF8_FULL_CONDENSED)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_header(header.iter().map(|h| Cell::new(*h)));
    t
}

/// Text bar, for example `██████░░░░`.
pub fn bar(fraction: f64, width: usize) -> String {
    let f = fraction.clamp(0.0, 1.0);
    let filled = (f * width as f64).round() as usize;
    format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
}

fn fmt_bpm(b: Option<f64>) -> String {
    b.map(|v| format!("{v:.1}")).unwrap_or_else(|| "–".into())
}

pub fn print_summary(s: &Summary) {
    if let Some(p) = &s.product {
        println!("Exported by:  {p}");
    }
    println!("Tracks:       {}", s.tracks);
    println!("Playlists:    {}", s.playlists);
    println!(
        "BPM range:    {} to {} (median {}, {} of {} tracks have a BPM)",
        fmt_bpm(s.bpm_min),
        fmt_bpm(s.bpm_max),
        fmt_bpm(s.bpm_median),
        s.tracks_with_bpm,
        s.tracks
    );
    if let Some(k) = &s.most_common_key {
        println!("Most common key: {k}");
    }

    if !s.bpm_bands.is_empty() {
        println!();
        println!("BPM distribution:");
        let max = s.bpm_bands.iter().map(|b| b.1).max().unwrap_or(1).max(1);
        for (band, n) in &s.bpm_bands {
            println!("  {band:>9}  {} {n}", bar(*n as f64 / max as f64, 30));
        }
    }

    println!();
    println!("Key distribution (Camelot):");
    let max = s.keys.iter().map(|k| k.count).max().unwrap_or(1).max(1);
    for k in &s.keys {
        println!(
            "  {:>3} {:<4} {} {}",
            k.key,
            k.classic,
            bar(k.count as f64 / max as f64, 30),
            k.count
        );
    }
    println!("  no key: {}", s.without_key);
    if !s.unknown_key_values.is_empty() {
        println!(
            "  unrecognized values: {}",
            s.unknown_key_values
                .iter()
                .map(|v| format!("\"{v}\""))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }

    if !s.kinds.is_empty() {
        println!();
        println!("File types:");
        for (kind, n) in &s.kinds {
            println!("  {kind:<14} {n}");
        }
    }

    if !s.warnings.is_empty() {
        println!();
        println!("Notes from reading the file:");
        for w in s.warnings.iter().take(20) {
            println!("  • {w}");
        }
        if s.warnings.len() > 20 {
            println!("  … and {} more", s.warnings.len() - 20);
        }
    }
}

pub fn print_check(r: &CheckReport, filter: Option<&[IssueKind]>, limit: usize) {
    println!();
    let mut overview = table(&["Group", "Findings"]);
    for g in IssueGroup::ALL {
        overview.add_row(vec![
            Cell::new(g.label()),
            Cell::new(r.group_count(g)).set_alignment(CellAlignment::Right),
        ]);
    }
    println!("{overview}");
    println!(
        "Tracks without findings: {} of {}",
        r.clean_tracks(),
        r.tracks_checked
    );
    if r.ignored_count() > 0 {
        println!("Ignored findings (not shown): {}", r.ignored_count());
    }

    for kind in IssueKind::ALL {
        let n = r.count(kind);
        if n == 0 || filter.is_some_and(|f| !f.contains(&kind)) {
            continue;
        }
        println!();
        let title = match kind {
            IssueKind::NoArtist => "Missing tag: artist",
            IssueKind::NoGenre => "Missing tag: genre",
            other => other.label(),
        };
        println!("{title} ({n}), code \"{}\":", kind.code());
        let mut t = table(&["TrackID", "Artist", "Title", "Detail"]);
        for i in r.of_kind(kind).take(limit) {
            t.add_row(vec![
                i.track_id.as_str(),
                i.artist.as_str(),
                i.title.as_str(),
                i.detail.as_str(),
            ]);
        }
        println!("{t}");
        if n > limit {
            println!(
                "  … {} more (all of them with --all, or as CSV with --csv)",
                n - limit
            );
        }
    }
}

pub fn print_prep(r: &PrepReport, limit: usize, min_done: u8) {
    println!(
        "Collection progress: {} {} of {} tracks fully prepared · {:.0} %",
        bar(r.progress, 30),
        r.complete,
        r.total,
        r.progress * 100.0
    );
    println!(
        "Cue roles set: {:.0} % · untouched tracks: {}",
        r.role_progress * 100.0,
        r.untouched
    );
    println!();
    for (_, label, n) in &r.per_role {
        let f = if r.total == 0 {
            0.0
        } else {
            *n as f64 / r.total as f64
        };
        println!("  {label:<6} {} {n}/{}", bar(f, 20), r.total);
    }

    let mut open: Vec<_> = r
        .tracks
        .iter()
        .filter(|t| !t.is_complete() && t.done >= min_done)
        .collect();
    // Almost finished tracks first: that is where a few cues help most.
    open.sort_by_key(|t| std::cmp::Reverse(t.done));
    if open.is_empty() {
        println!();
        println!("No incomplete tracks.");
        return;
    }
    println!();
    println!("Incomplete tracks ({}), almost finished first:", open.len());
    let mut header = vec!["TrackID", "Artist", "Title"];
    header.extend(CueRole::ALL.iter().map(|r| r.label()));
    header.push("Done");
    let mut t = table(&header);
    for p in open.iter().take(limit) {
        let mut row = vec![
            Cell::new(&p.track_id),
            Cell::new(&p.artist),
            Cell::new(&p.title),
        ];
        for role in CueRole::ALL {
            // Text, not just a symbol, so the table works without color or special glyphs.
            row.push(
                Cell::new(if p.has(role) { "set" } else { "-" })
                    .set_alignment(CellAlignment::Center),
            );
        }
        row.push(Cell::new(format!("{} / 4", p.done)));
        t.add_row(row);
    }
    println!("{t}");
    if open.len() > limit {
        println!("  … {} more (all of them with --all)", open.len() - limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars() {
        assert_eq!(bar(0.5, 4), "██░░");
        assert_eq!(bar(2.0, 3), "███");
        assert_eq!(bar(-1.0, 2), "░░");
    }
}
