# Side resize handles resize one side at a time

**Status:** accepted

The selected panel exposes **four square handles at the midpoints of the sides** of
its camera-facing face, not at its corners. Dragging a handle moves that one side to
the pointer's position on the face plane while the **opposite side stays fixed**, so
a handle resizes exactly one dimension. The other in-plane dimension and the
face-normal (thickness) axis do not change. A side handle is shown only for an
unlocked dimension; when both in-plane dimensions are locked the panel has no
handles.

Handles are screen-space UI painted after the scene, so a panel never hides them.
Hit testing runs in screen space (9 px radius); the drag itself is resolved in world
space by intersecting the pointer ray with the face plane. The panel at the start of
the gesture is the anchor, so every mouse move resolves the resize from that state
instead of compounding rounding or collision clamps. The result is one `Resize`
command and one undo step. Basic mode stops growth at the room wall or the first
neighbour; Shift bypasses the check, exactly as it does for moves.

## Considered Options

- **Corner handles (ADR-0004).** A corner grip changes both in-plane dimensions in
  one gesture, so setting one dimension without disturbing the other is awkward.
  The user asked for grips on the **middle of each side** that stretch only that
  side (`квадратики … на серединах сторон … растягивают только одну сторону`).
- **Eight handles (four corners plus four midpoints).** Two resize semantics on one
  face, more overlapping hit targets, and the corner grips are exactly what the
  user asked to replace. Rejected.
- **Side handles on every face.** Handles on hidden faces would be grabbable
  through the solid. Only the nearest face is interactive, which keeps handle
  positions unambiguous.

## Consequences

- `ResizeHandle` carries exactly one `(axis, sign)` pair; a locked dimension loses
  its two handles.
- The engine's resize-from-handle function takes the same shape and keeps the
  opposite side fixed; the face-normal axis is never resized.
- Handle positions depend on the nearest face, so orbiting from above to below
  moves the handles from the top face to the bottom face. They are recomputed
  every frame.
- `ResizeHandle::for_panel` remains the single geometry source for painting, hit
  testing, and the engine call; painting, picking, and resizing cannot drift apart.
