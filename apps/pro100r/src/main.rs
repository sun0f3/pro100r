//! The native desktop application: an eframe window around the egui front end.

use pro100r_ui::app::StartupView;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("pro100r"),
        ..Default::default()
    };
    eframe::run_native("pro100r", options, Box::new(|_cc| Ok(Box::new(App::new()))))
}

/// The application: the startup screen until a project is opened, then the
/// editor it hands the window to.
struct App {
    startup: StartupView,
}

impl App {
    fn new() -> Self {
        Self {
            startup: StartupView::new(),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        self.startup.ui(ctx);
    }
}
