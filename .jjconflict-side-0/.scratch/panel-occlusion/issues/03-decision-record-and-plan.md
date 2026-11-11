# Write the panel occlusion decision record and implementation plan

Type: task
Status: resolved
Blocked by: 01, 02

## Question

Turn the resolved ordering rule and verification design into the destination
artifact: an ADR for the panel occlusion contract and an implementation-ready
plan.

The plan should cover:

- the module boundary and data flow: where the order is computed relative to
  `scene::describe`, and what the ordering module exposes;
- the exact comparator and cycle rule from the front/behind decision;
- how a panel group keeps its faces, edges, selection, and conflict markers
  together;
- the camera-sweep oracle and `qqq` fixture from the verification decision;
- unit tests for the ordering module, including a case that reproduces the
  current `qqq` artifact;
- confirmation that the new order applies to all Views and does not change
  project serialization or pick behavior.

## Done when

- An ADR records the painter's-order decision, the panel-group contract, and
  the non-intersecting scope.
- The plan names concrete file changes and tests, and is ready for an
  implementation session.
- No production code has been written.
- `GLOSSARY.md` gets a term only if a new domain term crystallised; otherwise
  it is left alone.

## Answer

Resolved 2026-11-11; both destination artifacts are written and no production
code was touched.

### Artifacts

- **Decision record:** `docs/adr/0005-panel-paint-order.md` — records the
  geometric paint order, the atomic panel group, the non-intersecting scope,
  the rejected alternatives, and the consequences (O(n²) per scene build,
  camera-inside-panel caveat, picking stays independent).
- **Plan:** `docs/superpowers/plans/2026-11-11-panel-occlusion.md` — four
  TDD tasks: (1) `src/scene/order.rs` with the separating-axis predicate,
  silhouette SAT, Kahn's sort with the depth-keyed cycle fallback, and nine
  unit tests including the `qqq` order `B, C, A`; (2) the in-repo
  `tests/fixtures/qqq.json`, the named `qqq` regression and group-atomicity
  test, and the one-line wiring change in `SceneDescription::build`;
  (3) the independent pixel oracle over a 24 × 5 yaw/pitch sweep in both
  projections, including a permanent self-check that the oracle rejects
  document order, plus an all-five-Views test; (4) cameras on both sides of
  each `qqq` separating plane.
- **Glossary:** two terms crystallised and were added — **Paint order** and
  **Panel group**.

### Decisions the plan locks

- The module boundary is `scene::order::paint_order(boxes: &[Aabb], camera: &Camera) -> Vec<usize>`:
  a pure geometry service that knows nothing about `Panel`, selection, or
  conflicts. `SceneDescription::build` maps `project.panels` to AABBs, gets an
  order, and iterates it; the loop body is unchanged, so `index` still means
  the project index and selection/conflict lookups keep working.
- The predicate and cycle rule are exactly those of ticket 01, with one
  implementation detail added: touching is compared with a `1e-9` mm
  tolerance, because a saved project's seam values are computed floats, not
  exact decimals.
- Verification is a test-only oracle that uses only `Camera` and
  `Panel::aabb()`; the plan proves it is not tautological with a test that
  reorders the same quads to document order and requires the oracle to fail.

### Spec coverage

Every requirement in this ticket's "Done when" is met: the ADR exists; the
plan names files, interfaces, and tests and is ready to execute; no production
code was written; the glossary gained terms only because they crystallised.
Serialization, picking, conflict styling, and panel geometry are explicitly
out of the plan's diff.
