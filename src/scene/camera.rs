use crate::document::{Room, View};
use crate::geometry::Vec3;

/// The viewport size used by the camera, pick and describe tests.
/// The standard views fit the room to this viewport, so the framing
/// assertions are meaningful.
///
/// It is `pub` and re-exported from `scene` so that every test module
/// in the crate can use it — `pick.rs`, `describe.rs`, and the app layer's
/// `root.rs` all need it.
pub const VIEWPORT: (f64, f64) = (1000.0, 800.0);

/// How close the camera may come to its target. Zoom is clamped here, so
/// the camera never reaches the target.
const MIN_DISTANCE: f64 = 10.0;

/// The camera: an orbit camera around a target, with a field of view.
/// `position` = `target` + spherical(`yaw`, `pitch`) * `distance`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The orbit centre (the room centre for standard views).
    pub target: Vec3,
    /// The orbit radius, in millimetres.
    pub distance: f64,
    /// Horizontal rotation, in radians.
    pub yaw: f64,
    /// Vertical rotation, in radians; positive puts the camera higher.
    /// Clamped to ±(π/2 − 0.01) so the up vector stays well defined.
    pub pitch: f64,
    /// The vertical field of view, in degrees.
    pub fov_degrees: f64,
}

/// The pitch limit: never look exactly straight up or down.
const PITCH_LIMIT: f64 = std::f64::consts::FRAC_PI_2 - 0.01;

impl Camera {
    /// A camera for a standard view, framing the whole room. The viewport
    /// size is a parameter because the fit accounts for the aspect ratio.
    pub fn for_view(view: View, room: &Room, viewport: (f64, f64)) -> Camera {
        let yaw;
        let pitch;
        match view {
            // Front: camera on the -Y side looking toward +Y.
            View::Front => {
                yaw = -std::f64::consts::FRAC_PI_2;
                pitch = 0.0;
            }
            // Rear: camera on the +Y side looking toward -Y.
            View::Rear => {
                yaw = std::f64::consts::FRAC_PI_2;
                pitch = 0.0;
            }
            // Top: camera above, looking down.
            View::Top => {
                yaw = -std::f64::consts::FRAC_PI_2;
                pitch = PITCH_LIMIT;
            }
            // Bottom: camera below, looking up.
            View::Bottom => {
                yaw = -std::f64::consts::FRAC_PI_2;
                pitch = -PITCH_LIMIT;
            }
            // Perspective: an isometric-like orbit from the room's
            // front-right corner (the Front view's right side), looking
            // down. The yaw sign is pinned by the keyboard-movement test:
            // screen-right's dominant axis must be +X.
            View::Perspective => {
                yaw = -std::f64::consts::FRAC_PI_4;
                pitch = 0.5;
            }
        }
        let mut camera = Camera {
            target: Vec3::ZERO,
            distance: MIN_DISTANCE,
            yaw,
            pitch,
            fov_degrees: 50.0,
        };
        camera.fit_room(room, viewport);
        camera
    }

    /// The camera's position in the room.
    pub fn position(&self) -> Vec3 {
        self.target + Camera::offset_direction(self.yaw, self.pitch) * self.distance
    }

    /// From the camera toward the target, normalized.
    pub fn view_direction(&self) -> Vec3 {
        (self.target - self.position()).normalized()
    }

    /// Rotates the camera around its target. `dx` is a horizontal rotation
    /// in radians (positive turns the camera to the right, decreasing yaw);
    /// `dy` is a vertical rotation in radians (positive pitches the camera
    /// up, increasing the height of the camera position).
    pub fn orbit(&mut self, dx: f64, dy: f64) {
        self.yaw -= dx;
        self.pitch = (self.pitch + dy).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Changes the distance by a multiplicative factor, clamped to a minimum
    /// so the camera never reaches the target.
    pub fn zoom(&mut self, factor: f64) {
        self.distance = (self.distance * factor).max(MIN_DISTANCE);
    }

    /// Moves the target in the camera's screen plane. `dx`/`dy` are in
    /// millimetres along the camera's right/up vectors.
    pub fn pan(&mut self, dx: f64, dy: f64) {
        let (right, up) = self.screen_basis();
        self.target = self.target + right * dx + up * dy;
    }

    /// Restores the overview: target back to the room centre, distance so
    /// that every corner of the room projects inside the viewport.
    ///
    /// The fit uses the room's bounding sphere against the smaller of the
    /// two half-angles. The sphere subtends a half-angle of asin(r/d) from
    /// the camera, so d ≥ r / sin(min half-angle) keeps every point of the
    /// sphere — every room corner — inside the frustum, for ANY camera
    /// direction and aspect ratio.
    pub fn fit_room(&mut self, room: &Room, viewport: (f64, f64)) {
        self.target = room.bounds().center();
        let bounds = room.bounds();
        let half_diagonal = bounds.size().length() / 2.0;
        let fov_v = self.fov_degrees.to_radians();
        let aspect = viewport.0 / viewport.1;
        let fov_h = 2.0 * ((fov_v / 2.0).tan() * aspect).atan();
        let min_half_angle = fov_v.min(fov_h) / 2.0;
        self.distance = (half_diagonal / min_half_angle.sin()) * 1.05; // 5% margin
    }

    /// World point → screen pixels. The screen origin is the TOP-LEFT
    /// corner, so the result is in `0..viewport.0 × 0..viewport.1`.
    /// Returns `None` when the point is behind the camera.
    pub fn project(&self, world: Vec3, viewport: (f64, f64)) -> Option<(f64, f64)> {
        let (right, up, forward, tan_h, tan_v) = self.basis(viewport);
        let rel = world - self.position();
        let depth = rel.dot(forward);
        if depth <= 0.0 {
            return None;
        }
        let ndc_x = (rel.dot(right) / depth) / tan_h;
        let ndc_y = (rel.dot(up) / depth) / tan_v;
        Some((
            (0.5 + ndc_x / 2.0) * viewport.0,
            (0.5 - ndc_y / 2.0) * viewport.1,
        ))
    }

    /// Screen pixel → (ray origin, ray direction). Inverse of `project`
    /// along the ray.
    pub fn unproject(&self, screen: (f64, f64), viewport: (f64, f64)) -> Option<(Vec3, Vec3)> {
        let (right, up, forward, tan_h, tan_v) = self.basis(viewport);
        let ndc_x = (screen.0 / viewport.0) * 2.0 - 1.0;
        let ndc_y = (0.5 - screen.1 / viewport.1) * 2.0;
        let direction = forward + right * (ndc_x * tan_h) + up * (ndc_y * tan_v);
        Some((self.position(), direction.normalized()))
    }

    /// The world-space (right, up) vectors of the camera's screen plane.
    /// The app layer passes these to `keyboard_move_axes`.
    pub fn screen_basis(&self) -> (Vec3, Vec3) {
        let (right, up, _, _, _) = self.basis((1000.0, 1000.0));
        (right, up)
    }

    /// Keeps the camera outside the room: if the camera's position would end
    /// up inside the room's box, it is pulled back to the room's surface
    /// along the view ray. The camera does not pass through walls.
    pub fn constrain_to_room(&mut self, room: &Room) {
        let bounds = room.bounds();
        let direction = Camera::offset_direction(self.yaw, self.pitch);
        // The camera sits at target + direction * distance. Find the largest
        // t for which the ray leaves the room's box, and stand just outside.
        let t_exit = ray_box_exit(self.target, direction, &bounds);
        if t_exit <= self.distance {
            return; // already outside the box
        }
        self.distance = t_exit + 1.0; // 1 mm margin off the wall
    }

    /// The camera basis: (right, up, forward) and the half-view tangents.
    fn basis(&self, viewport: (f64, f64)) -> (Vec3, Vec3, Vec3, f64, f64) {
        let forward = self.view_direction();
        // A world-up reference that stays defined when looking straight down.
        let world_up = if forward.z.abs() > 0.999 {
            Vec3::new(0.0, 1.0, 0.0)
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        };
        let right = forward.cross(world_up).normalized();
        let up = right.cross(forward);
        let tan_v = (self.fov_degrees.to_radians() / 2.0).tan();
        let tan_h = tan_v * (viewport.0 / viewport.1);
        (right, up, forward, tan_h, tan_v)
    }

    /// The unit vector from the target toward the camera for yaw/pitch.
    fn offset_direction(yaw: f64, pitch: f64) -> Vec3 {
        Vec3::new(
            pitch.cos() * yaw.cos(),
            pitch.cos() * yaw.sin(),
            pitch.sin(),
        )
    }
}

/// The exit parameter t of the ray `origin + direction * t` leaving the box,
/// for an origin inside the box (the target is the room centre). Returns 0
/// when the ray misses the box.
fn ray_box_exit(origin: Vec3, direction: Vec3, bounds: &crate::geometry::Aabb) -> f64 {
    let mut t_exit = f64::INFINITY;
    for axis in 0..3 {
        let d = direction.component(axis);
        if d.abs() < 1e-9 {
            continue;
        }
        let o = origin.component(axis);
        let (lo, hi) = (bounds.min.component(axis), bounds.max.component(axis));
        let t1 = (lo - o) / d;
        let t2 = (hi - o) / d;
        t_exit = t_exit.min(t1.max(t2));
    }
    if t_exit.is_infinite() {
        0.0
    } else {
        t_exit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Vec3;

    #[test]
    fn a_standard_view_frames_the_whole_room() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        // Every corner of the room must project inside the viewport.
        for corner in [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(4000.0, 0.0, 0.0),
            Vec3::new(0.0, 3000.0, 0.0),
            Vec3::new(4000.0, 3000.0, 0.0),
            Vec3::new(0.0, 0.0, 2500.0),
            Vec3::new(4000.0, 0.0, 2500.0),
            Vec3::new(0.0, 3000.0, 2500.0),
            Vec3::new(4000.0, 3000.0, 2500.0),
        ] {
            let screen = camera
                .project(corner, VIEWPORT)
                .unwrap_or_else(|| panic!("corner {corner:?} must be visible in the standard view"));
            assert!(
                screen.0 >= 0.0 && screen.0 <= VIEWPORT.0,
                "corner {corner:?} projects to x={} outside the viewport",
                screen.0
            );
            assert!(
                screen.1 >= 0.0 && screen.1 <= VIEWPORT.1,
                "corner {corner:?} projects to y={} outside the viewport",
                screen.1
            );
        }
    }

    #[test]
    fn a_standard_view_of_a_bigger_room_needs_more_distance() {
        let small = Room::new(2000.0, 2000.0, 2000.0).unwrap();
        let large = Room::new(8000.0, 8000.0, 8000.0).unwrap();
        let a = Camera::for_view(View::Front, &small, VIEWPORT);
        let b = Camera::for_view(View::Front, &large, VIEWPORT);
        assert!(b.distance > a.distance, "a bigger room needs the camera further away");
    }

    #[test]
    fn the_front_view_looks_along_the_depth_axis() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let dir = camera.view_direction();
        assert!(dir.y.abs() > 0.9, "the front view looks along Y, got {dir:?}");
        assert!(dir.x.abs() < 0.01 && dir.z.abs() < 0.01);
    }

    #[test]
    fn the_top_view_looks_down_and_the_bottom_view_looks_up() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let top = Camera::for_view(View::Top, &room, VIEWPORT).view_direction();
        assert!(top.z < -0.9, "the top view looks down, got {top:?}");
        let bottom = Camera::for_view(View::Bottom, &room, VIEWPORT).view_direction();
        assert!(bottom.z > 0.9, "the bottom view looks up, got {bottom:?}");
    }

    #[test]
    fn orbiting_changes_the_view_direction_but_keeps_the_target() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let before = camera.view_direction();
        let target = camera.target;
        camera.orbit(0.5, 0.2);
        assert_ne!(before, camera.view_direction());
        assert_eq!(target, camera.target, "orbiting does not move the target");
    }

    #[test]
    fn zooming_reduces_the_distance_and_is_clamped() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let before = camera.distance;
        camera.zoom(0.5);
        assert!(camera.distance < before);
        for _ in 0..1000 {
            camera.zoom(0.1);
        }
        assert!(camera.distance > 0.0, "the camera never reaches the target");
    }

    #[test]
    fn fitting_the_room_restores_the_overview() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let fitted = camera.clone();
        camera.zoom(0.2);
        camera.pan(500.0, 500.0);
        camera.fit_room(&room, VIEWPORT);
        assert_eq!(camera.distance, fitted.distance);
        assert_eq!(camera.target, fitted.target);
    }

    #[test]
    fn projecting_and_unprojecting_round_trips() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let point = Vec3::new(2000.0, 1500.0, 1250.0);
        let screen = camera.project(point, VIEWPORT).unwrap();
        let (origin, dir) = camera.unproject(screen, VIEWPORT).unwrap();
        let t = point.sub(origin).dot(dir) / dir.dot(dir);
        let back = origin.add(dir * t);
        assert!((back.x - point.x).abs() < 1.0, "round trip x: {back:?}");
        assert!((back.y - point.y).abs() < 1.0, "round trip y: {back:?}");
        assert!((back.z - point.z).abs() < 1.0, "round trip z: {back:?}");
    }
}
