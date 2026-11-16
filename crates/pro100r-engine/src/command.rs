use pro100r_core::document::{Group, Panel, Project};

/// What kind of edit a `ReplacePanel` command represents.
/// Recorded for logging and for the UI; it does not affect undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Move,
    Resize,
    /// A panel stretched out to its neighbours or the room walls (the R key).
    Extend,
    Properties,
}

/// One panel's complete before/after state inside a batched command.
#[derive(Clone, Debug)]
pub struct PanelChange {
    pub index: usize,
    pub before: Panel,
    pub after: Panel,
}

/// A user-visible edit. Every command can be applied and inverted.
/// Commands never depend on the UI.
///
/// Move, resize, and property changes all use `ReplacePanel`, distinguished
/// by `EditKind`. This keeps undo in one place and guarantees
/// complete-state restoration.
///
/// Grouping only changes the group references on panels plus the project's
/// group list, so `GroupPanels` carries both the panel snapshots and the
/// entities it adds/removes. Its inverse is itself with the two group lists
/// swapped: undo puts the removed groups back and removes the new one.
#[derive(Clone, Debug)]
pub enum Command {
    /// A panel was added at `index`.
    AddPanel { index: usize, panel: Panel },
    /// The panel at `index` was deleted. `panel` is its state before deletion.
    DeletePanel { index: usize, panel: Panel },
    /// Several panels were deleted in one action. `panels` is ascending by
    /// index and holds the states before deletion.
    DeletePanels { panels: Vec<(usize, Panel)> },
    /// The inverse of `DeletePanels`: restore several panels at their old
    /// indices.
    AddPanels { panels: Vec<(usize, Panel)> },
    /// The panel at `index` changed. `before` and `after` are complete
    /// panel snapshots, so undo restores position, dimensions,
    /// orientation, locks, material, color, and name in one step.
    ReplacePanel {
        index: usize,
        before: Panel,
        after: Panel,
        kind: EditKind,
    },
    /// Several panels changed in one user action (e.g. align), so undo
    /// restores all of them in one step.
    ReplacePanels {
        changes: Vec<PanelChange>,
        kind: EditKind,
    },
    /// Grouping or ungrouping: panel snapshots plus the group entities the
    /// action adds and removes.
    GroupPanels {
        changes: Vec<PanelChange>,
        added_groups: Vec<Group>,
        removed_groups: Vec<Group>,
    },
    /// A group was renamed. `before` and `after` are complete group
    /// snapshots, so undo restores the previous name in one step.
    RenameGroup { before: Group, after: Group },
}

impl Command {
    /// The command's forward effect on the project.
    pub fn apply(&self, project: &mut Project) {
        match self {
            Command::AddPanel { index, panel } => project.panels.insert(*index, panel.clone()),
            Command::DeletePanel { index, .. } => {
                project.panels.remove(*index);
            }
            Command::DeletePanels { panels } => {
                for (index, _) in panels.iter().rev() {
                    project.panels.remove(*index);
                }
            }
            Command::AddPanels { panels } => {
                for (index, panel) in panels {
                    project.panels.insert(*index, panel.clone());
                }
            }
            Command::ReplacePanel { index, after, .. } => {
                project.panels[*index] = after.clone();
            }
            Command::ReplacePanels { changes, .. } => {
                apply_changes(&mut project.panels, changes);
            }
            Command::GroupPanels {
                changes,
                added_groups,
                removed_groups,
            } => {
                apply_changes(&mut project.panels, changes);
                remove_groups(project, removed_groups);
                add_groups(project, added_groups);
            }
            Command::RenameGroup { after, .. } => replace_group(project, after),
        }
    }

    /// The command that undoes this one.
    pub fn invert(&self) -> Command {
        match self {
            Command::AddPanel { index, panel } => Command::DeletePanel {
                index: *index,
                panel: panel.clone(),
            },
            Command::DeletePanel { index, panel } => Command::AddPanel {
                index: *index,
                panel: panel.clone(),
            },
            Command::DeletePanels { panels } => Command::AddPanels {
                panels: panels.clone(),
            },
            Command::AddPanels { panels } => Command::DeletePanels {
                panels: panels.clone(),
            },
            Command::ReplacePanel {
                index,
                before,
                after,
                kind,
            } => Command::ReplacePanel {
                index: *index,
                before: after.clone(),
                after: before.clone(),
                kind: *kind,
            },
            Command::ReplacePanels { changes, kind } => Command::ReplacePanels {
                changes: inverted_changes(changes),
                kind: *kind,
            },
            Command::GroupPanels {
                changes,
                added_groups,
                removed_groups,
            } => Command::GroupPanels {
                changes: inverted_changes(changes),
                added_groups: removed_groups.clone(),
                removed_groups: added_groups.clone(),
            },
            Command::RenameGroup { before, after } => Command::RenameGroup {
                before: after.clone(),
                after: before.clone(),
            },
        }
    }
}

fn apply_changes(panels: &mut [Panel], changes: &[PanelChange]) {
    for change in changes {
        panels[change.index] = change.after.clone();
    }
}

fn inverted_changes(changes: &[PanelChange]) -> Vec<PanelChange> {
    changes
        .iter()
        .map(|change| PanelChange {
            index: change.index,
            before: change.after.clone(),
            after: change.before.clone(),
        })
        .collect()
}

fn remove_groups(project: &mut Project, groups: &[Group]) {
    project
        .groups
        .retain(|group| !groups.iter().any(|removed| removed.id == group.id));
}

fn add_groups(project: &mut Project, groups: &[Group]) {
    for group in groups {
        if !project
            .groups
            .iter()
            .any(|existing| existing.id == group.id)
        {
            project.groups.push(group.clone());
        }
    }
}

fn replace_group(project: &mut Project, group: &Group) {
    if let Some(existing) = project
        .groups
        .iter_mut()
        .find(|existing| existing.id == group.id)
    {
        *existing = group.clone();
    }
}

/// The undo/redo stacks. Session-local, never persisted.
#[derive(Default)]
pub struct History {
    undo: Vec<Command>,
    redo: Vec<Command>,
}

impl History {
    /// Record a new command. It invalidates the redo stack.
    pub fn push(&mut self, command: Command) {
        self.undo.push(command);
        self.redo.clear();
    }

    /// Pop the newest command and make it available for redo.
    pub fn undo(&mut self) -> Option<Command> {
        let command = self.undo.pop()?;
        self.redo.push(command.clone());
        Some(command)
    }

    /// Pop the newest undone command and make it available for undo again.
    pub fn redo(&mut self) -> Option<Command> {
        let command = self.redo.pop()?;
        self.undo.push(command.clone());
        Some(command)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}
