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
//!
//! The header carries the Project Browser title, and the filter field narrows
//! the tree to panels and groups whose names contain the typed text. The
//! footer summarises the document: panel count, face area and conflicts.

use std::collections::BTreeSet;

use egui::{CornerRadius, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use pro100r_core::document::{GroupId, Panel, Project, Room};
use pro100r_core::theme::Tokens;

use crate::app::shell::{Chrome, RootView};
use crate::ui_kit::{frame, rgb, widgets, Surface};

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
    if chrome.feature == Rect::ZERO {
        return;
    }
    let tokens = Tokens::get();
    let project = root.state.engine.project().clone();
    let room = project.room;
    let selected = root.state.selected_indices();
    let selected_group = root.selected_group();
    let filter = root.state.feature_filter.trim().to_lowercase();
    let rows = tree_rows(
        &project,
        &root.state.hidden,
        &root.state.collapsed_groups,
        selected_group,
        &filter,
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
                widgets::panel_header(ui, "feature-header", "Project Browser");
                ui.add_space(tokens.space_1);
                widgets::text_field_hint(
                    ui,
                    "feature-filter",
                    &mut root.state.feature_filter,
                    true,
                    ui.available_width(),
                    "Filter panels…",
                );
                ui.add_space(tokens.space_1);
                room_row(ui, &room);
                ui.add_space(tokens.space_1);
                widgets::hairline(ui);

                // Keep the footer visible: the scroll area takes whatever is
                // left after the chrome and the footer row.
                let tree_height =
                    (ui.available_height() - tokens.control_h - tokens.space_2).max(0.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(tree_height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if rows.is_empty() {
                            widgets::muted(
                                ui,
                                if filter.is_empty() {
                                    "No panels yet"
                                } else {
                                    "No matches"
                                },
                            );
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
                                        let toggle_id =
                                            format!("feature-group-toggle-{}", id.get());
                                        if widgets::disclosure(ui, &toggle_id, !*collapsed)
                                            .clicked()
                                        {
                                            toggled_fold = Some(*id);
                                        }
                                        let row_id = format!("feature-group-{}", id.get());
                                        let response = widgets::tree_row(
                                            ui,
                                            &row_id,
                                            name,
                                            *active,
                                            *muted,
                                            widgets::TreeGlyph::Group,
                                        );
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
                                            indent_guide(ui, &tokens);
                                        }
                                        let id = format!("feature-panel-{index}");
                                        let active = selected.contains(index);
                                        let response = widgets::tree_row(
                                            ui,
                                            &id,
                                            label,
                                            active,
                                            *hidden,
                                            widgets::TreeGlyph::Panel,
                                        );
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

                widgets::hairline(ui);
                footer(
                    ui,
                    &project,
                    root.state.conflicts.conflicting.len(),
                    root.state.hidden.len(),
                );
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

/// The project's room row: the hierarchy's root, not a clickable entity.
fn room_row(ui: &mut Ui, room: &Room) {
    let t = Tokens::get();
    ui.horizontal(|ui| {
        // Align with the tree's eye column.
        ui.add_space(t.control_h - t.space_1);
        let (glyph, _) = ui.allocate_exact_size(Vec2::new(14.0, t.control_h), Sense::hover());
        ui.painter().rect_stroke(
            Rect::from_center_size(glyph.center(), Vec2::splat(9.0)),
            CornerRadius::same(2),
            Stroke::new(1.4_f32, rgb(t.warning)),
            StrokeKind::Inside,
        );
        ui.label(
            RichText::new("Room Space")
                .size(t.font_label)
                .color(rgb(t.ink)),
        );
        let dims = format!("{:.0}×{:.0}×{:.0} mm", room.width, room.depth, room.height);
        let font = egui::FontId::proportional(t.font_small);
        let width = ui
            .painter()
            .layout_no_wrap(dims.clone(), font, rgb(t.ink_muted))
            .size()
            .x;
        let gap = (ui.available_width() - width - t.space_1).max(t.space_2);
        ui.add_space(gap);
        ui.label(
            RichText::new(dims)
                .size(t.font_small)
                .color(rgb(t.ink_muted)),
        );
    });
}

/// The vertical guide that connects a group's members.
fn indent_guide(ui: &mut Ui, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, t.control_h), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0_f32, rgb(t.border)),
    );
}

/// The summary under the tree: panels, area and conflicts.
fn footer(ui: &mut Ui, project: &Project, conflicts: usize, hidden: usize) {
    let t = Tokens::get();
    ui.horizontal(|ui| {
        ui.add_space(t.space_1);
        footer_pair(ui, "Panels", &project.panels.len().to_string(), rgb(t.ink));
        widgets::muted(ui, "·");
        footer_pair(
            ui,
            "Area",
            &format!("{:.2} m²", panel_area(project)),
            rgb(t.ink),
        );
        widgets::muted(ui, "·");
        let colour = if conflicts == 0 {
            rgb(t.success)
        } else {
            rgb(t.danger)
        };
        ui.label(
            RichText::new(format!("{conflicts} conflicts"))
                .font(egui::FontId::monospace(t.font_small))
                .color(colour),
        );
        if hidden > 0 {
            widgets::muted(ui, "·");
            ui.label(
                RichText::new(format!("{hidden} hidden"))
                    .size(t.font_small)
                    .color(rgb(t.warning)),
            );
        }
    });
}

fn footer_pair(ui: &mut Ui, label: &str, value: &str, colour: egui::Color32) {
    let t = Tokens::get();
    ui.label(
        RichText::new(label)
            .size(t.font_small)
            .color(rgb(t.ink_muted)),
    );
    ui.label(
        RichText::new(value)
            .font(egui::FontId::monospace(t.font_small))
            .color(colour),
    );
}

fn panel_area(project: &Project) -> f64 {
    project
        .panels
        .iter()
        .map(|panel| panel.length * panel.width)
        .sum::<f64>()
        / 1_000_000.0
}

/// Flattens the project into tree rows: each group at its first member's
/// position, its members indented below when expanded, and every ungrouped
/// panel on its own. Groups with fewer than two members are not shown as
/// groups; their panel appears standalone.
///
/// `filter` is already lowercased. A group stays visible when its name matches
/// (then every member is shown) or when at least one member matches (then only
/// matching members are shown).
fn tree_rows(
    project: &Project,
    hidden: &BTreeSet<usize>,
    collapsed: &BTreeSet<GroupId>,
    selected_group: Option<GroupId>,
    filter: &str,
) -> Vec<Row> {
    let matches = |label: &str| filter.is_empty() || label.to_lowercase().contains(filter);
    let mut rows = Vec::new();
    let mut emitted: BTreeSet<GroupId> = BTreeSet::new();
    for (index, panel) in project.panels.iter().enumerate() {
        if let Some(id) = panel.group {
            if let Some(group) = project.group(id) {
                if emitted.insert(id) {
                    let members = project.group_members(id);
                    if members.len() >= 2 {
                        let group_matches = matches(&group.name);
                        let visible: Vec<usize> = if group_matches {
                            members.clone()
                        } else {
                            members
                                .iter()
                                .copied()
                                .filter(|member| matches(&panel_label(project, *member)))
                                .collect()
                        };
                        if group_matches || !visible.is_empty() {
                            let is_collapsed = collapsed.contains(&id);
                            rows.push(Row::Group {
                                id,
                                name: group.name.clone(),
                                collapsed: is_collapsed,
                                active: selected_group == Some(id),
                                muted: members.iter().all(|member| hidden.contains(member)),
                            });
                            if !is_collapsed {
                                for member in visible {
                                    rows.push(panel_row(project, member, hidden, true));
                                }
                            }
                        }
                        continue;
                    }
                } else {
                    continue;
                }
            }
        }
        let label = panel_label(project, index);
        if matches(&label) {
            rows.push(panel_row(project, index, hidden, false));
        }
    }
    rows
}

fn panel_row(project: &Project, index: usize, hidden: &BTreeSet<usize>, indented: bool) -> Row {
    Row::Panel {
        index,
        label: panel_label(project, index),
        hidden: hidden.contains(&index),
        indented,
    }
}

fn panel_label(project: &Project, index: usize) -> String {
    let panel: &Panel = &project.panels[index];
    panel
        .name
        .clone()
        .unwrap_or_else(|| panel.generated_name(index))
}
