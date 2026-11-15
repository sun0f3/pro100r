//! The startup screen: the application's landing page before a project is
//! open.
//!
//! The screen offers the two ways into the application — create a project with
//! a name and a room, or open a saved one — plus the last project for a
//! one-click continue. Once a project is open the screen hands the window to
//! [`RootView`]; File > New hands it back.

use egui::{Context, RichText};
use pro100r_core::document::{CollisionMode, Project, Room, View};
use pro100r_core::io::storage::{self, RecentProject};
use pro100r_core::theme::{Theme, Tokens};
use pro100r_engine::Engine;

use crate::app::shell::RootView;
use crate::ui_kit::{self, widgets};

/// The screen the startup view shows before a project is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartupScreen {
    /// Choose between creating a new project and opening a saved one.
    #[default]
    Choice,
    /// Choose the new project's name and room dimensions.
    Create,
    /// Pick one of the saved project files.
    Open,
}

/// The new-project form's pending values, kept as typed text so a field can be
/// edited freely and validated on submit.
#[derive(Clone, Debug)]
struct PendingRoom {
    name: String,
    width: String,
    depth: String,
    height: String,
}

impl Default for PendingRoom {
    fn default() -> Self {
        Self {
            name: String::new(),
            width: "4000".into(),
            depth: "3000".into(),
            height: "2500".into(),
        }
    }
}

/// The application's root view: the startup screen until a project is opened,
/// then the editor.
pub struct StartupView {
    /// `None` until a project is created or opened.
    editor: Option<RootView>,
    /// The pending values for the new-project form.
    pending: PendingRoom,
    /// A readable error from the last rejected action.
    error: Option<String>,
    /// Which startup screen is showing.
    screen: StartupScreen,
}

impl StartupView {
    pub fn new() -> Self {
        Self::with_theme(Theme::Dark)
    }

    /// A startup view with `theme` installed. The binary passes the theme it
    /// read from the settings file; tests and previews get the default.
    pub fn with_theme(theme: Theme) -> Self {
        Theme::install(theme);
        Self {
            editor: None,
            pending: PendingRoom::default(),
            error: None,
            screen: StartupScreen::Choice,
        }
    }

    /// The startup screen currently showing, or the last one chosen while the
    /// editor is open.
    pub fn screen(&self) -> StartupScreen {
        self.screen
    }

    /// The open editor, if a project has been created or opened.
    pub fn editor(&self) -> Option<&RootView> {
        self.editor.as_ref()
    }

    /// The open editor, mutably.
    pub fn editor_mut(&mut self) -> Option<&mut RootView> {
        self.editor.as_mut()
    }

    /// Shows the new-project form.
    pub fn show_create(&mut self) {
        self.screen = StartupScreen::Create;
        self.error = None;
    }

    /// Shows the saved-project list.
    pub fn show_open(&mut self) {
        self.screen = StartupScreen::Open;
        self.error = None;
    }

    /// Returns to the create/open choice.
    pub fn show_choice(&mut self) {
        self.screen = StartupScreen::Choice;
        self.error = None;
    }

    /// Creates the project; on success opens the editor.
    pub fn create_project(&mut self, name: &str, width: f64, depth: f64, height: f64) {
        match Room::new(width, depth, height) {
            Ok(room) => {
                let mut engine = Engine::new(Project::new(name, room));
                engine.set_view(View::Perspective);
                engine.set_collision_mode(CollisionMode::Basic);
                self.editor = Some(RootView::new(engine));
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Недопустимые размеры комнаты: {error:?}"));
            }
        }
    }

    /// Loads a project file into the editor. The undo history starts empty.
    pub fn open_project(&mut self, path: &std::path::Path) {
        match storage::load(path) {
            Ok((project, view, mode)) => {
                let mut engine = Engine::new(project);
                engine.set_view(view);
                engine.set_collision_mode(mode);
                self.editor = Some(RootView::new(engine));
                self.error = None;
            }
            Err(error) => {
                self.error = Some(format!("Не удалось открыть проект: {error:?}"));
            }
        }
    }

    /// Paints one frame: the editor when a project is open, the startup screen
    /// otherwise.
    pub fn ui(&mut self, ctx: &Context) {
        ui_kit::style::apply(ctx);
        if let Some(mut editor) = self.editor.take() {
            if editor.take_new_project_request() {
                self.show_create();
                return;
            }
            editor.ui(ctx);
            self.editor = Some(editor);
            return;
        }
        self.render_startup(ctx);
    }

    /// The startup screen: the create/open choice, the new-project form, or
    /// the saved-project list.
    fn render_startup(&mut self, ctx: &Context) {
        let tokens = Tokens::get();
        let mut action = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(ui_kit::rgb(tokens.panel)))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(tokens.space_6 * 4.0);
                    ui.label(
                        RichText::new("pro100r")
                            .size(tokens.font_title * 2.0)
                            .color(ui_kit::ink()),
                    );
                    ui.label(
                        RichText::new("Мебельный 3D-редактор")
                            .size(tokens.font_body)
                            .color(ui_kit::ink_dim()),
                    );
                    ui.add_space(tokens.space_6);
                    if let Some(error) = &self.error {
                        ui.label(RichText::new(error).color(ui_kit::warning()));
                        ui.add_space(tokens.space_1);
                    }
                    match self.screen {
                        StartupScreen::Choice => self.choice(ui, &mut action),
                        StartupScreen::Create => self.create_form(ui, &mut action),
                        StartupScreen::Open => self.open_list(ui, &mut action),
                    }
                });
            });
        self.apply(action);
    }

    /// The two top-level choices: create a new project or open a saved one.
    fn choice(&self, ui: &mut egui::Ui, action: &mut Option<StartupAction>) {
        ui.vertical_centered(|ui| {
            if widgets::button(ui, "startup-create", "Создать новый проект", true, false).clicked()
            {
                *action = Some(StartupAction::ShowCreate);
            }
            if widgets::button(ui, "startup-open", "Открыть проект", true, false).clicked()
            {
                *action = Some(StartupAction::ShowOpen);
            }
            if let Some(last) = storage::list_recent(1).first() {
                if widgets::button(ui, "continue", "Продолжить последний проект", true, false)
                    .clicked()
                {
                    *action = Some(StartupAction::Open(last.path.clone()));
                }
            }
        });
    }

    /// The new-project form: name, room dimensions and a create button.
    fn create_form(&mut self, ui: &mut egui::Ui, action: &mut Option<StartupAction>) {
        let tokens = Tokens::get();
        ui.vertical_centered(|ui| {
            widgets::body(ui, "Новый проект");
            ui.add_space(tokens.space_2);
            ui.horizontal(|ui| {
                ui.add_sized([110.0, 22.0], egui::Label::new("Название"));
                widgets::text_field(ui, "project-name", &mut self.pending.name, true, 260.0);
            });
            room_row(ui, "room-width", "Ширина", &mut self.pending.width);
            room_row(ui, "room-depth", "Глубина", &mut self.pending.depth);
            room_row(ui, "room-height", "Высота", &mut self.pending.height);
            ui.add_space(tokens.space_2);
            ui.horizontal(|ui| {
                if widgets::button(ui, "create-back", "Назад", true, false).clicked() {
                    *action = Some(StartupAction::ShowChoice);
                }
                if widgets::button(ui, "new-project", "Создать", true, false).clicked() {
                    *action = Some(StartupAction::Create);
                }
            });
        });
    }

    /// The saved-project list.
    fn open_list(&self, ui: &mut egui::Ui, action: &mut Option<StartupAction>) {
        let projects = storage::list_projects();
        ui.vertical_centered(|ui| {
            widgets::body(ui, "Открыть проект");
            ui.add_space(Tokens::get().space_2);
            if projects.is_empty() {
                widgets::muted(ui, "Сохранённых проектов пока нет");
            }
            for (index, project) in projects.iter().enumerate() {
                let id = format!("open-project-{index}");
                if widgets::button(ui, &id, &recent_name(project), true, false).clicked() {
                    *action = Some(StartupAction::Open(project.path.clone()));
                }
            }
            ui.add_space(Tokens::get().space_2);
            if widgets::button(ui, "open-back", "Назад", true, false).clicked() {
                *action = Some(StartupAction::ShowChoice);
            }
        });
    }

    /// Applies the action the startup screen produced this frame.
    fn apply(&mut self, action: Option<StartupAction>) {
        match action {
            None => {}
            Some(StartupAction::ShowCreate) => self.show_create(),
            Some(StartupAction::ShowOpen) => self.show_open(),
            Some(StartupAction::ShowChoice) => self.show_choice(),
            Some(StartupAction::Create) => self.submit_create(),
            Some(StartupAction::Open(path)) => self.open_project(&path),
        }
    }

    /// Validates the typed form and creates the project.
    fn submit_create(&mut self) {
        let name = self.pending.name.trim().to_string();
        let name = if name.is_empty() {
            format!("Проект {}", chrono_slug())
        } else {
            name
        };
        let width = RoomDimension::parse(&self.pending.width);
        let depth = RoomDimension::parse(&self.pending.depth);
        let height = RoomDimension::parse(&self.pending.height);
        match (width, depth, height) {
            (Some(width), Some(depth), Some(height)) => {
                self.create_project(&name, width, depth, height)
            }
            _ => {
                self.error = Some("Размеры комнаты должны быть положительными числами".to_string());
            }
        }
    }
}

impl Default for StartupView {
    fn default() -> Self {
        Self::new()
    }
}

/// What the startup screen asked for this frame.
enum StartupAction {
    ShowCreate,
    ShowOpen,
    ShowChoice,
    Create,
    Open(std::path::PathBuf),
}

/// A room dimension being typed.
struct RoomDimension;

impl RoomDimension {
    /// Parses a positive millimetre value from typed text.
    fn parse(text: &str) -> Option<f64> {
        let value: f64 = text.trim().replace(',', ".").parse().ok()?;
        (value.is_finite() && value > 0.0).then_some(value)
    }
}

/// One room dimension row of the new-project form.
fn room_row(ui: &mut egui::Ui, id: &str, label: &str, value: &mut String) {
    ui.horizontal(|ui| {
        ui.add_sized([110.0, 22.0], egui::Label::new(label));
        widgets::text_field(ui, id, value, true, 120.0);
        ui.add_sized(
            [60.0, 22.0],
            egui::Label::new(
                RichText::new("mm")
                    .color(ui_kit::ink_muted())
                    .size(Tokens::get().font_small),
            ),
        );
    });
}

/// The display name of a saved project, falling back to the file stem.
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

/// A short unique suffix for generated project names.
fn chrono_slug() -> String {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{since}")
}
