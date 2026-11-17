# Modes are workspaces over one document

**Status:** accepted

The workbench has three **modes** — **Design**, **List** and **Cutting** —
switched from a block at the ribbon's left edge. A mode is the whole screen: its
own ribbon tabs, its own centre and its own status readout. Switching a mode
replaces all of that and keeps everything else: the project, its panels, its
groups, its history and the current selection are the same objects before and
after.

Design is the editor: the 3D scene, the FeatureManager, the Inspector and every
command that changes geometry. List is the parts list: every part grouped by the
stock it is cut from, with counts and areas, filterable by name. Cutting is the
plan: the parts laid out on sheets of that stock, with the share of each sheet
they use and the parts that fit nowhere.

## Decision

- **A mode is presentation state.** `AppState.mode` is an enum, like the
  FeatureManager's filter or the panel visibility set (ADR-0011). It is not
  serialized, not undoable, and not part of the document.
- **One ribbon band, one block that stays put.** The mode block occupies the
  left `mode_block_w` of the ribbon in every mode, so the switcher is in the
  same place whatever the tabs are. A mode with no tabs yet shows an empty band
  rather than invented buttons.
- **The switcher is a dropdown, not a tab row.** It lists every mode with what
  it is for and which tabs it brings, marks the current one, and disables itself
  while a dialog or a live pointer gesture owns the window. The list is data:
  `Mode::ALL`, `label`, `description`, `tabs`, `available`.
- **Only Design edits the document.** Commands that change panels or the history
  (`CommandId::edits_document`) are disabled outside Design, and the editing
  actions check the mode themselves because menus, shortcuts and the context
  menu reach them directly.
- **The parts list and the plan are domain code, not UI code.** `report::parts_report`
  and `cutting::plan` are pure functions in `pro100r-core`; the screens paint
  them. The nesting is a deterministic guillotine best-fit behind `cutting::plan`,
  so a better optimiser is a change in one function.
- **The sheet format is the exception.** `Project.sheet` is document data — the
  plan depends on it — and it is edited on the Cutting strip. It is saved with
  the project and kept out of the history, like the view and the collision mode.
- **The List screen is read-only.** A row selects the panels behind it; it never
  edits them.

## Considered Options

- **A mode as a document tab.** Tabs imply several documents; the user has one.
  The mode replaces the *screen*, not the file.
- **A row of mode tabs in the ribbon.** Cheaper to build, but the reference and
  the user both wanted the workspace dropdown, and a tab row competes with the
  mode's own tabs for the same strip.
- **Hiding the ribbon in List and Cutting.** The switcher would move, and the
  one rule the user stated was that it stays where it is.
- **Saving the mode in the project file.** It is how the window was arranged,
  not what the project is; the file is shared and opened elsewhere.
- **Computing the plan every frame.** Correct and simple, but it nests every
  part on every repaint. A signature of the panels and the format keys a cache,
  so an undo or an opened file recomputes and an idle frame does not.

## Consequences

- A new mode is a new arm in the shell's composition, a `Mode` variant and its
  screen; the ribbon, the status bar and the command gate read the mode from one
  place.
- `Project` gained `sheet`, and old files load with the default format
  (`#[serde(default)]`, `SCHEMA_VERSION` unchanged).
- The status bar builds its parts from one function (`status_bar::segments`)
  that both the painting and the text use, so the screen and a test cannot
  disagree about the mode.
- Cutting is an honest-but-simple nester: it will not match a dedicated
  optimiser's density, and the percentage it reports is what the plan really
  uses, trim and kerf included.
