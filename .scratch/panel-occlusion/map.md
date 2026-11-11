# Panel occlusion

Type: map
Status: complete

## Destination

A settled decision and an implementation-ready plan for painting panels in the
Viewport so that, for non-intersecting panels, a nearer panel always occludes a
farther one at any camera angle. The saved `qqq` project is the acceptance
fixture. This effort produces the decision record and plan; it does not change
production code.

## Notes

- Relevant domain: a furniture CAD application. **Panel** is the primary
  entity; the Viewport paints the scene description with GPUI canvas paths in
  painter's order. There is no depth buffer.
- Root cause found while charting: `SceneDescription::build` emits panels in
  document order (`src/scene/describe.rs`, the `project.panels.iter()` loop), so
  the last panel in the project paints over earlier ones. `qqq` stores the
  horizontal bottom panel last, which is why it covers the near vertical panel
  at some camera angles. The panels themselves only touch; they do not
  interpenetrate.
- Settled constraints from charting:
  - correct for non-intersecting (touching/abutting) panels at any camera
    angle, including perspective and orthographic views;
  - intersecting panels remain Conflict; exact occlusion for them is not
    required;
  - panels are atomic draw groups: faces, edges, selection highlight, and
    conflict markers move together;
  - Room surfaces, grid, axes, and Shadows paint first; resize handles paint
    last;
  - algorithm family: a panel depth order built from a pairwise "in front"
    relation and a topological sort, with deterministic cycle handling;
  - verification: `qqq` fixture plus an automated camera sweep and unit tests.
- Read `GLOSSARY.md`, the ADRs in `docs/adr/`, and `docs/agents/domain.md`
  before working.
- Skills for decision tickets: `grilling` and `domain-modeling`. The plan
  ticket can use `writing-plans`.

## Decisions so far

- [Decide the panel front/behind rule and cycle handling](issues/01-front-behind-rule.md): exact separating-axis + camera-side predicate, applied only to pairs whose near-plane-clipped silhouettes overlap with positive area; Kahn topological sort with a farthest-first depth fallback for cycles; centroid depth + project index as the only tie-break. `qqq` paint order becomes B, C, A.
- [Decide the camera-sweep verification oracle](issues/02-camera-sweep-oracle.md): independent pixel oracle (ray-AABB nearest panel vs the last painted covering face quad) over a deterministic yaw/pitch × both-projection sweep of a checked-in `qqq` fixture, plus a named `qqq` regression; test-only, no golden images, must fail on document order.
- [Write the panel occlusion decision record and implementation plan](issues/03-decision-record-and-plan.md): ADR-0005 fixes the painter's-order contract, the atomic panel group, the non-intersecting scope, and the O(n²) per-scene-build cost; the plan (`docs/superpowers/plans/2026-11-11-panel-occlusion.md`) lands it as `scene::order::paint_order(&[Aabb], &Camera)` wired into `describe`, with nine ordering unit tests, the `qqq` fixture and regression, a non-tautological oracle self-check, and all-five-Views plus both-sides-of-every-seam coverage. Nothing in `pick`, `io`, `document`, or `engine` changes.

## Not yet specified

None. The fog this map charted is resolved or explicitly bounded: the ordering
budget is settled by ADR-0005, the camera-inside-panel case and the
overlay-exception question by the front/behind decision (panel groups are
atomic; there is no always-visible exception), and the picking contract by
leaving picking independent. The remaining work is execution of the plan, which
is past this map's destination.

## Out of scope

- Exact occlusion for intersecting/interpenetrating panels; conflict styling is
  the intended answer there.
- Replacing the GPUI canvas with a depth-buffered or GPU renderer.
- X-ray hidden-face ordering correctness.
- Golden-image rendering tests.
- Changes to panel geometry, materials, or project serialization.
- Sorting Room surfaces, grid, axes, Shadows, or resize handles with the
  panels.
- Spatial pruning, a cached paint order, or benchmark work on the O(n²) pass:
  the order is recomputed per scene build and stays inside the frame budget;
  optimising it is a later effort.
- An artifact-free guarantee for a camera inside, or exactly on the surface
  of, a panel: its faces are culled there, so the contract covers cameras
  strictly outside every panel.
- An explicit shared occlusion contract between picking and painting:
  `scene::pick` keeps its independent nearest-hit ray test.
