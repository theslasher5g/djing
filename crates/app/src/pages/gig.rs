//! Gig Checklists: template chips, progress, grouped checklist, add your own items.

use std::collections::HashSet;

use dj_core::gigs::{self, Checklist};
use eframe::egui::{self, RichText, Ui, Vec2};

use crate::app::{Action, Shared};
use crate::theme::{self, TEXT};
use crate::widgets;

/// UI state of the Gig Checklists.
pub struct GigView {
    /// Key of the chosen template.
    pub template: &'static str,
    /// The "Add an item" form is open.
    pub adding: bool,
    pub new_text: String,
    pub new_group: String,
    pub error: Option<String>,
}

impl Default for GigView {
    fn default() -> Self {
        Self {
            template: gigs::TEMPLATES[0].key,
            adding: false,
            new_text: String::new(),
            new_group: String::new(),
            error: None,
        }
    }
}

impl GigView {
    pub fn close_form(&mut self) {
        self.adding = false;
        self.new_text.clear();
        self.error = None;
    }
}

pub fn show(ui: &mut Ui, shared: &Shared<'_>, view: &mut GigView, actions: &mut Vec<Action>) {
    let accent = shared.accent;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
        for t in &gigs::TEMPLATES {
            if widgets::filter_chip(ui, t.name, view.template == t.key, accent).clicked() {
                view.template = t.key;
                view.close_form();
                view.new_group.clear();
            }
        }
    });

    let Some(template) = gigs::template(view.template) else {
        return;
    };
    let empty = HashSet::new();
    let done = shared.user.gig_checks.get(template.key).unwrap_or(&empty);
    let list = gigs::checklist(template, done, &shared.user.gig_items);

    progress_card(ui, &list, accent);

    widgets::grid(ui, list.groups.len(), 300.0, 24.0, |ui, i| {
        let group = &list.groups[i];
        widgets::card(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 14.0;
            widgets::section_label(ui, &group.name);
            for item in &group.items {
                ui.horizontal(|ui| {
                    let mut checked = item.done;
                    let reserve = if item.custom_id.is_some() { 70.0 } else { 0.0 };
                    let w = ui.available_width() - reserve;
                    let resp = ui
                        .allocate_ui(Vec2::new(w, 22.0), |ui| {
                            widgets::check_item(ui, &mut checked, &item.text, accent)
                        })
                        .inner;
                    if resp.changed() {
                        actions.push(Action::CheckGig {
                            template: list.template.to_string(),
                            item: item.key.clone(),
                            done: checked,
                        });
                    }
                    if let Some(id) = item.custom_id {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::link_button(ui, "Remove")
                                .on_hover_text("Remove your own item")
                                .clicked()
                            {
                                actions.push(Action::DeleteGigItem(id));
                            }
                        });
                    }
                });
            }
        });
    });

    if view.adding {
        add_form(ui, shared, view, &list, actions);
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            if widgets::dashed_button(ui, accent, "Add an item").clicked() {
                view.adding = true;
                if view.new_group.is_empty() {
                    view.new_group = list
                        .groups
                        .first()
                        .map(|g| g.name.clone())
                        .unwrap_or_default();
                }
            }
            if list.done() > 0
                && widgets::tertiary_button(ui, "Untick all for the next gig").clicked()
            {
                actions.push(Action::ResetGig(list.template.to_string()));
            }
        });
    }
}

fn progress_card(ui: &mut Ui, list: &Checklist, accent: egui::Color32) {
    widgets::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.horizontal(|ui| {
            widgets::section_label(ui, "Progress");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(list.progress_text())
                        .font(theme::mono(14.0))
                        .color(TEXT),
                );
            });
        });
        let f = if list.total() == 0 {
            0.0
        } else {
            list.done() as f32 / list.total() as f32
        };
        widgets::progress_bar(
            ui,
            f,
            8.0,
            accent,
            &format!("{}: {}", list.name, list.progress_text()),
        );
        if list.total() > 0 && list.done() == list.total() {
            ui.label(widgets::muted("Everything is done. Have a great gig."));
        }
    });
}

fn add_form(
    ui: &mut Ui,
    shared: &Shared<'_>,
    view: &mut GigView,
    list: &Checklist,
    actions: &mut Vec<Action>,
) {
    widgets::card(ui, |ui| {
        widgets::section_label(ui, &format!("Add an item to {}", list.name));
        let mut submit = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
            let resp = widgets::field(ui, "Item", |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut view.new_text)
                        .id_salt("gig-new-item")
                        .hint_text("For example: earplugs")
                        .desired_width(320.0)
                        .margin(Vec2::new(12.0, 10.0)),
                )
            });
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(
                    RichText::new("Group")
                        .font(theme::body(13.0))
                        .color(theme::TEXT_3),
                );
                egui::ComboBox::from_id_salt("gig-group")
                    .selected_text(view.new_group.clone())
                    .width(200.0)
                    .show_ui(ui, |ui| {
                        for g in &list.groups {
                            ui.selectable_value(&mut view.new_group, g.name.clone(), &g.name);
                        }
                    });
            });
            ui.vertical(|ui| {
                ui.add_space(19.0);
                ui.horizontal(|ui| {
                    if widgets::primary_button(ui, shared.accent, "Add").clicked() {
                        submit = true;
                    }
                    if widgets::tertiary_button(ui, "Cancel").clicked() {
                        view.close_form();
                    }
                });
            });
        });
        if let Some(e) = &view.error {
            widgets::warning_row(ui, "Input", e);
        }
        if submit {
            if view.new_text.trim().is_empty() {
                view.error = Some("Write what the item is about first.".into());
            } else {
                actions.push(Action::AddGigItem {
                    template: list.template.to_string(),
                    group: view.new_group.clone(),
                    text: view.new_text.clone(),
                });
            }
        }
    });
}
