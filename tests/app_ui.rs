use gpui::TestAppContext;
use pro100r::app::root::RootView;
use pro100r::document::{Project, Room};
use pro100r::engine::Engine;
use pro100r::scene::describe::{SceneDescription, ScenePrimitive};

fn engine() -> Engine {
    Engine::new(Project::new(
        "Test",
        Room::new(4000.0, 3000.0, 2500.0).unwrap(),
    ))
}

#[gpui::test]
fn the_application_paints_something() {
    let mut cx = TestAppContext::single();
    let (_view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let quads = cx.update(|window, _app| window.painted_quads());
    assert!(!quads.is_empty(), "the application must paint something");
}

#[gpui::test]
fn the_status_line_shows_the_view_and_collision_mode() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let text = view.update(cx, |v, _cx| v.status_text());
    assert!(text.contains("Perspective"), "status text was {text:?}");
    assert!(text.contains("Basic"), "status text was {text:?}");
}

/// The canvas has no intrinsic size: if it does not fill the viewport's
/// area, every projected point collapses onto one pixel line and the scene
/// renders black even though the paint callback runs.
#[gpui::test]
fn the_scene_projects_inside_a_measured_viewport() {
    let mut cx = TestAppContext::single();
    let (view, cx) = cx.add_window_view(|_w, _cx| RootView::new(engine()));
    let bounds = view
        .update(cx, |v, _cx| v.canvas_bounds.get())
        .expect("the canvas must be measured during paint");
    let size = (
        bounds.size.width.as_f32() as f64,
        bounds.size.height.as_f32() as f64,
    );
    assert!(
        size.0 > 100.0 && size.1 > 100.0,
        "the canvas must fill the viewport, not be {size:?}"
    );

    let (scene, camera) = view.update(cx, |v, _cx| {
        let scene = SceneDescription::build(
            v.state.engine.project(),
            &v.state.camera,
            v.state.selected,
            v.hover,
            &v.state.conflicts,
        );
        (scene, v.state.camera)
    });
    assert!(!scene.primitives.is_empty(), "the scene must not be empty");

    let mut span_y = (f64::MAX, f64::MIN);
    for primitive in &scene.primitives {
        let corners = match primitive {
            ScenePrimitive::Quad { corners, .. } => corners.to_vec(),
            ScenePrimitive::Line { from, to, .. } => vec![*from, *to],
        };
        for corner in corners {
            if let Some((_, y)) = camera.project(corner, size) {
                span_y.0 = span_y.0.min(y);
                span_y.1 = span_y.1.max(y);
            }
        }
    }
    assert!(
        span_y.1 - span_y.0 > 100.0,
        "the scene collapses onto one line (y span {:?}) and looks black",
        span_y
    );
}
