# design.md — the pro100r visual language

**Status:** proposed. This document describes the look the app should adopt; it
does not change behaviour by itself.
**Reference:** the SolidCraft-style prototype in
`~/Downloads/stitch_furniture_cad_solidcraft_redesign/code.html`, captured in
[`docs/screenshots/prototype-solidcraft.webp`](docs/screenshots/prototype-solidcraft.webp).
**Companions:** [`AGENTS.md`](AGENTS.md) (token contract, terminology),
[ADR-0009](docs/adr/0009-egui-front-end-and-components.md) (egui front end),
[ADR-0001](docs/adr/0001-dockers-hang-over-the-viewport.md) (dockers over the
Viewport), [`GLOSSARY.md`](GLOSSARY.md). If this document and an ADR disagree,
the ADR wins.

The prototype is a **visual reference, not a feature list**. We take its
density, palette, hierarchy and component language. We do not take its AI
assistant, document tabs, cloud/donate chrome or the macOS traffic lights.

---

## 0. How to read this document

- **Must** rules are part of the design contract. **Should** rules are defaults
  a builder may trade away with a reason.
- Values are written as CSS hex for readability. In Rust they are the `u32`
  tokens in `crates/pro100r-core/src/theme.rs` (`0xRRGGBB`, or `0xRRGGBBAA` for
  translucent tokens). UI code never spells a colour: it reads `Tokens` (and,
  for the 3D scene, the `SceneTokens` palette).
- The prototype's Tailwind values are the origin of the numbers below. Where
  they fail contrast or do not exist in egui (backdrop blur, font weights,
  letter-spacing), this document is authoritative and records the substitute.
- Everything here is checked in **both** themes. Dark is the default; light is a
  first-class peer, not an afterthought.

## 1. Intent and principles

A furniture CAD workbench should feel like an instrument: dense, quiet, exact.
The model is the bright thing; the chrome is a dark, thin frame around it.

1. **Dense but calm.** 24–40 px bars, 10–12 px labels, 26 px controls. Density
   comes from alignment and hairlines, not from packing.
2. **One interactive accent.** Circuit blue marks selection, focus, active tools
   and primary actions. Nothing else may compete with it.
3. **Wood is the only warm mass.** In the scene, oak is the colour event. The
   chrome stays cool neutral; amber/rose/emerald are reserved for state.
4. **Structure with hairlines.** 1 px borders define docked chrome. Shadows are
   for things that float over the Viewport: the heads-up card, menus, dialogs.
5. **Numbers look like numbers.** Dimensions, coordinates, IDs, snap and zoom
   are monospaced; labels are proportional. A value never shifts when it counts
   up.
6. **Style pass, not a rebuild.** We restyle the existing shell and components.
   New structural UI (persistent Inspector, document tabs, command palette) is a
   separate decision — see §16.

### At a glance: today → target

| Region | Today | Target |
| --- | --- | --- |
| Surfaces | neutral grey `#1e2228` / `#101014` | navy `#12161f` / `#0c0f14` |
| Accent | steel blue `#4a6da8`, yellow highlight | cyan `#0ea5e9`, sky text |
| App bar | 26 px | 40 px |
| Ribbon | 84 px, text buttons | 96 px (28 tabs + 68 tools) |
| FeatureManager | 208 px | 288 px |
| Status bar | 26 px | 24 px |
| Type | 14 / 13 / 12 / 10 px | 12 / 11 / 10 / 9 px |
| Viewport | light only | theme-aware |
| PropertyManager | modal, generic fields | modal with Inspector card language |
| Theme | dark only | dark + light, user choice |

## 2. Theme model

Two palettes, one set of semantic roles:

```rust
pub enum Theme { Dark, Light }          // default: Dark

impl Theme {
    pub fn tokens(self) -> Tokens { ... }   // Tokens::DARK / Tokens::LIGHT
    pub fn scene(self) -> SceneTokens { ... }
}
```

- The active palette is installed once per frame through `Tokens::set`, exactly
  as today. `ui_kit::style::apply` and every kit helper then follow
  automatically.
- The 3D scene follows too: the `scene` module stops reading compile-time
  constants and reads a `SceneTokens` value for the active theme (§9).
- A theme change repaints immediately; no restart, no project reload.
- Theme is a **user preference**, not document data: it is not written into
  `.p100`/`.json` project files and is not part of undo history.
- Both themes must pass the contrast checks in §3.4 and the same component
  recipes. A component that only works in dark is unfinished.

## 3. Palette

### 3.1 Surfaces and structure

| Token | Dark | Light | Role |
| --- | --- | --- | --- |
| `bg` | `#0c0f14` | `#e9edf3` | window void, behind everything |
| `space` | `#11151f` | `#f1f4f8` | Viewport space outside the Room |
| `chrome` | `#0c0f14` | `#e4e9f0` | status bar |
| `panel` | `#12161f` | `#f6f7f9` | app bar, ribbon, Docker rails |
| `surface` | `#181e2b` | `#ffffff` | cards on rails, active tab, dialogs |
| `raised` | `#1e2638` | `#eceff4` | hover fill, header strips, inactive buttons |
| `field` | `#0c0f14` | `#ffffff` | text and numeric inputs, wells |
| `active` | `#273147` | `#dde4ee` | pressed / toggled fill |
| `overlay` | `0x000000a6` | `0x0b12204d` | modal backdrop |
| `border` | `#2a344a` | `#d5dce7` | 1 px hairlines |
| `border_strong` | `#37435f` | `#b9c4d4` | emphasised borders, scrollbar thumb |
| `lock` | `#d6a35c` | `#92400e` | lock / pinned hint |

**Elevation rule.** A rail is `panel`; a card on a rail is `surface`; a field in
a card is `field`; a card inside a dialog is `panel`. Never stack two identical
surface fills against each other without a border.

### 3.2 Text

| Token | Dark | Light | Role |
| --- | --- | --- | --- |
| `ink` | `#e2e8f0` | `#1a2233` | primary text, values, active names |
| `ink_dim` | `#cbd5e1` | `#3f4a5e` | secondary text, tree names |
| `ink_muted` | `#8290ab` | `#5b6b84` | labels, hints, inactive tabs |

### 3.3 Accent and state

| Token | Dark | Light | Role |
| --- | --- | --- | --- |
| `accent` | `#0ea5e9` | `#0284c7` | selection stroke, focus, active icon, links |
| `accent_soft` | `#0d3751` | `#e0f2fe` | selected row fill |
| `accent_deep` | `#0369a1` | `#0369a1` | filled primary button, active segment |
| `on_accent` | `#ffffff` | `#ffffff` | text on `accent_deep` only |
| `highlight` | `#7dd3fc` | `#0369a1` | active toggle text, selected numeric values |
| `success` | `#34d399` | `#047857` | valid, contacts, zero conflicts |
| `warning` | `#fbbf24` | `#b45309` | collision, last action, caution |
| `danger` | `#fb7185` | `#be123c` | conflicts, delete, destructive hover |

- `accent` is a **stroke** colour. Never set small text in `accent` on a light
  surface (light accent on white is 4.1:1).
- `accent_deep` is the only fill that carries white text. Hover `#0a72ad`,
  pressed `#075985` (both pass 4.5:1 with white).
- State colours never become decoration: a zero-conflict counter is `success`;
  the label "Conflicts" stays `ink_muted`.

### 3.4 Contrast

Measured against the surface each colour is used on (WCAG 2.1 ratio):

| Pair | Ratio | Verdict |
| --- | --- | --- |
| dark `ink` / `panel` | 14.7 | AA / AAA |
| dark `ink_muted` / `panel` | 5.6 | AA |
| dark `highlight` / `accent_soft` | 7.5 | AAA |
| dark `success` / `panel` | 9.4 | AAA |
| dark white / `accent_deep` | 5.9 | AA |
| light `ink` / `panel` | 15.0 | AAA |
| light `ink_muted` / `panel` | 5.1 | AA |
| light `highlight` / `active` | 4.6 | AA |
| light white / `accent_deep` | 5.9 | AA |
| light `success` / `white` | 5.5 | AA |

Rules: body text ≥ 4.5:1; UI strokes ≥ 3:1; disabled text is exempt but must
still be readable. A new colour is not accepted until its ratios are recorded
here or in a test.

### 3.5 Selection, hover, focus

| State | Recipe |
| --- | --- |
| Hover | `raised` fill; text `ink` |
| Pressed | `active` fill; text `ink` |
| Selected row / card | `accent_soft` fill, 1 px `accent` at 35 %, text `ink` |
| Toggle on | `active` fill, 1 px `accent` at 30 %, text `highlight` |
| Focus | 1 px `accent` border, no glow |
| Disabled | `surface` fill, `ink_muted` text, no border |
| Error field | 1 px `danger` border; 9 px `danger` hint below |
| Panel in the scene | `accent` faces at ~30 %, `accent` edges, white handles with `accent` border |

Selected rows never use `danger`, and `highlight` is never a background.

### 3.6 Wood and material swatches

The 3D material keeps its procedural decor; this ramp is for swatches, preview
tiles and the "Material & Core" card:

| Slot | Hex | Note |
| --- | --- | --- |
| Oak face | `#c2a382` | prototype's `cabinet-panel-oak` start |
| Oak shade | `#aa8b69` | gradient end / shadowed side |
| Edge light | `#8c7050` | front edge |
| Edge dark | `#765c3f` | shaded edge |
| Back panel | `#8e7456` | thin HDF recess |
| Plinth | `#7b6144` | toe kick |

`MATERIAL_SWATCHES` becomes
`[0xc2a382, 0x9a6a4a, 0xe8e0d0, 0x505a66, 0x883333]` (oak, walnut, white,
graphite, cherry). Swatch: 32×32, radius 4, 1 px `border_strong`; selected adds
a 2 px `accent` ring. These are the only gradients allowed in chrome (inside the
swatch tile), together with the brand mark.

## 4. Typography

Target families: **Inter** for UI text, **JetBrains Mono** for technical text
(dimensions, coordinates, IDs, shortcuts, status metrics). Until the font files
are vendored, egui's proportional and monospace families stand in; the sizes
below still apply.

| Token | px | Use |
| --- | --- | --- |
| `font_micro` | 9 | uppercase section labels, chips, type hints |
| `font_small` | 10 | ribbon captions, status bar, metadata, table headers |
| `font_label` | 11 | buttons, tabs, tree rows, menu items, field labels |
| `font_body` | 12 | dialog body, primary values, inspector names |
| `font_title` | 14 | dialog title, empty-state headline |

Rules:

- Uppercase micro labels (`DIMENSIONS & GEOMETRY`, `MATERIAL & CORE`) are 9 px
  `ink_muted`. egui has no letter-spacing; keep them to two or three words.
- Measurements, IDs, coordinates, shortcut hints and viewport readouts are
  monospaced, 9–11 px. Do not set a dimension in proportional text.
- Emphasis is colour and size, not weight: egui's default fonts have one weight.
  When Inter is vendored, register a semibold face as a separate family and use
  it only for card/dialog titles.
- No text below 9 px. No emoji in product chrome. No italics except an explicit
  formula glyph.
- Cyrillic must render in every family (the UI shows Russian project names).

## 5. Space, shape, elevation

| Token | Value | Use |
| --- | --- | --- |
| `space_1` | 4 | icon gaps, hairlines inset |
| `space_2` | 8 | default gap, card padding, bar padding |
| `space_3` | 12 | section gap, panel padding |
| `space_4` | 16 | dialog padding |
| `space_6` | 24 | major block separation |

| Metric | Value |
| --- | --- |
| `radius_sm` | 4 px — controls, rows, tiles, inputs |
| `radius_md` | 6 px — cards, popups, floating HUD |
| `radius_lg` | 8 px — dialogs, viewport toolbar pill |
| `control_h` | 26 px |
| `app_bar_h` | 40 px |
| `ribbon_h` | 96 px (`ribbon_tab_h` 28 + tools 68) |
| `status_h` | 24 px |
| `feature_w` | 288 px |
| `inspector_w` | 320 px — Inspector rail |
| `docker_h` | 32 px |
| `mode_block_w` | 148 px — the mode block at the ribbon's left |
| `mode_menu_w` | 420 px — the mode dropdown |

- Hairline: 1 px `border`. Active tab: 2 px `accent` along its top edge.
- Focus: 1 px `accent`; no outer glow (egui draws no reliable focus halo).
- Elevation:
  - Level 0 — docked chrome: flat, border only, no shadow.
  - Level 1 — cards and popups: 1 px border; a soft shadow only over the
    Viewport (`0 4 12 rgba(0,0,0,.18)` in dark, `.10` in light).
  - Level 2 — floating HUD / toolbar / gizmo: 1 px border + shadow
    `0 8 24 rgba(0,0,0,.35)`.
  - Level 3 — modal: `overlay` backdrop + shadow `0 20 60 rgba(0,0,0,.45)`.
- The prototype's `backdrop-blur` cannot be reproduced: floating surfaces use
  94–96 % opaque fill. Do not fake blur with stacked translucency.
- Scrollbars: 5 px wide; thumb `border_strong` radius 2; hover `accent`; track
  transparent. No arrow buttons.
- Never use pure `#000000` for surfaces or `#ffffff` for large areas in dark
  theme.

## 6. Layout

```
┌────────────────────────────────────────────────────────────────────┐
│ App bar 40  ─ brand · File Edit View Insert Tools · project title  │
├────────────────────────────────────────────────────────────────────┤
│ Ribbon 96   ─ 28 tab strip · 68 tool row · group labels            │
├────────────────┬───────────────────────────────────┬───────────────┤
│ FeatureManager │ Viewport (fills the whole window) │ Inspector 320 │
│ 288            │  heads-up left of the Inspector   │ read-only     │
│                │  gizmo under the heads-up         │ Edit → modal  │
├────────────────┴───────────────────────────────────┴───────────────┤
│ Status 24  view · conflicts · contacts · coords · grid · mm · zoom │
└────────────────────────────────────────────────────────────────────┘
```

- The Viewport still fills the window; the dockers hang over it (ADR-0001).
  The diagram shows the visual columns, not a layout that shrinks the scene.
- The ribbon's left 148 px belong to the **mode block** in every mode (ADR-0015).
  Tabs and tools start to its right; a mode without tabs leaves the rest of the
  band empty rather than filling it with invented commands.
- Fixed rhythm: bars 8–12 px horizontal padding; cards 12 px; tree rows 26 px
  with 2 px vertical gaps; groups of controls separated by 12 px, not by boxes.
- The heads-up view card sits immediately left of the Inspector rail; the
  gizmo sits under its right edge. At 1280×800 the three columns must fit
  without horizontal scrolling.
- Below 1180 px the Inspector (when it exists) collapses first; below 960 px
  the FeatureManager may auto-hide and be restored from View. No other
  responsive rearrangement.
- The Viewport keeps its own overlays: heads-up card (top-right), align Docker
  (top-left), navigation toolbar (bottom-centre), gizmo (top-right, when it
  exists). Insets: 8 px from docker inner edges, 12 px from the window edge.

## 7. Components

### 7.1 App bar

- 40 px, `panel` fill, 1 px bottom border, 12 px horizontal padding.
- Brand block: 20×20 rounded 4 mark in `accent_deep` with a white panel glyph;
  wordmark 13 px semibold `ink` with the trailing `r` in `highlight`; an
  optional version chip (9 px uppercase `ink_muted` on `field` with a 1 px
  border) only when the app exposes a version string.
- Menus: 26 px tall, 12 px text, 8 px side padding, radius 4. Default
  `ink_muted`; hover `raised` + `ink`; open `active` + `ink`.
- Right side: project name 11 px `ink_muted`, truncating; no invented status
  badges. Document tabs are not adopted (§16).
- The OS window buttons belong to the OS; never draw traffic lights.

### 7.2 CommandManager (ribbon)

- Container `panel`, 1 px bottom border. No outer radius.
- **Tab strip** 28 px, 1 px divider. Tab: 11 px, 12 px side padding, radius top 4.
  Active: `surface` fill, 2 px `accent` top border, `ink` text. Inactive:
  `ink_muted`, hover `raised`.
- **Tool row** 68 px, 6 px vertical / 12 px horizontal padding, 6 px gaps.
  Groups separated by a 1 px, 44 px tall `border` rule.
- **Command tile**: min 56 px wide, 52 px tall, 6 px padding, radius 4; icon
  20 px `ink_dim`, label 10 px `ink_muted`. Hover: `raised` + `ink`. Toggled:
  `active` fill + `accent` icon + `ink` label. Primary command (Add Panel):
  28×28 icon well with `accent_deep` at 20 % fill and a 1 px `accent` border.
- **Group label**: 9 px uppercase `ink_muted`, centred under the group.
- **Projection cluster**: one segmented control on `field` with a 1 px border,
  radius 4, 2 px inner padding. Segment 24 px, 10 px text; active segment
  `accent_deep` fill + white text; collision segment adds a 4 px `warning` dot
  and `warning` text.
- Until an icon set is vendored, text commands keep the tile metrics: 26 px
  height, 8 px padding, 11 px label. Do not fake icons with emoji.

### 7.3 FeatureManager

- `Surface::Panel` = `panel` fill, radius 4, **1 px border** (new), clipped.
- **Header** 32 px (`docker_h`) `raised` strip; title 9 px uppercase `ink_muted`.
  The filter field sits below it, full width. Header action icons are deferred
  until an icon set exists.
- **Filter field**: 26 px, `field` fill, 1 px border, radius 4, 12 px, spans the
  panel width; placeholder `Filter panels…`; focus border `accent`.
- **Room row**: 26 px, a small outline glyph, "Room Space" 11 px `ink`, room
  dimensions 10 px `ink_muted` right-aligned. Not clickable.
- **Tree rows**: 26 px, radius 4, 6 px horizontal padding, 2 px vertical gap.
  Name 11 px: `ink_dim` normally, `ink` when selected, `ink_muted` when hidden.
  Selected: `accent_soft` fill, 1 px `accent` at 35 %, `ink` name. Hover:
  `raised`.
- **Tree guides**: 1 px `border` vertical line per indent level, starting at the
  parent's icon centre. Disclosure carets 10 px `ink_muted`.
- **Type glyphs**: 12 px rounded rectangles — panels `warning`, groups/cabinets
  `accent`, hardware `ink_muted`. They are icons, not text.
- **Eye column** 16 px at the right: `ink_muted`, `ink` on hover; hidden state
  draws a slash. Clicking the eye never changes selection.
- **Footer** 26 px (`control_h`), 1 px top border, 10 px `ink_muted`; values in
  `ink`; "0 conflicts" in `success` (otherwise `danger`); hidden count in
  `warning`. Items are left-aligned and separated by `·`.

### 7.4 Viewport, heads-up card and floating UI

The prototype's top-left scene-info card (coordinates, grid, shading) is not
adopted: that information belongs in the status bar and the heads-up card.
Items marked *(later)* are part of the target language but need their own
implementation step.

- Canvas: `space` fill. The room grid keeps its current 500 mm step in this
  pass; its lines take 45 % `border` in dark and 80 % `#c3ccdb` in light, with
  the origin axes in the scene palette (`X` danger, `Y` success, `Z` accent).
  A 100 mm/20 mm two-level grid is a separate feature, not part of the restyle.
  The prototype's radial cyan glow is not reproduced.
- Room surfaces: theme-aware `SceneTokens.room`, slightly lighter than `space`;
  visible walls/floor stay (ADR-0002).
- **Heads-up view card** (top-right of the viewport, left of the Inspector):
  42 px tall, `surface` fill, 1 px border,
  radius 6, shadow level 2, 8 px padding. It is the view-orientation switcher,
  so it uses the projection-cluster language: segments 24 px tall, 10 px
  labels, 1 px separators; active `accent_deep` + white text, inactive
  `ink_muted` → `ink` on hover. Never cover the selected panel.
- **Align Docker** (top-left): the same card language, 148 px wide.
- **Viewport toolbar** (bottom-centre): 32 px pill, radius 8, `surface` at 96 %,
  1 px border, shadow level 2, 4 px inner padding. Buttons 24×24, radius 4,
  `ink_muted` → `ink` on hover; armed tool `active` fill + `highlight`.
  Unique tools separated by 1 px, 20 px vertical rules.
- **Gizmo**: 72 px circle under the heads-up card, `surface` fill, 1 px border;
  world axes projected through the camera in 2 px `X` `danger`, `Y` `success`,
  `Z` `accent`, labels 8 px mono, plus a small home mark. Visual orientation
  only; reset stays in View → Fit Room.
- **Selection badge** on the selected panel: `accent_deep` fill, white 10 px
  mono, 4×6 px padding, radius 3.
- **Dimension annotations** (selected/hovered panel): the panel's large face
  is outlined in dashed `dimension`; above a legibility threshold the `L`/`W`
  edges get offset dimension lines with extension ticks and 9 px mono `field`
  chips. At overview scale, where those lines would outgrow the panel, the
  annotation falls back to a compact dashed bounding box with `W`/`L` chips.
  Chips use a 1 px `border`.

### 7.5 Status bar

- 24 px, `chrome` fill, 1 px top border, 12 px padding, 10 px text.
- Left: view label with a 4 px `accent` dot; 1 px separators 12 px tall spaced
  12 px. Active panel name `ink`; conflicts `success` when zero and `danger`
  otherwise; contacts `ink_muted`; last action `warning`.
- The left stream ends with the active panel's coordinates. The right side is
  right-aligned and mono: `Grid 500 mm`, `Units mm`, and a real `Zoom N%`
  measured against the fit distance for the current view and free viewport.
  Add snap/FPS only when they are real state, never as decoration.
- Every item is a single line; truncate the active name before wrapping.

### 7.6 PropertyManager (modal)

The modal keeps its ADR-0006 behaviour; it adopts the prototype Inspector's
card language.

- Card 520 px wide (max 70 % of the window), `surface` fill, 1 px border,
  radius 8, 16 px padding, shadow level 3, `overlay` backdrop.
- **Header**: title 14 px `ink`; a 10 px `ink_muted` subtitle
  ("Chipboard · 18.0 mm · 600 × 400 mm"). The entity ID/parent card and the
  close button are deferred with the Inspector rail.
- **Section label**: 9 px uppercase `ink_muted`, 16 px above the first field,
  8 px below.
- **Dimension rows**: one card with three rows (Length, Width, Thickness):
  a 96 px label 11 px `ink_muted`, a bordered `field` input in 12 px mono, and
  a lock toggle. The three-up W/D/T tiles are deferred because each dimension
  carries its own lock; the card keeps the same hierarchy. Focus `accent`;
  error `danger`.
- **Axis chips**: `field` fill, 1 px border, radius 4, 24 px tall; axis letter
  10 px mono (`X` `danger`, `Y` `success`, `Z` `accent`), value 11 px mono `ink`.
- **Material card**: 32 px swatch with the wood ramp, radius 4, 1 px
  `border_strong`; name 11 px `ink`; detail 10 px `ink_muted`; "Change" is a
  secondary button.
- **Edge banding**: rows 22 px; label 10 px `ink_muted`; value 10 px mono on a
  `field` chip with a 1 px border.
- **Footer**: 1 px top border, 12 px gap; primary button 32 px `accent_deep`
  white 11 px; delete is a 28×28 ghost icon button in `danger`.

### 7.7 Menus, popups, tooltips

- Dropdown: 240 px wide, `surface` fill, 1 px border, radius 6, 4 px padding,
  shadow level 3. Rows 24 px, radius 4, 11–12 px; hover `raised`; shortcut
  10 px mono `ink_muted`; checked mark `accent`; separators 1 px `border`.
- Context menus use the same card; destructive rows use `danger` text and a
  `danger` at 12 % hover fill.
- Tooltips: `surface`, 1 px border, radius 4, 10 px text, 6×8 px padding, no
  arrow.

### 7.8 Buttons, toggles, inputs

| Kind | Default | Hover | Pressed | Disabled |
| --- | --- | --- | --- | --- |
| Primary | `accent_deep` + white | `#0a72ad` | `#075985` | `surface` + `ink_muted` |
| Secondary | `raised` + `ink`, 1 px border | `active` | `active` | `surface` + `ink_muted` |
| Ghost | transparent + `ink_muted` | `raised` + `ink` | `active` | 40 % opacity |
| Danger ghost | transparent + `danger` | `danger` 12 % fill | `danger` 18 % fill | 40 % opacity |
| Toggle on | `active` + `highlight` + 1 px `accent`/30 | `active` | `active` | — |

- Height 26 px; radius 4; 8 px horizontal padding; 11 px label. Icon buttons
  24×24 with a 16 px icon.
- Inputs: 26 px, `field` fill, 1 px `border`, radius 4, 8 px padding, 12 px
  text; placeholder `ink_muted` at 60 %; focus border `accent`; numeric values
  mono, semibold when they are the primary content of a field.
- A button never contains an emoji or a full sentence. A destructive action is
  never the visually dominant button in a footer.

### 7.9 Scrollbars, separators, swatches

- Scrollbar 5 px, thumb `border_strong`, hover `accent`, radius 2.
- Separators 1 px `border`; never a 2 px groove.
- Swatches: 32×32, radius 4, 1 px `border_strong`; selected 2 px `accent` ring.
  Colour swatches are the only place a raw material colour may appear.

### 7.10 Modes: switcher, parts list, cutting plan

- **Mode block** — `mode_block_w` × `ribbon_h`, flush with the ribbon's left and
  bottom edges, `panel` fill, 1 px `border` on its right and bottom only. The
  mode's name is 13 px semibold `ink` just above the band's centre line, and the
  caption "Mode" with a painter-drawn chevron sits below it in 10 px
  `ink_muted`. Disabled (a modal open, a drag live) dims the name. Clicking
  anywhere on the block opens the dropdown.
- **Mode dropdown** — `mode_menu_w` wide, `Popup` surface, anchored to the
  block's bottom-left, drawn in the foreground. A 9 px uppercase `MODE` caption,
  then one row per mode on a `control_h * 3` height: the name in 13 px `ink`, a
  right-aligned badge (`Current` on `active` with `accent` text, `Available` and
  `Planned` on `field` with `ink_muted`), the one-line description in 10 px
  `ink_muted`, and the mode's tabs in 9 px `ink_muted`. The current row carries
  the `active` fill; other enabled rows hover to `raised`. A 1 px separator and
  a 10 px `ink_muted` line close the card: one project, history and selection
  for every mode.
- **Parts list** — the whole centre area on a `Panel` surface. A header row with
  the "Parts" title, a 220 px filter field and "N of M parts" while a filter is
  on; a column caption row; then groups. A group header is 26 px with a
  disclosure chevron, the stock label and "N pcs · X m²" on the right. A row is
  26 px: name left, length/width/thickness/count/area right-aligned in 10 px,
  `accent_soft` fill when its panels are selected. Numbers are two decimals for
  m², whole millimetres when whole.
- **Cutting plan** — a 26 px strip with four monospace fields (`Sheet length`,
  `width`, `Kerf`, `Trim`) and the summary "N sheets · X% used · Y m² waste" on
  the right. Each sheet is a card: a caption "Sheet N · X% used", then the sheet
  drawn to scale — `field` fill for the waste, the panel's own document colour
  for each part, a 1 px `border_strong` outline, an `accent` outline on hover,
  and the part's name when its rectangle is at least 60 × 14 px. Parts that fit
  nowhere sit in a warning-toned card above the sheets.

### 7.11 Inspector rail

- 320 px (`inspector_w`) on the right, between the ribbon and the status bar;
  `Surface::Panel`; hidden below 1180 px and in fullscreen; toggled by
  View → Inspector.
- `INSPECTOR` header strip 32 px; empty state "Select a panel in the tree or the
  viewport."
- Identity card (`rail_card`): material swatch 24 px, panel name 12 px `ink`,
  material/thickness (or "N panels selected") 10 px `ink_muted`.
- Dimensions card: Length, Width, Thickness and Position rows; labels 10 px
  `ink_muted`, values right-aligned 11 px mono `ink`.
- Material card: Material, Decor and Colour rows in the same readout.
- Footer: full-width primary "Edit Panel…" (`inspector-edit`) opens the modal
  PropertyManager. The rail is read-only; the modal owns the working copy and
  the pointer (ADR-0006).
- The heads-up card shifts left and the camera insets include the rail; the
  scene stays full-window (ADR-0001).

## 8. Interaction states

| State | Visual |
| --- | --- |
| Hover | `raised`; text `ink`; 120 ms |
| Pressed | `active`; 80 ms |
| Selected | `accent_soft` + `accent` 35 % border; text `ink` |
| Focus (keyboard) | 1 px `accent` border; always visible |
| Disabled | `surface`; `ink_muted`; no border; no hover |
| Error | 1 px `danger` border + 9 px `danger` hint |
| Success | `success` text/icon; no fill |
| Warning | `warning` text/icon; no fill |
| Conflict in scene | `danger` edges + 35 % volume |
| Dragging a panel | keep the selection style; the handle grows 2 px, no new colour |

Colour is never the only signal: errors add a hint, conflicts add an icon or a
label, selected rows add a border.

## 9. Scene palette (3D)

`SceneTokens` replaces the compile-time `theme::scene` constants and is chosen
by `Theme`. Values are `[f32; 4]` RGBA in 0..1 in code; hex is for this table.

| Element | Dark | Light |
| --- | --- | --- |
| Room surfaces | `#171d29` | `#ffffff` |
| Room grid | `#2a344a` @ 45 % | `#c3ccdb` @ 80 % |
| Panel edge | `#0b0f14` | `#3a2c1c` |
| Selection faces | `#0ea5e9` @ 30 % | `#0284c7` @ 22 % |
| Selection edges | `#38bdf8` | `#0284c7` |
| Hover edge | `#7dd3fc` | `#0ea5e9` |
| Group frame | `#0284c7` | `#0369a1` |
| Conflict edges | `#f43f5e` | `#e11d48` |
| Conflict volume | `#f43f5e` @ 35 % | `#e11d48` @ 30 % |
| Contact fill / rim | `#10b981` @ 35 % / `#047857` | `#10b981` @ 35 % / `#047857` |
| Axis X / Y / Z | `#ef4444` / `#22c55e` / `#38bdf8` | `#dc2626` / `#16a34a` / `#0284c7` |
| Dimension line / text | `#22d3ee` / `#67e8f9` | `#0369a1` / `#075985` |
| Shadow | black @ 55 % | black @ 18 % |
| Handle fill / edge | `#ffffff` / `#38bdf8` | `#ffffff` / `#0284c7` |

- The selection stays blue in both themes; conflict stays rose-red; contact stays
  emerald. Do not repurpose these hues elsewhere.
- The wood decor itself does not change between themes.
- `SceneTokens` is plain data and stays in `pro100r-core` (no UI toolkit).

## 10. Icons and assets

- Style: 1.5 px stroke, round caps and joins, 16 and 20 px grids. Lucide-like,
  never filled except status dots and the 12 px type glyphs.
- Colour: `ink_dim` default; `accent` for the active command; `warning`,
  `danger`, `success` only for state. Icons inherit text colour in buttons.
- No emoji, no raster icons in chrome, no hand-drawn one-off SVGs. If an icon
  set is vendored, record its licence and attribution (Lucide is ISC).
- The wood swatch is rendered from the decor system, not from a bitmap.

## 11. Motion

- Hover 120 ms, press 80 ms, panel/tab change 160 ms; `style.animation_time`
  is 0.12 s.
- Animate colour and opacity only. No sliding panels, no bounce.
- The camera's existing easing is out of scope; it keeps its own timings.
- No looping animation in chrome; a "busy" indicator is allowed only while work
  is genuinely running.

## 12. Accessibility and ergonomics

- Text contrast: see §3.4. Both themes are tested, not just the default.
- Minimum target 24×24 px; tree rows are 26 px and the eye column gets a 16 px
  hit area.
- Focus is always visible, and keyboard focus never depends on hover.
- Do not encode state in hue alone; pair it with a glyph, label or border.
- Tab order follows visual order: app bar → ribbon → FeatureManager →
  Viewport → Inspector → status.
- Verify 100 % and 200 % display scaling; 10 px text must remain legible.
- Verify Cyrillic in the chosen UI and mono families.

## 13. Theme switching and persistence

- **Choice:** two radio rows in the View menu — `Dark Theme` and `Light Theme`.
  The menu model is flat (no submenus), so the theme is not nested under a
  "Theme" item; the checked row follows the saved preference. A settings row
  may mirror it later.
- **Default:** Dark.
- **Persistence:** `<data dir>/settings.json`, e.g.
  `~/Library/Application Support/pro100r/settings.json`
  (`PRO100R_DATA_DIR` overrides the data dir for tests):

  ```json
  { "theme": "dark" }
  ```

  Written on change, read before the first frame. Unknown or missing values fall
  back to `Dark`.
- The theme is not part of the project file and is not undoable.
- Switching themes must not move layout, selection, camera or the open dialog.
  It changes colours only; the scene palette is swapped in the same frame.
- Tests: a unit test round-trips the settings file; a headless render test opens
  the editor in both themes and asserts that the token values installed match
  `Tokens::DARK`/`Tokens::LIGHT`.
- "Follow the system appearance" is **not** adopted now; it can be added as a
  third choice without changing the palette contract.

## 14. Code map

| Concern | Where |
| --- | --- |
| Palettes, `Theme`, `SceneTokens`, metrics | `crates/pro100r-core/src/theme.rs` |
| egui `Visuals`/`Style` from tokens | `crates/pro100r-ui/src/ui_kit/style.rs` |
| Surface fills, borders, radii, padding | `crates/pro100r-ui/src/ui_kit/mod.rs` (add `Surface::Card`) |
| Buttons, fields, menus, swatches | `crates/pro100r-ui/src/ui_kit/widgets.rs` |
| Window layout metrics | `crates/pro100r-ui/src/app/shell.rs` (`Chrome::layout`) |
| Theme commands, checked state | `crates/pro100r-ui/src/app/commands.rs`, `menu_bar.rs` |
| Settings persistence | new small module beside `crates/pro100r-core/src/io/storage.rs` |
| FeatureManager styling | `crates/pro100r-ui/src/app/feature_manager.rs` |
| Heads-up / align card | `crates/pro100r-ui/src/app/heads_up.rs`, `shell.rs` |
| PropertyManager cards | `crates/pro100r-ui/src/app/property_manager.rs` |
| Status bar | `crates/pro100r-ui/src/app/status_bar.rs` |
| Scene palette plumbing | `crates/pro100r-core/src/scene/render.rs`, `pro100r-gpu/src/renderer.rs` |
| No-literal-colour guard | `xtask/src/source.rs` (extend to the scene palette) |
| Reference screenshots | `docs/screenshots/` (dark + light, editor and modal) |

The guard test today rejects `rgb(0x…` outside `theme.rs`. Extend it to reject
scene literals outside the palette and to assert that `DARK` and `LIGHT` define
every field (no zero-initialised colours).

## 15. Adoption stages

Each stage is shippable and verifiable on its own.

1. **S1 — Foundation.** `Tokens::LIGHT`, `Theme`, `SceneTokens` skeleton,
   settings file, the two View-menu radio rows, guard tests. Done when the app
   toggles between two palettes and the preference survives a restart.
2. **S2 — Chrome.** App bar, ribbon, status bar, menus, dialogs, buttons and
   inputs move to the new scale and palette. Done when the shell matches §7.1,
   §7.2, §7.5, §7.7, §7.8 in both themes.
3. **S3 — Dockers.** FeatureManager header/tree/footer, heads-up card, align
   card, context menus. Done when the tree reads at 26 px rows and the selected
   row uses the `accent_soft` recipe.
4. **S4 — Viewport.** Dark grid canvas, theme-aware room and scene palette,
   selection/handles/dimension colours. Done when both themes render the same
   scene with legible wood, grid and selection.
5. **S5 — Inspector rail.** Persistent read-only rail on the right with a
   full-width Edit Panel action that opens the modal; View → Inspector toggles
   it. Document tabs, command palette and viewport toolbar stay deferred.

For every stage: `cargo fmt --check`, `cargo clippy --all-targets
--all-features -- -D warnings`, `cargo xtask`, `cargo test`; plus screenshots of
the editor and the PropertyManager in both themes under `docs/screenshots/`.

Current captures: [editor, dark](docs/screenshots/editor-dark.webp) ·
[editor, light](docs/screenshots/editor-light.webp) ·
[PropertyManager, dark](docs/screenshots/property-manager-dark.webp) ·
[PropertyManager, light](docs/screenshots/property-manager-light.webp).

## 16. Decisions and open points

Resolved entries record what shipped; the remaining points are for the product
owner.

1. **Inspector rail.** Implemented as a persistent read-only 320 px rail;
   "Edit Panel…" opens the modal. Inline editing and retiring the modal remain
   a separate decision.
2. **Fonts.** Vendor Inter + JetBrains Mono (exact prototype look, ~0.5 MB, OFL)
   or ship with egui's built-in families first (recommended: vendor in S2, keep
   the scale unchanged). Cyrillic coverage must be verified either way.
3. **Light viewport.** Resolved: the light theme keeps a paper-light scene; the
   dark theme uses the dark scene.
4. **Prototype extras.** Document tabs, command palette, "Ready" chip, AI
   Copilot card, Donate/cloud buttons: not adopted. The AI card is a product
   feature, not a style, and the rest is chrome we do not need yet.
5. **Primary button hue.** Resolved: `accent_deep #0369a1` (5.9:1) instead of
   the prototype's `#0284c7` (4.1:1, fails AA for 11 px text).
6. **Status metrics.** Resolved: the right side reports the real grid step,
   units and zoom-to-fit percentage; snap and FPS stay out until they exist.
7. **Dimension annotations.** Resolved with a level of detail: face-aligned
   `L`/`W` dimension lines when the projected face is large enough to read,
   the compact bounding box below that. No fake 3D CAD ticks at overview
   scale.

---

## Appendix A — prototype reference values

From the prototype's Tailwind config and custom CSS:

```
cad.darkest  #0c0f14   cad.base     #12161f   cad.panel    #181e2b
cad.surface  #1e2638   cad.active   #273147   cad.border   #2a344a
cad.borderLight #37435f   textMuted #8290ab   textPrimary #e2e8f0
brand.400 #38bdf8   brand.500 #0ea5e9   brand.600 #0284c7
```

Other colours used by the prototype: emerald-400 `#34d399`, amber-400
`#fbbf24`, rose-400 `#fb7185`, purple-400 `#c084fc`, cyan-400 `#22d3ee`,
slate-300 `#cbd5e1`, slate-400 `#94a3b8`.

Prototype geometry (CSS px): app bar 40, ribbon tabs ~28 + tools 64, left rail
288, right rail 320, status 24, card radius 6–8, control radius 4, scrollbar
5 px, and a 100/20 px two-level grid (our room grid stays at 500 mm for now).

## Appendix B — deliberately not adopted

- macOS traffic lights, Donate, cloud/community buttons: OS or product chrome,
  not ours.
- Document tabs and the "Search commands…" palette: useful, but they need a
  document model and a command index; out of scope for a style pass.
- AI Copilot card and its gradient: a feature, not a skin; the purple gradient
  would also introduce a second accent family.
- Emoji in prompt chips (`⚡`, `🔩`) and the serif italic `fx` glyph: replaced by
  icons/mono labels.
- Backdrop blur, letter-spacing and font weights: not available in egui; see
  §4, §5 and §7.4 for the substitutes.
- Pure-black shadows and neon glows: we keep shadows soft and local.
