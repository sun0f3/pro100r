# Modals own the pointer; paint order is not input order

**Status:** accepted; the mechanism moved to `egui::Modal` in ADR-0009

> The decision below was written for GPUI, which had no modal primitive. After
> the migration to egui (ADR-0009) the decision stands and is simpler: a modal
> is built on `ui_kit::frame::dialog`, which wraps `egui::Modal`. Its backdrop
> blocks pointer input to everything behind it, and the shell also marks the
> window blocked for the viewport's own gesture handling while a dialog is open,
> so the scene cannot select a panel through the dialog. The regression test is
> now `the_property_manager_owns_pointer_input` in
> `crates/pro100r-ui/tests/app_ui.rs`. The GPUI reasoning is kept for context.

GPUI has no modal primitive. A full-window overlay that merely paints above
the Viewport does not take pointer input away from it: hit testing collects
every hitbox under the pointer in paint order and dispatches the event to all
of them, and only a hitbox with `HitboxBehavior::BlockMouse` cuts that scan.
The panel settings modal was a bare `div().absolute().size_full()` with no
such hitbox, so a click on one of its fields also ran the Viewport's
press/release handling and could clear the selection or select another panel
behind the dialog. The file dialogs already called `.occlude()`; the settings
modal did not, and nothing in the shell layout made that omission visible.

## Decision

Every full-window modal is built on `src/app/modal.rs::backdrop()`, which dims
the window and calls `.occlude()`. The dialog card and its controls are
children of that backdrop, so they stay interactive while every hitbox painted
before the backdrop — the Viewport and the Dockers — is treated as not hovered
and receives no mouse events, including the wheel. A modal must not be
hand-built as a raw full-window overlay.

Keyboard is separate: `occlude()` does not move focus, trap Tab, or stop key
bindings. The root key handler already gives a modal the keyboard by returning
early while a modal state is open; every new modal must add the same gate and
own Escape. Accessibility semantics — dialog role, initial focus, focus
restore — are not supplied by occlusion and stay the modal's responsibility.

Clicking the dimmed backdrop intentionally does nothing. Dismissal is
explicit: Escape or the dialog's own buttons.

## Considered Options

- **Guard every Viewport handler with "is a modal open?"** Rejected as the
  primary mechanism: it repeats modal knowledge in each pointer handler, does
  not clear hover/cursor/tooltip/drag-over state, and the next handler will
  forget the guard. Occlusion is enforced once, at the layer that wants the
  pointer.
- **`block_mouse_except_scroll()`** Rejected for modals: the wheel over the
  dialog would still zoom the scene behind it. It is the right tool for
  non-modal overlays that should let the page behind keep scrolling.
- **Relying on paint order or z-index** This is the root cause, not a fix:
  painting later only changes the order of the hit-test and bubble lists; it
  does not stop elements behind from receiving events.
- **Building a general modal framework** Out of scope. GPUI supplies no modal
  primitive; the shared backdrop is the whole pointer contract. `gpui-component`
  has a dialog layer, but it is a different crate lineage and not a dependency
  of this app.

## Consequences

- The regression test `the_settings_modal_owns_pointer_input`
  (`tests/app_ui.rs`) pins both halves: without a modal the same point is live
  scene; with a modal neither the backdrop nor a field click reaches the
  Viewport, the field still focuses, and the wheel does not zoom. Removing
  `.occlude()` fails it.
- `src/app/modal.rs` is the only place a full-window modal backdrop may be
  constructed. The File menu's click catcher and the Dockers keep their own
  occluding hitboxes because they are not modals: a menu must receive the click
  that dismisses it, and a Docker owns only its own band.
- A modal opened while a pointer gesture is in flight must not wait for a
  release that will now never reach the Viewport; the opening path should end
  the gesture. Today the only opener is a double-click, whose release already
  ends the press.
- Initial focus, focus restore, and the dialog accessibility role remain
  follow-up work, recorded in the research note.

Mechanics, measurements, and source citations:
`docs/research/2026-11-11-gpui-modal-hit-testing.md`.
