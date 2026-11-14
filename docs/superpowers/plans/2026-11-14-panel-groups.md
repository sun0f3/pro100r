# Panel Groups Implementation Plan

> **For agentic workers:** execute task by task, keeping `cargo test`,
> `cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings`
> and `cargo xtask` green. Steps use `- [x]`.

**Goal:** Panels can be grouped; a group selects, moves, shows a bounding box and
stretches as one object, with the stretch coming from lengthening the member
panels that can stretch along the dragged axis.

**Architecture:** Group identity lives in the document (`Group` in `Project`,
`Panel.group`), so undo snapshots and the JSON file carry it. The engine owns
group commands and the rigid-move / proportional-stretch maths. The scene draws
the group box through the existing line path; the FeatureManager renders a
foldable group row. The UI only adds selection sugar and gestures.

**Tech Stack:** Rust, egui/eframe, wgpu, serde.

**Spec:** `.scratch/panel-groups/spec.md`

## Global Constraints

- No UI toolkit below layer 5; group maths stays in `pro100r-core` /
  `pro100r-engine`.
- Colours only from `pro100r_core::theme`.
- Every named widget publishes into `ui_kit::registry`.
- Groups are flat; ids unique; `Panel.group` always names an existing group.
- Old project files load unchanged; `SCHEMA_VERSION` stays `1`.

## Review Focus

- A group whose members have different stretches (cabinet sides vs shelves).
- A locked/thickness-aligned member at the dragged edge must follow the handle,
  not lag by half its thickness.
- Shrinking below a fixed-size member: expect a conflict, never a panic or a
  negative dimension.
- Hidden members: box/selection/stretch only use visible members.
- Dangling group references in a hand-edited project file must be rejected.

---

### Task 1: Core group model

**Files:** create `crates/pro100r-core/src/document/group.rs`; modify
`panel.rs`, `project.rs`, `mod.rs`; tests in-module.

**Interfaces produced:** `GroupId(pub u64)`, `Group { id, name }`,
`Group::aabb(&[Panel]) -> Option<Aabb>`, `Project::{group, groups,
group_members, group_aabb}`, `Panel.group`, `Panel::is_stretchable_along(Axis)`.

- [x] Impl `GroupId` (Copy/Ord/Hash/serde transparent), `Group`, `Panel.group`
  default `None`, `Project.groups` default empty.
- [x] Test: `a_group_aabb_unites_its_members`; `a_new_panel_has_no_group`;
  `thickness_never_stretches`.
- [x] `cargo test -p pro100r-core`.

### Task 2: Persistence

**Files:** modify `crates/pro100r-core/src/io/schema.rs`; tests in
`crates/pro100r-core/tests/io_roundtrip.rs`.

- [x] Add `PanelFile.group` and `ProjectFile.groups`, both `serde(default)`;
  write/read them; reject duplicate ids and dangling references.
- [x] Tests: `groups_survive_a_json_round_trip`;
  `an_old_file_without_groups_loads_flat`; `a_dangling_group_reference_is_rejected`.
- [x] `cargo test -p pro100r-core --test io_roundtrip`.

### Task 3: Engine group commands

**Files:** modify `crates/pro100r-engine/src/command.rs`, `engine.rs`.

**Interfaces produced:** `Command::{AddPanels, DeletePanels, GroupPanels,
UngroupPanels}`, `Command::apply(&mut Project)`,
`Engine::{groups, group, group_of, group_members, group_aabb, group_panels,
ungroup_panels, delete_panels}`.

- [x] Move command application to `Project`; keep panel commands' behaviour.
- [x] `group_panels(&[usize], name) -> Option<GroupId>` (no-op if the selection
  is already exactly that group; removes groups left empty) and
  `ungroup_panels(&[usize]) -> bool`.
- [x] `delete_panels(&[usize]) -> bool` (one undo step).
- [x] Tests: grouping/undo; ungrouping/undo; multi-delete/undo.
- [x] `cargo test -p pro100r-engine`.

### Task 4: Rigid move and group stretch

**Files:** modify `crates/pro100r-engine/src/movement.rs`; tests in-module.

**Interfaces produced:** `move_selection(anchors, panels, room, delta, mode,
bypass) -> Vec<(usize, Panel)>`, `move_selection_to_limit(...)`,
`resize_group(anchors, panels, room, axis, sign, target, mode, bypass) ->
Option<Vec<(usize, Panel)>>`.

- [x] Rigid move: per-axis intersection of member limits against external
  panels; Advanced/Shift bypass.
- [x] Stretch: `fixed` side, `f`, stretchable dimension ×f, non-stretchable
  centre scales and its interval is clamped to the scaled group bounds;
  Basic growth binary-search clamped.
- [x] Tests: `a_group_moves_every_member_by_one_delta`;
  `stretching_a_cabinet_lengthens_shelves_and_moves_sides`;
  `the_opposite_side_stays_fixed`; `a_group_stretch_stops_at_a_neighbour`;
  `a_locked_member_at_the_edge_follows_the_handle`.
- [x] `cargo test -p pro100r-engine`.

### Task 5: Group box in the scene

**Files:** modify `crates/pro100r-core/src/theme.rs`,
`crates/pro100r-core/src/scene/render.rs`; tests in-module.

- [x] Add `EdgeKind::Group`, `scene::GROUP_EDGE`, `GROUP_EDGE_HOVER`.
- [x] In `RenderScene::build`, draw `visible_box_edges` of a group's visible
  member union when all its visible members are selected (or one is hovered),
  only for groups with ≥2 visible members.
- [x] Tests: `a_selected_group_draws_its_box_edges`;
  `an_unselected_group_draws_no_box`.
- [x] `cargo test -p pro100r-core scene::render`.

### Task 6: UI selection, commands, deletion

**Files:** modify `crates/pro100r-ui/src/app/mod.rs`, `shell.rs`, `commands.rs`,
`context_menu.rs`.

**Interfaces produced:** `AppState.collapsed_groups`, `RootView::{selected_group,
select_panel, group_selected, ungroup_selected, toggle_group_hidden}`.

- [x] `select_panel`: plain click selects the whole visible group;
  Ctrl/Cmd toggles one panel.
- [x] Commands `edit.group` (⌘G) and `edit.ungroup` (⇧⌘G) in the table, ribbon,
  Edit menu, context menu; enabled predicates.
- [x] Delete on a selected group removes all its selected panels in one command.
- [x] Tests: `cmd_g_groups_and_shift_cmd_g_ungroups`;
  `clicking_a_grouped_panel_selects_the_whole_group`;
  `deleting_a_group_removes_all_its_panels_once`.
- [x] `cargo test -p pro100r-ui`.

### Task 7: Group gestures and handles

**Files:** modify `crates/pro100r-ui/src/app/viewport.rs`, `shell.rs`.

**Interfaces produced:** `ResizeHandle::for_group(aabb, members, camera)`,
`RootView::apply_group_resize`, `Gesture::{Drag{anchors}, GroupResize}`.

- [x] Group handles use box sides; only axes with a stretchable member get
  handles.
- [x] Drag moves every selected member rigidly from gesture anchors (group selection only).
- [x] GroupResize resolves from gesture anchors and applies `resize_group` as
  one `ReplacePanels` per move.
- [x] Tests: `dragging_a_group_moves_all_members`; `a_group_handle_lengthens_the
  stretchable_panels`; `a_group_without_stretchable_panels_has_no_handle`.
- [x] `cargo test -p pro100r-ui`.

### Task 8: Foldable FeatureManager rows

**Files:** modify `crates/pro100r-ui/src/app/feature_manager.rs`,
`crates/pro100r-ui/src/ui_kit/widgets.rs`.

**Interfaces produced:** `widgets::disclosure(ui, id, expanded) -> Response`.

- [x] Group row with disclosure triangle, name, eye; member rows indented;
  collapse state in `AppState.collapsed_groups` (not persisted).
- [x] Group click selects group; eye hides/shows all members; panel rows keep
  `feature-panel-<index>`.
- [x] Tests: `the_tree_folds_a_group_and_keeps_its_members`;
  `the_group_eye_hides_every_member`.
- [x] `cargo test -p pro100r-ui`.

### Task 9: Docs

**Files:** `GLOSSARY.md`, `docs/adr/0012-panel-groups.md`, spec status.

- [x] Glossary: Group, Group box, Group stretch, Foldable group row.
- [x] ADR-0012 records the model, the proportional stretch, and rejected
  alternatives (nested groups, delta-to-one-panel, no box).
- [x] Mark spec `accepted`.

### Task 10: Verification

- [x] `cargo fmt --all --check`
- [x] `cargo test`
- [x] `cargo clippy --all-targets --all-features -- -D warnings`
- [x] `cargo xtask`
- [x] Review the final diff for layer/toolkit/theme violations.
