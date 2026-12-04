//! Design tokens from `design-reference/DESIGN.md`, fonts and the egui style.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Vec2,
};

pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x10, 0x10, 0x12);
pub const SURFACE: Color32 = Color32::from_rgb(0x14, 0x14, 0x16);
pub const SURFACE_2: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1E);
pub const BORDER: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x2E);
pub const DIVIDER: Color32 = Color32::from_rgb(0x22, 0x22, 0x26);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x5A, 0x5A, 0x5E);
pub const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF1, 0xEC);
pub const TEXT_2: Color32 = Color32::from_rgb(0xD8, 0xD7, 0xD2);
pub const TEXT_3: Color32 = Color32::from_rgb(0xB5, 0xB5, 0xB0);
pub const MUTED: Color32 = Color32::from_rgb(0x9A, 0x9A, 0x9A);
pub const LABEL: Color32 = Color32::from_rgb(0x8A, 0x8A, 0x86);
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);
pub const WARNING: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);

/// Font family for headings and big numbers.
pub fn archivo() -> FontFamily {
    FontFamily::Name("archivo".into())
}

/// Space Grotesk Medium (weight 500).
pub fn grotesk_medium() -> FontFamily {
    FontFamily::Name("grotesk-medium".into())
}

pub fn heading(size: f32) -> FontId {
    FontId::new(size, archivo())
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, grotesk_medium())
}

pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Parses `#RRGGBB` into a color, falling back to the default accent.
pub fn parse_hex(hex: &str) -> Color32 {
    dj_core::Rgb::from_hex(hex)
        .map(|c| Color32::from_rgb(c.r, c.g, c.b))
        .unwrap_or(Color32::from_rgb(0xFF, 0x3D, 0x6E))
}

/// Registers the bundled fonts. egui's own fonts stay as fallbacks for rare glyphs.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        &mut fonts,
        "ArchivoBlack",
        include_bytes!("../assets/fonts/ArchivoBlack-Regular.ttf"),
    );
    add(
        &mut fonts,
        "SpaceGrotesk",
        include_bytes!("../assets/fonts/SpaceGrotesk-Regular.ttf"),
    );
    add(
        &mut fonts,
        "SpaceGroteskMedium",
        include_bytes!("../assets/fonts/SpaceGrotesk-Medium.ttf"),
    );
    add(
        &mut fonts,
        "JetBrainsMono",
        include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf"),
    );

    let fallback_prop = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let fallback_mono = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let with = |first: &str, rest: &[String]| {
        let mut v = vec![first.to_owned()];
        v.extend(rest.iter().cloned());
        v
    };
    fonts.families.insert(
        FontFamily::Proportional,
        with("SpaceGrotesk", &fallback_prop),
    );
    fonts
        .families
        .insert(FontFamily::Monospace, with("JetBrainsMono", &fallback_mono));
    fonts
        .families
        .insert(archivo(), with("ArchivoBlack", &fallback_prop));
    fonts
        .families
        .insert(grotesk_medium(), with("SpaceGroteskMedium", &fallback_prop));
    ctx.set_fonts(fonts);
}

/// Applies the dark theme. Called again whenever the accent changes.
pub fn apply_style(ctx: &egui::Context, accent: Color32) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, heading(28.0)),
            (TextStyle::Body, body(14.0)),
            (TextStyle::Button, medium(14.0)),
            (TextStyle::Small, body(13.0)),
            (TextStyle::Monospace, mono(14.0)),
        ]
        .into();

        let s = &mut style.spacing;
        s.item_spacing = Vec2::new(8.0, 8.0);
        s.button_padding = Vec2::new(16.0, 10.0);
        s.interact_size = Vec2::new(24.0, 24.0);
        s.icon_width = 20.0;
        s.icon_width_inner = 12.0;
        s.icon_spacing = 8.0;

        let v = &mut style.visuals;
        v.dark_mode = true;
        v.override_text_color = None;
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.extreme_bg_color = BG;
        v.text_edit_bg_color = Some(BG);
        v.faint_bg_color = SURFACE_2;
        v.hyperlink_color = accent;
        v.warn_fg_color = WARNING;
        v.error_fg_color = WARNING;
        v.selection.bg_fill = accent.linear_multiply(0.35);
        // Keyboard focus and text selection use the accent, as the design asks.
        v.selection.stroke = Stroke::new(2.0, accent);
        v.text_cursor.stroke = Stroke::new(2.0, accent);

        let radius = CornerRadius::same(8);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = SURFACE;
        w.noninteractive.weak_bg_fill = SURFACE;
        w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_2);
        w.noninteractive.corner_radius = radius;

        w.inactive.bg_fill = BG;
        w.inactive.weak_bg_fill = SURFACE_2;
        w.inactive.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT_2);
        w.inactive.corner_radius = radius;

        w.hovered.bg_fill = SURFACE_2;
        w.hovered.weak_bg_fill = SURFACE_2;
        w.hovered.bg_stroke = Stroke::new(1.0, accent);
        w.hovered.fg_stroke = Stroke::new(1.5, TEXT);
        w.hovered.corner_radius = radius;
        w.hovered.expansion = 0.0;

        w.active.bg_fill = SURFACE_2;
        w.active.weak_bg_fill = SURFACE_2;
        w.active.bg_stroke = Stroke::new(2.0, accent);
        w.active.fg_stroke = Stroke::new(2.0, TEXT);
        w.active.corner_radius = radius;
        w.active.expansion = 0.0;

        w.open = w.active;
    });
}
