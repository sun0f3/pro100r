use crate::app::docker;
use crate::app::files;
use crate::app::status_line::{status_text, StatusLine};
use crate::app::toolbar::Toolbar;
use crate::app::viewport::{Gesture, Viewport};
use crate::app::{AppState, PanelSettingsState, SaveAsState, ShellRequest, ToolbarTab};
use crate::document::{Axis, CollisionMode, Orientation, Panel, Project, Room};
use crate::engine::collision::EngineConflictReport;
use crate::engine::movement::{
    keyboard_move, move_to_limit, resize_axis, KeyboardMove, KeyboardStep, MoveDirection,
};
use crate::engine::{EditKind, Engine};
use crate::geometry::Vec3;
use crate::io::storage;
use crate::scene::camera::{ease_in_out, Camera, ViewInsets, VIEWPORT};
use crate::scene::pick::{nearest_face, ActiveSurface};
use crate::theme::Tokens;
use gpui::{
    div, prelude::*, px, rgb, Bounds, ClickEvent, Context, Div, EventEmitter, Pixels, Render,
    Stateful, StatefulInteractiveElement, Styled, Window,
};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Which faces the align commands line up: bottoms (min Z) or tops (max Z).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignSide {
    Bottom,
    Top,
}

/// A side resize handle on the selected panel's camera-facing face.
#[derive(Clone, Debug, PartialEq)]
pub struct ResizeHandle {
    /// The handle's world position: the midpoint of the face's side.
    pub position: Vec3,
    /// The camera-facing face's normal axis. The handle never resizes it.
    pub normal: Axis,
    /// The single in-plane axis this side handle resizes, with its side sign:
    /// `+1` when the handle is on the panel's max side, `-1` on its min side.
    pub axes: Vec<(Axis, f64)>,
}

impl ResizeHandle {
    /// The side handles of `panel`'s camera-facing face: one per unlocked
    /// in-plane dimension and side, at the midpoint of that side. An empty
    /// list when both in-plane dimensions are locked.
    ///
    /// Each handle resizes exactly one dimension: dragging it moves that side
    /// while the opposite side stays fixed. The face-normal axis never
    /// changes.
    pub fn for_panel(panel: &Panel, camera: &Camera) -> Vec<ResizeHandle> {
        let aabb = panel.aabb();
        let normal = nearest_face(&aabb, camera);
        let normal_index = normal.index();
        let camera_on_max =
            camera.position().component(normal_index) >= aabb.center().component(normal_index);
        let face_coord = if camera_on_max {
            aabb.max.component(normal_index)
        } else {
            aabb.min.component(normal_index)
        };
        let mut handles = Vec::new();
        for axis in normal.other_two() {
            if panel_axis_locked(panel, axis) {
                continue;
            }
            let axis_index = axis.index();
            for (at_max, sign) in [(true, 1.0), (false, -1.0)] {
                let side = if at_max {
                    aabb.max.component(axis_index)
                } else {
                    aabb.min.component(axis_index)
                };
                // The other in-plane axis stays at the face's centre, so the
                // handle sits in the middle of the side, not at a corner.
                let position = aabb
                    .center()
                    .with_component(axis_index, side)
                    .with_component(normal_index, face_coord);
                handles.push(ResizeHandle {
                    position,
                    normal,
                    axes: vec![(axis, sign)],
                });
            }
        }
        handles
    }
}

/// The editor root view: toolbar, 3D viewport, and status line.
pub struct RootView {
    pub state: AppState,
    /// The active mouse gesture on the viewport. Interaction bookkeeping is
    /// view-local, not part of the document state.
    pub interaction: Gesture,
    /// The canvas' bounds, measured during paint. Every pointer position is
    /// converted through this rect; the camera projects against its size.
    pub canvas_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The panel under the pointer, for the hover highlight.
    pub hover: Option<usize>,
    /// The camera has been fitted to the real canvas once.
    fitted: bool,
    /// The keyboard focus has been taken once, not on every frame.
    focused: bool,
    /// A view transition in flight (standard views, Home, Fit).
    view_anim: Option<ViewAnim>,
    /// The keyboard focus handle, created once on the first render.
    focus_handle: Option<gpui::FocusHandle>,
    /// The file the project was opened from or last saved to. `None` until
    /// the project is first saved: Save then writes to its default path.
    path: Option<PathBuf>,
}

impl EventEmitter<ShellRequest> for RootView {}

/// A camera transition: `from` → `to` over `duration`, eased.
#[derive(Clone, Copy)]
struct ViewAnim {
    from: Camera,
    to: Camera,
    started: Instant,
    duration: Duration,
}

impl RootView {
    /// A root view for the engine's project: perspective camera fitted to
    /// the room, no selection, not armed, empty conflicts.
    pub fn new(engine: Engine) -> Self {
        // Fitted to the test viewport for now; the first measured frame
        // fits it to the real canvas and the Docker insets. The projection
        // follows the loaded session view, so a project saved in Front opens
        // orthographic.
        let camera = Camera::for_view(engine.view(), &engine.project().room, VIEWPORT);
        let room = engine.project().room;
        let conflicts =
            EngineConflictReport::build(engine.panels(), &room, engine.collision_mode());
        RootView {
            state: AppState {
                engine,
                camera,
                selected: None,
                multi_selected: Vec::new(),
                arming_add_panel: false,
                settings: None,
                fullscreen: false,
                status_message: None,
                conflicts,
                shift_held: false,
                toolbar_tab: ToolbarTab::Main,
                show_shadows: false,
                file_menu_open: false,
                save_as: None,
                open_dialog: false,
            },
            interaction: Gesture::None,
            canvas_bounds: Rc::new(Cell::new(None)),
            hover: None,
            fitted: false,
            focused: false,
            view_anim: None,
            focus_handle: None,
            path: None,
        }
    }

    /// The file the project was opened from or last saved to.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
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

    /// Opens the settings modal for the selected panel.
    pub fn open_settings(&mut self) {
        if let Some(index) = self.state.selected {
            if let Some(panel) = self.state.engine.panel(index) {
                self.state.settings = Some(PanelSettingsState::from_panel(panel));
            }
        }
    }

    /// Applies the modal's values as a Properties command and closes the
    /// modal. A rejected edit (invalid dimension) keeps the modal open.
    pub fn confirm_settings(&mut self) {
        let Some(settings) = self.state.settings.take() else {
            return;
        };
        let Some(index) = self.state.selected else {
            return;
        };
        match settings.apply() {
            Some(panel) => {
                self.state
                    .engine
                    .replace_panel(index, panel, EditKind::Properties);
                self.refresh_conflicts();
            }
            None => {
                // Invalid edit: put the modal back so the user can retry.
                self.state.settings = Some(settings);
            }
        }
    }

    /// Closes the modal, leaving the panel unchanged.
    pub fn cancel_settings(&mut self) {
        self.state.settings = None;
    }

    /// Creates a standard panel centred at `point` on the surface, aligned
    /// parallel to the surface, snapped against the nearest wall in a
    /// corner, and marked as conflicting if it overlaps or leaves the room.
    /// Also clears `arming_add_panel` — the Add Panel button deactivates
    /// after exactly one placement.
    pub fn add_panel_at(&mut self, surface: ActiveSurface, point: Vec3) -> Option<usize> {
        // The surface's normal axis and inward normal.
        let room = self.state.engine.project().room;
        let (normal_axis, inward_sign) = match surface {
            ActiveSurface::Floor => (Axis::Z, 1.0),
            ActiveSurface::Ceiling => (Axis::Z, -1.0),
            ActiveSurface::Left => (Axis::X, 1.0),
            ActiveSurface::Right => (Axis::X, -1.0),
            ActiveSurface::Front => (Axis::Y, -1.0),
            ActiveSurface::Back => (Axis::Y, 1.0),
        };
        // The orientation whose thickness axis is the surface's normal axis,
        // so the panel lies parallel to the surface.
        let orientation = match normal_axis {
            Axis::Z => Orientation::LengthAlongX,
            Axis::Y => Orientation::LengthAlongZ,
            Axis::X => Orientation::LengthAlongYWidthAlongZ,
        };
        let mut panel = Panel::new(point, orientation);
        let thickness = panel.thickness;
        // Rest the panel ON the surface: the centre is half a thickness
        // along the inward normal from the click point.
        panel.position = point.with_component(
            normal_axis.index(),
            point.component(normal_axis.index()) + inward_sign * thickness / 2.0,
        );

        // Near a corner — within half the panel's in-plane extent of a wall —
        // align the panel flush against the nearest wall on that axis.
        let in_plane = normal_axis.other_two();
        let size = panel.aabb().size();
        let room_max = room.bounds().max;
        for axis in in_plane {
            let index = axis.index();
            let half = size.component(index) / 2.0;
            let coord = panel.position.component(index);
            let wall = room_max.component(index);
            if coord - half <= 0.0 {
                // Flush against the low wall.
                panel.position = panel.position.with_component(index, half);
            } else if wall - coord <= half {
                // Flush against the high wall.
                panel.position = panel.position.with_component(index, wall - half);
            }
        }

        // Undoable, via the engine.
        let index = self.state.engine.add_panel(panel);
        self.state.arming_add_panel = false;
        self.state.select_only(index);
        self.refresh_conflicts();
        Some(index)
    }

    /// The world-space mouse delta constrained to the two in-plane axes of
    /// the selected panel's nearest face. The normal-axis component is
    /// always zero.
    pub fn drag_delta(&self, raw: Vec3) -> Vec3 {
        let Some(index) = self.state.selected else {
            return Vec3::ZERO;
        };
        let Some(panel) = self.state.engine.panel(index) else {
            return Vec3::ZERO;
        };
        let normal = nearest_face(&panel.aabb(), &self.state.camera);
        raw.with_component(normal.index(), 0.0)
    }

    /// The toolbar movement command: acts along the room's fixed axis and
    /// continues to the limit.
    pub fn move_selected(&mut self, direction: MoveDirection) {
        let Some(index) = self.state.selected else {
            return;
        };
        let Some(panel) = self.state.engine.panel(index).cloned() else {
            return;
        };
        let (axis, sign) = direction.axis_and_sign();
        let room = self.state.engine.project().room;
        let moved = move_to_limit(
            &panel,
            index,
            self.state.engine.panels(),
            &room,
            axis,
            sign,
            self.state.engine.collision_mode(),
            self.state.shift_held,
        );
        let mut panel = panel;
        panel.position = moved;
        self.state
            .engine
            .replace_panel(index, panel, EditKind::Move);
        self.refresh_conflicts();
    }

    /// The plain arrow-key command: one millimetre in the window's screen
    /// direction (see [`Self::nudge_selected`]).
    pub fn move_selected_by(&mut self, dir: KeyboardMove) {
        self.nudge_selected(dir, KeyboardStep::FINE);
    }

    /// A keyboard nudge in the window's screen direction, scaled by `step`.
    ///
    /// This is the single keyboard movement path. Shift+arrow passes
    /// [`KeyboardStep::COARSE`] (10 mm) and Shift+Alt+arrow passes
    /// [`KeyboardStep::ToLimit`]. The direction resolves against the camera's
    /// screen basis, so the panel follows the arrow as drawn on screen in
    /// every View, including Perspective. The move is still clamped by the
    /// collision mode: Shift scales the step, it is not the pointer
    /// gesture's collision bypass (ADR-0007).
    ///
    /// A nudge that resolves to the current position records no Command, so
    /// pressing an arrow into a wall does not fill the undo history with
    /// empty edits.
    pub fn nudge_selected(&mut self, dir: KeyboardMove, step: KeyboardStep) {
        let Some(index) = self.state.selected else {
            return;
        };
        let Some(panel) = self.state.engine.panel(index).cloned() else {
            return;
        };
        let (right, up) = self.state.camera.screen_basis();
        let room = self.state.engine.project().room;
        let moved = keyboard_move(
            &panel,
            index,
            self.state.engine.panels(),
            &room,
            self.state.engine.view(),
            right,
            up,
            dir,
            step,
            self.state.engine.collision_mode(),
        );
        let mut panel = panel;
        panel.position = moved;
        self.state
            .engine
            .replace_panels(vec![(index, panel)], EditKind::Move);
        self.refresh_conflicts();
    }

    /// Toggles Basic/Advanced collision mode. NOT recorded in history.
    pub fn toggle_collision_mode(&mut self) {
        let mode = match self.state.engine.collision_mode() {
            CollisionMode::Basic => CollisionMode::Advanced,
            CollisionMode::Advanced => CollisionMode::Basic,
        };
        self.state.engine.set_collision_mode(mode);
        self.refresh_conflicts();
    }

    /// Deletes the selected (primary) panel. Undoable; no confirmation
    /// needed. Every stored index above the deleted one shifts down, so the
    /// multi-selection is remapped instead of keeping stale indices.
    pub fn delete_selected(&mut self) {
        let Some(index) = self.state.selected else {
            return;
        };
        if !self.state.engine.delete_panel(index) {
            return;
        }
        self.state.multi_selected.retain(|i| *i != index);
        for i in self.state.multi_selected.iter_mut() {
            if *i > index {
                *i -= 1;
            }
        }
        self.state.selected = self.state.multi_selected.last().copied();
        self.hover = self.hover.and_then(|hover| {
            if hover == index {
                None
            } else if hover > index {
                Some(hover - 1)
            } else {
                Some(hover)
            }
        });
        self.refresh_conflicts();
    }

    /// Undo the last edit.
    pub fn undo(&mut self) {
        if self.state.engine.undo() {
            self.refresh_conflicts();
        }
    }

    /// Redo the last undone edit.
    pub fn redo(&mut self) {
        if self.state.engine.redo() {
            self.refresh_conflicts();
        }
    }

    /// Saves the project to the file it was opened from or last saved to.
    /// A project that has never been saved gets its default path, derived
    /// from its name. Failures are reported in the status line and returned;
    /// the application keeps running.
    pub fn save(&mut self) -> Result<(), String> {
        self.state.file_menu_open = false;
        let project = self.state.engine.project();
        let view = self.state.engine.view();
        let mode = self.state.engine.collision_mode();
        let result = match &self.path {
            Some(path) => storage::save_to(path, project, view, mode).map(|()| path.clone()),
            None => storage::save(project, view, mode),
        };
        match result {
            Ok(path) => {
                self.path = Some(path);
                self.state.status_message =
                    Some(format!("Проект сохранён: {}", self.display_path()));
                Ok(())
            }
            Err(error) => {
                let message = format!("Не удалось сохранить проект: {error}");
                self.state.status_message = Some(message.clone());
                Err(message)
            }
        }
    }

    /// Saves the project under a new name, which becomes the project's name.
    /// A blank name is rejected without touching the document.
    pub fn save_as(&mut self, name: &str) -> Result<(), String> {
        self.state.file_menu_open = false;
        let name = name.trim();
        if name.is_empty() {
            let message = "Имя проекта не может быть пустым".to_string();
            self.state.status_message = Some(message.clone());
            return Err(message);
        }
        let mut project = self.state.engine.project().clone();
        project.name = name.to_string();
        let path = storage::project_path(name);
        match storage::save_to(
            &path,
            &project,
            self.state.engine.view(),
            self.state.engine.collision_mode(),
        ) {
            Ok(()) => {
                self.state.engine.set_project_name(name);
                self.path = Some(path);
                self.state.status_message = Some(format!("Проект сохранён как «{name}»"));
                Ok(())
            }
            Err(error) => {
                let message = format!("Не удалось сохранить проект: {error}");
                self.state.status_message = Some(message.clone());
                Err(message)
            }
        }
    }

    /// Loads `path` in place. The undo history starts empty; the camera is
    /// refitted on the next frame.
    pub fn open_path(&mut self, path: &Path) -> Result<(), String> {
        match storage::load(path) {
            Ok((project, view, mode)) => {
                let name = project.name.clone();
                let mut engine = Engine::new(project);
                engine.set_view(view);
                engine.set_collision_mode(mode);
                self.adopt_engine(engine);
                self.path = Some(path.to_path_buf());
                self.state.status_message = Some(format!("Открыт проект: {name}"));
                Ok(())
            }
            Err(error) => {
                let message = format!("Не удалось открыть проект: {error:?}");
                self.state.status_message = Some(message.clone());
                Err(message)
            }
        }
    }

    /// Replaces the document, resetting every piece of view state that
    /// belonged to the previous project.
    fn adopt_engine(&mut self, engine: Engine) {
        let view = engine.view();
        let room = engine.project().room;
        self.state.engine = engine;
        self.state.camera = Camera::for_view(view, &room, VIEWPORT);
        self.state.selected = None;
        self.state.multi_selected.clear();
        self.state.settings = None;
        self.state.save_as = None;
        self.state.open_dialog = false;
        self.state.file_menu_open = false;
        self.state.arming_add_panel = false;
        self.interaction = Gesture::None;
        self.hover = None;
        self.view_anim = None;
        self.fitted = false;
        self.refresh_conflicts();
    }

    /// The saved file's name, for the status line.
    fn display_path(&self) -> String {
        match &self.path {
            Some(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string()),
            None => self.state.engine.project().name.clone(),
        }
    }

    /// Opens the Save As dialog with the current name prefilled.
    pub fn begin_save_as(&mut self) {
        self.state.file_menu_open = false;
        self.state.open_dialog = false;
        self.state.save_as = Some(SaveAsState {
            name: self.state.engine.project().name.clone(),
            replace_on_type: true,
        });
    }

    /// Applies the Save As dialog. A failure keeps the dialog open so the
    /// name can be corrected.
    pub fn confirm_save_as(&mut self) -> Result<(), String> {
        let Some(name) = self.state.save_as.as_ref().map(|state| state.name.clone()) else {
            return Ok(());
        };
        let result = self.save_as(&name);
        if result.is_ok() {
            self.state.save_as = None;
        }
        result
    }

    pub fn cancel_save_as(&mut self) {
        self.state.save_as = None;
    }

    /// Opens the Open-project dialog.
    pub fn begin_open(&mut self) {
        self.state.file_menu_open = false;
        self.state.save_as = None;
        self.state.open_dialog = true;
    }

    pub fn cancel_open(&mut self) {
        self.state.open_dialog = false;
    }

    /// Asks the shell to show the startup screen's new-project form.
    pub fn request_new(&mut self, cx: &mut Context<Self>) {
        self.state.file_menu_open = false;
        cx.emit(ShellRequest::NewProject);
    }

    pub fn toggle_file_menu(&mut self) {
        self.state.file_menu_open = !self.state.file_menu_open;
    }

    pub fn close_file_menu(&mut self) {
        self.state.file_menu_open = false;
    }

    /// The screen direction of a movement key. The arrow keys and WASD are
    /// the same four directions: the arrow as drawn on screen, not the room
    /// axis (ADR-0007).
    fn screen_direction(key: &str) -> Option<KeyboardMove> {
        match key {
            "up" | "w" => Some(KeyboardMove::Up),
            "down" | "s" => Some(KeyboardMove::Down),
            "left" | "a" => Some(KeyboardMove::Left),
            "right" | "d" => Some(KeyboardMove::Right),
            _ => None,
        }
    }

    /// Applies a movement key through the modifier ladder — 1 mm bare,
    /// 10 mm with Shift, to the limit with Shift+Alt — and reports whether the
    /// key was consumed.
    ///
    /// Cmd/Ctrl combinations are not movements, so they fall through to the
    /// shortcut map. Alt without Shift is reserved and consumed silently
    /// rather than moving the panel.
    fn handle_move_key(&mut self, key: &str, modifiers: &gpui::Modifiers) -> bool {
        let Some(dir) = Self::screen_direction(key) else {
            return false;
        };
        if modifiers.control || modifiers.platform {
            return false;
        }
        let step = match (modifiers.shift, modifiers.alt) {
            (true, true) => KeyboardStep::ToLimit,
            (true, false) => KeyboardStep::COARSE,
            (false, false) => KeyboardStep::FINE,
            (false, true) => return true,
        };
        self.nudge_selected(dir, step);
        true
    }

    /// The keyboard map, applied to every key down/up on the root view.
    ///
    /// Key decision (the spec assigns D to both movement and deletion):
    /// D moves the panel RIGHT, matching the WASD convention and story 49's
    /// screen-aligned movement; deletion happens on Delete/Backspace (and
    /// the toolbar button), which keeps both stories satisfiable.
    ///
    /// Movement is keyboard-first and laddered (ADR-0007): a bare arrow or
    /// WASD key moves 1 mm in the window's screen direction, Shift makes that
    /// 10 mm, and Shift+Alt travels to the limit. Cmd/Ctrl combinations are
    /// never movements, so they still reach the shortcut arms below.
    fn on_key(&mut self, keystroke: &gpui::Keystroke, cx: &mut Context<Self>) {
        let key = keystroke.key.as_str();
        let modifiers = &keystroke.modifiers;
        // Shift tracking drives the collision bypass for the duration of a
        // pointer gesture.
        self.state.shift_held = modifiers.shift;
        // The settings dialog owns the keyboard while it is open: typed text
        // goes to the focused field and global shortcuts stay disabled, so
        // typing "d" cannot move the panel behind the dialog.
        if self.state.settings.is_some() {
            if self.handle_settings_key(keystroke) {
                cx.notify();
            }
            return;
        }
        // The file dialogs own the keyboard while they are open.
        if self.state.save_as.is_some() {
            self.handle_save_as_key(keystroke);
            cx.notify();
            return;
        }
        if self.state.open_dialog {
            if key == "escape" {
                self.cancel_open();
            }
            cx.notify();
            return;
        }
        // An open dropdown closes on Escape before the scene's Escape
        // handling sees the key.
        if self.state.file_menu_open && key == "escape" {
            self.close_file_menu();
            cx.notify();
            return;
        }
        if self.handle_move_key(key, modifiers) {
            cx.notify();
            return;
        }
        // Guarded (modified) arms come first: a plain "s" arm would swallow
        // cmd+s otherwise.
        match key {
            "z" if modifiers.platform && modifiers.shift => self.redo(),
            "z" if modifiers.platform => self.undo(),
            "s" if modifiers.platform && modifiers.shift => self.begin_save_as(),
            "s" if modifiers.platform => {
                let _ = self.save();
            }
            "n" if modifiers.platform => self.request_new(cx),
            "o" if modifiers.platform => self.begin_open(),
            "i" if !modifiers.control && !modifiers.platform => self.toggle_collision_mode(),
            "delete" | "backspace" => self.delete_selected(),
            "f11" => self.toggle_fullscreen(),
            "escape" => {
                if self.state.settings.is_some() {
                    self.cancel_settings();
                } else if !matches!(self.interaction, Gesture::None) {
                    // Cancel a pending press or a panel drag.
                    self.interaction = Gesture::None;
                } else if self.view_anim.is_some() {
                    self.cancel_view_animation();
                } else if self.state.selection_count() > 0 {
                    self.state.clear_selection();
                    self.hover = None;
                } else if self.state.fullscreen {
                    self.toggle_fullscreen();
                }
            }
            _ => {}
        }
        // Movement, deletion, undo and selection changes all alter the scene
        // and the status readout; ask for a frame explicitly.
        cx.notify();
    }

    /// Handles a key while the settings dialog is open. Returns true when the
    /// key was consumed; the dialog swallows every key so global shortcuts do
    /// not fire behind it.
    fn handle_settings_key(&mut self, keystroke: &gpui::Keystroke) -> bool {
        let key = keystroke.key.as_str();
        if key == "escape" {
            let has_focus = self
                .state
                .settings
                .as_ref()
                .is_some_and(|settings| settings.focus.is_some());
            if has_focus {
                if let Some(settings) = self.state.settings.as_mut() {
                    settings.clear_focus();
                }
            } else {
                self.state.settings = None;
            }
            return true;
        }
        if key == "enter" {
            let has_focus = self
                .state
                .settings
                .as_ref()
                .is_some_and(|settings| settings.focus.is_some());
            if has_focus {
                if let Some(settings) = self.state.settings.as_mut() {
                    settings.commit_field();
                }
            } else {
                self.confirm_settings();
            }
            return true;
        }
        let Some(settings) = self.state.settings.as_mut() else {
            return true;
        };
        if settings.focus.is_none() {
            return true;
        }
        match key {
            "backspace" | "delete" => settings.backspace(),
            "space" => settings.type_char(' '),
            _ => {
                if !keystroke.modifiers.control
                    && !keystroke.modifiers.platform
                    && !keystroke.modifiers.alt
                {
                    if let Some(text) = &keystroke.key_char {
                        for ch in text.chars() {
                            settings.type_char(ch);
                        }
                    }
                }
            }
        }
        true
    }

    /// Handles a key while the Save As dialog is open: characters build the
    /// name, Enter confirms, Escape cancels.
    fn handle_save_as_key(&mut self, keystroke: &gpui::Keystroke) {
        let key = keystroke.key.as_str();
        match key {
            "escape" => self.cancel_save_as(),
            "enter" => {
                let _ = self.confirm_save_as();
            }
            "backspace" | "delete" => {
                if let Some(save_as) = self.state.save_as.as_mut() {
                    save_as.replace_on_type = false;
                    save_as.name.pop();
                }
            }
            "space" => {
                if let Some(save_as) = self.state.save_as.as_mut() {
                    if save_as.replace_on_type {
                        save_as.name.clear();
                        save_as.replace_on_type = false;
                    }
                    save_as.name.push(' ');
                }
            }
            _ => {
                if !keystroke.modifiers.control
                    && !keystroke.modifiers.platform
                    && !keystroke.modifiers.alt
                {
                    if let Some(text) = &keystroke.key_char {
                        for ch in text.chars() {
                            if let Some(save_as) = self.state.save_as.as_mut() {
                                if save_as.replace_on_type {
                                    save_as.name.clear();
                                    save_as.replace_on_type = false;
                                }
                                save_as.name.push(ch);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Switches the Toolbar tab.
    pub fn set_toolbar_tab(&mut self, tab: ToolbarTab) {
        self.state.toolbar_tab = tab;
    }

    /// Toggles the Dev tab's shadow setting. Presentation state only.
    pub fn toggle_shadows(&mut self) {
        self.state.show_shadows = !self.state.show_shadows;
    }

    /// Toggles fullscreen mode: hides the surrounding interface. Escape
    /// restores it.
    pub fn toggle_fullscreen(&mut self) {
        self.state.fullscreen = !self.state.fullscreen;
        // The menubar is hidden in fullscreen, so its dropdown cannot stay
        // open over the scene.
        self.state.file_menu_open = false;
    }

    /// The insets the Dockers take from the Viewport. Zero in fullscreen,
    /// where the Dockers are hidden.
    fn insets(&self) -> ViewInsets {
        docker::insets(self.state.fullscreen)
    }

    /// Stops the Viewport's gesture where it is. The pointer left the
    /// Viewport without releasing the button there, so nothing else will end
    /// the gesture.
    ///
    /// This is the Viewport's own release path minus the click actions: a
    /// press that never became a click selects nothing, and a drag ends with
    /// the conflicts the last move produced.
    fn cancel_gesture(&mut self, cx: &mut Context<Self>) {
        let gesture = std::mem::replace(&mut self.interaction, Gesture::None);
        if matches!(gesture, Gesture::None) {
            return;
        }
        if matches!(gesture, Gesture::Drag { .. }) {
            self.refresh_conflicts();
        }
        cx.notify();
    }

    /// The canvas size used by the camera; falls back to the test viewport
    /// before the first paint.
    fn viewport_size(&self) -> (f64, f64) {
        match self.canvas_bounds.get() {
            Some(bounds) => (
                bounds.size.width.as_f32() as f64,
                bounds.size.height.as_f32() as f64,
            ),
            None => VIEWPORT,
        }
    }

    /// Switches to a standard view and animates the camera to it. Before
    /// this, the view buttons only changed the enum and the camera stayed
    /// where it was.
    pub fn set_view(&mut self, view: crate::document::View, cx: &mut Context<Self>) {
        self.state.engine.set_view(view);
        let to = Camera::for_view_in(
            view,
            &self.state.engine.project().room,
            self.viewport_size(),
            self.insets(),
        );
        self.animate_to(to, cx);
    }

    /// Frames the whole room from the current direction.
    pub fn fit_room(&mut self, cx: &mut Context<Self>) {
        let mut to = self.state.camera;
        to.fit_room_in(
            &self.state.engine.project().room,
            self.viewport_size(),
            self.insets(),
        );
        self.animate_to(to, cx);
    }

    /// Animates the camera to `to` over a short, eased transition.
    pub fn animate_to(&mut self, to: Camera, cx: &mut Context<Self>) {
        if !to.distance.is_finite() || to.distance <= 0.0 {
            return;
        }
        self.view_anim = Some(ViewAnim {
            from: self.state.camera,
            to,
            started: Instant::now(),
            duration: Duration::from_millis(280),
        });
        cx.notify();
    }

    /// Stops a view transition where it is (the user took over the camera).
    pub fn cancel_view_animation(&mut self) {
        self.view_anim = None;
    }

    /// Advances the view transition to the current instant.
    fn advance_animation(&mut self) {
        let Some(anim) = self.view_anim else {
            return;
        };
        let raw = anim.started.elapsed().as_secs_f64() / anim.duration.as_secs_f64();
        let t = raw.clamp(0.0, 1.0);
        self.state.camera = Camera::interpolate(&anim.from, &anim.to, ease_in_out(t));
        if t >= 1.0 {
            self.view_anim = None;
        }
    }

    /// The side handles of the selected (primary) panel. Recomputed on
    /// every call — the camera is part of the input, so orbiting rebuilds
    /// them.
    pub fn resize_handles(&self) -> Vec<ResizeHandle> {
        let Some(index) = self.state.selected else {
            return Vec::new();
        };
        let Some(panel) = self.state.engine.panel(index) else {
            return Vec::new();
        };
        ResizeHandle::for_panel(panel, &self.state.camera)
    }

    /// Resizes the selected panel along a room axis through `resize_axis`
    /// (undoable). Returns whether a resize was applied.
    pub fn apply_resize(&mut self, axis: Axis, delta: f64) -> bool {
        let Some(index) = self.state.selected else {
            return false;
        };
        let Some(panel) = self.state.engine.panel(index).cloned() else {
            return false;
        };
        let Some(resized) = resize_axis(
            &panel,
            index,
            self.state.engine.panels(),
            &self.state.engine.project().room,
            axis,
            delta,
            self.state.engine.collision_mode(),
            self.state.shift_held,
        ) else {
            return false;
        };
        self.state
            .engine
            .replace_panel(index, resized, EditKind::Resize);
        self.refresh_conflicts();
        true
    }

    /// Applies a side-handle drag to the primary selected panel. `anchor`
    /// is the panel at the start of the gesture, so every mouse move resolves
    /// from the same state instead of compounding. Only the handle's own
    /// dimension changes; the opposite side stays fixed. Undoable as one
    /// Resize command.
    pub fn apply_handle_resize(
        &mut self,
        anchor: &Panel,
        handle: &ResizeHandle,
        target: Vec3,
    ) -> bool {
        let Some(index) = self.state.selected else {
            return false;
        };
        let Some(resized) = crate::engine::movement::resize_handle(
            anchor,
            index,
            self.state.engine.panels(),
            &self.state.engine.project().room,
            handle.normal,
            &handle.axes,
            target,
            self.state.engine.collision_mode(),
            self.state.shift_held,
        ) else {
            return false;
        };
        self.state
            .engine
            .replace_panel(index, resized, EditKind::Resize);
        self.refresh_conflicts();
        true
    }

    /// Aligns every other selected panel to the primary (last selected)
    /// panel's bottom or top face along Z. One undoable command for the whole
    /// selection.
    pub fn align_selected(&mut self, side: AlignSide) -> bool {
        let Some(primary) = self.state.selected else {
            return false;
        };
        if self.state.selection_count() < 2 {
            return false;
        }
        let Some(primary_panel) = self.state.engine.panel(primary) else {
            return false;
        };
        let primary_aabb = primary_panel.aabb();
        let target = match side {
            AlignSide::Bottom => primary_aabb.min.z,
            AlignSide::Top => primary_aabb.max.z,
        };
        let mut changes = Vec::new();
        for index in self.state.selected_indices() {
            if index == primary {
                continue;
            }
            let Some(panel) = self.state.engine.panel(index) else {
                continue;
            };
            let aabb = panel.aabb();
            let delta = match side {
                AlignSide::Bottom => target - aabb.min.z,
                AlignSide::Top => target - aabb.max.z,
            };
            if delta.abs() > 1e-9 {
                let mut aligned = panel.clone();
                aligned.position.z += delta;
                changes.push((index, aligned));
            }
        }
        if changes.is_empty() {
            return false;
        }
        let changed = self.state.engine.replace_panels(changes, EditKind::Move);
        self.refresh_conflicts();
        changed
    }

    /// Creates a new project with the given name and room dimensions,
    /// replaces the engine (resetting the undo history), and refits the
    /// camera to the new room. Returns a readable message when the room
    /// dimensions are out of range.
    pub fn new_project(
        &mut self,
        name: &str,
        width: f64,
        depth: f64,
        height: f64,
        viewport: (f64, f64),
    ) -> Result<(), String> {
        let room = Room::new(width, depth, height)
            .map_err(|error| format!("Недопустимые размеры комнаты: {error:?}"))?;
        self.state.engine = Engine::new(Project::new(name, room));
        self.state.selected = None;
        self.state.arming_add_panel = false;
        self.state.settings = None;
        self.state.camera =
            Camera::for_view_in(self.state.engine.view(), &room, viewport, self.insets());
        self.fitted = true;
        self.refresh_conflicts();
        Ok(())
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Fit once, to the real canvas. Later resizes keep the user's zoom.
        if !self.fitted {
            if let Some(bounds) = self.canvas_bounds.get() {
                let size = (
                    bounds.size.width.as_f32() as f64,
                    bounds.size.height.as_f32() as f64,
                );
                self.state.camera.fit_room_in(
                    &self.state.engine.project().room,
                    size,
                    self.insets(),
                );
                self.fitted = true;
            }
        }
        self.advance_animation();
        if self.view_anim.is_some() {
            window.request_animation_frame();
        }
        let focus_handle = self
            .focus_handle
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        if !self.focused {
            window.focus(&focus_handle, cx);
            self.focused = true;
        }
        let keyboard = {
            let handle = focus_handle.clone();
            div()
                .track_focus(&handle)
                .key_context("root")
                .on_key_down(
                    cx.listener(|this, event: &gpui::KeyDownEvent, _window, cx| {
                        this.on_key(&event.keystroke, cx);
                    }),
                )
                .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _window, _cx| {
                    // Shift released: the bypass ends with the gesture.
                    this.state.shift_held = event.keystroke.modifiers.shift;
                }))
        };
        let viewport = Viewport::render(&self.state, self.hover, self.canvas_bounds.clone(), cx);
        let shell = if self.state.fullscreen {
            // Fullscreen hides the Dockers: the scene takes the whole window.
            div().size_full().child(viewport)
        } else {
            // The Viewport comes first and the Dockers after it, so the
            // Dockers paint on top of the scene and can never be covered by
            // it (ADR-0001). A release over a Docker never reaches the
            // Viewport, so the Dockers cancel whatever gesture is in flight.
            let mut shell = div()
                .size_full()
                .child(viewport)
                .child(with_gesture_cancel(
                    docker::render(docker::Edge::Top, Toolbar::render(&self.state, cx)),
                    cx,
                ))
                .child(with_gesture_cancel(
                    docker::render(docker::Edge::Bottom, StatusLine::render(&self.state)),
                    cx,
                ));
            // The align Docker floats in the top-left corner of the
            // Viewport, below the Toolbar, and only for a multi-selection.
            if self.state.selection_count() > 1 {
                shell = shell.child(with_gesture_cancel(
                    docker::floating(align_docker(cx))
                        .top(px(Tokens::get().docker_h + 8.0))
                        .left(px(8.0)),
                    cx,
                ));
            }
            shell
        };
        let shell = keyboard.size_full().child(shell);
        if self.state.settings.is_some() {
            // The settings modal overlays the scene.
            shell.child(crate::app::settings::modal(self, cx))
        } else if self.state.save_as.is_some() {
            shell.child(files::save_as_modal(&self.state, cx))
        } else if self.state.open_dialog {
            shell.child(files::open_modal(cx))
        } else if self.state.file_menu_open && !self.state.fullscreen {
            shell.child(files::menu(cx))
        } else {
            shell
        }
    }
}

/// The floating Docker shown with a multi-selection: align the other
/// selected panels to the last selected (primary) panel.
fn align_docker(cx: &Context<RootView>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w_32()
        .child(
            div()
                .text_color(rgb(Tokens::get().ink_dim))
                .child("Align panels"),
        )
        .child(align_button("Align Bottom", AlignSide::Bottom, cx))
        .child(align_button("Align Top", AlignSide::Top, cx))
}

fn align_button(label: &'static str, side: AlignSide, cx: &Context<RootView>) -> Stateful<Div> {
    let t = Tokens::get();
    div()
        .id(format!("align-{label}"))
        .px_2()
        .py_1()
        .bg(rgb(t.raised))
        .rounded_sm()
        .cursor_pointer()
        .on_click(cx.listener(move |this, _event: &ClickEvent, _window, cx| {
            if this.align_selected(side) {
                cx.notify();
            }
        }))
        .child(label)
}

/// Attaches the Viewport's gesture cancel to a Docker.
///
/// A Docker blocks the pointer, so a release over one never reaches the
/// Viewport: without this, a panel drag or a camera pan would stay stuck
/// after the user let go over the Toolbar or the Status line.
fn with_gesture_cancel(bar: Div, cx: &Context<RootView>) -> Div {
    let cancel = |bar: Div, button: gpui::MouseButton| {
        bar.on_mouse_up(
            button,
            cx.listener(|this, _event, _window, cx| this.cancel_gesture(cx)),
        )
    };
    cancel(
        cancel(bar, gpui::MouseButton::Left),
        gpui::MouseButton::Middle,
    )
}

/// Whether the panel dimension running along `axis` is locked.
fn panel_axis_locked(panel: &Panel, axis: Axis) -> bool {
    if panel.axis_for_length() == axis {
        panel.locks.length
    } else if panel.axis_for_width() == axis {
        panel.locks.width
    } else {
        panel.locks.thickness
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Axis, CollisionMode, Material, Project, Room, View};
    use crate::engine::movement::{KeyboardMove, KeyboardStep, MoveDirection};
    use crate::engine::Engine;
    use crate::geometry::Vec3;
    use crate::scene::camera::Camera;
    use crate::scene::pick::ActiveSurface;
    use crate::scene::VIEWPORT;

    fn root() -> RootView {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        RootView::new(Engine::new(Project::new("Test", room)))
    }

    #[test]
    fn adding_a_panel_uses_the_standard_size() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let p = r.state.engine.panel(index).unwrap();
        assert_eq!(p.length, 600.0);
        assert_eq!(p.width, 400.0);
        assert_eq!(p.thickness, 16.0);
        assert!(p.locks.thickness);
        assert!(!p.locks.length && !p.locks.width);
    }

    #[test]
    fn the_new_panel_is_centred_on_the_click_point() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let p = r.state.engine.panel(index).unwrap();
        // The click point is on the floor plane; the panel's centre is at the
        // click point in the two in-plane axes.
        assert_eq!(p.position.x, 1000.0);
        assert_eq!(p.position.y, 1000.0);
        // The panel rests ON the floor, so its centre is half a thickness above
        // the click point. The click point is on the surface, not at the centre.
        assert_eq!(
            p.position.z, 8.0,
            "the panel sits on the floor with half its thickness below the centre"
        );
        assert_eq!(p.aabb().min.z, 0.0, "the panel rests on the floor");
    }

    #[test]
    fn the_new_panel_is_parallel_to_the_chosen_surface() {
        let mut r = root();
        // The ceiling's normal is along Z, so a panel placed there lies flat:
        // its thickness runs along Z.
        let index = r
            .add_panel_at(ActiveSurface::Ceiling, Vec3::new(1000.0, 1000.0, 2500.0))
            .unwrap();
        let p = r.state.engine.panel(index).unwrap();
        let size = p.aabb().size();
        assert_eq!(size.z, 16.0, "the thickness runs along the surface normal");
        assert_eq!(size.x, 600.0);
        assert_eq!(size.y, 400.0);
    }

    #[test]
    fn the_add_panel_button_disarms_after_one_placement() {
        let mut r = root();
        r.state.arming_add_panel = true;
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        assert!(
            !r.state.arming_add_panel,
            "the Add Panel button must deactivate after one panel"
        );
    }

    #[test]
    fn a_panel_near_a_corner_is_aligned_to_the_far_wall() {
        let mut r = root();
        // Clicking very close to the origin corner: the panel's near edge is
        // within half its width of the X=0 wall, so it aligns flush against
        // the wall on each in-plane axis.
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(10.0, 10.0, 0.0))
            .unwrap();
        let p = r.state.engine.panel(index).unwrap();
        let b = p.aabb();
        let room = r.state.engine.project().room;
        let flush_x = b.min.x == 0.0 || b.max.x == room.width;
        let flush_y = b.min.y == 0.0 || b.max.y == room.depth;
        assert!(flush_x, "the panel must align to a wall on X, got {:?}", b);
        assert!(flush_y, "the panel must align to a wall on Y, got {:?}", b);
    }

    #[test]
    fn a_panel_in_the_middle_of_a_surface_is_not_pushed_to_a_wall() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        let p = r.state.engine.panel(index).unwrap();
        let b = p.aabb();
        assert_eq!(
            b.center().x,
            2000.0,
            "a panel away from the corners keeps its position"
        );
        assert_eq!(b.center().y, 1500.0);
    }

    #[test]
    fn a_panel_created_in_conflict_is_marked_immediately() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        // Add a second panel in the same place.
        let second = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.refresh_conflicts();
        assert!(r.state.conflicts.conflicting.contains(&index));
        assert!(r.state.conflicts.conflicting.contains(&second));
    }

    #[test]
    fn cancelling_the_settings_leaves_the_panel_unchanged() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let before = r.state.engine.panel(index).unwrap().clone();
        r.state.settings = Some(PanelSettingsState::from_panel(&before));
        r.state.settings.as_mut().unwrap().panel.length = 999.0;
        r.cancel_settings();
        let after = r.state.engine.panel(index).unwrap();
        assert_eq!(after.length, before.length);
    }

    #[test]
    fn typed_dimensions_replace_the_value_and_apply_on_confirm() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        let settings = r.state.settings.as_mut().unwrap();
        assert!(settings.focus_field(crate::app::settings::SettingsField::Length));
        for ch in "999".chars() {
            settings.type_char(ch);
        }
        assert_eq!(settings.panel.length, 999.0);
        r.confirm_settings();
        assert_eq!(r.state.engine.panel(index).unwrap().length, 999.0);
    }

    #[test]
    fn backspace_edits_the_focused_dimension() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        let settings = r.state.settings.as_mut().unwrap();
        settings.focus_field(crate::app::settings::SettingsField::Width);
        settings.backspace();
        assert_eq!(settings.panel.width, 40.0, "400 without its last digit");
        r.confirm_settings();
        assert_eq!(r.state.engine.panel(index).unwrap().width, 40.0);
    }

    #[test]
    fn a_locked_dimension_cannot_be_focused() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        let settings = r.state.settings.as_mut().unwrap();
        assert!(!settings.focus_field(crate::app::settings::SettingsField::Thickness));
        assert_eq!(settings.focus, None);
    }

    #[test]
    fn a_zero_dimension_keeps_the_dialog_open_and_the_panel_unchanged() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        let settings = r.state.settings.as_mut().unwrap();
        settings.focus_field(crate::app::settings::SettingsField::Length);
        settings.type_char('0');
        r.confirm_settings();
        assert!(
            r.state.settings.is_some(),
            "an invalid dimension must keep the modal open"
        );
        assert_eq!(r.state.engine.panel(index).unwrap().length, 600.0);
    }

    #[test]
    fn confirming_the_settings_applies_the_changes() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        r.state.settings.as_mut().unwrap().panel.length = 999.0;
        r.state.settings.as_mut().unwrap().panel.material = Material::Mdf;
        r.confirm_settings();
        let after = r.state.engine.panel(index).unwrap();
        assert_eq!(after.length, 999.0);
        assert_eq!(after.material, Material::Mdf);
    }

    #[test]
    fn a_locked_dimension_cannot_be_edited_in_the_settings() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        let s = r.state.settings.as_mut().unwrap();
        assert!(
            !s.thickness_editable(),
            "thickness is locked on a new panel"
        );
        s.panel.locks.thickness = false;
        assert!(s.thickness_editable(), "an unlocked thickness is editable");
    }

    #[test]
    fn a_typed_name_is_applied_on_confirm_and_undone() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        let settings = r.state.settings.as_mut().unwrap();
        assert!(settings.focus_field(crate::app::settings::SettingsField::Name));
        for ch in "Полка".chars() {
            settings.type_char(ch);
        }
        assert_eq!(settings.panel.name.as_deref(), Some("Полка"));
        r.confirm_settings();
        assert_eq!(
            r.state.engine.panel(index).unwrap().name.as_deref(),
            Some("Полка")
        );
        r.undo();
        assert_eq!(r.state.engine.panel(index).unwrap().name, None);
    }

    #[test]
    fn clearing_the_name_stores_none() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let mut named = r.state.engine.panel(index).unwrap().clone();
        named.name = Some("Shelf".into());
        r.state
            .engine
            .replace_panel(index, named, EditKind::Properties);
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        let settings = r.state.settings.as_mut().unwrap();
        assert!(settings.focus_field(crate::app::settings::SettingsField::Name));
        for _ in 0.."Shelf".chars().count() {
            settings.backspace();
        }
        r.confirm_settings();
        assert_eq!(r.state.engine.panel(index).unwrap().name, None);
    }

    #[test]
    fn an_unnamed_panel_shows_a_placeholder() {
        let settings = PanelSettingsState::from_panel(&crate::document::Panel::new(
            Vec3::ZERO,
            crate::document::Orientation::LengthAlongX,
        ));
        assert_eq!(
            settings.display(crate::app::settings::SettingsField::Name),
            "(no name)"
        );
    }

    #[test]
    fn a_mouse_drag_does_not_change_the_normal_axis() {
        // A floor-resting panel under the default perspective camera faces
        // the camera with its TOP face (normal along Z), so a drag moves the
        // panel across the floor — in X and Y — and never along Z.
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let delta = r.drag_delta(Vec3::new(50.0, 50.0, 50.0));
        let normal = nearest_face(
            &r.state.engine.panel(index).unwrap().aabb(),
            &r.state.camera,
        );
        assert_eq!(
            normal,
            Axis::Z,
            "the fixture must face the camera with its top face"
        );
        assert_eq!(
            delta.component(normal.index()),
            0.0,
            "the normal axis must not change"
        );
        assert_ne!(delta.x, 0.0, "the in-plane axes do change");
        assert_ne!(delta.y, 0.0, "the in-plane axes do change");
    }

    #[test]
    fn keyboard_movement_steps_one_millimetre() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let before = r.state.engine.panel(index).unwrap().position;
        r.move_selected_by(KeyboardMove::Right);
        let after = r.state.engine.panel(index).unwrap().position;
        assert!(
            (after.x - before.x - 1.0).abs() < 1e-9,
            "moved {before:?} -> {after:?}"
        );
    }

    #[test]
    fn a_shift_nudge_steps_ten_millimetres() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let before = r.state.engine.panel(index).unwrap().position;
        r.nudge_selected(KeyboardMove::Right, KeyboardStep::COARSE);
        let after = r.state.engine.panel(index).unwrap().position;
        assert!(
            (after.x - before.x - 10.0).abs() < 1e-9,
            "Shift+arrow must move 10 mm, moved {before:?} -> {after:?}"
        );
    }

    #[test]
    fn a_shift_alt_nudge_travels_to_the_limit() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.nudge_selected(KeyboardMove::Right, KeyboardStep::ToLimit);
        let p = r.state.engine.panel(index).unwrap();
        // The panel is 600 mm long along X, so flush against the 4000 mm wall
        // its centre sits at 3700.
        assert_eq!(p.position.x, 3700.0, "the panel stops flush with the wall");
    }

    #[test]
    fn a_nudge_uses_the_window_direction() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        // In the Rear view window-right is the room's -X, so the same arrow
        // must move the panel the opposite way from the Front view.
        let room = r.state.engine.project().room;
        r.state.engine.set_view(View::Rear);
        r.state.camera = Camera::for_view(View::Rear, &room, VIEWPORT);
        let before = r.state.engine.panel(index).unwrap().position;
        r.nudge_selected(KeyboardMove::Right, KeyboardStep::COARSE);
        let after = r.state.engine.panel(index).unwrap().position;
        assert_eq!(
            after.x,
            before.x - 10.0,
            "screen-right in Rear is -X, got {before:?} -> {after:?}"
        );
        // The travel to the limit follows the same window direction: it ends
        // flush with the near X wall, whose inside face is at 0, so the
        // panel's centre is at 300.
        r.nudge_selected(KeyboardMove::Right, KeyboardStep::ToLimit);
        assert_eq!(
            r.state.engine.panel(index).unwrap().position.x,
            300.0,
            "the to-limit nudge must travel in window coordinates"
        );
    }

    #[test]
    fn a_nudge_never_bypasses_the_collision_check() {
        let mut r = root();
        let first = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        // The second panel starts 10 mm to the right of the first one's max
        // X corner: a 10 mm Shift nudge would overlap it if Shift bypassed.
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1610.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(first);
        r.nudge_selected(KeyboardMove::Right, KeyboardStep::COARSE);
        let after = r.state.engine.panel(first).unwrap().position;
        assert_eq!(after.x, 1010.0, "the nudge stops flush with the neighbour");
        assert!(
            !r.state.conflicts.conflicting.contains(&first),
            "Shift+arrow must not create a conflict"
        );
    }

    #[test]
    fn a_blocked_nudge_records_no_command() {
        let mut r = root();
        // Placed flush with the far wall, so a right nudge cannot move it.
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(3700.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        r.nudge_selected(KeyboardMove::Right, KeyboardStep::COARSE);
        assert_eq!(r.state.engine.panel(index).unwrap().position.x, 3700.0);
        // The only command in history is the panel's creation: undo removes
        // the panel instead of replaying an empty move.
        r.undo();
        assert_eq!(r.state.engine.panels().len(), 0);
    }

    #[test]
    fn toolbar_movement_continues_to_the_limit() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.move_selected(MoveDirection::Right);
        let p = r.state.engine.panel(index).unwrap().position;
        assert!(
            p.x > 1000.0,
            "the panel travelled until it hit a limit, got {p:?}"
        );
    }

    #[test]
    fn toggling_the_collision_mode_does_not_enter_the_history() {
        let mut r = root();
        assert!(!r.state.engine.can_undo());
        r.toggle_collision_mode();
        assert_eq!(r.state.engine.collision_mode(), CollisionMode::Advanced);
        assert!(!r.state.engine.can_undo());
    }

    #[test]
    fn deleting_the_selected_panel_removes_it_and_undo_restores_it() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        r.delete_selected();
        assert_eq!(r.state.engine.panels().len(), 0);
        r.undo();
        assert_eq!(r.state.engine.panels().len(), 1);
    }

    #[test]
    fn undoing_a_conflicting_nudge_restores_the_position_and_clears_the_conflict() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        // 10 mm to the right of the first panel's max X corner.
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1610.0, 1000.0, 0.0))
            .unwrap();
        // Advanced mode lets the nudge overlap the neighbour on purpose.
        r.state.engine.set_collision_mode(CollisionMode::Advanced);
        r.state.selected = Some(index);
        let before = r.state.engine.panel(index).unwrap().position;
        r.nudge_selected(KeyboardMove::Right, KeyboardStep::Millimetres(20.0));
        r.refresh_conflicts();
        assert!(r.state.conflicts.conflicting.contains(&index));
        r.undo();
        r.refresh_conflicts();
        assert_eq!(r.state.engine.panel(index).unwrap().position, before);
        assert!(
            !r.state.conflicts.conflicting.contains(&index),
            "undo must clear the conflict"
        );
    }

    #[test]
    fn a_locked_dimension_has_no_resize_axis() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let handles = r.resize_handles();
        assert_eq!(handles.len(), 4, "four side handles are shown");
        assert!(
            !handles
                .iter()
                .any(|h| h.axes.iter().any(|(axis, _)| *axis == Axis::Z)),
            "the locked thickness must not be resizable"
        );
    }

    #[test]
    fn an_unlocked_dimension_produces_a_resize_axis() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let handles = r.resize_handles();
        let axes: Vec<Axis> = handles
            .iter()
            .flat_map(|h| h.axes.iter().map(|(axis, _)| *axis))
            .collect();
        assert!(axes.contains(&Axis::X), "the unlocked length is resizable");
        assert!(axes.contains(&Axis::Y), "the unlocked width is resizable");
    }

    #[test]
    fn a_face_with_both_in_plane_dimensions_locked_has_no_handles() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let mut panel = r.state.engine.panel(index).unwrap().clone();
        panel.locks.length = true;
        panel.locks.width = true;
        r.state
            .engine
            .replace_panel(index, panel, EditKind::Properties);
        assert!(r.resize_handles().is_empty());
    }

    #[test]
    fn the_resize_handles_follow_the_camera() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let before = r.resize_handles();
        // Look from below so the nearest face becomes the panel's bottom.
        r.state.camera.orbit(0.0, -3.0);
        let after = r.resize_handles();
        assert_ne!(before.len(), 0, "there must be handles to begin with");
        assert_ne!(
            before.iter().map(|h| h.position).collect::<Vec<_>>(),
            after.iter().map(|h| h.position).collect::<Vec<_>>(),
            "the handles must be rebuilt when the camera moves"
        );
    }

    #[test]
    fn a_side_handle_sits_at_the_middle_of_its_side_and_resizes_one_dimension() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let panel = r.state.engine.panel(index).unwrap().clone();
        let aabb = panel.aabb();
        let handles = r.resize_handles();
        assert_eq!(handles.len(), 4, "two sides per unlocked in-plane axis");
        for handle in &handles {
            assert_eq!(handle.axes.len(), 1, "a side handle resizes one axis");
            let (axis, sign) = handle.axes[0];
            match axis {
                Axis::X => {
                    assert_eq!(handle.position.y, aabb.center().y, "midpoint of the side");
                    assert_eq!(
                        handle.position.x,
                        if sign > 0.0 { aabb.max.x } else { aabb.min.x }
                    );
                }
                Axis::Y => {
                    assert_eq!(handle.position.x, aabb.center().x, "midpoint of the side");
                    assert_eq!(
                        handle.position.y,
                        if sign > 0.0 { aabb.max.y } else { aabb.min.y }
                    );
                }
                Axis::Z => panic!("the face normal must never be resizable"),
            }
        }

        // Drag only the +X side outward: length grows, width and Y stay put.
        let handle = handles
            .iter()
            .find(|handle| handle.axes == vec![(Axis::X, 1.0)])
            .expect("the max-X side handle")
            .clone();
        let mut target = handle.position;
        target.x += 100.0;
        assert!(r.apply_handle_resize(&panel, &handle, target));
        let resized = r.state.engine.panel(index).unwrap();
        assert_eq!(resized.length, 700.0);
        assert_eq!(resized.width, 400.0, "the other dimension must not change");
        assert_eq!(
            resized.aabb().min.x,
            aabb.min.x,
            "the opposite side stays fixed"
        );
        assert_eq!(resized.aabb().min.y, aabb.min.y);
        assert_eq!(resized.aabb().max.y, aabb.max.y);
        assert_eq!(resized.aabb().min.z, aabb.min.z);
    }

    #[test]
    fn shift_bypasses_the_collision_check_during_a_resize() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        // A neighbour immediately to the right blocks a resize in Basic mode.
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1600.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        r.apply_resize(Axis::X, 5000.0);
        let after_blocked = r.state.engine.panel(index).unwrap().length;

        // With Shift held the resize may pass the neighbour.
        r.state.shift_held = true;
        let bypassed = r.apply_resize(Axis::X, 5000.0);
        assert!(bypassed, "the shift bypass should allow the resize");
        assert!(
            r.state.engine.panel(index).unwrap().length > after_blocked,
            "the bypassed resize grew past the limit"
        );
        // The conflict persists after Shift is released.
        r.state.shift_held = false;
        r.refresh_conflicts();
        assert!(
            r.state.conflicts.conflicting.contains(&index),
            "the conflict must remain after Shift is released"
        );
    }

    #[test]
    fn resizing_keeps_the_opposite_face_fixed_and_preserves_the_orientation() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let before = r.state.engine.panel(index).unwrap().clone();
        assert!(r.apply_resize(Axis::X, 100.0));
        let after = r.state.engine.panel(index).unwrap();
        assert_eq!(
            after.orientation, before.orientation,
            "resize preserves the orientation"
        );
        assert_eq!(after.length, before.length + 100.0);
        // The min corner along X stays fixed; the panel grows toward +X.
        assert_eq!(
            after.aabb().min.x,
            before.aabb().min.x,
            "the opposite face is fixed"
        );
        assert_eq!(
            after.position.x,
            before.position.x + 50.0,
            "the centre moves by half the growth"
        );
    }

    #[test]
    fn resizing_in_basic_mode_stops_at_a_neighbour() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        // A neighbour immediately to the right.
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1600.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        r.apply_resize(Axis::X, 5000.0);
        let after = r.state.engine.panel(index).unwrap();
        assert!(
            after.length < 5000.0,
            "the resize stopped at a limit, got {}",
            after.length
        );
    }

    #[test]
    fn opening_a_project_in_a_standard_view_uses_an_orthographic_camera() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut engine = Engine::new(Project::new("Test", room));
        engine.set_view(crate::document::View::Front);
        let r = RootView::new(engine);
        assert!(
            r.state.camera.is_orthographic(),
            "a project opened in Front must use the orthographic camera"
        );
    }

    #[test]
    fn the_dev_toolbar_tab_holds_the_shadow_toggle() {
        let mut r = root();
        assert_eq!(r.state.toolbar_tab, ToolbarTab::Main);
        assert!(!r.state.show_shadows);
        r.set_toolbar_tab(ToolbarTab::Dev);
        assert_eq!(r.state.toolbar_tab, ToolbarTab::Dev);
        r.toggle_shadows();
        assert!(r.state.show_shadows);
        r.toggle_shadows();
        assert!(!r.state.show_shadows);
    }

    #[test]
    fn toggle_selection_builds_the_multi_selection_with_the_last_click_primary() {
        let mut r = root();
        let a = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let b = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2500.0, 1000.0, 0.0))
            .unwrap();
        r.state.select_only(a);
        r.state.toggle_selection(b);
        assert_eq!(r.state.selected, Some(b), "the last click is primary");
        assert_eq!(r.state.selection_count(), 2);
        // Toggling the primary off falls back to the remaining panel.
        r.state.toggle_selection(b);
        assert_eq!(r.state.selected, Some(a));
        assert_eq!(r.state.selection_count(), 1);
        // A plain click replaces the whole selection.
        r.state.select_only(b);
        assert_eq!(r.state.selected_indices(), vec![b]);
        // Escape clears it.
        r.state.clear_selection();
        assert_eq!(r.state.selection_count(), 0);
    }

    /// Three panels at different heights, selected as [0, 1, 2] with panel 2
    /// primary.
    fn three_panels_at_heights(mut r: RootView) -> RootView {
        for (i, z) in [100.0, 300.0, 500.0].into_iter().enumerate() {
            let index = r
                .add_panel_at(
                    ActiveSurface::Floor,
                    Vec3::new(1000.0 + 700.0 * i as f64, 1000.0, 0.0),
                )
                .unwrap();
            let mut panel = r.state.engine.panel(index).unwrap().clone();
            panel.position.z = z;
            panel.name = Some(format!("P{i}"));
            r.state
                .engine
                .replace_panel(index, panel, EditKind::Properties);
            r.state.selected = Some(index);
            r.state.multi_selected.push(index);
        }
        r.state.multi_selected = vec![0, 1, 2];
        r.state.selected = Some(2);
        r
    }

    #[test]
    fn align_bottom_moves_every_selected_panel_to_the_primarys_bottom() {
        let mut r = three_panels_at_heights(root());
        let target = r.state.engine.panel(2).unwrap().aabb().min.z;
        assert!(r.align_selected(AlignSide::Bottom));
        for index in [0, 1] {
            let aabb = r.state.engine.panel(index).unwrap().aabb();
            assert_eq!(aabb.min.z, target, "panel {index} bottom aligned");
        }
        assert_eq!(
            r.state.engine.panel(2).unwrap().position.z,
            500.0,
            "the primary panel does not move"
        );
        // One undo step restores every aligned panel.
        r.undo();
        assert_eq!(r.state.engine.panel(0).unwrap().position.z, 100.0);
        assert_eq!(r.state.engine.panel(1).unwrap().position.z, 300.0);
    }

    #[test]
    fn align_top_moves_every_selected_panel_to_the_primarys_top() {
        let mut r = three_panels_at_heights(root());
        let target = r.state.engine.panel(2).unwrap().aabb().max.z;
        assert!(r.align_selected(AlignSide::Top));
        for index in [0, 1] {
            assert_eq!(r.state.engine.panel(index).unwrap().aabb().max.z, target);
        }
        r.undo();
        assert_eq!(r.state.engine.panel(0).unwrap().aabb().max.z, 108.0);
    }

    #[test]
    fn aligning_needs_a_multi_selection() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.select_only(index);
        assert!(!r.align_selected(AlignSide::Bottom));
    }

    #[test]
    fn deleting_a_panel_remaps_the_multi_selection() {
        let mut r = three_panels_at_heights(root());
        r.state.selected = Some(1);
        r.delete_selected();
        assert_eq!(r.state.engine.panels().len(), 2);
        assert_eq!(r.state.multi_selected, vec![0, 1]);
        assert_eq!(r.state.selected, Some(1));
        assert_eq!(
            r.state.engine.panel(1).unwrap().name.as_deref(),
            Some("P2"),
            "stale indices must be shifted down"
        );
    }

    #[test]
    fn the_status_line_counts_a_multi_selection() {
        let r = three_panels_at_heights(root());
        let text = r.status_text();
        assert!(text.contains("Selected: 3"), "status was {text:?}");
        assert!(text.contains("P2"), "the primary panel's name is shown");
    }

    #[test]
    fn the_status_line_shows_the_selected_panels_coordinates() {
        let mut r = root();
        assert!(
            !r.status_text().contains("X "),
            "no coordinates without a selection"
        );
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let text = r.status_text();
        assert!(text.contains("X 1000"), "status was {text:?}");
        assert!(text.contains("Y 1000"), "status was {text:?}");
        assert!(text.contains("Z 8"), "status was {text:?}");
    }

    #[test]
    fn the_status_line_shows_the_selected_panels_name() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let mut panel = r.state.engine.panel(index).unwrap().clone();
        panel.name = Some("Shelf".into());
        r.state
            .engine
            .replace_panel(index, panel, EditKind::Properties);
        r.state.selected = Some(index);
        assert!(r.status_text().contains("Shelf"));
    }

    #[test]
    fn fullscreen_toggles() {
        let mut r = root();
        assert!(!r.state.fullscreen);
        r.toggle_fullscreen();
        assert!(r.state.fullscreen);
        r.toggle_fullscreen();
        assert!(!r.state.fullscreen);
    }

    #[test]
    fn opening_a_new_project_frames_the_room_inside_the_free_area() {
        // The Dockers hang over the Viewport, so the fit must keep the room
        // clear of them: the top of the room must not hide under the Toolbar.
        let mut r = root();
        r.new_project("Кухня", 5000.0, 4000.0, 3000.0, VIEWPORT)
            .unwrap();
        let insets = docker::insets(false);
        let (_, free_height) = insets.free_size(VIEWPORT);
        let room = r.state.engine.project().room;
        let plain = Camera::for_view(crate::document::View::Perspective, &room, VIEWPORT);
        assert!(
            r.state.camera.distance > plain.distance + 1.0,
            "the new project must be framed in the free area: {} vs {}",
            r.state.camera.distance,
            plain.distance
        );
        let mut span = (f64::MAX, f64::MIN);
        for corner in [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(5000.0, 4000.0, 3000.0),
            Vec3::new(5000.0, 0.0, 0.0),
            Vec3::new(0.0, 4000.0, 3000.0),
        ] {
            let (_, y) = r
                .state
                .camera
                .project(corner, VIEWPORT)
                .unwrap_or_else(|| panic!("corner {corner:?} must be visible"));
            assert!(
                y >= insets.top - 1.0,
                "corner {corner:?} hides under the Toolbar at y={y}"
            );
            assert!(
                y <= insets.top + free_height + 1.0,
                "corner {corner:?} hides under the Status line at y={y}"
            );
            span.0 = span.0.min(y);
            span.1 = span.1.max(y);
        }
        assert!(
            span.1 - span.0 <= free_height + 1.0,
            "the room spans {} px but the free area is only {free_height} px tall",
            span.1 - span.0
        );
    }

    #[test]
    fn opening_a_new_project_fits_the_camera_to_its_room() {
        let mut r = root();
        r.new_project("Кухня", 5000.0, 4000.0, 3000.0, VIEWPORT)
            .unwrap();
        let room = r.state.engine.project().room;
        assert_eq!(room.width, 5000.0);
        assert_eq!(room.depth, 4000.0);
        assert_eq!(room.height, 3000.0);

        // The camera frames the whole room.
        for corner in [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(5000.0, 4000.0, 3000.0),
            Vec3::new(5000.0, 0.0, 0.0),
            Vec3::new(0.0, 4000.0, 3000.0),
        ] {
            let screen = r
                .state
                .camera
                .project(corner, VIEWPORT)
                .unwrap_or_else(|| panic!("corner {corner:?} must be visible"));
            assert!(
                screen.0 >= 0.0 && screen.0 <= VIEWPORT.0,
                "corner {corner:?} is off-screen"
            );
            assert!(
                screen.1 >= 0.0 && screen.1 <= VIEWPORT.1,
                "corner {corner:?} is off-screen"
            );
        }
    }
}
