use crate::app::status_line::{StatusLine, status_text};
use crate::app::toolbar::Toolbar;
use crate::app::viewport::{Gesture, Viewport};
use crate::app::AppState;
use crate::engine::Engine;
use crate::engine::collision::EngineConflictReport;
use crate::scene::camera::{Camera, VIEWPORT};
use gpui::{Context, Render, Window, div, prelude::*, Styled};

/// The editor root view: toolbar, 3D viewport, and status line.
pub struct RootView {
    pub state: AppState,
    /// The active mouse gesture on the viewport. Interaction bookkeeping is
    /// view-local, not part of the document state.
    pub interaction: Gesture,
    /// The viewport size the camera was last fitted to, so the camera
    /// refits when the window is resized but not on every frame.
    fitted_viewport: Option<(f64, f64)>,
}

impl RootView {
    /// A root view for the engine's project: perspective camera fitted to
    /// the room, no selection, not armed, empty conflicts.
    pub fn new(engine: Engine) -> Self {
        let camera = Camera::for_view(crate::document::View::Perspective, &engine.project().room, VIEWPORT);
        let room = engine.project().room;
        let conflicts = EngineConflictReport::build(engine.panels(), &room, engine.collision_mode());
        RootView {
            state: AppState {
                engine,
                camera,
                selected: None,
                arming_add_panel: false,
                settings: None,
                fullscreen: false,
                status_message: None,
                conflicts,
                shift_held: false,
            },
            interaction: Gesture::None,
            fitted_viewport: None,
        }
    }

    /// Recomputes the engine's conflict report.
    pub fn refresh_conflicts(&mut self) {
        self.state.conflicts = EngineConflictReport::build(
            self.state.engine.panels(),
            &self.state.engine.project().room,
            self.state.engine.collision_mode(),
        );
    }

    /// The text the status line shows.
    pub fn status_text(&self) -> String {
        status_text(&self.state)
    }

    /// Refits the camera when the viewport size changed (window resize).
    fn refit_if_resized(&mut self, window: &Window) {
        let size = window.viewport_size();
        let viewport = (size.width.to_f64(), size.height.to_f64());
        if self.fitted_viewport != Some(viewport) {
            self.state.camera.fit_room(&self.state.engine.project().room, viewport);
            self.fitted_viewport = Some(viewport);
        }
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refit_if_resized(window);
        let viewport = Viewport::new(&self.state, cx);
        if self.state.fullscreen {
            // Fullscreen hides the surrounding interface entirely.
            return div().size_full().child(viewport);
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(Toolbar::new(&self.state, cx))
            .child(viewport)
            .child(StatusLine::new(&self.state))
    }
}
