use gpui::{prelude::*, App, Bounds, Context, Render, Window, div, px, rgb, size};

struct Root;

impl Render for Root {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(rgb(0x1e2228))
            .child(div().text_color(rgb(0xffd75f)).child("pro100r"))
    }
}

fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1200.), px(800.)), cx);
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_w, cx| cx.new(|_| Root),
        )
        .unwrap();
        cx.activate(true);
    });
}
