# AGENTS.md

## Project

- This is a 3D CAD application for furniture, inspired by Pro100.
- The UI is built with Rust and **egui** (through `eframe`); see
  `docs/adr/0009-egui-front-end-and-components.md`. The workbench is a
  composition of components: menu bar, CommandManager ribbon, FeatureManager
  design tree, heads-up view card, viewport, status bar, plus the modal
  PropertyManager and the file dialogs.
- Treat **Panel** as the primary domain entity: a sheet piece of chipboard (ДСП) or MDF. Preserve panel identity and its material in domain models, serialization, selection, and editing flows.
- The workbench has three **modes** — Design (the editor), List (the parts list
  by stock) and Cutting (the sheet plan) — switched from the mode block at the
  ribbon's left. A mode is presentation state over one shared document; only
  Design edits it. See `docs/adr/0015-modes-are-workspaces-over-one-document.md`.

## Repository layout

```
Cargo.toml            workspace: crates/*, apps/*, xtask
crates/pro100r-core/  geometry, document, RenderScene/contacts, io, theme (no UI toolkit)
crates/pro100r-engine/ undo history, collision-aware movement (no UI toolkit)
crates/pro100r-gpu/   wgpu renderer: offscreen 3D viewport, depth, lines, textures
crates/pro100r-ui/    egui front end: app shell + components + ui_kit
apps/pro100r/         the native binary (eframe window); examples/editor_preview
xtask/                repository checks: crate layers, toolkit isolation, theme
```

## Commands

- `cargo run -p pro100r` — the application.
- `cargo run -p pro100r --example editor_preview` — the editor with a sample
  project; `PRO100R_PREVIEW=settings|menu|fullscreen|list|cutting|mode-menu`
  opens that state and
  `PRO100R_SHOT=/tmp/shot.png` writes the window framebuffer and exits.
- `cargo test` — all tests, including the headless UI acceptance suite.
- `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`.
- `cargo xtask` — layering and toolkit checks; also runs as
  `cargo test -p pro100r-xtask`.

## Contracts

- No crate below layer 5 may depend on a UI toolkit, directly or transitively
  (`xtask/src/layers.rs`). The domain stays headless.
- Colours come from `pro100r_core::theme::Tokens` only
  (`xtask/src/source.rs`); `ui_kit` unpacks them into egui colours.
- The visual language is `design.md`: the dark and light palettes, the type
  scale, component recipes, and the theme-switching contract. UI changes
  follow it.
- Every widget that a test or a person addresses is published by name into
  `ui_kit::registry`; components never paint their own chrome.

## Agent skills

### Issue tracker

Issues and specs are tracked as local Markdown under `.scratch/`. See `docs/agents/issue-tracker.md`.

### Domain docs

This is a single-context repository. See `docs/agents/domain.md`.
