# Room surfaces: paint a face only when we see its inside

**Status:** accepted (revised 2026-11-14; supersedes the three-far-surfaces and the cutaway rules)

The Room is a closed box. Each of its six faces is painted only when the camera
is on the room's side of that face's plane — we draw the surface the room shows
us and hide the back. The test is **per face**
(`scene::pick::painted_surfaces`, `camera_sees_the_inside`), so the painted set
follows the eye:

- From outside the room on all three axes (the default perspective) exactly the
  three far faces are painted, because their insides face the camera. The near
  wall, the back wall and the ceiling that we see from outside are hidden —
  including the ceiling and the right wall while the camera stands above and
  beyond them.
- When the camera moves inside the room's footprint (below the ceiling and
  between the side walls, though still outside the back wall), those faces turn
  their insides toward the camera and are painted too. That is how the right
  wall and the ceiling appear "from inside".
- From inside the closed room all six faces are painted.

A standard view keeps painting exactly the one surface it looks at: an
orthographic elevation has no eye standing inside the box.

The **active** set stays narrower: the three far surfaces in Perspective, one in
a standard view (`scene::pick::active_surfaces`). It is the source of truth for
surface picking, panel placement, the selected panel's shadow footprint, the
main surface and the axis triad. A face can be painted without being active (the
near walls seen from inside), so active surfaces are a subset of painted ones.

## Considered Options

- **Three far surfaces chosen by the view direction (previous rule).** The room
  read as an open corner: a face whose inside faced the camera was still skipped
  because it was on the camera's side of the room, so the right wall and the
  ceiling never appeared even when the eye was inside them.
- **Closed room minus the face the view ray enters (interim cutaway).** It fixed
  the outside case by dropping one face, but it painted the other near faces
  while the camera was outside them: the ceiling and the right wall were drawn
  with their outsides toward the eye, i.e. a closed box's roof and flank. The
  painted face must be decided per face, not per room.
- **Back-face culling in the room pipeline.** The room quads are double-sided
  and unlit (`cull_mode: None`), so winding cannot express "we are outside this
  one face"; the inside test is a camera-position predicate, not a rasterizer
  state.
- **Paint a face when the camera is on its inside (chosen).** One rule for every
  camera and every face, matching how a person describes the view: "we see this
  wall from inside".

## Consequences

- Perspective paints three faces from outside, four or five when the eye is
  inside the room's footprint, and six from inside the room. Standard views and
  their single wall are unchanged.
- A face seen from outside is never painted, so no near wall can ever stand
  between the eye and the panels.
- Surface picking, panel placement, the main surface, the shadow footprint and
  the axis triad keep using the active set and are unchanged.
- Crossing a room plane flips exactly that face between painted and hidden; that
  transition is the intended "entering the room" (the box is no longer closed in
  front of the eye).
