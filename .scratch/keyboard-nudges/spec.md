# Keyboard nudges

Status: implemented (ADR-0007)

## Goal

Make panel movement keyboard-first: the arrows move the selected Panel
relative to the window, with a modifier ladder for distance, without touching
the pointer.

## Requirements

- A bare arrow key (or W/A/S/D) moves the selected Panel 1 mm along the screen
  direction of the current View. Unchanged.
- Shift+arrow moves the selected Panel 10 mm in the same screen direction.
- Shift+Alt+arrow moves the selected Panel in that direction until it reaches
  its limit:
  - Basic collision mode: the nearest valid boundary ahead — a neighbouring
    Panel or the room wall.
  - Advanced mode, or the Shift bypass: the room wall. The command is always
    finite.
- Directions are window coordinates: the camera's screen basis picks the
  dominant room axis, so the same key follows the arrow on screen in
  Perspective, Front, Rear, Top, and Bottom.
- Cmd/Ctrl combinations are never movements and keep their shortcut meaning
  (for example Cmd+S saves).
- A nudge that cannot move the Panel records no Command.
- The keyboard never activates the pointer gesture's collision bypass. Shift
  during a mouse drag or resize still bypasses collisions.

## Non-goals

- Remapping movement away from the arrows or WASD.
- New Toolbar buttons or on-screen shortcut hints.
- Pointer-drag changes.

## Verification

- `src/engine/movement.rs`: step sizes, window-direction mapping, Basic-mode
  clamping, finite travel to the limit in Advanced mode.
- `src/app/root.rs`: the modifier ladder through `nudge_selected`, no bypass,
  and no Command for a blocked nudge.
- `tests/app_ui.rs`: the real key path for `right`, `shift-right`, and
  `shift-alt-right`.
