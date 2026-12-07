//! KØVAR Toolbox desktop app (`kovar.exe`).

// No console window behind the app in release builds on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod pages;
mod theme;
mod widgets;

use dj_core::Workspace;
use eframe::egui;

fn main() -> eframe::Result {
    let ws = Workspace::discover();
    // Optional start page and data, for example `kovar --page finder --track "Kaltfront"`.
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let start = app::StartOptions {
        page: value("--page").and_then(|k| app::Page::from_key(&k)),
        track: value("--track"),
        set: value("--set"),
        playlist: value("--playlist"),
        from: value("--from"),
        to: value("--to"),
        wav: value("--wav").map(std::path::PathBuf::from),
        drops: value("--drops").map(std::path::PathBuf::from),
    };
    // wgpu (DirectX 12 / Vulkan / Metal) first; OpenGL if no suitable GPU driver is found.
    match run(ws.clone(), start.clone(), eframe::Renderer::Wgpu) {
        Err(e) if is_graphics_error(&e) => run(ws, start, eframe::Renderer::Glow),
        other => other,
    }
}

fn is_graphics_error(e: &eframe::Error) -> bool {
    matches!(e, eframe::Error::Wgpu(_))
}

fn run(ws: Workspace, start: app::StartOptions, renderer: eframe::Renderer) -> eframe::Result {
    let options = eframe::NativeOptions {
        renderer,
        viewport: egui::ViewportBuilder::default()
            .with_title("KØVAR Toolbox")
            .with_app_id("kovar-toolbox")
            .with_inner_size([1360.0, 900.0])
            .with_min_inner_size([960.0, 640.0])
            .with_drag_and_drop(true)
            .with_icon(icon()),
        ..Default::default()
    };
    eframe::run_native(
        "KØVAR Toolbox",
        options,
        Box::new(move |cc| {
            let mut app = app::KovarApp::new(&cc.egui_ctx, ws);
            app.start_with(start);
            Ok(Box::new(app))
        }),
    )
}

/// Window icon drawn in code: an accent ring with a stroke (the Ø) on a dark square.
fn icon() -> egui::IconData {
    const N: u32 = 64;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    let c = (N as f32 - 1.0) / 2.0;
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 - c, y as f32 - c);
            let d = (dx * dx + dy * dy).sqrt();
            let ring = (17.0..=23.0).contains(&d);
            // Diagonal stroke from bottom left to top right.
            let stroke = (dx + dy).abs() < 3.5 && d < 28.0;
            let px = if ring || stroke {
                [0xFF, 0x3D, 0x6E, 0xFF]
            } else {
                [0x0B, 0x0B, 0x0C, 0xFF]
            };
            rgba.extend_from_slice(&px);
        }
    }
    egui::IconData {
        rgba,
        width: N,
        height: N,
    }
}
