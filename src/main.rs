use gpui::{App, Bounds, WindowBounds, WindowOptions, prelude::*, px, size};
use pro100r::app::startup::StartupView;

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(860.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_w, cx| cx.new(|_| StartupView::new()),
        )
        .unwrap();
        cx.activate(true);
    });
}
