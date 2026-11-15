# Keyboard nudges follow the window and scale with the modifiers

**Status:** accepted

The keyboard is the primary way to move the selected Panel. The arrow keys
(and WASD as their alias) move it **1 mm**; **Shift+arrow** moves it **10 mm**;
**Shift+Alt+arrow** travels in that direction **until the Panel reaches its
limit**. In every case the direction is the **window's** screen direction: the
camera's screen basis picks the room axis that dominates the arrow, so the
Panel follows the arrow as drawn on screen in Perspective as well as in Front,
Rear, Top, and Bottom. The keyboard path is `movement::keyboard_move`.

**Q** and **E** complete the set with the two directions along the view depth:
Q moves the Panel **toward the viewer** (out of the screen) and E **away from
it** (into the scene). They resolve against the same basis — the camera's view
direction is the cross product of its screen basis — so the same modifier
ladder applies: 1 mm bare, 10 mm with Shift, travel to the limit with
Shift+Alt. The depth direction is still reduced to the room axis that
dominates it, like the four screen directions, so the Panel never moves
diagonally.

"Until the limit" is always finite. In Basic mode the limit is the nearest
valid boundary — a neighbouring Panel ahead, otherwise the room wall. Advanced
mode applies no collision bound, and the Shift bypass suspends it; for those
cases the room wall is the limit of the command, because unbounded travel
would leave the Panel at an absurd coordinate far outside every useful range.

## Considered Options

- **Room-fixed directions for the keyboard** (the Toolbar's axes and labels).
  Simple, but the arrows would no longer match the screen in Rear, Top, and
  Bottom, or after orbiting in Perspective, and the request is explicitly for
  window coordinates.
- **Shift as the collision bypass for keyboard moves too** (the previous
  rule). Then Shift+Alt+arrow would cross the room walls instead of stopping
  at them, and a 10 mm Shift step could pass through a neighbour. The bypass
  stays a pointer-gesture state: it is held for the duration of a drag, which
  a discrete key press is not.
- **A separate key for the travel to the limit** (for example Alt+arrow
  alone). Alt alone is reserved for future alternate semantics, and
  Shift+Alt keeps the ladder monotonic: every added modifier travels further.
- **Free travel in Advanced mode.** Rejected: "to the limit" with no limit is
  not a command, and the room is the only finite place a Panel can be told to
  stop.

## Consequences

- Holding Shift no longer bypasses collision checks for keyboard moves. The
  bypass remains available during a mouse drag or a resize, where Shift is
  held for the whole gesture.
- A nudge that resolves to the Panel's current position records no Command,
  so pressing an arrow against a wall does not fill the undo history.
- The modifier ladder applies to both the arrows and WASD, so the two aliases
  never diverge, and to Q/E, so the depth directions scale the same way.
- Q and E jump the Panel between depths in Top and Bottom — toward the viewer
  is up (+Z) in Top and down (−Z) in Bottom — because the depth is the axis
  the view looks along. In Perspective the depth follows the orbit, so the
  Panel always moves straight out of or into the screen.
- The Toolbar's movement buttons keep the room's fixed axes; only the
  keyboard uses window coordinates.
- Cmd/Ctrl combinations are never movements, so shortcuts such as Cmd+S keep
  their meaning while a movement key is involved.
