use gpui::{
    div, prelude::*, rgb, ClickEvent, Context, Div, Stateful, StatefulInteractiveElement, Styled,
};

use crate::app::root::RootView;
use crate::document::{CollisionMode, Project, Room, View};
use crate::engine::Engine;
use crate::io::storage::{self, RecentProject};
use crate::theme::Tokens;

/// The application's root view: the startup form until a project is opened,
/// then the editor.
///
/// This gpui snapshot has no text-input element, so the room dimensions are
/// chosen with step buttons (±100 mm); the name is generated. The data model
/// accepts any valid name and dimensions through `new_project`.
pub struct StartupView {
    /// `None` until a project is created or opened.
    editor: Option<gpui::Entity<RootView>>,
    /// The pending room dimensions for the new-project form.
    pending: PendingRoom,
    /// A readable error from the last rejected action.
    error: Option<String>,
}

/// The new-project form's room dimensions.
#[derive(Clone, Copy, Debug)]
struct PendingRoom {
    width: f64,
    depth: f64,
    height: f64,
}

impl PendingRoom {
    fn new() -> Self {
        Self {
            width: 4000.0,
            depth: 3000.0,
            height: 2500.0,
        }
    }

    fn field(&mut self, dimension: usize, step: f64) {
        let value = match dimension {
            0 => self.width,
            1 => self.depth,
            _ => self.height,
        } + step;
        match dimension {
            0 => self.width = value,
            1 => self.depth = value,
            _ => self.height = value,
        }
    }
}

impl StartupView {
    pub fn new() -> Self {
        Self {
            editor: None,
            pending: PendingRoom::new(),
            error: None,
        }
    }

    /// Creates the project; on success opens the editor.
    fn create_project(
        &mut self,
        name: &str,
        width: f64,
        depth: f64,
        height: f64,
        cx: &mut Context<Self>,
    ) {
        match Room::new(width, depth, height) {
            Ok(room) => {
                let mut engine = Engine::new(Project::new(name, room));
                engine.set_view(View::Perspective);
                engine.set_collision_mode(CollisionMode::Basic);
                self.editor = Some(cx.new(|_| RootView::new(engine)));
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Недопустимые размеры комнаты: {error:?}"));
            }
        }
    }

    /// Loads a project file into the editor. The undo history starts empty.
    fn open_project(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        match storage::load(path) {
            Ok((project, view, mode)) => {
                let mut engine = Engine::new(project);
                engine.set_view(view);
                engine.set_collision_mode(mode);
                self.editor = Some(cx.new(|_| RootView::new(engine)));
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Не удалось открыть проект: {error:?}"));
            }
        }
    }
}

impl Default for StartupView {
    fn default() -> Self {
        Self::new()
    }
}

impl gpui::Render for StartupView {
    fn render(
        &mut self,
        _window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        if let Some(editor) = &self.editor {
            return div().size_full().child(editor.clone());
        }
        self.render_startup(cx)
    }
}

impl StartupView {
    /// The startup form: continue the last project, create a new one, or
    /// open a recent one.
    fn render_startup(&mut self, cx: &mut Context<Self>) -> Div {
        let recent = storage::list_recent(10);
        let t = Tokens::get();

        let mut column = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(rgb(t.panel))
            .text_color(rgb(t.ink))
            .child(div().text_2xl().child("pro100r"))
            .child(div().child("Мебельный 3D-редактор"));

        if let Some(error) = &self.error {
            column = column.child(div().text_color(rgb(t.warning)).child(error.clone()));
        }

        // Continue the last project.
        if let Some(last) = recent.first() {
            let path = last.path.clone();
            column = column.child(form_button(
                "continue",
                "Продолжить последний проект",
                cx.listener(move |this, _e: &ClickEvent, _w, cx| {
                    this.open_project(&path, cx);
                }),
            ));
        }

        // New project: dimension steppers and a create button. The name is
        // generated — the MVP has no text input.
        let pending = self.pending;
        let name = format!("Проект {}", chrono_slug());
        let width = pending.width;
        let depth = pending.depth;
        let height = pending.height;
        let mut form = div()
            .flex()
            .flex_col()
            .gap_2()
            .items_center()
            .child("Новый проект");
        form = form.child(dimension_steppers("Ширина", 0, pending.width, cx));
        form = form.child(dimension_steppers("Глубина", 1, pending.depth, cx));
        form = form.child(dimension_steppers("Высота", 2, pending.height, cx));
        form = form.child(form_button(
            "new-project",
            "Создать",
            cx.listener(move |this, _e: &ClickEvent, _w, cx| {
                this.create_project(&name, width, depth, height, cx);
            }),
        ));
        column = column.child(form);

        // Recent projects.
        if !recent.is_empty() {
            let mut list = div()
                .flex()
                .flex_col()
                .gap_1()
                .items_center()
                .child("Недавние проекты");
            for recent_project in &recent {
                let path = recent_project.path.clone();
                list = list.child(form_button(
                    format!("recent-{}", recent_project.path.display()),
                    &recent_name(recent_project),
                    cx.listener(move |this, _e: &ClickEvent, _w, cx| {
                        this.open_project(&path, cx);
                    }),
                ));
            }
            column = column.child(list);
        }

        div().size_full().child(column)
    }
}

/// The display name of a recent project, falling back to the file stem.
fn recent_name(recent: &RecentProject) -> String {
    if recent.name.is_empty() {
        recent
            .path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| "Проект".into())
    } else {
        recent.name.clone()
    }
}

/// A startup form button.
fn form_button(
    id: impl Into<String>,
    label: &str,
    on_click: impl Fn(&ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(id.into())
        .px_4()
        .py_2()
        .min_w_64()
        .bg(rgb(t.raised))
        .rounded_sm()
        .cursor_pointer()
        .on_click(on_click)
        .child(label.to_string())
}

/// One room dimension with ±100 mm step buttons.
fn dimension_steppers(
    label: &'static str,
    dimension: usize,
    value: f64,
    cx: &Context<StartupView>,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().w_24().child(label))
        .child(div().w_24().child(format!("{value:.0} mm")))
        .child(step_button(
            format!("down-{dimension}"),
            dimension,
            -100.0,
            cx,
        ))
        .child(step_button(format!("up-{dimension}"), dimension, 100.0, cx))
}

/// A ±step button for a pending room dimension.
fn step_button(
    id: String,
    dimension: usize,
    step: f64,
    cx: &Context<StartupView>,
) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(id)
        .px_2()
        .py_0p5()
        .bg(rgb(t.field))
        .rounded_xs()
        .cursor_pointer()
        .on_click(cx.listener(move |this, _e: &ClickEvent, _w, _cx| {
            this.pending.field(dimension, step);
        }))
        .child(if step > 0.0 {
            format!("+{step:.0}")
        } else {
            format!("{step:.0}")
        })
}

/// A short unique suffix for generated project names.
fn chrono_slug() -> String {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{since}")
}
