//! The FeatureManager design tree: the document's structure, docked on the
//! left.
//!
//! A CAD workbench shows the model's hierarchy in a tree next to the graphics
//! area, and selection in the tree and in the scene are the same selection.
//! The tree is a read-only view of the engine: it never mutates the document.
//! Clicking a panel selects it; Ctrl/Cmd-click toggles it into the
//! multi-selection; double-clicking opens the PropertyManager. Double-clicking
//! a group row opens its GroupSettings dialog, where its name can be changed.
//!
//! Groups are foldable: a group row carries a disclosure triangle, its name
//! and an eye, and its members are indented below it while expanded. The
//! collapse state is presentation-only (`AppState::collapsed_groups`).
//!
//! Each row carries an eye in the visibility column: an open eye for a visible
//! panel, the same eye struck through for a panel that is temporarily hidden.
//! Clicking the eye flips the panel's visibility without selecting it; a
//! group's eye flips every member.

use std::collections::BTreeSet;

use egui::Ui;
use pro100r_core::document::{GroupId, Panel, Project};

use crate::app::shell::{Chrome, RootView};
use crate::ui_kit::{frame, widgets, Surface};

/// One row of the design tree, flattened for painting.
enum Row {
    Group {
        id: GroupId,
        name: String,
        collapsed: bool,
        active: bool,
        muted: bool,
    },
    Panel {
        index: usize,
        label: String,
        hidden: bool,
        indented: bool,
    },
}

/// Paints the design tree and applies tree clicks to the selection.
pub fn show(root: &mut RootView, ui: &mut Ui, chrome: &Chrome) {
    if chrome.feature == egui::Rect::ZERO {
        return;
    }
    let project = root.state.engine.project().clone();
    let room = project.room;
    let selected = root.state.selected_indices();
    let selected_group = root.selected_group();
    let hidden_count = root.state.hidden.len();
    let rows = tree_rows(
        &project,
        &root.state.hidden,
        &root.state.collapsed_groups,
        selected_group,
    );

    let mut picked = None;
    let mut opened = None;
    let mut opened_group = None;
    let mut toggled = None;
    let mut toggled_group = None;
    let mut toggled_fold = None;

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
                if hidden_count > 0 {
                    widgets::muted(ui, &format!("Hidden: {hidden_count}"));
                }
                ui.separator();
                if rows.is_empty() {
                    widgets::muted(ui, "No panels yet");
                }
                for row in &rows {
                    match row {
                        Row::Group {
                            id,
                            name,
                            collapsed,
                            active,
                            muted,
                        } => {
                            ui.horizontal(|ui| {
                                let eye_id = format!("feature-eye-group-{}", id.get());
                                if widgets::eye_toggle(ui, &eye_id, *muted).clicked() {
                                    toggled_group = Some(*id);
                                }
                                let toggle_id = format!("feature-group-toggle-{}", id.get());
                                if widgets::disclosure(ui, &toggle_id, !*collapsed).clicked() {
                                    toggled_fold = Some(*id);
                                }
                                let row_id = format!("feature-group-{}", id.get());
                                let response =
                                    widgets::tree_row(ui, &row_id, name, *active, *muted);
                                if response.double_clicked() {
                                    opened_group = Some(*id);
                                } else if response.clicked() {
                                    picked = Some(GroupPick::Group(*id));
                                }
                            });
                        }
                        Row::Panel {
                            index,
                            label,
                            hidden,
                            indented,
                        } => {
                            ui.horizontal(|ui| {
                                let eye_id = format!("feature-eye-{index}");
                                if widgets::eye_toggle(ui, &eye_id, *hidden).clicked() {
                                    toggled = Some(*index);
                                }
                                if *indented {
                                    ui.add_space(18.0);
                                }
                                let id = format!("feature-panel-{index}");
                                let active = selected.contains(index);
                                let response = widgets::tree_row(ui, &id, label, active, *hidden);
                                if response.double_clicked() {
                                    opened = Some(*index);
                                } else if response.clicked() {
                                    picked = Some(GroupPick::Panel(*index));
                                }
                            });
                        }
                    }
                }
            });
        },
    );

    if let Some(index) = toggled {
        // The eye owns its click: no selection or PropertyManager follows.
        root.toggle_panel_hidden(index);
    } else if let Some(id) = toggled_group {
        root.toggle_group_hidden(id);
    } else if let Some(id) = toggled_fold {
        if !root.state.collapsed_groups.remove(&id) {
            root.state.collapsed_groups.insert(id);
        }
    } else if let Some(index) = opened {
        root.select_panel(index, false);
        root.open_settings();
    } else if let Some(id) = opened_group {
        root.open_group_settings(id);
    } else if let Some(picked) = picked {
        let extend = ui.ctx().input(|i| i.modifiers.command);
        match picked {
            GroupPick::Group(id) => {
                let Some(first) = project
                    .group_members(id)
                    .into_iter()
                    .find(|index| !root.state.hidden.contains(index))
                else {
                    return;
                };
                root.select_panel(first, false);
            }
            GroupPick::Panel(index) => {
                root.select_panel(index, extend);
                root.hover = Some(index);
            }
        }
    }
}

/// Which row the user clicked.
enum GroupPick {
    Group(GroupId),
    Panel(usize),
}

/// Flattens the project into tree rows: each group at its first member's
/// position, its members indented below when expanded, and every ungrouped
/// panel on its own. Groups with fewer than two members are not shown as
/// groups; their panel appears standalone.
fn tree_rows(
    project: &Project,
    hidden: &BTreeSet<usize>,
    collapsed: &BTreeSet<GroupId>,
    selected_group: Option<GroupId>,
) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut emitted: BTreeSet<GroupId> = BTreeSet::new();
    for (index, panel) in project.panels.iter().enumerate() {
        if let Some(id) = panel.group {
            if let Some(group) = project.group(id) {
                if emitted.insert(id) {
                    let members = project.group_members(id);
                    if members.len() >= 2 {
                        let all_hidden = members.iter().all(|member| hidden.contains(member));
                        let is_collapsed = collapsed.contains(&id);
                        rows.push(Row::Group {
                            id,
                            name: group.name.clone(),
                            collapsed: is_collapsed,
                            active: selected_group == Some(id),
                            muted: all_hidden,
                        });
                        if !is_collapsed {
                            for member in members {
                                rows.push(panel_row(project, member, hidden, true));
                            }
                        }
                        continue;
                    }
                } else {
                    continue;
                }
            }
        }
        rows.push(panel_row(project, index, hidden, false));
    }
    rows
}

fn panel_row(project: &Project, index: usize, hidden: &BTreeSet<usize>, indented: bool) -> Row {
    let panel: &Panel = &project.panels[index];
    Row::Panel {
        index,
        label: panel
            .name
            .clone()
            .unwrap_or_else(|| panel.generated_name(index)),
        hidden: hidden.contains(&index),
        indented,
    }
}
