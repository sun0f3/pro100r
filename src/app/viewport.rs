use crate::app::root::RootView;
use crate::app::AppState;
use crate::scene::camera::Camera;
use crate::scene::describe::{SceneDescription, ScenePrimitive};
use gpui::{
    Bounds, Context, Div, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollDelta,
    ScrollEvent, canvas as canvas_element, div, prelude::*, px, point, rgb, rgba, Styled, PathBuilder,
};

/// A mouse gesture on the viewport, tracked between events.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    None,
    /// Alt/Option + left drag: orbit the camera. Takes precedence over
    /// panel dragging, even when it starts over a panel.
    Orbit { last: gpui::Point<Pixels> },
    /// Middle button drag: pan the camera.
    Pan { last: gpui::Point<Pixels> },
}

/// The 3D viewport: renders the scene description via a canvas element and
/// handles the camera gestures. Panel selection, placement, and dragging
/// are wired by the panel-creation task; keyboard movement by the
/// movement-controls task.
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
                    }
                }),
            )
            .on_mouse_down(
                gpui::MouseButton::Middle,
                cx.listener(|this, event: &MouseDownEvent, _window, _cx| {
                    this.interaction = Gesture::Pan { last: event.position };
                }),
            )
            .on_mouse_move(cx.listener(
                |this, event: &MouseMoveEvent, _window, _cx| match this.interaction {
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
                    Gesture::None => {}
                },
            ))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, _cx| {
                    if matches!(this.interaction, Gesture::Orbit { .. }) {
                        this.interaction = Gesture::None;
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
                move |bounds: Bounds<Pixels>, _window, _app| bounds,
                move |bounds: Bounds<Pixels>, _prepaint: Bounds<Pixels>, window, _app| {
                    paint_scene(&scene, &camera, bounds, window);
                },
            ))
            .when(state.arming_add_panel, |el| el.border_2().border_color(rgb(0xffd75f)))
    }
}

/// Paints the scene description into the canvas: every quad becomes a
/// filled path, every line a stroked path. World coordinates are projected
/// through the camera into the canvas bounds.
fn paint_scene(
    scene: &SceneDescription,
    camera: &Camera,
    bounds: Bounds<Pixels>,
    window: &mut gpui::Window,
) {
    let viewport = (bounds.size.width.to_f64(), bounds.size.height.to_f64());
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
