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

/// Checkbox from the design: 18 px square, radius 4, accent fill when checked, label on the right.
pub fn checkbox(ui: &mut Ui, value: &mut bool, label: &str, accent: Color32) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), theme::body(14.0), TEXT_2);
    let size = Vec2::new(18.0 + 10.0 + galley.size().x, 22.0_f32.max(galley.size().y));
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let boxr = Rect::from_min_size(
        Pos2::new(rect.left(), rect.center().y - 9.0),
        Vec2::splat(18.0),
    );
    let p = ui.painter();
    if *value {
        p.rect_filled(boxr, CornerRadius::same(4), accent);
        let a = boxr.left_center() + Vec2::new(4.0, 0.0);
        let b = boxr.center_bottom() + Vec2::new(-1.5, -5.0);
        let c = boxr.right_top() + Vec2::new(-4.0, 5.0);
        p.line(vec![a, b, c], Stroke::new(2.0, ON_ACCENT));
    } else {
        p.rect_stroke(
            boxr,
            CornerRadius::same(4),
            Stroke::new(1.0, BORDER_STRONG),
            StrokeKind::Inside,
        );
    }
    p.galley(
        Pos2::new(boxr.right() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        TEXT_2,
    );
    if resp.has_focus() {
        focus_ring(ui, boxr, accent);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let checked = *value;
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, label));
    resp
}

/// Slider from the design: label and mono value on top, 6 px bar with accent fill below.
/// Drag or click the bar, or use the arrow keys when it has focus.
#[allow(clippy::too_many_arguments)]
pub fn slider(
    ui: &mut Ui,
    value: &mut f64,
    min: f64,
    max: f64,
    step: f64,
    label: &str,
    value_text: &str,
    accent: Color32,
) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        slider_inner(ui, value, (min, max, step), label, value_text, accent)
    })
    .inner
}

fn slider_inner(
    ui: &mut Ui,
    value: &mut f64,
    (min, max, step): (f64, f64, f64),
    label: &str,
    value_text: &str,
    accent: Color32,
) -> Response {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(theme::body(14.0))
                .color(theme::TEXT),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(value_text)
                    .font(theme::mono(14.0))
                    .color(theme::TEXT),
            );
        });
    });
    let width = ui.available_width();
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(width, 18.0), Sense::click_and_drag());
    let bar = Rect::from_center_size(rect.center(), Vec2::new(width, 6.0));
    let old = *value;
    if (resp.dragged() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let f = f64::from(((pos.x - bar.left()) / bar.width()).clamp(0.0, 1.0));
        *value = min + f * (max - min);
    }
    if resp.has_focus() {
        let (left, right) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp),
            )
        });
        if left {
            *value -= step;
        }
        if right {
            *value += step;
        }
    }
    *value = ((*value / step).round() * step).clamp(min, max);
    if (*value - old).abs() > f64::EPSILON {
        resp.mark_changed();
    }
    let f = ((*value - min) / (max - min)).clamp(0.0, 1.0) as f32;
    let p = ui.painter();
    p.rect_filled(bar, CornerRadius::same(3), BORDER);
    if f > 0.0 {
        p.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, bar.height())),
            CornerRadius::same(3),
            accent,
        );
    }
    if resp.has_focus() || resp.hovered() || resp.dragged() {
        p.circle_filled(
            Pos2::new(bar.left() + bar.width() * f, bar.center().y),
            7.0,
            accent,
        );
    }
    if resp.has_focus() {
        focus_ring(ui, bar, accent);
    }
    let text = format!("{label}: {value_text}");
    resp.widget_info(|| WidgetInfo::slider(true, *value, &text));
    resp
}

/// Chip: `--surface-2` background, mono text. Highlighted: accent fill.
pub fn chip(ui: &mut Ui, text: &str, highlighted: bool, accent: Color32) -> Response {
    let (fill, color) = if highlighted {
        (accent, ON_ACCENT)
    } else {
        (SURFACE_2, theme::TEXT)
    };
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(theme::mono(15.0)).color(color))
        })
        .response
}

/// Clickable chip (for choices such as energy 1–5 or a bridge length).
pub fn choice_chip(ui: &mut Ui, text: &str, selected: bool, accent: Color32) -> Response {
    let (fill, color) = if selected {
        (accent, ON_ACCENT)
    } else {
        (SURFACE_2, TEXT_2)
    };
    let resp = ui.add(
        egui::Button::new(RichText::new(text).font(theme::mono(14.0)).color(color))
            .fill(fill)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(6))
            .min_size(Vec2::new(36.0, 32.0)),
    );
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, selected, text));
    resp
}

/// Text field with a label above (13 px, `--text-3`), as in the design.
pub fn field(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(RichText::new(label).font(theme::body(13.0)).color(TEXT_3));
        let resp = add(ui);
        let label = label.to_string();
        resp.widget_info(move || WidgetInfo::labeled(Role::TextInput, true, &label));
        resp
    })
    .inner
}

/// Warning row: `--surface-2`, 4 px warning bar on the left, mono label, message.
pub fn warning_row(ui: &mut Ui, label: &str, message: &str) {
    Frame::new()
        .fill(SURFACE_2)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin {
            left: 18,
            right: 14,
            top: 12,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let r = ui.max_rect();
            ui.painter().rect_filled(
                Rect::from_min_size(
                    Pos2::new(r.left() - 18.0, r.top() - 12.0),
                    Vec2::new(4.0, r.height() + 24.0),
                ),
                CornerRadius {
                    nw: 8,
                    sw: 8,
                    ne: 0,
                    se: 0,
                },
                WARNING,
            );
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.label(RichText::new(label).font(theme::mono(14.0)).color(WARNING));
                ui.add(
                    egui::Label::new(RichText::new(message).font(theme::body(14.0)).color(TEXT_2))
                        .wrap(),
                );
            });
        });
}

/// Column width: fixed pixels or a share of the remaining space.
#[derive(Clone, Copy, Debug)]
pub enum Col {
    Px(f32),
    Fr(f32),
}

/// Resolves column widths for `total` width with `gap` between columns.
pub fn col_widths(total: f32, cols: &[Col], gap: f32) -> Vec<f32> {
    let fixed: f32 = cols
        .iter()
        .map(|c| if let Col::Px(w) = c { *w } else { 0.0 })
        .sum();
    let frs: f32 = cols
        .iter()
        .map(|c| if let Col::Fr(f) = c { *f } else { 0.0 })
        .sum();
    let rest = (total - fixed - gap * (cols.len().saturating_sub(1)) as f32).max(0.0);
    cols.iter()
        .map(|c| match c {
            Col::Px(w) => *w,
            Col::Fr(f) if frs > 0.0 => rest * f / frs,
            Col::Fr(_) => 0.0,
        })
        .collect()
}

/// Lays out one table row; `cell` draws column `i`. Returns the row's rectangle.
pub fn table_row(ui: &mut Ui, widths: &[f32], gap: f32, cell: impl FnMut(&mut Ui, usize)) -> Rect {
    table_row_h(ui, widths, gap, 0.0, cell)
}

/// Like [`table_row`], with a minimum height so short cells center next to taller ones.
pub fn table_row_h(
    ui: &mut Ui,
    widths: &[f32],
    gap: f32,
    min_height: f32,
    mut cell: impl FnMut(&mut Ui, usize),
) -> Rect {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (i, w) in widths.iter().enumerate() {
            ui.allocate_ui_with_layout(
                Vec2::new(*w, min_height),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(*w);
                    ui.set_min_height(min_height);
                    cell(ui, i);
                },
            );
        }
    })
    .response
    .rect
}

/// Card header: section label on the left, mono text on the right; the text moves below the
/// label when there is not enough room.
pub fn card_header(ui: &mut Ui, label: &str, right: &str) {
    let full = ui.available_width();
    let upper = label.to_uppercase();
    let label_w = ui
        .painter()
        .layout_no_wrap(upper.clone(), theme::body(12.0), LABEL)
        .size()
        .x
        + 3.0 * upper.chars().count() as f32;
    let right_w = ui
        .painter()
        .layout_no_wrap(right.to_string(), theme::mono(13.0), TEXT_3)
        .size()
        .x;
    let right_text = || RichText::new(right).font(theme::mono(13.0)).color(TEXT_3);
    if right.is_empty() {
        section_label(ui, label);
    } else if label_w + right_w + 24.0 > full {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            section_label(ui, label);
            ui.label(right_text());
        });
    } else {
        ui.horizontal(|ui| {
            section_label(ui, label);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(right_text());
            });
        });
    }
}

/// A centered empty state: big title and a muted sentence.
pub fn empty_state(ui: &mut Ui, title: &str, text: &str) {
    ui.add_space(20.0);
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.label(
            RichText::new(title)
                .font(theme::heading(22.0))
                .color(theme::TEXT),
        );
        ui.add(egui::Label::new(muted(text)).wrap());
    });
    ui.add_space(20.0);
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

/// Card with a 4 px bar on the left (summary and verdict cards).
pub fn bar_card<R>(ui: &mut Ui, bar: Color32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let inner = Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin {
            left: 27,
            right: 24,
            top: 24,
            bottom: 24,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 16.0;
            add(ui)
        });
    let r = inner.response.rect;
    ui.painter().rect_filled(
        Rect::from_min_size(r.min, Vec2::new(4.0, r.height())),
        CornerRadius {
            nw: 10,
            sw: 10,
            ne: 0,
            se: 0,
        },
        bar,
    );
    inner.inner
}

/// Metric tile: label, big number, unit below (Loudness Check).
pub fn metric_tile(
    ui: &mut Ui,
    label: &str,
    value: &str,
    unit: &str,
    tone: Tone,
    accent: Color32,
) -> Response {
    let color = tone.color(accent, theme::TEXT);
    let border = if tone == Tone::Warning {
        WARNING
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
            ui.label(RichText::new(value).font(theme::heading(30.0)).color(color));
            ui.label(
                RichText::new(unit)
                    .font(theme::body(13.0))
                    .color(theme::MUTED),
            );
        });
    let text = format!("{label}: {value} {unit}");
    let resp = inner.response;
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    resp
}

/// Key chip: mono on `--surface-2`; a clash gets a warning border and text.
pub fn key_chip(ui: &mut Ui, text: &str, warning: bool) -> Response {
    let color = if warning { WARNING } else { TEXT_2 };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), theme::mono(14.0), color);
    let size = galley.size() + Vec2::new(24.0, 16.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), SURFACE_2);
    if warning {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(6),
            Stroke::new(1.0, WARNING),
            StrokeKind::Inside,
        );
    }
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    let label = if warning {
        format!("{text}, key clash")
    } else {
        text.to_string()
    };
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));
    resp
}

/// Code/preview block: `--bg`, 1 px border, radius 8, mono 14 px, line height 1.8.
pub fn code_block(ui: &mut Ui, lines: &[String]) {
    Frame::new()
        .fill(theme::BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::horizontal()
                .id_salt(ui.scope_id().with("code"))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for line in lines {
                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(
                                ui.painter()
                                    .layout_no_wrap(line.clone(), theme::mono(14.0), TEXT_2)
                                    .size()
                                    .x,
                                25.0,
                            ),
                            Sense::hover(),
                        );
                        ui.painter().text(
                            rect.left_center(),
                            Align2::LEFT_CENTER,
                            line,
                            theme::mono(14.0),
                            TEXT_2,
                        );
                    }
                });
        });
}

/// Stat tile with a text value (36 px): "5 days", "4 h 20 min". `highlight` colors the value.
pub fn value_tile(
    ui: &mut Ui,
    label: &str,
    value: &str,
    highlight: bool,
    accent: Color32,
) -> Response {
    let color = if highlight { accent } else { theme::TEXT };
    let inner = Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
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
            ui.label(RichText::new(value).font(theme::heading(36.0)).color(color));
        });
    let text = format!("{label}: {value}");
    let resp = inner.response;
    resp.widget_info(|| WidgetInfo::labeled(Role::Label, true, &text));
    resp
}

/// Self rating 1–5 as five 8 px segments (as in the Practice Log mock-up), with "3 / 5" above.
/// Click a segment, or use the arrow keys when it has focus.
pub fn rating_bar(ui: &mut Ui, label: &str, value: &mut u8, accent: Color32) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(label)
                    .font(theme::body(14.0))
                    .color(theme::TEXT),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{value} / 5"))
                        .font(theme::mono(14.0))
                        .color(theme::TEXT),
                );
            });
        });
        let width = ui.available_width();
        let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
        let seg = (width - 4.0 * 8.0) / 5.0;
        if let Some(pos) = resp.interact_pointer_pos()
            && resp.clicked()
        {
            let i = ((pos.x - rect.left()) / (seg + 8.0))
                .floor()
                .clamp(0.0, 4.0) as u8;
            *value = i + 1;
            resp.mark_changed();
        }
        if resp.has_focus() {
            let (left, right) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown),
                    i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp),
                )
            });
            if left && *value > 1 {
                *value -= 1;
                resp.mark_changed();
            }
            if right && *value < 5 {
                *value += 1;
                resp.mark_changed();
            }
            focus_ring(ui, rect, accent);
        }
        for i in 0..5u8 {
            let x = rect.left() + f32::from(i) * (seg + 8.0);
            let r = Rect::from_min_size(Pos2::new(x, rect.center().y - 4.0), Vec2::new(seg, 8.0));
            let color = if i < *value { accent } else { BORDER };
            ui.painter().rect_filled(r, CornerRadius::same(4), color);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let v = *value;
        let text = format!("{label}: {v} of 5");
        resp.widget_info(|| WidgetInfo::slider(true, f64::from(v), &text));
        resp
    })
    .inner
}

/// Button with a dashed accent border ("Add an item").
pub fn dashed_button(ui: &mut Ui, accent: Color32, text: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), theme::medium(14.0), accent);
    let size = galley.size() + Vec2::new(32.0, 20.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let r = rect.shrink(0.5);
    ui.painter().extend(Shape::dashed_line(
        &[
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
            r.left_top(),
        ],
        Stroke::new(1.0, accent),
        5.0,
        3.0,
    ));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, accent);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.has_focus() {
        focus_ring(ui, rect, accent);
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    resp
}

/// Checklist item: 20 px box, 15 px label that wraps to the available width.
pub fn check_item(ui: &mut Ui, value: &mut bool, label: &str, accent: Color32) -> Response {
    let width = ui.available_width();
    let text_w = (width - 32.0).max(40.0);
    let galley = ui
        .painter()
        .layout(label.to_string(), theme::body(15.0), TEXT_2, text_w);
    let height = galley.size().y.max(22.0);
    let (rect, mut resp) =
        ui.allocate_exact_size(Vec2::new(32.0 + galley.size().x, height), Sense::click());
    if resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    let boxr = Rect::from_min_size(
        Pos2::new(rect.left(), rect.top() + (height.min(22.0) - 20.0) / 2.0),
        Vec2::splat(20.0),
    );
    let p = ui.painter();
    if *value {
        p.rect_filled(boxr, CornerRadius::same(5), accent);
        let a = boxr.left_center() + Vec2::new(4.5, 0.0);
        let b = boxr.center_bottom() + Vec2::new(-1.5, -5.5);
        let c = boxr.right_top() + Vec2::new(-4.5, 5.5);
        p.line(vec![a, b, c], Stroke::new(2.0, ON_ACCENT));
    } else {
        p.rect_stroke(
            boxr,
            CornerRadius::same(5),
            Stroke::new(1.0, BORDER_STRONG),
            StrokeKind::Inside,
        );
    }
    p.galley(Pos2::new(rect.left() + 32.0, rect.top()), galley, TEXT_2);
    if resp.has_focus() {
        focus_ring(ui, boxr, accent);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let checked = *value;
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, label));
    resp
}

/// Result row of the calculators: `--surface-2`, label left, value right (big values 26 px mono).
pub fn result_row(ui: &mut Ui, label: &str, value: &str, big: Option<Color32>) -> Response {
    Frame::new()
        .fill(SURFACE_2)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            let h = if big.is_some() { 32.0 } else { 18.0 };
            let size = Vec2::new(ui.available_width(), h);
            ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_size(size);
                ui.label(RichText::new(label).font(theme::body(14.0)).color(TEXT_2));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let text = match big {
                        Some(color) => RichText::new(value).font(theme::mono(26.0)).color(color),
                        None => RichText::new(value).font(theme::mono(14.0)).color(TEXT_2),
                    };
                    ui.label(text)
                })
                .inner
            })
            .inner
        })
        .inner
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

    #[test]
    fn column_widths() {
        let w = col_widths(
            500.0,
            &[Col::Px(24.0), Col::Fr(2.0), Col::Px(56.0), Col::Fr(1.0)],
            10.0,
        );
        assert_eq!(w[0], 24.0);
        assert_eq!(w[2], 56.0);
        assert!((w[1] - 260.0).abs() < 1e-3);
        assert!((w[3] - 130.0).abs() < 1e-3);
        let w = col_widths(10.0, &[Col::Px(24.0), Col::Fr(1.0)], 10.0);
        assert_eq!(w[1], 0.0);
    }
}
