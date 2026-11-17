//! Opens the editor with a sample project — a development aid for looking at
//! the workbench without clicking through the startup screen.
//!
//! ```text
//! cargo run -p pro100r --example editor_preview
//! ```
//!
//! Set `PRO100R_PREVIEW` to `settings`, `menu` or `fullscreen` to open that
//! state, and `PRO100R_SHOT=<path.png>` to write one screenshot and quit — the
//! image is exactly the window's framebuffer, so it does not depend on what is
//! on top of the desktop.

use std::path::PathBuf;

use pro100r_core::collision::EngineConflictReport;
use pro100r_core::document::{Orientation, Panel, Project, Room};
use pro100r_core::geometry::Vec3;
use pro100r_core::scene::pick::ActiveSurface;
use pro100r_engine::Engine;
use pro100r_ui::app::shell::RootView;

/// The sample project: a kitchen-sized room with a few panels on the floor.
fn sample() -> RootView {
    // A preview is a developer aid: `PRO100R_THEME=light` renders the other
    // palette without touching the user's settings file.
    if std::env::var("PRO100R_THEME").as_deref() == Ok("light") {
        pro100r_core::theme::Theme::install(pro100r_core::theme::Theme::Light);
    }
    let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
    let mut root = RootView::new(Engine::new(Project::new("Кухня", room)));
    for at in [
        Vec3::new(1200.0, 900.0, 0.0),
        Vec3::new(2400.0, 900.0, 0.0),
        Vec3::new(1800.0, 2100.0, 0.0),
    ] {
        root.add_panel_at(ActiveSurface::Floor, at);
    }
    // A second panel stacked on the first: their 600 x 400 mm faces meet, so
    // the contact patch is a large horizontal rectangle, visible through the
    // top panel (contacts draw with depth Always).
    let mut top = Panel::new(Vec3::new(1400.0, 900.0, 24.0), Orientation::LengthAlongX);
    top.decor = pro100r_core::decor::WOOD;
    root.state.engine.add_panel(top);
    // A separate full panel shows the procedural wood decor away from the
    // contact overlay.
    let mut wood = Panel::new(Vec3::new(3200.0, 900.0, 8.0), Orientation::LengthAlongX);
    wood.decor = pro100r_core::decor::WOOD;
    root.state.engine.add_panel(wood);
    let room = root.state.engine.project().room;
    root.state.conflicts = EngineConflictReport::build(
        root.state.engine.panels(),
        &room,
        root.state.engine.collision_mode(),
    );
    root.state.select_only(0);
    // A visual switch for the preview: open a dialog or a menu to look at it.
    match std::env::var("PRO100R_PREVIEW").as_deref() {
        Ok("settings") => root.open_settings(),
        Ok("menu") => root.state.open_menu = Some(0),
        Ok("fullscreen") => root.toggle_fullscreen(),
        Ok("list") => root.set_mode(pro100r_ui::app::Mode::List),
        Ok("mode-menu") => root.state.mode_menu_open = true,
        Ok("cutting") => root.set_mode(pro100r_ui::app::Mode::Cutting),
        _ => {}
    }
    root
}

struct App {
    root: RootView,
    shot: Option<PathBuf>,
    frames: u32,
    requested: bool,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &eframe::egui::Context, frame: &mut eframe::Frame) {
        // Screenshot mode needs twelve frames; request them explicitly so the
        // result does not depend on window events or the machine staying awake.
        if self.shot.is_some() {
            ctx.request_repaint();
        }
        if let Some(render_state) = frame.wgpu_render_state() {
            pro100r_gpu::install(render_state);
        }
        pro100r_ui::ui_kit::style::apply(ctx);
        self.root.ui(ctx);

        let Some(shot) = &self.shot else {
            return;
        };
        self.frames += 1;
        // Let the window settle (fonts, layout, egui's area pass) before the
        // shot: the first frames are not representative.
        if self.frames == 12 && !self.requested {
            self.requested = true;
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Screenshot(Default::default()));
        }
        let screenshot = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                eframe::egui::Event::Screenshot {
                    viewport_id: _,
                    image,
                    ..
                } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = screenshot {
            let path = shot.clone();
            let width = image.width() as u32;
            let height = image.height() as u32;
            let pixels: Vec<u8> = image
                .pixels
                .iter()
                .flat_map(|pixel| pixel.to_array())
                .collect();
            match image::RgbaImage::from_raw(width, height, pixels) {
                Some(buffer) => {
                    if let Err(error) = buffer.save(&path) {
                        eprintln!("cannot write {}: {error}", path.display());
                    }
                }
                None => eprintln!("the screenshot buffer has an unexpected size"),
            }
            ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close);
        }
    }
}

fn main() -> eframe::Result {
    let shot = std::env::var("PRO100R_SHOT").ok().map(PathBuf::from);
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        depth_buffer: 0,
        multisampling: 1,
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 860.0])
            .with_title("pro100r — editor preview"),
        ..Default::default()
    };
    eframe::run_native(
        "pro100r — editor preview",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(App {
                root: sample(),
                shot: shot.clone(),
                frames: 0,
                requested: false,
            }))
        }),
    )
}
