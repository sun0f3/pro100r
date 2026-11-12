//! The FeatureManager design tree: the document's structure, docked on the
//! left.
//!
//! A CAD workbench shows the model's hierarchy in a tree next to the graphics
//! area, and selection in the tree and in the scene are the same selection.
//! The tree is a read-only view of the engine: it never mutates the document.
//! Clicking a panel selects it; Ctrl/Cmd-click toggles it into the
//! multi-selection; double-clicking opens the PropertyManager.

use egui::Ui;

use crate::app::shell::{Chrome, RootView};
use crate::ui_kit::{frame, widgets, Surface};

/// Paints the design tree and applies tree clicks to the selection.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    if chrome.feature == egui::Rect::ZERO {
        return;
    }
    let project = root.state.engine.project().clone();
    let room = project.room;
    let rows: Vec<(usize, String)> = root
        .state
        .engine
        .panels()
        .iter()
        .enumerate()
        .map(|(index, panel)| {
            let name = panel
                .name
                .clone()
                .unwrap_or_else(|| format!("Panel {}", index + 1));
            (index, name)
        })
        .collect();
    let selected = root.state.selected_indices();
    let mut picked = None;
    let mut opened = None;

    frame::area(
        ui,
        "feature-manager",
        chrome.feature,
        Surface::Panel,
        |ui| {
            ui.vertical(|ui| {
                widgets::body(ui, &project.name);
                widgets::muted(
                    ui,
                    &format!(
                        "Room {:.0} × {:.0} × {:.0} mm",
                        room.width, room.depth, room.height
                    ),
                );
                ui.separator();
                if rows.is_empty() {
                    widgets::muted(ui, "No panels yet");
                }
                for (index, label) in &rows {
                    let id = format!("feature-panel-{index}");
                    let active = selected.contains(index);
                    let response = widgets::button(ui, &id, label, true, active);
                    if response.double_clicked() {
                        opened = Some(*index);
                    } else if response.clicked() {
                        picked = Some(*index);
                    }
                }
            });
        },
    );

    if let Some(index) = opened {
        root.state.select_only(index);
        root.open_settings();
    } else if let Some(index) = picked {
        if ui.ctx().input(|i| i.modifiers.command) {
            root.state.toggle_selection(index);
        } else {
            root.state.select_only(index);
        }
        root.hover = Some(index);
    }
}
