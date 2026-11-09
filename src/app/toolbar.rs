use crate::app::root::RootView;
use crate::app::AppState;
use crate::document::View;
use crate::engine::movement::MoveDirection;
use crate::theme::Tokens;
use gpui::{
    div, prelude::*, rgb, ClickEvent, Context, Div, Stateful, StatefulInteractiveElement, Styled,
};

/// The toolbar: Add Panel, delete, movement commands, view commands, the
/// collision-mode label, save, and fullscreen.
pub struct Toolbar;

impl Toolbar {
    /// Renders the toolbar row from the app state.
    pub fn render(state: &AppState, cx: &Context<RootView>) -> Div {
        let t = Tokens::get();
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .px_2()
            .py_1()
            .gap_1()
            .bg(rgb(t.panel))
            .text_color(rgb(t.ink));

        // Add Panel: toggles the armed placement.
        row = row.child(button(
            "Add Panel",
            state.arming_add_panel,
            cx.listener(|this, _event, _window, _cx| {
                this.state.arming_add_panel = !this.state.arming_add_panel;
            }),
        ));

        // Delete: enabled when a panel is selected.
        let delete_enabled = state.selected.is_some();
        row = row.child(if delete_enabled {
            enabled_row(
                "Delete",
                cx.listener(|this, _event, _window, _cx| {
                    this.delete_selected();
                }),
            )
            .into_any_element()
        } else {
            disabled_row("Delete").into_any_element()
        });

        // Movement: six world-aligned commands, labels adapting to the view.
        let move_enabled = state.selected.is_some();
        for (position, label) in movement_labels(state) {
            let direction = position;
            row = row.child(if move_enabled {
                enabled_row(
                    label,
                    cx.listener(move |this, _event, _window, _cx| {
                        this.move_selected(direction);
                    }),
                )
                .into_any_element()
            } else {
                disabled_row(label).into_any_element()
            });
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
            row = row.child(button(
                label,
                active,
                cx.listener(move |this, _event, _window, cx| {
                    this.set_view(view, cx);
                }),
            ));
        }
        row = row.child(button(
            "Fit Room",
            false,
            cx.listener(|this, _event, _window, cx| {
                this.fit_room(cx);
            }),
        ));

        // The active collision mode, always visible.
        row = row.child(div().px_2().child(format!(
            "Mode: {}",
            crate::app::status_line::mode_label(state.engine.collision_mode())
        )));

        // Save: wired by the save/recovery task.
        row = row.child(disabled_button("Save"));

        // Fullscreen: hides the surrounding interface; Escape restores it.
        row = row.child(button(
            "Fullscreen",
            state.fullscreen,
            cx.listener(|this, _event, _window, _cx| {
                this.state.fullscreen = !this.state.fullscreen;
            }),
        ));
        row
    }
}

/// The movement buttons' labels for the current view, each paired with its
/// world-aligned direction. The labels adapt to the view while the actions
/// stay world-aligned.
fn movement_labels(state: &AppState) -> [(MoveDirection, &'static str); 6] {
    match state.engine.view() {
        View::Top => [
            (MoveDirection::Backward, "Back"),
            (MoveDirection::Forward, "Forward"),
            (MoveDirection::Left, "Left"),
            (MoveDirection::Right, "Right"),
            (MoveDirection::Up, "Up"),
            (MoveDirection::Down, "Down"),
        ],
        _ => [
            (MoveDirection::Forward, "Forward"),
            (MoveDirection::Backward, "Back"),
            (MoveDirection::Left, "Left"),
            (MoveDirection::Right, "Right"),
            (MoveDirection::Up, "Up"),
            (MoveDirection::Down, "Down"),
        ],
    }
}

/// A toolbar button: a clickable styled div (this GPUI snapshot has no
/// dedicated button element). `active` highlights the toggled state.
fn button(
    label: &str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let t = Tokens::get();
    let (bg, fg) = if active {
        (rgb(t.active), rgb(t.highlight))
    } else {
        (rgb(t.raised), rgb(t.ink))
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
    let t = Tokens::get();
    div()
        .px_2()
        .py_0p5()
        .bg(rgb(t.surface))
        .text_color(rgb(t.ink_muted))
        .rounded_sm()
        .child(label.to_string())
}

/// An enabled row button: same look, live handler.
fn enabled_row(
    label: &str,
    on_click: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(format!("row-{label}"))
        .px_2()
        .py_0p5()
        .bg(rgb(t.raised))
        .text_color(rgb(t.ink))
        .rounded_sm()
        .cursor_pointer()
        .on_click(on_click)
        .child(label.to_string())
}

/// A disabled row button: dimmed, inert.
fn disabled_row(label: &str) -> Div {
    disabled_button(label)
}
