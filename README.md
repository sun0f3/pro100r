# pro100r

**English** | [Русский](README.ru.md)

**An open-source, cross-platform alternative to Pro100 written in Rust** — a fast 3D CAD for designing cabinet furniture from sheet materials (chipboard, LDSP, MDF).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/editor-dark.webp">
  <source media="(prefers-color-scheme: light)" srcset="docs/screenshots/editor-light.webp">
  <img alt="pro100r editor interface" src="docs/screenshots/editor-dark.webp">
</picture>

## Why pro100r

Classic fast cabinet-design tools like Pro100 are Windows-only, closed-source, and proprietary. **pro100r** is built as a lightweight, fast, open-source native application with the same focus on rapid panel-based furniture assembly:

- **Cross-platform out of the box** — runs natively on **macOS**, **Linux** (Wayland and X11), and **Windows** with no Electron or web runtime overhead.
- **High performance** — pure **Rust**, hardware-accelerated 3D rendering via **wgpu** (Metal / Vulkan / DX12), and a responsive UI built with **egui**.
- **Panel-first domain model** — everything revolves around sheet panels with their dimensions, material, decor, and wood grain direction.
- **Open project format** — human-readable JSON serialization that works cleanly with Git and external tools.

## Features

### Three Workspaces Over One Document

The mode switcher on the left edge of the ribbon switches the entire workspace without copying the project or losing selection:

1. **Design** — 3D room and furniture viewport, CommandManager ribbon, FeatureManager design tree, Inspector / PropertyManager, and status bar.
2. **List** — parts list grouped by stock material, with quantities, total areas, and name filtering. Clicking a row selects the corresponding panels in the project.
3. **Cutting** — sheet cutting plan with configurable sheet format, blade kerf, and edge trim, reporting per-sheet utilization and any parts that do not fit.

### Fast Furniture Modeling

- **Collision-aware movement** — panels stop against neighboring parts and room walls, with optional contact visualization (selected panels, all panels, or off).
- **Quick cloning** — right-click during a drag to instantly clone a panel.
- **Auto-extend to neighbors (`R`)** — stretch a panel out to perpendicular neighboring panels or room walls.
- **Direct resizing and positioning** — corner and side resize handles plus precise keyboard nudges.
- **Groups and visibility** — group/ungroup panels, rename groups, and temporarily hide panels.
- **Views and rendering** — perspective and standard orthographic views (front, rear, top, bottom), shadows, solid colors, and procedural wood decors with grain running along the panel length.
- **Dark and light themes** — instant theme switching.
- **Full Undo / Redo history** — revert and replay geometry, property, and grouping edits.

## Quick Start

### Requirements

- **Rust** — toolchain version is pinned in [rust-toolchain.toml](rust-toolchain.toml) (`rustup` picks it up automatically).
- A GPU driver supporting Metal (macOS), Vulkan (Linux/Windows), or DirectX 12 (Windows).

### Build and Run

```bash
git clone https://github.com/sun0f3/pro100r.git
cd pro100r
cargo run -p pro100r
```

Launch the preview with a sample project:

```bash
cargo run -p pro100r --example editor_preview
```

Use `PRO100R_PREVIEW` to open a specific state directly (`settings`, `menu`, `fullscreen`, `list`, `cutting`, `mode-menu`), and `PRO100R_SHOT=/tmp/shot.png` to capture a window screenshot and exit.

## Architecture

The repository is organized as a Cargo workspace with strict crate layering. The domain and editing engine are completely headless (no UI toolkit dependencies), enforced automatically by `cargo xtask`.

```text
crates/
├── pro100r-core/    # Domain: geometry, panels, groups, collisions, parts list, cutting plan, JSON I/O, themes (headless)
├── pro100r-engine/  # Editing engine: commands, Undo/Redo history, collision-aware movement (headless)
├── pro100r-gpu/     # wgpu 3D renderer: scene, depth, lines, shadows, procedural textures
└── pro100r-ui/      # egui front end: app shell, Design / List / Cutting modes, widgets, and ui_kit
apps/
└── pro100r/         # Native cross-platform binary (eframe) and editor_preview example
xtask/               # Repository checks: crate layers, UI toolkit isolation, and theme token contracts
```

More on design decisions, terminology, and the visual system:

- [docs/adr/](docs/adr/) — Architecture Decision Records (ADRs)
- [GLOSSARY.md](GLOSSARY.md) — domain glossary
- [design.md](design.md) — design system and UI specification

## Development and Testing

```bash
# Run all tests, including the headless UI acceptance suite
cargo test

# Verify crate layers and architectural contracts
cargo xtask

# Formatting and linting
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
```

## Project Status

`pro100r` is in active early development. Architecture, file format, and tools are evolving — ideas, bug reports, and pull requests are welcome.
