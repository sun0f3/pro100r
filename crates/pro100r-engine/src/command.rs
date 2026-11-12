use pro100r_core::document::Panel;

/// What kind of edit a `ReplacePanel` command represents.
/// Recorded for logging and for the UI; it does not affect undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Move,
    Resize,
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
#[derive(Clone, Debug)]
pub enum Command {
    /// A panel was added at `index`.
    AddPanel { index: usize, panel: Panel },
    /// The panel at `index` was deleted. `panel` is its state before deletion.
    DeletePanel { index: usize, panel: Panel },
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
}

impl Command {
    /// The command's forward effect on the panel list.
    pub fn apply(&self, panels: &mut Vec<Panel>) {
        match self {
            Command::AddPanel { index, panel } => panels.insert(*index, panel.clone()),
            Command::DeletePanel { index, .. } => {
                panels.remove(*index);
            }
            Command::ReplacePanel { index, after, .. } => {
                panels[*index] = after.clone();
            }
            Command::ReplacePanels { changes, .. } => {
                for change in changes {
                    panels[change.index] = change.after.clone();
                }
            }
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
                changes: changes
                    .iter()
                    .map(|change| PanelChange {
                        index: change.index,
                        before: change.after.clone(),
                        after: change.before.clone(),
                    })
                    .collect(),
                kind: *kind,
            },
        }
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
