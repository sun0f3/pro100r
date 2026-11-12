# Glossary

This glossary defines the domain language used by the application. Use these terms consistently in specifications, issues, code, and tests.

## Project

A named design document with one room and its panels. A project is created with a name and the room's width, depth, and height, and is persisted as a versioned JSON file.

## Room

The finite axis-aligned volume in which panels are designed. It has width, depth, and height, expressed in millimeters, and is established when the project is created.

## Active surface

One of the room surfaces currently visible to the camera and painted by the scene. Active surfaces are clickable locations for adding a panel. In perspective view, exactly three surfaces are active; in a standard view, exactly one is active. The near walls are never active, so the scene never shows more than three room surfaces. When the camera looks upward, the ceiling replaces the floor. The rule is recorded in ADR-0002.

## Main surface

The active room surface whose normal forms the smallest angle with the camera direction. It determines keyboard movement and the plane used for mouse placement.

## Panel

The primary domain entity: a rectangular sheet-material part representing a piece of chipboard (ДСП) or MDF. A panel has a position, dimensions, orientation relative to the room, material, color, optional name, and independent dimension locks.

Not to be confused with a Docker: a Docker is a bar of the editor shell, a Panel is a piece of sheet material.

_Avoid_: detail, part, docker

## Detail

An alternative user-facing word for Panel. Prefer **Panel** in product terminology and implementation.

## Length

A panel dimension measured along its material texture. Length is stored relative to the panel's orientation, not to the room axes.

## Width

A panel dimension measured across the material texture, perpendicular to Length.

## Thickness

A panel dimension measured through the sheet material. Thickness is locked by default on a new panel.

## Dimension lock

A per-panel, per-dimension restriction that prevents the dimension from being changed. A new panel has only Thickness locked. Locks are properties of the panel and are saved with it.

## Material

The sheet material of a panel: chipboard (ДСП) or MDF. Material is recorded in the model but does not by itself affect rendering.

## Orientation

A panel's rotation relative to the room axes. Orientation is preserved so that Length and Width continue to refer to the panel's own axes.

## Selection

The set of panels the editing controls act on. A selection always has a
**primary** panel: the last one clicked. The scene highlights every selected
panel in translucent blue with bold black edges.

### Multi-selection

More than one selected panel, built by Shift+clicking. A plain click replaces the
selection with the clicked panel. When a multi-selection exists, a floating Docker
in the top-left of the Viewport offers **Align Bottom** and **Align Top**, which
move every other selected panel to the primary panel's bottom (`min Z`) or top
(`max Z`) face as one undoable command.

## Resize handle

One of four square grips at the midpoints of the sides of the selected panel's
camera-facing face. Dragging a handle moves that one side to the pointer while the
opposite side stays fixed, so a handle resizes exactly one dimension. A locked
dimension has no handles. The decision is recorded in ADR-0008.

## Keyboard nudge

A one-key move of the selected Panel in the **window's** screen direction. The
arrow keys and WASD share the four directions; the camera's screen basis maps
each onto the room axis that dominates it, so the Panel follows the arrow as
drawn on screen in every View. The distance scales with the modifiers: a bare
arrow moves 1 mm, **Shift+arrow** moves 10 mm, and **Shift+Alt+arrow** travels
until the Panel reaches its limit — the nearest valid boundary in Basic mode,
otherwise the room wall. Every nudge that moves the Panel is one undoable
Command. The decision is recorded in ADR-0007.

## X-ray

A future scene mode that shows hidden panel faces and edges as well, instead of
only the visible ones. The scene description already carries the option; there is
no UI toggle yet.

## Shadow

A scene presentation setting in the Toolbar's **Dev** tab. When enabled in
Perspective, the primary selected panel's footprint is projected onto every visible
Room surface. Shadows are not persisted and are disabled in standard views.

## Collision mode

The rule set governing whether panel conflicts are permitted:

- **Basic mode** forbids overlaps and keeps panels inside the room. Transforms stop at the nearest valid boundary.
- **Advanced mode** permits overlaps and allows panels to extend outside the room.

## Conflict

A condition in which a panel overlaps another panel or extends outside the room. In Advanced mode a Conflict is allowed to persist and is marked on every affected panel.

## Collision bypass

A temporary state, activated by holding Shift during a pointer move or resize
gesture, in which conflict checks are suspended. Releasing Shift leaves the
resulting Conflict in place. Keyboard nudges never bypass the checks: there
Shift scales the step (ADR-0007).

## Command

The engine-level representation of every user-visible edit, including adding, deleting, moving, resizing, and changing a panel. Commands support undo and redo and do not depend on the user interface.

## View

The camera presentation of the scene: perspective, front, rear, top, or bottom. Changing View is not an editable document action and is not recorded in undo history.

## Paint order

The back-to-front sequence in which the Viewport paints Panels, so that a nearer
Panel covers a farther one. Pairs of non-intersecting Panels whose screen
silhouettes overlap are ordered geometrically; Panels that share no screen area
fall back to their centre depth. The contract is recorded in ADR-0005.

## Panel group

All the drawable parts of one Panel — its faces, its edges, its hover and
selection styling, and its conflict markers — painted together at the Panel's
place in the Paint order. No other Panel's primitives ever appear inside a Panel
group.

## Editor shell

The window around the scene. These are UI terms: none of them is a domain entity.

### Viewport

The area of the editor window that shows the 3D scene. The Viewport fills the whole window content area; Dockers hang over it instead of shrinking it.

_Avoid_: canvas, scene view

### Docker

A named bar of the editor shell that hangs over the Viewport and covers part of it. A Docker never changes the Viewport's rectangle or the scene's projection — it hides what is behind it and takes the pointer input over its own area. Every Docker has its own name (Toolbar, Browser, Status line).

_Avoid_: chrome, overlay, floating panel, fixed panel, panel

### Modal

A full-window dialog layer that temporarily owns the editor. While a Modal is
open, the Viewport receives no pointer input — hover, clicks, drags, and the
wheel are blocked by its backdrop — and the keyboard is routed to the Modal's
own handling. A Modal is not a Docker: it covers the whole window and blocks
everything behind it, while a Docker owns only its own band. The pointer
contract is recorded in ADR-0006.

_Avoid_: popup, overlay

### MenuBar

The window's top bar: a home action that returns to the start screen and the name of the open project. The MenuBar belongs to the window, not to the scene, and is not a Docker. Not implemented yet.

### Toolbar

The horizontal Docker at the top of the Viewport that holds the main tools. It has
two tabs: **Main** with the editing commands and **Dev** with developer scene
settings, currently the Shadow toggle.

### Browser

The Docker that shows the project's structure — the room and its panels. Not implemented yet.

### Status line

The Docker at the bottom of the Viewport that shows the current state: View, Collision mode, Conflict count, the multi-selection count, and the primary selected panel's name and centre coordinates in millimetres.

_Avoid_: status bar
