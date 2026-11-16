# R stretches panels out to their perpendicular neighbours

**Status:** accepted

Dragging a Resize handle is precise but slow for the common cabinet move: a shelf
hangs 90 mm short of each side and has to be dragged, twice, to the clear opening.
The **R** key does that in one press. It stretches the selected Panels, in their
own plane, until each of their two ends reaches the nearest thing in the way: a
**perpendicular neighbour** — a panel standing across the end, like a cabinet's
side — or the room wall.

**The stretch line lies in the main plane of the current View.** The main plane is
the plane the user sees: in the standard views it is the projection plane (in Front
it is the room's back wall), and in Perspective it is the plane of the screen, the
same one the keyboard nudges move in (ADR-0007). The command reduces the view
depth to its dominant room axis exactly like **Q** and **E** do, and that axis is
never a candidate. Of the Panel's two remaining stretchable sides the **longer one
wins**; the thickness never stretches and a locked dimension is not a candidate. So
a side panel seen front-on lengthens upwards (its length runs up Z, its width runs
into the screen), the same side panel seen from the top lengthens across Y, and a
back panel — whose length and width both lie in the main plane — grows along its
longer side. A Panel whose only unlocked side runs into the screen cannot stretch,
and the press does nothing.

**Both ends grow.** Each end travels to its own limit, so a shelf fixed against one
side reaches across to the other, and a shelf hanging in the middle reaches both
sides. An end that already abuts something stays where it is: growth never shrinks
a side. In **Basic** mode the limit is the nearest perpendicular neighbour, or the
room wall where there is none. In **Advanced** mode neighbours are ignored and the
room wall is the only limit — the same rule "to the limit" obeys for a nudge, so an
extension can never send a Panel out of the room. Only the dimension along the
stretch line changes; the other two, the orientation and the material are
untouched, and the centre moves by half of the reach.

A press is **one undoable `Extend` command** for the whole selection: every
selected Panel stretches to its own neighbours, which is what makes the key useful
on a run of shelves. A press that reaches no further than the current state records
nothing, so holding R against a limit leaves no empty commands in the history.

## Considered Options

- **Drag the handle instead.** What the app had. Precise, but the target is a
  millimetre value the user has to read off the neighbour, and a shelf needs two
  drags; the request was explicitly for one key.
- **Grow only the free end, keeping the abutting side fixed.** Equivalent for a
  shelf that already touches one side, but a shelf hanging in the middle would
  reach only one neighbour and need a second press; both ends growing is the same
  rule and always finishes the job.
- **Stretch the longer side regardless of the view.** Simple, but then a panel
  whose length points into the screen would grow towards the viewer, where the
  growth is hidden and the collision target is a depth the user cannot see; the
  main plane is the plane the user is working in.
- **Stretch the short side when the long one is locked.** It reads as a fallback,
  but growing a strip across its short side fights the "stretch the strip" idea and
  rarely reaches the intended neighbour. A locked long side means the command does
  not apply, and the user can unlock it.
- **Move the panel instead of stretching it.** Rejected: the point is to close the
  gap between the panel's ends and its neighbours while the panel stays where it
  is, not to slide it across the room.
- **Keep Advanced mode free of any bound.** Then "to the limit" would leave the
  panel outside the room, which ADR-0007 already rejected for moves.

## Consequences

- `movement::extend_to_limit` grows a Panel along one room axis; it reuses
  `limits_for_axis` and the `resize_handle` clamp, so contact with a neighbour is
  exact and a Basic-mode reach stops where a drag would. `movement::extend_axis`
  picks the axis from the View: `movement::view_depth_axis` reduces the view depth
  to its dominant room axis, and `movement::view_basis` now holds the basis table
  that `keyboard_move_axes` used to inline.
- `RootView::extend_selected` runs the command over the selection — hidden Panels
  are skipped because they are not in the scene — and records one
  `EditKind::Extend` command per press.
- The key lives in `on_key`; the command is `CommandId::PanelExtend`
  (`panel.extend`), which also puts it on the CommandManager's **Panels** group,
  in the **Edit** menu and in the panel's right-click menu as *Extend to
  Neighbours*, so the tool is reachable without the keyboard.
- Tests: `extending_reaches_both_perpendicular_neighbours`,
  `an_end_that_already_abuts_a_neighbour_stays_put`,
  `extending_without_neighbours_stops_at_the_room_walls`,
  `advanced_mode_ignores_the_neighbours_and_reaches_the_walls`,
  `extending_a_locked_dimension_or_the_thickness_is_rejected`,
  `a_panel_that_already_reaches_its_limits_changes_nothing`,
  `the_extend_axis_lies_in_the_main_plane_of_the_view`,
  `the_longer_side_wins_when_both_lie_in_the_main_plane` and
  `a_panel_whose_only_free_side_runs_into_the_screen_does_not_stretch` in the
  engine; `r_stretches_the_selected_panel_out_to_its_neighbours`,
  `r_against_the_neighbours_records_nothing`,
  `r_stretches_every_selected_panel_in_one_step` and
  `the_ribbon_and_the_panel_menu_offer_extend` in the acceptance suite.
