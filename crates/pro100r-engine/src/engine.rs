use crate::command::{Command, EditKind, History, PanelChange};
use pro100r_core::document::{CollisionMode, Panel, Project, View};

/// The engine: owns the live document — the project, the current view, and
/// the collision mode — and every edit goes through it as a `Command`.
/// View and collision-mode changes are session state, never in the history.
pub struct Engine {
    project: Project,
    view: View,
    collision_mode: CollisionMode,
    history: History,
}

impl Engine {
    /// A fresh engine: Perspective view, Basic collision mode, empty history.
    pub fn new(project: Project) -> Self {
        Self {
            project,
            view: View::Perspective,
            collision_mode: CollisionMode::Basic,
            history: History::default(),
        }
    }

    pub fn project(&self) -> &Project {
        &self.project
    }

    /// Renames the project. Session metadata, not an undoable panel edit, so
    /// it stays out of the history.
    pub fn set_project_name(&mut self, name: impl Into<String>) {
        self.project.name = name.into();
    }

    pub fn panels(&self) -> &[Panel] {
        &self.project.panels
    }

    /// Read-only access to one panel. There is deliberately no `panel_mut`:
    /// mutating a panel in place would bypass the undo history. Clone the
    /// panel, mutate the clone, and pass it to `replace_panel`.
    pub fn panel(&self, index: usize) -> Option<&Panel> {
        self.project.panels.get(index)
    }

    pub fn view(&self) -> View {
        self.view
    }

    /// Sets the view. NOT recorded in history.
    pub fn set_view(&mut self, view: View) {
        self.view = view;
    }

    pub fn collision_mode(&self) -> CollisionMode {
        self.collision_mode
    }

    /// Sets the collision mode. NOT recorded in history.
    pub fn set_collision_mode(&mut self, mode: CollisionMode) {
        self.collision_mode = mode;
    }

    /// Applies the command and records it in history.
    pub fn apply(&mut self, command: Command) {
        command.apply(&mut self.project.panels);
        self.history.push(command);
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo() {
            Some(cmd) => {
                cmd.invert().apply(&mut self.project.panels);
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo() {
            Some(cmd) => {
                cmd.apply(&mut self.project.panels);
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Inserts the panel at the end and records `AddPanel`. Returns its index.
    pub fn add_panel(&mut self, panel: Panel) -> usize {
        let index = self.project.panels.len();
        self.apply(Command::AddPanel { index, panel });
        index
    }

    /// Removes the panel at `index`, capturing it first so the command can be
    /// inverted. Returns false when the index is out of range.
    pub fn delete_panel(&mut self, index: usize) -> bool {
        let Some(panel) = self.project.panels.get(index).cloned() else {
            return false;
        };
        self.project.panels.remove(index);
        self.history.push(Command::DeletePanel { index, panel });
        true
    }

    /// Replaces several panels in one user action, so undo restores all of
    /// them at once. Returns false when any index is out of range or nothing
    /// changed.
    pub fn replace_panels(&mut self, changes: Vec<(usize, Panel)>, kind: EditKind) -> bool {
        let mut prepared = Vec::with_capacity(changes.len());
        for (index, after) in changes {
            let Some(before) = self.project.panels.get(index).cloned() else {
                return false;
            };
            if before != after {
                prepared.push(PanelChange {
                    index,
                    before,
                    after,
                });
            }
        }
        if prepared.is_empty() {
            return false;
        }
        self.apply(Command::ReplacePanels {
            changes: prepared,
            kind,
        });
        true
    }

    /// Replaces the panel at `index` with `panel`, capturing the previous
    /// state for undo. Returns false when the index is out of range.
    pub fn replace_panel(&mut self, index: usize, panel: Panel, kind: EditKind) -> bool {
        let Some(before) = self.project.panels.get(index).cloned() else {
            return false;
        };
        self.apply(Command::ReplacePanel {
            index,
            before,
            after: panel,
            kind,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pro100r_core::document::{Material, Orientation, Room};
    use pro100r_core::geometry::Vec3;

    fn engine() -> Engine {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        Engine::new(Project::new("Test", room))
    }

    #[test]
    fn adding_a_panel_increases_the_panel_count() {
        let mut e = engine();
        let index = e.add_panel(Panel::new(
            Vec3::new(100.0, 100.0, 100.0),
            Orientation::LengthAlongX,
        ));
        assert_eq!(e.panels().len(), 1);
        assert_eq!(index, 0);
    }

    #[test]
    fn undo_removes_the_added_panel() {
        let mut e = engine();
        e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
        assert!(e.undo());
        assert_eq!(e.panels().len(), 0);
    }

    #[test]
    fn redo_restores_the_undone_panel() {
        let mut e = engine();
        e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
        e.undo();
        assert!(e.redo());
        assert_eq!(e.panels().len(), 1);
    }

    #[test]
    fn undo_restores_the_complete_panel_state() {
        let mut e = engine();
        let index = e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
        let before = e.panel(index).unwrap().clone();
        let mut edited = before.clone();
        edited.position = Vec3::new(100.0, 200.0, 300.0);
        edited.length = 1234.0;
        edited.width = 567.0;
        edited.thickness = 25.0;
        edited.orientation = Orientation::LengthAlongZ;
        edited.material = Material::Mdf;
        edited.color = [1, 2, 3];
        edited.name = Some("Shelf".into());
        edited.locks.length = true;
        edited.locks.width = false;
        edited.locks.thickness = false;
        e.replace_panel(index, edited, EditKind::Properties);

        assert!(e.undo());
        let p = e.panel(index).unwrap();
        assert_eq!(p.position, before.position, "undo restores the position");
        assert_eq!(p.length, 600.0);
        assert_eq!(p.width, 400.0);
        assert_eq!(p.thickness, 16.0);
        assert_eq!(
            p.orientation, before.orientation,
            "undo restores the orientation"
        );
        assert_eq!(p.material, Material::Chipboard);
        assert_eq!(p.color, before.color);
        assert_eq!(p.name, None);
        assert_eq!(p.locks, before.locks, "undo restores every lock");
    }

    #[test]
    fn undo_restores_a_move_to_the_exact_previous_position() {
        let mut e = engine();
        let index = e.add_panel(Panel::new(
            Vec3::new(100.0, 100.0, 100.0),
            Orientation::LengthAlongX,
        ));
        let before = e.panel(index).unwrap().position;
        let mut moved = e.panel(index).unwrap().clone();
        moved.position = Vec3::new(500.0, 100.0, 100.0);
        e.replace_panel(index, moved, EditKind::Move);
        assert_eq!(
            e.panel(index).unwrap().position,
            Vec3::new(500.0, 100.0, 100.0)
        );
        assert!(e.undo());
        assert_eq!(e.panel(index).unwrap().position, before);
    }

    #[test]
    fn undo_restores_a_resize_to_the_exact_previous_dimensions() {
        let mut e = engine();
        let index = e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
        let before = e.panel(index).unwrap().clone();
        let mut resized = before.clone();
        resized.length = 1234.0;
        e.replace_panel(index, resized, EditKind::Resize);
        assert!(e.undo());
        let p = e.panel(index).unwrap();
        assert_eq!(p.length, before.length);
        assert_eq!(p.width, before.width);
        assert_eq!(p.thickness, before.thickness);
    }

    #[test]
    fn undo_restores_a_deleted_panel() {
        let mut e = engine();
        let index = e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
        assert!(e.delete_panel(index));
        assert_eq!(e.panels().len(), 0);
        assert!(e.undo());
        assert_eq!(e.panels().len(), 1);
        assert_eq!(e.panel(0).unwrap().length, 600.0);
    }

    #[test]
    fn view_changes_are_not_recorded_in_history() {
        let mut e = engine();
        assert!(!e.can_undo());
        e.set_view(View::Top);
        assert_eq!(e.view(), View::Top);
        assert!(
            !e.can_undo(),
            "view changes must not enter the undo history"
        );
    }

    #[test]
    fn collision_mode_changes_are_not_recorded_in_history() {
        let mut e = engine();
        assert!(!e.can_undo());
        e.set_collision_mode(CollisionMode::Advanced);
        assert_eq!(e.collision_mode(), CollisionMode::Advanced);
        assert!(
            !e.can_undo(),
            "collision mode changes must not enter the undo history"
        );
    }

    #[test]
    fn undo_returns_false_when_there_is_nothing_to_undo() {
        let mut e = engine();
        assert!(!e.undo());
    }
}
