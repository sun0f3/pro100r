use crate::app::status_line::{StatusLine, status_text};
use crate::app::toolbar::Toolbar;
use crate::app::viewport::{Gesture, Viewport};
use crate::app::{AppState, PanelSettingsState};
use crate::document::{Axis, Orientation, Panel};
use crate::engine::{EditKind, Engine};
use crate::engine::collision::EngineConflictReport;
use crate::geometry::Vec3;
use crate::scene::camera::{Camera, VIEWPORT};
use crate::scene::pick::{ActiveSurface, nearest_face};
use gpui::{Context, Render, Window, div, prelude::*, Styled};

/// The editor root view: toolbar, 3D viewport, and status line.
pub struct RootView {
    pub state: AppState,
    /// The active mouse gesture on the viewport. Interaction bookkeeping is
    /// view-local, not part of the document state.
    pub interaction: Gesture,
    /// The viewport size the camera was last fitted to, so the camera
    /// refits when the window is resized but not on every frame.
    fitted_viewport: Option<(f64, f64)>,
}

impl RootView {
    /// A root view for the engine's project: perspective camera fitted to
    /// the room, no selection, not armed, empty conflicts.
    pub fn new(engine: Engine) -> Self {
        let camera = Camera::for_view(crate::document::View::Perspective, &engine.project().room, VIEWPORT);
        let room = engine.project().room;
        let conflicts = EngineConflictReport::build(engine.panels(), &room, engine.collision_mode());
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
            fitted_viewport: None,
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
        let Some(index) = self.state.selected else { return; };
        match settings.apply() {
            Some(panel) => {
                self.state.engine.replace_panel(index, panel, EditKind::Properties);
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

    /// Refits the camera when the viewport size changed (window resize).
    fn refit_if_resized(&mut self, window: &Window) {
        let size = window.viewport_size();
        let viewport = (size.width.to_f64(), size.height.to_f64());
        if self.fitted_viewport != Some(viewport) {
            self.state.camera.fit_room(&self.state.engine.project().room, viewport);
            self.fitted_viewport = Some(viewport);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Axis, Material, Project, Room};
    use crate::engine::Engine;
    use crate::geometry::Vec3;
    use crate::scene::pick::ActiveSurface;

    fn root() -> RootView {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        RootView::new(Engine::new(Project::new("Test", room)))
    }

    #[test]
    fn adding_a_panel_uses_the_standard_size() {
        let mut r = root();
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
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
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
        let p = r.state.engine.panel(index).unwrap();
        // The click point is on the floor plane; the panel's centre is at the
        // click point in the two in-plane axes.
        assert_eq!(p.position.x, 1000.0);
        assert_eq!(p.position.y, 1000.0);
        // The panel rests ON the floor, so its centre is half a thickness above
        // the click point. The click point is on the surface, not at the centre.
        assert_eq!(p.position.z, 8.0, "the panel sits on the floor with half its thickness below the centre");
        assert_eq!(p.aabb().min.z, 0.0, "the panel rests on the floor");
    }

    #[test]
    fn the_new_panel_is_parallel_to_the_chosen_surface() {
        let mut r = root();
        // The ceiling's normal is along Z, so a panel placed there lies flat:
        // its thickness runs along Z.
        let index = r.add_panel_at(ActiveSurface::Ceiling, Vec3::new(1000.0, 1000.0, 2500.0)).unwrap();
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
        r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
        assert!(!r.state.arming_add_panel, "the Add Panel button must deactivate after one panel");
    }

    #[test]
    fn a_panel_near_a_corner_is_aligned_to_the_far_wall() {
        let mut r = root();
        // Clicking very close to the origin corner: the panel's near edge is
        // within half its width of the X=0 wall, so it aligns flush against
        // the wall on each in-plane axis.
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(10.0, 10.0, 0.0)).unwrap();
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
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0)).unwrap();
        let p = r.state.engine.panel(index).unwrap();
        let b = p.aabb();
        assert_eq!(b.center().x, 2000.0, "a panel away from the corners keeps its position");
        assert_eq!(b.center().y, 1500.0);
    }

    #[test]
    fn a_panel_created_in_conflict_is_marked_immediately() {
        let mut r = root();
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
        // Add a second panel in the same place.
        let second = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
        r.refresh_conflicts();
        assert!(r.state.conflicts.conflicting.contains(&index));
        assert!(r.state.conflicts.conflicting.contains(&second));
    }

    #[test]
    fn cancelling_the_settings_leaves_the_panel_unchanged() {
        let mut r = root();
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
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
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(r.state.engine.panel(index).unwrap()));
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
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(1000.0, 1000.0, 0.0)).unwrap();
        r.state.settings = Some(PanelSettingsState::from_panel(r.state.engine.panel(index).unwrap()));
        let s = r.state.settings.as_mut().unwrap();
        assert!(s.thickness_editable() == false, "thickness is locked on a new panel");
        s.panel.locks.thickness = false;
        assert!(s.thickness_editable(), "an unlocked thickness is editable");
    }

    #[test]
    fn a_mouse_drag_does_not_change_the_normal_axis() {
        // A floor-resting panel under the default perspective camera faces
        // the camera with its TOP face (normal along Z), so a drag moves the
        // panel across the floor — in X and Y — and never along Z.
        let mut r = root();
        let index = r.add_panel_at(ActiveSurface::Floor, Vec3::new(2000.0, 1500.0, 0.0)).unwrap();
        r.state.selected = Some(index);
        let delta = r.drag_delta(Vec3::new(50.0, 50.0, 50.0));
        let normal = nearest_face(&r.state.engine.panel(index).unwrap().aabb(), &r.state.camera);
        assert_eq!(normal, Axis::Z, "the fixture must face the camera with its top face");
        assert_eq!(delta.component(normal.index()), 0.0, "the normal axis must not change");
        assert_ne!(delta.x, 0.0, "the in-plane axes do change");
        assert_ne!(delta.y, 0.0, "the in-plane axes do change");
    }
}

impl Render for RootView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.refit_if_resized(window);
        let viewport = Viewport::new(&self.state, cx);
        let shell = if self.state.fullscreen {
            // Fullscreen hides the surrounding interface entirely.
            div().size_full().child(viewport)
        } else {
            div()
                .size_full()
                .flex()
                .flex_col()
                .child(Toolbar::new(&self.state, cx))
                .child(viewport)
                .child(StatusLine::new(&self.state))
        };
        if self.state.settings.is_some() {
            // The settings modal overlays the scene.
            shell.child(crate::app::settings::modal(self, cx))
        } else {
            shell
        }
    }
}
