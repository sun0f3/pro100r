use std::cell::Cell;
use std::rc::Rc;

use crate::app::root::{ResizeHandle, RootView};
use crate::app::AppState;
use crate::document::Panel;
use crate::engine::movement::move_on_plane;
use crate::engine::EditKind;
use crate::geometry::Vec3;
use crate::scene::camera::Camera;
use crate::scene::describe::{SceneDescription, ScenePrimitive};
use crate::scene::pick::{nearest_face, pick_panel_hit, pick_surface};
use crate::theme::Tokens;
use gpui::{
    canvas as canvas_element, div, point, prelude::*, px, rgb, rgba, Bounds, Context, Div,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, ScrollDelta,
    ScrollEvent, Styled,
};

/// How far the pointer may travel between press and release and still count
/// as a click rather than a drag, in pixels.
const CLICK_SLOP: f64 = 3.0;

/// How close the pointer must be to a corner handle, in pixels, to grab it.
const HANDLE_HIT_RADIUS: f64 = 9.0;

/// The painted size of a corner handle, in pixels.
const HANDLE_SIZE: f64 = 8.0;

/// Radians of orbit per pixel of pointer motion.
const ORBIT_RADIANS_PER_PIXEL: f64 = 0.008;

/// A mouse gesture on the viewport, tracked between events.
#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    None,
    /// Alt/Option + left drag: orbit the camera. Takes precedence over
    /// panel dragging, even when it starts over a panel.
    Orbit {
        last: Point<Pixels>,
    },
    /// Middle button drag: pan the camera.
    Pan {
        last: Point<Pixels>,
    },
    /// A press on the viewport that may become a click (select/add) or the
    /// start of a panel drag.
    Press {
        start: Point<Pixels>,
        start_local: (f64, f64),
        click_count: usize,
        /// The selected panel under the press, if the drag may start on it.
        panel: Option<usize>,
    },
    /// A drag of the already-selected panel: the anchor is the panel at the
    /// gesture start and the hit point on the drag plane through its centre.
    Drag {
        index: usize,
        anchor_panel: Panel,
        anchor_hit: Vec3,
    },
    /// A drag of a corner resize handle on the selected panel.
    Resize {
        index: usize,
        anchor_panel: Panel,
        handle: ResizeHandle,
    },
}

/// The 3D viewport: renders the scene description via a canvas element and
/// handles the camera gestures plus panel selection, placement, dragging and
/// hovering.
pub struct Viewport;

impl Viewport {
    /// Renders the viewport element from the app state.
    pub fn render(
        state: &AppState,
        hover: Option<usize>,
        bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
        cx: &Context<RootView>,
    ) -> Div {
        let mut options = crate::scene::describe::SceneOptions::new(state.engine.view());
        options.selection = state.selected_indices();
        options.hover = hover;
        options.shadows = state.show_shadows;
        let scene = SceneDescription::build(
            state.engine.project(),
            &state.camera,
            &state.conflicts,
            &options,
        );
        let camera = state.camera;
        // The space around the Room is white, like the Room's own surfaces.
        let bg = Tokens::get().space;
        let highlight = Tokens::get().highlight;
        let paint_bounds = bounds.clone();
        let handles = state
            .selected
            .and_then(|index| state.engine.panel(index))
            .map(|panel| ResizeHandle::for_panel(panel, &state.camera))
            .unwrap_or_default();

        div()
            // The Viewport owns the whole window content area: the Dockers
            // hang over it (ADR-0001). It must not be `flex_1` of a column.
            .size_full()
            .relative()
            .bg(rgb(bg))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    this.cancel_view_animation();
                    let Some((local, _size)) =
                        local_cursor(this.canvas_bounds.get(), event.position)
                    else {
                        return;
                    };
                    if event.modifiers.alt {
                        this.interaction = Gesture::Orbit {
                            last: event.position,
                        };
                        cx.notify();
                        return;
                    }
                    let size = viewport_size(this.canvas_bounds.get());
                    if let Some(handle) = resize_handle_at(&this.state, local, size) {
                        if let Some(index) = this.state.selected {
                            if let Some(panel) = this.state.engine.panel(index).cloned() {
                                this.interaction = Gesture::Resize {
                                    index,
                                    anchor_panel: panel,
                                    handle,
                                };
                                cx.notify();
                                return;
                            }
                        }
                    }
                    let picked =
                        pick_panel_hit(this.state.engine.panels(), &this.state.camera, size, local)
                            .map(|hit| hit.index);
                    let panel = picked.filter(|index| Some(*index) == this.state.selected);
                    this.interaction = Gesture::Press {
                        start: event.position,
                        start_local: local,
                        click_count: event.click_count,
                        panel,
                    };
                    cx.notify();
                }),
            )
            .on_mouse_down(
                gpui::MouseButton::Middle,
                cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                    this.cancel_view_animation();
                    this.interaction = Gesture::Pan {
                        last: event.position,
                    };
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                match this.interaction.clone() {
                    Gesture::Orbit { last } => {
                        let dx = (event.position.x - last.x).as_f32() as f64;
                        let dy = (event.position.y - last.y).as_f32() as f64;
                        this.interaction = Gesture::Orbit {
                            last: event.position,
                        };
                        this.state
                            .camera
                            .orbit(dx * ORBIT_RADIANS_PER_PIXEL, dy * ORBIT_RADIANS_PER_PIXEL);
                        cx.notify();
                    }
                    Gesture::Pan { last } => {
                        let dx = (event.position.x - last.x).as_f32() as f64;
                        let dy = (event.position.y - last.y).as_f32() as f64;
                        this.interaction = Gesture::Pan {
                            last: event.position,
                        };
                        let size = viewport_size(this.canvas_bounds.get());
                        this.state.camera.pan_pixels(dx, dy, size);
                        cx.notify();
                    }
                    Gesture::Press {
                        start,
                        start_local,
                        click_count: _,
                        panel,
                    } => {
                        let moved = pixels_between(event.position, start);
                        if moved <= CLICK_SLOP {
                            update_hover(this, event.position, cx);
                            return;
                        }
                        if let Some(index) = panel {
                            let size = viewport_size(this.canvas_bounds.get());
                            if let Some(gesture) = begin_drag(&this.state, index, start_local, size)
                            {
                                this.interaction = gesture;
                                if let Some((local, size)) =
                                    local_cursor(this.canvas_bounds.get(), event.position)
                                {
                                    apply_drag(this, local, size, cx);
                                }
                            }
                        }
                    }
                    Gesture::Drag { .. } => {
                        if let Some((local, size)) =
                            local_cursor(this.canvas_bounds.get(), event.position)
                        {
                            apply_drag(this, local, size, cx);
                        }
                    }
                    Gesture::Resize { .. } => {
                        if let Some((local, size)) =
                            local_cursor(this.canvas_bounds.get(), event.position)
                        {
                            apply_corner_drag(this, local, size, cx);
                        }
                    }
                    Gesture::None => update_hover(this, event.position, cx),
                }
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _window, cx| {
                    let gesture = std::mem::replace(&mut this.interaction, Gesture::None);
                    let Some((local, size)) =
                        local_cursor(this.canvas_bounds.get(), event.position)
                    else {
                        cx.notify();
                        return;
                    };
                    match gesture {
                        Gesture::Press {
                            start, click_count, ..
                        } => {
                            if pixels_between(event.position, start) > CLICK_SLOP {
                                cx.notify();
                                return;
                            }
                            if click_count >= 2 {
                                let picked = pick_panel_hit(
                                    this.state.engine.panels(),
                                    &this.state.camera,
                                    size,
                                    local,
                                )
                                .map(|hit| hit.index);
                                if let Some(index) = picked {
                                    this.state.select_only(index);
                                } else {
                                    this.state.clear_selection();
                                }
                                this.hover = picked;
                                if picked.is_some() {
                                    this.open_settings();
                                }
                            } else if this.state.arming_add_panel {
                                let room = this.state.engine.project().room;
                                let view = this.state.engine.view();
                                if let Some((origin, dir)) =
                                    this.state.camera.unproject(local, size)
                                {
                                    if let Some((surface, hit)) =
                                        pick_surface(origin, dir, &room, view, &this.state.camera)
                                    {
                                        this.add_panel_at(surface, hit);
                                    }
                                }
                            } else {
                                let picked = pick_panel_hit(
                                    this.state.engine.panels(),
                                    &this.state.camera,
                                    size,
                                    local,
                                )
                                .map(|hit| hit.index);
                                if event.modifiers.shift {
                                    if let Some(index) = picked {
                                        this.state.toggle_selection(index);
                                    }
                                } else if let Some(index) = picked {
                                    this.state.select_only(index);
                                } else {
                                    this.state.clear_selection();
                                }
                                this.hover = picked;
                            }
                        }
                        Gesture::Drag { .. } => {
                            this.hover = pick_panel_hit(
                                this.state.engine.panels(),
                                &this.state.camera,
                                size,
                                local,
                            )
                            .map(|hit| hit.index);
                            this.refresh_conflicts();
                        }
                        Gesture::Resize { .. } => {
                            this.refresh_conflicts();
                        }
                        _ => {}
                    }
                    cx.notify();
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Middle,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                    if matches!(this.interaction, Gesture::Pan { .. }) {
                        this.interaction = Gesture::None;
                        cx.notify();
                    }
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                let Some((local, size)) = local_cursor(this.canvas_bounds.get(), event.position)
                else {
                    return;
                };
                let step = match event.delta {
                    ScrollDelta::Pixels(delta) => delta.y.as_f32() as f64,
                    ScrollDelta::Lines(lines) => lines.y as f64 * 40.0,
                };
                if step == 0.0 {
                    return;
                }
                let factor = (-step * 0.0015).exp().clamp(0.5, 2.0);
                let anchor = zoom_anchor(&this.state, local, size);
                this.cancel_view_animation();
                this.state.camera.zoom_at(factor, anchor);
                cx.notify();
            }))
            .child(
                canvas_element(
                    move |bounds: Bounds<Pixels>,
                          window: &mut gpui::Window,
                          _app: &mut gpui::App| {
                        let changed = paint_bounds.get() != Some(bounds);
                        paint_bounds.set(Some(bounds));
                        if changed {
                            // One extra frame so the first real layout can fit the
                            // camera; a resize only schedules the redraw, the user's
                            // zoom is preserved.
                            window.request_animation_frame();
                        }
                        bounds
                    },
                    move |bounds: Bounds<Pixels>,
                          _prepaint: Bounds<Pixels>,
                          window: &mut gpui::Window,
                          _app: &mut gpui::App| {
                        paint_scene(&scene, &camera, &handles, bounds, window);
                    },
                )
                // A canvas has no intrinsic size: without this it lays out
                // 0 px tall, every projected point collapses onto y = 0 and
                // the viewport looks black.
                .size_full(),
            )
            .when(state.arming_add_panel, |el| {
                el.border_2().border_color(rgb(highlight))
            })
    }
}

/// The viewport size the camera uses.
fn viewport_size(bounds: Option<Bounds<Pixels>>) -> (f64, f64) {
    match bounds {
        Some(bounds) => (
            bounds.size.width.as_f32() as f64,
            bounds.size.height.as_f32() as f64,
        ),
        None => (
            crate::scene::camera::VIEWPORT.0,
            crate::scene::camera::VIEWPORT.1,
        ),
    }
}

/// The cursor in canvas-local pixels and the canvas size, when the pointer is
/// over the canvas.
fn local_cursor(
    bounds: Option<Bounds<Pixels>>,
    position: Point<Pixels>,
) -> Option<((f64, f64), (f64, f64))> {
    let bounds = bounds?;
    let size = (
        bounds.size.width.as_f32() as f64,
        bounds.size.height.as_f32() as f64,
    );
    if size.0 <= 0.0 || size.1 <= 0.0 {
        return None;
    }
    let local = (
        (position.x - bounds.origin.x).as_f32() as f64,
        (position.y - bounds.origin.y).as_f32() as f64,
    );
    if local.0 < 0.0 || local.1 < 0.0 || local.0 > size.0 || local.1 > size.1 {
        return None;
    }
    Some((local, size))
}

fn pixels_between(a: Point<Pixels>, b: Point<Pixels>) -> f64 {
    let dx = (a.x - b.x).as_f32() as f64;
    let dy = (a.y - b.y).as_f32() as f64;
    (dx * dx + dy * dy).sqrt()
}

/// The world point under the cursor: a panel or the room surface behind it.
fn zoom_anchor(state: &AppState, local: (f64, f64), size: (f64, f64)) -> Option<Vec3> {
    if let Some(hit) = pick_panel_hit(state.engine.panels(), &state.camera, size, local) {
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
    state: &AppState,
    index: usize,
    press_local: (f64, f64),
    size: (f64, f64),
) -> Option<Gesture> {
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
    Some(Gesture::Drag {
        index,
        anchor_panel: panel,
        anchor_hit: origin + dir * t,
    })
}

/// Applies the current drag to the panel: the pointer ray crosses the drag
/// plane, and the panel moves by the in-plane part of that hit delta.
fn apply_drag(
    this: &mut RootView,
    local: (f64, f64),
    size: (f64, f64),
    cx: &mut Context<RootView>,
) {
    let Gesture::Drag {
        index,
        anchor_panel,
        anchor_hit,
    } = this.interaction.clone()
    else {
        return;
    };
    let camera = this.state.camera;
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
    let position = move_on_plane(
        &anchor_panel,
        index,
        this.state.engine.panels(),
        &this.state.engine.project().room,
        delta,
        this.state.engine.collision_mode(),
        this.state.shift_held,
    );
    let mut panel = anchor_panel;
    panel.position = position;
    this.state
        .engine
        .replace_panel(index, panel, EditKind::Move);
    this.refresh_conflicts();
    this.hover = Some(index);
    cx.notify();
}

/// The corner handle under the pointer, if any.
fn resize_handle_at(state: &AppState, local: (f64, f64), size: (f64, f64)) -> Option<ResizeHandle> {
    let index = state.selected?;
    let panel = state.engine.panel(index)?;
    ResizeHandle::for_panel(panel, &state.camera)
        .into_iter()
        .find(|handle| {
            let Some((x, y)) = state.camera.project(handle.position, size) else {
                return false;
            };
            ((x - local.0).powi(2) + (y - local.1).powi(2)).sqrt() <= HANDLE_HIT_RADIUS
        })
}

/// Applies a corner-handle drag: the pointer ray crosses the camera-facing
/// face's plane, and the dragged corner follows that hit point.
fn apply_corner_drag(
    this: &mut RootView,
    local: (f64, f64),
    size: (f64, f64),
    cx: &mut Context<RootView>,
) {
    let Gesture::Resize {
        index,
        anchor_panel,
        handle,
    } = this.interaction.clone()
    else {
        return;
    };
    if this.state.selected != Some(index) {
        return;
    }
    let Some((origin, dir)) = this.state.camera.unproject(local, size) else {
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
    if this.apply_corner_resize(&anchor_panel, &handle, target) {
        this.hover = Some(index);
        cx.notify();
    }
}

/// Re-picks the panel under the pointer for the hover highlight.
fn update_hover(this: &mut RootView, position: Point<Pixels>, cx: &mut Context<RootView>) {
    let Some((local, size)) = local_cursor(this.canvas_bounds.get(), position) else {
        return;
    };
    let hovered = pick_panel_hit(this.state.engine.panels(), &this.state.camera, size, local)
        .map(|hit| hit.index);
    if hovered != this.hover {
        this.hover = hovered;
        cx.notify();
    }
}

/// Paints the scene description into the canvas: every quad becomes a
/// filled path, every line a stroked path. Polygons are clipped against the
/// camera's near plane first, so a wall or panel crossing the camera does
/// not vanish and the camera may stand inside the room.
fn paint_scene(
    scene: &SceneDescription,
    camera: &Camera,
    handles: &[ResizeHandle],
    bounds: Bounds<Pixels>,
    window: &mut gpui::Window,
) {
    let size = (
        bounds.size.width.as_f32() as f64,
        bounds.size.height.as_f32() as f64,
    );
    let origin = (
        bounds.origin.x.as_f32() as f64,
        bounds.origin.y.as_f32() as f64,
    );
    for primitive in &scene.primitives {
        match primitive {
            ScenePrimitive::Quad { corners, color } => {
                let clipped = camera.clip_polygon_near(corners);
                if clipped.len() < 3 {
                    continue;
                }
                let mut points = Vec::with_capacity(clipped.len());
                let mut all_visible = true;
                for corner in &clipped {
                    match camera.project(*corner, size) {
                        Some(screen) => points.push(point(
                            px((origin.0 + screen.0) as f32),
                            px((origin.1 + screen.1) as f32),
                        )),
                        None => {
                            all_visible = false;
                            break;
                        }
                    }
                }
                if !all_visible {
                    continue;
                }
                let mut builder = PathBuilder::fill();
                builder.add_polygon(&points, true);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, rgba(rgba_color(color)));
                }
            }
            ScenePrimitive::Line {
                from,
                to,
                color,
                width,
            } => {
                let clipped = camera.clip_polygon_near(&[*from, *to]);
                if clipped.len() != 2 {
                    continue;
                }
                let (Some(a), Some(b)) = (
                    camera.project(clipped[0], size),
                    camera.project(clipped[1], size),
                ) else {
                    continue;
                };
                let mut builder = PathBuilder::stroke(px(*width));
                builder.move_to(point(
                    px((origin.0 + a.0) as f32),
                    px((origin.1 + a.1) as f32),
                ));
                builder.line_to(point(
                    px((origin.0 + b.0) as f32),
                    px((origin.1 + b.1) as f32),
                ));
                if let Ok(path) = builder.build() {
                    window.paint_path(path, rgba(rgba_color(color)));
                }
            }
        }
    }
    paint_handles(handles, camera, size, origin, window);
}

/// Paints the corner resize handles as white squares with a black outline,
/// after the scene, so they are never hidden by a panel.
fn paint_handles(
    handles: &[ResizeHandle],
    camera: &Camera,
    size: (f64, f64),
    origin: (f64, f64),
    window: &mut gpui::Window,
) {
    let half = HANDLE_SIZE / 2.0;
    for handle in handles {
        let Some((x, y)) = camera.project(handle.position, size) else {
            continue;
        };
        let (x, y) = (origin.0 + x, origin.1 + y);
        let corners = [
            point(px((x - half) as f32), px((y - half) as f32)),
            point(px((x + half) as f32), px((y - half) as f32)),
            point(px((x + half) as f32), px((y + half) as f32)),
            point(px((x - half) as f32), px((y + half) as f32)),
        ];
        let mut fill = PathBuilder::fill();
        fill.add_polygon(&corners, true);
        if let Ok(path) = fill.build() {
            window.paint_path(path, rgba(rgba_color(&crate::theme::scene::HANDLE_FILL)));
        }
        let mut outline = PathBuilder::stroke(px(1.5));
        outline.add_polygon(&corners, true);
        if let Ok(path) = outline.build() {
            window.paint_path(path, rgba(rgba_color(&crate::theme::scene::HANDLE_EDGE)));
        }
    }
}

/// Packs an [f32; 4] RGBA color into gpui's 0xRRGGBBAA form.
fn rgba_color(color: &[f32; 4]) -> u32 {
    let r = (color[0].clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (color[1].clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (color[2].clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (color[3].clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 24) | (g << 16) | (b << 8) | a
}
