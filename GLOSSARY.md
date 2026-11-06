# Glossary

This glossary defines the domain language used by the application. Use these terms consistently in specifications, issues, code, and tests.

## Project

A named design document with one room and its panels. A project is created with a name and the room's width, depth, and height, and is persisted as a versioned JSON file.

## Room

The finite axis-aligned volume in which panels are designed. It has width, depth, and height, expressed in millimeters, and is established when the project is created.

## Active surface

One of the room surfaces currently visible to the camera. Active surfaces are clickable locations for adding a panel. In perspective view, three surfaces are active; in a side view, one is active. When the camera looks upward, the ceiling replaces the floor.

## Main surface

The active room surface whose normal forms the smallest angle with the camera direction. It determines keyboard movement and the plane used for mouse placement.

## Panel

The primary domain entity: a rectangular sheet-material part representing a piece of chipboard (ДСП) or MDF. A panel has a position, dimensions, orientation relative to the room, material, color, optional name, and independent dimension locks.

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

## Collision mode

The rule set governing whether panel conflicts are permitted:

- **Basic mode** forbids overlaps and keeps panels inside the room. Transforms stop at the nearest valid boundary.
- **Advanced mode** permits overlaps and allows panels to extend outside the room.

## Conflict

A condition in which a panel overlaps another panel or extends outside the room. In Advanced mode a Conflict is allowed to persist and is marked on every affected panel.

## Collision bypass

A temporary state, activated by holding Shift during a move or resize, in which conflict checks are suspended. Releasing Shift leaves the resulting Conflict in place.

## Command

The engine-level representation of every user-visible edit, including adding, deleting, moving, resizing, and changing a panel. Commands support undo and redo and do not depend on the user interface.

## View

The camera presentation of the scene: perspective, front, rear, top, or bottom. Changing View is not an editable document action and is not recorded in undo history.
