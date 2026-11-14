//! The 3D viewport: places the wgpu scene callback and turns pointer input into
//! camera and panel gestures.
//!
//! The viewport owns the whole window: the dockers hang over it (ADR-0001), so
//! the scene is never clipped to the free area. What the dockers leave free
//! only affects the camera's fit (see `ViewInsets`), never projection.

use egui::{Color32, Context, PointerButton, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use pro100r_core::document::{Axis, Panel};
use pro100r_core::geometry::{Aabb, Vec3};
use pro100r_core::scene::camera::Camera;
use pro100r_core::scene::options::SceneOptions;
use pro100r_core::scene::pick::{nearest_face, pick_panel_hit_visible, pick_surface};
use pro100r_core::scene::render::RenderScene;
use pro100r_core::theme;
use pro100r_core::theme::Tokens;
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

/// What the viewport needs from the shell to know where it is and what is on
/// top of it.
pub struct ViewportInput<'a> {
    /// The full-window rectangle the scene is painted into.
    pub rect: Rect,
    /// Rects of the dockers: a gesture never starts or ends inside one.
    pub blocked: &'a [Rect],
    /// True while a modal dialog owns the pointer (ADR-0006).
    pub modal_open: bool,
}

/// Paints the scene and applies this frame's pointer input.
pub fn show(root: &mut RootView, ui: &mut Ui, input: ViewportInput<'_>) {
    let scene_rect = input.rect;
    let blocked = input.blocked;
    let modal_open = input.modal_open;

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
        if inside && pointer.button_pressed(PointerButton::Secondary) {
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
        Gesture::Drag { .. } | Gesture::Resize { .. } | Gesture::GroupResize { .. } => {
            root.hover = pick_visible(root, local, size);
            root.refresh_conflicts();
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
    let (origin, dir) = state.camera.unproject(press_local, size)?;
    let normal = nearest_face(&panel.aabb(), &state.camera);
    let axis = normal.index();
    let plane = panel.aabb().center().component(axis);
    let d = dir.component(axis);
    if d.abs() < 1e-9 {
        return None;
    }
    let t = (plane - origin.component(axis)) / d;
    if t <= 0.0 {
        return None;
    }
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
        anchor_hit: origin + dir * t,
        anchors,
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
    if anchors.len() > 1 {
        let changes = move_selection(
            &anchors,
            root.state.engine.panels(),
            &root.state.engine.project().room,
            delta,
            root.state.engine.collision_mode(),
            root.state.shift_held,
        );
        if !changes.is_empty() {
            root.state.engine.replace_panels(changes, EditKind::Move);
        }
    } else {
        let position = move_on_plane(
            &anchor_panel,
            index,
            root.state.engine.panels(),
            &root.state.engine.project().room,
            delta,
            root.state.engine.collision_mode(),
            root.state.shift_held,
        );
        let mut panel = anchor_panel;
        panel.position = position;
        root.state
            .engine
            .replace_panel(index, panel, EditKind::Move);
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
        } => {
            if root.state.selected != Some(index) {
                return;
            }
            (handle, index, vec![(index, anchor_panel)])
        }
        Gesture::GroupResize { anchors, handle } => {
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
    let fill = scene_color(&theme::scene::HANDLE_FILL);
    let edge = scene_color(&theme::scene::HANDLE_EDGE);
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
