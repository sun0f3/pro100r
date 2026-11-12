# Port the viewport

Status: resolved

Scene painting moved to `egui::Painter` (`Shape::convex_polygon` per quad,
`line_segment` per line, handles as rects). Input reads the pointer state and
ignores pointer positions that fall inside a docker rectangle or while a dialog
is open. The viewport keeps its own position-aware double-click because egui's
detection is time-only.
