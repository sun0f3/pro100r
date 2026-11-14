//! The status bar along the window's bottom edge: view, collision mode,
//! conflict count, the selection's coordinates and the last status message.

use egui::Ui;
use pro100r_core::document::{CollisionMode, Panel, View};
use pro100r_core::scene::contact::contact_patches;
use pro100r_core::scene::ContactMode;

use crate::app::shell::{Chrome, RootView};
use crate::app::AppState;
use crate::ui_kit::{frame, warning, widgets, Surface};

/// The status bar's label for a view.
pub fn view_label(view: View) -> &'static str {
    match view {
        View::Perspective => "Perspective",
        View::Front => "Front",
        View::Rear => "Rear",
        View::Top => "Top",
        View::Bottom => "Bottom",
    }
}

/// The status bar's label for a collision mode.
pub fn mode_label(mode: CollisionMode) -> &'static str {
    match mode {
        CollisionMode::Basic => "Basic",
        CollisionMode::Advanced => "Advanced",
    }
}

/// The status bar's label for a contact mode.
pub fn contact_mode_label(mode: ContactMode) -> &'static str {
    match mode {
        ContactMode::Selected => "Selected",
        ContactMode::All => "All",
        ContactMode::Off => "Off",
    }
}

/// A millimetre value for the status bar: whole millimetres when the value is
/// whole, one decimal otherwise.
fn mm(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// The selected panel's name and centre coordinates, in room millimetres.
pub fn panel_status_text(panel: &Panel) -> String {
    let mut text = String::new();
    if let Some(name) = &panel.name {
        text.push_str(name);
        text.push_str(" | ");
    }
    text.push_str(&format!(
        "X {} Y {} Z {}",
        mm(panel.position.x),
        mm(panel.position.y),
        mm(panel.position.z),
    ));
    text
}

/// The text the status bar shows.
pub fn status_text(state: &AppState) -> String {
    let selection = state.selected_indices();
    let contacts = contact_patches(state.engine.project())
        .iter()
        .filter(|patch| state.contact_mode.shows(patch, &selection))
        .count();
    let mut text = format!(
        "{} | {} | Conflicts: {} | Contacts: {} ({})",
        view_label(state.engine.view()),
        mode_label(state.engine.collision_mode()),
        state.conflicts.conflicting.len(),
        contacts,
        contact_mode_label(state.contact_mode),
    );
    let indices = state.selected_indices();
    if indices.len() > 1 {
        text.push_str(&format!(" | Selected: {}", indices.len()));
    }
    if !state.hidden.is_empty() {
        text.push_str(&format!(" | Hidden: {}", state.hidden.len()));
    }
    let primary = state.selected.or_else(|| indices.last().copied());
    if let Some(panel) = primary.and_then(|index| state.engine.panel(index)) {
        text.push_str(" | ");
        text.push_str(&panel_status_text(panel));
    }
    text
}

/// Paints the status bar.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    frame::area(ui, "status-bar", chrome.status, Surface::Chrome, |ui| {
        ui.horizontal_centered(|ui| {
            widgets::muted(ui, &status_text(&root.state));
            if let Some(message) = &root.state.status_message {
                ui.add_space(16.0);
                ui.label(egui::RichText::new(message).color(warning()));
            }
        });
    });
}
