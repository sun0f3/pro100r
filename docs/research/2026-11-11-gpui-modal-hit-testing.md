# GPUI modal hit-testing: why a full-window overlay needs `occlude()`

- **Question.** GPUI (pinned here as `gpui = { package = "gpui-pre", version = "0.3.11" }`) is asked to do something it has no primitive for: a modal dialog whose full-window backdrop must swallow pointer input aimed at the 3D viewport underneath. Why does a full-window, absolutely positioned overlay not stop the viewport from receiving `on_mouse_down`/`on_mouse_up`, and what is the minimal reliable way to build a modal in this snapshot?
- **Pinned source of truth.** `/Users/sun/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.11` (every claim about GPUI below cites this checkout). Platform crate: `gpui-pre-platform-0.3.11`.
- **Our code cited at** `git show HEAD:…` for commit `18bf47b`, because the working tree already carries an in-flight fix (`src/app/modal.rs`, not in a commit at the time of writing); the “before” state of `src/app/settings.rs` and `src/app/files.rs` is the one at HEAD.
- **Date:** 2026-11-11.
- **Method:** source reading plus one throwaway measurement harness (a self-contained element tree rendered through the repo's `TestAppContext` harness) that was deleted after the numbers in §5 were recorded. No production code was modified by this research.
- **Status:** GPUI-side facts are verified in the pinned source. The app-side line numbers are pointed at, not re-verified after the fix lands.

---

## 0. Short answer

1. **GPUI has no modal/dialog/sheet/overlay element.** `src/elements/` contains `anchored`, `animation`, `canvas`, `container_query`, `deferred`, `div`, `image_cache`, `img`, `list`, `surface`, `svg`, `text`, `uniform_list` — no `Modal`, `Dialog`, `Sheet`, `Overlay`, or `Backdrop`. The only modal-ish public API is `Window::prompt(level, message, detail, answers, cx)`, which presents a **platform-native** alert with buttons and returns a `oneshot::Receiver<usize>` of the clicked index (`window.rs:6931-6970`); it carries a message and up to N buttons, not arbitrary content, and it is the OS dialog, not GPUI UI.
2. **What exists instead** is a set of pointer/focus/lifecycle primitives: `occlude()` / `block_mouse_except_scroll()` (`div.rs:1294-1316`), `deferred()` (`elements/deferred.rs:7-12`), `anchored()` (`elements/anchored.rs:27`), focus handles and tab order (`track_focus`, `window.focus`, `focus_next`, `focus_prev`: `div.rs:812-816`, `window.rs:2618-2665`), key contexts (`window.rs:5550-5552`), raw window listeners (`window.rs:5681-5699`), outside-click detection (`on_mouse_down_out`, `div.rs:263-275`), a11y roles on demand (`div.rs:1357`), and the `ManagedView`/`DismissEvent` trait pair whose own docs say “a view (like a Modal, Popover, Menu, etc.) where the lifecycle of the view is handled by another view” (`window.rs:724-731`) — a contract, with no implementor in this crate.
3. **Therefore the application owns everything a modal means:** the backdrop and its dimming, the pointer block, the initial focus, the focus trap, Escape, focus restore, scroll lock, and dialog semantics for accessibility. GPUI gives one primitive for the pointer half — `occlude()` — and nothing for the rest.
4. **The bug is exactly a missing `occlude()`.** Hit testing is a single flat scan of every hitbox in the window, in paint order, reversed; it is cut only by a hitbox whose behavior is `BlockMouse`. A full-window overlay that is merely painted on top contributes no such cut — and if it has no handlers, no id, no cursor, no hover style and no tooltip, it contributes **no hitbox at all** (`div.rs:2460-2486`). The viewport's own hitbox stays hovered, its handlers run, and because bubble dispatch runs latest-registered-first the viewport's handler runs *after* the dialog's and overwrites its effect.

---

## 1. Hit testing: one flat list, in paint order, truncated by `BlockMouse`

### 1.1 Where hitboxes come from

A hitbox is inserted during **prepaint**, appended to a per-frame `Vec<Hitbox>`; the hitbox id is allocated in insertion order (`window.rs:5522-5536`). An element inserts one only if it is interactive in some way — non-`Normal` behavior, a window-control area, a mouse cursor, a group, a scroll offset, a tracked focus handle, hover styles, any mouse/pinch/back-gesture/drag/drop/scroll listener, a tooltip, or inspector picking (`div.rs:2460-2486`). Consequences that matter here:

- A `div()` with only `.absolute().size_full().bg(rgba(...))` and children is **not** hit-testable: it is absent from the hitbox list entirely. This is the settings backdrop at HEAD (`src/app/settings.rs:245-256` at `18bf47b`): backdrop div, no `id`, no `occlude`, no handlers.
- An element with any mouse handler gets a hitbox sized to its layout bounds, inserted **before its children's** hitboxes, because the element's own hitbox is inserted and only then the children are prepainted (`div.rs:2441-2445`, children prepainted at `:2449-2451`).

### 1.2 The scan

`Frame::hit_test` (`window.rs:1166-1188`) walks `self.hitboxes` **in reverse insertion order** and pushes every hitbox whose bounds, intersected with its content mask, contain the point:

- Reverse order means *last painted wins the scan order*, i.e. the visually topmost element is examined first — but see §3: being first does not by itself suppress anything.
- `HitboxBehavior::BlockMouse` **breaks** the loop: nothing inserted earlier in the frame is even considered (`:1179-1181`). “Earlier in the frame” = painted before, which for the shell means everything underneath the overlay.
- `HitboxBehavior::BlockMouseExceptScroll` does **not** break; it records `hover_hitbox_count = ids.len()` at that point (`:1173-1178`), which truncates only the hover list, not the id list.

The result is a two-field struct: `ids` (everything hit, top-down) and `hover_hitbox_count` (how many of those count as hovered; `window.rs:744-748`). If no `BlockMouseExceptScroll` was met, `hover_hitbox_count = ids.len()` (`:1184-1186`).

### 1.3 Two different questions, two different answers

- `Hitbox::is_hovered` / `HitboxId::is_hovered` (`window.rs:846-865`, `785-816`): true only if the id appears within `ids[..hover_hitbox_count]`. Also false when the last input was keyboard (`:790-792`), and unconditionally true for the hitbox that captured the pointer (`:786-789`).
- `Hitbox::should_handle_scroll` (`window.rs:822-824`, `878-886`): true if the id appears anywhere in `ids` — deliberately ignoring the `hover_hitbox_count` truncation.

That split is documented at the type level: `HitboxBehavior::BlockMouse` “All hitboxes behind this hitbox will be ignored and so will have `hitbox.is_hovered() == false` and `hitbox.should_handle_scroll() == false`” (`window.rs:896-899`), while `BlockMouseExceptScroll` leaves `should_handle_scroll() == true` and describes itself as “registering a bubble-phase handler for every mouse event type **except** `ScrollEvent`” (`window.rs:919-945`). The rationale is spelled out at `window.rs:852-862`: `is_hovered` is about interactions under the mouse, scrolling is about the nearest scrollable container.

### 1.4 When the hit test is computed

Twice, and both matter:

- At the end of drawing, `self.mouse_hit_test = self.next_frame.hit_test(self.mouse_position)` (`window.rs:3967`) — the window keeps the hit test of the frame it just painted.
- Per mouse event, `dispatch_mouse_event` recomputes from the **rendered** frame and refreshes cursor styles when the result changed (`window.rs:6190-6194`).

So hit testing always reflects the last painted frame, never the state you are about to paint.

---

## 2. Event dispatch: every hovered hitbox is invited

### 2.1 Registration is flat

Each interactive element registers its listeners on the window during **paint**, each closure capturing its own hitbox (`div.rs:2812-2898`, called at `:2643-2649`). The window keeps them in one `Vec` (`Frame::mouse_listeners`, `window.rs:1043`), appended in paint order — parent before children, shell before modal, viewport before overlay (`div.rs:2643` precedes the children paint at `:2669`).

`Window::on_mouse_event` is the public, low-level form of the same thing and is explicitly a paint-phase API (`window.rs:5675-5699`).

### 2.2 Two phases, one list

`dispatch_mouse_event` (`window.rs:6189-6245`):

- capture phase iterates the list **forward** (`:6207-6213`), bubble phase iterates it **in reverse** (`:6215-6224`);
- after each listener it checks `cx.propagate_event`, so `cx.stop_propagation()` ends the event for everyone (`:6210-6212`, `:6220-6222`);
- pointer capture is released on mouse-up (`:6242-6244`).

Reverse bubbling means: **handlers registered later run first.** Later registration == painted later == closer to the top of the z-order. So the dialog's handler runs first and the viewport's handler runs last — the viewport gets the final word on shared state. That is the direction of the observed bug: the field click works, then the scene click overwrites the selection.

### 2.3 The handlers themselves re-check their hitbox

The per-element guard is inside the closure, not in the dispatcher:

- `on_mouse_down`, `on_mouse_up`, `on_mouse_move`, `on_click`, hover listeners: fire only when `hitbox.is_hovered(window)` (`div.rs:126-140`, `:210-225`, `:303-310`, `:2828-2841`, `:2916-2928`, `:3015-3030`);
- `on_scroll`: fires when `hitbox.should_handle_scroll(window)` (`div.rs:390-396`);
- `on_mouse_down_out` / `on_mouse_up_out`: the inverted test — `!hitbox.contains(mouse_position)` / `!hitbox.is_hovered(...)` (`div.rs:263-275`, `:283-295`), which is why they still work as “click outside to close”.

There is **no ancestor relation involved**. Mouse dispatch never walks `dispatch_tree`; it walks the flat listener list and asks each listener's own hitbox. `dispatch_tree` is the *keyboard* mechanism: `dispatch_key_event` resolves the focused node and walks its dispatch path (`window.rs:6268-6274`, and `context_stack` at `:6996-7004`).

### 2.4 Why two sibling subtrees both receive the event

The viewport div and the modal card are siblings (or at least unrelated) in the element tree, but hit testing and mouse dispatch are not tree operations:

1. the hit test collects every hitbox under the pointer, in paint order, and only `BlockMouse` truncates that collection;
2. dispatch invokes every registered listener whose hitbox passes its own guard.

With no `BlockMouse` at the pointer, `ids` contains the modal card's controls *and* the viewport's hitbox, `hover_hitbox_count == ids.len()`, so both are “hovered” and both handlers run. There is no “first hitbox wins” rule for mouse input. The topmost-first order exists only to decide who is truncated by a blocker and who claims the `hover_hitbox_count` cut.

---

## 3. Why the bug occurred: paint order is not input order

`src/app/root.rs` composes the shell as viewport → Dockers → modal (`root.rs:1091-1127`), and the settings modal is a later sibling of the viewport (`root.rs:1121`). Painting on top therefore gives the modal the *first* position in the reverse hit-test scan and the *first* position in bubble dispatch — and nothing else.

Missing were the two things that turn position into ownership:

1. **No `BlockMouse` hitbox.** At HEAD, `settings::modal` builds a bare `div().absolute().size_full()…` with no `occlude()` (`src/app/settings.rs:245-256` at `18bf47b`), unlike `files::modal_overlay`, which has `.occlude()` (`src/app/files.rs:250-258` at `18bf47b`). The bare backdrop also has no handlers, so it inserts no hitbox at all.
2. **No handler-side guard.** The viewport handlers never ask whether a modal is open; they only ask their own hitbox (`src/app/viewport.rs:109-149`, `:226-291`).

The resulting sequence for a click on a settings field, with the panel scene behind the modal:

1. mouse-down: the field's `on_click` machinery records `pending_mouse_down` (`div.rs:3015-3030`); the viewport's `on_mouse_down` also runs and parks `Gesture::Press` (`viewport.rs:139-149`);
2. mouse-up: the field's click handler focuses the field; the viewport's `on_mouse_up` re-picks under the cursor and either selects another panel or, on empty scene, calls `clear_selection()` (`viewport.rs:236-291`);
3. the user sees a focused field *and* a changed/cleared selection — the modal handler ran first and the scene overwrote it.

Interactive dialogs make this worse than a “cosmetic” leak: any drag started on the viewport (`Gesture::Orbit`, `Gesture::Pan`, `Gesture::Press → Drag`) can also be driven by pointer moves over the modal, because `on_mouse_move` is gated by the same hover rule (`viewport.rs:162-224`).

---

## 4. Measured behaviour (pinned gpui-pre 0.3.11)

A throwaway test rendered, inside the repo's `TestAppContext` harness, a full-window `div` with `on_mouse_down` + `on_scroll` (“viewport”) and a later-painted full-window overlay containing a card with its own `on_mouse_down` + `on_scroll`. Three overlay variants, one click and one wheel over the card, plus one click on the overlay away from the card. The file was deleted after the run; the numbers are the whole result:

| overlay | card click | viewport click | card scroll | viewport scroll | click on overlay, away from card |
|---|---|---|---|---|---|
| plain `div` (no occlusion) | 1 | **1** | 1 | **1** | **1** |
| `.occlude()` | 1 | 0 | 1 | 0 | 0 |
| `.block_mouse_except_scroll()` | 1 | 0 | 1 | **1** | 0 |

Readings:

- Without occlusion **both sibling subtrees receive the click and the wheel** — the defect, reproduced outside our app code.
- `occlude()` blocks the sibling behind *and* the card keeps working: the child is not blocked by its own parent's `BlockMouse`.
- `block_mouse_except_scroll()` blocks clicks but lets the wheel through — the documented difference between the two flags, observable end-to-end.

---

## 5. Does `occlude()` block its own children? No

**No, and the reason is insertion order, not a special case.**

1. The element's own hitbox is inserted during its prepaint, before its children are prepainted (`div.rs:2441-2445`, children at `:2449-2451`). Children's hitboxes are therefore *later* in the frame's vec.
2. `Frame::hit_test` scans in reverse (`window.rs:1169`). At a point inside the card, the children's hitboxes are pushed into `ids` first, and the backdrop's `BlockMouse` hitbox is reached only afterwards, where it `break`s (`:1179-1181`). The break can only discard hitboxes inserted **before** the occluder — the shell, the viewport, the Dockers.
3. The same ordering holds for listeners: the parent's listeners are registered at `div.rs:2643`, children's at `:2669` — inside the card, the card's handlers are earlier in the list and run *later* in bubble order, which is correct nesting.

Measured in §4: with `.occlude()` on the overlay, `card click = 1`, `card scroll = 1`, while the sibling viewport got 0.

Corroboration inside this repository: the Dockers occlude (`src/app/docker.rs:80`, `:60`) and their children are still clickable — `a_click_on_the_toolbar_reaches_the_dev_tab` (`tests/app_ui.rs:157` at HEAD) asserts exactly that, and `a_click_on_a_docker_does_not_reach_the_panel_behind_it` (`tests/app_ui.rs:560`) asserts the blocked half at the same time.

**One caveat worth knowing before composing layers.** “Inserted after the occluder” is what keeps a hitbox alive, so anything painted later is never blocked by it. `deferred` and `anchored` children are painted at the end of the frame with a priority (`elements/deferred.rs:7-12`, `:16-28`); a deferred popover opened *after* a modal is therefore not blocked by the modal's backdrop. A modal built from deferred layers must occlude at the layer that is painted last, and two independently deferred layers need consistent priorities — otherwise the backdrop and the card can land in the wrong order relative to each other.

---

## 6. What `occlude()` does — and what it does not do

`occlude()` sets `HitboxBehavior::BlockMouse` (`div.rs:1297-1300` → `:767-769`); `block_mouse_except_scroll()` sets `BlockMouseExceptScroll` (`:1313-1316` → `:781-783`). Both allocate a hitbox even if the element has no other interactivity (`div.rs:2461`).

**Does, for everything painted behind it:**

| Effect | Mechanism |
|---|---|
| No mouse-down/up/move/click/hover handlers at all | their guards call `is_hovered`, which is false behind `BlockMouse` (`window.rs:808-816`, `div.rs:126-140` etc.) |
| No scroll | `should_handle_scroll` is false behind `BlockMouse` (`window.rs:822-824`, guard at `div.rs:390-396`) |
| No hover styling / hover listeners | `hitbox.is_hovered` gates them (`div.rs:2571`, `:2916-2928`) |
| No tooltips | tooltip activation is keyed on hover (`div.rs:2749-2761`, `:3806-3812`) |
| No cursor changes | `Frame::cursor_style` resolves per-hitbox requests through `is_hovered_ignoring_last_input` (`window.rs:1151-1164`) |
| No drag-over styling behind | drag-over styles require `hitbox.is_hovered` (`div.rs:3545-3562`); drop listeners were not traced to the same guard and should not be assumed blocked |
| No click-to-focus on elements behind | `track_focus` focuses on mouse-down only when hovered (`div.rs:2828-2841`) |

**Does not:**

- **Keyboard, focus, key contexts, tab stops.** These travel the focus path through `dispatch_tree` (`window.rs:6268-6274`, `:6996-7004`), which knows nothing about hitboxes. `occlude()` will not stop Tab from reaching the toolbar, will not move focus into the dialog, will not trap focus, will not restore focus on close, and will not handle Escape. All of that is application code (`track_focus`, `window.focus`, `focus_next`/`focus_prev` — `div.rs:812-816`, `window.rs:2618-2665`).
- **Accessibility semantics.** There is no modal role applied by `occlude()`, and nothing in the hit-test path touches the platform a11y tree; roles are opt-in per element with `.role(accesskit::Role::…)` (`div.rs:1357`). A modal needs its own dialog role and its own focus order to be usable with a screen reader.
- **Pointer capture.** A hitbox that already captured the pointer is reported hovered unconditionally (`window.rs:786-789`, `capture_pointer` at `:3598-3610`, released on mouse-up `:6242-6244`). A gesture that captured before the modal opened keeps receiving its events; `occlude()` does not cancel it.
- **Anything visual.** Dimming is just `.bg(rgba(...))` on the same div; `occlude()` changes no paint. Nor does it change z-order: `occlude()` is the input half only, and paint order is decided by your child order (or `deferred` priority).
- **Dismissal.** Closing on Escape or on a backdrop click is your handler (`on_key_down` in `root.rs:601`, the catcher pattern in `src/app/files.rs:46-58` at HEAD).

The practical rule that falls out of the table: `occlude()` makes an element *own the pointer*; it does not make it a modal. A modal is `occlude()` + focus management + Escape + a11y.

---

## 7. Recipe for this repo

1. **One shared chrome helper, `occlude()` inside it.** Every full-window modal must be built on a single backdrop constructor that already calls `.occlude()` (the working tree has `src/app/modal.rs::backdrop()`; the pre-fix duplicates were `settings::modal` and `files::modal_overlay`). Per-feature modals contribute only the card, never the overlay: spread raw `absolute().size_full()` overlays are how this bug is re-introduced.
2. **Card as a child of the backdrop.** Children of the occluder stay interactive (§5); a card mounted as a *later sibling of* the backdrop would be fine too, but a card mounted *before* it would be dead. Keep the card inside.
3. **Prefer `occlude()` over `block_mouse_except_scroll()` for modals.** A modal is expected to lock the page behind it; `except_scroll` is the overlay for popovers/menus where the content behind should still scroll. Internal scrolling keeps working either way, because the scroller is a child (measured in §4).
4. **For “click outside to dismiss”, use the inverted hit test, not a plain bubble handler.** A bubble-phase `on_mouse_down` on the backdrop also fires for clicks *inside its own card*, because the card's hitboxes are hovered too and the backdrop's hitbox is as well — the card's handlers merely run first (§2.2). Use `on_mouse_down_out` / `on_mouse_up_out`, whose guard is `!hitbox.contains(mouse_position)` (`div.rs:263-295`), or put the dismissal handler on a layer whose hitboxes cover only the backdrop area. The file-menu catcher (`src/app/files.rs:46-58` at HEAD) gets away with `on_click` because closing the menu on any click, including a menu item, is the intended behaviour there.
5. **Keep the modal in the render chain, not in the input logic.** Do not add “is a modal open?” guards to the viewport handlers as the primary fix: that duplicates the rule at every handler and drifts. Occlusion is enforced once, at the layer. (A cheap defense-in-depth guard is acceptable, but the test should pin the occlusion, not the guard.)
6. **Add the guard test for the convention.** A source scan in the spirit of `tests/no_hardcoded_colors.rs`: no `.absolute()` + `.size_full()` overlay outside `src/app/modal.rs` (or: every `overlay`/`modal` fn must reach the helper). The Docker equivalent already exists as a behavioural test rather than a scan.
7. **Still to do for real modality** (out of scope of the pointer fix): initial focus on the first field when the modal opens, focus restore on close, Escape handled by one owner per frame (the repo currently branches on `escape` in `root.rs:623-660`), and `.role(Role::Dialog)` plus labels for the a11y tree.

---

## 8. Verification approach for the regression

### 8.1 Harness conventions in this repo

`tests/app_ui.rs` and `tests/app_startup.rs` use `TestAppContext::single()` + `cx.add_window_view(|_w, _cx| RootView::new(engine()))`, then drive the UI through `cx.simulate_click(point(px(..), px(..)), Modifiers::none())` and locate targets with `cx.debug_bounds("selector")` (`tests/app_startup.rs:8-15`, `tests/app_ui.rs:157-172`). `debug_selector` recording only happens in debug/test builds (`div.rs:2580-2585`), which is what those tests run under.

Two harness facts make a click-through test deterministic:

- `TestAppContext::single()` yields a 1920×1080 window (measured: `viewport_size() == 1920×1080` in this harness).
- In test mode, `App::flush_effects` draws any dirty window at the end of an update (`src/app.rs:2182-2195`), so `cx.notify(); cx.run_until_parked();` is enough to make the *next* click hit-test against the new frame. Without that, `dispatch_mouse_event` would still be looking at the pre-modal frame (`window.rs:6190-6194`).

### 8.2 The regression test that actually catches it

Structure it as a two-sided test, exactly like the existing Docker test (`tests/app_ui.rs:560-648`):

1. Place and select a panel; move the camera so the target point is empty scene (the existing test uses `camera.zoom`/`pan_pixels` for this).
2. **Control:** at point *P*, with no modal, a click must clear the selection. This proves *P* is genuinely “live” scene and not, say, hidden under a Docker — otherwise the second half would pass vacuously.
3. Select the panel again, open the modal, re-read `debug_bounds` for a field inside the card, and click its centre. Assert both halves: the modal got the click (`settings.focus == Some(SettingsField::Length)`) **and** the scene did not (`state.selected == Some(index)`).
4. Optionally add a wheel event at the same point (`ScrollEvent` built like `tests/app_ui.rs:252-259`) and assert the camera did not move — `occlude()` blocks scroll, `block_mouse_except_scroll()` would not, so this pins which flag the helper uses.

Assertions should be on app state (`selected`, `settings.focus`, camera), not on internal hitbox ids: hitbox ids are frame-local and not exposed. `window.painted_quads()` (`window.rs:3102-3104`) is the right tool for the *painting* half of “the backdrop is above the Dockers”, and there is already such a test (`tests/app_ui.rs:296-339`); it does not test input, which is why the click test is needed.

### 8.3 What I measured while writing this

The failing half was confirmed at the gpui level rather than in `RootView` (§4): a self-contained tree with a plain overlay received both clicks and both wheels. The `RootView` version of the same probe could not be run against the pre-fix code, because the working tree already contained the `modal::backdrop()` fix by then — which is also the reason the probe passed against the app and the note’s app-side “before” claims are cited from `HEAD` (`18bf47b`). Anyone re-running this should start from that commit.

---

## 9. Sources

**gpui-pre 0.3.11** (`/Users/sun/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.11`):

- `src/window.rs:724-731` — `ManagedView` / `DismissEvent`: modal/popover/menu lifecycle contract, no implementation.
- `src/window.rs:744-748` — `HitTest { ids, hover_hitbox_count }`.
- `src/window.rs:785-824` — `HitboxId::is_hovered` (keyboard modality, pointer capture), `HitboxId::hit_test` (truncation by `hover_hitbox_count`), `should_handle_scroll` (untruncated `ids`).
- `src/window.rs:846-887` — `Hitbox::is_hovered`, `is_hovered_at`, `should_handle_scroll`, incl. the doc that a blocker in front makes them false.
- `src/window.rs:889-946` — `HitboxBehavior::{Normal, BlockMouse, BlockMouseExceptScroll}` and their stated semantics.
- `src/window.rs:1151-1164` — `Frame::cursor_style` via `is_hovered_ignoring_last_input`.
- `src/window.rs:1166-1188` — `Frame::hit_test`: reverse iteration, content-mask intersection, `BlockMouse` break, `hover_hitbox_count` cut.
- `src/window.rs:3967` — hit test of the painted frame stored for the window.
- `src/window.rs:5522-5536` — `insert_hitbox` (prepaint, append, id order).
- `src/window.rs:5675-5699` — `Window::on_mouse_event` (paint-phase, flat listener list).
- `src/window.rs:6189-6245` — `dispatch_mouse_event`: recompute, capture forward, bubble reverse, `stop_propagation`, pointer-capture release.
- `src/window.rs:6268-6274`, `:6996-7004` — keyboard dispatch through `dispatch_tree` focus path (contrast with mouse).
- `src/window.rs:6931-6994` — `Window::prompt` (platform dialog), `has_active_prompt`.
- `src/window.rs:3598-3610` — `capture_pointer` / `captured_hitbox`.
- `src/elements/div.rs:126-140`, `:210-225`, `:263-295`, `:303-310`, `:390-396` — handler guards (`is_hovered`, `should_handle_scroll`, `*_out`).
- `src/elements/div.rs:763-783`, `:1294-1316` — `occlude_mouse`/`occlude`, `block_mouse_except_scroll` (imperative and fluent).
- `src/elements/div.rs:2441-2451` — hitbox inserted before children are prepainted.
- `src/elements/div.rs:2460-2486` — `should_insert_hitbox`: which elements are hit-testable at all.
- `src/elements/div.rs:2561-2669` — paint: own listeners registered (`:2643`) before children paint (`:2669`).
- `src/elements/div.rs:2812-2898` — `paint_mouse_listeners` (listeners bound to the element's hitbox).
- `src/elements/div.rs:2828-2841` — click-to-focus for `track_focus`.
- `src/elements/div.rs:2916-2928`, `:3015-3030`, `:3545-3562`, `:3806-3812` — hover state, click bookkeeping, drag-over styles, tooltip clearing, all hover-gated.
- `src/elements/div.rs:812-816`, `:824-827`, `:1357` — `track_focus`, `tab_stop`, `role`.
- `src/elements/deferred.rs:7-12`, `:16-28` — `deferred()` and paint priority.
- `src/elements/anchored.rs:27` — `anchored()`.
- `src/app.rs:2182-2195` — test-mode auto-draw of dirty windows in `flush_effects`.
- `src/app.rs:2039-2060`, `:3109` — native path prompts, `set_prompt_builder`.
- `src/app/test_context.rs:935-994`, `:1031-1033` — `simulate_mouse_move/down/up/click`, `debug_bounds`.
- `src/app/visual_test_context.rs:315-332` — `simulate_click`, `simulate_event` (+ `run_until_parked`).
- `src/window.rs:3102-3104` — `painted_quads`.
- `docs/contexts.md`, `docs/key_dispatch.md` — context and action/key-context model behind the “keyboard is not pointer” claim.

**This repository** (commit `18bf47b`, before the in-flight fix):

- `src/app/settings.rs:245-330` — `modal()`: full-window backdrop **without** `occlude()`, card and controls as children.
- `src/app/files.rs:250-258` — `modal_overlay()`: the same backdrop **with** `occlude()`.
- `src/app/files.rs:46-58` — File-menu catcher: full-window `occlude()` + outside click.
- `src/app/docker.rs:52-83` — Docker frame: `.occlude()` shared by every bar/float.
- `src/app/root.rs:1091-1127` — paint order viewport → Dockers → modal; `else if` chain choosing the single overlay.
- `src/app/viewport.rs:106-149`, `:162-224`, `:226-291`, `:320-335` — viewport handlers with no modal guard; `:139-149` `Gesture::Press`; `:236-291` re-pick / `clear_selection` on mouse-up; `:320-335` zoom on scroll.
- `src/app/root.rs:601-690` — single `on_key`/Escape branch (what a modal must still coordinate).
- `src/app/root.rs:1063-1080` — focus taken once, root key context.
- `tests/app_ui.rs:157` — a click reaches a child of an occluding Docker.
- `tests/app_ui.rs:560-648` — the two-sided occlusion test to copy: control click + blocked click.
- `tests/app_ui.rs:296-339` — painted-quads test that the modal paints above the Dockers.
- `tests/app_ui.rs:252-259` — `ScrollEvent` construction for wheel tests.
- Not in a commit at the time of writing (working-tree state): `src/app/modal.rs` (`backdrop()` with `occlude()`), plus the corresponding edits to `settings.rs`, `files.rs`, `app/mod.rs`, `tests/app_ui.rs`.

**Upstream / other crates (background only, not this app’s API):**

- `gpui-component-0.9.0` (different lineage: built on `gpui-base` 0.9.0, not `gpui-pre` 0.3.11) `src/dialog/dialog.rs:708-740` — its dialog layer is a full-window element that calls `.occlude()` while open and has an explicit “newest dialog owns Escape, the backdrop and the focus trap” comment; useful as corroboration that the pointer block is the application layer’s job, not something the framework supplies.
- Upstream Zed GPUI (`https://github.com/zed-industries/zed/tree/main/crates/gpui`) — not consulted for any claim here; the pinned `gpui-pre` source owns every statement above.
