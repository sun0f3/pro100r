//! Project-file UI: the File menu dropdown and the Save As / Open dialogs.
//!
//! The storage layer owns paths and JSON; this module only turns clicks and
//! typed names into `RootView` actions and renders the buffers.

use crate::app::root::RootView;
use crate::app::AppState;
use crate::io::storage;
use crate::theme::Tokens;
use gpui::{
    div, prelude::*, px, rgb, rgba, ClickEvent, Context, Div, Stateful, StatefulInteractiveElement,
    Styled,
};

/// One dropdown row: a label, an optional shortcut hint, and its action.
pub fn menu_item(
    id: &'static str,
    label: &'static str,
    shortcut: &'static str,
    on_click: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .justify_between()
        .px_2()
        .py_1()
        .rounded_xs()
        .cursor_pointer()
        .hover(|row| row.bg(rgb(t.raised)))
        .on_click(on_click)
        .child(label)
        .child(
            div()
                .text_color(rgb(t.ink_muted))
                .child(shortcut.to_string()),
        )
}

/// The File menu dropdown, over a full-window click catcher so a click
/// anywhere else closes it. Painted above the Dockers by the root view.
pub fn menu(cx: &Context<RootView>) -> Div {
    let t = Tokens::get();
    let catcher = div()
        .id("file-menu-catcher")
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .occlude()
        .on_click(cx.listener(|this, _event: &ClickEvent, _window, cx| {
            this.close_file_menu();
            cx.notify();
        }));
    let dropdown = div()
        .absolute()
        .top(px(Tokens::get().docker_h + 2.0))
        .left(px(8.0))
        .w_64()
        .occlude()
        .flex()
        .flex_col()
        .gap_0p5()
        .p_1()
        .bg(rgb(t.surface))
        .rounded_md()
        .text_color(rgb(t.ink))
        .child(
            div()
                .px_2()
                .py_1()
                .text_color(rgb(t.ink_muted))
                .child("File"),
        )
        .child(menu_item(
            "file-new",
            "New",
            "⌘N",
            cx.listener(|this, _event: &ClickEvent, _window, cx| {
                this.request_new(cx);
                cx.notify();
            }),
        ))
        .child(menu_item(
            "file-open",
            "Open…",
            "⌘O",
            cx.listener(|this, _event: &ClickEvent, _window, cx| {
                this.begin_open();
                cx.notify();
            }),
        ))
        .child(menu_item(
            "file-save",
            "Save",
            "⌘S",
            cx.listener(|this, _event: &ClickEvent, _window, cx| {
                let _ = this.save();
                cx.notify();
            }),
        ))
        .child(menu_item(
            "file-save-as",
            "Save As…",
            "⇧⌘S",
            cx.listener(|this, _event: &ClickEvent, _window, cx| {
                this.begin_save_as();
                cx.notify();
            }),
        ));
    div()
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .child(catcher)
        .child(dropdown)
}

/// The Save As dialog: a text field with the new project name and
/// Save/Cancel. The name is typed through the root view's key handler.
pub fn save_as_modal(state: &AppState, cx: &Context<RootView>) -> Div {
    let Some(save_as) = &state.save_as else {
        return div();
    };
    let t = Tokens::get();
    modal_overlay().child(
        div()
            .w_96()
            .bg(rgb(t.surface))
            .rounded_md()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .text_color(rgb(t.ink))
            .child(div().text_lg().child("Save As"))
            .child(div().text_color(rgb(t.ink_dim)).child("Новое имя проекта"))
            .child(
                div()
                    .id("save-as-field")
                    .debug_selector(|| "save-as-field".into())
                    .w_full()
                    .px_2()
                    .py_1()
                    .bg(rgb(t.field))
                    .rounded_xs()
                    .child(if save_as.name.is_empty() {
                        "_".to_string()
                    } else {
                        save_as.name.clone()
                    }),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .justify_end()
                    .child(dialog_button(
                        "save-as-cancel",
                        "Cancel",
                        false,
                        cx.listener(|this, _event: &ClickEvent, _window, cx| {
                            this.cancel_save_as();
                            cx.notify();
                        }),
                    ))
                    .child(dialog_button(
                        "save-as-confirm",
                        "Save",
                        true,
                        cx.listener(|this, _event: &ClickEvent, _window, cx| {
                            let _ = this.confirm_save_as();
                            cx.notify();
                        }),
                    )),
            ),
    )
}

/// The Open dialog: every project file in the storage directory, newest
/// first, plus Cancel.
pub fn open_modal(cx: &Context<RootView>) -> Div {
    let t = Tokens::get();
    let projects = storage::list_projects();
    let mut list = div().flex().flex_col().gap_1().max_h(px(320.0));
    if projects.is_empty() {
        list = list.child(
            div()
                .text_color(rgb(t.ink_muted))
                .child("Сохранённых проектов пока нет"),
        );
    }
    for (index, project) in projects.iter().enumerate() {
        let path = project.path.clone();
        let label = if project.name.is_empty() {
            project
                .path
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| "Проект".into())
        } else {
            project.name.clone()
        };
        list = list.child(
            div()
                .id(format!("file-open-project-{index}"))
                .debug_selector(move || format!("file-open-project-{index}"))
                .px_2()
                .py_1()
                .rounded_xs()
                .cursor_pointer()
                .hover(|row| row.bg(rgb(t.raised)))
                .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
                    let _ = this.open_path(&path);
                    cx.notify();
                }))
                .child(label),
        );
    }
    modal_overlay().child(
        div()
            .w_112()
            .bg(rgb(t.surface))
            .rounded_md()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .text_color(rgb(t.ink))
            .child(div().text_lg().child("Open Project"))
            .child(list)
            .child(div().flex().justify_end().child(dialog_button(
                "open-cancel",
                "Cancel",
                false,
                cx.listener(|this, _event: &ClickEvent, _window, cx| {
                    this.cancel_open();
                    cx.notify();
                }),
            ))),
    )
}

/// The dimmed full-window backdrop shared by the file dialogs. It blocks the
/// editor's pointer input; Escape and the dialog's own buttons close it.
fn modal_overlay() -> Div {
    let t = Tokens::get();
    div()
        .absolute()
        .size_full()
        .top_0()
        .left_0()
        .occlude()
        .bg(rgba(t.overlay))
        .flex()
        .items_center()
        .justify_center()
}

/// A dialog button. `primary` uses the accent surface.
fn dialog_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .px_3()
        .py_1()
        .bg(if primary {
            rgb(t.accent)
        } else {
            rgb(t.accent_soft)
        })
        .rounded_sm()
        .cursor_pointer()
        .on_click(on_click)
        .child(label)
}
