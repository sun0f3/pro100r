# The viewport is a wgpu scene

**Status:** accepted

The Viewport used to paint `SceneDescription` primitives with egui and had no
depth buffer, so panel visibility depended on a geometric back-to-front paint
order (ADR-0005). That path could not provide correct intersecting-panel
occlusion, thick screen-space edges, contact patches or textures without
accumulating special cases.

## Decision

The 3D scene is rendered by `pro100r-gpu` (layer 5) through an
`egui_wgpu` paint callback. `pro100r-core` builds a `RenderScene` — room
surfaces, grid, axes, panel instances, screen-space edges, contact patches and
translucent decals — and `pro100r-gpu` owns the wgpu pipelines. The UI only
places the callback and keeps its 2D overlays (handles, arming border, dockers).

The renderer draws into an offscreen colour target with a `Depth32Float`
attachment, MSAA 4× when the format supports it, and blits the resolved target
into egui's pass. Depth is reversed: the projection maps near to 1 and far to
0, the buffer clears to 0, and opaque geometry compares with `Greater`. Opaque
faces carry a bias away from the eye; lines are screen-space quads with widths
in logical pixels; contact patches use `Always` with no depth write so they stay
visible through panels; wood is a procedural sRGB texture with mips and
anisotropy.

The camera's view/projection matrices live in `pro100r-core` and are tested
against the CPU `Camera::project`. The painter, `SceneDescription`,
`paint_order`, the core camera-sweep oracle and the `PRO100R_PAINTER` fallback
were removed in P5; eframe is built with wgpu and without glow. The only
remaining 2D scene paint is the Viewport's background fill, which is also what
headless UI tests see when no GPU callback runs.

## Considered Options

- **Keep the painter as a fallback.** Two scene implementations drift, and the
  fallback cannot render depth, contacts or textures. Removed in P5.
- **Use egui's painter with a depth-sorted order.** ADR-0005's order is exact
  only for non-intersecting panels; intersections remain undefined.
- **Render directly into egui's pass.** The window pass has no depth buffer
  (ADR-0001 keeps the window depthless and MSAA-free), so the scene needs its
  own offscreen target.
- **A separate window or renderer process.** More platform surface and input
  routing for no gain in this single-window editor.

## Consequences

- Depth-correct occlusion, screen-space line widths, contact patches and
  textured panels come from one path; there is no paint-order bookkeeping.
- The project requires a wgpu adapter. Headless GPU tests skip with a reason
  when none is available; `PRO100R_REQUIRE_GPU=1` turns that into a failure.
- `pro100r-core` stays toolkit-free: it emits data, not draw calls. `pro100r-gpu`
  is layer 5 and may use egui-wgpu; `pro100r-ui` is layer 6.
- The ADR-0005 paint-order contract is historical. Picking still uses its own
  nearest-hit ray test and never consults render order.
- Contacts are O(n²) AABB checks per frame and are always-on-top quads; AO
  (P3b) remains an optional future phase.
