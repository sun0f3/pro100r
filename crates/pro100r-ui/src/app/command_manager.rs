//! The CommandManager: the ribbon of command groups under the menu bar.
//!
//! A CAD workbench keeps its frequently used commands on tabs of grouped
//! buttons. The layout is data ([`commands::RIBBON`]): tabs, groups and the
//! command ids in them. Labels, enabled state, checked state and actions all
//! come from the command table, so this component never invents a button.

use egui::Ui;
use pro100r_core::theme::Tokens;

use crate::app::commands;
use crate::app::shell::{Chrome, RootView};
use crate::ui_kit::{frame, widgets, Surface};

/// Paints the ribbon and dispatches the clicked command.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    let tokens = Tokens::get();
    let mut clicked_tab = None;
    let mut clicked_command = None;

    frame::area(
        ui,
        "command-manager",
        chrome.ribbon,
        Surface::Ribbon,
        |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(tokens.space_1, tokens.space_1);
            ui.horizontal(|ui| {
                for tab in commands::RIBBON {
                    let id = format!("ribbon-tab-{}", tab.label);
                    let active = root.state.toolbar_tab == tab.tab;
                    if widgets::button(ui, &id, tab.label, true, active).clicked() {
                        clicked_tab = Some(tab.tab);
                    }
                }
            });
            let Some(tab) = commands::RIBBON
                .iter()
                .find(|tab| tab.tab == root.state.toolbar_tab)
            else {
                return;
            };
            ui.horizontal(|ui| {
                for (index, group) in tab.groups.iter().enumerate() {
                    if index > 0 {
                        widgets::rule(ui, tokens.ribbon_h - tokens.space_4);
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            for command in group.commands {
                                let id = format!("ribbon-{}", command.id());
                                let enabled = commands::enabled(*command, &root.state);
                                let active = commands::checked(*command, &root.state);
                                let mut response =
                                    widgets::button(ui, &id, command.label(), enabled, active);
                                if let Some(shortcut) = command.shortcut() {
                                    response = response.on_hover_text(shortcut);
                                }
                                if response.clicked() && enabled {
                                    clicked_command = Some(*command);
                                }
                            }
                        });
                        widgets::group_label(ui, group.label);
                    });
                }
            });
        },
    );

    if let Some(tab) = clicked_tab {
        root.set_toolbar_tab(tab);
    }
    if let Some(command) = clicked_command {
        commands::run(command, root);
    }
}
