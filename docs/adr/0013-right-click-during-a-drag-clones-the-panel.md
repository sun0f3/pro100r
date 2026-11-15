# A right-click during a panel drag forks the panel, then stamps

**Status:** accepted

Dragging a Panel is also its clone gesture, and the gesture has **two phases
stored inside the drag** (`Gesture::Drag { source: DragSource }`):

- **The first right-click forks.** A copy of every dragged Panel appears where
  the Panel is at that instant — under the cursor — and keeps the drag, while
  the Panels the drag started on go **back to the position they had when the drag
  began**. The selection and the gesture move to the copies, and the gesture's
  grab point is re-anchored at the current pointer, so the drag continues from the
  same spot instead of applying its accumulated delta twice.
- **Later right-clicks stamp.** Each press leaves another standalone copy where
  the Panel in hand is, and the drag keeps going. One drag can leave as many
  Panels as the user clicks.

No context menu opens in either phase. A copy keeps the whole Panel — position,
dimensions, orientation, material, decor, colour, dimension locks and name — but
**not** its group: a copy joins no group, so it never silently grows the group box
or its rigid move set. Each copy is one undoable `AddPanels` command.

A whole drag is **one undo step**. The gesture previews its live state every frame
(`Engine::preview_panels`) and records a single `ReplacePanels` command when it
ends (`Engine::commit_gesture`, called from `finish_primary`, `cancel_gesture`
and Escape). Before this the drag wrote one command per frame, so a pull of a few
centimetres left a dozen entries of a few millimetres each in the operation list.

Copies a drag appends are **not collision neighbours** of the Panel in hand: a
stamp lands exactly where its source stands, and `allowed_position` would pin the
source there instead of letting it follow the pointer. The drag therefore resolves
collision against the document as it was when the gesture started
(`panels_before`). The forked-out sources are not a problem: they sit behind the
direction of travel, and `limits_for_axis` only counts neighbours that stand in
the direction of movement.

A right-click during any other panel gesture still means cancel: a side-handle
resize or a group stretch takes its start state back (it only previewed it, so
nothing was recorded), and a pending press or click is dropped — again without
opening a menu. With no gesture in flight the right button opens the panel or
viewport context menu (ADR-0011).

## Considered Options

- **Stamp only, never fork.** The first click would leave a copy under the cursor
  while the source keeps moving, so nothing returns to the drag start. The user
  reported this as wrong: the first click must put the Panel back.
- **Fork on every click.** Every press would send the Panel in hand back to where
  it was before the previous click, which would stack copies instead of letting a
  drag leave a trail.
- **Clone at the drag start on every click.** Visually similar to the fork, but
  repeated clicks would land copies on exactly the same spot, and there would be
  no second phase to stamp along the path.
- **Open the context menu during the drag.** A menu over a moving Panel made the
  gesture ambiguous — the confusion the release set out to remove.
- **Record a command per drag frame.** What the code did before: the operation
  list filled up with millimetre steps for one gesture, and undo crawled through
  them.

## Consequences

- `Engine::preview_panels` applies a gesture's live state without history;
  `Engine::commit_gesture` records the net difference from the gesture-start
  anchors as one command. `Engine::duplicate_panels` appends the copies through
  `Command::AddPanels`, one step per fork or stamp.
- `Engine::replace_panel` no longer records a replacement that changes nothing, so
  a frame where collision keeps a Panel in place adds no undo step.
- The `Drag` gesture carries `source` (`Original`/`Copy`) — the two clone phases —
  and `panels_before`, the document's panel count at gesture start, so the copies
  it appends stay out of the drag's collision input.
- The handle-resize helpers preview too, so a resize is one undo step; Escape and
  a release outside the viewport commit the gesture instead of dropping its move
  from the history.
- `cancel_resize_gesture` restores the start state by previewing it: a cancelled
  resize leaves no undo step at all.
- Tests: `first_right_click_forks_the_panel_back_to_its_start`,
  `later_right_clicks_stamp_copies_under_the_cursor`, `one_drag_is_one_undo_step`,
  `a_fork_is_one_undo_step_for_the_copy`,
  `right_click_during_a_group_drag_forks_every_member` and
  `right_click_during_a_side_handle_drag_cancels_the_resize` in the acceptance
  suite; `a_gesture_previews_live_and_records_one_undo_step_when_committed`,
  `previewing_alone_records_nothing_and_a_no_op_commit_records_nothing`,
  `duplicating_panels_appends_standalone_copies_as_one_undo_step` and
  `replacing_a_panel_with_an_identical_one_records_nothing` in the engine.
