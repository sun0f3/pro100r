# Room surfaces: only the active far surfaces are painted

**Status:** accepted

The Room is painted as an open corner of **active surfaces**, never as a closed box.
In Perspective the camera sees the three far surfaces — one per room axis, chosen by
the view direction. A standard view paints exactly one surface. The near walls are
never painted and never clickable. The scene therefore never shows more than three
room quads, and looking at the back wall from inside cannot reveal the two side
walls, the floor and the ceiling as five separate planes.

`scene::pick::active_surfaces` is the single source of truth: the scene description,
surface picking, the grid, and the axis triad all consume it.

## Considered Options

- **Paint every interior plane the camera can see (up to five).** Geometrically
  literal for an inside viewpoint, but it turns the viewport into the inside of a
  box: the extra walls hide panels, eat the free area, and make the active working
  surface ambiguous. This is the reported bug.
- **Always paint all six surfaces with back-face culling.** Correct for a closed
  solid, but the Room is a working volume, not a rendered object; the near walls
  would occlude the panels exactly when the user is placing them.
- **Paint the three far surfaces even from inside (chosen).** Keeps one panel per
  axis on screen, gives every placement a target, and makes the visible set depend
  only on the camera direction rather than on the camera position.

## Consequences

- The camera may orbit or zoom until it is geometrically inside the Room; the visual
  result is unchanged and still shows three far surfaces. Surface picking stays
  consistent because it uses the same active set.
- A future X-ray mode may want the near surfaces for context; it must add them
  explicitly rather than relaxing this rule for all modes.
- The axis triad is placed at the common corner of the active surfaces; axes whose
  surface is not active fall back to the room origin corner, keeping three axes in
  the standard views.
