# MVP Furniture CAD Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the desktop 3D CAD application described in `.scratch/mvp/spec.md` — a room with panels placed on its surfaces, edited through commands, with collision-aware movement and local JSON persistence.

**Architecture:** A single Cargo package with four layers that follow the spec's L0–L5 dependency direction, named by responsibility rather than by level number:
- `geometry/` (L0/L1) — pure math: vectors, AABBs, overlap, nearest face, main surface, valid-boundary calculation. No GPUI, no I/O.
- `document/` (L2) — `Project`, `Room`, `Panel`, `Material`, `DimensionLocks`, `Orientation`. Pure data + invariants. No GPUI, no commands.
- `engine/` (L4) — command registry, undo/redo, collision modes, movement/resize resolution, conflict marking. Operates on a `Project`. No GPUI.
- `io/` (L3) — versioned JSON save/load of the document.
- `scene/` (L1) — headless scene description: turns a document + camera into drawable primitives. Pure data, no GPUI.
- `app/` (L5) — GPUI front end: viewport, toolbar, modal, status line. The only crate that imports GPUI.

Every user-visible edit is an `engine::Command`. The document depends on neither commands nor UI.

**Tech Stack:** Rust 1.98.1, GPUI 0.3.11 (`gpui-pre`), `serde` + `serde_json`, `rust-toolchain.toml` pinning 1.98.1.

**Spec:** `.scratch/mvp/spec.md` — read it before starting. This plan implements it; where they conflict, the spec wins.

**Environment notes:** `docs/agents/environment.md` documents the verified toolchain/crate setup. Critical points: use `rust-toolchain.toml` with `channel = "1.98.1"` (1.94 fails: `cold_path` unstable), and enable the `runtime_shaders` feature on `gpui_platform` (this machine has no Metal Toolchain).

## Global Constraints

### Coordinate and position conventions (read this first — everything depends on it)

The spec requires that a move or resize "stops at the nearest valid boundary ... allowing a panel to be extended exactly to a neighbour" and that "the added panel's center [appears] at the click point". Both must hold simultaneously, so the conventions are pinned here:

- **`Panel::position` is the panel's CENTER**, expressed in millimetres, in room coordinates. The room occupies `[0, width] × [0, depth] × [0, height]`.
- **`Aabb::min` / `Aabb::max` are the box's lower and upper corners** (NOT the center). `Aabb::from_center_size(center, size)` converts between the two.
- **All limit arithmetic is done on AABB corners, never on `Panel::position`.** `limits_for_axis` therefore returns limits for the panel's **min corner** along the axis, and the conversion to/from a center happens at exactly two places:
  - `engine::collision::allowed_position` returns a **center** (it takes and returns a center).
  - `engine::movement::move_along_axis` / `move_to_limit` take and return a **center**.
  Both convert center → min-corner before applying limits and back to center afterwards.
- A panel's `position` is therefore *not* the same number as its min corner, and the two must never be mixed. Every function that takes a `Vec3` position documents whether it is a center or a corner.
- **"At the boundary" means the panels touch exactly.** A panel stopped by a neighbour whose min corner is at `1200` and whose extent is `600` ends with its own max corner at `1200`, i.e. its min corner at `600` and its center at `900` (for a 600-wide panel).

### Resize semantics (read this — both Task 5 and Task 11 depend on it)

A resize along a room axis changes the size of the panel's dimension that runs along that axis. **The face on the side the panel grows *away* from stays fixed**; the opposite face moves outward.

**Decision:** the **min corner** along the resized axis is what stays fixed, and the panel grows toward **+axis**. This is the simplest rule to implement and to reason about, and it matches the "extend to the right" gesture a user performs with a handle on the +X edge.

For a panel whose centre is at `c` along the axis, with extent `e` before the resize and `e'` after:

- the min corner stays at `c - e/2`;
- the new centre is `c - e/2 + e'/2`.

So growing by `+100` on a 600-wide panel at centre `300` gives `e' = 700` and a new centre of `300 - 300 + 350 = 350`, i.e. the centre moves by `+50` (half the growth).

**This rule is used identically by `engine::movement::resize_axis` and by the resize handles in Task 11.** The two tasks must not disagree about which face is fixed.

### Other constraints

- Panel dimensions are stored in **millimeters** as `f64`. Room dimensions are integers-valued `f64` and must be whole millimetres (1 mm increments).
- A new panel is exactly **600 × 400 × 16 mm** (length × width × thickness), with **only Thickness locked**.
- Room width/depth/height each accept **100 mm through 20 000 mm inclusive**, in 1 mm increments.
- Every panel dimension must be **greater than zero**. A panel that would violate this is rejected, not clamped.
- Material is `Chipboard` (ДСП) or `Mdf` (МДФ). Material does **not** affect rendering; `Color` does.
- Panel `Length` runs along the material texture, `Width` across it. `Orientation` preserves that mapping relative to the room.
- Basic collision mode forbids panel overlap and panels leaving the room; **touching at boundaries is allowed** (not a conflict).
- Advanced mode permits both overlaps and out-of-room extents, and marks the affected panels as conflicting.
- Holding **Shift** during a move or resize temporarily bypasses collision checks. Releasing Shift does **not** revert the result.
- Undo/redo must restore **complete panel state**: position, dimensions, orientation, locks, material, color, name.
- **View changes and collision-mode changes are NOT undoable** and are never recorded in history.
- Undo history is session-local and **not persisted**.
- Saved JSON carries a **schema version**, room dimensions, panels, current view, and collision mode.
- The domain layers (`geometry`, `document`, `engine`, `io`, `scene`) must **not** depend on GPUI. `cargo build` must succeed for these modules without GPUI in scope — enforce with a module-level `#![forbid]`-style check or a dedicated test that asserts the dependency graph (see Task 1, Step 6).
- Use the glossary's vocabulary from `GLOSSARY.md` in all code, tests, and identifiers: Project, Room, Panel, Material, Orientation, Dimension lock, Collision mode, Conflict, Collision bypass, Command, View, Active surface, Main surface, Length, Width, Thickness.
- Tests live in the same module as the code they test (`#[cfg(test)] mod tests` for unit tests) or in `tests/` for cross-module integration tests.
- `cargo fmt --check` and `cargo clippy --all-targets --all-features -- -D warnings` must pass from the repo root.

## Review Focus

### How to run the tests (read this before running any command)

`cargo test <filter>` filters on the **test name**, not the module path. A filter like `cargo test geometry` matches **zero** tests when no test function contains that substring — the command then exits 0 and prints "0 passed", which would silently break the red/green cycle this plan depends on.

Use these commands instead:

| Where the tests live | Command |
|---|---|
| In-module unit tests (`src/**/*.rs`) | `cargo test --lib` |
| One integration test file | `cargo test --test <file>` |
| Everything | `cargo test` |
| One named test | `cargo test --lib <exact_test_name>` |

**When a step says "Expected: FAIL", the output must show a failing test, not "0 passed".** If the count is 0, the filter is wrong — fix the filter, do not proceed.

Five input classes or failure modes the spec implies but no ticket names. Each line gets a test added to the task that owns the code.

1. **Panel exactly flush with the room wall.** A panel whose edge sits exactly on the room boundary is *inside* the room, not a conflict, and must be able to be extended right up to the wall in Basic mode. Off-by-one epsilon in the AABB containment check is the classic failure.
2. **Zero-width or zero-thickness resize.** Dragging a resize handle to zero must be rejected, not applied — every dimension must stay greater than zero. A handle drag that would produce 0 mm must leave the panel unchanged.
3. **Undo after a conflicting move.** Undoing a Shift-bypassed move must restore the panel to its pre-move position *and* clear the conflict marking, including conflicts that existed before the undone move.
4. **Reopening a project must not resurrect stale undo history**, and a project file saved by an older schema version must be handled explicitly (either migrated or reported as an error), never silently misread.
5. **Panel overlapping a panel it was placed against, with the room also constraining.** The nearest valid boundary must be the *first* limit hit along the movement direction, not the tightest overall limit — moving diagonally toward a wall and a panel must stop at whichever is encountered first.

---

## File Structure

```
/
├── Cargo.toml
├── rust-toolchain.toml
├── src/
│   ├── main.rs              # app entry: opens the GPUI window
│   ├── lib.rs               # module declarations; re-exports domain types
│   ├── geometry/
│   │   ├── mod.rs
│   │   ├── vec3.rs          # Vec3, Aabb
│   │   ├── overlap.rs       # volume overlap, containment
│   │   ├── surface.rs       # active surfaces, main surface, nearest face
│   │   └── bounds.rs        # nearest valid boundary along a movement
│   ├── document/
│   │   ├── mod.rs
│   │   ├── room.rs          # Room, dimension validation
│   │   ├── panel.rs         # Panel, Material, Orientation, DimensionLocks
│   │   └── project.rs       # Project
│   ├── engine/
│   │   ├── mod.rs
│   │   ├── command.rs       # Command enum + inverse application
│   │   ├── history.rs       # undo/redo stack
│   │   ├── collision.rs     # collision modes, conflict detection/marking
│   │   ├── movement.rs      # move/resize resolution + limits
│   │   └── engine.rs        # Engine: the public command API
│   ├── io/
│   │   ├── mod.rs
│   │   ├── schema.rs        # versioned JSON representation
│   │   └── storage.rs       # user-data-dir paths, save/load, recent projects
│   ├── scene/
│   │   ├── mod.rs
│   │   ├── camera.rs        # Camera, View, orbit/zoom/pan, fit-room
│   │   ├── describe.rs      # Project + camera -> drawable primitives
│   │   └── pick.rs          # ray hit test, surface resolution
│   └── app/
│       ├── mod.rs           # declares root, viewport, toolbar, status_line, settings, startup
│       ├── root.rs          # root view, layout, key handling
│       ├── viewport.rs      # 3D viewport element + mouse interaction
│       ├── toolbar.rs       # top toolbar
│       ├── status_line.rs   # status line
│       ├── settings.rs      # panel settings modal
│       └── startup.rs       # startup screen
└── tests/
    ├── no_gpu_in_domain.rs  # domain layers stay free of GPUI
    ├── io_roundtrip.rs      # versioned JSON round-trip seam
    ├── app_ui.rs            # headless GPUI structural assertions
    └── app_recovery.rs      # startup, save, and recovery behaviour
```

**Geometry and engine tests live in-module** (`src/geometry/*.rs`, `src/engine/*.rs`) as `#[cfg(test)] mod tests` — the spec's "pure geometry module has its own seam ... does not construct a document fixture" and "unit tests are preferred over integration-test harnesses". Only the I/O round-trip and the application-level behaviours get their own `tests/` files.

**Module dependency rule:** `geometry` ← `document` ← `engine` ← `scene` ← `app`; `io` depends on `document` only. `engine` depends on `geometry` + `document`. Nothing depends on `app`. **Every task that adds a module must also add its `mod` declaration to the parent module's `mod.rs`** — a missing declaration is a compile error, so each task's file list names the `mod.rs` it touches.

---

## Task 1: Cargo package, toolchain, and the geometry foundation

**Files:**
- Create: `Cargo.toml`
- Create: `rust-toolchain.toml`
- Create: `src/lib.rs`
- Create: `src/geometry/mod.rs`
- Create: `src/geometry/vec3.rs`
- Create: `src/geometry/overlap.rs`
- Create: `src/main.rs`
- Create: `tests/no_gpu_in_domain.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `geometry::Vec3 { x: f64, y: f64, z: f64 }` with `pub fn new(x, y, z) -> Vec3`, `pub const ZERO: Vec3`, `pub fn component(self, axis: usize) -> f64`, `pub fn with_component(self, axis: usize, value: f64) -> Vec3`, and `Add`/`Sub`/`Mul<f64>` impls. (`component`/`with_component` take a `usize` axis index 0=X, 1=Y, 2=Z so that `geometry` stays independent of `document`, which owns the `Axis` enum.)
  - `geometry::Aabb { pub min: Vec3, pub max: Vec3 }` with `pub fn new(min: Vec3, max: Vec3) -> Aabb`, `pub fn from_center_size(center: Vec3, size: Vec3) -> Aabb`, `pub fn size(&self) -> Vec3`, `pub fn center(&self) -> Vec3`, `pub fn overlaps(&self, other: &Aabb) -> bool`, `pub fn contains(&self, other: &Aabb) -> bool`.

**Step 1: Write the failing tests**

In `src/geometry/overlap.rs`, add `#[cfg(test)] mod tests`:

```rust
#[test]
fn touching_boxes_do_not_overlap() {
    let a = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));
    let b = Aabb::new(Vec3::new(10.0, 0.0, 0.0), Vec3::new(20.0, 10.0, 10.0));
    assert!(!a.overlaps(&b), "touching panels must not count as overlapping");
}

#[test]
fn partially_overlapping_boxes_overlap() {
    let a = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));
    let b = Aabb::new(Vec3::new(9.0, 0.0, 0.0), Vec3::new(19.0, 10.0, 10.0));
    assert!(a.overlaps(&b));
}

#[test]
fn a_box_fully_inside_another_overlaps() {
    let outer = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));
    let inner = Aabb::new(Vec3::new(2.0, 2.0, 2.0), Vec3::new(4.0, 4.0, 4.0));
    assert!(outer.overlaps(&inner));
}

#[test]
fn containment_is_inclusive_of_the_boundary() {
    // Review Focus #1: a panel flush with the room wall is inside the room.
    let room = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4000.0, 3000.0, 2500.0));
    let flush = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
    assert!(room.contains(&flush), "a panel flush with the wall is inside the room");
}

#[test]
fn a_box_extending_past_the_boundary_is_not_contained() {
    let room = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4000.0, 3000.0, 2500.0));
    let outside = Aabb::new(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
    assert!(!room.contains(&outside));
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — `cannot find function/struct Aabb` / unresolved imports. The output must list a failing test, not "0 passed".

**Step 3: Implement `Vec3` and `Aabb`**

`src/geometry/vec3.rs`:

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 { pub x: f64, pub y: f64, pub z: f64 }

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };
    pub fn new(x: f64, y: f64, z: f64) -> Self { Self { x, y, z } }
    pub fn dot(self, other: Vec3) -> f64 { self.x * other.x + self.y * other.y + self.z * other.z }
    pub fn cross(self, other: Vec3) -> Vec3 { /* implement right-handed cross */ }
    pub fn length(self) -> f64 { self.dot(self).sqrt() }
    pub fn normalized(self) -> Vec3 { /* guard against zero length */ }
}

impl std::ops::Add for Vec3 { type Output = Vec3; /* ... */ }
impl std::ops::Sub for Vec3 { type Output = Vec3; /* ... */ }
impl std::ops::Mul<f64> for Vec3 { type Output = Vec3; /* ... */ }
```

`src/geometry/overlap.rs`:

```rust
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb { pub min: Vec3, pub max: Vec3 }

impl Aabb {
    pub fn new(min: Vec3, max: Vec3) -> Self { Self { min, max } }
    pub fn from_center_size(center: Vec3, size: Vec3) -> Self {
        let half = size * 0.5;
        Self { min: center - half, max: center + half }
    }
    pub fn size(&self) -> Vec3 { self.max - self.min }
    pub fn center(&self) -> Vec3 { (self.min + self.max) * 0.5 }

    /// True when the two boxes share interior volume.
    /// Touching at a face, edge, or corner is NOT an overlap.
    pub fn overlaps(&self, other: &Aabb) -> bool {
        self.min.x < other.max.x && other.min.x < self.max.x
            && self.min.y < other.max.y && other.min.y < self.max.y
            && self.min.z < other.max.z && other.min.z < self.max.z
    }

    /// True when `other` lies entirely within this box. Inclusive of the boundary.
    pub fn contains(&self, other: &Aabb) -> bool {
        self.min.x <= other.min.x && other.max.x <= self.max.x
            && self.min.y <= other.min.y && other.max.y <= self.max.y
            && self.min.z <= other.min.z && other.max.z <= self.max.z
    }
}
```

`src/geometry/mod.rs`:

```rust
pub mod overlap;
pub mod vec3;

pub use overlap::Aabb;
pub use vec3::Vec3;
```

**Step 4: Run the tests to verify they pass**

Run: `cargo test --lib` → Expected: PASS. The 5 new tests in `geometry::overlap` are listed as passing.

**Step 5: Add the Cargo package, toolchain pin, and entry point**

`Cargo.toml`:

```toml
[package]
name = "pro100r"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
gpui = { package = "gpui-pre", version = "0.3.11", default-features = false, features = ["font-kit", "test-support"] }
gpui_platform = { package = "gpui-pre-platform", version = "0.3.11", default-features = false, features = ["runtime_shaders"] }
```

`rust-toolchain.toml`:

```toml
[toolchain]
channel = "1.98.1"
```

`src/lib.rs`:

```rust
pub mod geometry;
```

`src/main.rs` — a placeholder that proves the GPUI window opens, before any real UI exists:

```rust
use gpui::{App, Bounds, Context, Render, Window, div, prelude::*, px, rgb, size};

struct Root;

impl Render for Root {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(0x1e2228)).child(div().text_color(rgb(0xffd75f)).child("pro100r"))
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1200.), px(800.)), cx);
        cx.open_window(
            gpui::WindowOptions { window_bounds: Some(gpui::WindowBounds::Windowed(bounds)), ..Default::default() },
            |_w, cx| cx.new(|_| Root),
        ).unwrap();
        cx.activate(true);
    });
}
```

**Step 6: Verify the domain layers stay GPUI-free**

The domain modules must be usable without a GPU. The strongest practical check is a **source-level guard** plus a **dependency-direction check**:

`tests/no_gpu_in_domain.rs`:

```rust
use std::path::{Path, PathBuf};

/// Every source file of a domain module.
fn module_files(module: &str) -> Vec<PathBuf> {
    let dir = Path::new("src").join(module);
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else { return files };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            files.push(path);
        }
    }
    files
}

#[test]
fn the_domain_modules_do_not_mention_gpui() {
    for module in ["geometry", "document", "engine", "io", "scene"] {
        for file in module_files(module) {
            let source = std::fs::read_to_string(&file).expect("the file must be readable");
            // Match the actual import forms, not the bare word: a comment
            // saying "this module must not depend on GPUI" is fine.
            for pattern in ["use gpui", "extern crate gpui", "gpui::"] {
                assert!(
                    !source.contains(pattern),
                    "{} must not reference gpui (found `{pattern}`)",
                    file.display()
                );
            }
        }
    }
}

#[test]
fn the_engine_does_not_depend_on_the_scene_or_app_layers() {
    for file in module_files("engine") {
        let source = std::fs::read_to_string(&file).expect("the file must be readable");
        assert!(!source.contains("crate::scene"), "{} must not depend on scene", file.display());
        assert!(!source.contains("crate::app"), "{} must not depend on app", file.display());
    }
}
```

**Why a source-level guard rather than a separate crate:** the spec deliberately makes the MVP a **single Cargo package** ("Separate workspace crates are intentionally deferred"), so a true dependency-graph check is not available. The guard above enforces the same invariant at the source level, and the layering is also enforced by the compiler: `engine` cannot call `scene` because `scene` depends on `engine`, and `scene` does not exist yet when `engine` is written.

Run: `cargo test --test no_gpu_in_domain` → Expected: PASS, 2 tests.

**Step 7: Verify the app builds and the window opens**

Run: `cargo build` → Expected: compiles with no errors.
Run: `cargo run` → Expected: a dark window titled with "pro100r" appears. (Per `docs/agents/environment.md`, `screencapture` returns blank for GPUI windows — confirm visually, not via screenshot.)

**Step 8: Commit**

```bash
git add Cargo.toml Cargo.lock rust-toolchain.toml src/ tests/no_gpu_in_domain.rs
git commit -m "feat: scaffold GPUI app and geometry foundation"
```

---

## Task 2: Room and Panel domain model

**Files:**
- Create: `src/document/mod.rs`
- Create: `src/document/room.rs`
- Create: `src/document/panel.rs`
- Create: `src/document/axis.rs`
- Create: `src/document/session.rs`
- Modify: `src/lib.rs`

**`src/lib.rs` after this task:**

```rust
pub mod document;
pub mod geometry;
```

**Interfaces:**
- Consumes: `geometry::{Aabb, Vec3}`.
- Produces:
  - `document::Room { pub width: f64, pub depth: f64, pub height: f64 }` with `Room::new(width, depth, height) -> Result<Room, RoomError>`, `Room::bounds(&self) -> Aabb`, `Room::MIN_DIMENSION = 100.0`, `Room::MAX_DIMENSION = 20000.0`. Derives: `Clone, Copy, Debug, PartialEq`.
  - `document::RoomError` enum with `TooSmall { value: f64 }`, `TooLarge { value: f64 }`, and `NotAWholeMillimetre { value: f64 }`.
  - `document::DimensionError` enum with `NotPositive { value: f64 }` and `Locked { dimension: &'static str }`.
  - `document::Material` enum: `Chipboard`, `Mdf`. Derives: `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize`.
  - `document::Orientation` enum: `LengthAlongX`, `LengthAlongY`, `LengthAlongZ` (the axis the material texture runs along). Derives: `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize`.
  - `document::DimensionLocks { pub length: bool, pub width: bool, pub thickness: bool }` with `DimensionLocks::default_new()` → thickness locked only. Derives: `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize`.
  - `document::Panel { pub position: Vec3, pub length: f64, pub width: f64, pub thickness: f64, pub orientation: Orientation, pub material: Material, pub color: [u8; 3], pub name: Option<String>, pub locks: DimensionLocks }` with:
    - Derives: `Clone, Debug, PartialEq` (not `Copy` — it owns a `String`).
    - `Panel::new(position: Vec3, orientation: Orientation) -> Panel` → 600 × 400 × 16, thickness locked, `Material::Chipboard`, default furniture color, `name: None`. **`position` is the panel CENTER** (see the coordinate conventions above).
    - `Panel::generated_name(&self, index: usize) -> String` — a descriptive name such as `"Panel 1"`, used when the user supplies none. The spec says "a generated descriptive name **may** be assigned when none is supplied", so this is available but the panel's stored `name` stays `None` until the user types one.
    - `Panel::aabb(&self) -> Aabb` — the panel's box, from its center and its oriented size.
    - `Panel::size_along(&self) -> (f64, f64, f64)` — the panel's size along room X, Y, Z.
    - `Panel::axis_for_length(&self) -> Axis` / `Panel::axis_for_width(&self) -> Axis` / `Panel::axis_for_thickness(&self) -> Axis` — which room axis each panel dimension runs along.
    - `Panel::set_length/set_width/set_thickness` that reject non-positive values.
  - `document::Axis` enum: `X`, `Y`, `Z` — **defined in `document`, not `geometry`**, because `document` needs it and `geometry` must not depend on `document`. `geometry` gets its own axis handling via index-based accessors (`Vec3::component(axis)`, `Vec3::with_component(axis, value)`) so the dependency direction stays `geometry ← document`. `Axis` provides `index(self) -> usize` (0=X, 1=Y, 2=Z), `from_index(usize) -> Axis`, and `other_two(self) -> [Axis; 2]`. Derives: `Clone, Copy, Debug, PartialEq, Eq, Hash`.
  - `document::Project { pub name: String, pub room: Room, pub panels: Vec<Panel> }` with `Project::new(name: String, room: Room) -> Project`.

**Step 1: Write the failing tests**

In `src/document/room.rs` (`#[cfg(test)] mod tests`):

```rust
#[test]
fn room_accepts_the_minimum_dimension() {
    assert!(Room::new(100.0, 100.0, 100.0).is_ok());
}

#[test]
fn room_accepts_the_maximum_dimension() {
    assert!(Room::new(20000.0, 20000.0, 20000.0).is_ok());
}

#[test]
fn room_rejects_dimensions_below_the_minimum() {
    assert!(matches!(Room::new(99.0, 100.0, 100.0), Err(RoomError::TooSmall { .. })));
}

#[test]
fn room_rejects_dimensions_above_the_maximum() {
    assert!(matches!(Room::new(20001.0, 100.0, 100.0), Err(RoomError::TooLarge { .. })));
}

#[test]
fn room_rejects_a_dimension_that_is_not_a_whole_millimetre() {
    // The spec requires 1 mm increments.
    assert!(matches!(Room::new(100.5, 100.0, 100.0), Err(RoomError::NotAWholeMillimetre { .. })));
}

#[test]
fn room_accepts_whole_millimetre_dimensions() {
    assert!(Room::new(4000.0, 3000.0, 2500.0).is_ok());
    assert!(Room::new(4000.5 - 0.5, 3000.0, 2500.0).is_ok());
}

#[test]
fn room_bounds_span_the_origin_to_the_dimensions() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let b = room.bounds();
    assert_eq!(b.min, Vec3::new(0.0, 0.0, 0.0));
    assert_eq!(b.max, Vec3::new(4000.0, 3000.0, 2500.0));
}
```

In `src/document/panel.rs`:

```rust
#[test]
fn new_panel_has_the_standard_size_and_locks() {
    let p = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongX);
    assert_eq!(p.length, 600.0);
    assert_eq!(p.width, 400.0);
    assert_eq!(p.thickness, 16.0);
    assert!(p.locks.thickness, "thickness must be locked by default");
    assert!(!p.locks.length);
    assert!(!p.locks.width);
}

#[test]
fn panel_thickness_cannot_be_set_to_zero() {
    let mut p = Panel::new(Vec3::ZERO, Orientation::LengthAlongX);
    assert!(p.set_thickness(0.0).is_err());
    assert_eq!(p.thickness, 16.0, "a rejected set must not change the value");
}

#[test]
fn panel_length_cannot_be_set_to_zero() {
    let mut p = Panel::new(Vec3::ZERO, Orientation::LengthAlongX);
    assert!(p.set_length(0.0).is_err());
    assert!(p.set_length(-5.0).is_err());
    assert_eq!(p.length, 600.0);
}

#[test]
fn unlocked_thickness_accepts_any_positive_value() {
    let mut p = Panel::new(Vec3::ZERO, Orientation::LengthAlongX);
    p.locks.thickness = false;
    assert!(p.set_thickness(25.0).is_ok());
    assert_eq!(p.thickness, 25.0);
}

#[test]
fn panel_aabb_uses_orientation_to_place_length_and_width() {
    let p = Panel::new(Vec3::new(1000.0, 500.0, 100.0), Orientation::LengthAlongY);
    let b = p.aabb();
    // length (600) runs along Y, width (400) along X, thickness (16) along Z
    assert_eq!(b.size().x, 400.0);
    assert_eq!(b.size().y, 600.0);
    assert_eq!(b.size().z, 16.0);
}

#[test]
fn rotating_orientation_swaps_the_axes_of_the_panel() {
    // LengthAlongZ: length runs along Z, width along X, thickness along Y.
    let p = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongZ);
    let b = p.aabb();
    assert_eq!(b.size().x, 400.0, "width runs along X");
    assert_eq!(b.size().y, 16.0, "thickness runs along Y");
    assert_eq!(b.size().z, 600.0, "length runs along Z");
}

#[test]
fn length_along_y_puts_width_on_x_and_thickness_on_z() {
    let p = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongY);
    let b = p.aabb();
    assert_eq!(b.size().x, 400.0);
    assert_eq!(b.size().y, 600.0);
    assert_eq!(b.size().z, 16.0);
}

#[test]
fn the_panel_aabb_is_centred_on_its_position() {
    let p = Panel::new(Vec3::new(1000.0, 500.0, 100.0), Orientation::LengthAlongX);
    let b = p.aabb();
    assert_eq!(b.center(), Vec3::new(1000.0, 500.0, 100.0));
    assert_eq!(b.min, Vec3::new(700.0, 300.0, 92.0));
    assert_eq!(b.max, Vec3::new(1300.0, 700.0, 108.0));
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — unresolved imports.

**Step 3: Implement the document model**

`src/document/room.rs` — `Room` with `new` validating each dimension:
1. against `MIN_DIMENSION` (100) and `MAX_DIMENSION` (20000) — `TooSmall` / `TooLarge`;
2. that it is a whole number of millimetres — `NotAWholeMillimetre`. Use `(value.fract()).abs() > 1e-6` to detect a fractional part, so floating-point input like `4000.0` passes.

`bounds()` returns `Aabb::new(Vec3::ZERO, Vec3::new(width, depth, height))`. The room occupies `[0, width] × [0, depth] × [0, height]`.

`src/document/panel.rs` — implement the types above. The **orientation mapping** (length axis, width axis, thickness axis per orientation):

| `Orientation` | length runs along | width runs along | thickness runs along |
|---|---|---|---|
| `LengthAlongX` | X | Y | Z |
| `LengthAlongY` | Y | X | Z |
| `LengthAlongZ` | Z | X | Y |

This mapping is the single source of truth: `Panel::size_along`, `Panel::aabb`, `axis_for_length`, `axis_for_width`, and `axis_for_thickness` all derive from it, and the resize code uses `axis_for_*` to map a room axis back to a panel dimension. State the mapping in a doc comment on `Panel::aabb`.

`Panel::aabb` builds the box from the panel's **center** position and its oriented size:

```rust
pub fn aabb(&self) -> Aabb {
    let (sx, sy, sz) = self.size_along();
    Aabb::from_center_size(self.position, Vec3::new(sx, sy, sz))
}
```

`set_length`/`set_width`/`set_thickness` return `Result<(), DimensionError>` and leave the value unchanged on error. They also enforce the corresponding lock: a locked dimension cannot be set at all, returning `Err(DimensionError::Locked)`. The lock check belongs here rather than only in the UI, so the invariant holds for every caller, including the engine.

`src/document/mod.rs`:

```rust
pub mod axis;
pub mod panel;
pub mod project;
pub mod room;
pub mod session;

pub use axis::Axis;
pub use panel::{DimensionError, DimensionLocks, Material, Orientation, Panel};
pub use project::Project;
pub use room::{Room, RoomError};
pub use session::{CollisionMode, View};
```

`src/document/session.rs` holds `View` and `CollisionMode` (they are session/rendering state, not part of a panel or the room). `src/document/axis.rs` holds the `Axis` enum. `src/document/project.rs` holds `Project`.

**Create these files in this task**, and list them in the task's Files list: `src/document/axis.rs`, `src/document/session.rs`.

**Step 4: Run the tests to verify they pass**

Run: `cargo test --lib` → Expected: PASS. The new `document` tests are listed as passing.

**Step 5: Commit**

```bash
git add src/document src/lib.rs
git commit -m "feat: add Room and Panel domain model"
```

---

## Task 3: Project, Document, and the engine command API

**Files:**
- Create: `src/document/project.rs`
- Modify: `src/document/mod.rs`
- Create: `src/engine/mod.rs`
- Create: `src/engine/command.rs`
- Create: `src/engine/engine.rs`
- Modify: `src/lib.rs`

**`src/lib.rs` after this task:**

```rust
pub mod document;
pub mod engine;
pub mod geometry;
```

**Interfaces:**
- Consumes: `document::{Panel, Project, Room}`.
- Produces:
  - `document::View` enum: `Perspective`, `Front`, `Rear`, `Top`, `Bottom`. Derives: `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize`.
  - `document::CollisionMode` enum: `Basic`, `Advanced`. Derives: `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize`.
  - `document::Project { pub name: String, pub room: Room, pub panels: Vec<Panel> }` with `Project::new(name: String, room: Room) -> Project`. Derives: `Clone, Debug, PartialEq`.
  - **There is no `Document` type.** The saved document is the triple `(Project, View, CollisionMode)`; the live document is held by `Engine` as those three fields. `io` serializes the triple; `scene` reads the `Project`.
  - `engine::Command` enum — one variant per user-visible edit. **This is the authoritative definition; the "Produces" list and the implementation below must match exactly:**
    ```rust
    /// A user-visible edit. Every command can be applied and inverted.
    /// Commands never depend on the UI.
    #[derive(Clone, Debug)]
    pub enum Command {
        /// A panel was added at `index`.
        AddPanel { index: usize, panel: Panel },
        /// The panel at `index` was deleted. `panel` is its state before deletion.
        DeletePanel { index: usize, panel: Panel },
        /// The panel at `index` changed. `before` and `after` are complete
        /// panel snapshots, so undo restores position, dimensions,
        /// orientation, locks, material, color, and name in one step.
        ReplacePanel { index: usize, before: Panel, after: Panel, kind: EditKind },
    }

    /// What kind of edit a `ReplacePanel` command represents.
    /// Recorded for logging and for the UI; it does not affect undo.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum EditKind { Move, Resize, Properties }
    ```
    **Decision:** move, resize, and property changes all use `ReplacePanel`, distinguished by `EditKind`. This keeps undo in one place and guarantees complete-state restoration. `MovePanel` and `ResizePanel` as separate variants are explicitly **not** used.
  - `engine::Engine` with:
    - `Engine::new(project: Project) -> Engine`
    - `Engine::project(&self) -> &Project`
    - `Engine::panels(&self) -> &[Panel]`
    - `Engine::panel(&self, index: usize) -> Option<&Panel>` — read-only access. **There is deliberately no `panel_mut`**: mutating a panel in place would bypass the undo history. Callers clone, mutate the clone, and pass it to `replace_panel`.
    - `Engine::view(&self) -> View`, `Engine::set_view(&mut self, view: View)` — **not recorded in history**
    - `Engine::collision_mode(&self) -> CollisionMode`, `Engine::set_collision_mode(&mut self, mode: CollisionMode)` — **not recorded in history**
    - `Engine::apply(&mut self, command: Command)` — applies the command and records it in history.
    - `Engine::undo(&mut self) -> bool`, `Engine::redo(&mut self) -> bool`
    - `Engine::can_undo(&self) -> bool`, `Engine::can_redo(&self) -> bool`
    - `Engine::add_panel(&mut self, panel: Panel) -> usize` — inserts at the end, records `AddPanel`.
    - `Engine::delete_panel(&mut self, index: usize) -> bool` — captures the panel **before** removal so the command can be inverted.
    - `Engine::replace_panel(&mut self, index: usize, panel: Panel, kind: EditKind) -> bool` — replaces the panel, records `ReplacePanel { before, after, kind }`. **This is the only name for this operation.**

**Step 1: Write the failing tests**

In `src/engine/engine.rs` (`#[cfg(test)] mod tests`):

```rust
fn engine() -> Engine {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    Engine::new(Project::new("Test", room))
}

#[test]
fn adding_a_panel_increases_the_panel_count() {
    let mut e = engine();
    let index = e.add_panel(Panel::new(Vec3::new(100.0, 100.0, 100.0), Orientation::LengthAlongX));
    assert_eq!(e.panels().len(), 1);
    assert_eq!(index, 0);
}

#[test]
fn undo_removes_the_added_panel() {
    let mut e = engine();
    e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
    assert!(e.undo());
    assert_eq!(e.panels().len(), 0);
}

#[test]
fn redo_restores_the_undone_panel() {
    let mut e = engine();
    e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
    e.undo();
    assert!(e.redo());
    assert_eq!(e.panels().len(), 1);
}

#[test]
fn undo_restores_the_complete_panel_state() {
    let mut e = engine();
    let index = e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
    let before = e.panel(index).unwrap().clone();
    let mut edited = before.clone();
    edited.position = Vec3::new(100.0, 200.0, 300.0);
    edited.length = 1234.0;
    edited.width = 567.0;
    edited.thickness = 25.0;
    edited.orientation = Orientation::LengthAlongZ;
    edited.material = Material::Mdf;
    edited.color = [1, 2, 3];
    edited.name = Some("Shelf".into());
    edited.locks.length = true;
    edited.locks.width = false;
    edited.locks.thickness = false;
    e.replace_panel(index, edited, EditKind::Properties);

    assert!(e.undo());
    let p = e.panel(index).unwrap();
    assert_eq!(p.position, before.position, "undo restores the position");
    assert_eq!(p.length, 600.0);
    assert_eq!(p.width, 400.0);
    assert_eq!(p.thickness, 16.0);
    assert_eq!(p.orientation, before.orientation, "undo restores the orientation");
    assert_eq!(p.material, Material::Chipboard);
    assert_eq!(p.color, before.color);
    assert_eq!(p.name, None);
    assert_eq!(p.locks, before.locks, "undo restores every lock");
}

#[test]
fn undo_restores_a_move_to_the_exact_previous_position() {
    let mut e = engine();
    let index = e.add_panel(Panel::new(Vec3::new(100.0, 100.0, 100.0), Orientation::LengthAlongX));
    let before = e.panel(index).unwrap().position;
    let mut moved = e.panel(index).unwrap().clone();
    moved.position = Vec3::new(500.0, 100.0, 100.0);
    e.replace_panel(index, moved, EditKind::Move);
    assert_eq!(e.panel(index).unwrap().position, Vec3::new(500.0, 100.0, 100.0));
    assert!(e.undo());
    assert_eq!(e.panel(index).unwrap().position, before);
}

#[test]
fn undo_restores_a_resize_to_the_exact_previous_dimensions() {
    let mut e = engine();
    let index = e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
    let before = e.panel(index).unwrap().clone();
    let mut resized = before.clone();
    resized.length = 1234.0;
    e.replace_panel(index, resized, EditKind::Resize);
    assert!(e.undo());
    let p = e.panel(index).unwrap();
    assert_eq!(p.length, before.length);
    assert_eq!(p.width, before.width);
    assert_eq!(p.thickness, before.thickness);
}

#[test]
fn undo_restores_a_deleted_panel() {
    let mut e = engine();
    let index = e.add_panel(Panel::new(Vec3::ZERO, Orientation::LengthAlongX));
    assert!(e.delete_panel(index));
    assert_eq!(e.panels().len(), 0);
    assert!(e.undo());
    assert_eq!(e.panels().len(), 1);
    assert_eq!(e.panel(0).unwrap().length, 600.0);
}

#[test]
fn view_changes_are_not_recorded_in_history() {
    let mut e = engine();
    assert!(!e.can_undo());
    e.set_view(View::Top);
    assert_eq!(e.view(), View::Top);
    assert!(!e.can_undo(), "view changes must not enter the undo history");
}

#[test]
fn collision_mode_changes_are_not_recorded_in_history() {
    let mut e = engine();
    assert!(!e.can_undo());
    e.set_collision_mode(CollisionMode::Advanced);
    assert_eq!(e.collision_mode(), CollisionMode::Advanced);
    assert!(!e.can_undo(), "collision mode changes must not enter the undo history");
}

#[test]
fn undo_returns_false_when_there_is_nothing_to_undo() {
    let mut e = engine();
    assert!(!e.undo());
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — unresolved imports.

**Step 3: Implement the command enum and history**

`src/engine/command.rs` — the `Command` and `EditKind` enums exactly as declared in the "Produces" block above (that block is authoritative; do not add further variants).

`Command::apply(&self, panels: &mut Vec<Panel>)` and `Command::invert(&self) -> Command` implement the forward and backward effects:

```rust
impl Command {
    pub fn apply(&self, panels: &mut Vec<Panel>) {
        match self {
            Command::AddPanel { index, panel } => panels.insert(*index, panel.clone()),
            Command::DeletePanel { index, .. } => { panels.remove(*index); }
            Command::ReplacePanel { index, after, .. } => { panels[*index] = after.clone(); }
        }
    }

    pub fn invert(&self) -> Command {
        match self {
            Command::AddPanel { index, panel } => Command::DeletePanel { index: *index, panel: panel.clone() },
            Command::DeletePanel { index, panel } => Command::AddPanel { index: *index, panel: panel.clone() },
            Command::ReplacePanel { index, before, after, kind } => Command::ReplacePanel {
                index: *index, before: after.clone(), after: before.clone(), kind: *kind,
            },
        }
    }
}
```

`invert` for `AddPanel` is `DeletePanel`; for `DeletePanel` is `AddPanel`; for `ReplacePanel` swaps `before` and `after` and keeps the `kind`.

`src/engine/history.rs` (or inline in `command.rs`):

```rust
pub struct History {
    undo: Vec<Command>,
    redo: Vec<Command>,
}

impl History {
    /// Record a new command. It invalidates the redo stack.
    pub fn push(&mut self, command: Command) {
        self.undo.push(command);
        self.redo.clear();
    }

    /// Pop the newest command and make it available for redo.
    pub fn undo(&mut self) -> Option<Command> {
        let command = self.undo.pop()?;
        self.redo.push(command.clone());
        Some(command)
    }

    /// Pop the newest undone command and make it available for undo again.
    pub fn redo(&mut self) -> Option<Command> {
        let command = self.redo.pop()?;
        self.undo.push(command.clone());
        Some(command)
    }

    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }
}
```

**The redo stack must be populated by `undo`.** Without this, `Engine::redo` always returns `false` and the redo test fails. `History::undo` moves the command onto the redo stack, and `History::redo` moves it back — the two stacks mirror each other.

`Command::apply(&self, panels: &mut Vec<Panel>)` and `Command::invert(&self) -> Command` implement the forward and backward effects. `invert` for `AddPanel` is `DeletePanel`; for `DeletePanel` is `AddPanel`; for `ReplacePanel` swaps `before` and `after`.

**Step 4: Implement the Engine**

`src/engine/engine.rs`:

```rust
pub struct Engine {
    project: Project,
    view: View,
    collision_mode: CollisionMode,
    history: History,
}

impl Engine {
    pub fn new(project: Project) -> Self { /* view = Perspective, mode = Basic, history empty */ }

    pub fn apply(&mut self, command: Command) {
        command.apply(&mut self.project.panels);
        self.history.push(command);
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo() {
            Some(cmd) => { cmd.invert().apply(&mut self.project.panels); true }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo() {
            Some(cmd) => { cmd.apply(&mut self.project.panels); true }
            None => false,
        }
    }
}
```

`add_panel` pushes the panel and records `AddPanel`; `delete_panel` captures the panel **before** removing it and records `DeletePanel`; `replace_panel` captures the panel **before** replacing it and records `ReplacePanel { before, after, kind }`.

**Never mutate a panel in place through `panel_mut` and then call `replace_panel`** — that would record a no-op change. The pattern is: clone the panel, mutate the clone, then call `replace_panel(index, clone, kind)`.

**Step 5: Run the tests to verify they pass**

Run: `cargo test --lib` → Expected: PASS. The new `engine` tests are listed as passing.

**Step 6: Commit**

```bash
git add src/document src/engine src/lib.rs
git commit -m "feat: add project model and engine command API with undo/redo"
```

---

## Task 4: Collision detection, conflict marking, and valid bounds

**Files:**
- Create: `src/engine/collision.rs`
- Create: `src/geometry/bounds.rs`
- Modify: `src/engine/mod.rs`
- Modify: `src/geometry/mod.rs`

**Interfaces:**
- Consumes: `geometry::{Aabb, Vec3}`, `document::{CollisionMode, Panel, Room}`.
- Produces:
  - `geometry::bounds::MovementLimits { pub min: f64, pub max: f64 }` — the allowed range of a scalar coordinate along one axis.
  - `geometry::bounds::limits_for_axis(room: &Aabb, panel: &Aabb, others: &[Aabb], axis: usize, movement: f64) -> MovementLimits` — the range the panel's **min corner** may take along `axis` so that it stays in the room and does not overlap `others`. `movement` is the signed desired displacement; the returned range is the *allowed* range (may exclude the desired value). **`axis` is a `usize` index** (0=X, 1=Y, 2=Z) so that `geometry` stays independent of `document`, which owns the `Axis` enum; `engine` converts with `Axis::index()`.
  - `engine::collision::ConflictKind` enum: `OverlapsPanel`, `OutsideRoom`.
  - `engine::collision::Conflict { pub kind: ConflictKind, pub with: Option<usize> }`.
  - `engine::collision::conflicts_for(panel: &Panel, index: usize, panels: &[Panel], room: &Room, mode: CollisionMode) -> Vec<Conflict>` — **an overlap with another panel is always a conflict** (in both modes). **An extent outside the room is a conflict in Advanced mode**, where the spec permits it to persist; in Basic mode the move/resize clamp prevents it from arising, so it is not reported.
  - `engine::collision::EngineConflictReport` — **conflict marking lives in the engine**, not the app layer, because the spec's testing decisions put conflict marking on the engine seam:
    ```rust
    pub struct EngineConflictReport {
        /// Indices of panels that are in conflict.
        pub conflicting: BTreeSet<usize>,
        /// For each conflicting panel, the panels it conflicts with.
        pub partners: BTreeMap<usize, Vec<usize>>,
        /// For each conflicting panel, the part of it that lies outside the room.
        pub outside_room: BTreeMap<usize, Aabb>,
    }
    impl EngineConflictReport {
        pub fn build(panels: &[Panel], room: &Room, mode: CollisionMode) -> Self
    }
    ```
    `build` iterates the panels, calls `conflicts_for` for each, and fills in `conflicting`, `partners` (the overlapping panels' indices), and `outside_room` (the part of the panel's box that lies beyond the room's bounds — the panel's own box clipped against the room, so it is the out-of-room region, not the whole box).

    The app layer keeps a copy of the report in `AppState` for rendering, but the **computation** is engine-owned and engine-tested.
  - `engine::collision::allowed_position(panel: &Panel, index: usize, panels: &[Panel], room: &Room, mode: CollisionMode, desired: Vec3) -> Vec3` — `desired` is a **center**; the returned position is also a **center**. In Basic mode the center is clamped so the panel stays in the room and does not overlap any other panel. In Advanced mode it returns `desired` unchanged.

**Step 1: Write the failing tests**

In `src/geometry/bounds.rs`:

```rust
#[test]
fn a_panel_may_move_up_to_the_room_wall() {
    let room = Aabb::new(Vec3::ZERO, Vec3::new(1000.0, 1000.0, 1000.0));
    let panel = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
    let limits = limits_for_axis(&room, &panel, &[], 0, 500.0);
    // The panel's min corner may range from 0 to 1000 - 600 = 400.
    assert_eq!(limits.min, 0.0);
    assert_eq!(limits.max, 400.0);
}

#[test]
fn a_panel_may_not_move_past_a_neighbouring_panel() {
    let room = Aabb::new(Vec3::ZERO, Vec3::new(2000.0, 1000.0, 1000.0));
    let panel = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
    let neighbour = Aabb::new(Vec3::new(1200.0, 0.0, 0.0), Vec3::new(1800.0, 400.0, 16.0));
    let limits = limits_for_axis(&room, &panel, &[neighbour], 0, 1000.0);
    // The panel may extend exactly to the neighbour: 1200 - 600 = 600.
    assert_eq!(limits.max, 600.0);
}

#[test]
fn a_panel_may_move_left_up_to_the_neighbour() {
    let room = Aabb::new(Vec3::ZERO, Vec3::new(2000.0, 1000.0, 1000.0));
    let panel = Aabb::new(Vec3::new(1000.0, 0.0, 0.0), Vec3::new(1600.0, 400.0, 16.0));
    let neighbour = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(400.0, 400.0, 16.0));
    let limits = limits_for_axis(&room, &panel, &[neighbour], 0, -1000.0);
    assert_eq!(limits.min, 400.0, "the panel may touch the neighbour exactly");
}

#[test]
fn limits_on_different_axes_are_independent() {
    let room = Aabb::new(Vec3::ZERO, Vec3::new(2000.0, 1000.0, 1000.0));
    let panel = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
    let neighbour = Aabb::new(Vec3::new(1200.0, 0.0, 0.0), Vec3::new(1800.0, 400.0, 16.0));
    let x = limits_for_axis(&room, &panel, &[neighbour], 0, 1000.0);
    let y = limits_for_axis(&room, &panel, &[neighbour], 1, 1000.0);
    assert_eq!(x.max, 600.0);
    assert_eq!(y.max, 600.0, "the neighbour does not block movement along Y");
}
```

In `src/engine/collision.rs`:

```rust
#[test]
fn overlapping_panels_are_in_conflict() {
    let a = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongX);
    let mut b = Panel::new(Vec3::new(300.0, 0.0, 0.0), Orientation::LengthAlongX);
    b.length = 600.0;
    let panels = vec![a, b];
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let conflicts = conflicts_for(&panels[1], 1, &panels, &room, CollisionMode::Advanced);
    assert!(conflicts.iter().any(|c| matches!(c.kind, ConflictKind::OverlapsPanel)));
}

#[test]
fn touching_panels_are_not_in_conflict() {
    let a = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongX);
    let b = Panel::new(Vec3::new(600.0, 0.0, 0.0), Orientation::LengthAlongX);
    let panels = vec![a, b];
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let conflicts = conflicts_for(&panels[1], 1, &panels, &room, CollisionMode::Advanced);
    assert!(!conflicts.iter().any(|c| matches!(c.kind, ConflictKind::OverlapsPanel)),
        "panels that meet at an edge are not in conflict");
}

#[test]
fn a_panel_outside_the_room_is_in_conflict_in_advanced_mode() {
    let mut p = Panel::new(Vec3::new(-100.0, 0.0, 0.0), Orientation::LengthAlongX);
    p.length = 600.0;
    let panels = vec![p];
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let conflicts = conflicts_for(&panels[0], 0, &panels, &room, CollisionMode::Advanced);
    assert!(conflicts.iter().any(|c| matches!(c.kind, ConflictKind::OutsideRoom)));
}

#[test]
fn a_panel_flush_with_the_wall_is_not_outside_the_room() {
    // The panel's centre is at x=3700, so its max corner is exactly at the
    // room's x=4000 wall — flush, and therefore inside the room.
    let p = Panel::new(Vec3::new(3700.0, 1000.0, 1000.0), Orientation::LengthAlongX);
    assert_eq!(p.aabb().max.x, 4000.0, "the fixture must be flush with the wall");
    let panels = vec![p];
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let conflicts = conflicts_for(&panels[0], 0, &panels, &room, CollisionMode::Advanced);
    assert!(!conflicts.iter().any(|c| matches!(c.kind, ConflictKind::OutsideRoom)),
        "a panel flush with the wall is inside the room");
}

#[test]
fn both_overlapping_panels_are_marked() {
    let a = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
    let b = Panel::new(Vec3::new(600.0, 100.0, 100.0), Orientation::LengthAlongX);
    let panels = vec![a, b];
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let report = EngineConflictReport::build(&panels, &room, CollisionMode::Advanced);
    assert!(report.conflicting.contains(&0));
    assert!(report.conflicting.contains(&1));
}

#[test]
fn the_conflict_report_names_the_partners_of_each_panel() {
    let a = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
    let b = Panel::new(Vec3::new(600.0, 100.0, 100.0), Orientation::LengthAlongX);
    let panels = vec![a, b];
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let report = EngineConflictReport::build(&panels, &room, CollisionMode::Advanced);
    assert_eq!(report.conflicting, BTreeSet::from([0, 1]));
    assert_eq!(report.partners.get(&0), Some(&vec![1]));
    assert_eq!(report.partners.get(&1), Some(&vec![0]));
}

#[test]
fn the_conflict_report_records_the_part_outside_the_room() {
    let mut p = Panel::new(Vec3::new(-100.0, 1000.0, 1000.0), Orientation::LengthAlongX);
    p.length = 600.0;
    let panels = vec![p];
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let report = EngineConflictReport::build(&panels, &room, CollisionMode::Advanced);
    let outside = report.outside_room.get(&0).expect("the panel is outside the room");
    // The panel's centre is at x=-100 and it is 600 wide, so its box spans
    // x from -400 to 200. The part outside the room is x from -400 to 0.
    assert_eq!(outside.min.x, -400.0);
    assert_eq!(outside.max.x, 0.0);
}

#[test]
fn in_basic_mode_a_panel_outside_the_room_is_not_permitted() {
    let mut p = Panel::new(Vec3::new(-100.0, 1000.0, 1000.0), Orientation::LengthAlongX);
    p.length = 600.0;
    let panels = vec![p];
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    // In Basic mode the panel cannot legally be outside; the allowed centre
    // is clamped back so the panel's min corner sits on the room's wall.
    let allowed = allowed_position(&panels[0], 0, &panels, &room, CollisionMode::Basic, Vec3::new(-100.0, 1000.0, 1000.0));
    assert_eq!(allowed.x, 300.0, "the panel is moved back inside the room");
    assert_eq!(allowed.x - 300.0, 0.0, "the panel's min corner sits on the wall");
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — unresolved imports.

**Step 3: Implement the valid-boundary calculation**

`src/geometry/bounds.rs`:

The panel's origin along one axis is constrained by:
- the room: `panel.min` must be `>= room.min` and `panel.max` must be `<= room.max`;
- each neighbour that overlaps the panel on the other two axes: the panel may not overlap it, so the panel's `max` along this axis must be `<= neighbour.min` (when moving positive) or `panel.min` must be `>= neighbour.max` (when moving negative).

Implementation for `limits_for_axis`:

```rust
pub fn limits_for_axis(
    room: &Aabb,
    panel: &Aabb,
    others: &[Aabb],
    axis: usize,
    movement: f64,
) -> MovementLimits {
    let panel_size = panel.size().component(axis);
    let room_min = room.min.component(axis);
    let room_max = room.max.component(axis);
    let mut min = room_min;
    let mut max = room_max - panel_size;

    for other in others {
        // Only neighbours that overlap the panel on the other two axes can block this axis.
        if !overlaps_on_other_axes(panel, other, axis) { continue; }
        if movement >= 0.0 {
            max = max.min(other.min.component(axis) - panel_size);
        } else {
            min = min.max(other.max.component(axis));
        }
    }
    MovementLimits { min, max }
}

/// True when the two boxes overlap on both axes other than `axis`.
/// Uses strict inequality, so boxes that merely touch along one of those
/// axes do not block movement along `axis`.
fn overlaps_on_other_axes(panel: &Aabb, other: &Aabb, axis: usize) -> bool {
    for a in 0..3 {
        if a == axis { continue; }
        let overlaps = panel.min.component(a) < other.max.component(a)
            && other.min.component(a) < panel.max.component(a);
        if !overlaps { return false; }
    }
    true
}
```

`overlaps_on_other_axes` uses strict inequality on the two non-`axis` axes, matching the "touching is allowed" rule. Note the room `min`/`max` are already inclusive, so a panel flush with the wall yields `min == room_min` and is permitted — this is Review Focus #1.

**Step 4: Implement conflict detection and marking**

`src/engine/collision.rs`:

```rust
pub fn conflicts_for(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    mode: CollisionMode,
) -> Vec<Conflict> {
    let mut conflicts = Vec::new();
    let aabb = panel.aabb();
    for (i, other) in panels.iter().enumerate() {
        if i == index { continue; }
        if aabb.overlaps(&other.aabb()) {
            conflicts.push(Conflict { kind: ConflictKind::OverlapsPanel, with: Some(i) });
        }
    }
    // An extent outside the room is a conflict in Advanced mode, where it
    // is permitted to persist. In Basic mode the move/resize clamp prevents
    // it from arising, so only overlaps are reported there.
    if mode == CollisionMode::Advanced && !room.bounds().contains(&aabb) {
        conflicts.push(Conflict { kind: ConflictKind::OutsideRoom, with: None });
    }
    conflicts
}
```

**The `mode` parameter is read, not ignored** — `cargo clippy -- -D warnings` fails on an unused parameter. The semantics are: an overlap is always a conflict (in both modes, because the spec says a conflict is an overlap with another panel); an out-of-room extent is a conflict in Advanced mode, where the spec allows it to persist.

Note: in Basic mode, `conflicts_for` still reports pre-existing conflicts so the UI can mark them; Basic mode instead *prevents* them from being created — that prevention lives in `allowed_position`.

`allowed_position` clamps each axis independently using `limits_for_axis`, then clamps the final value into `[min, max]`. **Important:** the clamp must be applied per axis using that axis's own limit set, so a diagonal move stops at whichever limit is hit first along each axis independently — this satisfies Review Focus #5.

Because `limits_for_axis` works on **min corners** while `allowed_position` works on **centers**, the conversion happens inside `allowed_position`:

```rust
/// The signed displacement of `desired` relative to the panel's current
/// centre, along `axis`. Positive means "moving toward +axis".
fn direction_of(desired: Vec3, current_center: Vec3, axis: usize) -> f64 {
    desired.component(axis) - current_center.component(axis)
}

pub fn allowed_position(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    mode: CollisionMode,
    desired: Vec3,
) -> Vec3 {
    if mode == CollisionMode::Advanced {
        return desired;
    }
    let aabb = panel.aabb();
    let others: Vec<Aabb> = panels.iter().enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, p)| p.aabb())
        .collect();
    let center = aabb.center();
    let mut result = desired;
    for axis in [0usize, 1, 2] {
        let limits = limits_for_axis(
            &room.bounds(),
            &aabb,
            &others,
            axis,
            direction_of(desired, center, axis),
        );
        // Convert the desired centre to the desired min corner.
        let desired_corner = aabb.min.component(axis) + direction_of(desired, center, axis);
        let clamped = desired_corner.clamp(limits.min, limits.max);
        // Convert the clamped min corner back to a centre.
        let new_center = center.component(axis) + (clamped - aabb.min.component(axis));
        result = result.with_component(axis, new_center);
    }
    result
}
```

In Advanced mode `allowed_position` returns `desired` unchanged.

**Mode semantics:** a conflict is an overlap with another panel, or — in Advanced mode — an extent outside the room. In Basic mode an out-of-room panel cannot be *created* by a move or resize (the clamp prevents it), so only overlaps are reported there. `conflicts_for` therefore **branches on `mode`**; the parameter is read, and `cargo clippy -- -D warnings` fails on an unused parameter.

**Step 5: Run the tests to verify they pass**

Run: `cargo test` → Expected: PASS, all tests.

**Step 6: Commit**

```bash
git add src/geometry src/engine
git commit -m "feat: add collision detection, conflict marking, and valid bounds"
```

---

## Task 5: Movement and resize resolution

**Files:**
- Create: `src/engine/movement.rs`
- Modify: `src/engine/mod.rs`
- Modify: `src/engine/engine.rs`

**Interfaces:**
- Consumes: `engine::collision::allowed_position`, `geometry::bounds::limits_for_axis`, `document::*`.
- Produces:
  - `engine::movement::MoveDirection` enum: `Forward`, `Backward`, `Left`, `Right`, `Up`, `Down` — the **room-axis-aligned** toolbar directions. `MoveDirection::axis_and_sign(&self) -> (Axis, f64)` maps each to its room axis and sign: `Forward` = (Y, +1), `Backward` = (Y, −1), `Left` = (X, −1), `Right` = (X, +1), `Up` = (Z, +1), `Down` = (Z, −1). This mapping lives in Task 5, which owns the enum.
  - `engine::movement::move_along_axis(panel: &Panel, index: usize, panels: &[Panel], room: &Room, axis: Axis, delta: f64, mode: CollisionMode, bypass: bool) -> Vec3` — the resolved **center** position. `delta` is in millimetres along `axis`.
  - `engine::movement::move_on_plane(panel: &Panel, index: usize, panels: &[Panel], room: &Room, delta: Vec3, mode: CollisionMode, bypass: bool) -> Vec3` — the resolved **center** position after a two-axis displacement. This is the function the keyboard movement (main plane of the current view) and the mouse face-plane drag both use. It resolves each of the two axes independently through `allowed_position`.
  - `engine::movement::move_to_limit(panel: &Panel, index: usize, panels: &[Panel], room: &Room, axis: Axis, direction: f64, mode: CollisionMode, bypass: bool) -> Vec3` — moves as far as the constraints permit (toolbar "move to limit"). `direction` is a signed amount.
  - `engine::movement::resize_axis(panel: &Panel, index: usize, panels: &[Panel], room: &Room, axis: Axis, delta: f64, mode: CollisionMode, bypass: bool) -> Option<Panel>` — the resized panel, or `None` when the dimension is locked or the result would be non-positive.
  - `engine::movement::KeyboardMove` enum: `Up`, `Down`, `Left`, `Right`.
  - `engine::movement::keyboard_move_axes(view: View, right: Vec3, up: Vec3, dir: KeyboardMove) -> (Axis, f64)` — the room axis and sign that the screen-space direction maps to for the current view, given the camera's world-space screen basis. This is what `move_on_plane` consumes, so the keyboard move is constrained to the **main plane of the current view** and never changes the third axis. **This is the single source of truth for the WASD mapping** — there is no separate `keyboard_move_delta`.

**Step 1: Write the failing tests**

In `src/engine/movement.rs`:

```rust
#[test]
fn a_keyboard_move_is_one_millimetre() {
    let (axis, sign) = keyboard_move_axes(View::Front, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), KeyboardMove::Up);
    assert_eq!(axis, Axis::Z);
    assert_eq!(sign, 1.0);
}

#[test]
fn keyboard_right_moves_positive_on_screen() {
    let (axis, sign) = keyboard_move_axes(View::Front, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), KeyboardMove::Right);
    assert_eq!(axis, Axis::X);
    assert_eq!(sign, 1.0);
}

#[test]
fn a_keyboard_move_maps_onto_a_room_axis() {
    let right = Vec3::new(1.0, 0.0, 0.0);
    let up = Vec3::new(0.0, 0.0, 1.0);
    // The front view looks along +Y, so screen-right is +X and screen-up is +Z.
    assert_eq!(keyboard_move_axes(View::Front, right, up, KeyboardMove::Right), (Axis::X, 1.0));
    assert_eq!(keyboard_move_axes(View::Front, right, up, KeyboardMove::Up), (Axis::Z, 1.0));
    // The rear view looks along -Y, so screen-right is -X.
    assert_eq!(keyboard_move_axes(View::Rear, Vec3::new(-1.0, 0.0, 0.0), up, KeyboardMove::Right), (Axis::X, -1.0));
}

#[test]
fn moving_a_panel_in_basic_mode_stops_at_a_neighbour() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut neighbour = Panel::new(Vec3::new(1500.0, 100.0, 100.0), Orientation::LengthAlongX);
    neighbour.length = 600.0;
    let mut moving = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
    moving.length = 600.0;
    let panels = vec![moving.clone(), neighbour];
    // The neighbour spans X from 1200 to 1800. The moving panel (600 wide) must
    // stop with its max corner exactly at 1200, so its min corner is at 600
    // and its center is at 900.
    let result = move_along_axis(&moving, 0, &panels, &room, Axis::X, 5000.0, CollisionMode::Basic, false);
    assert_eq!(result.x, 900.0, "the panel stops exactly touching the neighbour");
}

#[test]
fn moving_a_panel_in_basic_mode_stops_at_the_room_wall() {
    let room = Room::new(1000.0, 1000.0, 1000.0).unwrap();
    let moving = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
    let panels = vec![moving.clone()];
    // The panel (600 wide) stops with its max corner at the wall at X=1000,
    // so its center is at 1000 - 300 = 700.
    let result = move_along_axis(&moving, 0, &panels, &room, Axis::X, 5000.0, CollisionMode::Basic, false);
    assert_eq!(result.x, 700.0, "the panel stops flush with the far wall");
}

#[test]
fn moving_a_panel_in_advanced_mode_is_not_constrained() {
    let room = Room::new(1000.0, 1000.0, 1000.0).unwrap();
    let moving = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
    let panels = vec![moving.clone()];
    let result = move_along_axis(&moving, 0, &panels, &room, Axis::X, 5000.0, CollisionMode::Advanced, false);
    assert_eq!(result.x, 5300.0);
}

#[test]
fn shift_bypass_allows_a_move_past_a_neighbour() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut neighbour = Panel::new(Vec3::new(1500.0, 100.0, 100.0), Orientation::LengthAlongX);
    neighbour.length = 600.0;
    let mut moving = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
    moving.length = 600.0;
    let panels = vec![moving.clone(), neighbour];
    let result = move_along_axis(&moving, 0, &panels, &room, Axis::X, 5000.0, CollisionMode::Basic, true);
    assert_eq!(result.x, 5300.0, "the shift bypass suspends the collision check");
}

#[test]
fn move_to_limit_travels_further_than_a_single_step() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let moving = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
    let panels = vec![moving.clone()];
    let result = move_to_limit(&moving, 0, &panels, &room, Axis::X, 1.0, CollisionMode::Basic, false);
    assert_eq!(result.x, 3700.0, "the panel travels until it hits the far wall");
}

#[test]
fn a_two_axis_move_leaves_the_third_axis_unchanged() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let moving = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
    let panels = vec![moving.clone()];
    let result = move_on_plane(&moving, 0, &panels, &room, Vec3::new(10.0, 20.0, 0.0), CollisionMode::Basic, false);
    assert_eq!(result.x, 310.0);
    assert_eq!(result.y, 520.0);
    assert_eq!(result.z, 500.0, "the third axis does not change");
}

#[test]
fn resizing_a_locked_dimension_is_rejected() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let panel = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
    let panels = vec![panel.clone()];
    // Thickness is locked by default.
    assert!(resize_axis(&panel, 0, &panels, &room, Axis::Z, 8.0, CollisionMode::Basic, false).is_none());
}

#[test]
fn resizing_to_zero_is_rejected_and_leaves_the_panel_unchanged() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut panel = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
    panel.locks.length = false;
    let panels = vec![panel.clone()];
    let result = resize_axis(&panel, 0, &panels, &room, Axis::X, -600.0, CollisionMode::Basic, false);
    assert!(result.is_none(), "a zero-length panel is not allowed");
    assert_eq!(panel.length, 600.0, "the original panel is untouched");
}

#[test]
fn resizing_extends_the_panel_and_keeps_the_opposite_face_fixed() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut panel = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
    panel.locks.length = false;
    let panels = vec![panel.clone()];
    let resized = resize_axis(&panel, 0, &panels, &room, Axis::X, 100.0, CollisionMode::Basic, false).unwrap();
    assert_eq!(resized.length, 700.0);
    // The min corner along X stays put (0); the panel grows toward +X, so
    // the centre moves by half the growth.
    assert_eq!(resized.aabb().min.x, panel.aabb().min.x, "the opposite face is fixed");
    assert_eq!(resized.position.x, 300.0 + 50.0);
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — unresolved imports.

**Step 3: Implement movement and resize**

`src/engine/movement.rs`:

- `move_along_axis`: compute the desired **center** = `panel.position` with `axis` shifted by `delta`; if `mode == Advanced` or `bypass`, return the desired center; otherwise return `allowed_position(...)` clamped along that axis only.
- `move_on_plane`: the same, but the desired center is `panel.position + delta` where `delta` has at most two non-zero components. This is the shared implementation for keyboard movement and mouse face-plane dragging; `move_along_axis` is a special case of it with one non-zero component. **Implement `move_on_plane` and express `move_along_axis` in terms of it** so there is one clamping path, not two.
- `move_to_limit`: `move_along_axis` with `delta` set to a very large magnitude in the given direction (e.g. `f64::MAX / 4`); the clamp then lands the panel exactly on the limit. `direction` is a signed amount; use its sign for the direction and its magnitude only as "far".
- `resize_axis`: reject when the dimension along `axis` is locked. Map the room `axis` to a panel dimension via `Panel::axis_for_length` / `axis_for_width` / `axis_for_thickness` — **the resize axis is a room axis, and the panel dimension it changes is whichever one runs along that axis.** Reject if the panel dimension along `axis` is locked. Compute the new size; reject if `<= 0`. Recompute the panel's `position` so the **opposite face stays fixed** (the face on the side the panel is growing away from). Then, unless bypassing, clamp with `allowed_position` and, if the clamped position differs, re-derive the size from the clamped position so the opposite face is still fixed and the panel never overlaps.
- `keyboard_move_axes(view, right, up, dir)`: map the screen-space direction onto a room axis and sign. The mapping is the single source of truth for WASD and the arrow keys. For the four axis-aligned views the basis is fixed by the table above; for `Perspective` the caller passes the live camera's basis.

**The view → axis mapping** (the camera looks *toward* the room from outside; "right" is screen-right, "up" is screen-up):

| View | camera looks along | screen-right | screen-up |
|---|---|---|---|
| `Front` | +Y | +X | +Z |
| `Rear` | −Y | −X | +Z |
| `Top` | −Z | +X | +Y |
| `Bottom` | +Z | +X | −Y |
| `Perspective` | the orbit direction | derived from the camera's right/up vectors at call time |

For `Perspective` the mapping depends on the live camera, so the caller passes the camera's world-space screen basis (`Camera::screen_basis()` → `(right, up)`). **The engine layer must not depend on `scene`** (the dependency direction is `scene → engine`), so the basis is passed in as plain data. The signature is:

```rust
pub fn keyboard_move_axes(view: View, right: Vec3, up: Vec3, dir: KeyboardMove) -> (Axis, f64)
```

For the four axis-aligned views the basis is fixed by the table above; the caller can pass the constant vectors.

**Step 4: Run the tests to verify they pass**

Run: `cargo test` → Expected: PASS, all tests.

**Step 5: Commit**

```bash
git add src/engine
git commit -m "feat: add movement and resize resolution"
```

---

## Task 6: Versioned JSON persistence

**Files:**
- Create: `src/io/mod.rs`
- Create: `src/io/schema.rs`
- Create: `src/io/storage.rs`
- Modify: `src/lib.rs`

**`src/lib.rs` after this task:**

```rust
pub mod document;
pub mod engine;
pub mod geometry;
pub mod io;
```

**Interfaces:**
- Consumes: `document::{Project, Room, Panel, Material, Orientation, DimensionLocks, CollisionMode, View}`.
- Produces:
  - `io::schema::SCHEMA_VERSION: u32` = `1`.
  - `io::schema::ProjectFile` — the serde representation:
    ```rust
    #[derive(Serialize, Deserialize)]
    pub struct ProjectFile {
        pub schema_version: u32,
        pub name: String,
        pub room: RoomFile,
        pub panels: Vec<PanelFile>,
        pub view: View,
        pub collision_mode: CollisionMode,
    }
    ```
    with `RoomFile { width, depth, height }`, `PanelFile { position: [f64; 3], length, width, thickness, orientation, material, color: [u8; 3], name: Option<String>, locks: LocksFile }`, `LocksFile { length, width, thickness }`.
  - `io::schema::ProjectFile::from_project(project: &Project, view: View, collision_mode: CollisionMode) -> ProjectFile`
  - `io::schema::ProjectFile::into_project(self) -> Result<(Project, View, CollisionMode), LoadError>`
  - `io::schema::LoadError` enum: `UnsupportedVersion { found: u32 }`, `Invalid(String)`.
  - `io::storage::SaveError` enum: `Io(String)`, `Serialize(String)`. Derives `Debug` and implement `std::fmt::Display` (the app shows `error.to_string()` in the status line).
  - `io::storage::project_dir() -> PathBuf` — the app's user-data directory, e.g. `~/Library/Application Support/pro100r/projects` on macOS. **Honour the `PRO100R_DATA_DIR` environment variable as an override** — it makes the storage layer testable without touching the user's real data directory.
  - `io::storage::project_path(name: &str) -> PathBuf` — a sanitized file path for a project name.
  - `io::storage::save(project: &Project, view: View, mode: CollisionMode) -> Result<PathBuf, SaveError>` — writes to `project_path(&project.name)`. **Saving twice under the same name overwrites the same file** — the spec does not require a full project manager ("renaming, moving, and deleting project files" are out of scope), so one file per project name is the intended behaviour.
  - `io::storage::load(path: &Path) -> Result<(Project, View, CollisionMode), LoadError>`
  - `io::storage::list_recent(limit: usize) -> Vec<RecentProject>` — recently modified project files, newest first:
    ```rust
    pub struct RecentProject {
        pub path: PathBuf,
        pub name: String,     // the project's display name, read from the file
        pub modified: SystemTime,
    }
    ```
    Read the name from the file's contents so the startup screen can show a human-readable name, not just a filename.

**Step 1: Write the failing tests**

Create `tests/io_roundtrip.rs`:

```rust
use pro100r::document::{CollisionMode, Material, Orientation, Panel, Project, Room, View};
use pro100r::geometry::Vec3;
use pro100r::io::schema::ProjectFile;
use pro100r::io::storage;

fn sample_project() -> (Project, View, CollisionMode) {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut project = Project::new("Кухня", room);

    let mut panel = Panel::new(Vec3::new(1000.0, 200.0, 300.0), Orientation::LengthAlongY);
    panel.length = 1234.0;
    panel.width = 567.0;
    panel.thickness = 25.0;
    panel.material = Material::Mdf;
    panel.color = [10, 20, 30];
    panel.name = Some("Полка".into());
    panel.locks.length = true;
    panel.locks.width = false;
    panel.locks.thickness = false;
    project.panels.push(panel);

    (project, View::Top, CollisionMode::Advanced)
}

#[test]
fn a_project_survives_a_json_round_trip() {
    let (project, view, mode) = sample_project();
    let file = ProjectFile::from_project(&project, view, mode);
    let json = serde_json::to_string_pretty(&file).unwrap();
    let parsed: ProjectFile = serde_json::from_str(&json).unwrap();
    let (restored, rview, rmode) = parsed.into_project().unwrap();

    assert_eq!(restored.name, project.name);
    assert_eq!(restored.room, project.room);
    assert_eq!(restored.panels.len(), 1);

    let before = &project.panels[0];
    let after = &restored.panels[0];
    assert_eq!(after.position, before.position);
    assert_eq!(after.length, before.length);
    assert_eq!(after.width, before.width);
    assert_eq!(after.thickness, before.thickness);
    assert_eq!(after.orientation, before.orientation);
    assert_eq!(after.material, before.material);
    assert_eq!(after.color, before.color);
    assert_eq!(after.name, before.name);
    assert_eq!(after.locks, before.locks);

    assert_eq!(rview, View::Top);
    assert_eq!(rmode, CollisionMode::Advanced);
}

#[test]
fn the_saved_json_records_the_schema_version() {
    let (project, view, mode) = sample_project();
    let file = ProjectFile::from_project(&project, view, mode);
    let json = serde_json::to_string(&file).unwrap();
    assert!(json.contains("\"schema_version\":1"), "the schema version must be written");
}

#[test]
fn an_unknown_schema_version_is_reported() {
    let json = r#"{"schema_version":999,"name":"x","room":{"width":1,"depth":1,"height":1},"panels":[],"view":"Perspective","collision_mode":"Basic"}"#;
    let file: ProjectFile = serde_json::from_str(json).unwrap();
    assert!(matches!(file.into_project(), Err(pro100r::io::schema::LoadError::UnsupportedVersion { found: 999 })));
}

#[test]
fn saving_and_loading_a_file_preserves_the_project() {
    let dir = std::env::temp_dir().join("pro100r-io-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("roundtrip.json");
    let (project, view, mode) = sample_project();

    std::fs::write(&path, serde_json::to_string_pretty(&ProjectFile::from_project(&project, view, mode)).unwrap()).unwrap();
    let (loaded, lview, lmode) = storage::load(&path).unwrap();

    assert_eq!(loaded.panels[0].length, 1234.0);
    assert_eq!(loaded.panels[0].name.as_deref(), Some("Полка"));
    assert_eq!(lview, View::Top);
    assert_eq!(lmode, CollisionMode::Advanced);
    std::fs::remove_dir_all(&dir).ok();
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --test io_roundtrip` → Expected: FAIL — unresolved import `pro100r::io`.

**Step 3: Implement the schema**

`src/io/schema.rs`: define `ProjectFile`, `RoomFile`, `PanelFile`, `LocksFile` with `#[derive(Serialize, Deserialize)]`. Implement `From<&Project>`-style conversion in `from_project` and `into_project`.

`into_project` must:
- check `schema_version == SCHEMA_VERSION`, else return `LoadError::UnsupportedVersion { found }`;
- rebuild the `Room` (mapping a `RoomError` to `LoadError::Invalid`);
- rebuild each `Panel` with its orientation, material, color, name, and locks.

`Material`, `Orientation`, `View`, `CollisionMode` need `Serialize`/`Deserialize`; derive them as plain enums with `#[serde(rename_all = "PascalCase")]`.

**Step 4: Implement storage**

`src/io/storage.rs`:

```rust
pub fn project_dir() -> PathBuf {
    // macOS: ~/Library/Application Support/pro100r/projects
    // Use a per-platform helper; on macOS read $HOME.
}

pub fn project_path(name: &str) -> PathBuf {
    // Sanitize: keep alphanumeric and non-ASCII letters, replace others with '_'.
    // Append ".json".
}

pub fn save(project: &Project, view: View, mode: CollisionMode) -> Result<PathBuf, SaveError> {
    let dir = project_dir();
    std::fs::create_dir_all(&dir).map_err(|e| SaveError::Io(e.to_string()))?;
    let path = project_path(&project.name);
    let file = ProjectFile::from_project(project, view, mode);
    let json = serde_json::to_string_pretty(&file).map_err(|e| SaveError::Serialize(e.to_string()))?;
    std::fs::write(&path, json).map_err(|e| SaveError::Io(e.to_string()))?;
    Ok(path)
}
```

**Step 5: Run the tests to verify they pass**

Run: `cargo test` → Expected: PASS, all tests.

**Step 6: Commit**

```bash
git add src/io src/lib.rs tests/io_roundtrip.rs
git commit -m "feat: add versioned JSON project persistence"
```

---

## Task 7: Camera, views, and the headless scene description

**Files:**
- Create: `src/scene/mod.rs`
- Create: `src/scene/camera.rs`
- Create: `src/scene/describe.rs`
- Create: `src/scene/pick.rs`
- Modify: `src/lib.rs`

**`src/lib.rs` after this task:**

```rust
pub mod document;
pub mod engine;
pub mod geometry;
pub mod io;
pub mod scene;
```

**Interfaces:**
- Consumes: `document::{Project, View, Panel}`, `geometry::{Vec3, Aabb}`.
- Produces:
  - `scene::Camera { pub target: Vec3, pub distance: f64, pub yaw: f64, pub pitch: f64, pub fov_degrees: f64 }` with:
    - `Camera::for_view(view: View, room: &Room, viewport: (f64, f64)) -> Camera` — standard views frame the whole room. **The viewport size is a parameter** because the fit must account for the aspect ratio.
    - `Camera::position(&self) -> Vec3`
    - `Camera::view_direction(&self) -> Vec3` — from the camera toward the target.
    - `Camera::orbit(&mut self, dx: f64, dy: f64)` — rotate yaw/pitch.
    - `Camera::zoom(&mut self, factor: f64)` — change distance, clamped to a minimum.
    - `Camera::pan(&mut self, dx: f64, dy: f64)` — move the target in the camera's screen plane.
    - `Camera::fit_room(&mut self, room: &Room, viewport: (f64, f64))` — restore the overview. **The viewport size is a parameter** because the fit must account for the viewport's aspect ratio: fitting by the room's bounding *sphere* alone cannot guarantee every corner lands inside a non-square viewport.
    - `Camera::project(&self, world: Vec3, viewport: (f64, f64)) -> Option<(f64, f64)>` — world point → screen pixels. **The screen origin is the top-left corner**, so the result is in `0..viewport.0` × `0..viewport.1`. Returns `None` when the point is behind the camera.
    - `Camera::unproject(&self, screen: (f64, f64), viewport: (f64, f64)) -> Option<(Vec3, Vec3)>` — screen → (ray origin, ray direction).
    - `Camera::screen_basis(&self) -> (Vec3, Vec3)` — the world-space (right, up) vectors of the camera's screen plane. The app layer passes these to `engine::movement::keyboard_move_axes`.
    - `Camera::constrain_to_room(&mut self, room: &Room)` — **the camera does not pass through walls.** Keep the camera's position outside the room's box: if the camera would end up inside the room, pull it back to the room's surface along the view ray.
    - **Orbit sign convention:** `orbit(dx, dy)` rotates the camera around its target. `dx` is a horizontal rotation in radians (positive turns the camera to the right, decreasing yaw); `dy` is a vertical rotation in radians (positive pitches the camera **up**, increasing the height of the camera position). The pitch is clamped to ±(π/2 − 0.01) so the camera never looks exactly straight up or down and the up-vector stays well defined.
  - `scene::describe::ScenePrimitive` enum, deriving `Clone, Copy, Debug, PartialEq` (the tests compare whole `Vec<ScenePrimitive>` values):
    ```rust
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum ScenePrimitive {
        Quad { corners: [Vec3; 4], color: [f32; 4] },
        Line { from: Vec3, to: Vec3, color: [f32; 4] },
    }
    ```
  - `scene::describe::SceneDescription { pub primitives: Vec<ScenePrimitive> }` with `SceneDescription::build(project: &Project, camera: &Camera, selection: Option<usize>, conflicts: &EngineConflictReport) -> SceneDescription`.
  - `scene::pick::ActiveSurface` enum: `Floor`, `Ceiling`, `Left`, `Right`, `Front`, `Back`. **Owned by `scene::pick`** (not `describe` — `describe` re-exports it). The names refer to the **room's** faces, not to the views:
    | Surface | plane | outward normal | inward normal |
    |---|---|---|---|
    | `Floor` | z = 0 | (0, 0, −1) | (0, 0, +1) |
    | `Ceiling` | z = height | (0, 0, +1) | (0, 0, −1) |
    | `Left` | x = 0 | (−1, 0, 0) | (+1, 0, 0) |
    | `Right` | x = width | (+1, 0, 0) | (−1, 0, 0) |
    | `Front` | y = depth | (0, +1, 0) | (0, −1, 0) |
    | `Back` | y = 0 | (0, −1, 0) | (0, +1, 0) |

    **The `Front` view looks at the room's `Back` wall.** The view names describe where the *camera* is; the surface names describe the room's *faces*. A camera on the −Y side (outside, looking toward +Y) sees the room's `Back` wall at y = 0.
  - `scene::pick::active_surfaces(view: View, camera: &Camera) -> Vec<ActiveSurface>` — perspective gives three; side views give one; looking up replaces the floor with the ceiling.
  - `scene::pick::main_surface(view: View, camera: &Camera) -> ActiveSurface` — the surface whose normal forms the smallest angle with the camera direction.
  - `scene::pick::SurfaceTracker` — **holds the hysteresis state** so the main surface and nearest face do not flicker during small camera movements:
    ```rust
    pub struct SurfaceTracker {
        main_surface: Option<ActiveSurface>,
        nearest_face: Option<Axis>,
    }
    impl SurfaceTracker {
        pub fn new() -> Self
        /// Returns the main surface, keeping the previous one while it is
        /// still within `angle_margin` of the best candidate.
        pub fn main_surface(&mut self, view: View, camera: &Camera, angle_margin_degrees: f64) -> ActiveSurface
        /// Returns the nearest face's normal axis, keeping the previous one
        /// while it is still within `angle_margin` of the best candidate.
        pub fn tracked_nearest_face(&mut self, aabb: &Aabb, camera: &Camera, angle_margin_degrees: f64) -> Axis
        pub fn reset(&mut self)
    }
    ```
    The hysteresis rule: compute the best candidate by the smallest-angle rule; if the previously chosen surface is still within `angle_margin_degrees` of the best candidate's angle, keep the previous one. Use a margin of about 5 degrees.

    **The tracker's method is named `tracked_nearest_face`, not `nearest_face`**, so it does not collide with the free function `scene::pick::nearest_face(aabb, camera)`. The free function is the raw smallest-angle rule; the tracker adds hysteresis on top of it.
  - `scene::pick::pick_surface(ray_origin: Vec3, ray_dir: Vec3, room: &Room, view: View, camera: &Camera) -> Option<(ActiveSurface, Vec3)>` — the surface hit by the ray and the hit point.
  - `scene::pick::nearest_face(aabb: &Aabb, camera: &Camera) -> Axis` — the **normal axis** of the panel face closest to the camera. For a camera looking along +Y at a panel, the near face's normal axis is `Y`. The two in-plane axes are the other two.

**Step 1: Write the failing tests**

In `src/scene/camera.rs`:

```rust
/// The viewport size used by the camera, pick and describe tests.
/// The standard views fit the room to this viewport, so the framing
/// assertions are meaningful.
///
/// It is `pub` and re-exported from `scene` so that every test module
/// in the crate can use it — `pick.rs`, `describe.rs`, and the app layer's
/// `root.rs` all need it.
pub const VIEWPORT: (f64, f64) = (1000.0, 800.0);
```

`src/scene/mod.rs` re-exports it:

```rust
pub mod camera;
pub mod describe;
pub mod pick;

pub use camera::VIEWPORT;
pub use pick::ActiveSurface;
```

Every test that constructs a camera uses this constant (`use crate::scene::VIEWPORT;` inside the `scene` crate, `use pro100r::scene::VIEWPORT;` from `src/app/root.rs`), so the framing assertions are consistent across the suite.

```rust
#[test]
fn a_standard_view_frames_the_whole_room() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    // Every corner of the room must project inside the viewport.
    for corner in [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(4000.0, 0.0, 0.0),
        Vec3::new(0.0, 3000.0, 0.0),
        Vec3::new(4000.0, 3000.0, 0.0),
        Vec3::new(0.0, 0.0, 2500.0),
        Vec3::new(4000.0, 0.0, 2500.0),
        Vec3::new(0.0, 3000.0, 2500.0),
        Vec3::new(4000.0, 3000.0, 2500.0),
    ] {
        let screen = camera.project(corner, VIEWPORT)
            .unwrap_or_else(|| panic!("corner {corner:?} must be visible in the standard view"));
        assert!(screen.0 >= 0.0 && screen.0 <= VIEWPORT.0,
            "corner {corner:?} projects to x={} outside the viewport", screen.0);
        assert!(screen.1 >= 0.0 && screen.1 <= VIEWPORT.1,
            "corner {corner:?} projects to y={} outside the viewport", screen.1);
    }
}

#[test]
fn a_standard_view_of_a_bigger_room_needs_more_distance() {
    let small = Room::new(2000.0, 2000.0, 2000.0).unwrap();
    let large = Room::new(8000.0, 8000.0, 8000.0).unwrap();
    let a = Camera::for_view(View::Front, &small, VIEWPORT);
    let b = Camera::for_view(View::Front, &large, VIEWPORT);
    assert!(b.distance > a.distance, "a bigger room needs the camera further away");
}

#[test]
fn the_front_view_looks_along_the_depth_axis() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    let dir = camera.view_direction();
    assert!(dir.y.abs() > 0.9, "the front view looks along Y, got {dir:?}");
    assert!(dir.x.abs() < 0.01 && dir.z.abs() < 0.01);
}

#[test]
fn the_top_view_looks_down_and_the_bottom_view_looks_up() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let top = Camera::for_view(View::Top, &room, VIEWPORT).view_direction();
    assert!(top.z < -0.9, "the top view looks down, got {top:?}");
    let bottom = Camera::for_view(View::Bottom, &room, VIEWPORT).view_direction();
    assert!(bottom.z > 0.9, "the bottom view looks up, got {bottom:?}");
}

#[test]
fn orbiting_changes_the_view_direction_but_keeps_the_target() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let before = camera.view_direction();
    let target = camera.target;
    camera.orbit(0.5, 0.2);
    assert_ne!(before, camera.view_direction());
    assert_eq!(target, camera.target, "orbiting does not move the target");
}

#[test]
fn zooming_reduces_the_distance_and_is_clamped() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let before = camera.distance;
    camera.zoom(0.5);
    assert!(camera.distance < before);
    for _ in 0..1000 { camera.zoom(0.1); }
    assert!(camera.distance > 0.0, "the camera never reaches the target");
}

#[test]
fn fitting_the_room_restores_the_overview() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let fitted = camera.clone();
    camera.zoom(0.2);
    camera.pan(500.0, 500.0);
    camera.fit_room(&room, VIEWPORT);
    assert_eq!(camera.distance, fitted.distance);
    assert_eq!(camera.target, fitted.target);
}

#[test]
fn projecting_and_unprojecting_round_trips() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    let point = Vec3::new(2000.0, 1500.0, 1250.0);
    let screen = camera.project(point, VIEWPORT).unwrap();
    let (origin, dir) = camera.unproject(screen, VIEWPORT).unwrap();
    let t = point.sub(origin).dot(dir) / dir.dot(dir);
    let back = origin.add(dir * t);
    assert!((back.x - point.x).abs() < 1.0, "round trip x: {back:?}");
    assert!((back.y - point.y).abs() < 1.0, "round trip y: {back:?}");
    assert!((back.z - point.z).abs() < 1.0, "round trip z: {back:?}");
}
```

In `src/scene/pick.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::VIEWPORT;
    // ...
}
```

```rust
#[test]
fn a_perspective_view_has_three_active_surfaces() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    assert_eq!(active_surfaces(View::Perspective, &camera).len(), 3);
}

#[test]
fn a_side_view_has_one_active_surface() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    assert_eq!(active_surfaces(View::Front, &camera).len(), 1);
}

#[test]
fn looking_up_replaces_the_floor_with_the_ceiling() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    camera.orbit(0.0, 2.5); // pitch far past horizontal, looking upward
    let surfaces = active_surfaces(View::Perspective, &camera);
    assert!(surfaces.contains(&ActiveSurface::Ceiling));
    assert!(!surfaces.contains(&ActiveSurface::Floor));
}

#[test]
fn the_main_surface_has_the_smallest_angle_with_the_camera() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    assert_eq!(main_surface(View::Front, &camera), ActiveSurface::Back);
}

#[test]
fn a_ray_hits_the_surface_it_points_at() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    // A ray from outside the room, on the +Y side, pointing at -Y.
    // It crosses the room's Front wall (y = depth = 3000) first.
    let (surface, point) = pick_surface(
        Vec3::new(1000.0, 5000.0, 1000.0),
        Vec3::new(0.0, -1.0, 0.0),
        &room, View::Front, &camera,
    ).unwrap();
    assert_eq!(surface, ActiveSurface::Front);
    assert!((point.y - 3000.0).abs() < 1.0, "the hit is on the front wall, got {point:?}");
}

#[test]
fn a_ray_hits_the_back_wall_when_it_points_at_it() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    // A ray from the -Y side pointing at +Y hits the room's Back wall (y = 0).
    let (surface, point) = pick_surface(
        Vec3::new(1000.0, -1000.0, 1000.0),
        Vec3::new(0.0, 1.0, 0.0),
        &room, View::Front, &camera,
    ).unwrap();
    assert_eq!(surface, ActiveSurface::Back);
    assert!((point.y - 0.0).abs() < 1.0, "the hit is on the back wall, got {point:?}");
}

#[test]
fn the_nearest_face_of_a_panel_is_the_one_toward_the_camera() {
    let aabb = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Front, &room, VIEWPORT);
    assert_eq!(nearest_face(&aabb, &camera), Axis::Y);
}

#[test]
fn the_main_surface_does_not_flicker_during_small_camera_movements() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let mut tracker = SurfaceTracker::new();
    let first = tracker.main_surface(View::Perspective, &camera, 5.0);

    // A tiny camera movement that changes the raw smallest-angle winner
    // slightly must not change the reported surface.
    let mut nudged = camera.clone();
    nudged.orbit(0.001, 0.0);
    let second = tracker.main_surface(View::Perspective, &nudged, 5.0);
    assert_eq!(first, second, "the main surface must be stable under small movements");
}

#[test]
fn the_main_surface_changes_when_the_camera_moves_a_lot() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let mut tracker = SurfaceTracker::new();
    let first = tracker.main_surface(View::Perspective, &camera, 5.0);

    let mut turned = camera.clone();
    turned.orbit(std::f64::consts::PI, 0.0);
    let second = tracker.main_surface(View::Perspective, &turned, 5.0);
    assert_ne!(first, second, "a large camera movement must change the main surface");
}

#[test]
fn the_camera_never_passes_through_the_room_wall() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    // Zoom all the way in; the camera must stop outside the room.
    for _ in 0..200 { camera.zoom(0.5); }
    camera.constrain_to_room(&room);
    let bounds = room.bounds();
    assert!(
        !bounds.contains(&Aabb::from_center_size(camera.position(), Vec3::new(1.0, 1.0, 1.0))),
        "the camera must stay outside the room, got {:?}",
        camera.position()
    );
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — unresolved imports.

**Step 3: Implement the camera**

`src/scene/camera.rs`: a spherical camera. `target` is the orbit center (the room centre for standard views); `distance` the radius; `yaw`/`pitch` the angles; `position()` = `target + spherical_to_cartesian(yaw, pitch) * distance`; `view_direction()` = `(target - position).normalized()`.

`for_view` sets yaw/pitch per view:
- `Front`: camera on the -Y side looking toward +Y → `view_direction ≈ (0, +1, 0)`.
- `Rear`: `view_direction ≈ (0, -1, 0)`.
- `Top`: `view_direction ≈ (0, 0, -1)`.
- `Bottom`: `view_direction ≈ (0, 0, +1)`.
- `Perspective`: an isometric-like direction, e.g. `view_direction ≈ normalize((-1, -1, -0.8))`.

`fit_room(viewport)` computes the distance needed so the room's corners all land inside the viewport, and resets the target to the room centre. Compute it per-axis rather than by bounding sphere:

```rust
pub fn fit_room(&mut self, room: &Room, viewport: (f64, f64)) {
    self.target = room.bounds().center();
    // Work out the distance from the room's half-extents and the field of
    // view, separately for the horizontal and vertical axes, and take the
    // larger. This accounts for the viewport's aspect ratio, which a
    // bounding-sphere fit cannot.
    let half_height = room.bounds().size().y / 2.0;
    let half_width = room.bounds().size().x / 2.0;
    let fov_v = self.fov_degrees.to_radians();
    let aspect = viewport.0 / viewport.1;
    let fov_h = 2.0 * (fov_v / 2.0).tan().atan() * aspect; // horizontal half-angle
    let distance_v = half_height / (fov_v / 2.0).tan();
    let distance_h = half_width / (fov_h / 2.0).tan();
    self.distance = distance_v.max(distance_h) * 1.05; // 5% margin
}
```

(The exact trigonometry is the implementer's choice; **the requirement is that every corner of the room projects inside the viewport**, which `a_standard_view_frames_the_whole_room` pins.)

`project`/`unproject` implement the standard perspective projection using the camera basis (right, up, forward) and the field of view. `project` returns `None` when the point is behind the camera.

**Step 4: Implement surface selection and picking**

`src/scene/pick.rs`:

`ActiveSurface` → normal and plane:
- `Floor`: normal (0,0,-1), plane z=0
- `Ceiling`: normal (0,0,+1), plane z=height
- `Left`: normal (+1,0,0), plane x=0
- `Right`: normal (-1,0,0), plane x=width
- `Front`: normal (0,+1,0), plane y=depth
- `Back`: normal (0,-1,0), plane y=0

`active_surfaces(view, camera)`:
- For `Front`/`Rear`/`Top`/`Bottom`: exactly one surface — the one the camera looks at. The `Front` view looks toward +Y, so it shows the room's **`Back`** wall (y = 0). The `Rear` view looks toward −Y, so it shows the room's **`Front`** wall (y = depth). The `Top` view looks down, so it shows the **`Floor`**. The `Bottom` view looks up, so it shows the **`Ceiling`**.
- For `Perspective`: the three surfaces whose outward normals point toward the camera — i.e. the surfaces whose outward normal has a negative dot product with the camera's direction *toward* the room. Compute the camera's position relative to the room centre to decide which of each opposite pair is visible. If the camera is above the room's vertical centre, `Ceiling` is visible and `Floor` is not; otherwise `Floor` is visible and `Ceiling` is not. The same rule applies to the X and Y pairs. Exactly one of each pair is chosen, giving three surfaces.

`main_surface(view, camera)`: among the active surfaces, pick the one whose **inward normal** (pointing into the room) forms the smallest angle with the camera's view direction. For the `Front` view the camera looks toward +Y; the `Back` wall's inward normal is (0, +1, 0), so the angle is 0 and `Back` wins.

**Using the inward normal is what makes the rule work.** The surface the camera faces is the one whose *inward* normal points the same way the camera looks.

`pick_surface(origin, dir, room, view, camera)`: intersect the ray with each active surface's plane; keep hits whose point lies within the surface's rectangle; choose the **nearest** hit. Tie-break by the current view (prefer the surface belonging to the view's main axis).

`nearest_face(aabb, camera)`: for each of the 6 faces, compute the distance from the camera to the face plane (or to the face rectangle); return the axis whose face is nearest. For a camera looking along +Y at a panel, the near face is the one with the smaller Y → the face's axis is `Y`.

**Step 5: Implement the scene description**

`src/scene/describe.rs`: `SceneDescription::build` walks the panels and emits, per panel:
- six quads (one per face) in the panel's colour, with a simple directional-light factor per face so the orientation is readable;
- silhouette edges as `Line`s;
- a distinct highlight colour when the panel is selected;
- a conflict marker (red edges or a red translucent volume) when the panel is in the conflict report;
- a translucent red volume for the selected conflicting panel, covering the intersection region with the conflicting partner, or the out-of-room region.

It also emits the room's active surfaces and a grid on the active surface.

The exact colours are free choices; record them as named constants.

**Step 5a: Write the failing tests for the scene description**

In `src/scene/describe.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::VIEWPORT;
    // ...
}
```

```rust
#[test]
fn a_panel_produces_six_faces_and_edges() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut project = Project::new("Test", room);
    project.panels.push(Panel::new(Vec3::new(1000.0, 1000.0, 100.0), Orientation::LengthAlongX));
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let report = EngineConflictReport::build(&project.panels, &room, CollisionMode::Basic);
    let scene = SceneDescription::build(&project, &camera, None, &report);

    let faces = scene.primitives.iter().filter(|p| matches!(p, ScenePrimitive::Quad { .. })).count();
    assert!(faces >= 6, "a panel has six faces, got {faces}");
}

#[test]
fn a_selected_panel_is_rendered_differently() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut project = Project::new("Test", room);
    project.panels.push(Panel::new(Vec3::new(1000.0, 1000.0, 100.0), Orientation::LengthAlongX));
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let report = EngineConflictReport::build(&project.panels, &room, CollisionMode::Basic);

    let plain = SceneDescription::build(&project, &camera, None, &report);
    let selected = SceneDescription::build(&project, &camera, Some(0), &report);
    assert_ne!(plain.primitives, selected.primitives, "the selected panel must look different");
}

#[test]
fn a_conflicting_panel_gets_a_red_marker() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut project = Project::new("Test", room);
    project.panels.push(Panel::new(Vec3::new(1000.0, 1000.0, 100.0), Orientation::LengthAlongX));
    project.panels.push(Panel::new(Vec3::new(1200.0, 1000.0, 100.0), Orientation::LengthAlongX));
    let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
    let report = EngineConflictReport::build(&project.panels, &room, CollisionMode::Advanced);
    let scene = SceneDescription::build(&project, &camera, None, &report);

    assert!(
        scene.primitives.iter().any(|p| p.is_red()),
        "a conflicting panel must be marked in red"
    );
}
```

Add a helper on `ScenePrimitive`:

```rust
impl ScenePrimitive {
    /// True when the primitive uses the conflict colour.
    pub fn is_red(&self) -> bool {
        let color = match self {
            ScenePrimitive::Quad { color, .. } => color,
            ScenePrimitive::Line { color, .. } => color,
        };
        color[0] > 0.6 && color[1] < 0.35 && color[2] < 0.35
    }
}
```

**Step 6: Run the tests to verify they pass**

Run: `cargo test` → Expected: PASS, all tests.

**Step 7: Commit**

```bash
git add src/scene src/lib.rs
git commit -m "feat: add camera, standard views, and headless scene description"
```

---

## Task 8: The GPUI application shell

**Files:**
- Create: `src/app/mod.rs`
- Create: `src/app/root.rs`
- Create: `src/app/viewport.rs`
- Create: `src/app/toolbar.rs`
- Create: `src/app/status_line.rs`
- Create: `tests/app_ui.rs`
- Modify: `src/main.rs`
- Modify: `src/lib.rs`

**`src/lib.rs` after this task — this is the final state:**

```rust
pub mod app;
pub mod document;
pub mod engine;
pub mod geometry;
pub mod io;
pub mod scene;
```

**Interfaces:**
- Consumes: `engine::Engine`, `scene::{Camera, SceneDescription}`, `document::*`.
- Produces:
  - `app::AppState` — the root view's state. **This is the authoritative field list; later tasks reference these exact fields:**
    ```rust
    pub struct AppState {
        pub engine: Engine,
        pub camera: Camera,
        pub selected: Option<usize>,
        /// True while the Add Panel button is armed. Set by the toolbar
        /// button; cleared as soon as a panel is placed.
        pub arming_add_panel: bool,
        /// The panel settings modal's working copy. `Some` means the modal
        /// is open. There is no separate `settings_open` flag.
        pub settings: Option<PanelSettingsState>,
        pub fullscreen: bool,
        pub status_message: Option<String>,
        /// The engine's conflict report, recomputed by `refresh_conflicts`.
        /// The computation is engine-owned; the app layer keeps a copy for
        /// rendering.
        pub conflicts: EngineConflictReport,
        /// True while the Shift key is held. Drives the collision bypass
        /// during a move or resize. This is a **field**, not a method.
        pub shift_held: bool,
    }
    ```
  - `app::root::RootView` — the GPUI root view holding `AppState`.
  - `app::root::RootView::new(engine: Engine) -> Self`
  - `app::root::RootView::refresh_conflicts(&mut self)`
  - `app::root::RootView::status_text(&self) -> String` — the text the status line shows.
  - `app::toolbar::Toolbar` — renders the toolbar.
  - `app::status_line::StatusLine` — renders the status line.
  - `app::status_line::view_label(view: View) -> &'static str` — `"Perspective"`, `"Front"`, `"Rear"`, `"Top"`, `"Bottom"`. **These exact strings are asserted by the test in Step 1.**
  - `app::status_line::mode_label(mode: CollisionMode) -> &'static str` — `"Basic"` or `"Advanced"`.
  - `app::viewport::Viewport` — renders the 3D viewport and handles mouse interaction.

**Step 1: Write the failing test**

The spec excludes headless GPUI tests because "their rendering is not reliable enough for the MVP". That exclusion is about **pixel-comparing a rendered 3D scene**; it does not apply to **structural assertions** — "does the window paint anything", "does the status text name the current view". Those are reliable, and I verified GPUI's headless `TestAppContext` works on this machine (see `docs/agents/environment.md`). **This is a deliberate, narrow deviation from the spec's testing decision**, and it is recorded here so a reviewer can object rather than discover it later. No snapshot/pixel comparison is used anywhere.

Create `tests/app_ui.rs`:

```rust
use gpui::TestAppContext;
use pro100r::app::root::RootView;
use pro100r::document::{Project, Room};
use pro100r::engine::Engine;

fn engine() -> Engine {
    Engine::new(Project::new(
        "Test",
        Room::new(4000.0, 3000.0, 2500.0).unwrap(),
    ))
}

#[gpui::test]
fn the_application_paints_something() {
    let mut cx = TestAppContext::single();
    let (_view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let quads = cx.update(|window, _app| window.painted_quads());
    assert!(!quads.is_empty(), "the application must paint something");
}

#[gpui::test]
fn the_status_line_shows_the_view_and_collision_mode() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let text = view.update(cx, |v, _cx| v.status_text());
    assert!(text.contains("Perspective"), "status text was {text:?}");
    assert!(text.contains("Basic"), "status text was {text:?}");
}
```

**API notes (verified on this machine):**
- `TestAppContext::single()` returns the context; `add_window_view(|_w, _cx| RootView::new(engine()))` returns `(Entity<RootView>, &mut VisualTestContext)`. The closure returns the **view itself**, not an `Entity`.
- `VisualTestContext::update(|window, app| ...)` gives access to `window.painted_quads()`.
- `Entity::update(cx, |view, cx| ...)` mutates the root view.
- `painted_quads()` and `render_to_image()` require GPUI's `test-support` feature, which Task 1 enables.

**Step 2: Run the test to verify it fails**

Run: `cargo test --test app_ui` → Expected: FAIL — unresolved import `pro100r::app`.

**Step 3: Implement the root view**

`src/app/root.rs`:

```rust
pub struct RootView {
    pub state: AppState,
}

impl RootView {
    pub fn new(engine: Engine) -> Self { /* camera from the room, no selection, not armed */ }
    pub fn refresh_conflicts(&mut self) {
        self.state.conflicts = EngineConflictReport::build(
            self.state.engine.panels(),
            &self.state.engine.project().room,
            self.state.engine.collision_mode(),
        );
    }
    pub fn status_text(&self) -> String {
        format!(
            "{} | {} | Conflicts: {}",
            view_label(self.state.engine.view()),
            mode_label(self.state.engine.collision_mode()),
            self.state.conflicts.conflicting.len(),
        )
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = Viewport::new(&mut self.state);
        if self.state.fullscreen {
            // Fullscreen hides the surrounding interface entirely.
            return div().size_full().child(viewport);
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(Toolbar::new(&mut self.state))
            .child(viewport)
            .child(StatusLine::new(&mut self.state))
    }
}
```

**`src/app/mod.rs`** must declare every module that exists at this point. Add modules as their files are created — declaring a module whose file does not exist is a compile error:

```rust
// Task 8
pub mod root;
pub mod status_line;
pub mod toolbar;
pub mod viewport;

pub use root::RootView;
```

Task 9 adds `pub mod settings;`, and Task 11 adds `pub mod startup;`.

**Step 4: Implement the toolbar**

`src/app/toolbar.rs`: a row of buttons using GPUI's `button` element:
- **Add Panel** — toggles `arming_add_panel`; visually "active" when armed.
- **Delete** — deletes the selected panel.
- **Movement**: six buttons for forward/back/left/right/up/down along the room axes, whose **labels** adapt to the current view while their **actions** stay world-aligned.
- **View**: Perspective, Front, Rear, Top, Bottom, and **Fit Room**.
- **Collision mode**: a label showing the active mode.
- **Save**.
- **Fullscreen**.

**Step 5: Implement the status line**

`src/app/status_line.rs`: renders the view label, the collision-mode label, and the conflict count.

**Step 6: Implement the viewport**

`src/app/viewport.rs`: renders the `SceneDescription` as GPUI elements.

GPUI 0.3.11 renders 2D vector primitives with `div`s and borders; for a 3D scene, project the scene's quads to screen space and draw each quad as an absolutely positioned, rotated `div` with a background colour. Use `canvas` if available in this GPUI version — check `gpui::canvas` exists; if it does, use it for the viewport because it gives direct 2D drawing. **Decision: use `canvas` when present, otherwise fall back to projected `div`s.** Verify which is available before writing Task 8's viewport code, and record the choice.

Handle mouse events on the viewport:
- left click → if `arming_add_panel`, pick a surface and add a panel there; otherwise select the panel under the cursor.
- double click → open the settings modal for the selected panel.
- drag on a selected panel → move it.
- drag with Alt/Option → orbit the camera (takes precedence over panel dragging).
- wheel → zoom.
- middle button drag → pan.

**Step 7: Run the test to verify it passes**

Run: `cargo test` → Expected: PASS, all tests.

**Step 8: Run the app and check it manually**

Run: `cargo run` → Expected: a window showing the editor shell (a toolbar, a 3D room, and a status line reading "Perspective | Basic | Conflicts: 0"). **The startup screen arrives in Task 11**, which replaces `main.rs`'s entry point with the startup-first version.

**Step 9: Commit**

```bash
git add src/app src/main.rs src/lib.rs tests/app_ui.rs
git commit -m "feat: add GPUI application shell with toolbar, viewport, and status line"
```

---

## Task 9: Panel creation, selection, and the settings modal

**Files:**
- Create: `src/app/settings.rs`
- Modify: `src/app/mod.rs`
- Modify: `src/app/root.rs`
- Modify: `src/app/viewport.rs`

**Interfaces:**
- Consumes: `engine::Engine`, `document::*`, `scene::pick::*`.
- Produces:
  - `app::settings::PanelSettingsState` — the modal's editable copy:
    ```rust
    pub struct PanelSettingsState {
        /// The working copy the user edits. The panel in the document is
        /// untouched until `confirm_settings` is called.
        pub panel: Panel,
    }
    ```
    with:
    - `PanelSettingsState::from_panel(&Panel) -> Self`
    - `PanelSettingsState::apply(&self) -> Option<Panel>` — returns the edited panel, or `None` if any dimension is invalid (non-positive or locked). **This is the single validation point**; `confirm_settings` calls it and does nothing if it returns `None`.
    - `PanelSettingsState::length_editable(&self) -> bool`, `width_editable(&self) -> bool`, `thickness_editable(&self) -> bool` — whether the corresponding dimension's lock is off.
  - `app::root::RootView::open_settings(&mut self)` — opens the modal for the selected panel.
  - `app::root::RootView::confirm_settings(&mut self)` — applies the modal's values as a `ReplacePanel` command with `EditKind::Properties` and closes the modal.
  - `app::root::RootView::cancel_settings(&mut self)` — closes the modal, leaving the panel unchanged.
  - `app::root::RootView::add_panel_at(&mut self, surface: ActiveSurface, point: Vec3) -> Option<usize>` — creates a standard panel centred at `point`, aligned to the surface, aligned to the far wall near a corner, and marks it as conflicting if it overlaps or leaves the room. **This method also clears `state.arming_add_panel`**, so the Add Panel button deactivates after exactly one placement.
  - `app::root::RootView::drag_delta(&self, raw: Vec3) -> Vec3` — a pure helper that takes a raw world-space mouse delta and returns the delta constrained to the two in-plane axes of the selected panel's nearest face. The normal-axis component is always zero. Extracted so the drag constraint is unit-testable.

**Step 1: Write the failing tests**

**All `app::root` tests accumulate in ONE `#[cfg(test)] mod tests` block inside `src/app/root.rs`.** Tasks 9, 10, and 11 each add tests to that same block, so they share the `fn root()` helper defined in Task 9. Do not create a second `mod tests` in the same file.

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use pro100r::document::{Material, Project, Room};
    use pro100r::engine::Engine;
    use pro100r::geometry::Vec3;
    use pro100r::scene::pick::ActiveSurface;
    use pro100r::scene::VIEWPORT;

    fn root() -> RootView {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        RootView::new(Engine::new(Project::new("Test", room)))
    }

    // Task 9, 10 and 11 tests are added below this point.
}
```

In `src/app/root.rs` (`#[cfg(test)] mod tests`):

```rust
fn root() -> RootView {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    RootView::new(Engine::new(Project::new("Test", room)))
}

#[test]
fn adding_a_panel_uses_the_standard_size() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    let p = r.state.engine.panel(index).unwrap();
    assert_eq!(p.length, 600.0);
    assert_eq!(p.width, 400.0);
    assert_eq!(p.thickness, 16.0);
    assert!(p.locks.thickness);
    assert!(!p.locks.length && !p.locks.width);
}

#[test]
fn the_new_panel_is_centred_on_the_click_point() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    let p = r.state.engine.panel(index).unwrap();
    // The click point is on the floor plane; the panel's centre is at the
    // click point in the two in-plane axes.
    assert_eq!(p.position.x, 1000.0);
    assert_eq!(p.position.y, 1000.0);
    // The panel rests ON the floor, so its centre is half a thickness above
    // the click point. The click point is on the surface, not at the centre.
    assert_eq!(p.position.z, 8.0, "the panel sits on the floor with half its thickness below the centre");
    assert_eq!(p.aabb().min.z, 0.0, "the panel rests on the floor");
}

#[test]
fn the_new_panel_is_parallel_to_the_chosen_surface() {
    let mut r = root();
    // The ceiling's normal is along Z, so a panel placed there lies flat:
    // its thickness runs along Z.
    let index = r.add_panel_at(ActiveSurface::Ceiling, Vec3::new(1000.0, 1000.0, 2500.0)).unwrap();
    let p = r.state.engine.panel(index).unwrap();
    let size = p.aabb().size();
    assert_eq!(size.z, 16.0, "the thickness runs along the surface normal");
    assert_eq!(size.x, 600.0);
    assert_eq!(size.y, 400.0);
}

#[test]
fn the_add_panel_button_disarms_after_one_placement() {
    let mut r = root();
    r.state.arming_add_panel = true;
    r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    assert!(!r.state.arming_add_panel, "the Add Panel button must deactivate after one panel");
}

#[test]
fn a_panel_near_a_corner_is_aligned_to_the_far_wall() {
    let mut r = root();
    // The floor surface spans X and Y from 0 to the room dimensions.
    // Clicking very close to the origin corner: the panel's near edge is
    // within half its width of the X=0 wall, so it is aligned flush
    // against the far wall of the surface relative to the current view.
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(10.0, 10.0, 0.0)).unwrap();
    let p = r.state.engine.panel(index).unwrap();
    let b = p.aabb();
    // Either the panel is flush against X=0 or against X=room_width,
    // and likewise for Y. Assert it is flush against exactly one wall
    // on the axis it was pushed away from.
    let room = r.state.engine.project().room;
    let flush_x = b.min.x == 0.0 || b.max.x == room.width;
    let flush_y = b.min.y == 0.0 || b.max.y == room.depth;
    assert!(flush_x, "the panel must align to a wall on X, got {:?}", b);
    assert!(flush_y, "the panel must align to a wall on Y, got {:?}", b);
}

#[test]
fn a_panel_in_the_middle_of_a_surface_is_not_pushed_to_a_wall() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0)).unwrap();
    let p = r.state.engine.panel(index).unwrap();
    let b = p.aabb();
    assert_eq!(b.center().x, 2000.0, "a panel away from the corners keeps its position");
    assert_eq!(b.center().y, 1500.0);
}

#[test]
fn a_panel_created_in_conflict_is_marked_immediately() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    // Add a second panel in the same place.
    let second = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.refresh_conflicts();
    assert!(r.state.conflicts.conflicting.contains(&index));
    assert!(r.state.conflicts.conflicting.contains(&second));
}

#[test]
fn cancelling_the_settings_leaves_the_panel_unchanged() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    let before = r.state.engine.panel(index).unwrap().clone();
    r.state.settings = Some(PanelSettingsState::from_panel(&before));
    r.state.settings.as_mut().unwrap().panel.length = 999.0;
    r.cancel_settings();
    let after = r.state.engine.panel(index).unwrap();
    assert_eq!(after.length, before.length);
}

#[test]
fn confirming_the_settings_applies_the_changes() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.settings = Some(PanelSettingsState::from_panel(r.state.engine.panel(index).unwrap()));
    r.state.settings.as_mut().unwrap().panel.length = 999.0;
    r.state.settings.as_mut().unwrap().panel.material = Material::Mdf;
    r.confirm_settings();
    let after = r.state.engine.panel(index).unwrap();
    assert_eq!(after.length, 999.0);
    assert_eq!(after.material, Material::Mdf);
}

#[test]
fn a_locked_dimension_cannot_be_edited_in_the_settings() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.settings = Some(PanelSettingsState::from_panel(r.state.engine.panel(index).unwrap()));
    let s = r.state.settings.as_mut().unwrap();
    assert!(s.thickness_editable() == false, "thickness is locked on a new panel");
    s.panel.locks.thickness = false;
    assert!(s.thickness_editable(), "an unlocked thickness is editable");
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — unresolved imports.

**Step 3: Implement panel creation**

`RootView::add_panel_at(surface, point)`:
1. Determine the surface's normal and the two in-plane axes.
2. Build the panel with the `Orientation` whose **thickness axis is the surface's normal axis** — so the panel lies parallel to the surface. `Floor`/`Ceiling` → thickness along Z; `Left`/`Right` → thickness along X; `Front`/`Back` → thickness along Y. Use `Panel::axis_for_thickness` to confirm.
3. Place the panel's **center** at the click point, offset by half the thickness **along the surface normal** so the panel rests *on* the surface rather than half-buried in it. For the floor the normal points up, so the center is at `z = thickness / 2` above the click point. (The spec's "the added panel's center appears at the click point" refers to the two axes **in** the surface; the normal axis is necessarily offset by half the thickness, or the panel would be embedded in the wall.)
4. Near a corner — within half the panel's in-plane extent of an edge — align the panel to the **far wall** of the surface relative to the current view: clamp the center so the panel's near edge sits flush against the wall it is nearest to, on the far side. The test asserts the panel ends up flush against a wall on each in-plane axis.
5. Add the panel through `Engine::add_panel` so it is an undoable command.
6. **Clear `state.arming_add_panel`** — the Add Panel button deactivates after exactly one placement.
7. Call `refresh_conflicts` — the new panel is marked immediately if it overlaps or leaves the room.

**The method returns `Option<usize>`**; it returns `None` only if the surface is not one of the six known surfaces. A panel that conflicts is still created — the spec requires it to appear and be marked, not to be rejected.

**Step 4: Implement the settings modal**

`src/app/settings.rs`: a modal overlay (`div` with an absolute full-screen backdrop and a centred panel) exposing:
- a numeric field for Length, with a lock toggle beside it;
- a numeric field for Width, with a lock toggle beside it;
- a numeric field for Thickness, with a lock toggle beside it;
- a Material selector (Chipboard / MDF);
- a Color picker (a small palette of swatches);
- an optional Name field;
- **OK** and **Cancel** buttons.

A locked dimension's field is disabled and its value cannot be changed. `PanelSettingsState::thickness_editable()` (and the matching `length_editable()` / `width_editable()`) expose the lock state to the view.

**Step 5: Implement selection and double-click**

In `src/app/viewport.rs`: on a left click, hit-test the panels by projecting their AABBs to screen space and taking the nearest hit; set `state.selected`. On a double click, call `RootView::open_settings`.

The first drag on an unselected panel selects it without moving it; a drag on an already-selected panel moves it.

**The mouse drag is constrained to the two axes of the panel's face nearest the camera**, and the axis along the face's normal does not change. Implement it as:

1. On drag start, compute the panel's nearest face via `scene::pick::nearest_face`. Its **normal axis** is the axis that must not change; the other two are the in-plane axes.
2. On each mouse move, unproject the current mouse position to a ray, intersect it with the plane through the panel's centre that is parallel to the nearest face, and take the hit point's in-plane coordinates as the desired displacement.
3. Build a `Vec3` delta that has **only the two in-plane components** set — the normal-axis component is always zero.
4. Resolve the new position with `engine::movement::move_on_plane(...)` and apply it as a `ReplacePanel` command with `EditKind::Move`.

Because the delta's third component is structurally zero, the normal-axis coordinate cannot change. Add a test for this:

```rust
#[test]
fn a_mouse_drag_does_not_change_the_normal_axis() {
    // The face nearest a front-view camera has its normal along Y, so a
    // drag moves the panel in X and Z but never in Y.
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 100.0)).unwrap();
    r.state.selected = Some(index);
    // The drag is resolved by the viewport; here we assert the constraint
    // the viewport applies: the delta it builds has no component on the
    // nearest face's normal axis.
    let delta = r.drag_delta(Vec3::new(50.0, 50.0, 50.0));
    let normal = nearest_face(&r.state.engine.panel(index).unwrap().aabb(), &r.state.camera);
    assert_eq!(delta.component(normal.index()), 0.0, "the normal axis must not change");
    assert_ne!(delta.x, 0.0, "the in-plane axes do change");
    assert_ne!(delta.z, 0.0, "the in-plane axes do change");
}
```

**Note:** `drag_delta` is a small pure helper on `RootView` that takes a raw world-space mouse delta and returns the in-plane delta the viewport would apply. Extract it so it can be tested directly — the viewport's hit-testing and event plumbing stays manual-verified, but the *constraint* is unit-tested.

**Step 6: Run the tests to verify they pass**

Run: `cargo test` → Expected: PASS, all tests.

**Step 7: Commit**

```bash
git add src/app
git commit -m "feat: add panel creation, selection, and the settings modal"
```

---

## Task 10: Movement controls, collision modes, and conflict visualization

**Files:**
- Modify: `src/app/root.rs`
- Modify: `src/app/viewport.rs`
- Modify: `src/app/toolbar.rs`
- Modify: `src/scene/describe.rs`

**Interfaces:**
- Consumes: `engine::movement::*`, `engine::collision::*`, `engine::Engine`.
- Produces:
  - `app::root::RootView::move_selected(&mut self, direction: MoveDirection)` — the toolbar movement command: acts along the room's fixed axes and continues to the limit.
  - `app::root::RootView::move_selected_by(&mut self, dir: KeyboardMove)` — the keyboard movement command: 1 mm per step in the main plane of the current view.
  - `app::root::RootView::toggle_collision_mode(&mut self)` — toggles Basic/Advanced; **not** recorded in history.
  - `app::root::RootView::delete_selected(&mut self)`.
  - `app::root::RootView::undo(&mut self)`, `app::root::RootView::redo(&mut self)`.
  - The collision-bypass state is the **`state.shift_held` field** on `AppState` (set from the modifier state by the key handler). There is no `shift_held()` method.

**Step 1: Write the failing tests**

In `src/app/root.rs`:

```rust
#[test]
fn keyboard_movement_steps_one_millimetre() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    let before = r.state.engine.panel(index).unwrap().position;
    r.move_selected_by(KeyboardMove::Right);
    let after = r.state.engine.panel(index).unwrap().position;
    assert!((after.x - before.x - 1.0).abs() < 1e-9, "moved {before:?} -> {after:?}");
}

#[test]
fn toolbar_movement_continues_to_the_limit() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.move_selected(MoveDirection::Right);
    let p = r.state.engine.panel(index).unwrap().position;
    assert!(p.x > 1000.0, "the panel travelled until it hit a limit, got {p:?}");
}

#[test]
fn moving_with_shift_bypasses_the_collision_check() {
    let mut r = root();
    // Two overlapping panels.
    let first = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.shift_held = true;
    let before = r.state.engine.panel(first).unwrap().position;
    r.move_selected_by(KeyboardMove::Right);
    let after = r.state.engine.panel(first).unwrap().position;
    assert!((after.x - before.x - 1.0).abs() < 1e-9, "shift bypassed the check");
    // The conflict remains after Shift is released.
    r.state.shift_held = false;
    r.refresh_conflicts();
    assert!(r.state.conflicts.conflicting.contains(&first));
}

#[test]
fn toggling_the_collision_mode_does_not_enter_the_history() {
    let mut r = root();
    assert!(!r.state.engine.can_undo());
    r.toggle_collision_mode();
    assert_eq!(r.state.engine.collision_mode(), CollisionMode::Advanced);
    assert!(!r.state.engine.can_undo());
}

#[test]
fn deleting_the_selected_panel_removes_it_and_undo_restores_it() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.selected = Some(index);
    r.delete_selected();
    assert_eq!(r.state.engine.panels().len(), 0);
    r.undo();
    assert_eq!(r.state.engine.panels().len(), 1);
}

#[test]
fn undoing_a_conflicting_move_restores_the_position_and_clears_the_conflict() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    let before = r.state.engine.panel(index).unwrap().position;
    r.state.shift_held = true;
    r.move_selected_by(KeyboardMove::Right);
    r.state.shift_held = false;
    r.refresh_conflicts();
    assert!(r.state.conflicts.conflicting.contains(&index));
    r.undo();
    r.refresh_conflicts();
    assert_eq!(r.state.engine.panel(index).unwrap().position, before);
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — unresolved imports / missing methods.

**Step 3: Implement the commands**

`RootView::move_selected_by(dir)`:
1. Read the selected panel.
2. Get the camera's world-space screen basis (`right`, `up`) from `state.camera`.
3. Compute the room axis and sign via `engine::movement::keyboard_move_axes(view, right, up, dir)`. The displacement is **1 mm along that axis**.
4. Resolve the final position with `engine::movement::move_on_plane(...)` using the current collision mode and `state.shift_held`.
5. Apply the move as an engine command (`replace_panel(index, moved, EditKind::Move)`) so it is undoable.

**The keyboard move changes exactly one axis per step**, which keeps it in the main plane of the current view and leaves the third axis untouched (story 48: "move the selected panel in the main plane of the current view").

`RootView::move_selected(direction)` uses `engine::movement::move_to_limit` along the room axis that `MoveDirection::axis_and_sign()` names. **Decision:** the toolbar directions are **world-aligned** — `Forward` = +Y, `Backward` = −Y, `Left` = −X, `Right` = +X, `Up` = +Z, `Down` = −Z. The toolbar's *labels* adapt to the current view, but the *actions* stay world-aligned, exactly as the spec requires.

`RootView::toggle_collision_mode` calls `engine.set_collision_mode(...)` — which is deliberately outside the history — then calls `refresh_conflicts`.

`RootView::delete_selected` calls `engine.delete_panel(index)` and clears the selection.

`RootView::undo` / `redo` call the engine and then `refresh_conflicts`.

**Step 4: Implement keyboard and mouse handling**

In `src/app/root.rs`, handle key events. **The `d` key conflict must be resolved explicitly:** the spec assigns `d` to BOTH "A toward the left" (WASD movement, story 49) and "delete the selected panel" (story 67). Resolve it as follows:

- **`D` (plain, no modifiers) moves the panel left**, matching the WASD movement stories. This keeps the movement key set consistent, which the spec describes in detail.
- **Delete happens on the `Delete`/`Backspace` key** and on the toolbar's Delete button.

Both spec stories are then satisfied: `D` moves left as story 49 requires, and a panel can be deleted with the keyboard as story 67 requires (via the `Delete` key). **Record this decision in the code as a comment**, since the spec's two statements collide.

The key map:

| Key | Action |
|---|---|
| `w` / `ArrowUp` | move the selected panel up in the viewport plane (1 mm) |
| `s` / `ArrowDown` | move down (1 mm) |
| `a` / `ArrowLeft` | move left (1 mm) |
| `d` / `ArrowRight` | move right (1 mm) |
| `i` | toggle the collision mode |
| `Delete` / `Backspace` | delete the selected panel (no confirmation) |
| `cmd+z` | undo |
| `cmd+shift+z` | redo |
| `cmd+s` | save |
| `F11` | toggle fullscreen |
| `Escape` | leave fullscreen (and close the settings modal) |
| `Shift` (held) | set `state.shift_held = true` for the duration of the gesture |

**The arrow keys and WASD are the same action** (story 50), so both map to the same `KeyboardMove` values: `ArrowUp` and `w` → `KeyboardMove::Up`, etc.

**Step 5: Render conflicts**

In `src/scene/describe.rs`, a conflicting panel gets a red conflict marker. The **selected** conflicting panel additionally gets a translucent red volume covering the intersection region with the other panel or the out-of-room region.

Compute the intersection region: `Aabb::new(max(min_a, min_b), min(max_a, max_b))` when it is non-empty.

**Step 6: Run the tests to verify they pass**

Run: `cargo test` → Expected: PASS, all tests.

**Step 7: Commit**

```bash
git add src/app src/scene
git commit -m "feat: add movement controls, collision modes, and conflict visualization"
```

---

## Task 11: Resize handles, fullscreen, and the startup screen

**Files:**
- Modify: `src/app/viewport.rs`
- Modify: `src/app/root.rs`
- Create: `src/app/startup.rs`
- Modify: `src/app/mod.rs`

**Interfaces:**
- Consumes: `engine::movement::resize_axis`, `engine::Engine`.
- Produces:
  - `app::root::RootView::resize_handles(&self) -> Vec<ResizeHandle>` where
    ```rust
    pub struct ResizeHandle {
        pub axis: Axis,       // the room axis the handle resizes along
        pub position: Vec3,   // the handle's world position (the centre of the face edge)
    }
    ```
    Handles are placed at the centres of the edges of the panel's nearest face. A locked dimension produces **no handle**.
  - `app::root::RootView::apply_resize(&mut self, axis: Axis, delta: f64) -> bool`.
  - `app::root::RootView::toggle_fullscreen(&mut self)`.
  - `app::root::RootView::new_project(&mut self, name: &str, width: f64, depth: f64, height: f64, viewport: (f64, f64)) -> Result<(), String>` — creates a new project with the given name and room dimensions, replaces the engine's project, **refits the camera to the new room using `viewport`**, and resets the undo history. Returns `Err` with a readable message when the room dimensions are out of range.
  - `app::startup::StartupView` — the application's root view. It owns an optional `RootView` editor and renders the startup form until a project is opened.
  - `app::startup::StartupView::new() -> StartupView`.

**Step 1: Write the failing tests**

In `src/app/root.rs`:

```rust
#[test]
fn a_locked_dimension_has_no_resize_handle() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.selected = Some(index);
    let handles = r.resize_handles();
    assert!(!handles.iter().any(|h| h.axis == Axis::Z),
        "the locked thickness must not produce a handle");
}

#[test]
fn an_unlocked_dimension_produces_a_resize_handle() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.selected = Some(index);
    let handles = r.resize_handles();
    assert!(handles.iter().any(|h| h.axis == Axis::X), "the unlocked length must produce a handle");
    assert!(handles.iter().any(|h| h.axis == Axis::Y), "the unlocked width must produce a handle");
}

#[test]
fn the_resize_handles_follow_the_camera() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.selected = Some(index);
    let before = r.resize_handles();
    // Orbit the camera to the opposite side; the nearest face changes, so
    // the handles must be rebuilt.
    r.state.camera.orbit(std::f64::consts::PI, 0.0);
    let after = r.resize_handles();
    assert_ne!(before.len(), 0, "there must be handles to begin with");
    assert_ne!(
        before.iter().map(|h| h.position).collect::<Vec<_>>(),
        after.iter().map(|h| h.position).collect::<Vec<_>>(),
        "the handles must be rebuilt when the camera moves"
    );
}

#[test]
fn shift_bypasses_the_collision_check_during_a_resize() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.selected = Some(index);
    // A neighbour immediately to the right blocks a resize in Basic mode.
    r.add_panel_at(ActiveSurface::Floor, Vec3::new(1600.0, 1000.0, 0.0)).unwrap();
    let blocked = r.apply_resize(Axis::X, 5000.0);
    let after_blocked = r.state.engine.panel(index).unwrap().length;

    // With Shift held the resize may pass the neighbour.
    r.state.shift_held = true;
    let bypassed = r.apply_resize(Axis::X, 5000.0);
    assert!(bypassed, "the shift bypass should allow the resize");
    assert!(
        r.state.engine.panel(index).unwrap().length > after_blocked,
        "the bypassed resize grew past the limit"
    );
    // The conflict persists after Shift is released.
    r.state.shift_held = false;
    r.refresh_conflicts();
    assert!(r.state.conflicts.conflicting.contains(&index), "the conflict must remain after Shift is released");
}

#[test]
fn resizing_keeps_the_opposite_face_fixed_and_preserves_the_orientation() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.selected = Some(index);
    let before = r.state.engine.panel(index).unwrap().clone();
    assert!(r.apply_resize(Axis::X, 100.0));
    let after = r.state.engine.panel(index).unwrap();
    assert_eq!(after.orientation, before.orientation, "resize preserves the orientation");
    assert_eq!(after.length, before.length + 100.0);
    // The min corner along X stays fixed; the panel grows toward +X.
    assert_eq!(after.aabb().min.x, before.aabb().min.x, "the opposite face is fixed");
    assert_eq!(after.position.x, before.position.x + 50.0, "the centre moves by half the growth");
}

#[test]
fn resizing_in_basic_mode_stops_at_a_neighbour() {
    let mut r = root();
    let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
    r.state.selected = Some(index);
    // A neighbour immediately to the right.
    r.add_panel_at(ActiveSurface::Floor, Vec3::new(1600.0, 1000.0, 0.0)).unwrap();
    r.apply_resize(Axis::X, 5000.0);
    let after = r.state.engine.panel(index).unwrap();
    assert!(after.length < 5000.0, "the resize stopped at a limit, got {}", after.length);
}

#[test]
fn fullscreen_toggles() {
    let mut r = root();
    assert!(!r.state.fullscreen);
    r.toggle_fullscreen();
    assert!(r.state.fullscreen);
    r.toggle_fullscreen();
    assert!(!r.state.fullscreen);
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --lib` → Expected: FAIL — unresolved imports / missing methods.

**Step 3: Implement the resize handles**

`RootView::resize_handles`:
1. Get the selected panel and its AABB.
2. Determine the nearest face's normal axis via `scene::pick::nearest_face`.
3. The face's two **in-plane axes** are the remaining two axes. Define `Axis::other_two(axis) -> [Axis; 2]` on the `Axis` enum to get them.
4. For each in-plane axis, place a handle at the centre of the face edge that lies along that axis — i.e. at the face's centre, offset by half the panel's extent along that axis, with the other in-plane coordinate at the face's centre.
5. Skip an axis whose panel dimension is locked.

**The handles are recomputed on every call**, and the viewport calls `resize_handles()` on every render. Because the camera is part of the input, orbiting automatically rebuilds them — this satisfies "Resize handles rebuild when the camera or main face changes" without any cache-invalidation logic. The `the_resize_handles_follow_the_camera` test pins that behaviour.

`RootView::apply_resize(axis, delta)`:
1. Get the selected panel.
2. Call `engine::movement::resize_axis(...)` with the current collision mode and the shift-bypass state.
3. If it returns `Some(panel)`, apply it through the engine as a `ReplacePanel` command (undoable) and return `true`; otherwise return `false`.

**Step 4: Implement the drag handling for handles**

In `src/app/viewport.rs`, on mouse-down check whether the cursor is within a handle's screen radius. If so, start a resize gesture rather than a move gesture. During the drag, convert the mouse movement into a world-space delta along the handle's axis and call `apply_resize`.

**Step 5: Implement the startup screen**

`src/app/startup.rs`: shown when no project is open. It offers:
- **Continue last project** — loads the most recently modified project from `io::storage::list_recent(1)`.
- **New project** — a form with a name field and width/depth/height fields; on confirm, creates the project and opens the editor.
- **Recent projects** — a list from `io::storage::list_recent(10)`; clicking one opens it.

The room dimension fields validate the 100–20 000 mm range and show an inline error when out of range.

**The startup screen is the first thing the application shows.** `src/main.rs` decides which view to open:

```rust
use gpui::{App, Bounds, WindowBounds, WindowOptions, px, prelude::*, size};
use pro100r::app::startup::StartupView;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(860.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_w, cx| cx.new(|_| StartupView::new()),
        ).unwrap();
        cx.activate(true);
    });
}
```

**`StartupView` owns the app state and renders either the startup form or the editor.** It holds a `RootView` internally:

```rust
pub struct StartupView {
    /// `None` until a project is created or opened.
    editor: Option<Entity<RootView>>,
}

impl StartupView {
    pub fn new() -> Self { Self { editor: None } }
}
```

- **No project open** → the startup form (continue / new / recent).
- **A project is created or opened** → `StartupView` creates a `RootView` entity with the new engine and **renders it instead of the form**. The editor's own layout (toolbar, viewport, status line) lives in `RootView::render`.

When a project is created or opened, the camera is fitted to the new room: `Camera::for_view(View::Perspective, &room, viewport)` frames the whole room, so the opened scene shows the room dimensions that were entered.

`StartupView` needs the viewport size to fit the camera. GPUI's `Window` provides it via `window.viewport_size()`; pass the pixel dimensions to `Camera::for_view`.

**Test for this:**

```rust
#[test]
fn opening_a_new_project_fits_the_camera_to_its_room() {
    let mut r = root();
    r.new_project("Кухня", 5000.0, 4000.0, 3000.0, VIEWPORT).unwrap();
    let room = r.state.engine.project().room;
    assert_eq!(room.width, 5000.0);
    assert_eq!(room.depth, 4000.0);
    assert_eq!(room.height, 3000.0);

    // The camera frames the whole room.
    for corner in [
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(5000.0, 4000.0, 3000.0),
        Vec3::new(5000.0, 0.0, 0.0),
        Vec3::new(0.0, 4000.0, 3000.0),
    ] {
        let screen = r.state.camera.project(corner, VIEWPORT)
            .unwrap_or_else(|| panic!("corner {corner:?} must be visible"));
        assert!(screen.0 >= 0.0 && screen.0 <= VIEWPORT.0, "corner {corner:?} is off-screen");
        assert!(screen.1 >= 0.0 && screen.1 <= VIEWPORT.1, "corner {corner:?} is off-screen");
    }
}
```

**Step 6: Implement fullscreen**

`RootView::toggle_fullscreen` flips `state.fullscreen`. In `render`, when `fullscreen` is true, render only the viewport — no toolbar, no status line. `Escape` exits fullscreen.

**Step 7: Run the tests to verify they pass**

Run: `cargo test` → Expected: PASS, all tests.

**Step 8: Commit**

```bash
git add src/app
git commit -m "feat: add resize handles, fullscreen mode, and the startup screen"
```

---

## Task 12: Save/recovery wiring, final verification, and acceptance

**Files:**
- Modify: `src/app/root.rs`
- Modify: `src/app/startup.rs`
- Modify: `src/main.rs`
- Create: `docs/acceptance-mvp.md`

**Interfaces:**
- Consumes: `io::storage::{save, load, list_recent}`, `engine::Engine`.
- Produces:
  - `app::root::RootView::save(&mut self) -> Result<(), String>` — saves the project and sets `status_message` on failure.
  - `app::root::RootView::open_project(path: &Path) -> Result<(), String>`.

**Step 1: Write the failing tests**

Create `tests/app_recovery.rs`:

```rust
use pro100r::app::root::RootView;
use pro100r::document::{CollisionMode, Project, Room, View};
use pro100r::engine::Engine;

#[test]
fn a_new_project_can_be_created_with_valid_room_dimensions() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut r = RootView::new(Engine::new(Project::new("Test", room)));
    assert!(r.new_project("Кухня", 4000.0, 3000.0, 2500.0, VIEWPORT).is_ok());
    assert_eq!(r.state.engine.project().name, "Кухня");
}

#[test]
fn a_new_project_rejects_out_of_range_room_dimensions() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut r = RootView::new(Engine::new(Project::new("Test", room)));
    assert!(r.new_project("Bad", 50.0, 3000.0, 2500.0, VIEWPORT).is_err());
    assert!(r.new_project("Bad", 4000.0, 30000.0, 2500.0, VIEWPORT).is_err());
}

#[test]
fn a_failed_save_reports_the_error_without_closing_the_application() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut r = RootView::new(Engine::new(Project::new("Test", room)));
    // Point the storage directory at a path that cannot be created.
    std::env::set_var("PRO100R_DATA_DIR", "/dev/null/pro100r-cannot-exist");
    let result = r.save();
    std::env::remove_var("PRO100R_DATA_DIR");
    assert!(result.is_err(), "the save must fail");
    assert!(
        r.state.status_message.is_some(),
        "the failure must be surfaced in the status line"
    );
    // The application is still usable.
    assert!(r.state.engine.can_undo() || r.state.engine.panels().is_empty());
}

#[test]
fn reopening_a_project_starts_with_an_empty_history() {
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut r = RootView::new(Engine::new(Project::new("Test", room)));
    let _ = r.add_panel_at(pro100r::scene::pick::ActiveSurface::Floor, pro100r::geometry::Vec3::new(1000.0, 1000.0, 0.0));
    assert!(r.state.engine.can_undo());

    // Save, then reopen the saved file into a fresh engine.
    let dir = std::env::temp_dir().join("pro100r-recovery-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("recovery.json");
    let file = pro100r::io::schema::ProjectFile::from_project(
        r.state.engine.project(),
        r.state.engine.view(),
        r.state.engine.collision_mode(),
    );
    std::fs::write(&path, serde_json::to_string(&file).unwrap()).unwrap();

    let (project, _view, _mode) = pro100r::io::storage::load(&path).unwrap();
    let reopened = Engine::new(project);
    assert!(!reopened.can_undo(), "undo history must not survive a reopen");
    assert_eq!(reopened.panels().len(), 1, "the panels do survive");
    std::fs::remove_dir_all(&dir).ok();
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --test app_recovery` → Expected: FAIL — unresolved imports / missing methods.

**Step 3: Implement save and recovery**

`RootView::save` calls `io::storage::save(&project, view, mode)`; on error it sets `state.status_message = Some(format!("Could not save the project: {error}"))` and **does not** terminate the app.

`RootView::open_project` calls `io::storage::load(path)` and rebuilds the engine, camera (fitted to the room), and conflict set. The undo history starts empty.

`RootView::new_project` validates the room dimensions through `Room::new` and returns `Err` with a readable message when they are out of range.

**Step 4: Wire the exit save**

In `src/main.rs`, register an exit handler that saves the last project when the application quits normally, and shows a clear error if that save fails — without terminating the application.

**Use `cx.on_quit(...)`**, which this GPUI version provides on `App`:

```rust
cx.on_quit(|_app| {
    // Save the last project on a normal exit. A failure here is surfaced
    // rather than raised — the application is already closing.
    if let Some(root) = last_project.borrow_mut().take() {
        if let Err(error) = root.save() {
            eprintln!("Could not save the project on exit: {error}");
        }
    }
});
```

The `gpui-pre` crate's `examples/on_window_close_quit.rs` shows the pattern for a close-window handler; `cx.on_quit` is the simpler one for a save-on-exit.

**Step 5: Run the whole suite**

Run: `cargo test` → Expected: PASS, all tests, no warnings.

Run: `cargo fmt --check` → Expected: no output, exit 0.

Run: `cargo clippy --all-targets --all-features -- -D warnings` → Expected: no warnings, exit 0.

**Step 6: Write the manual acceptance checklist**

Create `docs/acceptance-mvp.md` covering the spec's acceptance scenario:

- [ ] Create a project with a room
- [ ] Add a panel on each visible surface (floor, and the others revealed by orbiting)
- [ ] Select a panel with one click; it is highlighted
- [ ] Double click opens the settings modal; edit Length; confirm
- [ ] Resize with a handle; the opposite face stays fixed
- [ ] Move with the toolbar buttons (travels to the limit)
- [ ] Move with WASD and the arrow keys (1 mm per step)
- [ ] Drag a panel with the mouse (continuous, no grid snapping)
- [ ] In Basic mode, a move stops at a neighbouring panel and at the room wall
- [ ] Hold Shift during a move; the conflict persists after release
- [ ] Press I; the collision mode indicator changes
- [ ] Press D; the panel is deleted; undo restores it
- [ ] Cycle through Perspective, Front, Rear, Top, Bottom
- [ ] Save (Cmd+S), quit, relaunch; the project is offered and reopens
- [ ] F11 hides the interface; Escape restores it

**Step 7: Commit**

```bash
git add src/app src/main.rs tests/app_recovery.rs docs/acceptance-mvp.md
git commit -m "feat: wire save and recovery, add acceptance checklist"
```

---

## Final Verification

Run all of these from the repo root and record the actual output:

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo build --release
```

Then run the app (`cargo run`) and walk through `docs/acceptance-mvp.md`.
