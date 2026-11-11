use crate::app::AppState;
use crate::document::{CollisionMode, Panel, View};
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

/// A millimetre value for the status line: whole millimetres when the value
/// is whole, one decimal otherwise.
fn mm(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

/// The selected panel's name and centre coordinates, in room millimetres.
pub fn panel_status_text(panel: &Panel) -> String {
    let mut text = String::new();
    if let Some(name) = &panel.name {
        text.push_str(name);
        text.push_str(" | ");
    }
    text.push_str(&format!(
        "X {} Y {} Z {}",
        mm(panel.position.x),
        mm(panel.position.y),
        mm(panel.position.z),
    ));
    text
}

/// The text the status line shows: view, mode, conflict count, and — when a
/// panel is selected — its name and centre coordinates.
pub fn status_text(state: &AppState) -> String {
    let mut text = format!(
        "{} | {} | Conflicts: {}",
        view_label(state.engine.view()),
        mode_label(state.engine.collision_mode()),
        state.conflicts.conflicting.len(),
    );
    let indices = state.selected_indices();
    if indices.len() > 1 {
        text.push_str(&format!(" | Selected: {}", indices.len()));
    }
    let primary = state.selected.or_else(|| indices.last().copied());
    if let Some(panel) = primary.and_then(|index| state.engine.panel(index)) {
        text.push_str(" | ");
        text.push_str(&panel_status_text(panel));
    }
    text
}

/// The status line: the current view, the active collision mode, and the
/// conflict count — plus any transient status message.
pub struct StatusLine;

impl StatusLine {
    /// Renders the status line's content. The Docker owns the frame —
    /// placement, height, background — so this is only the text.
    pub fn render(state: &AppState) -> gpui::Div {
        let t = Tokens::get();
        let mut line = div()
            .flex()
            .w_full()
            .px_2()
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
