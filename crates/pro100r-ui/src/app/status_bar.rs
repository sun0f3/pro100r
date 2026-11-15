//! The status bar along the window's bottom edge: view, collision mode,
//! conflict count, the selection's coordinates and the last status message.

use egui::{Color32, Sense, Stroke, Ui, Vec2};
use pro100r_core::document::{CollisionMode, Panel, View};
use pro100r_core::scene::camera::Camera;
use pro100r_core::scene::contact::contact_patches;
use pro100r_core::scene::{ContactMode, GRID_STEP_MM};
use pro100r_core::theme::Tokens;

use crate::app::shell::{Chrome, RootView};
use crate::app::AppState;
use crate::ui_kit::{accent, frame, rgb, Surface};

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
    let tokens = Tokens::get();
    frame::area(ui, "status-bar", chrome.status, Surface::Chrome, |ui| {
        ui.horizontal_centered(|ui| {
            ui.add_space(tokens.space_2);
            ui.spacing_mut().item_spacing.x = tokens.space_1;
            let state = &root.state;
            let selection = state.selected_indices();
            let contacts = contact_patches(state.engine.project())
                .iter()
                .filter(|patch| state.contact_mode.shows(patch, &selection))
                .count();
            let conflicts = state.conflicts.conflicting.len();

            let mut parts: Vec<(String, Color32)> = vec![
                (view_label(state.engine.view()).to_string(), rgb(tokens.ink)),
                (
                    mode_label(state.engine.collision_mode()).to_string(),
                    rgb(tokens.ink_muted),
                ),
                (
                    format!("Conflicts: {conflicts}"),
                    if conflicts == 0 {
                        rgb(tokens.success)
                    } else {
                        rgb(tokens.danger)
                    },
                ),
                (
                    format!(
                        "Contacts: {contacts} ({})",
                        contact_mode_label(state.contact_mode)
                    ),
                    rgb(tokens.ink_muted),
                ),
            ];
            if selection.len() > 1 {
                parts.push((
                    format!("Selected: {}", selection.len()),
                    rgb(tokens.ink_dim),
                ));
            }
            if !state.hidden.is_empty() {
                parts.push((
                    format!("Hidden: {}", state.hidden.len()),
                    rgb(tokens.warning),
                ));
            }
            let primary = state.selected.or_else(|| selection.last().copied());
            if let Some(panel) = primary.and_then(|index| state.engine.panel(index)) {
                parts.push((panel_status_text(panel), rgb(tokens.ink)));
            }

            for (index, (text, colour)) in parts.iter().enumerate() {
                if index > 0 {
                    separator(ui, &tokens);
                } else {
                    dot(ui, accent());
                }
                ui.label(
                    egui::RichText::new(text)
                        .size(tokens.font_small)
                        .color(*colour),
                );
            }
            if let Some(message) = &state.status_message {
                separator(ui, &tokens);
                ui.label(
                    egui::RichText::new(message)
                        .size(tokens.font_small)
                        .color(rgb(tokens.warning)),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(tokens.space_2);
                let room = &state.engine.project().room;
                let fit = Camera::for_view_in(
                    state.engine.view(),
                    room,
                    chrome.viewport_size(),
                    chrome.insets(),
                )
                .distance;
                let zoom = (fit / state.camera.distance * 100.0).clamp(1.0, 999.0);
                metric(ui, &tokens, &format!("Zoom {zoom:.0}%"));
                separator(ui, &tokens);
                metric(ui, &tokens, "Units mm");
                separator(ui, &tokens);
                metric(ui, &tokens, &format!("Grid {GRID_STEP_MM:.0} mm"));
            });
        });
    });
    ui.painter().hline(
        chrome.status.x_range(),
        chrome.status.top() + 0.5,
        egui::Stroke::new(1.0_f32, rgb(tokens.border)),
    );
}

/// A compact mono metric on the status bar's right side.
fn metric(ui: &mut Ui, tokens: &Tokens, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .monospace()
            .size(tokens.font_micro)
            .color(rgb(tokens.ink_muted)),
    );
}

/// A 1 px separator with 8 px breathing room on each side.
fn separator(ui: &mut Ui, tokens: &Tokens) {
    ui.add_space(tokens.space_2);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 12.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0_f32, rgb(tokens.border)),
    );
    ui.add_space(tokens.space_2);
}

/// The accent dot before the view label.
fn dot(ui: &mut Ui, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 2.5, colour);
    ui.add_space(2.0);
}
