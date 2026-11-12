//! The application bar: the menu bar along the window's top edge.
//!
//! The menus are data from the command table ([`crate::app::commands`]); this
//! component only paints them, dispatches the picked command id and closes the
//! dropdown. It owns no list of items of its own.

use egui::{Context, Ui};

use crate::app::commands;
use crate::app::shell::{Chrome, RootView};
use crate::ui_kit::{menu, registry};

/// Paints the menu bar and its open dropdown.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    let menus = commands::menus(&root.state);
    let title = format!("{} — pro100r", root.state.engine.project().name);
    let outcome = menu::bar(ui, chrome.app_bar, &menus, root.state.open_menu, &title);

    if let Some(id) = outcome.clicked {
        if let Some(command) = commands::find(&id) {
            commands::run(command, root);
        }
        root.state.open_menu = None;
        return;
    }
    let was_open = root.state.open_menu.is_some();
    root.state.open_menu = outcome.open;

    // A click anywhere outside the bar and its dropdown closes the menu.
    let ctx: &Context = ui.ctx();
    if was_open && ctx.input(|i| i.pointer.any_click()) {
        let inside = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|pos| {
            registry::rect_of("app-bar").is_some_and(|rect| rect.contains(pos))
                || registry::rect_of("menu-dropdown").is_some_and(|rect| rect.contains(pos))
        });
        if !inside {
            root.state.open_menu = None;
        }
    }
}
