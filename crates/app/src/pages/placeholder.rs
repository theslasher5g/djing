//! Empty state for screens that later phases will build.

use eframe::egui::{RichText, Ui};

use crate::app::Page;
use crate::{theme, widgets};

pub fn show(ui: &mut Ui, page: Page) {
    widgets::dashed_frame(ui, theme::BORDER_STRONG, |ui| {
        ui.label(
            RichText::new("Coming in a later phase")
                .font(theme::heading(24.0))
                .color(theme::TEXT),
        );
        ui.label(widgets::muted(format!(
            "{} is planned for phase {} of the build plan.",
            page.label(),
            page.phase()
        )));
    });
}
