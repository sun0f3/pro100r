//! The project-file dialogs: Save As and Open.
//!
//! The storage layer owns paths and JSON; this module only turns typed names
//! and clicks into [`RootView`] actions.

use egui::Context;
use pro100r_core::io::storage;

use crate::app::shell::RootView;
use crate::ui_kit::{frame, widgets};

/// The Save As dialog: a text field with the new project name and
/// Save/Cancel.
pub fn save_as_dialog(root: &mut RootView, ctx: &Context) {
    if root.state.save_as.is_none() {
        return;
    }
    let mut state = root.state.save_as.take().expect("checked above");
    let mut confirmed = false;
    let mut cancelled = false;

    let (_, dismissed) = frame::dialog(ctx, "save-as", 420.0, |ui| {
        widgets::heading(ui, "Save As");
        widgets::muted(ui, "Новое имя проекта");
        ui.add_space(8.0);
        widgets::text_field(ui, "save-as-field", &mut state.name, true, 360.0);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, "save-as-confirm", "Save", true, false).clicked() {
                    confirmed = true;
                }
                if widgets::button(ui, "save-as-cancel", "Cancel", true, false).clicked() {
                    cancelled = true;
                }
            });
        });
    });

    if confirmed {
        // Keep the typed name so a failure leaves the dialog open with it.
        root.state.save_as = Some(state);
        let _ = root.confirm_save_as();
    } else if cancelled || dismissed {
        root.cancel_save_as();
    } else {
        root.state.save_as = Some(state);
    }
}

/// The Open dialog: every project file in the storage directory, plus Cancel.
pub fn open_dialog(root: &mut RootView, ctx: &Context) {
    if !root.state.open_dialog {
        return;
    }
    let projects = storage::list_projects();
    let mut opened = None;
    let mut cancelled = false;

    let (_, dismissed) = frame::dialog(ctx, "open-project", 460.0, |ui| {
        widgets::heading(ui, "Open Project");
        ui.add_space(8.0);
        if projects.is_empty() {
            widgets::muted(ui, "Сохранённых проектов пока нет");
        }
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| {
                for (index, project) in projects.iter().enumerate() {
                    let label = if project.name.is_empty() {
                        project
                            .path
                            .file_stem()
                            .map(|stem| stem.to_string_lossy().to_string())
                            .unwrap_or_else(|| "Проект".into())
                    } else {
                        project.name.clone()
                    };
                    let id = format!("open-project-{index}");
                    if widgets::button(ui, &id, &label, true, false).clicked() {
                        opened = Some(project.path.clone());
                    }
                }
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, "open-cancel", "Cancel", true, false).clicked() {
                    cancelled = true;
                }
            });
        });
    });

    if let Some(path) = opened {
        let _ = root.open_path(&path);
        root.cancel_open();
    } else if cancelled || dismissed {
        root.cancel_open();
    }
}
