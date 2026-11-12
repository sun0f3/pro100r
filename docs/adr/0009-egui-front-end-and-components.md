# The front end is egui; the workbench is a composition of components

**Status:** accepted

**Date:** 2026-11-12

The application was a single crate whose UI was written against `gpui-pre`
0.3.11, a snapshot of Zed's GPUI. The pin carried three costs: a Metal shader
build step that needs `runtime_shaders` to avoid the missing Metal Toolchain
(`docs/agents/environment.md`), a UI layer with no modal primitive and a
paint-order hit-testing model that leaked into every dialog (ADR-0006), and a
component map that lived in one 2 200-line `src/app/root.rs`. The workspace was
also flat, so nothing stopped `scene` from importing `gpui`, and the guard was a
text scan.

egui 0.31 is a plain immediate-mode toolkit on top of `eframe`: one
`update(&mut self, ctx)` per frame, no entity system, no per-widget state
handles, and a built-in `Modal` that owns the pointer. It also gives text fields,
scrolling, tooltips and a widget-id system for free — three things the GPUI
snapshot made us hand-build.

## Decision

1. **eframe/egui is the windowing and painting toolkit.** `apps/pro100r` is the
   only crate that names `eframe`; it opens the window and forwards frames to
   `pro100r_ui::app::StartupView`.
2. **The workspace is layered and the guard is executable.** `pro100r-core`
   (geometry, document, scene description, project files, theme) sits below
   `pro100r-engine` (undo, collision-aware movement) and `pro100r-ui`; the
   binary and `pro100r-xtask` are exempt. `xtask/src/layers.rs` reads the crate
   graph and fails when a crate below the UI layer reaches a toolkit, directly
   or through a shared crate; `xtask/src/source.rs` fails when a domain file
   names a toolkit or a colour outside `theme.rs`. `cargo xtask` runs both,
   `cargo test -p pro100r-xtask` runs them as tests.
3. **The shell composes components; the kit owns chrome.** One full-window
   `egui::CentralPanel` paints the scene first and every docker after it, so the
   dockers hang over the scene (ADR-0001) and later widgets win the pointer. The
   components follow a CAD workbench:

   | Component | Rectangle | Owns |
   | --- | --- | --- |
   | `menu_bar` | top edge | File/Edit/View/Insert/Tools, built from the command table |
   | `command_manager` | under the menu bar | ribbon tabs and command groups, built from `RIBBON` |
   | `feature_manager` | left column | the project/Room/Panel tree; selection is the scene's selection |
   | `heads_up` | floating, top right | view orientation and Fit |
   | `viewport` | the whole window | scene painting, camera and panel gestures |
   | `status_bar` | bottom edge | view, mode, conflicts, selection readout |
   | `property_manager` | modal | the selected panel's dimensions, locks, material, colour |
   | `files` | modal | Save As and Open |
   | `startup` | full window | create/open/continue before a project exists |

   `ui_kit` is the only constructor of surface chrome (`Surface` + `frame::area`
   / `dialog` / `popup`); a component returns content and never paints its own
   background.
4. **Commands are data.** `commands::CommandId` is the table: stable id, label,
   shortcut, enabled predicate, checked state and the action. The menu bar and
   the ribbon read it, so a command appears in both places at once, and the
   keyboard map dispatches the same actions.
5. **Widgets are addressable by name.** Every widget helper publishes its
   painted rectangle into `ui_kit::registry` under a stable id. The headless
   test harness (`crates/pro100r-ui/tests/support`) clicks "the Dev tab", not a
   pixel, and the whole acceptance suite runs without a GPU or a window.
6. **A modal owns the pointer.** `ui_kit::frame::dialog` is the only constructor
   of a modal; it wraps `egui::Modal`, whose backdrop blocks input to everything
   behind it. The shell also treats the window as blocked for the viewport's own
   gesture handling while a dialog is open, so the scene cannot select a panel
   through the dialog (ADR-0006 keeps its decision, with a new mechanism).

## Considered Options

- **Stay on GPUI.** Rejected: the pin is a fork snapshot, the toolkit has no
  modal/text-input primitives at this version, `tests/app_ui.rs` needed
  `gpui::test` and debug selectors, and the shader workaround is permanent.
- **egui with a widget framework (`egui_dock`, `egui_modal`, `egui_kittest`).**
  Rejected for now: our docking is "dockers over a full-window scene" (ADR-0001),
  which `egui_dock` does not model; the modal contract is 30 lines; and the
  headless harness is written against `egui::Context`/`RawInput`, so a test
  framework can be adopted later without changing the components.
- **Split the workspace but keep GPUI.** Rejected: the split makes the toolkit
  swap checkable, and doing both in one step leaves no intermediate state where
  the guard passes but the toolkit is still the old one.
- **Keep the design tree out of scope.** Rejected: without a visible document
  structure the "component separation" is only file names. The FeatureManager is
  read-only over the engine and gives the Panel selection a second, testable
  entry point.

## Consequences

- The application is a single `cargo run -p pro100r`; `cargo build`, `cargo test`,
  `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`
  and `cargo xtask` all work from the repository root.
- Immediate mode repaints on input; the camera transition and the status message
  are the only places that call `request_repaint` on their own.
- egui's double-click detection is time-based, so the viewport keeps its own
  position-aware double-click (two clicks within 8 px and 350 ms). Without it,
  two quick clicks on different panels would open the PropertyManager instead of
  selecting the second panel.
- There is no native macOS menu bar; the menu bar is part of the window like
  SolidWorks' own.
- `docs/agents/environment.md` records the empirical toolkit facts (area paint
  timing, screenshot capture, offline build).
- The workbench as it renders on screen: `docs/screenshots/editor.png`,
  `property-manager.png`, `file-menu.png` (captured from the framebuffer by
  `examples/editor_preview.rs`).
