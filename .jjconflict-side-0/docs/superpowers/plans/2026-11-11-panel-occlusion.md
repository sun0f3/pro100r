# Panel Occlusion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Paint non-intersecting panels in a geometric back-to-front order so a nearer panel always covers a farther one at any camera angle, and prove it with an independent pixel oracle over the saved `qqq` project.

**Architecture:** A new `src/scene/order.rs` computes a paint order from `&[Aabb]` and the `Camera`: pairwise silhouettes (near-plane-clipped, projected convex hulls) are tested for positive-area overlap with a separating-axis test, a box separating-axis test gives each compared pair its far→near edge, and Kahn's algorithm with a depth-keyed fallback emits the back-to-front order. `SceneDescription::build` iterates that order instead of `project.panels`, so a panel's faces, edges, and overlays stay one contiguous run. `tests/scene_occlusion.rs` verifies the result with a ray-cast oracle that never calls the ordering code.

**Tech Stack:** Rust 1.98.1 (pinned by `rust-toolchain.toml`), the `pro100r` library crate, `cargo test` / `cargo fmt` / `cargo clippy`. No GPUI in `src/scene`.

**Spec:** `docs/adr/0005-panel-paint-order.md` is the contract. `.scratch/panel-occlusion/issues/01-front-behind-rule.md` holds the exact predicate, cycle rule, and the `qqq` expectation. `.scratch/panel-occlusion/issues/02-camera-sweep-oracle.md` holds the verification design. Read all three first; where this plan and the spec disagree, the spec wins.

## Global Constraints

- Units are millimetres, `f64`. `Panel::position` is the panel's centre; `Aabb::min`/`Aabb::max` are corners. Touching is **not** overlapping (`Aabb::overlaps` is strict).
- The room occupies `[0, width] × [0, depth] × [0, height]`.
- `src/scene` must not mention GPUI: `tests/no_gpu_in_domain.rs` fails on `use gpui`, `extern crate gpui`, or `gpui::` under `src/{geometry,document,engine,io,scene}`.
- Every task ends green on all three, run from the repository root:
  - `cargo test`
  - `cargo fmt --check`
  - `cargo clippy --all-targets --all-features -- -D warnings`
- Tests are deterministic: no RNG, no time, no GPU/window, no golden images, and no reads from `~/Library/Application Support`. The `qqq` project is checked in as a fixture.
- Do not change panel geometry, project serialization, `scene::pick`, conflict computation or styling, room/grid/axis/shadow painting, or resize handles.
- Panels are atomic draw groups: a panel's faces, edges, hover and selection styling, and conflict markers are emitted together.
- `docs/adr/0005-panel-paint-order.md` and `GLOSSARY.md` already record the contract and the terms **Paint order** and **Panel group**. Do not rewrite them.

## Review Focus

The spec's silence on these inputs is not permission for them to break. Each line names the task whose test pins it.

1. **Panels that only touch** — the ordinary cabinet joint, and the exact shape of the `qqq` bug: the nearer panel must paint after the panel it abuts, at the shipped camera. (Task 2)
2. **A camera crossing a separating plane** — the winner must be right on both sides immediately before and after the plane is crossed, where the shared footprint has shrunk to zero area. (Task 4)
3. **Panels straddling or behind the near plane** — clipping must not panic, must keep a partially visible panel's footprint, and must add no ordering for a pair that shares no pixel. (Task 1)
4. **Coplanar, coincident faces** — the order must be deterministic and the oracle's quad→panel map must be unique, with no colour or plane-containment heuristics. (Tasks 2 and 3)
5. **Selection, hover, and conflict styling** — each overlay must stay inside its own panel group, never split or reordered into a neighbour's run. (Task 2)

---

### Task 1: The panel paint order module

**Files:**
- Create: `src/scene/order.rs`
- Modify: `src/scene/mod.rs:1-6` (add `pub mod order;` between `camera` and `describe`)

**Interfaces:**
- Consumes: `crate::geometry::{Aabb, Vec3}`, `crate::scene::camera::{Camera, Projection, VIEWPORT}`.
- Produces: `pub fn paint_order(boxes: &[Aabb], camera: &Camera) -> Vec<usize>` — every index of `boxes` exactly once, back-to-front. Private helpers in `order.rs`: `fn footprint(box: &Aabb, camera: &Camera) -> Vec<(f64, f64)>`, `fn silhouettes_overlap(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool`, `fn in_front(a: &Aabb, b: &Aabb, camera: &Camera) -> Option<bool>`, `fn order_from_constraints(n: usize, edges: &[(usize, usize)], depth: &[f64]) -> Vec<usize>`.

- [ ] **Step 1: Write the failing tests**

Append this test module to `src/scene/order.rs` (create the file with only the module doc and this module first):

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Room, View};

    fn box_at(min: [f64; 3], max: [f64; 3]) -> Aabb {
        Aabb::new(
            Vec3::new(min[0], min[1], min[2]),
            Vec3::new(max[0], max[1], max[2]),
        )
    }

    fn room() -> Room {
        Room::new(4000.0, 3000.0, 2500.0).unwrap()
    }

    /// The camera the app builds for the saved `qqq` project.
    fn shipped_camera() -> Camera {
        Camera::for_view(View::Perspective, &room(), VIEWPORT)
    }

    /// On +X, looking along -X, no perspective.
    fn orthographic_from_plus_x() -> Camera {
        Camera {
            target: Vec3::ZERO,
            distance: 1000.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Orthographic,
        }
    }

    /// `qqq` in document order: 0 = near vertical A, 1 = far vertical B,
    /// 2 = bottom horizontal C. The AABBs are the fixture's exact values.
    fn qqq_boxes() -> [Aabb; 3] {
        [
            box_at(
                [589.7303025918791, 2400.0, 0.0],
                [605.7303025918791, 3000.0, 1545.1617345545296],
            ),
            box_at(
                [29.927436180812947, 2370.7750854566657, 0.0],
                [45.92743618081295, 3000.0, 1681.8827847020602],
            ),
            box_at(
                [45.92743618081295, 2540.2249419721616, 0.0],
                [589.7303025918791, 2940.2249419721616, 16.0],
            ),
        ]
    }

    #[test]
    fn the_qqq_assembly_paints_bottom_before_near_vertical() {
        // A touches C at x = 589.73 and C touches B at x = 45.93; the shipped
        // camera is on A's side, so the paint order is B, C, A.
        assert_eq!(paint_order(&qqq_boxes(), &shipped_camera()), vec![1, 2, 0]);
    }

    #[test]
    fn every_panel_is_emitted_exactly_once() {
        let order = paint_order(&qqq_boxes(), &shipped_camera());
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![0, 1, 2]);
    }

    #[test]
    fn orthographic_depth_puts_the_camera_side_panel_in_front() {
        let near = box_at([20.0, -50.0, -50.0], [30.0, 50.0, 50.0]);
        let far = box_at([0.0, -50.0, -50.0], [10.0, 50.0, 50.0]);
        assert_eq!(
            paint_order(&[near, far], &orthographic_from_plus_x()),
            vec![1, 0]
        );
    }

    #[test]
    fn a_camera_between_two_panels_adds_no_ordering() {
        // Position (50, 0, 0), looking along -X; the panels sit on both sides.
        let camera = Camera {
            target: Vec3::new(-50.0, 0.0, 0.0),
            distance: 100.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Perspective,
        };
        let low = box_at([20.0, -50.0, -50.0], [30.0, 50.0, 50.0]);
        let high = box_at([70.0, -50.0, -50.0], [80.0, 50.0, 50.0]);
        assert_eq!(in_front(&low, &high, &camera), None);
        // Only the depth fallback remains: x = 25 is farther than x = 75.
        assert_eq!(paint_order(&[low, high], &camera), vec![0, 1]);
    }

    #[test]
    fn a_camera_on_the_shared_face_is_deterministic() {
        // Position (10, 0, 0) is exactly the shared face of the two boxes;
        // the high box is in front.
        let camera = Camera {
            target: Vec3::new(-20.0, 0.0, 0.0),
            distance: 30.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Perspective,
        };
        let low = box_at([0.0, -50.0, -50.0], [10.0, 50.0, 50.0]);
        let high = box_at([10.0, -50.0, -50.0], [20.0, 50.0, 50.0]);
        assert_eq!(in_front(&low, &high, &camera), Some(false));
    }

    #[test]
    fn zero_area_silhouette_contact_adds_no_ordering() {
        // Same x and z, separated in y: from +X their silhouettes only touch.
        let lower = box_at([0.0, -50.0, -50.0], [10.0, 0.0, 50.0]);
        let upper = box_at([0.0, 0.0, -50.0], [10.0, 50.0, 50.0]);
        let camera = orthographic_from_plus_x();
        assert!(!silhouettes_overlap(
            &footprint(&lower, &camera),
            &footprint(&upper, &camera)
        ));
    }

    #[test]
    fn a_cycle_is_broken_by_the_depth_key() {
        // 0 -> 1 -> 2 -> 0 has no painter's order; the largest depth goes first.
        assert_eq!(
            order_from_constraints(3, &[(0, 1), (1, 2), (2, 0)], &[10.0, 20.0, 30.0]),
            vec![2, 0, 1]
        );
    }

    #[test]
    fn equal_depth_ties_follow_the_project_index() {
        assert_eq!(
            order_from_constraints(3, &[], &[5.0, 5.0, 5.0]),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn a_panel_straddling_the_near_plane_still_has_a_footprint() {
        // Position (-0.3, 0, 0) looking along +X; the near plane at 0.5 mm
        // cuts into the panel that starts at x = 0.
        let camera = Camera {
            target: Vec3::new(49.7, 0.0, 0.0),
            distance: 50.0,
            yaw: std::f64::consts::PI,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Perspective,
        };
        let panel = box_at([0.0, -50.0, -50.0], [100.0, 50.0, 50.0]);
        assert!(!footprint(&panel, &camera).is_empty());
        assert_eq!(paint_order(&[panel], &camera), vec![0]);
    }
}
```

- [ ] **Step 2: Run the tests, expect a compile failure**

Run: `cargo test --lib scene::order`
Expected: FAIL — `failed to resolve: could not find 'order' in 'scene'` (the module and its functions do not exist yet).

- [ ] **Step 3: Implement the module**

Add `pub mod order;` to `src/scene/mod.rs`, then write `src/scene/order.rs` with this module doc and behaviour:

```
//! Geometric panel paint order.
//!
//! The Viewport has no depth buffer: a nearer Panel is visible only because it
//! paints after a farther one. Pairs whose silhouettes overlap with positive
//! area are ordered by the separating axis between their boxes; pairs that
//! share no pixel are left to the centre-depth fallback. The result is exact
//! for non-intersecting panels and deterministic for the rest.
```

`paint_order(boxes, camera)`:

1. `let depth = boxes.iter().map(|b| camera.depth(b.center())).collect::<Vec<_>>();`
2. `let footprints: Vec<Vec<(f64, f64)>> = boxes.iter().map(|b| footprint(b, camera)).collect();` — once per panel, not once per pair.
3. For every pair `i < j`, if either footprint has fewer than 3 points, or `!silhouettes_overlap(&footprints[i], &footprints[j])`, continue.
4. `match in_front(&boxes[i], &boxes[j], camera)`:
   - `Some(true)` → `edges.push((j, i))` (j is farther, i nearer);
   - `Some(false)` → `edges.push((i, j))`;
   - `None` → nothing.
5. `order_from_constraints(boxes.len(), &edges, &depth)`

`in_front(a, b, camera)` — the exact rule from issue 01:

```rust
const TOUCHING_EPSILON: f64 = 1e-9; // millimetres

// Axis with the largest gap between the two boxes; ties go to X, then Y, then
// Z. Touching within TOUCHING_EPSILON counts as disjoint: fixture and drag
// values are computed floats, so an exact seam is not guaranteed.
let mut chosen: Option<(usize, f64)> = None;
for axis in 0..3 {
    let (a_min, a_max) = (a.min.component(axis), a.max.component(axis));
    let (b_min, b_max) = (b.min.component(axis), b.max.component(axis));
    let candidate = if a_max <= b_min + TOUCHING_EPSILON {
        Some((axis, b_min - a_max))
    } else if b_max <= a_min + TOUCHING_EPSILON {
        Some((axis, a_min - b_max))
    } else {
        None
    };
    if let Some((candidate_axis, gap)) = candidate {
        if chosen.is_none_or(|(_, best)| gap > best) {
            chosen = Some((candidate_axis, gap));
        }
    }
}
let Some((axis, _)) = chosen else { return None }; // the boxes intersect
let (low, high) = if a.max.component(axis) <= b.min.component(axis) + TOUCHING_EPSILON {
    (a, b)
} else {
    (b, a)
};
```

Then:

- The camera's component on `axis` is `component`. If `camera.is_orthographic()`: let `f = camera.view_direction().component(axis)`; `f < 0.0` → high in front, `f > 0.0` → low in front, `f == 0.0` → `None` (a parallel ray cannot hit both).
- Perspective: let `c = camera.position().component(axis)`; `c >= high.min.component(axis)` → high in front; else `c <= low.max.component(axis) + TOUCHING_EPSILON` → low in front; else `None` (the camera lies in the gap). Keep this branch order: a camera exactly on the shared face resolves to the high box.
- Return `Some(true)` when `a` is the in-front box and `Some(false)` when `b` is; `Some(true)` means **a must paint after b**.

`footprint(box, camera)`:

1. Build the box's 8 corners from `min`/`max` and the 12 undirected corner-index pairs used by `describe::box_edges`: `(0,1) (1,2) (2,3) (3,0) (4,5) (5,6) (6,7) (7,4) (0,4) (1,5) (2,6) (3,7)`, with corner order `(min,min,min) (max,min,min) (max,max,min) (min,max,min) (min,min,max) (max,min,max) (max,max,max) (min,max,max)`.
2. For each undirected edge, clip the two-point segment with `camera.clip_polygon_near(&[from, to])` and collect both surviving points. An edge crossing the near plane contributes its clipped endpoint, so the union is exactly the clipped box's vertices.
3. Project every collected point with `camera.project(point, VIEWPORT)`; skip `None`.
4. Return the 2D convex hull of the projected points (monotone chain; drop collinear points). Fewer than 3 points → empty `Vec` (the box is entirely behind the near plane).
5. Compare projected coordinates with `f64::total_cmp` so the hull is deterministic. The projection's scale and aspect cancel in the overlap test, so `VIEWPORT` is a fixed, arbitrary choice.

`silhouettes_overlap(a, b)`: for every edge of `a` and every edge of `b`, take the edge normal `(-dy, dx)` and project both hulls onto it. If for any normal `a_max <= b_min + eps` or `b_max <= a_min + eps` with `eps = 1e-9`, return `false`; slide contact with zero area must not count. Otherwise `true`.

`order_from_constraints(n, edges, depth)`:

```rust
// Kahn's algorithm, farthest first. `key(i) = (depth[i], -i)`: the largest
// depth wins; on an exact tie the smaller project index wins.
let mut indegree = vec![0usize; n];
let mut outgoing = vec![Vec::<usize>::new(); n];
for &(far, near) in edges {
    outgoing[far].push(near);
    indegree[near] += 1;
}
let key = |index: usize| (depth[index], std::cmp::Reverse(index));
let mut emitted = vec![false; n];
let mut order = Vec::with_capacity(n);
for _ in 0..n {
    let next = (0..n)
        .filter(|&index| !emitted[index] && indegree[index] == 0)
        .max_by(|&a, &b| key(a).partial_cmp(&key(b)).unwrap())
        .or_else(|| {
            // A cycle: no correct painter's order exists, so the fallback is
            // chosen for determinism, not visual optimality.
            (0..n)
                .filter(|&index| !emitted[index])
                .max_by(|&a, &b| key(a).partial_cmp(&key(b)).unwrap())
        });
    let Some(next) = next else { break };
    emitted[next] = true;
    order.push(next);
    for &other in &outgoing[next] {
        indegree[other] -= 1;
    }
}
order
```

Note `partial_cmp` cannot fail here (finite geometry); prefer `total_cmp` on a `(f64, i32)` tuple if clippy objects.

- [ ] **Step 4: Run the tests**

Run: `cargo test --lib scene::order`
Expected: PASS — 9 tests.

- [ ] **Step 5: Format and lint**

Run: `cargo fmt --check` → PASS.
Run: `cargo clippy --all-targets --all-features -- -D warnings` → PASS.

- [ ] **Step 6: Commit**

```bash
git add src/scene/order.rs src/scene/mod.rs
git commit -m "feat(scene): compute a geometric panel paint order"
```

---

### Task 2: Paint the scene in that order, and pin the `qqq` regression

**Files:**
- Create: `tests/fixtures/qqq.json`
- Create: `tests/scene_occlusion.rs`
- Modify: `src/scene/describe.rs` (the panel loop in `SceneDescription::build`, plus its doc comment)

**Interfaces:**
- Consumes: `pro100r::scene::order::paint_order(&[Aabb], &Camera)`, `pro100r::io::storage::load(&Path)`, and the public `scene::describe`/`scene::camera` types.
- Produces (test helpers other tasks reuse): `fn qqq_project() -> Project`, `fn faces(&Aabb) -> [[Vec3; 4]; 6]`, `fn quad_key(&[Vec3; 4]) -> QuadKey`, `fn quad_owners(&Project) -> QuadOwners`, `fn quad_owner_runs(&SceneDescription, &QuadOwners) -> Vec<usize>`, `fn scene_for(&Project, &Camera, &SceneOptions, &EngineConflictReport) -> SceneDescription`.

- [ ] **Step 1: Add the fixture**

Create `tests/fixtures/qqq.json` with the saved project (schema version 1). Its document order is A (near vertical), B (far vertical), C (bottom horizontal); A and C share the plane `x = 589.73`, B and C share `x = 45.93`:

```json
{
  "schema_version": 1,
  "name": "qqq",
  "room": { "width": 4000.0, "depth": 3000.0, "height": 2500.0 },
  "panels": [
    {
      "position": [597.7303025918791, 2700.0, 772.5808672772648],
      "length": 600.0,
      "width": 1545.1617345545296,
      "thickness": 16.0,
      "orientation": "LengthAlongYWidthAlongZ",
      "material": "Chipboard",
      "color": [210, 180, 140],
      "name": null,
      "locks": { "length": false, "width": false, "thickness": true }
    },
    {
      "position": [37.92743618081295, 2685.387542728333, 840.9413923510301],
      "length": 629.2249145433341,
      "width": 1681.8827847020602,
      "thickness": 16.0,
      "orientation": "LengthAlongYWidthAlongZ",
      "material": "Chipboard",
      "color": [210, 180, 140],
      "name": null,
      "locks": { "length": false, "width": false, "thickness": true }
    },
    {
      "position": [317.828869386346, 2740.2249419721616, 8.0],
      "length": 543.8028664110661,
      "width": 400.0,
      "thickness": 16.0,
      "orientation": "LengthAlongX",
      "material": "Chipboard",
      "color": [210, 180, 140],
      "name": null,
      "locks": { "length": false, "width": false, "thickness": true }
    }
  ],
  "view": "Perspective",
  "collision_mode": "Basic"
}
```

- [ ] **Step 2: Write the failing regression and atomicity tests**

Create `tests/scene_occlusion.rs` with the helpers and two tests below.

```rust
use std::collections::HashMap;
use std::path::Path;

use pro100r::document::{Project, View};
use pro100r::engine::collision::EngineConflictReport;
use pro100r::geometry::{Aabb, Vec3};
use pro100r::io::storage;
use pro100r::scene::camera::{Camera, VIEWPORT};
use pro100r::scene::describe::{SceneDescription, SceneOptions, ScenePrimitive};

/// A quad's corners as order-independent bit patterns.
type QuadKey = [[u64; 3]; 4];
/// Quad corners → panel index.
type QuadOwners = HashMap<QuadKey, usize>;

/// The checked-in `qqq` fixture; never the user's data directory.
fn qqq_project() -> Project {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/qqq.json");
    let (project, _view, _mode) = storage::load(&path).expect("the qqq fixture must load");
    project
}

/// The six faces of a panel box, in `describe::box_faces` order. The oracle
/// must recognise painted quads by exact corners, not by colour or plane.
fn faces(aabb: &Aabb) -> [[Vec3; 4]; 6] {
    // +Z, -Z, +X, -X, +Y, -Y — copy the corner lists from the private
    // `describe::box_faces` helper by name, not by line number.
    todo!()
}

/// Order-independent key for a quad's corners: bit patterns, sorted.
fn quad_key(corners: &[Vec3; 4]) -> QuadKey {
    let mut key = [[0u64; 3]; 4];
    for (slot, corner) in corners.iter().enumerate() {
        key[slot] = [corner.x.to_bits(), corner.y.to_bits(), corner.z.to_bits()];
    }
    key.sort_unstable();
    key
}

/// Quad corners → panel index. Panics when two panels share a face exactly:
/// the oracle needs a unique owner, and the fixture has none.
fn quad_owners(project: &Project) -> QuadOwners {
    let mut owners = HashMap::new();
    for (index, panel) in project.panels.iter().enumerate() {
        for face in faces(&panel.aabb()) {
            let previous = owners.insert(quad_key(&face), index);
            assert!(
                previous.is_none(),
                "two panels share a face quad: {previous:?} and {index}"
            );
        }
    }
    owners
}

/// Panel indices in quad-paint order, consecutive duplicates collapsed.
fn quad_owner_runs(
    scene: &SceneDescription,
    owners: &QuadOwners,
) -> Vec<usize> {
    let mut runs = Vec::new();
    for primitive in &scene.primitives {
        let ScenePrimitive::Quad { corners, .. } = primitive else {
            continue;
        };
        let Some(&owner) = owners.get(&quad_key(corners)) else {
            continue;
        };
        if runs.last() != Some(&owner) {
            runs.push(owner);
        }
    }
    runs
}

fn scene_for(
    project: &Project,
    camera: &Camera,
    options: &SceneOptions,
    conflicts: &EngineConflictReport,
) -> SceneDescription {
    SceneDescription::build(project, camera, conflicts, options)
}

#[test]
fn qqq_paints_the_near_vertical_panel_last() {
    let project = qqq_project();
    let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    let scene = scene_for(
        &project,
        &camera,
        &SceneOptions::new(View::Perspective),
        &EngineConflictReport::default(),
    );
    let order = quad_owner_runs(&scene, &quad_owners(&project));
    assert_eq!(
        order,
        vec![1, 2, 0],
        "qqq must paint the far vertical panel (1) before the bottom panel (2) \
         before the near vertical panel (0); got {order:?}"
    );
}

#[test]
fn overlays_stay_inside_their_panel_group() {
    let project = qqq_project();
    let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    let mut options = SceneOptions::new(View::Perspective);
    options.selection = vec![0];
    options.hover = Some(1);
    let mut conflicts = EngineConflictReport::default();
    conflicts.conflicting.insert(1);
    let scene = scene_for(&project, &camera, &options, &conflicts);
    let runs = quad_owner_runs(&scene, &quad_owners(&project));
    assert_eq!(
        runs,
        vec![1, 2, 0],
        "selection, hover, and conflict styling must not split a panel group \
         or change the paint order; got {runs:?}"
    );
}
```

Implement `faces` by copying the six corner arrays from `describe::box_faces` verbatim (order `[+Z, -Z, +X, -X, +Y, -Y]`). `quad_key` sorts the bit patterns, so the array order inside `faces` does not matter for matching.

- [ ] **Step 3: Run the tests, expect failures**

Run: `cargo test --test scene_occlusion`
Expected: both tests FAIL — `qqq_paints_the_near_vertical_panel_last` gets `[0, 1, 2]` (document order), and `overlays_stay_inside_their_panel_group` likewise.

- [ ] **Step 4: Wire the order into `SceneDescription::build`**

In `src/scene/describe.rs`, replace the loop header at line 144 (`for (index, panel) in project.panels.iter().enumerate() {`) with:

```rust
// Panels paint back to front, not in document order: with no depth buffer
// the last group painted is the one on top. Faces, edges, selection and
// conflict markers stay one contiguous group per panel.
let boxes: Vec<Aabb> = project.panels.iter().map(Panel::aabb).collect();
let order = crate::scene::order::paint_order(&boxes, camera);
for index in order {
    let panel = &project.panels[index];
```

Everything inside the loop stays byte-for-byte the same; `index` is still the project index, so `options.is_selected(index)`, `conflicts.conflicting.contains(&index)`, and `conflict_region(index, ...)` keep working. Update the `build` doc comment: replace "then every panel with lit faces" with "then every panel in paint order with lit faces".

- [ ] **Step 5: Run the tests, expect a pass**

Run: `cargo test --test scene_occlusion`
Expected: PASS — `qqq_paints_the_near_vertical_panel_last` sees `[1, 2, 0]`.

Then run the existing scene tests: `cargo test --lib scene::` → PASS (the describe tests do not assume panel order).

- [ ] **Step 6: Format, lint, commit**

Run `cargo fmt --check` and `cargo clippy --all-targets --all-features -- -D warnings` → PASS.

```bash
git add tests/fixtures/qqq.json tests/scene_occlusion.rs src/scene/describe.rs
git commit -m "fix(scene): paint panels back to front instead of in document order"
```

---

### Task 3: The independent pixel oracle

**Files:**
- Modify: `tests/scene_occlusion.rs` (append helpers and tests; reuse Task 2's helpers)

**Interfaces:**
- Consumes: `pro100r::scene::pick::ray_aabb(origin, direction, &Aabb) -> Option<f64>`, `Camera::unproject`, `Camera::clip_polygon_near`, `Camera::project`, `Project::room.bounds()`, and Task 2's `qqq_project`, `faces`, `quad_key`, `quad_owners`, `scene_for`.
- Produces (test helpers, used again by Task 4): `fn check_all(&Project, &SceneDescription, &QuadOwners, &Camera) -> Result<(), String>`, `fn projected_polygon(&Camera, &[Vec3]) -> Option<Vec<(f64, f64)>>`, `fn flip_cameras` is Task 4's own.

- [ ] **Step 1: Write the oracle helpers and the sweep**

Add `Projection` and `ray_aabb` to the top import block of `tests/scene_occlusion.rs`:

```rust
use pro100r::scene::camera::Projection;
use pro100r::scene::pick::ray_aabb;
```

Then append to the file:

```rust
/// Screen sample grid: 24 × 18 cell centres.
const GRID: (usize, usize) = (24, 18);
/// Two panel hits within this fraction of the room diagonal are a shared face.
const DEPTH_TOLERANCE_FRACTION: f64 = 1e-6;
/// A projected quad of (almost) zero area covers nothing.
const DEGENERATE_AREA: f64 = 1e-6; // px²
/// Faces flatter than this are edge-on and are not point-sampled.
const FACE_MIN_AREA: f64 = 1.0; // px²
const NUDGE_PIXELS: f64 = 0.3;

fn grid_points() -> Vec<(f64, f64)> {
    let mut points = Vec::with_capacity(GRID.0 * GRID.1);
    for row in 0..GRID.1 {
        for column in 0..GRID.0 {
            points.push((
                (column as f64 + 0.5) * VIEWPORT.0 / GRID.0 as f64,
                (row as f64 + 0.5) * VIEWPORT.1 / GRID.1 as f64,
            ));
        }
    }
    points
}

/// The quad's polygon after near-plane clipping and projection; `None` when
/// it clips away or a vertex is behind a perspective camera.
fn projected_polygon(camera: &Camera, corners: &[Vec3]) -> Option<Vec<(f64, f64)>> {
    let clipped = camera.clip_polygon_near(corners);
    if clipped.len() < 3 {
        return None;
    }
    clipped
        .iter()
        .map(|corner| camera.project(*corner, VIEWPORT))
        .collect()
}

fn polygon_area2(polygon: &[(f64, f64)]) -> f64 {
    let mut twice = 0.0;
    for (index, &(ax, ay)) in polygon.iter().enumerate() {
        let (bx, by) = polygon[(index + 1) % polygon.len()];
        twice += ax * by - bx * ay;
    }
    twice
}

/// Sign-agnostic point-in-convex-polygon test; the winding depends on the
/// face orientation, so accept either.
fn point_in_convex_polygon(point: (f64, f64), polygon: &[(f64, f64)]) -> bool {
    let mut positive = false;
    let mut negative = false;
    for (index, &(ax, ay)) in polygon.iter().enumerate() {
        let (bx, by) = polygon[(index + 1) % polygon.len()];
        let cross = (bx - ax) * (point.1 - ay) - (by - ay) * (point.0 - ax);
        if cross > 1e-9 {
            positive = true;
        }
        if cross < -1e-9 {
            negative = true;
        }
    }
    !(positive && negative)
}

/// The panel whose face quad paints last over `point`, with its primitive
/// index. Only quads whose corners match one of a panel's six AABB faces
/// count; room surfaces, shadows, and conflict volumes do not.
fn painted_panel(
    scene: &SceneDescription,
    owners: &QuadOwners,
    camera: &Camera,
    point: (f64, f64),
) -> Option<(usize, usize)> {
    let mut last = None;
    for (primitive_index, primitive) in scene.primitives.iter().enumerate() {
        let ScenePrimitive::Quad { corners, .. } = primitive else {
            continue;
        };
        let Some(&panel) = owners.get(&quad_key(corners)) else {
            continue;
        };
        let Some(polygon) = projected_polygon(camera, corners) else {
            continue;
        };
        if polygon_area2(&polygon).abs() < DEGENERATE_AREA {
            continue;
        }
        if point_in_convex_polygon(point, &polygon) {
            last = Some((panel, primitive_index));
        }
    }
    last
}

/// Panels whose entry distance ties the nearest hit within the shared-face
/// tolerance. `None` when the ray misses every panel.
fn nearest_panels(project: &Project, camera: &Camera, point: (f64, f64)) -> Option<Vec<usize>> {
    let (origin, direction) = camera.unproject(point, VIEWPORT)?;
    let hits: Vec<(f64, usize)> = project
        .panels
        .iter()
        .enumerate()
        .filter_map(|(index, panel)| ray_aabb(origin, direction, &panel.aabb()).map(|t| (t, index)))
        .collect();
    let nearest = hits.iter().map(|(t, _)| *t).fold(f64::INFINITY, f64::min);
    if !nearest.is_finite() {
        return None;
    }
    let tolerance = DEPTH_TOLERANCE_FRACTION * project.room.bounds().size().length();
    Some(
        hits.into_iter()
            .filter(|(t, _)| *t <= nearest + tolerance)
            .map(|(_, index)| index)
            .collect(),
    )
}

fn check_pixel(
    project: &Project,
    scene: &SceneDescription,
    owners: &QuadOwners,
    camera: &Camera,
    point: (f64, f64),
) -> Result<(), String> {
    let Some(candidates) = nearest_panels(project, camera, point) else {
        return Ok(()); // the ray hits no panel: nothing to judge
    };
    let angles = camera.view_angles();
    let context = format!(
        "yaw {:.1}°, pitch {:.1}°, {:?}, pixel ({:.2}, {:.2})",
        angles.yaw_deg, angles.pitch_deg, camera.projection, point.0, point.1
    );
    match painted_panel(scene, owners, camera, point) {
        None => Err(format!(
            "{context}: the ray hits panel(s) {candidates:?} but no panel face is painted"
        )),
        Some((painted, primitive)) if candidates.contains(&painted) => Ok(()),
        Some((painted, primitive)) => Err(format!(
            "{context}: the nearest panel is {candidates:?} but panel {painted} \
             painted last (primitive {primitive})"
        )),
    }
}

/// Grid plus targeted face samples, checked against the oracle.
fn check_all(
    project: &Project,
    scene: &SceneDescription,
    owners: &QuadOwners,
    camera: &Camera,
) -> Result<(), String> {
    for point in grid_points() {
        check_pixel(project, scene, owners, camera, point)?;
    }
    for point in targeted_points(project, camera) {
        check_pixel(project, scene, owners, camera, point)?;
    }
    Ok(())
}

/// Projected face centroid, corners, and edge midpoints, nudged inside the
/// face. The `qqq` artifact is a 1–2 px strip that a grid can miss; a face
/// centroid cannot.
fn targeted_points(project: &Project, camera: &Camera) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for panel in &project.panels {
        for face in faces(&panel.aabb()) {
            let Some(polygon) = projected_polygon(camera, &face) else {
                continue;
            };
            if polygon_area2(&polygon).abs() < FACE_MIN_AREA {
                continue; // edge-on: no interior to sample
            }
            let centroid = centroid_of(&polygon);
            let mut candidates = vec![centroid];
            for (index, &corner) in polygon.iter().enumerate() {
                candidates.push(corner);
                candidates.push(midpoint(corner, polygon[(index + 1) % polygon.len()]));
            }
            for candidate in candidates {
                let point = nudge_toward(candidate, centroid, NUDGE_PIXELS);
                if (0.0..VIEWPORT.0).contains(&point.0) && (0.0..VIEWPORT.1).contains(&point.1) {
                    points.push(point);
                }
            }
        }
    }
    points
}

fn centroid_of(polygon: &[(f64, f64)]) -> (f64, f64) {
    let count = polygon.len() as f64;
    let (x, y) = polygon
        .iter()
        .fold((0.0, 0.0), |(x, y), point| (x + point.0, y + point.1));
    (x / count, y / count)
}

fn midpoint(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

fn nudge_toward(from: (f64, f64), to: (f64, f64), pixels: f64) -> (f64, f64) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = (dx * dx + dy * dy).sqrt();
    if length <= pixels {
        return to;
    }
    (
        from.0 + dx / length * pixels,
        from.1 + dy / length * pixels,
    )
}

#[test]
fn the_camera_sweep_paints_the_nearest_panel_last() {
    let project = qqq_project();
    let owners = quad_owners(&project);
    let conflicts = EngineConflictReport::default();
    let base = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    for projection in [Projection::Perspective, Projection::Orthographic] {
        for step in 0..24 {
            for pitch_degrees in [-60.0, -30.0, 0.0, 30.0, 60.0] {
                let camera = Camera {
                    yaw: step as f64 * std::f64::consts::TAU / 24.0,
                    pitch: pitch_degrees.to_radians(),
                    projection,
                    ..base
                };
                let scene = scene_for(
                    &project,
                    &camera,
                    &SceneOptions::new(View::Perspective),
                    &conflicts,
                );
                if let Err(message) = check_all(&project, &scene, &owners, &camera) {
                    panic!("{message}");
                }
            }
        }
    }
}
```

- [ ] **Step 2: Prove the oracle rejects document order**

The oracle is a verifier, so its red is a wrong paint order. Add this test, which reorders the panel quads to document order while leaving the room primitives first (lines are irrelevant to the oracle, which reads quads only):

```rust
/// The same panel quads, grouped in document order instead of paint order.
fn document_order_scene(
    scene: &SceneDescription,
    owners: &QuadOwners,
    panels: usize,
) -> SceneDescription {
    let mut groups = vec![Vec::new(); panels];
    let mut shared = Vec::new(); // room, shadows, lines
    for primitive in &scene.primitives {
        match primitive {
            ScenePrimitive::Quad { corners, .. } => match owners.get(&quad_key(corners)) {
                Some(&panel) => groups[panel].push(*primitive),
                None => shared.push(*primitive),
            },
            ScenePrimitive::Line { .. } => shared.push(*primitive),
        }
    }
    let mut primitives = shared;
    for mut group in groups {
        primitives.append(&mut group);
    }
    SceneDescription { primitives }
}

#[test]
fn the_oracle_rejects_document_order() {
    let project = qqq_project();
    let owners = quad_owners(&project);
    let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    let conflicts = EngineConflictReport::default();
    let options = SceneOptions::new(View::Perspective);
    let scene = scene_for(&project, &camera, &options, &conflicts);
    assert!(
        check_all(&project, &scene, &owners, &camera).is_ok(),
        "the geometric paint order must pass the oracle"
    );
    let document = document_order_scene(&scene, &owners, project.panels.len());
    assert!(
        check_all(&project, &document, &owners, &camera).is_err(),
        "the oracle must reject document order: that is the bug this plan fixes"
    );
}
```

- [ ] **Step 3: Run the oracle tests**

Run: `cargo test --test scene_occlusion`
Expected: PASS — `the_camera_sweep_paints_the_nearest_panel_last` and `the_oracle_rejects_document_order`.

If the sweep fails, the message names the camera, projection, pixel, expected panels, painted panel, and primitive index: use it to find the wrong edge, do not weaken the oracle.

- [ ] **Step 4: Pin that the order applies to every View**

Add:

```rust
#[test]
fn every_view_paints_the_nearest_panel_last() {
    let project = qqq_project();
    let owners = quad_owners(&project);
    let conflicts = EngineConflictReport::default();
    for view in [
        View::Perspective,
        View::Front,
        View::Rear,
        View::Top,
        View::Bottom,
    ] {
        let camera = Camera::for_view(view, &project.room, VIEWPORT);
        let scene = scene_for(&project, &camera, &SceneOptions::new(view), &conflicts);
        if let Err(message) = check_all(&project, &scene, &owners, &camera) {
            panic!("{view:?}: {message}");
        }
    }
}
```

- [ ] **Step 5: Run everything, format, lint, commit**

Run `cargo test --test scene_occlusion`, `cargo test`, `cargo fmt --check`, and `cargo clippy --all-targets --all-features -- -D warnings` → PASS.

```bash
git add tests/scene_occlusion.rs
git commit -m "test(scene): verify the panel paint order with a pixel oracle"
```

---

### Task 4: Both sides of every separating plane

**Files:**
- Modify: `tests/scene_occlusion.rs` (append one helper and one test)

**Interfaces:**
- Consumes: everything from Tasks 2 and 3. Produces nothing later tasks use.

- [ ] **Step 1: Write the failing/borderline test**

Near a flip the shared footprint shrinks to zero area, so this is where a rule that compares the wrong pair or the wrong axis goes wrong. `qqq`'s every compared pair is separated along X, so the flip is at the seam's `x`. Add:

```rust
/// Cameras whose position crosses the plane `x = seam_x`, 0.01 rad to either
/// side of each yaw that puts the camera on that plane. Two yaw solutions
/// exist for every seam, hence four cameras.
fn flip_cameras(base: &Camera, seam_x: f64) -> Vec<Camera> {
    let ratio = (seam_x - base.target.x) / (base.distance * base.pitch.cos());
    if !(ratio.abs() <= 1.0) {
        return Vec::new();
    }
    let yaw = ratio.acos();
    let mut cameras = Vec::new();
    for sign in [-1.0, 1.0] {
        for step in [-0.01, 0.01] {
            cameras.push(Camera {
                yaw: sign * yaw + step,
                ..*base
            });
        }
    }
    cameras
}

#[test]
fn the_order_is_right_on_both_sides_of_each_separating_plane() {
    let project = qqq_project();
    let owners = quad_owners(&project);
    let conflicts = EngineConflictReport::default();
    let base = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    // A and C share x = 589.73; B and C share x = 45.93.
    let seams = [
        project.panels[0].aabb().min.x,
        project.panels[1].aabb().max.x,
    ];
    for seam in seams {
        let cameras = flip_cameras(&base, seam);
        assert!(
            !cameras.is_empty(),
            "the fixture must place the camera on both sides of x = {seam}"
        );
        for camera in cameras {
            for projection in [Projection::Perspective, Projection::Orthographic] {
                let camera = Camera {
                    projection,
                    ..camera
                };
                let scene = scene_for(
                    &project,
                    &camera,
                    &SceneOptions::new(View::Perspective),
                    &conflicts,
                );
                if let Err(message) = check_all(&project, &scene, &owners, &camera) {
                    panic!("seam x = {seam}: {message}");
                }
            }
        }
    }
}
```

- [ ] **Step 2: Run it**

Run: `cargo test --test scene_occlusion the_order_is_right_on_both_sides_of_each_separating_plane`
Expected: PASS. At these angles the panels are visible near the horizontal edge of the frame; `targeted_points` may skip some faces, but the page grid still covers them. If it fails, the failure names the seam and pixel — fix the predicate, not the test.

- [ ] **Step 3: Full verification**

Run, from the repository root:

- `cargo test` → PASS
- `cargo fmt --check` → PASS
- `cargo clippy --all-targets --all-features -- -D warnings` → PASS

Then confirm the change stayed inside the contract:

```bash
git diff --stat <base-commit>..HEAD
```

Expected files only: `src/scene/order.rs`, `src/scene/mod.rs`, `src/scene/describe.rs`, `tests/scene_occlusion.rs`, `tests/fixtures/qqq.json`. No change to `src/scene/pick.rs`, `src/io/`, `src/document/`, or `src/engine/` — the ordering touches painting only (`git diff` on those paths must be empty).

- [ ] **Step 4: Commit**

```bash
git add tests/scene_occlusion.rs
git commit -m "test(scene): check the paint order on both sides of each seam"
```

---

## Out of scope for this plan

- Spatial pruning or a cached paint order; the pass is O(n²) per scene build and is not benchmarked here.
- Any promise for a camera inside or exactly on a panel surface; its faces are culled, so only determinism is promised.
- X-ray hidden-face ordering, shadow ordering, and selection/conflict draw order beyond keeping a panel's group atomic.
- Sharing an occlusion contract with `scene::pick`; picking keeps its independent nearest-hit ray test.
- Golden-image tests, GPU tests, and performance budgets.
