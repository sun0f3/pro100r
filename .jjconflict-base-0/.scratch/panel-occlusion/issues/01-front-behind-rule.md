# Decide the panel front/behind rule and cycle handling

Type: grilling
Status: resolved

## Question

Given the Camera and two non-intersecting Panel AABBs, what exact rule decides
that one panel must be painted after the other, and when is the pair considered
not to overlap at all?

The rule must work for:

- perspective and orthographic cameras at arbitrary angles;
- touching/abutting panels with shared faces and edges, such as the `qqq`
  assembly;
- panels whose screen projections overlap but whose depth ranges do not;
- coplanar or coincident surfaces, where the answer must be deterministic and
  must not flicker while orbiting.

The pairwise relation can contain cycles even when no panels intersect. What
deterministic rule breaks a cycle, and what tie-break keeps the paint order
stable across frames?

## Context

- The Viewport paints `ScenePrimitive`s in vector order; a later quad covers an
  earlier one. There is no depth buffer.
- Panels are axis-aligned boxes (`Panel::aabb()`), but the rule should be
  expressed in terms of the AABB and the Camera, not in screen pixels, so the
  unit tests can reason about it.
- The current bug: in `qqq`, the bottom panel is emitted last and covers the
  near vertical panel. The fix must make the near panel paint after the bottom
  panel when their projections overlap.

## Constraints

- Panel groups are atomic: faces, edges, selection highlight, and conflict
  markers move together.
- Intersecting panels are out of scope; they may be ordered arbitrarily, but
  the result must still be deterministic.
- The output is a paint order, not a depth buffer.
- The rule must be cheap enough for ordinary furniture scenes; see the
  performance item in the map's **Not yet specified**.

## Candidate directions

- Compare view-depth intervals; add a front/behind edge only when the AABBs'
  screen projections overlap and the depth intervals overlap.
- Use a separating-axis test for the two AABBs to decide which side of the
  separating plane the Camera is on.
- If a topological sort finds a cycle, break the weakest edge (smallest depth
  gap first) and use the panel index as the final tie-break.
- Fall back to the AABB centre depth for a cycle and document the limitation.

## Answer

Resolved by grilling with the dev, 2026-11-11; every recommendation accepted.

### 1. What counts as overlapping

Two panels are compared only when their **screen footprints** overlap with
positive area. A panel's footprint is the projection of its AABB clipped
against the camera's near plane; the clipped box is convex, so its image is
the convex hull of the projected vertices. Test the two convex polygons with a
separating-axis test. Zero-area contact — an edge or corner meeting in
projection — adds no constraint. A pair that merely abuts in 3D can still
overlap with positive area (the `qqq` case) and must be compared.

The test is topological, so it is invariant under viewport size and aspect:
the image-plane map is a linear scaling. Project into NDC or any fixed
viewport; the answer cannot change.

### 2. The front/behind predicate

For two non-intersecting AABBs `p` and `q` there is at least one room axis `k`
where the intervals are disjoint or merely touching: `p.max[k] <= q.min[k]`
(`p` low) or `q.max[k] <= p.min[k]` (`q` low). Choose the axis with the
largest gap; ties go to the smallest axis (X, then Y, then Z). If no axis
qualifies, the panels intersect: add no edge.

Let `a` be the low box and `b` the high box on that axis.

- **Orthographic camera:** let `f = camera.view_direction().component(k)`.
  If `f < 0`, `b` is in front; if `f > 0`, `a` is; if `f == 0`, no edge — a
  parallel ray has constant `k` and cannot hit both.
- **Perspective camera:** if `camera.position().component(k) >= b.min[k]`,
  `b` is in front; else if `camera.position().component(k) <= a.max[k]`, `a`
  is; otherwise the camera lies in the gap and no ray can hit both, so no
  edge.

`x` is in front of `y` means **`x` must be painted after `y`**.

Why this is exact: a view ray that hits both boxes crosses the separating
plane exactly once, and it meets the box on the camera's side first.
Therefore the camera-side box is nearer at every pixel the pair shares. When
the camera crosses the plane, the shared footprint has already shrunk to zero
area, so the order flips without a visible pop.

The predicate never compares depth ranges. A pair whose depth ranges are
disjoint is ordered by this same rule; a pair whose depth ranges overlap is
ordered by the separating plane, not by a single depth key.

### 3. Cycle handling

Build a directed graph with an edge `far -> near` for every ordered pair
("far paints before near"). Then run Kahn's algorithm with this key:

```
depth[i] = camera.depth(panels[i].aabb().center())
key(i)   = (depth[i], -i)     // largest depth wins; equal depth -> smaller index

repeat until every panel is emitted:
    pick the unemitted panel with indegree 0 and the largest key(i)
    if there is none:          // the remaining graph has a cycle
        pick the unemitted panel with the largest key(i)
    append the pick; mark it emitted
    for every edge pick -> j: indegree[j] -= 1
```

The result is the back-to-front paint order. The depth key orders only pairs
that carry no edge (non-overlapping or intersecting), so it cannot cause
visible flicker between overlapping non-intersecting panels; exact ties are
stable by project index. A cycle has no correct painter's order, so the
fallback is chosen for determinism, not visual optimality. Do **not** run a
weakest-edge-removal pre-pass: it adds a per-edge metric and arbitrary
tie-breaks for a case that is already ambiguous.

### 4. Consequence for `qqq`

With the shipped Perspective camera on the +X side: vertical A is in front of
bottom C (they touch at `x = 589.73`, camera on A's side), C is in front of
vertical B (they touch at `x = 45.93`), and A is in front of B. Paint order:
**B, C, A**. The current document order is A, B, C; C's end face covers A's
near face, which is the reported artifact. The new order removes it.

### 5. Scope and limits

- Non-intersecting panels only. Intersecting panels get no edge and are
  ordered by the depth fallback; their conflict styling is unchanged.
- Panels entirely behind the near plane contribute no footprint; panels
  straddling it participate through their clipped silhouette.
- A camera inside, or exactly on the surface of, a panel is deterministic
  under this rule, but that placement is already degenerate: the panel's
  faces are culled because no face points at the camera. The artifact-free
  guarantee is scoped to a camera strictly outside every panel; the open
  question is recorded in the map's fog.
- The rule applies to every View and changes only panel painting order. Panel
  groups stay atomic: all faces (including X-ray translucency), edges, hover
  and selection styling, red conflict edges, and the selected conflict volume
  move together.
- No project serialization, picking, or panel geometry changes.

### 6. Rejected alternatives

- **Depth-interval gating** ("add an edge only when depth ranges overlap"):
  inverted — disjoint ranges are the unambiguous case, and overlapping ranges
  are exactly where a single depth key fails (T-joints).
- **Centroid-depth ordering alone:** long panels can straddle a neighbour's
  depth; the separating-axis relation is what makes the order exact.
- **Conservative screen-space AABB overlap:** reports overlap for pairs that
  never share a pixel; the spurious edges can manufacture cycles, and the
  cycle breaker may then be forced to violate a real edge.
- **Weakest-edge cycle repair:** more machinery and arbitrary tie-breaks for
  a case that is already visually ambiguous.
