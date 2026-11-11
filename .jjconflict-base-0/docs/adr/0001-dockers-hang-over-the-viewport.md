# Dockers hang over the Viewport; the camera fits the free area

**Status:** accepted

The editor shell is an overlay, not a column: the Viewport fills the whole window content area, and the Dockers (Toolbar on top, Status line at the bottom) are painted over it. Scene painting is therefore not clipped to anything but the window itself, and a Docker can never be covered by the scene, because the Dockers are painted after it. The scene's projection and picking use the whole window rectangle, while Fit Room and the standard Views fit the Room into the free area — the window minus the Dockers — so a Docker never eats the model.

## Considered Options

- **Column layout** (Dockers take their own rows, the Viewport gets the remainder). Simpler, but the canvas paints after the Toolbar in paint order, so any scene geometry that projects outside the canvas rectangle paints over the Toolbar — which is the bug this decision removes. It also shrinks the scene to the remainder of the window and makes every future Docker (a Browser on the left) a layout change rather than a new overlay.
- **Clipping the scene to the Viewport rectangle.** Correct in a column, but redundant once the Dockers paint on top: the scene is already hidden behind an opaque Docker. Rejected as the primary mechanism; the window's own surface still bounds the painting.
- **Fitting the Room to the whole window.** Simplest camera contract, but the top of the Room then hides under the Toolbar exactly when the user asks to see all of it.

## Consequences

- The scene keeps painting with screen coordinates far outside the window at deep zoom; they are bounded by the window surface, not by an explicit clip. If this ever shows as rasterizer artefacts or cost, clip in screen space then — the shell shape does not change.
- A pointer gesture that starts in the Viewport and ends over a Docker never reaches the Viewport, so the Dockers must cancel the Viewport's gesture on mouse-up, or the gesture stays stuck.
- Docker heights are fixed from the theme tokens, so the free area is known before layout and can be tested without a window.
