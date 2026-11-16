//! The viewport's context menus.
//!
//! A right-click on a panel opens that panel's menu, where it can be hidden
//! temporarily. A right-click on empty viewport space opens the viewport menu,
//! where every hidden panel can be shown again. The menu is a foreground card,
//! so no docker ever covers it, and it publishes its rectangle so the viewport
//! can ignore clicks that belong to it.

use egui::{PointerButton, Rect, Ui};

use crate::app::shell::RootView;
use crate::app::ContextTarget;
use crate::ui_kit::{frame, registry, widgets};

/// The card's width, in logical pixels.
const WIDTH: f32 = 232.0;

/// A row the user picked.
enum Action {
    Hide(Vec<usize>),
    ShowAll,
    Group,
    Ungroup,
    Extend,
}

/// Paints the open context menu, if any, and applies the picked row.
pub fn show(root: &mut RootView, ui: &mut Ui) {
    let Some(menu) = root.state.context_menu.clone() else {
        root.context_rect = Rect::ZERO;
        return;
    };
    let screen = ui.ctx().screen_rect();
    // Keep the card inside the window. The height estimate only decides where
    // the card is clamped; it does not affect the layout.
    let max_x = (screen.right() - WIDTH - 4.0).max(screen.left() + 4.0);
    let pos = egui::pos2(
        menu.pos.x.clamp(screen.left() + 4.0, max_x),
        menu.pos.y.clamp(
            screen.top() + 4.0,
            (screen.bottom() - 120.0).max(screen.top() + 4.0),
        ),
    );

    let hidden_count = root.state.hidden.len();
    let mut action = None;
    frame::popup(ui, "context-menu", pos, WIDTH, |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        match &menu.target {
            ContextTarget::Panels(indices) => {
                // One header for the whole group: a single panel by name, or
                // how many panels the command will act on.
                let header = if indices.len() == 1 {
                    panel_name(root, indices[0])
                } else {
                    format!("{} panels selected", indices.len())
                };
                widgets::muted(ui, &header);
                widgets::menu_separator(ui);
                if indices.len() >= 2
                    && widgets::menu_row(ui, "context-group", "Group Panels", "⌘G", true, false)
                        .clicked()
                {
                    action = Some(Action::Group);
                }
                let any_grouped = indices.iter().any(|index| {
                    root.state
                        .engine
                        .panel(*index)
                        .is_some_and(|panel| panel.group.is_some())
                });
                if any_grouped
                    && widgets::menu_row(
                        ui,
                        "context-ungroup",
                        "Ungroup Panels",
                        "⇧⌘G",
                        true,
                        false,
                    )
                    .clicked()
                {
                    action = Some(Action::Ungroup);
                }
                widgets::menu_separator(ui);
                if widgets::menu_row(
                    ui,
                    "context-extend-panel",
                    "Extend to Neighbours",
                    "R",
                    true,
                    false,
                )
                .clicked()
                {
                    action = Some(Action::Extend);
                }
                let label = if indices.len() == 1 {
                    "Hide Temporarily".to_string()
                } else {
                    format!("Hide {} Panels Temporarily", indices.len())
                };
                if widgets::menu_row(ui, "context-hide-panel", &label, "", true, false).clicked() {
                    action = Some(Action::Hide(indices.clone()));
                }
                if hidden_count > 0
                    && widgets::menu_row(
                        ui,
                        "context-show-all",
                        "Show All Hidden Panels",
                        "",
                        true,
                        false,
                    )
                    .clicked()
                {
                    action = Some(Action::ShowAll);
                }
            }
            ContextTarget::Empty => {
                widgets::muted(ui, "Viewport");
                widgets::menu_separator(ui);
                let can_show = hidden_count > 0;
                let clicked = widgets::menu_row(
                    ui,
                    "context-show-all",
                    "Show All Hidden Panels",
                    "",
                    can_show,
                    false,
                )
                .clicked();
                if can_show && clicked {
                    action = Some(Action::ShowAll);
                }
            }
        }
    });
    root.context_rect = registry::rect_of("context-menu").unwrap_or(Rect::ZERO);

    if let Some(action) = action {
        match action {
            Action::Hide(indices) => root.hide_panels(&indices),
            Action::ShowAll => root.show_all_hidden(),
            Action::Group => {
                root.group_selected();
            }
            Action::Ungroup => {
                root.ungroup_selected();
            }
            Action::Extend => root.extend_selected(),
        }
        root.close_context_menu();
        return;
    }

    // A primary click outside the card dismisses the menu. Clicks inside it
    // belong to its rows and were handled above.
    let pressed = ui
        .ctx()
        .input(|input| input.pointer.button_pressed(PointerButton::Primary));
    let pointer = ui.ctx().input(|input| input.pointer.interact_pos());
    if pressed && pointer.is_some_and(|pos| !root.context_rect.contains(pos)) {
        root.close_context_menu();
    }
}

/// The panel's display name for the menu header.
fn panel_name(root: &RootView, index: usize) -> String {
    root.state
        .engine
        .panel(index)
        .map(|panel| {
            panel
                .name
                .clone()
                .unwrap_or_else(|| panel.generated_name(index))
        })
        .unwrap_or_else(|| format!("Panel {}", index + 1))
}
