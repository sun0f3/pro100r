use crate::app::root::RootView;
use crate::app::{AppState, ToolbarTab};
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
    /// Renders the toolbar's content. The Docker owns the frame — placement,
    /// height, background — so this is only the row of commands.
    pub fn render(state: &AppState, cx: &Context<RootView>) -> Div {
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .px_2()
            .gap_1()
            .text_color(rgb(Tokens::get().ink));

        // The top menubar's File menu: one dropdown with the project-file
        // commands.
        row = row.child(button(
            "File",
            state.file_menu_open,
            cx.listener(|this, _event, _window, cx| {
                this.toggle_file_menu();
                cx.notify();
            }),
        ));
        row = row.child(
            div()
                .px_1()
                .text_color(rgb(Tokens::get().ink_muted))
                .child("|"),
        );

        // Tabs. Dev holds scene settings that are not part of the normal
        // editing workflow.
        for (label, tab) in [("Main", ToolbarTab::Main), ("Dev", ToolbarTab::Dev)] {
            let active = state.toolbar_tab == tab;
            row = row.child(button(
                label,
                active,
                cx.listener(move |this, _event, _window, cx| {
                    this.set_toolbar_tab(tab);
                    cx.notify();
                }),
            ));
        }
        row = row.child(
            div()
                .px_1()
                .text_color(rgb(Tokens::get().ink_muted))
                .child("|"),
        );

        if state.toolbar_tab == ToolbarTab::Dev {
            let shadows = if state.show_shadows {
                "Shadows: On"
            } else {
                "Shadows: Off"
            };
            row = row.child(button(
                shadows,
                state.show_shadows,
                cx.listener(|this, _event, _window, cx| {
                    this.toggle_shadows();
                    cx.notify();
                }),
            ));
            row = row.child(
                div()
                    .px_2()
                    .text_color(rgb(Tokens::get().ink_dim))
                    .child("Perspective only"),
            );
            return row;
        }

        // Add Panel: toggles the armed placement.
        row = row.child(button(
            "Add Panel",
            state.arming_add_panel,
            cx.listener(|this, _event, _window, cx| {
                this.state.arming_add_panel = !this.state.arming_add_panel;
                cx.notify();
            }),
        ));

        // Delete: enabled when a panel is selected.
        let delete_enabled = state.selected.is_some();
        row = row.child(if delete_enabled {
            enabled_row(
                "Delete",
                cx.listener(|this, _event, _window, cx| {
                    this.delete_selected();
                    cx.notify();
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
                    cx.listener(move |this, _event, _window, cx| {
                        this.move_selected(direction);
                        cx.notify();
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

        // Save: writes to the project's current file.
        row = row.child(button(
            "Save",
            false,
            cx.listener(|this, _event, _window, cx| {
                let _ = this.save();
                cx.notify();
            }),
        ));

        // Fullscreen: hides the surrounding interface; Escape restores it.
        row = row.child(button(
            "Fullscreen",
            state.fullscreen,
            cx.listener(|this, _event, _window, cx| {
                this.state.fullscreen = !this.state.fullscreen;
                cx.notify();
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
    label: &'static str,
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
        .debug_selector(move || format!("toolbar-{label}"))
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
