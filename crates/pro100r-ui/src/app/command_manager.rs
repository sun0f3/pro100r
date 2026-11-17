//! The CommandManager: the ribbon of command groups under the menu bar.
//!
//! A CAD workbench keeps its frequently used commands on tabs of grouped
//! buttons. The layout is data ([`commands::ribbon`]): tabs, groups and the
//! command ids in them. Labels, enabled state, checked state and actions all
//! come from the command table, so this component never invents a button.
//!
//! The band belongs to the mode block on the left: the block is painted over
//! the band's left edge and the tabs start to its right, which keeps the block
//! in the same place when a mode has no tabs at all.

use egui::Ui;
use pro100r_core::theme::Tokens;

use crate::app::commands;
use crate::app::shell::{Chrome, RootView};
use crate::ui_kit::{frame, rgb, widgets, Surface};

/// Paints the ribbon and dispatches the clicked command.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    let tokens = Tokens::get();
    let mut clicked_tab = None;
    let mut clicked_command = None;

    // The band: one surface under the block and the tabs.
    frame::area(
        ui,
        "command-manager",
        chrome.ribbon,
        Surface::Ribbon,
        |_ui| {},
    );

    let tabs = commands::ribbon(root.state.mode);
    frame::area(
        ui,
        "ribbon-tabs",
        chrome.ribbon_content,
        Surface::Ribbon,
        |ui| {
            if tabs.is_empty() {
                return;
            }
            ui.spacing_mut().item_spacing = egui::vec2(tokens.space_1, tokens.space_1);
            ui.add_space(tokens.space_2);
            let tabs_top = ui.cursor().top();
            ui.horizontal(|ui| {
                for tab in tabs {
                    let id = format!("ribbon-tab-{}", tab.label);
                    let active = root.state.toolbar_tab == tab.tab;
                    if widgets::tab(ui, &id, tab.label, active).clicked() {
                        clicked_tab = Some(tab.tab);
                    }
                }
            });
            ui.painter().hline(
                ui.max_rect().x_range(),
                tabs_top + tokens.ribbon_tab_h,
                egui::Stroke::new(1.0_f32, rgb(tokens.border)),
            );
            ui.add_space(tokens.space_2);
            let Some(tab) = tabs.iter().find(|tab| tab.tab == root.state.toolbar_tab) else {
                return;
            };
            ui.horizontal(|ui| {
                ui.add_space(tokens.space_2);
                for (index, group) in tab.groups.iter().enumerate() {
                    if index > 0 {
                        widgets::rule(ui, 44.0);
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            for command in group.commands {
                                let id = format!("ribbon-{}", command.id());
                                let enabled = commands::enabled(*command, &root.state);
                                let active = commands::checked(*command, &root.state);
                                let mut response =
                                    widgets::tool_button(ui, &id, command.label(), enabled, active);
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

    // The block goes last so it sits over the band's left edge, and the
    // dropdown it may open is painted in the foreground.
    crate::app::mode_switcher::show(root, ui, chrome);

    if let Some(tab) = clicked_tab {
        root.set_toolbar_tab(tab);
    }
    if let Some(command) = clicked_command {
        commands::run(command, root);
    }
    ui.painter().hline(
        chrome.ribbon.x_range(),
        chrome.ribbon.bottom() - 0.5,
        egui::Stroke::new(1.0_f32, rgb(tokens.border)),
    );
}
