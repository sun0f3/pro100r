# Glossary

This glossary defines the domain language used by the application. Use these terms consistently in specifications, issues, code, and tests.

## Project

A named design document with one room and its panels. A project is created with a name and the room's width, depth, and height, and is persisted as a versioned JSON file.

## Room

The finite axis-aligned volume in which panels are designed. It has width, depth, and height, expressed in millimeters, and is established when the project is created.

## Active surface

One of the room surfaces the user works on. Active surfaces are the clickable locations for adding a panel, and they drive panel placement, shadow footprints, the main surface and the axis triad. In perspective view exactly three surfaces are active (the far wall on each axis); in a standard view exactly one is active. The near walls are never active. When the camera looks upward, the ceiling replaces the floor. The rule is recorded in ADR-0002.

## Painted surface

One of the room surfaces the viewport draws. A surface is painted when the camera is on its inside, i.e. we see the face the room shows us; a face seen from outside is hidden. In perspective the three far faces are painted when the camera stands outside the room on all three axes, and the near walls and the ceiling join them once the camera is inside the room's footprint (up to all six from inside). A standard view paints exactly the surface it looks at. A painted surface is not necessarily active: only active surfaces are clickable. The rule is recorded in ADR-0002.

## Main surface

The active room surface whose normal forms the smallest angle with the camera direction. It determines keyboard movement and the plane used for mouse placement.

## Panel

The primary domain entity: a rectangular sheet-material part representing a piece of chipboard (ДСП) or MDF. A panel has a position, dimensions, orientation relative to the room, material, color, decor, optional name, and independent dimension locks.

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

## Decor

The built-in surface finish of a panel: `0` flat (the panel colour alone) or `1`
wood. Wood is a procedural, seamless sRGB texture whose grain runs along the
panel's Length; the panel colour tints it. The tile is 1200 × 600 mm. Decor is
saved with the panel; missing decor in older files loads as flat.

## Orientation

A panel's rotation relative to the room axes. Orientation is preserved so that Length and Width continue to refer to the panel's own axes.

## Selection

The set of panels the editing controls act on. A selection always has a
**primary** panel: the last one clicked. The scene highlights every selected
panel in translucent blue with bold black edges.

### Multi-selection

More than one selected panel, built by Shift+clicking. A plain click replaces the
selection with the clicked panel. When a multi-selection exists, a floating Docker
in the top-left of the free Viewport area offers **Align Bottom** and **Align Top**, which
move every other selected panel to the primary panel's bottom (`min Z`) or top
(`max Z`) face as one undoable command.

### Group selection

Clicking any panel of a Group selects every visible member of that group, with the
clicked panel as the primary. Ctrl/Cmd-clicking a panel adds or removes only that
panel, which is how a single member is selected for editing. A selection is a
group selection exactly when it equals all of the group's visible members; only
then do the group box, its resize handles and rigid movement apply.

## Group

A named set of Panels that moves and stretches as one object. Groups are flat — a
group contains panels, never another group — and a panel belongs to at most one
group. Membership is stored on the panel (`Panel.group`); the project owns the
group's identity and name. Grouping, ungrouping and renaming are undoable
Commands. Groups are saved with the project; older files load with no groups.

_Avoid_: assembly, cluster, container

## Group box

The axis-aligned box enclosing a Group's visible panels, drawn as edges around
the group while the group is selected (strongly) or one of its panels is hovered
(faintly). A group with fewer than two visible panels has no box.

## Group stretch

Resizing a Group from a side handle of its Group box. The opposite side stays
fixed. Along the dragged axis the group's spans are split into **fixed spans**
(panels whose size there cannot change: thickness-aligned or locked dimensions)
and **free spans** (gaps and the lengths of panels that can stretch). Only the
free spans scale, so a cabinet's 18 mm sides keep their thickness while its
shelves absorb the whole growth and touching parts stay touching. Basic mode
stops growth at the room wall or the first outside neighbour; Shift bypasses the
check. One undoable Resize command.

## Resize handle

One of four square grips at the midpoints of the sides of the selected panel's
camera-facing face. Dragging a handle moves that one side to the pointer while the
opposite side stays fixed, so a handle resizes exactly one dimension. A locked
dimension has no handles. The decision is recorded in ADR-0008.

## Extend panel

The **R** command: stretching the selected Panels out to their perpendicular
neighbours in the main plane of the current View. Each end travels to the nearest
Panel standing across it, or to the room wall; an end that already abuts something
stays put, and in Advanced mode only the walls bound the reach. A Panel stretches
along its longer stretchable side, so the thickness and a locked dimension never
stretch. One press is one undoable Command for the whole selection, and a press
that reaches no further records nothing. The decision is recorded in ADR-0014.

_Avoid_: resize, scale

## Panel gesture

A pointer interaction that edits the selection: dragging a Panel to move it,
dragging a Resize handle, or dragging a Group box handle to stretch the group. A
gesture starts on the primary button and resolves every frame from the anchors —
the panels and the hit point captured at its start — instead of compounding the
previous frame. A gesture is **one undo step**: it
previews its live state every frame and records its net effect when it ends. A
right-click during a move drag is the clone gesture, in two phases stored inside
the drag: the **first** click forks — a copy stays under the cursor and keeps the
drag, while the Panels the drag started on go back to their start positions — and
**later** clicks stamp standalone copies where the Panel in hand is, so one drag
can leave many Panels, again without a context menu. During any other panel
gesture a right-click cancels it, and a right-click with no gesture in flight
opens the context menu. The decision is recorded in ADR-0013.

## Keyboard nudge

A one-key move of the selected Panel in the **window's** direction. The
arrow keys and WASD share the four screen directions, and **Q** and **E** add
the two depth directions (toward the viewer and away from it); the camera's
screen basis maps each onto the room axis that dominates it, so the Panel
follows the arrow as drawn on screen in every View. The distance scales with the
modifiers: a bare
arrow moves 1 mm, **Shift+arrow** moves 10 mm, and **Shift+Alt+arrow** travels
until the Panel reaches its limit — the nearest valid boundary in Basic mode,
otherwise the room wall. Every nudge that moves the Panel is one undoable
Command. The decision is recorded in ADR-0007.

## Hidden panel

A Panel temporarily removed from the Viewport without leaving the document: it is
not drawn, not pickable, and its contact patches are not shown. It stays in the
FeatureManager, where the eye column restores it, and in the saved project (the
hidden state itself is not saved). Right-clicking a Panel hides the whole
selection it belongs to, not only the primary Panel. Hiding is presentation
state: not persisted and not undoable. The decision is recorded in ADR-0011.

## Eye column

The visibility column of the FeatureManager design tree. Each Panel row carries an
eye: open when the Panel is visible, struck through when it is hidden. Clicking the
eye toggles visibility without selecting the Panel.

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

## Main plane

The plane the current View shows: the projection plane of a standard view (in
Front, the room's back wall) and, in Perspective, the plane of the screen. It is
perpendicular to the View's depth — the room axis the camera looks along, reduced
to its dominant axis the way **Q** and **E** reduce it. Keyboard nudges stay in it
(ADR-0007), and so does the stretch line of an Extend panel (ADR-0014).

## Depth buffer

The offscreen depth attachment of the Viewport. It is `Depth32Float`, reversed
(near maps to 1, far to 0, clear value 0) and compared with `Greater`; opaque
faces write depth, while lines, decals and contact patches test it without
writing. Depth replaces the former paint order, which is historical (ADR-0005,
superseded by ADR-0010).

## RenderScene

The toolkit-free scene data `pro100r-core` builds for one frame: room surfaces,
grid and axes, panel instances, screen-space edges, contact patches, translucent
decals, bounds and camera. `pro100r-gpu` uploads it; there is no separate UI copy.

## Contact patch

The rectangle where one panel's face meets the opposite face of another panel,
within the contact tolerance (0.5 mm). It is rendered as a translucent fill plus
a rim with depth `Always`, so it stays visible through the panels that hide it.
The Contact mode chooses Selected, All or Off.

## Editor shell

The window around the scene. These are UI terms: none of them is a domain entity.

### Viewport

The area of the editor window that shows the 3D scene. It fills the whole window content area; Dockers hang over it instead of shrinking it. The scene is drawn by a wgpu callback into an offscreen target and blitted into egui's pass; the window itself stays depthless and MSAA-free (ADR-0010).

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

### Component

One named part of the workbench that owns a rectangle of the window and paints
its content there: the Menu bar, the CommandManager, the FeatureManager, the
heads-up view card, the Viewport, the Status bar, the PropertyManager and the
file dialogs. A Component returns content; `ui_kit` owns the surface's chrome.
The map is recorded in ADR-0009.

_Avoid_: widget, panel, view

### Menu bar

The window's top row: File, Edit, View and Insert, plus the open project's
name. Its menus are data from the command table. The Menu bar belongs
to the window and is a Docker, not a Modal.

### CommandManager

The ribbon under the Menu bar: the mode block on the left and the mode's tabs
of command groups to its right. In Design the tabs are **Model** (Panels, Edit,
Move, Collisions) and **View** (View, Display, Contacts, Appearance); the other
modes have no tabs yet. The tab layout is data (`commands::RIBBON`, selected by
`commands::ribbon(mode)`); labels, shortcuts, enabled state and actions come
from the command table.

_Avoid_: Toolbar, toolbar tab

### Command

One user action, identified by a stable string id, with a label, an optional
shortcut, an enabled predicate and a checked state. The Menu bar, the
CommandManager and the keyboard map all read the same command table, so a
command is declared once and appears everywhere.

### FeatureManager

The Docker on the left that shows the project's structure: the project name, the
Room's dimensions, every Group (a foldable row with its panels indented below it)
and every ungrouped Panel. It is a read-only view of the engine: clicking a row
selects that Panel or Group (Ctrl/Cmd-click extends the selection),
double-clicking a Panel opens the PropertyManager, and double-clicking a Group
opens its GroupSettings. A group's eye hides or restores every member; the
disclosure triangle folds the group without changing the selection. The fold
state is presentation-only and not saved.

_Avoid_: Browser, tree view, design tree

### Heads-up view card

The floating Docker in the top-right corner of the Viewport with the View
orientation commands and Fit Room. It sits over the scene and does not change
its projection.

### PropertyManager

The Modal that edits the selected Panel: Length, Width, Thickness with their
dimension locks, the optional name, the material, the colour and the Decor tile. The working
copy is validated only on confirm; a rejected dimension keeps the Modal open and
the Panel unchanged.

### GroupSettings

The Modal that renames a Group, opened by double-clicking the group's
FeatureManager row. The name field takes the focus with the name selected when
the Modal opens. Confirming a non-empty name is one undoable Rename Group
command; an empty name keeps the Modal open. Cancelling or Escape leaves the
name unchanged.

### Status bar

The Docker at the bottom of the Viewport that shows the current mode's readout,
built from `status_bar::segments`. In Design: View, Collision mode, Conflict
count, the number of contact patches currently shown and the Contact mode, the
multi-selection count, and the primary selected panel's name and centre
coordinates in millimetres, with the grid, units and zoom on the right. In List:
the number of parts, stocks and area. In Cutting: sheets, utilisation and waste.

_Avoid_: status line

### Widget registry

The per-frame table of widget names to painted rectangles that lets tests and
components address a widget by name instead of by pixel. Every named widget
publishes itself there each frame.

### Mode

One of the workbench's full-screen workspaces: **Design** (the 3D editor),
**List** (the parts list) and **Cutting** (the cutting plan). A Mode replaces the
ribbon's tabs, the centre of the window and the status bar, and shares the one
document — its project, history and selection — with every other mode. A Mode is
presentation state: never saved, never undoable. Only Design edits the document.

_Avoid_: workspace, layout, view, tab

### Mode switcher

The block at the ribbon's left edge that names the current Mode and opens the
dropdown that switches it. It is the one piece of chrome that stays in the same
place in every Mode, and it is disabled while a Modal or a live pointer gesture
owns the window (ADR-0015).

### Stock

The sheet material one kind of part is cut from: the Material, the colour, the
Decor and the thickness, taken together. Parts of different Stock are cut from
different sheets and never share a List group or a Cutting sheet. Thickness
groups to a tenth of a millimetre.

_Avoid_: material (that is one field of a Stock), batch, lot

### Parts list

The List mode's table: every Panel of the project, grouped by Stock, with one row
per unique name and size, a count and an area in m². A row selects every panel
behind it. The filter narrows the rows by the name a person sees — the typed name
or the generated `Panel N` — and the totals cover what is visible.

### Cutting plan

The Cutting mode's answer: which part goes on which sheet at which position, and
the share of the sheets the parts use. The nesting is a deterministic guillotine
best-fit; a part with a Decor that has a grain direction is never rotated, a part
that fits no sheet is reported as unplaced, and the percentage counts the whole
sheet, trim and kerf included.

_Avoid_: nesting (that is the algorithm), layout, optimisation

### Sheet format

The length, width, kerf and trim the plan is cut with, defaulting to 2800 × 2070
mm, 4 mm kerf and 10 mm trim. It is document data (`Project.sheet`), saved with
the project and edited on the Cutting strip; changing it is not an undoable edit.
One format serves every Stock; the thickness comes from the Stock.

### Kerf

The width of the saw cut between two parts on a sheet, in millimetres. Free
rectangles are split with the kerf between the part and the remainder, so two
parts never share an edge.

### Trim

The unusable edge around a sheet, in millimetres. Parts are laid out inside the
trimmed area; the percentage still counts the full sheet, so the trim shows up as
waste.
