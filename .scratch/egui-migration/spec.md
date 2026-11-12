# Replace GPUI with egui; split the workbench into CAD components

Status: implemented (ADR-0009)

## Goal

Move the front end from `gpui-pre` 0.3.11 to egui/eframe, and split the single
`src/app/root.rs` shell into named components laid out like a CAD workbench, so
the UI can be tested headlessly and the domain cannot reach the toolkit.

## Requirements

- The application runs on eframe/egui: one `update` per frame, no GPUI code
  left in the workspace.
- The workspace is layered: `pro100r-core`, `pro100r-engine`, `pro100r-ui` and
  the binary; the checks in `xtask` fail when a crate below the UI layer reaches
  a toolkit, directly or transitively.
- The shell composes components over a full-window scene: Menu bar,
  CommandManager ribbon, FeatureManager design tree, heads-up view card,
  Viewport, Status bar; the PropertyManager and the file dialogs stay modal.
- Every user action is one entry in a command table; the Menu bar and the
  ribbon render from it, and the keyboard map dispatches the same actions.
- `ui_kit` is the only constructor of surface chrome (dockers, modal, popup) and
  the only place that turns theme tokens into egui colours.
- Every named widget publishes its rectangle into a widget registry, and the
  acceptance tests run the real frame function into an `egui::Context` with no
  window.
- Existing behaviour is preserved: selection and multi-selection, panel drag,
  side-handle resize, camera gestures, keyboard nudges, the PropertyManager,
  Save/Save As/Open, the startup screen, fullscreen, the drawer insets and the
  standard views.
- `cargo build`, `cargo test`, `cargo fmt --check`,
  `cargo clippy --all-targets --all-features -- -D warnings` and `cargo xtask`
  pass from the repository root.

## Non-goals

- New modelling features (merging panels, groups, rotation, expressions).
- Docking/undocking, floating panels, pop-out windows.
- A native macOS menu bar.
- A light theme.

## Verification

- `cargo test` — 238 tests: domain, engine, the ported state tests
  (`crates/pro100r-ui/src/app/shell.rs`), the headless acceptance suite
  (`crates/pro100r-ui/tests/app_ui.rs`), the startup and file flows, and the
  repository guards.
- `cargo xtask` — layering, toolkit isolation, theme contract.
- `cargo run -p pro100r` — the window opens; the startup screen creates and
  opens projects.
- `cargo run -p pro100r --example editor_preview` with `PRO100R_SHOT` — the
  workbench framebuffer; `docs/screenshots/` holds the captured states.
