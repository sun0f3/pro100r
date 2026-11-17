//! The editor shell: the window's composition and the editor's actions.
//!
//! The shell owns `AppState` and decides where every component goes. The
//! components themselves only render their content: the shell computes each
//! docker's rectangle, the kit draws the chrome, and the viewport paints the
//! whole window underneath (ADR-0001).
//!
//! The component map follows a CAD workbench:
//!
//! - [`menu_bar`] — File/Edit/View/Insert/Tools along the top edge;
//! - [`command_manager`] — the ribbon of command groups under the menu bar;
//! - [`feature_manager`] — the design tree docked on the left;
//! - [`heads_up`] — the view-orientation card floating over the scene;
//! - [`viewport`] — the 3D scene and its gestures;
//! - [`status_bar`] — the readout along the bottom edge;
//! - [`property_manager`] — the modal panel editor;
//! - [`files`] — the Save As and Open dialogs.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Context, Key, Modifiers, Rect};
use pro100r_core::collision::EngineConflictReport;
use pro100r_core::document::{
    Axis, CollisionMode, GroupId, Orientation, Panel, Project, Room, View,
};
use pro100r_core::geometry::{Aabb, Vec3};
use pro100r_core::io::{appearance, storage};
use pro100r_core::scene::camera::{ease_in_out, Camera, ViewInsets, VIEWPORT};
use pro100r_core::scene::pick::{nearest_face, ActiveSurface};
use pro100r_core::scene::ContactMode;
use pro100r_core::theme::{Theme, Tokens};
use pro100r_engine::movement::{
    extend_axis, extend_to_limit, keyboard_move, keyboard_move_axes, move_selection,
    move_selection_to_limit, move_to_limit, resize_axis, KeyboardMove, KeyboardStep, MoveDirection,
};
use pro100r_engine::{EditKind, Engine};

use crate::app::viewport::{DragSource, Gesture, ResizeHandle};
use crate::app::{
    command_manager, context_menu, cutting_plan, feature_manager, files, group_settings, heads_up,
    inspector, menu_bar, parts_list, property_manager, status_bar, viewport, AppState,
    ContextTarget, GroupSettingsState, Mode, PanelSettingsState, SaveAsState, ToolbarTab,
};
use crate::ui_kit::{frame, registry, widgets, Surface};

/// How far apart the two clicks of a scene double-click may land, in pixels.
const DOUBLE_CLICK_SLOP: f64 = 8.0;

/// Which faces the align commands line up: bottoms (min Z) or tops (max Z).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignSide {
    Bottom,
    Top,
}

/// The window's chrome layout: where every docker goes and what it takes from
/// the free area.
#[derive(Clone, Copy, Debug)]
pub struct Chrome {
    /// The whole window.
    pub screen: Rect,
    /// The scene's rectangle: the whole window, always (ADR-0001).
    pub viewport: Rect,
    pub app_bar: Rect,
    pub ribbon: Rect,
    /// The ribbon minus the mode block: where the tabs and their tools go.
    pub ribbon_content: Rect,
    /// The area between the ribbon and the status bar: the screen's centre.
    pub content: Rect,
    pub feature: Rect,
    pub status: Rect,
    pub heads_up: Rect,
    /// The Inspector rail on the right, or `Rect::ZERO` when hidden.
    pub inspector: Rect,
    pub align: Rect,
    /// Whether the align Docker is on screen (a multi-selection raises it).
    pub align_visible: bool,
    /// False in fullscreen, where every docker is hidden.
    pub dockers_visible: bool,
}

impl Chrome {
    /// The layout for `screen` and the current state. Pure: it only reads the
    /// theme and the flags that decide which dockers exist.
    pub fn layout(screen: Rect, state: &AppState) -> Self {
        let t = Tokens::get();
        if state.fullscreen {
            return Self {
                screen,
                viewport: screen,
                ribbon_content: Rect::ZERO,
                content: screen,
                app_bar: Rect::ZERO,
                ribbon: Rect::ZERO,
                feature: Rect::ZERO,
                status: Rect::ZERO,
                heads_up: Rect::ZERO,
                inspector: Rect::ZERO,
                align: Rect::ZERO,
                align_visible: false,
                dockers_visible: false,
            };
        }
        let app_bar = Rect::from_min_size(screen.min, egui::vec2(screen.width(), t.app_bar_h));
        let ribbon = Rect::from_min_size(
            egui::pos2(screen.left(), app_bar.bottom()),
            egui::vec2(screen.width(), t.ribbon_h),
        );
        let status = Rect::from_min_size(
            egui::pos2(screen.left(), screen.bottom() - t.status_h),
            egui::vec2(screen.width(), t.status_h),
        );
        let content_top = ribbon.bottom();
        let content_bottom = status.top();
        let content = Rect::from_min_max(
            egui::pos2(screen.left(), content_top),
            egui::pos2(screen.right(), content_bottom),
        );
        let ribbon_content = Rect::from_min_size(
            egui::pos2(ribbon.left() + t.mode_block_w, ribbon.top()),
            egui::vec2((ribbon.width() - t.mode_block_w).max(0.0), ribbon.height()),
        );
        // The dockers belong to Design; List and Cutting own the whole centre.
        let design = state.mode == Mode::Design;
        let feature = if design && state.show_feature_manager {
            Rect::from_min_max(
                egui::pos2(screen.left(), content_top),
                egui::pos2(screen.left() + t.feature_w, content_bottom),
            )
        } else {
            Rect::ZERO
        };
        let inspector_visible = design && state.show_inspector && screen.width() >= 1180.0;
        let inspector = if inspector_visible {
            Rect::from_min_max(
                egui::pos2(screen.right() - t.inspector_w, content_top),
                egui::pos2(screen.right(), content_bottom),
            )
        } else {
            Rect::ZERO
        };
        let heads_up_height = t.control_h + t.space_4;
        let heads_up_width = 470.0;
        let heads_up_right = if inspector == Rect::ZERO {
            screen.right()
        } else {
            inspector.left()
        };
        let heads_up = if design {
            Rect::from_min_size(
                egui::pos2(
                    heads_up_right - heads_up_width - t.space_2,
                    content_top + t.space_2,
                ),
                egui::vec2(heads_up_width, heads_up_height),
            )
        } else {
            Rect::ZERO
        };
        // The align card belongs to the viewport: when the FeatureManager is
        // docked, the card starts to its right instead of covering the tree
        // (and with it the selected group's row).
        let align_left = if feature == Rect::ZERO {
            screen.left() + t.space_2
        } else {
            feature.right() + t.space_2
        };
        let align = if design {
            Rect::from_min_size(
                egui::pos2(align_left, content_top + t.space_2),
                egui::vec2(148.0, 104.0),
            )
        } else {
            Rect::ZERO
        };
        Self {
            screen,
            viewport: screen,
            ribbon_content,
            content,
            app_bar,
            ribbon,
            feature,
            status,
            heads_up,
            inspector,
            align,
            align_visible: design && state.selection_count() > 1,
            dockers_visible: true,
        }
    }

    /// The insets the dockers take from the free area the camera fits into.
    ///
    /// Fullscreen has no dockers, so it takes nothing. The heights come from the
    /// theme, which makes the free area a pure function of the window size — the
    /// camera can fit before anything is laid out.
    pub fn insets(&self) -> ViewInsets {
        if !self.dockers_visible {
            return ViewInsets::default();
        }
        ViewInsets {
            top: (self.ribbon.bottom() - self.screen.top()) as f64,
            bottom: (self.screen.bottom() - self.status.top()) as f64,
            left: if self.feature == Rect::ZERO {
                0.0
            } else {
                (self.feature.right() - self.screen.left()) as f64
            },
            right: if self.inspector == Rect::ZERO {
                0.0
            } else {
                (self.screen.right() - self.inspector.left()) as f64
            },
        }
    }

    /// The rectangles a viewport gesture never starts or ends inside.
    pub fn blocked(&self) -> Vec<Rect> {
        if !self.dockers_visible {
            return Vec::new();
        }
        let mut rects = vec![self.app_bar, self.ribbon, self.status, self.heads_up];
        if self.feature != Rect::ZERO {
            rects.push(self.feature);
        }
        if self.inspector != Rect::ZERO {
            rects.push(self.inspector);
        }
        if self.align_visible {
            rects.push(self.align);
        }
        rects
    }

    /// The scene's size, for the camera.
    pub fn viewport_size(&self) -> (f64, f64) {
        (self.viewport.width() as f64, self.viewport.height() as f64)
    }
}

/// A camera transition: `from` → `to` over `duration`, eased.
#[derive(Clone, Copy)]
struct ViewAnim {
    from: Camera,
    to: Camera,
    started: Instant,
    duration: Duration,
}

/// The editor root view.
pub struct RootView {
    pub state: AppState,
    /// The active pointer gesture on the viewport. Interaction bookkeeping is
    /// view-local, not part of the document state.
    pub interaction: Gesture,
    /// The rectangle the scene was painted into last frame: the whole window.
    pub canvas: Rect,
    /// The rectangle of the open viewport context menu, in the last painted
    /// frame. The viewport ignores pointer input inside it.
    pub context_rect: Rect,
    /// The panel under the pointer, for the hover highlight.
    pub hover: Option<usize>,
    /// The camera has been fitted to the real canvas once.
    fitted: bool,
    /// A view transition in flight (standard views, Home, Fit).
    view_anim: Option<ViewAnim>,
    /// The file the project was opened from or last saved to. `None` until the
    /// project is first saved: Save then writes to its default path.
    path: Option<PathBuf>,
    /// The last scene click, for the position-aware double-click detection.
    last_scene_click: Option<(egui::Pos2, Instant)>,
}

impl RootView {
    /// A root view for the engine's project: perspective camera fitted to the
    /// room, no selection, not armed, empty conflicts.
    pub fn new(engine: Engine) -> Self {
        // Fitted to the test viewport for now; the first measured frame fits it
        // to the real canvas and the docker insets. The projection follows the
        // loaded session view, so a project saved in Front opens orthographic.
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
                group_settings: None,
                fullscreen: false,
                status_message: None,
                conflicts,
                shift_held: false,
                toolbar_tab: ToolbarTab::Model,
                mode: Mode::Design,
                mode_menu_open: false,
                parts_filter: String::new(),
                collapsed_stocks: std::collections::BTreeSet::new(),
                reset_scroll: false,
                parts_summary: None,
                format_draft: None,
                cutting_cache: None,
                show_shadows: false,
                contact_mode: ContactMode::Selected,
                show_feature_manager: true,
                show_inspector: true,
                hidden: std::collections::BTreeSet::new(),
                collapsed_groups: std::collections::BTreeSet::new(),
                feature_filter: String::new(),
                context_menu: None,
                open_menu: None,
                save_as: None,
                open_dialog: false,
                new_project_requested: false,
            },
            interaction: Gesture::None,
            canvas: Rect::ZERO,
            context_rect: Rect::ZERO,
            hover: None,
            fitted: false,
            view_anim: None,
            path: None,
            last_scene_click: None,
        }
    }

    /// Records a scene click and reports whether it is the second click of a
    /// double-click: both clicks must land within a few pixels and a short
    /// time. egui's own detection ignores the position, so two quick clicks on
    /// different panels would open the PropertyManager instead of selecting the
    /// second panel.
    pub fn register_scene_click(&mut self, pos: egui::Pos2) -> bool {
        let now = Instant::now();
        let double = self.last_scene_click.is_some_and(|(last, at)| {
            at.elapsed() < Duration::from_millis(350)
                && (last - pos).length() < DOUBLE_CLICK_SLOP as f32
        });
        self.last_scene_click = if double { None } else { Some((pos, now)) };
        double
    }

    /// Paints one frame of the editor: the scene, then every docker, then the
    /// overlays.
    pub fn ui(&mut self, ctx: &Context) {
        registry::begin_frame();
        crate::ui_kit::style::apply(ctx);
        self.state.shift_held = ctx.input(|i| i.modifiers.shift);
        self.advance_animation();

        let screen = ctx.screen_rect();
        let chrome = Chrome::layout(screen, &self.state);

        // Fit once, to the real canvas: a later resize keeps the user's zoom.
        if !self.fitted && screen.width() > 0.0 && screen.height() > 0.0 {
            let size = chrome.viewport_size();
            self.state
                .camera
                .fit_room_in(&self.state.engine.project().room, size, chrome.insets());
            self.fitted = true;
        }

        self.handle_keys(ctx);

        let dialog_open = self.state.settings.is_some()
            || self.state.group_settings.is_some()
            || self.state.save_as.is_some()
            || self.state.open_dialog;
        let mut blocked = chrome.blocked();
        if dialog_open {
            // A modal owns the pointer: the scene behind it is inert
            // (ADR-0006).
            blocked.push(screen);
        }
        if self.state.context_menu.is_some() && self.context_rect != Rect::ZERO {
            // The menu's own card takes precedence over the scene under it.
            blocked.push(self.context_rect);
        }

        // One full-window UI paints the whole workbench in order: the scene
        // first, then every docker over it, then the drop-down menus. Inside a
        // single layer, later widgets are on top, so the dockers win the pointer
        // over their own rectangles.
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                match self.state.mode {
                    Mode::Design => viewport::show(
                        self,
                        ui,
                        viewport::ViewportInput {
                            rect: chrome.viewport,
                            blocked: &blocked,
                            modal_open: dialog_open,
                            heads_up: chrome.heads_up,
                        },
                    ),
                    Mode::List => parts_list::show(self, ui, chrome.content),
                    Mode::Cutting => cutting_plan::show(self, ui, chrome.content),
                }
                if chrome.dockers_visible {
                    menu_bar::show(self, ui, &chrome);
                    command_manager::show(self, ui, &chrome);
                    if self.state.mode == Mode::Design {
                        feature_manager::show(self, ui, &chrome);
                        inspector::show(self, ui, &chrome);
                        heads_up::show(self, ui, &chrome);
                        if self.state.selection_count() > 1 {
                            align_docker(self, ui, chrome.align);
                        }
                        context_menu::show(self, ui);
                    }
                    status_bar::show(self, ui, &chrome);
                }
            });

        if self.state.settings.is_some() {
            property_manager::show(self, ctx);
        }
        if self.state.group_settings.is_some() {
            group_settings::show(self, ctx);
        }
        if self.state.save_as.is_some() {
            files::save_as_dialog(self, ctx);
        }
        if self.state.open_dialog {
            files::open_dialog(self, ctx);
        }
        if self.view_anim.is_some() {
            ctx.request_repaint();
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

    /// The text the status bar shows.
    pub fn status_text(&self) -> String {
        status_bar::status_text(&self.state)
    }

    /// Opens the PropertyManager for the selected panel.
    pub fn open_settings(&mut self) {
        self.close_context_menu();
        if let Some(index) = self.state.selected {
            if let Some(panel) = self.state.engine.panel(index) {
                self.state.settings = Some(PanelSettingsState::from_panel(panel));
            }
        }
    }

    /// Applies the PropertyManager's values as a Properties command and closes
    /// the dialog. A rejected edit (invalid dimension) keeps it open.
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
                // Invalid edit: put the dialog back so the user can retry.
                self.state.settings = Some(settings);
            }
        }
    }

    /// Closes the PropertyManager, leaving the panel unchanged.
    pub fn cancel_settings(&mut self) {
        self.state.settings = None;
    }

    /// Opens the GroupSettings dialog for `id`.
    pub fn open_group_settings(&mut self, id: GroupId) {
        self.close_context_menu();
        let Some(group) = self.state.engine.group(id).cloned() else {
            return;
        };
        self.state.group_settings = Some(GroupSettingsState::from_group(&group));
    }

    /// Applies the group name as an undoable Rename command and closes the
    /// dialog. An empty name keeps it open.
    pub fn confirm_group_settings(&mut self) {
        let Some(settings) = self.state.group_settings.take() else {
            return;
        };
        let Some(name) = settings.apply() else {
            self.state.group_settings = Some(settings);
            return;
        };
        if self.state.engine.rename_group(settings.id, &name) {
            self.state.status_message = Some(format!("Group renamed to {name}"));
        }
    }

    /// Closes the GroupSettings dialog, leaving the name unchanged.
    pub fn cancel_group_settings(&mut self) {
        self.state.group_settings = None;
    }

    /// Creates a standard panel centred at `point` on the surface, aligned
    /// parallel to the surface, snapped against the nearest wall in a corner,
    /// and marked as conflicting if it overlaps or leaves the room. Also
    /// disarms the Add Panel command: it places exactly one panel.
    pub fn add_panel_at(&mut self, surface: ActiveSurface, point: Vec3) -> Option<usize> {
        let room = self.state.engine.project().room;
        let (normal_axis, inward_sign) = match surface {
            ActiveSurface::Floor => (Axis::Z, 1.0),
            ActiveSurface::Ceiling => (Axis::Z, -1.0),
            ActiveSurface::Left => (Axis::X, 1.0),
            ActiveSurface::Right => (Axis::X, -1.0),
            ActiveSurface::Front => (Axis::Y, -1.0),
            ActiveSurface::Back => (Axis::Y, 1.0),
        };
        // The orientation whose thickness axis is the surface's normal axis, so
        // the panel lies parallel to the surface.
        let orientation = match normal_axis {
            Axis::Z => Orientation::LengthAlongX,
            Axis::Y => Orientation::LengthAlongZ,
            Axis::X => Orientation::LengthAlongYWidthAlongZ,
        };
        let mut panel = Panel::new(point, orientation);
        let thickness = panel.thickness;
        // Rest the panel ON the surface: the centre is half a thickness along
        // the inward normal from the click point.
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
                panel.position = panel.position.with_component(index, half);
            } else if wall - coord <= half {
                panel.position = panel.position.with_component(index, wall - half);
            }
        }

        let index = self.state.engine.add_panel(panel);
        self.state.arming_add_panel = false;
        self.state.select_only(index);
        self.refresh_conflicts();
        Some(index)
    }

    /// The world-space mouse delta constrained to the two in-plane axes of the
    /// selected panel's nearest face.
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

    /// Arms or disarms the Add Panel command.
    pub fn toggle_add_panel(&mut self) {
        self.state.arming_add_panel = !self.state.arming_add_panel;
    }

    /// The group whose visible members are exactly the current selection.
    /// `None` for a single panel, a partial group selection, or a selection
    /// that mixes groups.
    pub fn selected_group(&self) -> Option<GroupId> {
        let mut selected = self.state.selected_indices();
        if selected.len() < 2 {
            return None;
        }
        selected.sort_unstable();
        selected.dedup();
        let id = self.state.engine.group_of(selected[0])?;
        let members = self.visible_group_members(id);
        (members.len() >= 2 && members == selected).then_some(id)
    }

    /// The members of `id` that are not temporarily hidden, in document order.
    fn visible_group_members(&self, id: GroupId) -> Vec<usize> {
        self.state
            .engine
            .group_members(id)
            .into_iter()
            .filter(|index| !self.state.hidden.contains(index))
            .collect()
    }

    /// Selects a panel the way a plain click does: a grouped panel selects
    /// its whole visible group with the clicked panel as primary. With
    /// `extend` (Ctrl/Cmd) the panel alone is toggled into the selection.
    pub fn select_panel(&mut self, index: usize, extend: bool) {
        if self.state.engine.panel(index).is_none() {
            return;
        }
        if extend {
            self.state.toggle_selection(index);
            return;
        }
        if let Some(id) = self.state.engine.group_of(index) {
            let members = self.visible_group_members(id);
            if members.len() >= 2 && members.contains(&index) {
                self.state.multi_selected = members
                    .iter()
                    .copied()
                    .filter(|member| *member != index)
                    .collect();
                self.state.multi_selected.push(index);
                self.state.selected = Some(index);
                return;
            }
        }
        self.state.select_only(index);
    }

    /// Groups the current selection into a new group. Returns whether a
    /// command was recorded.
    pub fn group_selected(&mut self) -> bool {
        let indices = self.state.selected_indices();
        if indices.len() < 2 {
            return false;
        }
        let name = format!("Group {}", self.state.engine.groups().len() + 1);
        let Some(id) = self.state.engine.group_panels(&indices, name) else {
            return false;
        };
        self.state.collapsed_groups.remove(&id);
        self.prune_collapsed_groups();
        self.state.status_message = Some(format!("Grouped {} panels", indices.len()));
        true
    }

    /// Dissolves every group touched by the selection. Returns whether a
    /// command was recorded.
    pub fn ungroup_selected(&mut self) -> bool {
        let indices = self.state.selected_indices();
        if indices.is_empty() || !self.state.engine.ungroup_panels(&indices) {
            return false;
        }
        self.prune_collapsed_groups();
        self.state.status_message = Some("Ungrouped panels".into());
        true
    }

    /// Drops collapsed-group entries whose group no longer exists.
    fn prune_collapsed_groups(&mut self) {
        self.state
            .collapsed_groups
            .retain(|id| self.state.engine.group(*id).is_some());
    }

    /// Hides or shows every member of a group.
    pub fn toggle_group_hidden(&mut self, id: GroupId) {
        let members = self.state.engine.group_members(id);
        if members.is_empty() {
            return;
        }
        if members
            .iter()
            .all(|index| self.state.hidden.contains(index))
        {
            for index in members {
                self.state.hidden.remove(&index);
            }
        } else {
            self.hide_panels(&members);
        }
    }

    /// Snapshot of the selected panels at the start of a gesture.
    fn anchors_for(&self, indices: &[usize]) -> Vec<(usize, Panel)> {
        indices
            .iter()
            .filter_map(|index| {
                self.state
                    .engine
                    .panel(*index)
                    .map(|panel| (*index, panel.clone()))
            })
            .collect()
    }

    /// The CommandManager movement command: acts along the room's fixed axis and
    /// continues to the limit.
    pub fn move_selected(&mut self, direction: MoveDirection) {
        let indices = self.state.selected_indices();
        if self.selected_group().is_some() {
            let anchors = self.anchors_for(&indices);
            let (axis, sign) = direction.axis_and_sign();
            let room = self.state.engine.project().room;
            let changes = move_selection_to_limit(
                &anchors,
                self.state.engine.panels(),
                &room,
                axis,
                sign,
                self.state.engine.collision_mode(),
                self.state.shift_held,
            );
            if !changes.is_empty() {
                self.state.engine.replace_panels(changes, EditKind::Move);
                self.refresh_conflicts();
            }
            return;
        }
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
    /// direction.
    pub fn move_selected_by(&mut self, dir: KeyboardMove) {
        self.nudge_selected(dir, KeyboardStep::FINE);
    }

    /// A keyboard nudge in the window's direction, scaled by `step`.
    ///
    /// This is the single keyboard movement path. Shift+arrow passes
    /// [`KeyboardStep::COARSE`] (10 mm) and Shift+Alt+arrow passes
    /// [`KeyboardStep::ToLimit`]. The direction resolves against the camera's
    /// screen basis, so the panel follows the arrow as drawn on screen in every
    /// View; the Q and E directions resolve against the same basis as the view
    /// depth. The move is still clamped by the collision mode: Shift scales the
    /// step, it is not the pointer gesture's collision bypass (ADR-0007).
    pub fn nudge_selected(&mut self, dir: KeyboardMove, step: KeyboardStep) {
        let indices = self.state.selected_indices();
        if self.selected_group().is_some() {
            let anchors = self.anchors_for(&indices);
            let camera = self.state.camera;
            let (right, up) = camera.screen_basis();
            let (axis, sign) = keyboard_move_axes(self.state.engine.view(), right, up, dir);
            let room = self.state.engine.project().room;
            let mode = self.state.engine.collision_mode();
            let changes = match step {
                KeyboardStep::Millimetres(distance) => move_selection(
                    &anchors,
                    self.state.engine.panels(),
                    &room,
                    Vec3::ZERO.with_component(axis.index(), sign * distance),
                    mode,
                    false,
                ),
                KeyboardStep::ToLimit => move_selection_to_limit(
                    &anchors,
                    self.state.engine.panels(),
                    &room,
                    axis,
                    sign,
                    mode,
                    false,
                ),
            };
            if !changes.is_empty() {
                self.state.engine.replace_panels(changes, EditKind::Move);
                self.refresh_conflicts();
            }
            return;
        }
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

    /// The R command: stretches every selected Panel out to its perpendicular
    /// neighbours or to the room walls, in the main plane of the current View
    /// (ADR-0014). Each Panel picks its own long free side, so one press
    /// stretches a whole run of shelves out to the cabinet's sides. One
    /// undoable Extend command; a press that reaches no further records
    /// nothing.
    pub fn extend_selected(&mut self) {
        let indices = self.state.selected_indices();
        if indices.is_empty() {
            return;
        }
        let (right, up) = self.state.camera.screen_basis();
        let view = self.state.engine.view();
        let room = self.state.engine.project().room;
        let mode = self.state.engine.collision_mode();
        let mut changes = Vec::new();
        for index in indices {
            // A hidden Panel is not in the scene, so it is not a target.
            if self.state.hidden.contains(&index) {
                continue;
            }
            let Some(panel) = self.state.engine.panel(index).cloned() else {
                continue;
            };
            let Some(axis) = extend_axis(&panel, view, right, up) else {
                continue;
            };
            let Some(extended) =
                extend_to_limit(&panel, index, self.state.engine.panels(), &room, axis, mode)
            else {
                continue;
            };
            changes.push((index, extended));
        }
        if changes.is_empty() {
            return;
        }
        self.state.engine.replace_panels(changes, EditKind::Extend);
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

    /// Deletes the selected (primary) panel. Undoable; no confirmation needed.
    /// Every stored index above the deleted one shifts down, so the
    /// multi-selection is remapped instead of keeping stale indices.
    pub fn delete_selected(&mut self) {
        if !self.editing_allowed() {
            return;
        }
        if self.selected_group().is_some() {
            let indices = self.state.selected_indices();
            self.delete_selected_panels(&indices);
            return;
        }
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
        // The hidden set is indexed like the panel list, so it shifts too.
        let hidden = std::mem::take(&mut self.state.hidden);
        self.state.hidden = hidden
            .into_iter()
            .filter(|i| *i != index)
            .map(|i| if i > index { i - 1 } else { i })
            .collect();
        self.state.context_menu = None;
        self.context_rect = Rect::ZERO;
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
        if !self.editing_allowed() {
            return;
        }
        if self.state.engine.undo() {
            self.refresh_conflicts();
            self.prune_hidden();
            self.prune_collapsed_groups();
        }
    }

    /// Redo the last undone edit.
    pub fn redo(&mut self) {
        if !self.editing_allowed() {
            return;
        }
        if self.state.engine.redo() {
            self.refresh_conflicts();
            self.prune_hidden();
            self.prune_collapsed_groups();
        }
    }

    /// Deletes several panels as one undoable action and re-anchors the
    /// presentation sets (hidden, selection, hover) to the shorter list.
    fn delete_selected_panels(&mut self, indices: &[usize]) {
        let mut removed: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|index| *index < self.state.engine.panels().len())
            .collect();
        removed.sort_unstable();
        removed.dedup();
        if removed.is_empty() {
            return;
        }
        let old_hidden = std::mem::take(&mut self.state.hidden);
        if !self.state.engine.delete_panels(&removed) {
            self.state.hidden = old_hidden;
            return;
        }
        let removed_set: std::collections::BTreeSet<usize> = removed.iter().copied().collect();
        self.state.hidden = old_hidden
            .into_iter()
            .filter(|index| !removed_set.contains(index))
            .map(|index| {
                index
                    - removed_set
                        .iter()
                        .filter(|removed| **removed < index)
                        .count()
            })
            .collect();
        self.state.multi_selected.clear();
        self.state.selected = None;
        self.state.context_menu = None;
        self.context_rect = Rect::ZERO;
        self.hover = None;
        self.state.status_message = Some(format!("Deleted {} panels", removed.len()));
        self.prune_collapsed_groups();
        self.refresh_conflicts();
    }

    /// Drops hidden indices the document no longer has. Undo and redo can move
    /// panels around, so the temporary visibility set is re-anchored to the
    /// current list instead of pointing past its end.
    fn prune_hidden(&mut self) {
        let count = self.state.engine.panels().len();
        self.state.hidden.retain(|index| *index < count);
        self.close_context_menu();
    }

    /// Saves the project to the file it was opened from or last saved to. A
    /// project that has never been saved gets its default path, derived from its
    /// name. Failures are reported in the status bar and returned; the
    /// application keeps running.
    pub fn save(&mut self) -> Result<(), String> {
        self.state.open_menu = None;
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

    /// Saves the project under a new name, which becomes the project's name. A
    /// blank name is rejected without touching the document.
    pub fn save_as(&mut self, name: &str) -> Result<(), String> {
        self.state.open_menu = None;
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

    /// Replaces the document, resetting every piece of view state that belonged
    /// to the previous project.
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
        self.state.open_menu = None;
        self.state.arming_add_panel = false;
        self.state.hidden.clear();
        self.state.collapsed_groups.clear();
        self.state.context_menu = None;
        self.context_rect = Rect::ZERO;
        self.interaction = Gesture::None;
        self.hover = None;
        self.view_anim = None;
        self.fitted = false;
        // The Cutting strip and its cached plan belong to the document that
        // was just replaced: the strip re-primes from the new project's own
        // sheet format instead of writing the old one into it.
        self.state.format_draft = None;
        self.state.cutting_cache = None;
        self.state.parts_summary = None;
        self.state.mode_menu_open = false;
        self.refresh_conflicts();
    }

    /// The saved file's name, for the status bar.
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
        self.state.open_menu = None;
        self.state.open_dialog = false;
        self.state.save_as = Some(SaveAsState {
            name: self.state.engine.project().name.clone(),
        });
    }

    /// Applies the Save As dialog. A failure keeps the dialog open so the name
    /// can be corrected.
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
        self.state.open_menu = None;
        self.state.save_as = None;
        self.state.open_dialog = true;
    }

    pub fn cancel_open(&mut self) {
        self.state.open_dialog = false;
    }

    /// Asks the shell to show the startup screen's new-project form.
    pub fn request_new(&mut self) {
        self.state.open_menu = None;
        self.state.new_project_requested = true;
    }

    /// Takes the pending "show the new-project form" request.
    pub fn take_new_project_request(&mut self) -> bool {
        std::mem::take(&mut self.state.new_project_requested)
    }

    /// Switches the CommandManager tab.
    /// Switches the workbench's mode. Presentation state: the document, its
    /// history and the selection stay exactly as they were.
    pub fn set_mode(&mut self, mode: Mode) {
        if self.state.mode == mode {
            return;
        }
        self.close_context_menu();
        self.state.mode_menu_open = false;
        self.interaction = Gesture::None;
        self.hover = None;
        self.state.reset_scroll = true;
        // The Cutting strip always starts from the project's own format, and a
        // pending plan belongs to the mode that was just left.
        self.state.cutting_cache = None;
        self.state.format_draft = if mode == Mode::Cutting {
            Some(cutting_plan::FormatDraft::from_format(
                self.state.engine.project().sheet,
            ))
        } else {
            None
        };
        self.state.mode = mode;
    }

    /// The cutting plan on screen, if the Cutting screen has computed one.
    pub fn cutting_plan(&self) -> Option<&pro100r_core::cutting::CuttingPlan> {
        self.state.cutting_cache.as_ref().map(|(_, plan)| plan)
    }

    /// Whether the mode switcher is frozen. A dialog or a live pointer gesture
    /// owns the window, so switching the whole screen under it would strand
    /// both.
    pub fn mode_locked(&self) -> bool {
        self.state.settings.is_some()
            || self.state.group_settings.is_some()
            || self.state.save_as.is_some()
            || self.state.open_dialog
            || !matches!(self.interaction, Gesture::None)
    }

    /// Whether the document may be edited right now. Only Design edits; the
    /// other modes show the project.
    pub fn editing_allowed(&self) -> bool {
        self.state.mode == Mode::Design
    }

    pub fn set_toolbar_tab(&mut self, tab: ToolbarTab) {
        self.state.toolbar_tab = tab;
    }

    /// Toggles the Dev tab's shadow setting. Presentation state only.
    pub fn toggle_shadows(&mut self) {
        self.state.show_shadows = !self.state.show_shadows;
    }

    /// Installs `theme`, remembers it for the next launch and lets the next
    /// frame repaint with the new palette. The theme is a user preference, not
    /// document data: it is never saved into the project or the undo history.
    pub fn set_theme(&mut self, theme: Theme) {
        if Theme::current() == theme {
            return;
        }
        Theme::install(theme);
        if let Err(error) = appearance::save(appearance::Appearance { theme }) {
            self.state.status_message = Some(format!("Could not save the theme: {error}"));
        }
    }

    /// Shows or hides the FeatureManager design tree.
    pub fn toggle_feature_manager(&mut self) {
        self.state.show_feature_manager = !self.state.show_feature_manager;
    }

    /// Shows or hides the Inspector rail on the right.
    pub fn toggle_inspector(&mut self) {
        self.state.show_inspector = !self.state.show_inspector;
    }

    /// Temporarily hides a panel: it leaves the viewport but stays in the
    /// document and in the design tree, where the eye column restores it.
    /// Presentation state only — not persisted and not undoable.
    pub fn hide_panel(&mut self, index: usize) {
        self.hide_panels(&[index]);
    }

    /// Temporarily hides several panels as one gesture. The whole group leaves
    /// the viewport and the selection; the document is untouched.
    pub fn hide_panels(&mut self, indices: &[usize]) {
        let count = self.state.engine.panels().len();
        let mut hidden_now = Vec::new();
        for &index in indices {
            if index < count && self.state.hidden.insert(index) {
                hidden_now.push(index);
            }
        }
        if hidden_now.is_empty() {
            return;
        }
        // A hidden panel cannot stay selected: its resize handles would float
        // over empty scene space.
        self.state
            .multi_selected
            .retain(|selected| !hidden_now.contains(selected));
        if self
            .state
            .selected
            .is_some_and(|selected| hidden_now.contains(&selected))
        {
            self.state.selected = self.state.multi_selected.last().copied();
        }
        if self.hover.is_some_and(|hover| hidden_now.contains(&hover)) {
            self.hover = None;
        }
        let message = if hidden_now.len() == 1 {
            let index = hidden_now[0];
            let name = self
                .state
                .engine
                .panel(index)
                .map(|panel| {
                    panel
                        .name
                        .clone()
                        .unwrap_or_else(|| panel.generated_name(index))
                })
                .unwrap_or_else(|| format!("Panel {}", index + 1));
            format!("{name} hidden — restore it from the dock's eye column or the viewport menu.")
        } else {
            format!(
                "{} panels hidden — restore them from the dock's eye column or the viewport menu.",
                hidden_now.len()
            )
        };
        self.state.status_message = Some(message);
    }

    /// Makes a hidden panel visible again. Does nothing for a visible panel.
    pub fn show_panel(&mut self, index: usize) {
        if self.state.hidden.remove(&index) {
            let name = self
                .state
                .engine
                .panel(index)
                .map(|panel| {
                    panel
                        .name
                        .clone()
                        .unwrap_or_else(|| panel.generated_name(index))
                })
                .unwrap_or_else(|| format!("Panel {}", index + 1));
            self.state.status_message = Some(format!("{name} is visible again."));
        }
    }

    /// Flips a panel's temporary visibility.
    pub fn toggle_panel_hidden(&mut self, index: usize) {
        if self.state.hidden.contains(&index) {
            self.show_panel(index);
        } else {
            self.hide_panel(index);
        }
    }

    /// Restores every temporarily hidden panel.
    pub fn show_all_hidden(&mut self) {
        if self.state.hidden.is_empty() {
            return;
        }
        self.state.hidden.clear();
        self.state.status_message = Some("All hidden panels are visible again.".into());
    }

    /// How many panels are temporarily hidden.
    pub fn hidden_count(&self) -> usize {
        self.state.hidden.len()
    }

    /// Opens a viewport context menu at `pos`.
    pub fn open_context_menu(&mut self, pos: egui::Pos2, target: ContextTarget) {
        self.state.open_menu = None;
        self.state.context_menu = Some(crate::app::ContextMenu { pos, target });
    }

    /// Closes the viewport context menu, if one is open.
    pub fn close_context_menu(&mut self) {
        self.state.context_menu = None;
        self.context_rect = Rect::ZERO;
    }

    /// Toggles fullscreen mode: hides every docker. Escape restores it.
    pub fn toggle_fullscreen(&mut self) {
        self.state.fullscreen = !self.state.fullscreen;
        // The menu bar is hidden in fullscreen, so its dropdown cannot stay
        // open over the scene.
        self.state.open_menu = None;
        self.close_context_menu();
    }

    /// Stops the viewport's gesture where it is. The pointer left the viewport
    /// without releasing the button there, so nothing else will end the
    /// gesture. The move the gesture previewed becomes its one undo step.
    pub fn cancel_gesture(&mut self) {
        let gesture = std::mem::replace(&mut self.interaction, Gesture::None);
        match gesture {
            Gesture::Drag { anchors, .. } => self.end_gesture(&anchors, EditKind::Move),
            Gesture::Resize {
                index,
                anchor_panel,
                ..
            } => self.end_gesture(&[(index, anchor_panel)], EditKind::Resize),
            Gesture::GroupResize { anchors, .. } => {
                self.end_gesture(&anchors, EditKind::Resize);
            }
            _ => {}
        }
    }

    /// Records a panel gesture's net effect as one undoable edit. The gesture
    /// previews its live state every frame, so the document already holds the
    /// result; this only adds the single history step a whole drag deserves.
    pub fn end_gesture(&mut self, anchors: &[(usize, Panel)], kind: EditKind) {
        if self.state.engine.commit_gesture(anchors, kind) {
            self.refresh_conflicts();
        }
    }

    /// The insets the dockers take, for a window of `screen`.
    pub fn insets(&self, screen: Rect) -> ViewInsets {
        Chrome::layout(screen, &self.state).insets()
    }

    /// Switches to a standard view and animates the camera to it.
    pub fn set_view(&mut self, view: View) {
        self.state.engine.set_view(view);
        let chrome = Chrome::layout(self.screen_or_test(), &self.state);
        let to = Camera::for_view_in(
            view,
            &self.state.engine.project().room,
            chrome.viewport_size(),
            chrome.insets(),
        );
        self.animate_to(to);
    }

    /// Frames the whole room from the current direction.
    pub fn fit_room(&mut self) {
        let chrome = Chrome::layout(self.screen_or_test(), &self.state);
        let mut to = self.state.camera;
        to.fit_room_in(
            &self.state.engine.project().room,
            chrome.viewport_size(),
            chrome.insets(),
        );
        self.animate_to(to);
    }

    /// The window rectangle the scene was last painted into, or the test
    /// viewport before the first frame.
    fn screen_or_test(&self) -> Rect {
        if self.canvas == Rect::ZERO {
            Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(VIEWPORT.0 as f32, VIEWPORT.1 as f32),
            )
        } else {
            self.canvas
        }
    }

    /// Animates the camera to `to` over a short, eased transition.
    pub fn animate_to(&mut self, to: Camera) {
        if !to.distance.is_finite() || to.distance <= 0.0 {
            return;
        }
        self.view_anim = Some(ViewAnim {
            from: self.state.camera,
            to,
            started: Instant::now(),
            duration: Duration::from_millis(280),
        });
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

    /// The side handles of the selected (primary) panel. Recomputed on every
    /// call — the camera is part of the input, so orbiting rebuilds them.
    /// A hidden panel has no handles: it is not in the scene.
    pub fn resize_handles(&self) -> Vec<ResizeHandle> {
        if let Some(id) = self.selected_group() {
            let members: Vec<Panel> = self
                .visible_group_members(id)
                .into_iter()
                .filter_map(|index| self.state.engine.panel(index).cloned())
                .collect();
            let Some(aabb) = union_of(&members) else {
                return Vec::new();
            };
            return ResizeHandle::for_group(&aabb, &members, &self.state.camera);
        }
        let Some(index) = self.state.selected else {
            return Vec::new();
        };
        if self.state.hidden.contains(&index) {
            return Vec::new();
        }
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
        self.state.engine.preview_panels(vec![(index, resized)]);
        self.refresh_conflicts();
        true
    }

    /// Applies a side-handle drag to the primary selected panel. `anchor` is the
    /// panel at the start of the gesture, so every move resolves from the same
    /// state instead of compounding. Only the handle's own dimension changes; the
    /// opposite side stays fixed. Undoable as one Resize command.
    pub fn apply_handle_resize(
        &mut self,
        anchor: &Panel,
        handle: &ResizeHandle,
        target: Vec3,
    ) -> bool {
        let Some(index) = self.state.selected else {
            return false;
        };
        let Some(resized) = pro100r_engine::movement::resize_handle(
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
        self.state.engine.preview_panels(vec![(index, resized)]);
        self.refresh_conflicts();
        true
    }

    /// Applies a side-handle drag to the selected group's box. The anchors are
    /// the members at the start of the gesture, so every move resolves from the
    /// same state. Undoable as one Resize command.
    pub fn apply_group_resize(
        &mut self,
        anchors: &[(usize, Panel)],
        handle: &ResizeHandle,
        target: Vec3,
    ) -> bool {
        let Some((axis, sign)) = handle.axes.first().copied() else {
            return false;
        };
        let Some(changes) = pro100r_engine::movement::resize_group(
            anchors,
            self.state.engine.panels(),
            &self.state.engine.project().room,
            axis,
            sign,
            target.component(axis.index()),
            self.state.engine.collision_mode(),
            self.state.shift_held,
        ) else {
            return false;
        };
        let changed = !changes.is_empty();
        self.state.engine.preview_panels(changes);
        self.refresh_conflicts();
        changed
    }

    /// Aligns every other selected panel to the primary (last selected) panel's
    /// bottom or top face along Z. One undoable command for the whole selection.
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

    /// Creates a new project with the given name and room dimensions, replaces
    /// the engine (resetting the undo history), and refits the camera to the new
    /// room. Returns a readable message when the room dimensions are out of
    /// range.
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
        self.state.hidden.clear();
        self.state.collapsed_groups.clear();
        self.state.context_menu = None;
        self.context_rect = Rect::ZERO;
        // The dockers hang over the scene, so the fit keeps the room clear of
        // them: the free area is the viewport minus the chrome insets.
        let screen = Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(viewport.0 as f32, viewport.1 as f32),
        );
        let insets = Chrome::layout(screen, &self.state).insets();
        self.state.camera = Camera::for_view_in(self.state.engine.view(), &room, viewport, insets);
        self.fitted = true;
        self.refresh_conflicts();
        Ok(())
    }

    /// The keyboard map, applied to every key event of the frame.
    ///
    /// Movement is keyboard-first and laddered (ADR-0007): a bare arrow, WASD
    /// or Q/E key moves 1 mm in the window's direction — the screen directions
    /// for the arrows and WASD, the view depth for Q (toward the viewer) and E
    /// (away from it) — Shift makes that 10 mm, and Shift+Alt travels to the
    /// limit. Cmd/Ctrl combinations are never movements, so they still reach
    /// the command shortcuts. R stretches the selection out to its neighbours
    /// in the main plane of the View (ADR-0014).
    fn handle_keys(&mut self, ctx: &Context) {
        let typing = ctx.memory(|memory| memory.focused().is_some());
        if self.state.mode != Mode::Design {
            if typing {
                // The filter and the format fields own the keyboard.
                return;
            }
            let pressed: Vec<(Key, Modifiers)> = ctx.input(|input| {
                input
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } => Some((*key, *modifiers)),
                        _ => None,
                    })
                    .collect()
            });
            for (key, modifiers) in pressed {
                if modifiers.command {
                    // The file commands stay live: the sheet format is document
                    // data a non-Design screen may change, and saving it must
                    // not be a keyboard dead end.
                    match key {
                        Key::S if modifiers.shift => self.begin_save_as(),
                        Key::S => {
                            let _ = self.save();
                        }
                        Key::O => self.begin_open(),
                        Key::N => self.request_new(),
                        _ => {}
                    }
                    continue;
                }
                match key {
                    Key::F11 => self.toggle_fullscreen(),
                    Key::Escape => {
                        if self.state.mode_menu_open {
                            self.state.mode_menu_open = false;
                        } else if self.state.fullscreen {
                            self.toggle_fullscreen();
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            // While a text field has the keyboard, letters belong to it.
            if typing {
                if key == Key::Escape {
                    self.escape();
                }
                continue;
            }
            self.on_key(key, modifiers);
        }
    }

    /// Applies one key press outside text entry.
    fn on_key(&mut self, key: Key, modifiers: Modifiers) {
        if modifiers.command {
            match key {
                Key::Z if modifiers.shift => self.redo(),
                Key::Z => self.undo(),
                Key::S if modifiers.shift => self.begin_save_as(),
                Key::S => {
                    let _ = self.save();
                }
                Key::N => self.request_new(),
                Key::O => self.begin_open(),
                Key::G if modifiers.shift => {
                    self.ungroup_selected();
                }
                Key::G => {
                    self.group_selected();
                }
                _ => {}
            }
            return;
        }
        if let Some(dir) = movement_direction(key) {
            // Ctrl+letter is not a movement: it belongs to the shortcut map.
            if modifiers.ctrl || modifiers.mac_cmd {
                return;
            }
            let step = match (modifiers.shift, modifiers.alt) {
                (true, true) => KeyboardStep::ToLimit,
                (true, false) => KeyboardStep::COARSE,
                (false, false) => KeyboardStep::FINE,
                (false, true) => return,
            };
            self.nudge_selected(dir, step);
            return;
        }
        match key {
            Key::I => self.toggle_collision_mode(),
            Key::R => self.extend_selected(),
            Key::Delete | Key::Backspace => self.delete_selected(),
            Key::F11 => self.toggle_fullscreen(),
            Key::Escape => self.escape(),
            _ => {}
        }
    }

    /// A right-click that lands while a panel gesture is in flight. During a
    /// move drag every press is a stamp: it leaves a standalone copy of the
    /// dragged panels where they are at that instant — under the cursor — and
    /// the drag keeps going with the panels in hand, so one drag can stamp as
    /// many copies as the user clicks. Any other panel gesture is cancelled.
    /// A right-click with no gesture in flight is not consumed, so the caller
    /// opens the context menu.
    pub fn right_click_in_gesture(&mut self, local: (f64, f64), size: (f64, f64)) -> bool {
        match self.interaction.clone() {
            Gesture::Drag {
                anchors, source, ..
            } => {
                match source {
                    DragSource::Original => self.fork_drag(&anchors, local, size),
                    DragSource::Copy => self.stamp_gesture_panels(&anchors),
                }
                true
            }
            Gesture::Press { .. } => {
                self.interaction = Gesture::None;
                true
            }
            Gesture::Resize { .. } | Gesture::GroupResize { .. } => {
                self.cancel_resize_gesture();
                true
            }
            _ => false,
        }
    }

    /// The first right-click of a drag forks the panel: a copy keeps the drag
    /// under the cursor, and the source goes back to the position the drag
    /// started from. The drag's live moves were never recorded, so the fork
    /// leaves no undo step for the source — only the copy is one.
    fn fork_drag(&mut self, anchors: &[(usize, Panel)], local: (f64, f64), size: (f64, f64)) {
        let copies: Vec<Panel> = anchors
            .iter()
            .filter_map(|(index, _)| self.state.engine.panel(*index).cloned())
            .collect();
        if copies.is_empty() {
            return;
        }
        // The source goes back where the drag started.
        self.state.engine.preview_panels(anchors.to_vec());
        let added = self.state.engine.duplicate_panels(copies);
        let in_hand: Vec<(usize, Panel)> = added
            .iter()
            .filter_map(|index| {
                self.state
                    .engine
                    .panel(*index)
                    .map(|panel| (*index, panel.clone()))
            })
            .collect();
        if in_hand.is_empty() {
            return;
        }
        // The copy is what the user drags now: the selection and the gesture
        // follow it, so the drag continues from the very same place.
        self.state.selected = Some(in_hand[0].0);
        self.state.multi_selected = in_hand.iter().skip(1).map(|(index, _)| *index).collect();
        // Re-anchor the drag on the copy. The grab point is recomputed at the
        // current pointer, because the copy is grabbed where the source was:
        // keeping the old anchor would apply the drag's delta twice.
        let hit = crate::app::viewport::drag_anchor_hit(self, &in_hand[0].1, local, size);
        let Some(hit) = hit else {
            self.interaction = Gesture::None;
            self.refresh_conflicts();
            self.report_copies(in_hand.len());
            return;
        };
        if let Gesture::Drag {
            index,
            anchor_panel,
            anchor_hit,
            anchors,
            source,
            ..
        } = &mut self.interaction
        {
            *index = in_hand[0].0;
            *anchor_panel = in_hand[0].1.clone();
            *anchor_hit = hit;
            *anchors = in_hand.clone();
            *source = DragSource::Copy;
        }
        self.refresh_conflicts();
        self.report_copies(in_hand.len());
    }

    /// Stamps a standalone copy of every dragged panel where it is right now.
    /// The copies are the panels the user leaves behind; the originals stay in
    /// hand. One undoable command per stamp.
    fn stamp_gesture_panels(&mut self, anchors: &[(usize, Panel)]) {
        let copies: Vec<Panel> = anchors
            .iter()
            .filter_map(|(index, _)| self.state.engine.panel(*index).cloned())
            .collect();
        let added = self.state.engine.duplicate_panels(copies);
        if added.is_empty() {
            return;
        }
        self.refresh_conflicts();
        self.report_copies(added.len());
    }

    /// Reports a fork or a stamp in the status line.
    fn report_copies(&mut self, count: usize) {
        self.state.status_message = Some(match count {
            1 => "Panel cloned".to_string(),
            count => format!("{count} panels cloned"),
        });
    }

    /// Cancels a resize gesture: the panel or group box takes its start state
    /// back. A resize only previews its live state, so nothing was recorded and
    /// the cancelled resize leaves no undo step. Moves are not cancelled — a
    /// right-click during a move drag forks and stamps instead (ADR-0013).
    fn cancel_resize_gesture(&mut self) {
        let gesture = self.interaction.clone();
        let panels = match gesture {
            Gesture::Resize {
                index,
                anchor_panel,
                ..
            } => vec![(index, anchor_panel)],
            Gesture::GroupResize { anchors, .. } => anchors,
            _ => return,
        };
        self.interaction = Gesture::None;
        self.state.engine.preview_panels(panels);
        self.refresh_conflicts();
    }

    /// Escape, in priority order: close the open dropdown or dialog, end a
    /// gesture (recording its one edit) or a camera transition, clear the
    /// selection, leave fullscreen.
    fn escape(&mut self) {
        if self.state.context_menu.is_some() {
            self.close_context_menu();
        } else if self.state.open_menu.is_some() {
            self.state.open_menu = None;
        } else if self.state.settings.is_some() {
            self.cancel_settings();
        } else if self.state.group_settings.is_some() {
            self.cancel_group_settings();
        } else if self.state.save_as.is_some() {
            self.cancel_save_as();
        } else if self.state.open_dialog {
            self.cancel_open();
        } else if !matches!(self.interaction, Gesture::None) {
            // The gesture stops where it is, and the move it previewed becomes
            // its one undo step instead of vanishing from the history.
            self.cancel_gesture();
        } else if self.view_anim.is_some() {
            self.cancel_view_animation();
        } else if self.state.selection_count() > 0 {
            self.state.clear_selection();
            self.hover = None;
        } else if self.state.fullscreen {
            self.toggle_fullscreen();
        }
    }
}

/// The direction of a movement key. The arrow keys, WASD and Q/E all resolve
/// against the camera's screen basis: the arrows and WASD are the four
/// directions drawn on screen, Q/E the two depth directions (toward and away
/// from the viewer), not the room axes (ADR-0007).
fn movement_direction(key: Key) -> Option<KeyboardMove> {
    match key {
        Key::ArrowUp | Key::W => Some(KeyboardMove::Up),
        Key::ArrowDown | Key::S => Some(KeyboardMove::Down),
        Key::ArrowLeft | Key::A => Some(KeyboardMove::Left),
        Key::ArrowRight | Key::D => Some(KeyboardMove::Right),
        Key::Q => Some(KeyboardMove::Toward),
        Key::E => Some(KeyboardMove::Away),
        _ => None,
    }
}

/// The union of the panels' boxes. `None` for an empty slice.
fn union_of(panels: &[Panel]) -> Option<Aabb> {
    let mut boxes = panels.iter().map(Panel::aabb);
    let first = boxes.next()?;
    Some(boxes.fold(first, |union, aabb| {
        Aabb::new(
            Vec3::new(
                union.min.x.min(aabb.min.x),
                union.min.y.min(aabb.min.y),
                union.min.z.min(aabb.min.z),
            ),
            Vec3::new(
                union.max.x.max(aabb.max.x),
                union.max.y.max(aabb.max.y),
                union.max.z.max(aabb.max.z),
            ),
        )
    }))
}

/// The floating card shown with a multi-selection: align the other selected
/// panels to the last selected (primary) panel.
fn align_docker(root: &mut RootView, ui: &mut egui::Ui, rect: Rect) {
    frame::area(ui, "align-docker", rect, Surface::Floating, |ui| {
        ui.vertical(|ui| {
            widgets::muted(ui, "Align panels");
            if widgets::button(ui, "align-bottom", "Align Bottom", true, false).clicked() {
                root.align_selected(AlignSide::Bottom);
            }
            if widgets::button(ui, "align-top", "Align Top", true, false).clicked() {
                root.align_selected(AlignSide::Top);
            }
        });
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::property_manager::SettingsField;
    use pro100r_core::document::{Axis, CollisionMode, Material, Project, Room, View};
    use pro100r_core::geometry::Vec3;
    use pro100r_core::scene::camera::Camera;
    use pro100r_core::scene::pick::ActiveSurface;
    use pro100r_core::scene::VIEWPORT;
    use pro100r_engine::movement::{KeyboardMove, KeyboardStep, MoveDirection};
    use pro100r_engine::Engine;

    fn root() -> RootView {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        RootView::new(Engine::new(Project::new("Test", room)))
    }

    #[test]
    fn contact_modes_change_the_state_and_the_status_line() {
        let mut root = root();
        assert_eq!(root.state.contact_mode, ContactMode::Selected);
        assert!(status_bar::status_text(&root.state).contains("Contacts: 0 (Selected)"));

        use crate::app::commands::{self, CommandId};
        assert!(commands::run(CommandId::ContactsAll, &mut root));
        assert_eq!(root.state.contact_mode, ContactMode::All);
        assert!(commands::checked(CommandId::ContactsAll, &root.state));
        assert!(status_bar::status_text(&root.state).contains("Contacts: 0 (All)"));

        assert!(commands::run(CommandId::ContactsOff, &mut root));
        assert_eq!(root.state.contact_mode, ContactMode::Off);
        assert!(status_bar::status_text(&root.state).contains("Contacts: 0 (Off)"));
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
    fn typed_dimensions_are_applied_on_confirm() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        r.state.settings.as_mut().unwrap().length = "999".into();
        r.confirm_settings();
        assert_eq!(r.state.engine.panel(index).unwrap().length, 999.0);
    }

    #[test]
    fn a_shorter_dimension_is_applied_on_confirm() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        r.state.settings.as_mut().unwrap().width = "40".into();
        r.confirm_settings();
        assert_eq!(r.state.engine.panel(index).unwrap().width, 40.0);
    }

    #[test]
    fn a_locked_dimension_cannot_be_edited() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(
            r.state.engine.panel(index).unwrap(),
        ));
        let settings = r.state.settings.as_mut().unwrap();
        assert!(
            !settings.editable(SettingsField::Thickness),
            "thickness is locked on a new panel"
        );
        settings.panel.locks.thickness = false;
        assert!(
            settings.editable(SettingsField::Thickness),
            "an unlocked thickness is editable"
        );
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
        r.state.settings.as_mut().unwrap().length = "0".into();
        r.confirm_settings();
        assert!(
            r.state.settings.is_some(),
            "an invalid dimension must keep the dialog open"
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
        r.state.settings.as_mut().unwrap().length = "999".into();
        r.state.settings.as_mut().unwrap().panel.material = Material::Mdf;
        r.confirm_settings();
        let after = r.state.engine.panel(index).unwrap();
        assert_eq!(after.length, 999.0);
        assert_eq!(after.material, Material::Mdf);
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
        r.state.settings.as_mut().unwrap().name = "Полка".into();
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
        r.state.settings.as_mut().unwrap().name = String::new();
        r.confirm_settings();
        assert_eq!(r.state.engine.panel(index).unwrap().name, None);
    }

    #[test]
    fn an_unnamed_panel_starts_with_an_empty_name_field() {
        let settings = PanelSettingsState::from_panel(&pro100r_core::document::Panel::new(
            Vec3::ZERO,
            pro100r_core::document::Orientation::LengthAlongX,
        ));
        assert_eq!(settings.display(SettingsField::Name), "");
        assert_eq!(
            settings.apply().map(|panel| panel.name),
            Some(None),
            "an empty name confirms as no name"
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
    fn the_key_map_adds_q_and_e_to_the_screen_directions() {
        assert_eq!(movement_direction(Key::Q), Some(KeyboardMove::Toward));
        assert_eq!(movement_direction(Key::E), Some(KeyboardMove::Away));
        assert_eq!(movement_direction(Key::W), Some(KeyboardMove::Up));
        assert_eq!(movement_direction(Key::A), Some(KeyboardMove::Left));
        assert_eq!(movement_direction(Key::S), Some(KeyboardMove::Down));
        assert_eq!(movement_direction(Key::D), Some(KeyboardMove::Right));
        assert_eq!(movement_direction(Key::I), None, "I is not a movement");
    }

    #[test]
    fn q_moves_the_panel_toward_the_camera() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        // The Front view looks along +Y: toward the viewer is -Y.
        let room = r.state.engine.project().room;
        r.state.engine.set_view(View::Front);
        r.state.camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let before = r.state.engine.panel(index).unwrap().position;
        r.move_selected_by(KeyboardMove::Toward);
        let after = r.state.engine.panel(index).unwrap().position;
        assert_eq!(after.y, before.y - 1.0, "Q steps toward the viewer");
        assert_eq!(after.x, before.x, "the screen directions do not move");
        assert_eq!(after.z, before.z, "the screen directions do not move");
    }

    #[test]
    fn e_moves_the_panel_away_from_the_camera() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        let room = r.state.engine.project().room;
        r.state.engine.set_view(View::Front);
        r.state.camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let before = r.state.engine.panel(index).unwrap().position;
        r.nudge_selected(KeyboardMove::Away, KeyboardStep::COARSE);
        let after = r.state.engine.panel(index).unwrap().position;
        assert_eq!(after.y, before.y + 10.0, "Shift+E steps away by 10 mm");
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
        engine.set_view(pro100r_core::document::View::Front);
        let r = RootView::new(engine);
        assert!(
            r.state.camera.is_orthographic(),
            "a project opened in Front must use the orthographic camera"
        );
    }

    #[test]
    fn the_view_toolbar_tab_holds_the_shadow_toggle() {
        let mut r = root();
        assert_eq!(r.state.toolbar_tab, ToolbarTab::Model);
        assert!(!r.state.show_shadows);
        r.set_toolbar_tab(ToolbarTab::View);
        assert_eq!(r.state.toolbar_tab, ToolbarTab::View);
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
        let screen = Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(VIEWPORT.0 as f32, VIEWPORT.1 as f32),
        );
        let insets = Chrome::layout(screen, &r.state).insets();
        let (_, free_height) = insets.free_size(VIEWPORT);
        let room = r.state.engine.project().room;
        let plain = Camera::for_view(pro100r_core::document::View::Perspective, &room, VIEWPORT);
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
    #[test]
    fn deleting_a_selected_group_removes_every_member_in_one_step() {
        let mut r = root();
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1200.0, 0.0))
            .unwrap();
        r.state.select_only(0);
        r.state.toggle_selection(1);
        assert!(r.group_selected(), "the fixture must group the two panels");
        assert_eq!(r.state.engine.groups().len(), 1);

        r.delete_selected();
        assert_eq!(
            r.state.engine.panels().len(),
            0,
            "every member of the group is deleted"
        );
        assert_eq!(
            r.state.engine.groups().len(),
            1,
            "the group entity stays so undo can restore membership"
        );
        assert_eq!(r.state.selection_count(), 0);

        r.undo();
        assert_eq!(r.state.engine.panels().len(), 2);
        let id = r.state.engine.groups()[0].id;
        assert_eq!(r.state.engine.group_members(id), vec![0, 1]);
    }
}
