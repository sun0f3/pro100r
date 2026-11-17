//! The mode switcher: the block at the ribbon's left edge and its dropdown.
//!
//! The block is the one piece of chrome that stays put while a mode replaces
//! the rest of the window, so it is painted straight onto the ribbon band
//! rather than laid out with the tabs. The dropdown lists every mode with what
//! it is for and which tabs it brings; a mode without a screen yet is listed
//! as planned and cannot be picked.

use egui::{Pos2, Rect, Ui, Vec2};
use pro100r_core::theme::Tokens;

use crate::app::shell::{Chrome, RootView};
use crate::app::Mode;
use crate::ui_kit::{frame, registry, widgets};

/// The mode's id inside the dropdown.
fn option_id(mode: Mode) -> String {
    let name = match mode {
        Mode::Design => "design",
        Mode::List => "list",
        Mode::Cutting => "cutting",
    };
    format!("mode-option-{name}")
}

/// Paints the block and, when it is open, the dropdown.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    let t = Tokens::get();
    let block = Rect::from_min_size(
        chrome.ribbon.min,
        Vec2::new(t.mode_block_w, chrome.ribbon.height()),
    );
    let locked = root.mode_locked();
    let response = widgets::mode_block(
        ui,
        "mode-switcher",
        block,
        root.state.mode.label(),
        "Mode",
        !locked,
    );
    if response.clicked() && !locked {
        root.state.mode_menu_open = !root.state.mode_menu_open;
    }
    if !root.state.mode_menu_open {
        return;
    }

    let current = root.state.mode;
    let mut picked = None;
    let position = Pos2::new(block.left(), block.bottom());
    frame::popup(ui, "mode-menu", position, t.mode_menu_w, |ui| {
        ui.spacing_mut().item_spacing.y = t.space_1;
        widgets::section_label(ui, "Mode");
        for mode in Mode::ALL {
            let is_current = mode == current;
            let available = mode.available();
            let id = option_id(mode);
            let response = widgets::mode_row(
                ui,
                &id,
                mode.label(),
                mode.description(),
                mode.tabs(),
                is_current,
                available,
            );
            if response.clicked() && available && !is_current {
                picked = Some(mode);
            }
        }
        widgets::menu_separator(ui);
        widgets::muted(
            ui,
            "Every mode works on the same project, history and selection; only the ribbon tabs change.",
        );
    });

    if let Some(mode) = picked {
        root.state.mode_menu_open = false;
        root.set_mode(mode);
        return;
    }

    // Escape and a click outside both the block and the card close it, the
    // same rule the menu bar follows.
    let ctx = ui.ctx();
    if ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
        root.state.mode_menu_open = false;
        return;
    }
    if ctx.input(|input| input.pointer.any_click()) {
        let inside = ctx
            .input(|input| input.pointer.interact_pos())
            .is_some_and(|pos| {
                block.contains(pos)
                    || registry::rect_of("mode-menu").is_some_and(|rect| rect.contains(pos))
            });
        if !inside {
            root.state.mode_menu_open = false;
        }
    }
}
