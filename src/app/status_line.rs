use crate::app::AppState;
use crate::document::{CollisionMode, View};
use crate::theme::Tokens;
use gpui::{div, prelude::*, rgb, Styled};

/// The status line's label for a view.
pub fn view_label(view: View) -> &'static str {
    match view {
        View::Perspective => "Perspective",
        View::Front => "Front",
        View::Rear => "Rear",
        View::Top => "Top",
        View::Bottom => "Bottom",
    }
}

/// The status line's label for a collision mode.
pub fn mode_label(mode: CollisionMode) -> &'static str {
    match mode {
        CollisionMode::Basic => "Basic",
        CollisionMode::Advanced => "Advanced",
    }
}

/// The text the status line shows: view, mode, conflict count.
pub fn status_text(state: &AppState) -> String {
    format!(
        "{} | {} | Conflicts: {}",
        view_label(state.engine.view()),
        mode_label(state.engine.collision_mode()),
        state.conflicts.conflicting.len(),
    )
}

/// The status line: the current view, the active collision mode, and the
/// conflict count — plus any transient status message.
pub struct StatusLine;

impl StatusLine {
    /// Renders the status line from the app state.
    pub fn render(state: &AppState) -> gpui::Div {
        let t = Tokens::get();
        let mut line = div()
            .flex()
            .w_full()
            .px_2()
            .py_1()
            .bg(rgb(t.chrome))
            .text_color(rgb(t.ink_dim))
            .child(status_text(state));
        if let Some(message) = &state.status_message {
            line = line.child(
                div()
                    .ml_4()
                    .text_color(rgb(t.warning))
                    .child(message.clone()),
            );
        }
        line
    }
}
