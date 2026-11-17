use std::collections::BTreeSet;

use crate::command::{Command, EditKind, History, PanelChange};
use pro100r_core::document::{CollisionMode, Group, GroupId, Panel, Project, View};
use pro100r_core::geometry::Aabb;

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

    /// The project's groups, in document order.
    pub fn groups(&self) -> &[Group] {
        &self.project.groups
    }

    /// The group with this id, if the project has it.
    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.project.group(id)
    }

    /// The group of the panel at `index`, if it is grouped.
    pub fn group_of(&self, index: usize) -> Option<GroupId> {
        self.project.panels.get(index).and_then(|panel| panel.group)
    }

    /// The panel indices that belong to `id`, in document order.
    pub fn group_members(&self, id: GroupId) -> Vec<usize> {
        self.project.group_members(id)
    }

    /// The box describing the group: the union of its members' boxes.
    pub fn group_aabb(&self, id: GroupId) -> Option<Aabb> {
        self.project.group_aabb(id)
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
    /// Sets the stock format the project is cut from. A setting, like the
    /// view and the collision mode: it stays out of the history.
    pub fn set_sheet_format(&mut self, format: pro100r_core::cutting::SheetFormat) {
        self.project.sheet = format;
    }

    pub fn set_collision_mode(&mut self, mode: CollisionMode) {
        self.collision_mode = mode;
    }

    /// Applies the command and records it in history.
    pub fn apply(&mut self, command: Command) {
        command.apply(&mut self.project);
        self.history.push(command);
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo() {
            Some(cmd) => {
                cmd.invert().apply(&mut self.project);
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo() {
            Some(cmd) => {
                cmd.apply(&mut self.project);
                true
            }
            None => false,
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    /// Applies panels without recording an edit: the live state a pointer
    /// gesture shows on every frame. The gesture records its net effect as one
    /// command when it ends (`commit_gesture`), so a drag is one undo step, not
    /// one per frame.
    pub fn preview_panels(&mut self, changes: Vec<(usize, Panel)>) {
        for (index, panel) in changes {
            if let Some(slot) = self.project.panels.get_mut(index) {
                *slot = panel;
            }
        }
    }

    /// Records a gesture's net effect as one undoable command: every panel
    /// whose state differs from its gesture-start snapshot. The document
    /// already holds the final state (the gesture previewed it), so this only
    /// adds the history step. Returns whether anything changed.
    pub fn commit_gesture(&mut self, anchors: &[(usize, Panel)], kind: EditKind) -> bool {
        let mut changes = Vec::new();
        for (index, before) in anchors {
            let Some(after) = self.project.panels.get(*index).cloned() else {
                continue;
            };
            if *before != after {
                changes.push(PanelChange {
                    index: *index,
                    before: before.clone(),
                    after,
                });
            }
        }
        if changes.is_empty() {
            return false;
        }
        self.apply(Command::ReplacePanels { changes, kind });
        true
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

    /// Appends a standalone copy of every panel in `panels` as one undoable
    /// command, and returns the new indices. A copy keeps the whole Panel —
    /// position, dimensions, orientation, material, decor, colour, locks and
    /// name — but not its group: a clone joins no group, so it never silently
    /// grows the group box or its rigid move set.
    pub fn duplicate_panels(&mut self, panels: Vec<Panel>) -> Vec<usize> {
        if panels.is_empty() {
            return Vec::new();
        }
        let first = self.project.panels.len();
        let added: Vec<(usize, Panel)> = panels
            .into_iter()
            .enumerate()
            .map(|(offset, mut panel)| {
                panel.group = None;
                (first + offset, panel)
            })
            .collect();
        let indices: Vec<usize> = added.iter().map(|(index, _)| *index).collect();
        self.apply(Command::AddPanels { panels: added });
        indices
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

    /// Removes several panels as one undoable action. `indices` may repeat or
    /// be out of range; only valid, unique indices are used. Returns false when
    /// none are valid.
    pub fn delete_panels(&mut self, indices: &[usize]) -> bool {
        let mut selected: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|index| *index < self.project.panels.len())
            .collect();
        selected.sort_unstable();
        selected.dedup();
        if selected.is_empty() {
            return false;
        }
        let panels = selected
            .into_iter()
            .map(|index| (index, self.project.panels[index].clone()))
            .collect();
        self.apply(Command::DeletePanels { panels });
        true
    }

    /// Puts the selected panels into a new group named `name`.
    ///
    /// A panel can belong to one group at a time, so selection members that
    /// were already grouped move to the new group; groups left with no
    /// members are removed in the same command, so undo restores everything.
    /// Selecting exactly the members of an existing group is a no-op and
    /// returns that group's id. Returns `None` when fewer than two valid
    /// panels are selected.
    pub fn group_panels(&mut self, indices: &[usize], name: impl Into<String>) -> Option<GroupId> {
        let mut selected: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|index| *index < self.project.panels.len())
            .collect();
        selected.sort_unstable();
        selected.dedup();
        if selected.len() < 2 {
            return None;
        }

        if let Some(existing) = self.project.panels[selected[0]].group {
            if self.project.group_members(existing) == selected {
                return Some(existing);
            }
        }

        let id = GroupId::new(
            self.project
                .groups
                .iter()
                .map(|group| group.id.get())
                .max()
                .unwrap_or(0)
                + 1,
        );
        let group = Group::new(id, name);

        let mut changes = Vec::new();
        let mut old_groups = BTreeSet::new();
        for &index in &selected {
            let before = self.project.panels[index].clone();
            if let Some(old) = before.group {
                if old != id {
                    old_groups.insert(old);
                }
            }
            let mut after = before.clone();
            after.group = Some(id);
            if before != after {
                changes.push(PanelChange {
                    index,
                    before,
                    after,
                });
            }
        }

        // A group that loses its last member disappears with the action; the
        // command carries it so undo can put it back.
        let removed_groups: Vec<Group> = old_groups
            .into_iter()
            .filter(|old| {
                !self
                    .project
                    .panels
                    .iter()
                    .enumerate()
                    .any(|(index, panel)| !selected.contains(&index) && panel.group == Some(*old))
            })
            .filter_map(|old| self.project.group(old).cloned())
            .collect();

        self.apply(Command::GroupPanels {
            changes,
            added_groups: vec![group],
            removed_groups,
        });
        Some(id)
    }

    /// Dissolves every group touched by `indices`: all members of those
    /// groups become ungrouped, and the group entities are removed in one
    /// undoable action. Returns false when no selected panel is grouped.
    pub fn ungroup_panels(&mut self, indices: &[usize]) -> bool {
        let groups: BTreeSet<GroupId> = indices
            .iter()
            .filter_map(|index| self.project.panels.get(*index))
            .filter_map(|panel| panel.group)
            .collect();
        if groups.is_empty() {
            return false;
        }

        let mut changes = Vec::new();
        for (index, panel) in self.project.panels.iter().enumerate() {
            if panel.group.is_some_and(|id| groups.contains(&id)) {
                let before = panel.clone();
                let mut after = before.clone();
                after.group = None;
                changes.push(PanelChange {
                    index,
                    before,
                    after,
                });
            }
        }
        let removed_groups: Vec<Group> = groups
            .iter()
            .filter_map(|id| self.project.group(*id).cloned())
            .collect();
        self.apply(Command::GroupPanels {
            changes,
            added_groups: Vec::new(),
            removed_groups,
        });
        true
    }

    /// Renames a group. The name is trimmed; an empty name and the group's
    /// current name are rejected. Returns whether a rename command was
    /// recorded.
    pub fn rename_group(&mut self, id: GroupId, name: impl AsRef<str>) -> bool {
        let Some(before) = self.project.group(id).cloned() else {
            return false;
        };
        let name = name.as_ref().trim();
        if name.is_empty() || name == before.name {
            return false;
        }
        let after = Group::new(id, name);
        self.apply(Command::RenameGroup { before, after });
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
    /// state for undo. Returns whether a command was recorded: a replacement
    /// that changes nothing — an out-of-range index, or a drag frame where
    /// collision kept the panel in place — is not a user edit and stays out of
    /// the history, like `replace_panels`.
    pub fn replace_panel(&mut self, index: usize, panel: Panel, kind: EditKind) -> bool {
        let Some(before) = self.project.panels.get(index).cloned() else {
            return false;
        };
        if before == panel {
            return false;
        }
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
    fn changing_the_sheet_format_is_not_an_undo_step() {
        let mut engine = engine();
        engine.set_sheet_format(pro100r_core::cutting::SheetFormat {
            length: 2440.0,
            width: 1220.0,
            kerf: 3.0,
            trim: 8.0,
        });
        assert_eq!(engine.project().sheet.length, 2440.0);
        assert!(!engine.can_undo(), "the stock setting is not history");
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
    fn a_gesture_previews_live_and_records_one_undo_step_when_committed() {
        let mut e = engine();
        let index = e.add_panel(Panel::new(
            Vec3::new(100.0, 100.0, 100.0),
            Orientation::LengthAlongX,
        ));
        let start = e.panel(index).unwrap().clone();

        for step in 1..=5 {
            let mut moved = start.clone();
            moved.position = start.position + Vec3::new(step as f64 * 10.0, 0.0, 0.0);
            e.preview_panels(vec![(index, moved)]);
        }
        assert_eq!(
            e.panel(index).unwrap().position,
            start.position + Vec3::new(50.0, 0.0, 0.0),
            "a preview is live state"
        );
        assert!(e.commit_gesture(&[(index, start.clone())], EditKind::Move));

        assert!(e.undo(), "one undo");
        assert_eq!(
            e.panel(index).unwrap().position,
            start.position,
            "a whole drag is one undo step, not one per frame"
        );
        assert!(e.undo(), "the next undo is the panel creation");
        assert!(e.panel(index).is_none());
    }

    #[test]
    fn previewing_alone_records_nothing_and_a_no_op_commit_records_nothing() {
        let mut e = engine();
        let index = e.add_panel(Panel::new(
            Vec3::new(100.0, 100.0, 100.0),
            Orientation::LengthAlongX,
        ));
        let start = e.panel(index).unwrap().clone();
        let mut moved = start.clone();
        moved.position = Vec3::new(300.0, 100.0, 100.0);
        e.preview_panels(vec![(index, moved.clone())]);

        assert!(
            !e.commit_gesture(&[(index, moved)], EditKind::Move),
            "the live state already matches the anchor: nothing to record"
        );
        assert!(
            e.undo(),
            "a preview left no step: the creation is still the newest edit"
        );
        assert!(e.panel(index).is_none());
    }

    #[test]
    fn replacing_a_panel_with_an_identical_one_records_nothing() {
        let mut e = engine();
        let index = e.add_panel(Panel::new(
            Vec3::new(100.0, 100.0, 100.0),
            Orientation::LengthAlongX,
        ));
        let start = e.panel(index).unwrap().position;
        let mut moved = e.panel(index).unwrap().clone();
        moved.position = Vec3::new(200.0, 100.0, 100.0);
        assert!(e.replace_panel(index, moved.clone(), EditKind::Move));
        assert!(
            !e.replace_panel(index, moved, EditKind::Move),
            "an identical replacement is not an edit"
        );

        assert!(e.undo(), "undo goes to the last real move");
        assert_eq!(
            e.panel(index).unwrap().position,
            start,
            "the no-op did not add a step"
        );
    }

    #[test]
    fn duplicating_panels_appends_standalone_copies_as_one_undo_step() {
        let mut e = engine();
        let first = e.add_panel(Panel::new(
            Vec3::new(100.0, 100.0, 100.0),
            Orientation::LengthAlongX,
        ));
        let second = e.add_panel(Panel::new(
            Vec3::new(900.0, 100.0, 100.0),
            Orientation::LengthAlongX,
        ));
        e.group_panels(&[first, second], "Cabinet");
        let source = e.panel(first).unwrap().clone();

        let added = e.duplicate_panels(vec![source.clone()]);

        assert_eq!(added, vec![2], "the copy is appended after the document");
        let copy = e.panel(2).unwrap();
        assert_eq!(
            copy.position, source.position,
            "the copy keeps the position"
        );
        assert_eq!(copy.name, source.name, "the copy keeps the name");
        assert_eq!(copy.length, source.length);
        assert!(copy.group.is_none(), "a copy joins no group");
        let group = e.group_of(first).expect("the source is grouped");
        assert_eq!(
            e.group_members(group),
            vec![first, second],
            "the group does not grow"
        );

        assert!(e.undo(), "the copy is one undo step");
        assert!(e.panel(2).is_none(), "one undo removes the copy");
        assert_eq!(e.panels().len(), 2);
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

    fn two_panels() -> Engine {
        let mut e = engine();
        e.add_panel(Panel::new(
            Vec3::new(1000.0, 1000.0, 500.0),
            Orientation::LengthAlongX,
        ));
        e.add_panel(Panel::new(
            Vec3::new(2000.0, 1000.0, 500.0),
            Orientation::LengthAlongX,
        ));
        e
    }

    #[test]
    fn renaming_a_group_is_undoable() {
        let mut e = two_panels();
        let id = e.group_panels(&[0, 1], "Frame").unwrap();

        assert!(e.rename_group(id, "  Cabinet  "));
        assert_eq!(e.group(id).unwrap().name, "Cabinet");

        assert!(e.undo());
        assert_eq!(e.group(id).unwrap().name, "Frame");

        assert!(e.redo());
        assert_eq!(e.group(id).unwrap().name, "Cabinet");
    }

    #[test]
    fn an_empty_group_name_is_rejected() {
        let mut e = two_panels();
        let id = e.group_panels(&[0, 1], "Frame").unwrap();
        let before = e.can_undo();

        assert!(!e.rename_group(id, "   "));
        assert_eq!(e.group(id).unwrap().name, "Frame");
        assert_eq!(e.can_undo(), before, "no command is recorded");
    }

    #[test]
    fn renaming_a_group_to_its_current_name_is_a_no_op() {
        let mut e = two_panels();
        let id = e.group_panels(&[0, 1], "Frame").unwrap();
        let before = e.can_undo();

        assert!(!e.rename_group(id, "Frame"));
        assert_eq!(e.can_undo(), before);
    }

    #[test]
    fn grouping_selected_panels_creates_a_group_and_undo_removes_it() {
        let mut e = two_panels();
        let id = e.group_panels(&[0, 1], "Frame").expect("two panels group");

        assert_eq!(e.groups().len(), 1);
        assert_eq!(e.group(id).map(|group| group.name.as_str()), Some("Frame"));
        assert_eq!(e.group_members(id), vec![0, 1]);
        assert_eq!(e.panel(0).unwrap().group, Some(id));
        assert_eq!(e.panel(1).unwrap().group, Some(id));

        assert!(e.undo());
        assert!(e.groups().is_empty(), "undo removes the group entity");
        assert!(e.panel(0).unwrap().group.is_none());
        assert!(e.panel(1).unwrap().group.is_none());

        assert!(e.redo());
        assert_eq!(e.group_members(id), vec![0, 1]);
    }

    #[test]
    fn grouping_exactly_an_existing_group_is_a_no_op() {
        let mut e = two_panels();
        let id = e.group_panels(&[0, 1], "Frame").unwrap();
        let before = e.can_undo();
        assert_eq!(e.group_panels(&[1, 0], "Other"), Some(id));
        assert_eq!(e.groups().len(), 1, "no second group is created");
        assert_eq!(e.can_undo(), before);
    }

    #[test]
    fn ungrouping_returns_panels_to_standalone_and_undo_restores_the_group() {
        let mut e = two_panels();
        let id = e.group_panels(&[0, 1], "Frame").unwrap();

        assert!(e.ungroup_panels(&[0]));
        assert!(e.groups().is_empty(), "every group touched is dissolved");
        assert!(e.panel(0).unwrap().group.is_none());
        assert!(e.panel(1).unwrap().group.is_none());

        assert!(e.undo());
        assert_eq!(e.group_members(id), vec![0, 1]);
    }

    #[test]
    fn moving_panels_between_groups_removes_the_emptied_group() {
        let mut e = engine();
        for x in [1000.0, 1500.0, 2000.0] {
            e.add_panel(Panel::new(
                Vec3::new(x, 1000.0, 500.0),
                Orientation::LengthAlongX,
            ));
        }
        let first = e.group_panels(&[0, 1], "First").unwrap();
        let second = e.group_panels(&[0, 1, 2], "Second").unwrap();

        assert_eq!(e.groups().len(), 1, "the emptied group is removed");
        assert!(e.group(first).is_none());
        assert_eq!(e.group_members(second), vec![0, 1, 2]);

        assert!(e.undo());
        assert_eq!(e.group_members(first), vec![0, 1]);
        assert!(e.group(second).is_none());
        assert!(e.panel(2).unwrap().group.is_none());
    }

    #[test]
    fn deleting_several_panels_is_one_undo_step() {
        let mut e = engine();
        for x in [1000.0, 1500.0, 2000.0] {
            e.add_panel(Panel::new(
                Vec3::new(x, 1000.0, 500.0),
                Orientation::LengthAlongX,
            ));
        }
        assert!(e.delete_panels(&[0, 2]));
        assert_eq!(e.panels().len(), 1);
        assert!(e.undo());
        assert_eq!(e.panels().len(), 3);
        assert_eq!(e.panel(0).unwrap().position.x, 1000.0);
        assert_eq!(e.panel(2).unwrap().position.x, 2000.0);
    }
}
