# MVP furniture CAD — Specification

Status: ready-for-agent

## Problem Statement

A furniture designer needs a lightweight 3D CAD application for laying out sheet-material parts in a bounded room, similar to the spatial editing workflow of Pro100. They need to create panels on room surfaces, inspect and modify each panel, move panels precisely or freely, and receive immediate feedback when geometry conflicts.

The application does not yet exist. This specification defines the first usable MVP: a desktop application written in Rust with GPUI that supports a 3D room, panels represented as axis-aligned rectangular solids, camera and view controls, collision-aware editing, panel settings, and local project persistence.

## Solution

The MVP provides a single desktop application with a 3D scene representing a finite room. A designer creates a project by assigning the room width, depth, and height. They can add panels to the visible room surfaces, inspect and edit them, resize them from handles in the scene, move them with mouse, keyboard, and toolbar commands, and resolve or intentionally create conflicts using two collision modes.

Panels are the central domain object. Each panel is a rectangular solid made from chipboard (ДСП) or MDF, with its own orientation, dimensions, material, color, optional name, and independent locks for its dimensions. The default panel is 600 × 400 × 16 mm, with only thickness locked by default.

In the basic collision mode, panels cannot overlap and cannot leave the room. A move or resize that would violate these rules stops at the nearest valid boundary, allowing a panel to be extended exactly to a neighbour. In the advanced mode, conflicts are allowed: intersecting panels and panels outside the room remain in place and are marked as conflicting. Holding Shift temporarily bypasses collision checks for the duration of a move or resize.

All user-visible edits are commands in the application engine. The document model does not depend on commands or UI, and the front end can be replaced without changing domain behavior.

## User Stories

1. As a furniture designer, I want to create a new project with a name and room dimensions, so that I can start designing within a known physical space.
2. As a furniture designer, I want the application to remember my last project, so that I can continue work after restarting the application.
3. As a furniture designer, I want to see recent projects, so that I can reopen a previous design.
4. As a furniture designer, I want room dimensions to accept millimeter precision, so that the scene reflects real furniture dimensions.
5. As a furniture designer, I want a three-dimensional view of the room, so that I can understand how panels relate spatially.
6. As a furniture designer, I want to switch to a perspective view, so that I can orbit around the design and inspect it from an arbitrary angle.
7. As a furniture designer, I want to switch to a front view, so that I can inspect the design against the room's front face.
8. As a furniture designer, I want to switch to a rear view, so that I can inspect the design from behind.
9. As a furniture designer, I want to switch to a top view, so that I can inspect the layout from above.
10. As a furniture designer, I want to switch to a bottom view, so that I can inspect the ceiling-facing side of the room.
11. As a furniture designer, I want standard views to initially fit the whole room in view, so that I have useful spatial context when changing views.
12. As a furniture designer, I want to zoom the camera, so that I can inspect small details.
13. As a furniture designer, I want to pan the camera, so that I can inspect areas outside the initial framing.
14. As a furniture designer, I want a button that fits the room to the viewport, so that I can restore an overview after navigating away.
15. As a furniture designer, I want to orbit the camera by holding Alt or Option while dragging, so that I can rotate the view without accidentally moving a panel.
16. As a furniture designer, I want only the three room surfaces facing the camera to be visible in perspective view, so that walls and slabs do not obstruct my work.
17. As a furniture designer, I want the visible room surface to change as I orbit, so that the ceiling replaces the floor when I look upward.
18. As a furniture designer, I want a single visible surface in side views, so that the scene does not obstruct panel placement.
19. As a furniture designer, I want to add a panel using an explicit Add Panel button, so that ordinary clicks do not accidentally create geometry.
20. As a furniture designer, I want the Add Panel button to deactivate after one panel is added, so that each addition is intentional.
21. As a furniture designer, I want to click a room surface to add a panel there, so that the panel starts in the intended location.
22. As a furniture designer, I want the added panel's center to appear at the click point, so that placement is predictable.
23. As a furniture designer, I want a panel added near a corner to be aligned with the far wall of the selected surface, so that it fits neatly into the room.
24. As a furniture designer, I want new panels to use the standard 600 × 400 × 16 mm size, so that I can start from a familiar sheet part.
25. As a furniture designer, I want a panel that cannot fit in the room to be created at the requested location and marked as conflicting, so that I can resolve the placement deliberately.
26. As a furniture designer, I want to select a panel with one click, so that I can inspect and edit it.
27. As a furniture designer, I want to open panel settings with a double click, so that detailed editing is available without cluttering the scene.
28. As a furniture designer, I want the selected panel to show resize handles on the face nearest the camera, so that I can adjust it directly in the 3D view.
29. As a furniture designer, I want resize handles to follow the camera as I orbit, so that the visible editing controls stay usable.
30. As a furniture designer, I want resize handles to change a panel along the face axes, so that resizing preserves the panel's orientation.
31. As a furniture designer, I want the opposite face to remain fixed while I resize, so that a panel extends in a predictable direction.
32. As a furniture designer, I want thickness locked by default, so that ordinary scaling cannot accidentally change the sheet material thickness.
33. As a furniture designer, I want an independent lock beside each dimension, so that I can protect or unlock exactly the dimensions I need.
34. As a furniture designer, I want to unlock thickness when I need a different sheet thickness, so that the panel can represent other material specifications.
35. As a furniture designer, I want every dimension to be greater than zero, so that the model never contains degenerate panels.
36. As a furniture designer, I want to edit panel dimensions numerically in panel settings, so that I can enter exact millimeter values.
37. As a furniture designer, I want to edit a panel's length along its material texture, so that the dimensions have a meaningful manufacturing orientation.
38. As a furniture designer, I want to edit a panel's width across its material texture, so that grain direction remains meaningful.
39. As a furniture designer, I want the panel to preserve its orientation relative to the room, so that length and width continue to refer to its own axes.
40. As a furniture designer, I want to change a panel's material between chipboard and MDF, so that the design records the correct sheet material.
41. As a furniture designer, I want to change a panel's color, so that I can distinguish parts in the scene.
42. As a furniture designer, I want a panel to optionally have a name, so that important parts can be identified without requiring naming every panel.
43. As a furniture designer, I want panel settings to apply only when I confirm them, so that cancelled edits leave the panel unchanged.
44. As a furniture designer, I want to move a selected panel by dragging it, so that I can position it directly in the scene.
45. As a furniture designer, I want the first drag on an unselected panel to select it without moving it, so that an accidental drag does not change the design.
46. As a furniture designer, I want mouse dragging to move a panel parallel to the two axes of its face most closely facing the camera, so that the panel stays on its working plane.
47. As a furniture designer, I want mouse movement to be continuous rather than constrained to a grid, so that I can position parts smoothly.
48. As a furniture designer, I want WASD to move a selected panel in the main plane of the current view, so that movement follows what I see.
49. As a furniture designer, I want W to move the panel toward the top of the viewport and A toward the left, so that keyboard movement matches the screen orientation.
50. As a furniture designer, I want the arrow keys to duplicate the WASD movement, so that either input style works.
51. As a furniture designer, I want keyboard movement to advance exactly 1 mm per step, so that I can place parts precisely.
52. As a furniture designer, I want toolbar movement commands to act along the room's fixed axes, so that forward, backward, left, right, up, and down remain unambiguous when the camera rotates.
53. As a furniture designer, I want toolbar movement labels to reflect the current view, so that I can understand the effect of each command.
54. As a furniture designer, I want toolbar movement to continue until a limit, so that I can quickly align a panel with a neighbour or room edge.
55. As a furniture designer, I want a basic collision mode that prevents panel overlaps, so that the default design remains physically valid.
56. As a furniture designer, I want panels in basic mode to stop at the boundary of another panel, so that I can extend a part exactly to its neighbour.
57. As a furniture designer, I want panels in basic mode to stop at the room boundary, so that parts remain inside the design space.
58. As a furniture designer, I want touching panels allowed in basic mode, so that parts can meet at their edges.
59. As a furniture designer, I want an advanced collision mode that permits intersections, so that I can explore arrangements before resolving them.
60. As a furniture designer, I want to toggle advanced collision mode with the I key, so that I can switch modes quickly.
61. As a furniture designer, I want the current collision mode visible in the interface, so that I know which rules are active.
62. As a furniture designer, I want holding Shift during a move or resize to temporarily bypass collision checks, so that I can deliberately create or inspect a conflict.
63. As a furniture designer, I want a Shift-created conflict to remain after I release Shift, so that my intent is not silently undone.
64. As a furniture designer, I want every conflicting panel marked, so that I can immediately identify all problem parts.
65. As a furniture designer, I want the selected conflicting panel shown with a translucent red volume, so that I can understand the extent of its conflict.
66. As a furniture designer, I want panels outside the room treated as conflicts in advanced mode, so that invalid placements remain visible.
67. As a furniture designer, I want to delete a selected panel with the D key, so that I can quickly remove an unwanted part.
68. As a furniture designer, I want a delete button in the toolbar, so that I can remove a panel without using the keyboard.
69. As a furniture designer, I want deleted panels to be restorable through undo, so that deletion is safe.
70. As a furniture designer, I want to undo and redo panel additions, so that I can correct creation mistakes.
71. As a furniture designer, I want to undo and redo panel moves and resizes, so that I can experiment with placement.
72. As a furniture designer, I want to undo and redo panel property changes, so that I can revert an incorrect dimension or material.
73. As a furniture designer, I want undo and redo to restore the complete previous panel state, so that position, dimensions, locks, material, color, and name remain consistent.
74. As a furniture designer, I want view and collision-mode changes excluded from undo history, so that navigation does not pollute the edit history.
75. As a furniture designer, I want to save a project explicitly, so that I control when data is written.
76. As a furniture designer, I want the application to save my work when it exits normally, so that I do not lose my last changes.
77. As a furniture designer, I want the project saved in a versioned human-readable format, so that I can inspect and recover my data.
78. As a furniture designer, I want saved projects to preserve panels, room dimensions, orientations, locks, materials, colors, names, current view, and collision mode, so that reopening restores my working context.
79. As a furniture designer, I want the undo history to reset after reopening, so that it reflects only the current session.
80. As a furniture designer, I want a clear error when the project cannot be saved, so that I know my work may not be persisted.
81. As a furniture designer, I want a fullscreen mode, so that the 3D scene gets the maximum available space.
82. As a furniture designer, I want to leave fullscreen mode easily, so that I can return to the editing controls.
83. As a furniture designer, I want a status line showing the current view, collision mode, and conflict count, so that I can understand the scene state at a glance.
84. As a furniture designer, I want panels rendered with solid fills and simple lighting, so that I can distinguish their faces and orientation.
85. As a furniture designer, I want the selected panel visually highlighted, so that I know which panel the controls affect.
86. As a furniture designer, I want panels in a simple furniture-oriented color, so that the scene is easy to read without realistic textures.

## Implementation Decisions

### Application shape and technology

- The product is a desktop 3D CAD application for furniture, inspired by Pro100.
- The implementation uses Rust and GPUI.
- The MVP is a single Cargo package organized into modules. Separate workspace crates are intentionally deferred to keep solo development simple.
- The application is assembled from modules that can be tested independently.

### Architectural layers

- The architecture follows the SolidCraft-style L0–L5 layering as a conceptual dependency boundary. Level names are not used in module or directory names.
- L0 geometry provides vectors, planes, profiles, meshes, and measurements.
- L1 contains the sketch constraint solver and profiles, the B-rep kernel boundary, rendering and headless scene-description mathematics, and multibody dynamics.
- L2 document contains parameters, expressions, the feature timeline, incremental evaluation, and the component tree.
- L3 input/output owns design files and model import/export formats.
- L4 engine owns the session, command registry, and all user-visible operations.
- L5 contains GPU evaluation, the swappable desktop front end, and the MCP server.
- The application layer assembles the desktop application.
- The MVP implements axis-aligned panel geometry rather than a B-rep kernel. Sketch constraints, dynamics, MCP, and CLI are deferred.
- The document depends on neither commands nor UI.
- Every user-visible operation is a command in the engine.
- The front end remains swappable; no lower module depends on GPUI.
- Dependency direction follows the levels. Lower-level modules never depend on higher-level modules.

### Domain model

- A project contains a room, panels, document state, and the current session preferences needed to restore the working context.
- A room is a finite axis-aligned box with width, depth, and height, expressed in millimeters.
- Room dimensions are entered when a project is created. Width, depth, and height each accept values from 100 mm through 20,000 mm in 1 mm increments.
- A panel is an axis-aligned rectangular solid representing a sheet of chipboard (ДСП) or MDF.
- A panel has position, dimensions, orientation relative to the room, material, color, optional name, and one independent lock per dimension.
- A panel's orientation is stored relative to the room so that length and width remain tied to the panel's own axes.
- Panel length is measured along the material texture; panel width is measured across it.
- A new panel is 600 × 400 × 16 mm.
- Only thickness is locked by default. Locks are persisted with the panel.
- Every dimension must be greater than zero. Thickness may be any positive value when unlocked.
- A panel does not need a name. A generated descriptive name may be assigned when none is supplied.

### Project lifecycle and persistence

- Creating a project requires a project name and the room's width, depth, and height.
- The startup screen offers continuing the last project, creating a new project, and opening a recent project.
- A project is stored as versioned JSON in the application's user data directory.
- The saved document contains the schema version, room dimensions, panels, current view, and collision mode.
- Camera state for perspective view is not required to be restored.
- Explicit save is available through a keyboard shortcut. The application also saves when it exits normally.
- An automatic exit save failure is surfaced clearly and does not terminate the application.
- Undo history is session-local and is not persisted.
- A full project manager is not part of the MVP; the startup screen provides only the minimum recent-project access.

### Camera and views

- The scene provides perspective, front, rear, top, and bottom views.
- Standard views initially frame the entire room and allow subsequent zoom and pan.
- Perspective uses a free orbit camera.
- Alt/Option plus mouse drag rotates the camera. This gesture takes precedence over panel dragging, including when the gesture starts over a panel.
- Mouse wheel zooms. Camera movement is constrained so the camera does not pass through walls or panels.
- A Fit Room command restores the overview.
- The room surfaces facing the camera are active and visible. The surface with the smallest angle between its normal and the camera direction is the main surface.
- In perspective view, three surfaces are visible. When the camera looks upward, the ceiling replaces the floor. In a side view, only one surface is visible.
- Selection of the main surface and the nearest face uses the smallest-angle rule and includes hysteresis so the result does not flicker during small camera movements.

### Panel creation

- An explicit Add Panel button arms one panel placement.
- After the button is pressed, the next click on an active room surface creates a panel and disarms the button.
- The panel center is placed at the clicked point and aligned parallel to the selected surface.
- Near a corner, the panel is aligned to the far wall of the selected surface relative to the current view.
- If the placement conflicts with another panel or leaves the room, the panel is still created and marked as conflicting, as if advanced collision mode were active.
- The surface is determined from the click location using a ray hit test. When two surfaces are equally close, the current view provides the tie-break.

### Selection and panel settings

- One click selects a panel.
- A second drag started inside an already-selected panel moves it.
- Double click opens panel settings.
- Panel settings are a modal dialog over the 3D scene.
- Panel settings expose length, width, thickness, material, color, and optional name.
- Each numeric dimension has an adjacent lock toggle. An unlocked dimension can be edited numerically.
- Changes apply only on confirmation. Cancelling leaves the panel unchanged.
- Material options are chipboard and MDF. The selected color controls the rendered appearance; material type does not alter rendering.
- The selected panel displays resize handles at the centers of its face nearest the camera.
- Resize handles rebuild when the camera or main face changes.
- A handle resizes the panel along the axes of its face. The opposite face remains fixed.
- Locked dimensions do not expose resize handles.

### Movement

- Dragging a selected panel moves it continuously parallel to the two axes of the face most closely facing the camera. Its height or depth on the remaining axis does not change.
- WASD and the arrow keys move the selected panel in the main plane of the current view. W moves toward the top of the viewport and A toward the left.
- Keyboard movement uses a 1 mm step per key press.
- Toolbar movement commands act along the room's fixed axes: forward/back, left/right, and up/down. Their labels adapt to the current view while their actions remain world-aligned.
- Toolbar movement commands move as far as the active constraints permit, stopping at a panel or room boundary.
- Collision and room constraints are evaluated against the final requested transformation.

### Collision modes and constraints

- Basic mode forbids panel overlap and keeps panels inside the room.
- Basic mode permits panels to touch at their boundaries.
- A move or resize in basic mode stops at the nearest valid boundary instead of failing the whole operation. This allows a panel to be extended exactly to a neighbour.
- Advanced mode allows panel intersections and allows panels to lie partly or wholly outside the room.
- The I key toggles between basic and advanced modes. The active mode is always visible in the interface.
- Holding Shift while moving or resizing temporarily bypasses collision checks.
- Releasing Shift does not revert the result. Any resulting conflict remains and is marked.
- A conflict is an overlap with another panel or, in advanced mode, an extent outside the room.
- All conflicting panels receive a conflict marker. The selected conflicting panel additionally displays a translucent red volume indicating the conflict.
- New panels placed at conflicting locations are marked immediately.

### Editing, deletion, and history

- Add, delete, move, resize, and panel property changes are engine commands.
- The D key deletes the selected panel. A toolbar delete button provides the same operation.
- Delete does not require a confirmation dialog because it can be undone.
- Undo and redo are available through standard keyboard shortcuts.
- Undo and redo restore the complete previous state of a panel, including position, dimensions, orientation, locks, material, color, and name.
- View changes and collision-mode changes do not enter the edit history.

### Interface

- The application provides a 3D viewport, a top toolbar, a panel settings modal, and a status line.
- The toolbar contains Add Panel, delete, movement commands, view commands, collision-mode state, save, and fullscreen controls.
- The status line shows the current view, active collision mode, and conflict count.
- Fullscreen mode hides the surrounding interface and can be exited easily.
- Panels use solid fills with simple directional lighting, a room grid, selection highlighting, and silhouette edges.
- Realistic textures, physically based rendering, and shadows are not part of the MVP.

### Rendering and graphics

- The application uses a GPU rendering path for the viewport.
- Headless or alternative hosts are not required in the MVP, but scene description remains independent from the GPUI host so it can be rendered by another front end later.
- The MVP targets the development platform, macOS. Portability is preserved through architecture but is not separately verified in this release.

## Testing Decisions

- Tests assert externally observable behavior and stable domain results. They avoid coupling to private implementation details or GPUI widget structure.
- The primary seam is the engine/application command API. Commands operate on a document and produce a resulting document or an explicit result describing the applied movement and resulting state.
- The engine seam covers panel creation, selection-independent document mutation, move limits, resize limits, dimension locks, collision detection, temporary Shift bypass, conflict marking, room-boundary handling, undo, and redo.
- The pure geometry module has its own seam for volume overlap, nearest-face and main-surface selection, and valid-boundary calculation. These tests use geometry inputs directly and do not construct a document fixture.
- The input/output module has a round-trip seam for versioned JSON. Tests save a representative project and reload it, asserting preservation of room, panels, orientations, locks, material, color, name, view, and collision mode.
- GPUI and 3D interaction behavior is verified by manual acceptance rather than automated snapshot tests. Headless GPUI tests are excluded because their rendering is not reliable enough for the MVP.
- Manual acceptance covers project creation, panel addition on each visible surface, selection, double-click settings, resize handles, toolbar movement, keyboard movement, mouse dragging, collision stopping, Shift conflicts, I-mode toggle, deletion, all views, and save/restart behavior.
- There is no prior automated test code in the repository; the pure geometry, engine, and input/output suites establish the initial prior art.
- Unit tests are preferred over integration-test harnesses for the MVP. Command-level integration tests may use the same public engine API without introducing another seam.

## Out of Scope

- A B-rep geometry kernel and arbitrary solid modeling.
- Sketch profiles and a geometric constraint solver.
- Rigid-body dynamics, joints, forces, and time integration.
- Expressions, parameter dependencies, feature timelines, and incremental feature evaluation.
- STEP, STL, OBJ, 3MF, and glTF import or export.
- MCP server and headless CLI hosts.
- Separate workspace crates and a multi-package build.
- Cross-platform verification beyond the development platform.
- Realistic material textures, physically based rendering, and shadow maps.
- Furniture assembly semantics, panels derived from a cut list, hardware, edge banding, drilling, fittings, and manufacturing output.
- Rotation editing of panels beyond their creation orientation.
- Grid snapping for mouse placement and dragging.
- Numeric coordinate entry outside the panel settings dialog.
- Duplicate-panel commands.
- A full project manager, including renaming, moving, and deleting project files.
- Persisting camera position and undo history.
- Automatic conflict resolution, collision avoidance, or snapping beyond stopping at exact boundaries.
- Rotation of the room or panels relative to the room axes.
- Multi-selection and simultaneous editing of multiple panels.

## Further Notes

- The panel is the central domain entity and its material and orientation must survive editing and serialization.
- The primary acceptance scenario is: create a project with a room; add panels on the visible surfaces; select and edit a panel through the modal dialog; resize it with a handle; move it with toolbar commands, keyboard, and mouse; stop it at a panel or room boundary; create a conflict using Shift; mark it using the I-key toggle; delete it with D; switch through every view; then save, restart, and recover the project.
- The basic-mode rule that a transform stops at a valid boundary is central to the intended workflow. A transform that would overlap another panel must continue to the exact contact position rather than be rejected as a whole.
- Advanced mode is an intentional authoring and inspection mode, not a validation failure. Conflicts are expected data to be seen and resolved, not errors that block editing.
- Dimension locks are a first-class part of the panel model rather than a temporary UI state. They can be changed per dimension and are persisted with the project.
- Because the room has finite dimensions and panels are axis-aligned solids, all collision and movement calculations can be implemented without the deferred B-rep kernel.
- The level boundaries allow future kernel, sketch, dynamics, IO-format, MCP, and CLI work to be added without turning the document into a UI-dependent application.
