# Decide the camera-sweep verification oracle

Type: grilling
Status: resolved

## Question

The `qqq` project will be checked over a sweep of camera angles. What should the
test assert so it catches a wrong panel order without simply re-running the
renderer's own ordering code and becoming tautological?

Options to weigh:

- assert the known `qqq` relation only: the horizontal bottom panel paints
  before the nearer vertical panel at every sampled angle where their
  projections overlap;
- assert a generic invariant with an independent reference: for sampled screen
  points, ray-cast or use a small software depth rasterizer to find the nearest
  panel, then check the painted order agrees;
- keep the `qqq` sweep as a smoke test and put the real proof in unit tests on
  synthetic scenes and the ordering module.

## Context

- `qqq` is a saved project at
  `~/Library/Application Support/pro100r/projects/qqq.json`; it has two
  vertical panels and one horizontal bottom panel clamped between their inner
  faces.
- The fixture should be checked into the repository so the test does not depend
  on the user's data directory.
- A simple rasterizer or ray oracle can be test-only code and does not need to
  match the production renderer's visual style, only panel identity at sample
  points.

## Constraints

- Deterministic angles; if randomized, use a fixed seed.
- No golden-image rendering tests.
- The test must fail on the current document-order rendering of `qqq`.
- The test must pass for an orthographic View as well as Perspective.

## Answer

Resolved by grilling with the dev, 2026-11-11; every recommendation accepted.

### 1. Strategy

A hybrid, in this order of importance:

1. **Primary proof:** an independent pixel oracle over a camera sweep of the
   checked-in `qqq` fixture, run against the real `SceneDescription`
   primitive sequence.
2. **Named regression:** a `qqq` assertion of the known relation at the
   shipped camera, with a message that names the panels.
3. **Focused unit tests** for the ordering module, which the implementation
   plan (ticket 03) specifies. The sweep does not replace them.

The sweep is not tautological: the oracle uses only `Camera` and
`Panel::aabb()`. It never calls the ordering module or an in-front predicate.
It finds the nearest panel per sampled pixel with a ray-AABB slab test and
then checks the painted sequence. Dependency on `SceneDescription::build` is
the subject under test, not the oracle.

### 2. What the oracle asserts

For every sampled pixel whose ray hits at least one panel:

- Walk `SceneDescription::primitives` in vector order (that is the paint
  order).
- Among panel face quads, take the **last** one whose near-plane-clipped
  projected polygon contains the pixel.
- The panel that quad belongs to must be the **nearest panel hit by the
  ray**.
- Map a quad to a panel by exact corner-set equality with one of that panel's
  six AABB faces — not by colour, and not by plane containment. In `qqq` the
  bottom panel's `+X` face is coplanar with vertical A's `-X` plane, so a
  containment test would be ambiguous; exact corners are unique.
- If the two nearest hits differ in depth by less than `1e-6 × room diagonal`
  (a shared face), accept either panel. Otherwise the nearest is unique.
- Pixels that hit no panel are skipped. Edge lines are ignored: with atomic
  panel groups a farther edge cannot survive behind a nearer face, and a
  nearer panel always paints its face after the farther group.

This implies the pairwise property at every sampled pixel where two panels
both project: the nearer one paints later. It also catches wiring mistakes
(e.g. `describe` computing an order and then ignoring it).

### 3. Sampling

Deterministic, no RNG:

- yaw `0…360°` in `15°` steps (24); pitch `{−60, −30, 0, 30, 60}°` (5): 120
  camera orientations.
- Each orientation in **both** projections: Perspective and Orthographic.
  Build the orthographic camera directly (the `Camera` fields are public);
  near-plane clipping is a no-op there.
- Sample points: a coarse screen grid (about `24×18`) **plus**, for every
  panel face, the projected centroid, four corners, and four edge midpoints,
  each nudged a few tenths of a pixel toward the face interior and skipped
  when the face clips away. The feature points matter: the `qqq` artifact is
  the bottom panel's `400×16 mm` end face, roughly 1–2 px tall at the shipped
  framing, and a grid alone can miss it; a face centroid cannot.
- Plus the shipped `qqq` camera and a few cameras on both sides of every
  separating-plane flip (about `±0.01 rad` around the angles where a `qqq`
  pair order changes), so the flip-at-zero-overlap property is exercised.
- Cost is about `10^5` ray-AABB and point-in-polygon tests per run — well
  under a second in release, acceptable in CI.

### 4. Fixture and placement

- `tests/fixtures/qqq.json`: the saved `ProjectFile` (`schema_version 1`,
  `view: Perspective`, `collision_mode: Basic`), copied into the repository
  so the test does not read `~/Library/Application Support`.
- Load it with `pro100r::io::storage::load`; resolve the path from
  `env!("CARGO_MANIFEST_DIR")`.
- The test lives in `tests/scene_occlusion.rs`, without GPUI. The oracle and
  the ray-AABB helper are local test code; no production API is added for
  them.
- Build the scene with `SceneDescription::build(&project, &camera,
  &EngineConflictReport::default(), &SceneOptions::new(View::Perspective))`;
  for orthographic runs, swap the camera's `projection` field.
- On failure, report the camera angles, projection, pixel, the expected
  panel index, the last painted panel index, and the primitive index.

### 5. Scope and acceptance

- Default scene options only: no selection, hover, X-ray, or shadows. X-ray
  ordering is out of scope on the map.
- Assert panel identity and order, never exact colours; no golden images, no
  GPU.
- The test must **fail on the current document-order rendering**: at the
  `qqq` seam the bottom panel's `+X` end face paints over near vertical A's
  `+X` face, so the oracle expects A and sees C. After the ordering fix
  (paint order B, C, A) it passes.
- Every run uses the same cameras and sample points; there is no flake to
  triage.

### 6. Out of scope for this oracle

- X-ray hidden-face ordering, selection/conflict styling order, and
  shadow order.
- The ordering module's own unit tests, including synthetic cycles; those
  belong to the plan in ticket 03.
- Performance benchmarking of the ordering pass.
