//! The GroupSettings dialog: renaming a group.
//!
//! A group's name is part of the document, so a rename is an undoable engine
//! command, like a panel property edit. The dialog holds a working copy; the
//! document is untouched until the user confirms, and an empty name is
//! rejected instead of closing the dialog.

use egui::{Context, Ui};
use pro100r_core::document::{Group, GroupId};
use pro100r_core::theme::Tokens;

use crate::app::shell::RootView;
use crate::ui_kit::{frame, widgets};

/// The GroupSettings dialog's editable copy. The group in the document is
/// untouched until the user confirms.
pub struct GroupSettingsState {
    /// The group being renamed.
    pub id: GroupId,
    /// The typed text of the name field.
    pub name: String,
    /// Whether the name field still needs the keyboard focus. Set once, when
    /// the dialog opens, so the name is selected and can be typed over.
    focus_name: bool,
}

impl GroupSettingsState {
    /// A working copy of the group's current state.
    pub fn from_group(group: &Group) -> Self {
        Self {
            id: group.id,
            name: group.name.clone(),
            focus_name: true,
        }
    }

    /// The edited name, or `None` when it is empty. This is the single
    /// validation point: confirm applies the result and does nothing when it
    /// is `None`.
    pub fn apply(&self) -> Option<String> {
        let name = self.name.trim();
        (!name.is_empty()).then(|| name.to_string())
    }
}

/// Paints the GroupSettings card and applies its decision.
pub fn show(root: &mut RootView, ctx: &Context) {
    if root.state.group_settings.is_none() {
        return;
    }
    let tokens = Tokens::get();
    let mut settings = root.state.group_settings.take().expect("checked above");
    let mut decision = None;

    let (_, dismissed) = frame::dialog(ctx, "group-settings", 360.0, |ui| {
        widgets::heading(ui, "Group Settings");
        ui.add_space(tokens.space_2);
        name_row(ui, &mut settings);
        ui.add_space(tokens.space_2);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::button(ui, "group-settings-ok", "OK", true, false).clicked() {
                    decision = Some(true);
                }
                if widgets::button(ui, "group-settings-cancel", "Cancel", true, false).clicked() {
                    decision = Some(false);
                }
            });
        });
    });

    if dismissed && decision.is_none() {
        decision = Some(false);
    }
    match decision {
        Some(true) => {
            root.state.group_settings = Some(settings);
            root.confirm_group_settings();
        }
        Some(false) => root.cancel_group_settings(),
        None => root.state.group_settings = Some(settings),
    }
}

/// The group's name row.
fn name_row(ui: &mut Ui, settings: &mut GroupSettingsState) {
    ui.horizontal(|ui| {
        ui.add_sized([96.0, 22.0], egui::Label::new("Name"));
        let response = widgets::text_field(ui, "group-name", &mut settings.name, true, 240.0);
        if settings.focus_name {
            response.request_focus();
            let end = egui::text::CCursor::new(settings.name.chars().count());
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), response.id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        end,
                    )));
                state.store(ui.ctx(), response.id);
            }
            settings.focus_name = false;
        }
    });
}
