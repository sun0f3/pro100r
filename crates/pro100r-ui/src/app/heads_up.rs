//! The heads-up view toolbar floating over the scene.
//!
//! A CAD workbench keeps view orientation (front/top/isometric) and Fit on a
//! small card over the graphics area instead of on the modelling ribbon: the
//! user reaches for it mid-gesture, not while editing a feature. The card is a
//! [`Surface::Floating`] docker, so the scene is never clipped around it.

use egui::Ui;

use crate::app::commands::{self, CommandId};
use crate::app::shell::{Chrome, RootView};
use crate::ui_kit::{frame, widgets, Surface};

/// The view commands the card offers, in order.
const VIEW_COMMANDS: &[CommandId] = &[
    CommandId::ViewPerspective,
    CommandId::ViewFront,
    CommandId::ViewRear,
    CommandId::ViewTop,
    CommandId::ViewBottom,
    CommandId::ViewFit,
];

/// Paints the heads-up card and dispatches the clicked view command.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    let mut clicked = None;
    frame::area(ui, "heads-up", chrome.heads_up, Surface::Floating, |ui| {
        ui.horizontal_centered(|ui| {
            for command in VIEW_COMMANDS {
                let id = format!("hud-{}", command.id());
                let active = commands::checked(*command, &root.state);
                let response = widgets::button(ui, &id, command.label(), true, active);
                if response.clicked() {
                    clicked = Some(*command);
                }
            }
        });
    });
    if let Some(command) = clicked {
        commands::run(command, root);
    }
}
