//! One module per screen.

pub mod home;
pub mod library;
pub mod placeholder;
pub mod prep;

use eframe::egui::Ui;

use crate::app::{Action, Page, Shared};
use crate::widgets;

/// Shown on data pages before the first import.
pub fn no_collection(ui: &mut Ui, shared: &Shared<'_>, actions: &mut Vec<Action>) {
    widgets::card(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(16.0);
            ui.label(
                eframe::egui::RichText::new("No collection imported yet")
                    .font(crate::theme::heading(24.0)),
            );
            ui.label(widgets::muted(
                "Export your collection from rekordbox (File > Export Collection in xml format) and import it on Home.",
            ));
            ui.add_space(4.0);
            if widgets::primary_button(ui, shared.accent, "Go to Home").clicked() {
                actions.push(Action::Go(Page::Home));
            }
            ui.add_space(16.0);
        });
    });
}
