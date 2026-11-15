//! The 3D viewport: places the wgpu scene callback and turns pointer input into
//! camera and panel gestures.
//!
//! The viewport owns the whole window: the dockers hang over it (ADR-0001), so
//! the scene is never clipped to the free area. What the dockers leave free
//! only affects the camera's fit (see `ViewInsets`), never projection.

use egui::{
    Align2, Color32, Context, FontId, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};
use pro100r_core::document::{Axis, Panel};
use pro100r_core::geometry::{Aabb, Vec3};
use pro100r_core::scene::camera::Camera;
use pro100r_core::scene::options::SceneOptions;
use pro100r_core::scene::pick::{nearest_face, pick_panel_hit_visible, pick_surface};
use pro100r_core::scene::render::RenderScene;
use pro100r_core::theme::{Theme, Tokens};
use pro100r_engine::movement::{move_on_plane, move_selection};
use pro100r_engine::EditKind;

use crate::app::shell::RootView;
use crate::app::ContextTarget;
use crate::ui_kit::registry;

/// How far the pointer may travel between press and release and still count
/// as a click rather than a drag, in pixels.
const CLICK_SLOP: f64 = 3.0;

/// How close the pointer must be to a side handle, in pixels, to grab it.
const HANDLE_HIT_RADIUS: f64 = 9.0;

/// The painted size of a side handle, in pixels.
const HANDLE_SIZE: f64 = 8.0;

/// Radians of orbit per pixel of pointer motion.
const ORBIT_RADIANS_PER_PIXEL: f64 = 0.008;

/// A side resize handle on the selected panel's camera-facing face.
#[derive(Clone, Debug, PartialEq)]
pub struct ResizeHandle {
    /// The handle's world position: the midpoint of the face's side.
    pub position: Vec3,
    /// The camera-facing face's normal axis. The handle never resizes it.
    pub normal: Axis,
    /// The single in-plane axis this side handle resizes, with its side sign:
    /// `+1` when the handle is on the panel's max side, `-1` on its min side.
    pub axes: Vec<(Axis, f64)>,
}

impl ResizeHandle {
    /// The side handles of `panel`'s camera-facing face: one per unlocked
    /// in-plane dimension and side, at the midpoint of that side. An empty
    /// list when both in-plane dimensions are locked.
    ///
    /// Each handle resizes exactly one dimension: dragging it moves that side
    /// while the opposite side stays fixed. The face-normal axis never
    /// changes (ADR-0008).
    pub fn for_panel(panel: &Panel, camera: &Camera) -> Vec<ResizeHandle> {
        let aabb = panel.aabb();
        let normal = nearest_face(&aabb, camera);
        let normal_index = normal.index();
        let camera_on_max =
            camera.position().component(normal_index) >= aabb.center().component(normal_index);
        let face_coord = if camera_on_max {
            aabb.max.component(normal_index)
        } else {
            aabb.min.component(normal_index)
        };
        let mut handles = Vec::new();
        for axis in normal.other_two() {
            if panel_axis_locked(panel, axis) {
                continue;
            }
            let axis_index = axis.index();
            for (at_max, sign) in [(true, 1.0), (false, -1.0)] {
                let side = if at_max {
                    aabb.max.component(axis_index)
                } else {
                    aabb.min.component(axis_index)
                };
                // The other in-plane axis stays at the face's centre, so the
                // handle sits in the middle of the side, not at a corner.
                let position = aabb
                    .center()
                    .with_component(axis_index, side)
                    .with_component(normal_index, face_coord);
                handles.push(ResizeHandle {
                    position,
                    normal,
                    axes: vec![(axis, sign)],
                });
            }
        }
        handles
    }
}

impl ResizeHandle {
    /// The side handles of a group's box on its camera-facing face: one per
    /// in-plane axis that at least one visible member can stretch along.
    /// Each handle resizes the group along exactly one axis (ADR-0008's
    /// geometry, applied to the box instead of a panel).
    pub fn for_group(aabb: &Aabb, members: &[Panel], camera: &Camera) -> Vec<ResizeHandle> {
        let normal = nearest_face(aabb, camera);
        let normal_index = normal.index();
        let camera_on_max =
            camera.position().component(normal_index) >= aabb.center().component(normal_index);
        let face_coord = if camera_on_max {
            aabb.max.component(normal_index)
        } else {
            aabb.min.component(normal_index)
        };
        let mut handles = Vec::new();
        for axis in normal.other_two() {
            if !members.iter().any(|panel| panel.is_stretchable_along(axis)) {
                continue;
            }
            let axis_index = axis.index();
            for (at_max, sign) in [(true, 1.0), (false, -1.0)] {
                let side = if at_max {
                    aabb.max.component(axis_index)
                } else {
                    aabb.min.component(axis_index)
                };
                let position = aabb
                    .center()
                    .with_component(axis_index, side)
                    .with_component(normal_index, face_coord);
                handles.push(ResizeHandle {
                    position,
                    normal,
                    axes: vec![(axis, sign)],
                });
            }
        }
        handles
    }
}

/// Whether the panel dimension running along `axis` is locked.
fn panel_axis_locked(panel: &Panel, axis: Axis) -> bool {
    if panel.axis_for_length() == axis {
        panel.locks.length
    } else if panel.axis_for_width() == axis {
        panel.locks.width
    } else {
        panel.locks.thickness
    }
}

/// A mouse gesture on the viewport, tracked between frames.
#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    None,
    /// Alt/Option + left drag: orbit the camera. Takes precedence over panel
    /// dragging, even when it starts over a panel.
    Orbit,
    /// Middle button drag: pan the camera.
    Pan,
    /// A press on the viewport that may become a click (select/add) or the
    /// start of a panel drag.
    Press {
        start: Pos2,
        start_local: (f64, f64),
        /// The selected panel under the press, if the drag may start on it.
        panel: Option<usize>,
    },
    /// A drag of the already-selected panel: the anchor is the panel at the
    /// gesture start and the hit point on the drag plane through its centre.
    /// `anchors` holds every selected panel at the gesture start; more than
    /// one means the whole selection moves rigidly.
    Drag {
        index: usize,
        anchor_panel: Panel,
        anchor_hit: Vec3,
        anchors: Vec<(usize, Panel)>,
        /// The document's panel count when the drag started. The copies a
        /// stamp appends are not neighbours of the panel in hand: a copy lands
        /// exactly where the panel is at that instant, so the collision clamp
        /// would pin it there instead of letting it follow the pointer.
        panels_before: usize,
        /// Whether the panel in hand is still the drag's source or already a
        /// copy the first right-click made. The clone phase lives inside the
        /// drag: the first right-click forks, later ones stamp.
        source: DragSource,
    },
    /// A drag of a side resize handle on the selected panel.
    Resize {
        index: usize,
        anchor_panel: Panel,
        handle: ResizeHandle,
    },
    /// A drag of a side resize handle on the selected group's box. The
    /// anchors are the selected members at the gesture start.
    GroupResize {
        anchors: Vec<(usize, Panel)>,
        handle: ResizeHandle,
    },
}

/// What the panel in hand is: the panel the drag started on, or a copy the
/// first right-click forked off. This is the two-state clone phase stored
/// inside one drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragSource {
    /// Still the panel the drag started on: the next right-click forks — the
    /// source returns to where the drag started and a copy keeps the drag.
    Original,
    /// A copy: the fork already happened, so a right-click stamps another copy
    /// where the panel in hand is.
    Copy,
}

/// What the viewport needs from the shell to know where it is and what is on
/// top of it.
pub struct ViewportInput<'a> {
    /// The full-window rectangle the scene is painted into.
    pub rect: Rect,
    /// Rects of the dockers: a gesture never starts or ends inside one.
    pub blocked: &'a [Rect],
    /// True while a modal dialog owns the pointer (ADR-0006).
    pub modal_open: bool,
    /// The heads-up card's rectangle, to place the orientation gizmo under it.
    pub heads_up: Rect,
}

/// Paints the scene and applies this frame's pointer input.
pub fn show(root: &mut RootView, ui: &mut Ui, input: ViewportInput<'_>) {
    let scene_rect = input.rect;
    let blocked = input.blocked;
    let modal_open = input.modal_open;
    let heads_up = input.heads_up;

    let mut options = SceneOptions::new(root.state.engine.view());
    options.selection = root.state.selected_indices();
    options.hover = root.hover;
    options.shadows = root.state.show_shadows;
    options.contacts = root.state.contact_mode;
    options.hidden = root.state.hidden.iter().copied().collect();
    let camera = root.state.camera;
    let handles = root.resize_handles();

    let menu_rect = root.context_rect;
    let blocked_at = |pos: Pos2| {
        modal_open || blocked.iter().any(|rect| rect.contains(pos)) || menu_rect.contains(pos)
    };

    let ctx = ui.ctx().clone();
    let (rect, _response) = ui.allocate_exact_size(scene_rect.size(), Sense::click_and_drag());
    // The scene owns the whole window: the dockers hang over it (ADR-0001).
    debug_assert_eq!(rect.size(), scene_rect.size());
    registry::publish("viewport", rect);
    root.canvas = rect;

    let size = (rect.width() as f64, rect.height() as f64);

    let scene = RenderScene::build(
        root.state.engine.project(),
        &camera,
        &root.state.conflicts,
        &options,
    );
    let painter = ui.painter_at(rect);
    // The fill is the colour behind the offscreen target and the only scene
    // pixel work in headless UI tests, where no GPU callback runs.
    painter.rect_filled(rect, 0.0, crate::ui_kit::rgb(Tokens::get().space));
    painter.add(pro100r_gpu::egui_wgpu::Callback::new_paint_callback(
        rect,
        pro100r_gpu::ViewportCallback::new(rect, scene),
    ));
    paint_handles(&painter, &handles, &camera, rect, size);
    if root.state.arming_add_panel {
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0_f32, crate::ui_kit::highlight()),
            StrokeKind::Inside,
        );
    }
    paint_annotations(&painter, root, &camera, rect, size);
    paint_gizmo(&painter, root, &camera, rect, size, heads_up);

    apply_input(root, &ctx, rect, size, &blocked_at);
}

/// Applies pointer input to the camera and the selected panel.
fn apply_input(
    root: &mut RootView,
    ctx: &Context,
    rect: Rect,
    size: (f64, f64),
    blocked_at: &impl Fn(Pos2) -> bool,
) {
    let pointer = ctx.input(|i| i.pointer.clone());
    let pos = pointer.interact_pos().or_else(|| pointer.hover_pos());
    let modifiers = ctx.input(|i| i.modifiers);
    root.state.shift_held = modifiers.shift;
    let menu_rect = root.context_rect;

    // A primary click outside an open context menu dismisses it before it can
    // act on the scene; the click itself is swallowed, like any menu click.
    if let Some(pos) = pos {
        if root.state.context_menu.is_some()
            && pointer.button_pressed(PointerButton::Primary)
            && !menu_rect.contains(pos)
        {
            root.close_context_menu();
            return;
        }
    }

    let local = |pos: Pos2| ((pos.x - rect.left()) as f64, (pos.y - rect.top()) as f64);
    let dist = |a: Pos2, b: Pos2| ((a.x - b.x) as f64).hypot((a.y - b.y) as f64);

    // Wheel zoom, anchored under the pointer.
    if let Some(pos) = pos {
        if rect.contains(pos) && !blocked_at(pos) {
            let scroll = ctx.input(|i| i.raw_scroll_delta.y);
            if scroll != 0.0 {
                let factor = (-(scroll as f64) * 0.0015).exp().clamp(0.5, 2.0);
                let anchor = zoom_anchor(&root.state, local(pos), size);
                root.cancel_view_animation();
                root.state.camera.zoom_at(factor, anchor);
            }
            if root.interaction == Gesture::None && !pointer.any_down() {
                update_hover(root, local(pos), size);
            }
        }
    }

    // A press starts a gesture: a camera orbit/pan, a side-handle resize, or a
    // press that may become a click.
    if let Some(pos) = pos {
        let inside = rect.contains(pos) && !blocked_at(pos);
        if inside && pointer.button_pressed(PointerButton::Primary) {
            root.cancel_view_animation();
            if modifiers.alt {
                root.interaction = Gesture::Orbit;
            } else if let Some(handle) = resize_handle_at(root, local(pos), size) {
                if let Some(_group) = root.selected_group() {
                    let indices = root.state.selected_indices();
                    let anchors: Vec<(usize, Panel)> = indices
                        .iter()
                        .filter_map(|index| {
                            root.state
                                .engine
                                .panel(*index)
                                .map(|panel| (*index, panel.clone()))
                        })
                        .collect();
                    root.interaction = Gesture::GroupResize { anchors, handle };
                } else if let Some(index) = root.state.selected {
                    if let Some(panel) = root.state.engine.panel(index).cloned() {
                        root.interaction = Gesture::Resize {
                            index,
                            anchor_panel: panel,
                            handle,
                        };
                    }
                }
            } else {
                let picked = pick_visible(root, local(pos), size);
                let panel = picked.filter(|index| Some(*index) == root.state.selected);
                root.interaction = Gesture::Press {
                    start: pos,
                    start_local: local(pos),
                    panel,
                };
            }
        }
        // A right-click while a panel gesture is in flight belongs to the
        // gesture: during a move drag every press stamps a copy of the dragged
        // panels where they are at that instant, and the drag keeps going; any
        // other panel gesture is cancelled. Either way the context menu stays
        // shut.
        let right_click = pointer.button_pressed(PointerButton::Secondary);
        let consumed = right_click && root.right_click_in_gesture(local(pos), size);
        if inside && right_click && !consumed {
            root.cancel_view_animation();
            match pick_visible(root, local(pos), size) {
                Some(index) => {
                    // Right-clicking a panel inside the selection keeps the
                    // selection and acts on all of it; right-clicking another
                    // panel selects just that one first.
                    let mut indices = root.state.selected_indices();
                    if !indices.contains(&index) {
                        root.state.select_only(index);
                        indices = vec![index];
                    }
                    root.hover = Some(index);
                    root.open_context_menu(pos, ContextTarget::Panels(indices));
                }
                None => {
                    root.open_context_menu(pos, ContextTarget::Empty);
                }
            }
        }
        if inside && pointer.button_pressed(PointerButton::Middle) {
            root.cancel_view_animation();
            root.interaction = Gesture::Pan;
        }
        if pointer.button_released(PointerButton::Primary) {
            if inside {
                finish_primary(root, ctx, pos, local(pos), size);
            } else {
                root.cancel_gesture();
            }
        }
        if pointer.button_released(PointerButton::Middle)
            && matches!(root.interaction, Gesture::Pan)
        {
            root.interaction = Gesture::None;
        }
    }

    // Motion while a gesture is in flight.
    let delta = (pointer.delta().x as f64, pointer.delta().y as f64);
    match root.interaction.clone() {
        Gesture::Orbit => {
            if pointer.primary_down() {
                root.state.camera.orbit(
                    delta.0 * ORBIT_RADIANS_PER_PIXEL,
                    delta.1 * ORBIT_RADIANS_PER_PIXEL,
                );
            }
        }
        Gesture::Pan => {
            if pointer.middle_down() {
                root.state.camera.pan_pixels(delta.0, delta.1, size);
            }
        }
        Gesture::Press {
            start,
            start_local,
            panel,
        } => {
            if let Some(pos) = pos {
                if dist(pos, start) > CLICK_SLOP {
                    if let Some(index) = panel {
                        if let Some(gesture) = begin_drag(root, index, start_local, size) {
                            root.interaction = gesture;
                            apply_drag(root, local(pos), size);
                        }
                    }
                }
            }
        }
        Gesture::Drag { .. } => {
            if let Some(pos) = pos {
                apply_drag(root, local(pos), size);
            }
        }
        Gesture::Resize { .. } | Gesture::GroupResize { .. } => {
            if let Some(pos) = pos {
                apply_handle_drag(root, local(pos), size);
            }
        }
        Gesture::None => {}
    }
}

/// Ends a primary-button press: a click selects, adds or opens the
/// PropertyManager; a drag finishes where it is.
fn finish_primary(
    root: &mut RootView,
    ctx: &Context,
    pos: Pos2,
    local: (f64, f64),
    size: (f64, f64),
) {
    let gesture = std::mem::replace(&mut root.interaction, Gesture::None);
    let modifiers = ctx.input(|i| i.modifiers);
    match gesture {
        Gesture::Press { start, .. } => {
            let moved = ((pos.x - start.x) as f64).hypot((pos.y - start.y) as f64);
            if moved > CLICK_SLOP {
                // The press turned into a drag that produced no movement, or
                // a drag whose gesture ended elsewhere: nothing was clicked.
                root.refresh_conflicts();
                return;
            }
            // A double-click only counts when both clicks land on (nearly) the
            // same spot: egui's own detection is time-based, so two quick clicks
            // on different panels would otherwise open the PropertyManager
            // instead of selecting the second panel.
            let double = root.register_scene_click(pos);
            let picked = pick_visible(root, local, size);
            if double {
                if let Some(index) = picked {
                    root.select_panel(index, false);
                } else {
                    root.state.clear_selection();
                }
                root.hover = picked;
                if picked.is_some() {
                    root.open_settings();
                }
            } else if root.state.arming_add_panel {
                let room = root.state.engine.project().room;
                let view = root.state.engine.view();
                if let Some((origin, dir)) = root.state.camera.unproject(local, size) {
                    if let Some((surface, hit)) =
                        pick_surface(origin, dir, &room, view, &root.state.camera)
                    {
                        root.add_panel_at(surface, hit);
                    }
                }
            } else if modifiers.shift || modifiers.command {
                if let Some(index) = picked {
                    root.select_panel(index, true);
                }
            } else if let Some(index) = picked {
                root.select_panel(index, false);
            } else {
                root.state.clear_selection();
            }
            root.hover = picked;
        }
        Gesture::Drag { anchors, .. } => {
            root.end_gesture(&anchors, EditKind::Move);
            root.hover = pick_visible(root, local, size);
        }
        Gesture::Resize {
            index,
            anchor_panel,
            ..
        } => {
            root.end_gesture(&[(index, anchor_panel)], EditKind::Resize);
            root.hover = pick_visible(root, local, size);
        }
        Gesture::GroupResize { anchors, .. } => {
            root.end_gesture(&anchors, EditKind::Resize);
            root.hover = pick_visible(root, local, size);
        }
        _ => {}
    }
}

/// The world point under the cursor: a panel or the room surface behind it.
fn zoom_anchor(state: &crate::app::AppState, local: (f64, f64), size: (f64, f64)) -> Option<Vec3> {
    let hidden: Vec<usize> = state.hidden.iter().copied().collect();
    if let Some(hit) =
        pick_panel_hit_visible(state.engine.panels(), &state.camera, size, local, &hidden)
    {
        return Some(hit.point);
    }
    let (origin, dir) = state.camera.unproject(local, size)?;
    pick_surface(
        origin,
        dir,
        &state.engine.project().room,
        state.engine.view(),
        &state.camera,
    )
    .map(|(_, point)| point)
}

/// The point where the pointer ray grabs `panel`: the ray crosses the drag
/// plane through the panel's centre, parallel to its camera-facing face. The
/// drag resolves every frame from this anchor, and a fork re-anchors it to the
/// copy so the drag continues from the same spot.
pub(crate) fn drag_anchor_hit(
    root: &RootView,
    panel: &Panel,
    local: (f64, f64),
    size: (f64, f64),
) -> Option<Vec3> {
    let (origin, dir) = root.state.camera.unproject(local, size)?;
    let aabb = panel.aabb();
    let axis = nearest_face(&aabb, &root.state.camera).index();
    let d = dir.component(axis);
    if d.abs() < 1e-9 {
        return None;
    }
    let t = (aabb.center().component(axis) - origin.component(axis)) / d;
    if t <= 0.0 {
        return None;
    }
    Some(origin + dir * t)
}

/// Starts a panel drag on the selected panel: the press ray hits the plane
/// through the panel's centre, parallel to its camera-facing face.
fn begin_drag(
    root: &RootView,
    index: usize,
    press_local: (f64, f64),
    size: (f64, f64),
) -> Option<Gesture> {
    let state = &root.state;
    let panel = state.engine.panel(index)?.clone();
    let anchor_hit = drag_anchor_hit(root, &panel, press_local, size)?;
    let anchors: Vec<(usize, Panel)> = if root.selected_group().is_some() {
        state
            .selected_indices()
            .into_iter()
            .filter_map(|selected| {
                state
                    .engine
                    .panel(selected)
                    .map(|panel| (selected, panel.clone()))
            })
            .collect()
    } else {
        vec![(index, panel.clone())]
    };
    Some(Gesture::Drag {
        index,
        anchor_panel: panel,
        anchor_hit,
        anchors,
        panels_before: root.state.engine.panels().len(),
        source: DragSource::Original,
    })
}

/// Applies the current drag to the panel: the pointer ray crosses the drag
/// plane, and the panel moves by the in-plane part of that hit delta.
fn apply_drag(root: &mut RootView, local: (f64, f64), size: (f64, f64)) {
    let Gesture::Drag {
        index,
        anchor_panel,
        anchor_hit,
        anchors,
        panels_before,
        ..
    } = root.interaction.clone()
    else {
        return;
    };
    let camera = root.state.camera;
    let Some((origin, dir)) = camera.unproject(local, size) else {
        return;
    };
    let normal = nearest_face(&anchor_panel.aabb(), &camera);
    let axis = normal.index();
    let d = dir.component(axis);
    if d.abs() < 1e-9 {
        return;
    }
    let t = (anchor_hit.component(axis) - origin.component(axis)) / d;
    if t <= 0.0 {
        return;
    }
    let hit = origin + dir * t;
    let delta = (hit - anchor_hit).with_component(axis, 0.0);
    // The copies a clone gesture left behind are not obstacles for the panel
    // in hand: they sit where the drag started, and treating them as
    // neighbours would pin it back to that spot.
    let panels = root.state.engine.panels();
    let panels = &panels[..panels_before.min(panels.len())];
    if anchors.len() > 1 {
        let changes = move_selection(
            &anchors,
            panels,
            &root.state.engine.project().room,
            delta,
            root.state.engine.collision_mode(),
            root.state.shift_held,
        );
        if !changes.is_empty() {
            root.state.engine.preview_panels(changes);
        }
    } else {
        let position = move_on_plane(
            &anchor_panel,
            index,
            panels,
            &root.state.engine.project().room,
            delta,
            root.state.engine.collision_mode(),
            root.state.shift_held,
        );
        let mut panel = anchor_panel;
        panel.position = position;
        root.state.engine.preview_panels(vec![(index, panel)]);
    }
    root.refresh_conflicts();
    root.hover = Some(index);
}

/// The side handle under the pointer, if any.
fn resize_handle_at(root: &RootView, local: (f64, f64), size: (f64, f64)) -> Option<ResizeHandle> {
    root.resize_handles().into_iter().find(|handle| {
        let Some((x, y)) = root.state.camera.project(handle.position, size) else {
            return false;
        };
        ((x - local.0).powi(2) + (y - local.1).powi(2)).sqrt() <= HANDLE_HIT_RADIUS
    })
}

/// Applies a side-handle drag: the pointer ray crosses the camera-facing
/// face's plane, and the dragged side follows that hit point on its axis.
fn apply_handle_drag(root: &mut RootView, local: (f64, f64), size: (f64, f64)) {
    let (handle, index, anchors) = match root.interaction.clone() {
        Gesture::Resize {
            index,
            anchor_panel,
            handle,
            ..
        } => {
            if root.state.selected != Some(index) {
                return;
            }
            (handle, index, vec![(index, anchor_panel)])
        }
        Gesture::GroupResize {
            anchors, handle, ..
        } => {
            let Some((index, _)) = anchors.first() else {
                return;
            };
            (handle, *index, anchors)
        }
        _ => return,
    };
    let Some((origin, dir)) = root.state.camera.unproject(local, size) else {
        return;
    };
    let normal_index = handle.normal.index();
    let plane = handle.position.component(normal_index);
    let d = dir.component(normal_index);
    if d.abs() < 1e-9 {
        return;
    }
    let t = (plane - origin.component(normal_index)) / d;
    if t <= 0.0 {
        return;
    }
    let target = origin + dir * t;
    let applied = if anchors.len() > 1 {
        root.apply_group_resize(&anchors, &handle, target)
    } else {
        root.apply_handle_resize(&anchors[0].1, &handle, target)
    };
    if applied {
        root.hover = Some(index);
    }
}

/// Re-picks the panel under the pointer for the hover highlight.
fn update_hover(root: &mut RootView, local: (f64, f64), size: (f64, f64)) {
    let hovered = pick_visible(root, local, size);
    if hovered != root.hover {
        root.hover = hovered;
    }
}

/// The nearest VISIBLE panel under the pointer. Hidden panels are skipped, so
/// they can be neither hovered nor selected from the scene.
fn pick_visible(root: &RootView, local: (f64, f64), size: (f64, f64)) -> Option<usize> {
    let hidden: Vec<usize> = root.state.hidden.iter().copied().collect();
    pick_panel_hit_visible(
        root.state.engine.panels(),
        &root.state.camera,
        size,
        local,
        &hidden,
    )
    .map(|hit| hit.index)
}

/// Paints the side resize handles as white squares with a black outline,
/// after the scene, so they are never hidden by a panel.
fn paint_handles(
    painter: &egui::Painter,
    handles: &[ResizeHandle],
    camera: &Camera,
    rect: Rect,
    size: (f64, f64),
) {
    let half = HANDLE_SIZE as f32 / 2.0;
    let palette = Theme::current().scene();
    let fill = scene_color(&palette.handle_fill);
    let edge = scene_color(&palette.handle_edge);
    for handle in handles {
        let Some((x, y)) = camera.project(handle.position, size) else {
            continue;
        };
        let centre = rect.min + egui::vec2(x as f32, y as f32);
        let square = Rect::from_center_size(centre, egui::vec2(half * 2.0, half * 2.0));
        painter.rect_filled(square, 0.0, fill);
        painter.rect_stroke(square, 0.0, Stroke::new(1.5_f32, edge), StrokeKind::Inside);
    }
}

/// Dimensions and the selection badge for the selected (or hovered) panel.
///
/// Dimensions follow the panel's large face: the L/W edges closest to the
/// camera are annotated with offset dimension lines instead of an abstract
/// screen-space box. When that face is edge-on (or projects too small) the
/// annotation falls back to the projected bounding box.
fn paint_annotations(
    painter: &egui::Painter,
    root: &RootView,
    camera: &Camera,
    viewport: Rect,
    size: (f64, f64),
) {
    let Some(index) = root.state.selected.or(root.hover) else {
        return;
    };
    let Some(panel) = root.state.engine.panel(index) else {
        return;
    };
    let palette = Theme::current().scene();
    let tokens = Tokens::get();
    let dimension = scene_color(&palette.dimension);
    let dimension_text = scene_color(&palette.dimension_text);

    let face = panel_face(panel, camera);
    let mut badge_rect = None;
    if let Some(face) = face {
        if let Some(points) = project_face(camera, &face.corners, viewport, size) {
            let bounds = bounds_of(&points);
            // At overview scale dimension lines are longer than the panel
            // itself and turn into clutter; keep the compact box until the
            // face is big enough to read.
            if polygon_area(&points) >= 4000.0 && bounds.width().min(bounds.height()) >= 120.0 {
                for index in 0..4 {
                    dashed_line(
                        painter,
                        points[index],
                        points[(index + 1) % 4],
                        dimension.gamma_multiply(0.55),
                    );
                }
                let centre = Pos2::new(
                    points.iter().map(|point| point.x).sum::<f32>() / 4.0,
                    points.iter().map(|point| point.y).sum::<f32>() / 4.0,
                );
                // The corner lowest on screen gives the conventional
                // bottom-right dimension pair.
                let corner = points
                    .iter()
                    .enumerate()
                    .max_by(|a, b| (a.1.x + a.1.y).total_cmp(&(b.1.x + b.1.y)))
                    .map(|(index, _)| index)
                    .unwrap_or(0);
                let edges = [(corner, (corner + 1) % 4), ((corner + 3) % 4, corner)];
                let edge_world = |pair: (usize, usize)| {
                    let a = face.corners[pair.0];
                    let b = face.corners[pair.1];
                    (b - a).length()
                };
                let (length_edge, width_edge) = if (edge_world(edges[0]) - panel.length).abs()
                    <= (edge_world(edges[1]) - panel.length).abs()
                {
                    (edges[0], edges[1])
                } else {
                    (edges[1], edges[0])
                };
                dimension_line(
                    painter,
                    points[length_edge.0],
                    points[length_edge.1],
                    centre,
                    16.0,
                    &format!("L {:.0} mm", panel.length),
                    dimension,
                    dimension_text,
                    &tokens,
                    viewport,
                );
                dimension_line(
                    painter,
                    points[width_edge.0],
                    points[width_edge.1],
                    centre,
                    30.0,
                    &format!("W {:.0} mm", panel.width),
                    dimension,
                    dimension_text,
                    &tokens,
                    viewport,
                );
                badge_rect = Some(bounds);
            }
        }
    }
    if badge_rect.is_none() {
        badge_rect = paint_bbox_annotations(
            painter,
            panel,
            camera,
            viewport,
            size,
            dimension,
            dimension_text,
            &tokens,
        );
    }

    if root.state.selected == Some(index) {
        let Some(rect) = badge_rect else {
            return;
        };
        let label = if root.state.selection_count() > 1 {
            format!("{} panels", root.state.selection_count())
        } else {
            panel
                .name
                .clone()
                .unwrap_or_else(|| format!("Panel {}", index + 1))
        };
        selection_badge(painter, rect, &label, &tokens, viewport);
    }
}

/// The panel's large face nearest the camera: its four world corners and the
/// two world directions (length and width) that span it.
struct PanelFace {
    corners: [Vec3; 4],
}

/// Builds the large face of `panel` that faces the camera. The face spans the
/// length and width axes; its normal is the thickness axis.
fn panel_face(panel: &Panel, camera: &Camera) -> Option<PanelFace> {
    let length_axis = panel.axis_for_length();
    let width_axis = panel.axis_for_width();
    let thickness_axis = match (length_axis, width_axis) {
        (Axis::X, Axis::Y) | (Axis::Y, Axis::X) => Axis::Z,
        (Axis::X, Axis::Z) | (Axis::Z, Axis::X) => Axis::Y,
        _ => Axis::X,
    };
    let half_l = axis_unit(length_axis) * (panel.length * 0.5);
    let half_w = axis_unit(width_axis) * (panel.width * 0.5);
    let side = if camera.position().component(thickness_axis.index())
        >= panel.position.component(thickness_axis.index())
    {
        1.0
    } else {
        -1.0
    };
    let normal = axis_unit(thickness_axis) * (panel.thickness * 0.5 * side);
    let centre = panel.position + normal;
    Some(PanelFace {
        corners: [
            centre + half_l + half_w,
            centre + half_l - half_w,
            centre - half_l - half_w,
            centre - half_l + half_w,
        ],
    })
}

fn axis_unit(axis: Axis) -> Vec3 {
    match axis {
        Axis::X => Vec3::new(1.0, 0.0, 0.0),
        Axis::Y => Vec3::new(0.0, 1.0, 0.0),
        Axis::Z => Vec3::new(0.0, 0.0, 1.0),
    }
}

fn project_face(
    camera: &Camera,
    corners: &[Vec3; 4],
    viewport: Rect,
    size: (f64, f64),
) -> Option<[Pos2; 4]> {
    let mut points = [Pos2::ZERO; 4];
    for (slot, corner) in points.iter_mut().zip(corners) {
        let (x, y) = camera.project(*corner, size)?;
        *slot = viewport.min + egui::vec2(x as f32, y as f32);
    }
    Some(points)
}

fn polygon_area(points: &[Pos2; 4]) -> f32 {
    let mut area = 0.0;
    for index in 0..4 {
        let a = points[index];
        let b = points[(index + 1) % 4];
        area += a.x * b.y - b.x * a.y;
    }
    (area * 0.5).abs()
}

fn bounds_of(points: &[Pos2; 4]) -> Rect {
    let mut rect = Rect::NOTHING;
    for point in points {
        rect = rect.union(Rect::from_min_max(*point, *point));
    }
    rect
}

/// An offset linear dimension: extension lines, the dimension line with
/// architectural ticks, and a mono label chip at its midpoint.
#[allow(clippy::too_many_arguments)]
fn dimension_line(
    painter: &egui::Painter,
    from: Pos2,
    to: Pos2,
    face_centre: Pos2,
    offset: f32,
    text: &str,
    colour: Color32,
    text_colour: Color32,
    tokens: &Tokens,
    viewport: Rect,
) {
    let direction = to - from;
    if direction.length() < 1.0 {
        return;
    }
    let direction = direction.normalized();
    let mut normal = Vec2::new(-direction.y, direction.x);
    let midpoint = from + (to - from) * 0.5;
    if normal.dot(midpoint - face_centre) < 0.0 {
        normal = -normal;
    }
    let start = from + normal * offset;
    let end = to + normal * offset;
    let extension = normal * 4.0;
    painter.line_segment(
        [from, start + extension],
        Stroke::new(1.0_f32, colour.gamma_multiply(0.7)),
    );
    painter.line_segment(
        [to, end + extension],
        Stroke::new(1.0_f32, colour.gamma_multiply(0.7)),
    );
    painter.line_segment([start, end], Stroke::new(1.0_f32, colour));
    let tick = (direction + normal * 0.8).normalized() * 4.0;
    painter.line_segment([start - tick, start + tick], Stroke::new(1.0_f32, colour));
    painter.line_segment([end - tick, end + tick], Stroke::new(1.0_f32, colour));
    let centre = start + (end - start) * 0.5 + normal * 7.0;
    chip(painter, centre, text, tokens, text_colour, viewport);
}

/// The fallback: a dashed screen-space bounding box with W/L chips.
#[allow(clippy::too_many_arguments)]
fn paint_bbox_annotations(
    painter: &egui::Painter,
    panel: &Panel,
    camera: &Camera,
    viewport: Rect,
    size: (f64, f64),
    dimension: Color32,
    dimension_text: Color32,
    tokens: &Tokens,
) -> Option<Rect> {
    let aabb = panel.aabb();
    let corners = [
        Vec3::new(aabb.min.x, aabb.min.y, aabb.min.z),
        Vec3::new(aabb.max.x, aabb.min.y, aabb.min.z),
        Vec3::new(aabb.min.x, aabb.max.y, aabb.min.z),
        Vec3::new(aabb.max.x, aabb.max.y, aabb.min.z),
        Vec3::new(aabb.min.x, aabb.min.y, aabb.max.z),
        Vec3::new(aabb.max.x, aabb.min.y, aabb.max.z),
        Vec3::new(aabb.min.x, aabb.max.y, aabb.max.z),
        Vec3::new(aabb.max.x, aabb.max.y, aabb.max.z),
    ];
    let mut min = Pos2::new(f32::MAX, f32::MAX);
    let mut max = Pos2::new(f32::MIN, f32::MIN);
    for corner in corners {
        let (x, y) = camera.project(corner, size)?;
        let point = viewport.min + egui::vec2(x as f32, y as f32);
        min = min.min(point);
        max = max.max(point);
    }
    if max.x - min.x < 6.0 || max.y - min.y < 6.0 {
        return None;
    }
    let rect = Rect::from_min_max(min, max).expand(6.0);
    dashed_rect(painter, rect, dimension);
    chip(
        painter,
        egui::pos2(rect.center().x, rect.top() - 12.0),
        &format!("W {:.0} mm", panel.width),
        tokens,
        dimension_text,
        viewport,
    );
    chip(
        painter,
        egui::pos2(rect.left() - 34.0, rect.center().y),
        &format!("L {:.0} mm", panel.length),
        tokens,
        dimension_text,
        viewport,
    );
    Some(rect)
}

/// A dashed rectangle: the panel's screen-space bounding box.
fn dashed_rect(painter: &egui::Painter, rect: Rect, colour: Color32) {
    for (from, to) in [
        (rect.left_top(), rect.right_top()),
        (rect.right_top(), rect.right_bottom()),
        (rect.right_bottom(), rect.left_bottom()),
        (rect.left_bottom(), rect.left_top()),
    ] {
        dashed_line(painter, from, to, colour);
    }
}

fn dashed_line(painter: &egui::Painter, from: Pos2, to: Pos2, colour: Color32) {
    let delta = to - from;
    let length = delta.length();
    if length < 1.0 {
        return;
    }
    let direction = delta / length;
    let dash = 4.0;
    let gap = 3.0;
    let mut offset = 0.0;
    while offset < length {
        let end = (offset + dash).min(length);
        painter.line_segment(
            [from + direction * offset, from + direction * end],
            Stroke::new(1.0_f32, colour),
        );
        offset += dash + gap;
    }
}

/// A mono label on a field chip, clamped into the viewport.
fn chip(
    painter: &egui::Painter,
    centre: Pos2,
    text: &str,
    tokens: &Tokens,
    colour: Color32,
    viewport: Rect,
) -> Rect {
    let font = FontId::monospace(tokens.font_micro);
    let galley = painter.layout_no_wrap(text.to_owned(), font, colour);
    let size = galley.size() + Vec2::new(tokens.space_2, tokens.space_1);
    let rect = clamp_rect(Rect::from_center_size(centre, size), viewport);
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(3),
        crate::ui_kit::rgb(tokens.field),
    );
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(3),
        Stroke::new(1.0_f32, crate::ui_kit::rgb(tokens.border)),
        StrokeKind::Inside,
    );
    painter.galley(
        rect.min + Vec2::new(tokens.space_1, tokens.space_1 * 0.5),
        galley,
        colour,
    );
    rect
}

/// The blue badge with the selected entity's name.
fn selection_badge(
    painter: &egui::Painter,
    panel: Rect,
    text: &str,
    tokens: &Tokens,
    viewport: Rect,
) {
    let font = FontId::monospace(tokens.font_small);
    let galley =
        painter.layout_no_wrap(text.to_owned(), font, crate::ui_kit::rgb(tokens.on_accent));
    let size = galley.size() + Vec2::new(tokens.space_2, tokens.space_1);
    let top = panel.top() + 6.0;
    let left = panel.right() - size.x - 6.0;
    let rect = clamp_rect(Rect::from_min_size(egui::pos2(left, top), size), viewport);
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(3),
        crate::ui_kit::rgb(tokens.accent_deep),
    );
    painter.galley(
        rect.min + Vec2::new(tokens.space_1, tokens.space_1 * 0.5),
        galley,
        crate::ui_kit::rgb(tokens.on_accent),
    );
}

fn clamp_rect(rect: Rect, viewport: Rect) -> Rect {
    let margin = 4.0;
    let mut rect = rect;
    if rect.left() < viewport.left() + margin {
        rect = rect.translate(Vec2::new(viewport.left() + margin - rect.left(), 0.0));
    }
    if rect.right() > viewport.right() - margin {
        rect = rect.translate(Vec2::new(viewport.right() - margin - rect.right(), 0.0));
    }
    if rect.top() < viewport.top() + margin {
        rect = rect.translate(Vec2::new(0.0, viewport.top() + margin - rect.top()));
    }
    if rect.bottom() > viewport.bottom() - margin {
        rect = rect.translate(Vec2::new(0.0, viewport.bottom() - margin - rect.bottom()));
    }
    rect
}

/// The orientation gizmo under the heads-up card: world axes projected through
/// the camera, plus a home mark. Visual only for now; reset lives in the View
/// commands.
fn paint_gizmo(
    painter: &egui::Painter,
    root: &RootView,
    camera: &Camera,
    viewport: Rect,
    size: (f64, f64),
    heads_up: Rect,
) {
    let tokens = Tokens::get();
    let diameter = 72.0;
    let centre = if heads_up != Rect::ZERO {
        egui::pos2(
            heads_up.right() - diameter / 2.0 - tokens.space_1,
            heads_up.bottom() + tokens.space_2 + diameter / 2.0,
        )
    } else {
        egui::pos2(
            viewport.right() - diameter / 2.0 - tokens.space_3,
            viewport.bottom() - tokens.status_h - diameter / 2.0 - tokens.space_3,
        )
    };
    let circle = Rect::from_center_size(centre, Vec2::splat(diameter));
    if circle.left() < viewport.left()
        || circle.right() > viewport.right()
        || circle.top() < viewport.top()
        || circle.bottom() > viewport.bottom()
    {
        return;
    }
    painter.circle_filled(centre, diameter / 2.0, crate::ui_kit::rgb(tokens.surface));
    painter.circle_stroke(
        centre,
        diameter / 2.0,
        Stroke::new(1.0_f32, crate::ui_kit::rgb(tokens.border)),
    );

    // A small home mark in the corner.
    let home = centre + Vec2::new(-diameter / 2.0 + 14.0, -diameter / 2.0 + 14.0);
    let home_colour = crate::ui_kit::rgb(tokens.ink_muted);
    for (from, to) in [
        (home + Vec2::new(-4.0, 0.0), home + Vec2::new(0.0, -4.0)),
        (home + Vec2::new(0.0, -4.0), home + Vec2::new(4.0, 0.0)),
        (home + Vec2::new(-3.0, -1.0), home + Vec2::new(-3.0, 3.0)),
        (home + Vec2::new(3.0, -1.0), home + Vec2::new(3.0, 3.0)),
        (home + Vec2::new(-4.0, 3.0), home + Vec2::new(4.0, 3.0)),
    ] {
        painter.line_segment([from, to], Stroke::new(1.0_f32, home_colour));
    }

    let palette = Theme::current().scene();
    let room = root.state.engine.project().room;
    let origin = room.bounds().center();
    let project = |point: Vec3| camera.project(point, size);
    let projected = project(origin).map(|(x, y)| Vec2::new(x as f32, y as f32));
    let fallback = [
        Vec2::new(16.0, 6.0),
        Vec2::new(-14.0, 8.0),
        Vec2::new(0.0, -20.0),
    ];
    let axes = [
        (Vec3::new(1000.0, 0.0, 0.0), palette.axis_x, "X"),
        (Vec3::new(0.0, 1000.0, 0.0), palette.axis_y, "Y"),
        (Vec3::new(0.0, 0.0, 1000.0), palette.axis_z, "Z"),
    ];
    for (index, (direction, colour, label)) in axes.iter().enumerate() {
        let vector = projected
            .and_then(|base| {
                project(origin + *direction).map(|(x, y)| Vec2::new(x as f32, y as f32) - base)
            })
            .filter(|vector| vector.length() > 0.1)
            .map(|vector| vector.normalized() * 22.0)
            .unwrap_or(fallback[index]);
        let end = centre + vector;
        let colour = scene_color(colour);
        painter.line_segment([centre + vector * 0.25, end], Stroke::new(2.0_f32, colour));
        painter.circle_filled(end, 2.5, colour);
        painter.text(
            end + vector.normalized() * 8.0,
            Align2::CENTER_CENTER,
            *label,
            FontId::monospace(8.0),
            colour,
        );
    }
    painter.circle_filled(centre, 1.8, crate::ui_kit::rgb(tokens.ink_muted));
}

/// Converts an `[f32; 4]` RGBA scene colour into an egui colour.
fn scene_color(colour: &[f32; 4]) -> Color32 {
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(
        byte(colour[0]),
        byte(colour[1]),
        byte(colour[2]),
        byte(colour[3]),
    )
}
