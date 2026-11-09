use crate::app::AppState;
use crate::app::root::RootView;
use crate::document::View;
use gpui::{ClickEvent, Context, Div, Stateful, StatefulInteractiveElement, div, prelude::*, rgb, Styled};

/// The toolbar: Add Panel, delete, movement commands, view commands, the
/// collision-mode label, save, and fullscreen.
pub struct Toolbar;

impl Toolbar {
    /// Renders the toolbar row from the app state.
    pub fn new(state: &AppState, cx: &Context<RootView>) -> Div {
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .px_2()
            .py_1()
            .gap_1()
            .bg(rgb(0x1e2228))
            .text_color(rgb(0xd8dde2));

        // Add Panel: toggles the armed placement.
        row = row.child(
            button(
                "Add Panel",
                state.arming_add_panel,
                cx.listener(|this, _event, _window, _cx| {
                    this.state.arming_add_panel = !this.state.arming_add_panel;
                }),
            ),
        );

        // Delete: enabled when a panel is selected (wired to
        // delete_selected by the movement-controls task).
        row = row.child(disabled_button("Delete"));

        // Movement: six world-aligned commands, labels adapting to the view.
        // Wired to the room-axis movement commands by the movement task.
        for label in movement_labels(state) {
            row = row.child(disabled_button(label));
        }

        // View commands.
        for (label, view) in [
            ("Perspective", View::Perspective),
            ("Front", View::Front),
            ("Rear", View::Rear),
            ("Top", View::Top),
            ("Bottom", View::Bottom),
        ] {
            let active = state.engine.view() == view;
            row = row.child(
                button(
                    label,
                    active,
                    cx.listener(move |this, _event, _window, _cx| {
                        this.state.engine.set_view(view);
                    }),
                ),
            );
        }
        row = row.child(
            button(
                "Fit Room",
                false,
                cx.listener(|this, _event, window, _cx| {
                    let size = window.viewport_size();
                    this.state
                        .camera
                        .fit_room(&this.state.engine.project().room, (size.width.into(), size.height.into()));
                }),
            ),
        );

        // The active collision mode, always visible.
        row = row.child(
            div()
                .px_2()
                .child(format!("Mode: {}", crate::app::status_line::mode_label(state.engine.collision_mode()))),
        );

        // Save: wired by the save/recovery task.
        row = row.child(disabled_button("Save"));

        // Fullscreen: hides the surrounding interface; Escape restores it.
        row = row.child(
            button(
                "Fullscreen",
                state.fullscreen,
                cx.listener(|this, _event, _window, _cx| {
                    this.state.fullscreen = !this.state.fullscreen;
                }),
            ),
        );
        row
    }
}

/// The movement buttons' labels for the current view. The labels adapt to
/// the view while the actions stay world-aligned (the mapping lands with
/// the movement task).
fn movement_labels(state: &AppState) -> [&'static str; 6] {
    match state.engine.view() {
        View::Top => ["Back", "Forward", "Left", "Right", "Up", "Down"],
        View::Bottom => ["Forward", "Back", "Left", "Right", "Up", "Down"],
        _ => ["Forward", "Back", "Left", "Right", "Up", "Down"],
    }
}

/// A toolbar button: a clickable styled div (this GPUI snapshot has no
/// dedicated button element). `active` highlights the toggled state.
fn button(
    label: &str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let (bg, fg) = if active {
        (rgb(0x3d4450), rgb(0xffd75f))
    } else {
        (rgb(0x2a2f38), rgb(0xd8dde2))
    };
    div()
        .id(label.to_string())
        .px_2()
        .py_0p5()
        .bg(bg)
        .text_color(fg)
        .rounded_sm()
        .cursor_pointer()
        .on_click(on_click)
        .child(label.to_string())
}

/// A button whose command is wired by a later task: dimmed, inert.
fn disabled_button(label: &str) -> Div {
    div()
        .px_2()
        .py_0p5()
        .bg(rgb(0x23272e))
        .text_color(rgb(0x6a727c))
        .rounded_sm()
        .child(label.to_string())
}
