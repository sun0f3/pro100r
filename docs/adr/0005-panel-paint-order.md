# Panel paint order is a geometric depth order, not document order

**Status:** superseded by [ADR-0010](0010-wgpu-viewport.md). The painter and
paint order were removed in P5.

The Viewport paints `SceneDescription` primitives in vector order and has no
depth buffer, so a nearer Panel is visible only if it paints later. `describe`
emitted panels in document order, and the saved `qqq` project showed the
resulting bug: its bottom panel is stored last and painted over the near
vertical panel. The scene now derives a back-to-front panel order from the
Camera: pairs whose near-plane-clipped silhouettes overlap with positive area
are compared with a separating-axis test that puts the panel on the camera's
side of the separating plane in front, and Kahn's algorithm emits the far-to-near
order with the panel's centre depth breaking any cycle deterministically. Every
Panel is an atomic draw group — faces, edges, hover and selection styling, and
conflict markers — and the order applies to every View.

## Considered Options

- **Keep document order.** The user cannot predict it; the last panel they
  touched can cover a nearer one at any camera angle. This is the reported bug.
- **Sort panels by AABB centre depth.** A long panel's centre does not describe
  where its surface is, so panels whose depth ranges overlap order wrongly — the
  ordinary T-joint between a shelf and an upright.
- **Gate the comparison on overlapping view-depth ranges.** Inverted: disjoint
  depth ranges are the unambiguous case, and overlapping ranges are exactly
  where a single depth key fails, so this would drop every comparison that
  matters.
- **Conservative screen-space AABB overlap.** Reports overlap for pairs that
  share no pixel; the spurious edges can create cycles, and the cycle breaker
  may then be forced to violate a real relation.
- **Repair cycles by removing the weakest edge.** More machinery and arbitrary
  tie-breaks for a case that has no correct painter's order anyway.

## Consequences

- The contract is exact only for non-intersecting panels, including panels that
  merely touch — the ordinary cabinet joint. Intersecting panels keep their
  Conflict styling and are ordered by the depth fallback; their exact occlusion
  is not promised.
- The pass is O(n²) in panels and is recomputed on every scene build. Typical
  furniture scenes stay inside the frame budget; pruning, caching, and
  benchmarking are not part of this change.
- The guarantee assumes the camera is strictly outside every panel. Inside or
  exactly on a panel's surface its faces are culled, so the order there is
  deterministic but meaningless.
- Picking keeps its own nearest-hit ray test and never consults the paint order;
  project serialization, panel geometry, conflict computation, and room/grid/axis
  painting are untouched.
- Verification is an independent, test-only pixel oracle over a deterministic
  camera sweep of a checked-in `qqq` fixture. It uses only the Camera and
  `Panel::aabb()`, never the ordering code, and it must reject the old
  document-order rendering. See
  `.scratch/panel-occlusion/issues/02-camera-sweep-oracle.md` for the design and
  `docs/superpowers/plans/2026-11-11-panel-occlusion.md` for the plan.
