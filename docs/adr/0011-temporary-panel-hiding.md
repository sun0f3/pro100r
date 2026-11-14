# Temporary panel hiding is presentation state

**Status:** accepted

A Panel can be **temporarily hidden** from the Viewport. Hiding is a view
operation, not a document edit: the Panel keeps its identity, material,
dimensions and position, stays in the FeatureManager design tree, and never
enters the saved project or the undo history.

The user hides a selected Panel from its viewport context menu (right-click →
**Hide Temporarily**). With several Panels selected the row reads **Hide N Panels
Temporarily** and acts on the whole selection at once, not just the primary
Panel. The FeatureManager gained a visibility column: every row carries an
**eye** that toggles the Panel, and a hidden Panel shows the same eye struck
through with its name dimmed. Right-clicking empty viewport space opens the
viewport menu, where **Show All Hidden Panels** restores every hidden Panel at
once. The status bar reports `Hidden: N` while anything is hidden.

## Decision

`AppState.hidden` is a `BTreeSet<usize>` of panel indices. The UI copies it into
`SceneOptions.hidden`, and `RenderScene::build` and the picking functions both
consult it, so what is drawn and what is clickable cannot drift apart.

- **Rendering.** A hidden Panel contributes no cube instance, edges, conflict
  volume or shadow decal, and no contact patch that touches it. It is skipped
  entirely rather than drawn transparently.
- **Picking.** `pick_panel_hit_visible` skips hidden Panels, so a click travels
  through the empty space to the visible Panel behind it, or to nothing. Hover,
  drag and the zoom anchor use the same filtered pick.
- **Selection.** Hiding removes the hidden Panels from the selection; the
  primary selection falls back to the remaining selected Panel. A resize handle
  floating over empty scene space would be a lie. The tree can still select a
  hidden Panel, but it exposes no handles.
- **Lifetime.** The set is index-based like the document. Deleting a Panel
  removes its index and shifts the larger ones down; undo/redo prunes indices
  past the end; opening or creating a project clears the set. It is never
  serialized.

## Considered Options

- **A `hidden` flag on `Panel`.** This is the obvious model but turns a view
  operation into a document edit: hiding would pollute the undo history, the
  saved JSON and every replace/compare path. The user asked for *temporary*
  hiding, so it stays out of the document.
- **Filtering only at draw time.** The renderer would skip the Panel while the
  picker still hit it, so clicks would select invisible geometry. One option
  struct shared by both paths keeps them consistent.
- **Keeping the panel selected while hidden.** The side handles, hover outline
  and status coordinates would describe something the user cannot see. Hiding
  clears it from the selection instead.
- **A separate visibility browser.** The design tree already lists every Panel;
  a visibility column is the smallest surface that answers "which Panel is
  hidden and how do I bring it back?".

## Consequences

- The core stays headless: `SceneOptions.hidden` is plain data.
- The design tree publishes `feature-eye-{index}` and keeps `feature-panel-{index}`,
  so tests address the visibility column and the row separately.
- The context menu is a foreground card that publishes its rectangle; the
  viewport treats that rectangle as blocked, so a menu click never reaches the
  scene behind it. Escape closes the menu before it clears the selection.
