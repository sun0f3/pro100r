# Standard views are orthographic; only Perspective is perspective

**Status:** accepted

Front, Rear, Top, and Bottom project the Room with a **parallel (orthographic)
projection**: equal world lengths map to equal screen lengths at any depth, and
parallel room edges stay parallel. Perspective is the only view with a perspective
camera. `Camera::projection` is the single switch; `project`, `unproject`, picking,
painting, zoom, pan, and Fit Room all derive from it.

## Considered Options

- **Perspective for every view.** Simple and already implemented, but a Front view
  with converging edges is not a technical drawing: two identical panels at
  different depths look different sizes, and measuring on screen is meaningless.
  The user reported this as a bug.
- **Orthographic for every view, including Perspective.** Makes the default 3D view
  read flat and loses the orbit depth cue the user expects from Perspective.
- **Orthographic for the standard views, perspective for Perspective (chosen).**
  Each view does what its name promises; the projection is a camera property, not a
  separate renderer, so picking and painting cannot disagree.

## Consequences

- An orthographic camera's `distance` doubles as its visible world height
  (`distance · tan(fov/2)`), which keeps zoom, pan and Fit Room formulas shared with
 Perspective. The fit still uses the bounding-sphere margin, so standard views may
  have slightly more margin than the theoretical exact orthographic fit.
- Points behind the camera plane are still culled and near-plane clipping still
  applies; orthographic rays are parallel and start on the camera plane.
- A transition between projections cannot be blended continuously. Interpolation
  switches projection at its midpoint; the camera always ends in the target
  projection.
