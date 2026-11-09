use crate::app::status_line::{status_text, StatusLine};
use crate::app::toolbar::Toolbar;
use crate::app::viewport::{Gesture, Viewport};
use crate::app::{AppState, PanelSettingsState};
use crate::document::{Axis, CollisionMode, Orientation, Panel, Project, Room};
use crate::engine::collision::EngineConflictReport;
use crate::engine::movement::{
    keyboard_move_axes, move_on_plane, move_to_limit, resize_axis, KeyboardMove, MoveDirection,
};
use crate::engine::{EditKind, Engine};
use crate::geometry::Vec3;
use crate::scene::camera::{ease_in_out, Camera, VIEWPORT};
use crate::scene::pick::{nearest_face, ActiveSurface};
use gpui::{div, prelude::*, Bounds, Context, Pixels, Render, Styled, Window};
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A resize handle shown on the selected panel's nearest face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeHandle {
    /// The room axis the handle resizes along.
    pub axis: Axis,
    /// The handle's world position (the centre of the face edge).
    pub position: Vec3,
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
}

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
        let camera = Camera::for_view(
            crate::document::View::Perspective,
            &engine.project().room,
            VIEWPORT,
        );
        let room = engine.project().room;
        let conflicts =
            EngineConflictReport::build(engine.panels(), &room, engine.collision_mode());
        RootView {
            state: AppState {
                engine,
                camera,
                selected: None,
                arming_add_panel: false,
                settings: None,
                fullscreen: false,
                status_message: None,
                conflicts,
                shift_held: false,
            },
            interaction: Gesture::None,
            canvas_bounds: Rc::new(Cell::new(None)),
            hover: None,
            fitted: false,
            focused: false,
            view_anim: None,
            focus_handle: None,
        }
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
        self.state.selected = Some(index);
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

    /// The keyboard movement command: 1 mm per step in the main plane of
    /// the current view. The step changes exactly one room axis.
    pub fn move_selected_by(&mut self, dir: KeyboardMove) {
        let Some(index) = self.state.selected else {
            return;
        };
        let Some(panel) = self.state.engine.panel(index).cloned() else {
            return;
        };
        let (right, up) = self.state.camera.screen_basis();
        let (axis, sign) = keyboard_move_axes(self.state.engine.view(), right, up, dir);
        let delta = Vec3::ZERO.with_component(axis.index(), sign); // 1 mm
        let room = self.state.engine.project().room;
        let moved = move_on_plane(
            &panel,
            index,
            self.state.engine.panels(),
            &room,
            delta,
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

    /// Toggles Basic/Advanced collision mode. NOT recorded in history.
    pub fn toggle_collision_mode(&mut self) {
        let mode = match self.state.engine.collision_mode() {
            CollisionMode::Basic => CollisionMode::Advanced,
            CollisionMode::Advanced => CollisionMode::Basic,
        };
        self.state.engine.set_collision_mode(mode);
        self.refresh_conflicts();
    }

    /// Deletes the selected panel. Undoable; no confirmation needed.
    pub fn delete_selected(&mut self) {
        if let Some(index) = self.state.selected.take() {
            if self.state.engine.delete_panel(index) {
                self.refresh_conflicts();
            }
        }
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

    /// Saves the project. The storage wiring lands with the recovery task;
    /// until then it reports the status line.
    pub fn save(&mut self) -> Result<(), String> {
        self.state.status_message = Some("Saving is not wired yet".to_string());
        Ok(())
    }

    /// The keyboard map, applied to every key down/up on the root view.
    ///
    /// Key decision (the spec assigns D to both movement and deletion):
    /// D moves the panel RIGHT, matching the WASD convention and story 49's
    /// screen-aligned movement; deletion happens on Delete/Backspace (and
    /// the toolbar button), which keeps both stories satisfiable.
    fn on_key(&mut self, key: &str, modifiers: &gpui::Modifiers) {
        // Shift tracking drives the collision bypass for the duration of a
        // gesture.
        self.state.shift_held = modifiers.shift;
        // Guarded (modified) arms come first: a plain "s" arm would swallow
        // cmd+s otherwise.
        match key {
            "z" if modifiers.platform && modifiers.shift => self.redo(),
            "z" if modifiers.platform => self.undo(),
            "s" if modifiers.platform => {
                let _ = self.save();
            }
            "w" => self.move_selected_by(KeyboardMove::Up),
            "s" => self.move_selected_by(KeyboardMove::Down),
            "a" => self.move_selected_by(KeyboardMove::Left),
            "d" => self.move_selected_by(KeyboardMove::Right),
            "up" => self.move_selected_by(KeyboardMove::Up),
            "down" => self.move_selected_by(KeyboardMove::Down),
            "left" => self.move_selected_by(KeyboardMove::Left),
            "right" => self.move_selected_by(KeyboardMove::Right),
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
                } else if self.state.fullscreen {
                    self.toggle_fullscreen();
                }
            }
            _ => {}
        }
    }

    /// Toggles fullscreen mode: hides the surrounding interface. Escape
    /// restores it.
    pub fn toggle_fullscreen(&mut self) {
        self.state.fullscreen = !self.state.fullscreen;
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
        let to = Camera::for_view(
            view,
            &self.state.engine.project().room,
            self.viewport_size(),
        );
        self.animate_to(to, cx);
    }

    /// Frames the whole room from the current direction.
    pub fn fit_room(&mut self, cx: &mut Context<Self>) {
        let mut to = self.state.camera;
        to.fit_room(&self.state.engine.project().room, self.viewport_size());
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

    /// The resize handles of the selected panel: one per unlocked dimension
    /// of the nearest camera-facing face, positioned on the camera-side
    /// edge of that face. Recomputed on every call — the camera is part of
    /// the input, so orbiting rebuilds them.
    pub fn resize_handles(&self) -> Vec<ResizeHandle> {
        let Some(index) = self.state.selected else {
            return Vec::new();
        };
        let Some(panel) = self.state.engine.panel(index) else {
            return Vec::new();
        };
        let aabb = panel.aabb();
        let normal = nearest_face(&aabb, &self.state.camera);
        let camera_position = self.state.camera.position();
        let face_center = aabb.center();
        normal
            .other_two()
            .into_iter()
            .filter(|axis| !self.dimension_locked(panel, *axis))
            .map(|axis| {
                let index = axis.index();
                // The handle sits on the edge of the face the camera is on:
                // half the panel's extent along the axis, camera-side.
                let half = aabb.size().component(index) / 2.0;
                let toward_camera = camera_position.component(index) - face_center.component(index);
                let side = if toward_camera >= 0.0 { 1.0 } else { -1.0 };
                let normal_index = normal.index();
                let mut position = face_center;
                position =
                    position.with_component(index, face_center.component(index) + side * half);
                position = position.with_component(normal_index, {
                    // On the face's plane: the face centre's normal coordinate
                    // is the panel centre; use the face plane itself.
                    if camera_position.component(normal_index)
                        >= face_center.component(normal_index)
                    {
                        aabb.max.component(normal_index)
                    } else {
                        aabb.min.component(normal_index)
                    }
                });
                ResizeHandle { axis, position }
            })
            .collect()
    }

    /// Whether the panel dimension running along `axis` is locked.
    fn dimension_locked(&self, panel: &Panel, axis: Axis) -> bool {
        if panel.axis_for_length() == axis {
            panel.locks.length
        } else if panel.axis_for_width() == axis {
            panel.locks.width
        } else {
            panel.locks.thickness
        }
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
        self.state.camera = Camera::for_view(self.state.engine.view(), &room, viewport);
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
                self.state
                    .camera
                    .fit_room(&self.state.engine.project().room, size);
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
                    cx.listener(|this, event: &gpui::KeyDownEvent, _window, _cx| {
                        this.on_key(&event.keystroke.key, &event.keystroke.modifiers);
                    }),
                )
                .on_key_up(cx.listener(|this, event: &gpui::KeyUpEvent, _window, _cx| {
                    // Shift released: the bypass ends with the gesture.
                    this.state.shift_held = event.keystroke.modifiers.shift;
                }))
        };
        let viewport = Viewport::render(&self.state, self.hover, self.canvas_bounds.clone(), cx);
        let shell = if self.state.fullscreen {
            // Fullscreen hides the surrounding interface entirely.
            div().size_full().child(viewport)
        } else {
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(Toolbar::render(&self.state, cx))
                .child(viewport)
                .child(StatusLine::render(&self.state))
        };
        let shell = keyboard.size_full().child(shell);
        if self.state.settings.is_some() {
            // The settings modal overlays the scene.
            shell.child(crate::app::settings::modal(self, cx))
        } else {
            shell
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Axis, CollisionMode, Material, Project, Room};
    use crate::engine::movement::{KeyboardMove, MoveDirection};
    use crate::engine::Engine;
    use crate::geometry::Vec3;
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
    fn moving_with_shift_bypasses_the_collision_check() {
        let mut r = root();
        // Two overlapping panels.
        let first = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        // The placement selects the newest panel; move the first one.
        r.state.selected = Some(first);
        r.state.shift_held = true;
        let before = r.state.engine.panel(first).unwrap().position;
        r.move_selected_by(KeyboardMove::Right);
        let after = r.state.engine.panel(first).unwrap().position;
        assert!(
            (after.x - before.x - 1.0).abs() < 1e-9,
            "shift bypassed the check"
        );
        // The conflict remains after Shift is released.
        r.state.shift_held = false;
        r.refresh_conflicts();
        assert!(r.state.conflicts.conflicting.contains(&first));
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
    fn undoing_a_conflicting_move_restores_the_position_and_clears_the_conflict() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0))
            .unwrap();
        // The placement selects the newest panel; move the first one.
        r.state.selected = Some(index);
        let before = r.state.engine.panel(index).unwrap().position;
        r.state.shift_held = true;
        r.move_selected_by(KeyboardMove::Right);
        r.state.shift_held = false;
        r.refresh_conflicts();
        assert!(r.state.conflicts.conflicting.contains(&index));
        r.undo();
        r.refresh_conflicts();
        assert_eq!(r.state.engine.panel(index).unwrap().position, before);
    }

    #[test]
    fn a_locked_dimension_has_no_resize_handle() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let handles = r.resize_handles();
        assert!(
            !handles.iter().any(|h| h.axis == Axis::Z),
            "the locked thickness must not produce a handle"
        );
    }

    #[test]
    fn an_unlocked_dimension_produces_a_resize_handle() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let handles = r.resize_handles();
        assert!(
            handles.iter().any(|h| h.axis == Axis::X),
            "the unlocked length must produce a handle"
        );
        assert!(
            handles.iter().any(|h| h.axis == Axis::Y),
            "the unlocked width must produce a handle"
        );
    }

    #[test]
    fn the_resize_handles_follow_the_camera() {
        let mut r = root();
        let index = r
            .add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0))
            .unwrap();
        r.state.selected = Some(index);
        let before = r.resize_handles();
        // Orbit the camera to the opposite side; the handles are rebuilt on
        // the camera-facing edges, so their positions change.
        r.state.camera.orbit(std::f64::consts::PI, 0.0);
        let after = r.resize_handles();
        assert_ne!(before.len(), 0, "there must be handles to begin with");
        assert_ne!(
            before.iter().map(|h| h.position).collect::<Vec<_>>(),
            after.iter().map(|h| h.position).collect::<Vec<_>>(),
            "the handles must be rebuilt when the camera moves"
        );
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
    fn fullscreen_toggles() {
        let mut r = root();
        assert!(!r.state.fullscreen);
        r.toggle_fullscreen();
        assert!(r.state.fullscreen);
        r.toggle_fullscreen();
        assert!(!r.state.fullscreen);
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
