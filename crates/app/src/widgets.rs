//! Components from `DESIGN.md`, drawn with egui.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Response,
    RichText, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};

use crate::theme::{
    self, BORDER, BORDER_STRONG, LABEL, ON_ACCENT, SURFACE, SURFACE_2, TEXT_2, TEXT_3, WARNING,
};

/// Meaning of a highlighted element. Warnings never use the accent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Neutral,
    Accent,
    Warning,
}

impl Tone {
    pub fn color(self, accent: Color32, neutral: Color32) -> Color32 {
        match self {
            Tone::Neutral => neutral,
            Tone::Accent => accent,
            Tone::Warning => WARNING,
        }
    }
}

/// Card: surface background, 1 px border, radius 10, padding 24.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_with(ui, BORDER, Margin::same(24), add)
}

/// Card with a custom border color and padding.
pub fn card_with<R>(
    ui: &mut Ui,
    border: Color32,
    margin: Margin,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 16.0;
            add(ui)
        })
        .inner
}

/// Section label: 12 px, uppercase, letter-spacing 0.25em.
pub fn section_label(ui: &mut Ui, text: &str) -> Response {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::body(12.0))
            .extra_letter_spacing(3.0)
            .color(LABEL),
    )
}

/// Table header cell: 11 px, uppercase, letter-spacing 0.2em.
pub fn table_header_text(text: &str) -> RichText {
    RichText::new(text.to_uppercase())
        .font(theme::body(11.0))
        .extra_letter_spacing(2.2)
        .color(LABEL)
}

/// Caption text: 13 px, muted.
pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .font(theme::body(13.0))
        .color(theme::MUTED)
}

/// Accent-filled button.
pub fn primary_button(ui: &mut Ui, accent: Color32, text: &str) -> Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .font(theme::medium(14.0))
                .color(ON_ACCENT),
        )
        .fill(accent)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8)),
    )
}

/// Transparent button with an accent border.
pub fn secondary_button(ui: &mut Ui, accent: Color32, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(theme::medium(14.0)).color(accent))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, accent))
            .corner_radius(CornerRadius::same(8)),
    )
}

/// Transparent button with a neutral border.
pub fn tertiary_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(theme::medium(14.0)).color(TEXT_2))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, BORDER_STRONG))
            .corner_radius(CornerRadius::same(8)),
    )
}

/// Small text button without a frame, like "Ignore" in the findings table.
pub fn link_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).font(theme::body(13.0)).color(TEXT_3)).frame(false),
    )
}

/// Pill: radius 999, 1 px border, 13 px text.
pub fn pill(ui: &mut Ui, text: &str, tone: Tone, accent: Color32) -> Response {
    let color = tone.color(accent, TEXT_2);
    let border = tone.color(accent, BORDER_STRONG);
    Frame::new()
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::body(13.0)).color(color))
        })
        .response
}

/// Filter chip (pill shape, 8×14 padding). Selected: accent border and text.
pub fn filter_chip(ui: &mut Ui, text: &str, selected: bool, accent: Color32) -> Response {
    let (color, border) = if selected {
        (accent, accent)
    } else {
        (TEXT_3, BORDER)
    };
    let resp = ui.add(
        egui::Button::new(RichText::new(text).font(theme::body(13.0)).color(color))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(255))
            .min_size(Vec2::new(0.0, 34.0)),
    );
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, text));
    resp
}

/// Full-width bar: track `--border`, fill in `color`.
pub fn progress_bar(ui: &mut Ui, fraction: f32, height: f32, color: Color32, label: &str) {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let r = CornerRadius::same((height / 2.0) as u8);
    ui.painter().rect_filled(rect, r, BORDER);
    let f = fraction.clamp(0.0, 1.0);
    if f > 0.0 {
        let fill = Rect::from_min_size(rect.min, Vec2::new(rect.width() * f, height));
        ui.painter().rect_filled(fill, r, color);
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::ProgressIndicator, true, label));
}

/// Stat tile: label on top, big Archivo Black number below.
pub fn stat_tile(
    ui: &mut Ui,
    label: &str,
    value: &str,
    tone: Tone,
    selected: bool,
    accent: Color32,
    clickable: bool,
) -> Response {
    let number_color = tone.color(accent, theme::TEXT);
    let border = if selected {
        // Selected tiles get the accent border, warning tiles keep their warning color.
        if tone == Tone::Warning {
            WARNING
        } else {
            accent
        }
    } else if tone == Tone::Accent {
        accent
    } else {
        BORDER
    };
    let inner = Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(20, 18))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(
                RichText::new(label.to_uppercase())
                    .font(theme::body(12.0))
                    .extra_letter_spacing(2.4)
                    .color(TEXT_3),
            );
            ui.label(
                RichText::new(value)
                    .font(theme::heading(34.0))
                    .color(number_color),
            );
        });
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(inner.response.rect, inner.response.id, sense);
    if clickable && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.has_focus() {
        focus_ring(ui, resp.rect, accent);
    }
    let text = format!("{label}: {value}");
    if clickable {
        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, &text));
    } else {
        resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    }
    resp
}

/// 2 px accent outline with 2 px offset, for custom focusable elements.
pub fn focus_ring(ui: &Ui, rect: Rect, accent: Color32) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        CornerRadius::same(10),
        Stroke::new(2.0, accent),
        StrokeKind::Outside,
    );
}

/// Lays out `count` cells in a responsive grid, like CSS
/// `repeat(auto-fit, minmax(min_width, 1fr))`.
pub fn grid(
    ui: &mut Ui,
    count: usize,
    min_width: f32,
    gap: f32,
    mut cell: impl FnMut(&mut Ui, usize),
) {
    if count == 0 {
        return;
    }
    let width = ui.available_width();
    let cols = (((width + gap) / (min_width + gap)).floor() as usize).clamp(1, count);
    let cell_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(1.0);
    let old = ui.spacing().item_spacing;
    for row_start in (0..count).step_by(cols) {
        if row_start > 0 {
            ui.add_space(gap - old.y);
        }
        ui.spacing_mut().item_spacing = Vec2::new(gap, old.y);
        ui.horizontal_top(|ui| {
            for i in row_start..(row_start + cols).min(count) {
                ui.allocate_ui_with_layout(
                    Vec2::new(cell_w, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(cell_w);
                        ui.spacing_mut().item_spacing = old;
                        cell(ui, i);
                    },
                );
            }
        });
    }
    ui.spacing_mut().item_spacing = old;
}

/// Prep status dot: filled accent when set, ring when missing. Has a text label for screen readers.
pub fn status_dot(ui: &mut Ui, on: bool, accent: Color32, label: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
    let c = rect.center();
    if on {
        ui.painter().circle_filled(c, 7.0, accent);
    } else {
        ui.painter()
            .circle_stroke(c, 6.0, Stroke::new(2.0, BORDER_STRONG));
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Image, true, label));
    resp.on_hover_text(label)
}

/// Frame with a dashed border (dropzone).
pub fn dashed_frame<R>(ui: &mut Ui, border: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let inner = Frame::new()
        .fill(SURFACE)
        .inner_margin(Margin::symmetric(24, 40))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 14.0;
                add(ui)
            })
            .inner
        });
    let r = inner.response.rect.shrink(0.5);
    let points = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    ui.painter().extend(Shape::dashed_line(
        &points,
        Stroke::new(1.0, border),
        6.0,
        4.0,
    ));
    inner.inner
}

/// The KØVAR logo: `K`, accent `Ø`, `VAR`, with `TOOLBOX` below.
pub fn logo(ui: &mut Ui, accent: Color32) -> Response {
    let mut job = egui::text::LayoutJob::default();
    let fmt = |color: Color32| egui::TextFormat {
        font_id: theme::heading(22.0),
        color,
        extra_letter_spacing: 1.3,
        ..Default::default()
    };
    job.append("K", 0.0, fmt(theme::TEXT));
    job.append("Ø", 0.0, fmt(accent));
    job.append("VAR", 0.0, fmt(theme::TEXT));
    let resp = ui.label(job);
    ui.add_space(4.0);
    ui.label(
        RichText::new("TOOLBOX")
            .font(theme::body(11.0))
            .extra_letter_spacing(3.3)
            .color(theme::MUTED),
    );
    resp
}

/// Paints a horizontal divider across the current width.
pub fn divider(ui: &mut Ui, color: Color32) {
    let rect = ui.available_rect_before_wrap();
    let y = ui.cursor().top();
    ui.painter()
        .hline(rect.x_range(), y, Stroke::new(1.0, color));
    ui.add_space(1.0);
}

/// A clickable row with `--surface-2` background (quick links on Home).
pub fn quick_link(ui: &mut Ui, text: &str, accent: Color32) -> Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::click());
    let fill = if resp.hovered() {
        theme::BORDER
    } else {
        SURFACE_2
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    ui.painter().text(
        Pos2::new(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        theme::body(15.0),
        theme::TEXT,
    );
    if resp.has_focus() {
        focus_ring(ui, rect, accent);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Link, true, text));
    resp
}

/// Formats a count with thousands separators, for example `1,248`.
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_separator() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1248), "1,248");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
