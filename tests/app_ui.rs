use gpui::TestAppContext;
use pro100r::app::root::RootView;
use pro100r::document::{Project, Room};
use pro100r::engine::Engine;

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
