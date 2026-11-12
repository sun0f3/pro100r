# Corner resize handles on the camera-facing face

**Status:** superseded by ADR-0008

The selected panel exposes **four square corner handles** on its camera-facing face.
Dragging a handle sets the dragged in-plane corner to the pointer's position on the
face plane, while the **diagonally opposite in-plane corner stays fixed**. Each
handle resizes one or both in-plane dimensions, never the face-normal (thickness)
axis. A corner is shown only if at least one in-plane dimension is unlocked; a
locked dimension is ignored by the drag. When both in-plane dimensions are locked
the panel has no handles.

Handles are screen-space UI painted after the scene, so they are never hidden by a
panel. Hit testing runs in screen space (9 px radius); the drag itself is resolved
in world space by intersecting the pointer ray with the face plane.

The panel at the start of the gesture is the anchor. Every mouse move resolves the
resize from that anchor, so dragging back and forth does not compound rounding or
collision clamps. The result is one `Resize` command and one undo step. Basic mode
stops growth at the room wall or at the first neighbour; Shift bypasses the check
exactly as it does for moves and single-axis resizes.

## Considered Options

- **Mid-edge handles, one per dimension (previous MVP spec).** They only grow the
  panel toward +axis and do not give a single gesture with two dimensions. The user
  asked for corner grips (`уголки`), which are the familiar CAD affordance and match
  the drawing of a sheet part.
- **Eight handles (4 corners + 4 edge midpoints).** More controls, more overlap, and
  the edge midpoints duplicate one axis of the corners. Rejected for now.
- **Corner handles on every face.** Hidden handles would be grabbable through the
  solid. Only the nearest face is interactive, which also keeps handle positions
  unambiguous.

## Consequences

- Handle positions depend on the nearest face, so orbiting from above to below moves
  the handles from the top face to the bottom face. They are recomputed every frame.
- The opposite corner stays fixed in the two in-plane dimensions. The thickness and
  the far face on the normal axis do not move.
- `ResizeHandle::for_panel` is the single geometry source for painting, hit testing,
  and the engine's `resize_corner` call; they cannot drift apart.
