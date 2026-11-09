use crate::app::root::RootView;
use crate::app::AppState;
use crate::document::Panel;
use crate::engine::EditKind;
use crate::engine::movement::move_on_plane;
use crate::geometry::Vec3;
use crate::scene::camera::Camera;
use crate::scene::describe::{SceneDescription, ScenePrimitive};
use crate::scene::pick::{nearest_face, pick_surface};
use gpui::{
    Bounds, Context, Div, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta,
    ScrollEvent, canvas as canvas_element, div, prelude::*, px, point, rgb, rgba, Styled, PathBuilder,
};

/// How far the pointer may travel between press and release and still count
/// as a click rather than a drag, in pixels.
const CLICK_SLOP: f32 = 3.0;

/// A mouse gesture on the viewport, tracked between events.
#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    None,
    /// Alt/Option + left drag: orbit the camera. Takes precedence over
    /// panel dragging, even when it starts over a panel.
    Orbit { last: gpui::Point<Pixels> },
    /// Middle button drag: pan the camera.
    Pan { last: gpui::Point<Pixels> },
    /// A press on the viewport that may become a click (select/add).
    Press {
        start: gpui::Point<Pixels>,
        click_count: usize,
    },
    /// A drag of the already-selected panel: the anchor is the panel at the
    /// gesture start and the hit point on the drag plane through its centre.
    Drag {
        anchor_panel: Panel,
        anchor_hit: Vec3,
        index: usize,
    },
}

/// The 3D viewport: renders the scene description via a canvas element and
/// handles the camera gestures plus panel selection, placement, and dragging.
/// Keyboard movement is wired by the movement-controls task.
pub struct Viewport;

impl Viewport {
    /// Renders the viewport element from the app state.
    pub fn new(state: &AppState, cx: &Context<RootView>) -> Div {
        let scene = SceneDescription::build(
            state.engine.project(),
            &state.camera,
            state.selected,
            &state.conflicts,
        );
        let camera = state.camera;

        div()
            .flex_1()
            .relative()
            .bg(rgb(0x101014))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _window, _cx| {
                    if event.modifiers.alt {
                        this.interaction = Gesture::Orbit { last: event.position };
                        return;
                    }
                    this.interaction = Gesture::Press {
                        start: event.position,
                        click_count: event.click_count,
                    };
                }),
            )
            .on_mouse_down(
                gpui::MouseButton::Middle,
                cx.listener(|this, event: &MouseDownEvent, _window, _cx| {
                    this.interaction = Gesture::Pan { last: event.position };
                }),
            )
            .on_mouse_move(cx.listener(
                |this, event: &MouseMoveEvent, window, _cx| match this.interaction.clone() {
                    Gesture::Orbit { last } => {
                        let dx = (event.position.x - last.x).as_f32() as f64;
                        let dy = (event.position.y - last.y).as_f32() as f64;
                        this.interaction = Gesture::Orbit { last: event.position };
                        // Orbit sensitivity: about a degree per pixel.
                        this.state.camera.orbit(dx * 0.017, dy * 0.017);
                    }
                    Gesture::Pan { last } => {
                        let dx = (event.position.x - last.x).as_f32() as f64;
                        let dy = (event.position.y - last.y).as_f32() as f64;
                        this.interaction = Gesture::Pan { last: event.position };
                        // Pan against the drag, scaled by the room size.
                        let scale = this.state.engine.project().room.width / 1000.0;
                        this.state.camera.pan(-dx * scale, dy * scale);
                    }
                    Gesture::Drag {
                        anchor_panel,
                        anchor_hit,
                        index,
                    } => {
                        // The pointer's ray against the drag plane through the
                        // anchor hit point, parallel to the anchor's nearest
                        // face.
                        let size = window.viewport_size();
                        let viewport = (size.width.to_f64(), size.height.to_f64());
                        let Some((_, ray_dir)) = this.state.camera.unproject(
                            (event.position.x.as_f32() as f64, event.position.y.as_f32() as f64),
                            viewport,
                        ) else {
                            return;
                        };
                        let origin = this.state.camera.position();
                        let normal = nearest_face(&anchor_panel.aabb(), &this.state.camera);
                        let axis_index = normal.index();
                        let plane_coord = anchor_hit.component(axis_index);
                        let d = ray_dir.component(axis_index);
                        if d.abs() < 1e-9 {
                            return;
                        }
                        let t = (plane_coord - origin.component(axis_index)) / d;
                        if t <= 0.0 {
                            return;
                        }
                        let hit = origin + ray_dir * t;
                        let raw = hit - anchor_hit;
                        let delta = this.drag_delta(raw);
                        // Resolve the anchor panel's position with the delta;
                        // the move never changes the normal axis because the
                        // delta is structurally zero there.
                        let mut panel = anchor_panel.clone();
                        panel.position = move_on_plane(
                            &anchor_panel,
                            index,
                            this.state.engine.panels(),
                            &this.state.engine.project().room,
                            delta,
                            this.state.engine.collision_mode(),
                            this.state.shift_held,
                        );
                        this.state
                            .engine
                            .replace_panel(index, panel, EditKind::Move);
                        this.refresh_conflicts();
                    }
                    _ => {}
                },
            ))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, _cx| {
                    let gesture = this.interaction.clone();
                    this.interaction = Gesture::None;
                    match gesture {
                        Gesture::Press { start, click_count } => {
                            let moved = ((event.position.x - start.x).as_f32().powi(2)
                                + (event.position.y - start.y).as_f32().powi(2))
                                .sqrt();
                            if moved > CLICK_SLOP {
                                return; // a drag, not a click
                            }
                            if click_count >= 2 {
                                this.open_settings();
                                return;
                            }
                            if this.state.arming_add_panel {
                                // Place a panel where the ray hits a surface.
                                let size = window.viewport_size();
                                let viewport = (size.width.to_f64(), size.height.to_f64());
                                let Some((origin, dir)) = this.state.camera.unproject(
                                    (event.position.x.as_f32() as f64, event.position.y.as_f32() as f64),
                                    viewport,
                                ) else {
                                    return;
                                };
                                let room = this.state.engine.project().room;
                                if let Some((surface, hit)) =
                                    pick_surface(origin, dir, &room, this.state.engine.view(), &this.state.camera)
                                {
                                    this.add_panel_at(surface, hit);
                                }
                                return;
                            }
                            // Select the panel under the cursor, if any.
                            let size = window.viewport_size();
                            let viewport = (size.width.to_f64(), size.height.to_f64());
                            this.state.selected = pick_panel(
                                this.state.engine.panels(),
                                &this.state.camera,
                                viewport,
                                (event.position.x.as_f32() as f64, event.position.y.as_f32() as f64),
                            );
                        }
                        _ => {}
                    }
                }),
            )
            .on_mouse_up(
                gpui::MouseButton::Middle,
                cx.listener(|this, _event: &MouseUpEvent, _window, _cx| {
                    if matches!(this.interaction, Gesture::Pan { .. }) {
                        this.interaction = Gesture::None;
                    }
                }),
            )
            .on_scroll(cx.listener(|this, event: &ScrollEvent, _window, _cx| {
                // Each wheel notch scales the distance by ~10%.
                let step = match event.delta {
                    ScrollDelta::Pixels(delta) => delta.y.as_f32(),
                    ScrollDelta::Lines(lines) => lines.y,
                };
                let factor = if step < 0.0 { 0.9 } else { 1.1 };
                this.state.camera.zoom(factor);
            }))
            .child(canvas_element(
                move |bounds: Bounds<Pixels>, window: &mut gpui::Window, _app: &mut gpui::App| {
                    (bounds, window.viewport_size())
                },
                move |bounds: Bounds<Pixels>,
                      prepaint: (Bounds<Pixels>, gpui::Size<Pixels>),
                      window: &mut gpui::Window,
                      _app: &mut gpui::App| {
                    paint_scene(&scene, &camera, bounds, prepaint.1, window);
                },
            ))
            .when(state.arming_add_panel, |el| el.border_2().border_color(rgb(0xffd75f)))
    }
}

/// The panel under the window-space cursor, if any: the panel whose
/// projected box (convex hull of the projected corners) contains the point,
/// nearest to the camera.
fn pick_panel(
    panels: &[Panel],
    camera: &Camera,
    viewport: (f64, f64),
    cursor: (f64, f64),
) -> Option<usize> {
    let mut best: Option<(f64, usize)> = None;
    for (index, panel) in panels.iter().enumerate() {
        let aabb = panel.aabb();
        let mut corners = Vec::with_capacity(8);
        let mut all_visible = true;
        for corner in box_corners(&aabb) {
            match camera.project(corner, viewport) {
                Some(screen) => corners.push(screen),
                None => {
                    all_visible = false;
                    break;
                }
            }
        }
        if !all_visible || !point_in_convex_hull(cursor, &corners) {
            continue;
        }
        let distance = camera.position().sub(aabb.center()).length();
        if best.is_none() || distance < best.unwrap().0 {
            best = Some((distance, index));
        }
    }
    best.map(|(_, index)| index)
}

/// The 8 corners of an axis-aligned box.
fn box_corners(aabb: &crate::geometry::Aabb) -> [Vec3; 8] {
    let (min, max) = (aabb.min, aabb.max);
    [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(max.x, max.y, max.z),
        Vec3::new(min.x, max.y, max.z),
    ]
}

/// True when the point is inside the convex hull of the projected points.
fn point_in_convex_hull(point: (f64, f64), hull: &[(f64, f64)]) -> bool {
    if hull.len() < 3 {
        return false;
    }
    let mut sign = 0.0;
    for i in 0..hull.len() {
        let a = hull[i];
        let b = hull[(i + 1) % hull.len()];
        let cross = (b.0 - a.0) * (point.1 - a.1) - (b.1 - a.1) * (point.0 - a.0);
        if cross.abs() < 1e-9 {
            continue;
        }
        if sign == 0.0 {
            sign = cross;
        } else if sign * cross < 0.0 {
            return false;
        }
    }
    true
}

/// Paints the scene description into the canvas: every quad becomes a
/// filled path, every line a stroked path. World coordinates are projected
/// through the camera using the WINDOW viewport, so the painted pixels and
/// the event positions share one coordinate space.
fn paint_scene(
    scene: &SceneDescription,
    camera: &Camera,
    bounds: Bounds<Pixels>,
    window_size: gpui::Size<Pixels>,
    window: &mut gpui::Window,
) {
    let viewport = (window_size.width.to_f64(), window_size.height.to_f64());
    let origin = (bounds.origin.x.to_f64(), bounds.origin.y.to_f64());
    for primitive in &scene.primitives {
        match primitive {
            ScenePrimitive::Quad { corners, color } => {
                let mut points = Vec::with_capacity(4);
                let mut all_visible = true;
                for corner in corners {
                    match camera.project(*corner, viewport) {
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
                if all_visible && points.len() == 4 {
                    let mut builder = PathBuilder::fill();
                    builder.add_polygon(&points, true);
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, rgba(rgba_color(color)));
                    }
                }
            }
            ScenePrimitive::Line { from, to, color } => {
                let (Some(a), Some(b)) = (
                    camera.project(*from, viewport),
                    camera.project(*to, viewport),
                ) else {
                    continue;
                };
                let mut builder = PathBuilder::stroke(px(1.0));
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
}

/// Packs an [f32; 4] RGBA color into gpui's 0xRRGGBBAA form.
fn rgba_color(color: &[f32; 4]) -> u32 {
    let r = (color[0].clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (color[1].clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (color[2].clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (color[3].clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 24) | (g << 16) | (b << 8) | a
}
