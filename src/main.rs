use gpui::{App, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use pro100r::app::root::RootView;
use pro100r::document::{Project, Room};
use pro100r::engine::Engine;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(860.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_w, cx| {
                let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
                let engine = Engine::new(Project::new("Новый проект", room));
                cx.new(|_| RootView::new(engine))
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
