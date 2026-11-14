# Panel groups move and stretch as one object

**Status:** accepted

Panels can be grouped. A group is a named, flat set of panels; a panel belongs
to at most one group. The group's identity and name live in the project, while
membership is a field on the panel (`Panel.group`). That split lets the existing
complete-panel undo snapshots restore membership for free, and lets a saved
project carry groups as an optional backward-compatible field.

A group is selected exactly when the selection equals all its visible members.
Clicking any member selects the group (the clicked panel stays primary);
Ctrl/Cmd-clicking selects one member for editing. The selected group draws its
bounding box through the regular line path, and its four side handles sit on
that box instead of on a single panel. Dragging a member moves every selected
member by one common delta, with Basic-mode limits intersected across the
members so the group stays rigid against walls and outside panels.

Stretching is the reason the group exists. The dragged side defines a factor on
the group's extent; the opposite side is fixed. Along the axis the group is
decomposed into **fixed spans** (panels whose size there cannot change:
thickness-aligned panels, locked Length/Width) and **free spans** (gaps plus the
lengths of panels that can stretch). Only the free spans scale, through a
piecewise-linear coordinate map. A cabinet with two 18 mm sides and a 582 mm
shelf therefore gains all its growth in the shelf — doubling the group turns the
shelf into 1200 mm, keeps the sides 18 mm, and keeps every contact closed. A
locked or thickness-aligned member keeps its size and is translated; a member
face that defines a group boundary is pinned to the mapped boundary so the box
tracks the handle. Basic mode binary-searches the largest factor that keeps every
member inside the room and clear of outside panels; Shift bypasses the check.
The result is one undoable Resize command.

## Considered Options

- **A group transform matrix (position/scale applied at render and edit time).**
  Panels are the domain entity and their dimensions are real; inventing a second
  transform would make the PropertyManager, collision checks and saved files
  disagree about a panel's true size. Rejected.
- **Scaling every panel's stretchable dimension by the group factor.** The
  thickness of fixed side panels then enters the scaling, so a stretched cabinet
  opens small gaps at every side and shelves stop touching. Rejected in favour of
  scaling only the free spans.
- **Pushing the whole delta into one designated panel.** Two compartments or
  several shelves would not share the growth, and the designated panel is an
  arbitrary choice. Rejected.
- **Nested groups.** A group of groups needs a tree, per-level transforms and a
  new selection model; the request is flat groups. Deferred.
- **Keeping groups out of the saved file.** A project reopened without its
  assemblies loses the main structure the user built. Rejected; `groups` and
  `Panel.group` are optional fields, so the schema version stays 1.

## Consequences

- `GroupPanels` changes both the panels and the project's group list; its
  inverse swaps the added and removed group lists, so undo/redo stays one step.
- Deleting the last member leaves the group entity in place (invisible, no box)
  so undoing the deletion restores membership without a second command.
- A group's box, handles and stretch use only visible members; hidden panels
  stay members but are not manipulated.
- The FeatureManager fold state is presentation-only, like the hidden set.
- The floating align Docker now starts to the right of the docked
  FeatureManager, and the Viewport ignores pointer input over its rectangle, so
  a multi-selection no longer covers the tree row that describes the selection.
