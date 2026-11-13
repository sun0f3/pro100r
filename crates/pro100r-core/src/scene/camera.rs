use crate::document::{Room, View};
use crate::geometry::{Aabb, Vec3};
use crate::scene::matrix::Mat4;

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

/// How far the camera may zoom out.
const MAX_DISTANCE: f64 = 1.0e7;

/// How close a polygon may come to the camera before it is clipped, in
/// millimetres. Anything nearer is behind the near plane and is cut away.
const NEAR_DEPTH: f64 = 0.5;

/// How the camera turns world points into screen coordinates.
///
/// Perspective divides by depth, so parallel world lines converge. The
/// standard views use a parallel projection: equal world lengths map to equal
/// screen lengths at any depth, and parallel lines stay parallel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Projection {
    Perspective,
    Orthographic,
}

/// The camera: an orbit camera around a target, with a field of view.
/// `position` = `target` + spherical(`yaw`, `pitch`) * `distance`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The orbit centre (the room centre for standard views).
    pub target: Vec3,
    /// The orbit radius, in millimetres. For an orthographic camera this also
    /// sets the visible world height: `distance * tan(fov / 2)`.
    pub distance: f64,
    /// Horizontal rotation, in radians.
    pub yaw: f64,
    /// Vertical rotation, in radians; positive puts the camera higher.
    /// Clamped to ±(π/2 − 0.01) so the up vector stays well defined.
    pub pitch: f64,
    /// The vertical field of view, in degrees.
    pub fov_degrees: f64,
    /// Perspective or orthographic projection.
    pub projection: Projection,
}

/// The pitch limit: never look exactly straight up or down.
const PITCH_LIMIT: f64 = std::f64::consts::FRAC_PI_2 - 0.01;

impl Camera {
    /// A camera for a standard view, framing the whole room. The viewport
    /// size is a parameter because the fit accounts for the aspect ratio.
    pub fn for_view(view: View, room: &Room, viewport: (f64, f64)) -> Camera {
        Camera::for_view_in(view, room, viewport, ViewInsets::default())
    }

    /// [`Camera::for_view`] for a viewport with insets: the room is framed
    /// inside the free area, the projection still covers the whole viewport.
    pub fn for_view_in(
        view: View,
        room: &Room,
        viewport: (f64, f64),
        insets: ViewInsets,
    ) -> Camera {
        let (yaw, pitch) = match view {
            // Front: camera on the -Y side looking toward +Y.
            View::Front => (-std::f64::consts::FRAC_PI_2, 0.0),
            // Rear: camera on the +Y side looking toward -Y.
            View::Rear => (std::f64::consts::FRAC_PI_2, 0.0),
            // Top: camera above, looking down.
            View::Top => (-std::f64::consts::FRAC_PI_2, PITCH_LIMIT),
            // Bottom: camera below, looking up.
            View::Bottom => (-std::f64::consts::FRAC_PI_2, -PITCH_LIMIT),
            // Perspective: an isometric-like orbit from the room's
            // front-right corner (the Front view's right side), looking
            // down. The yaw sign is pinned by the keyboard-movement test:
            // screen-right's dominant axis must be +X.
            View::Perspective => (-std::f64::consts::FRAC_PI_4, 0.5),
        };
        // Every standard view is an orthographic projection; only
        // Perspective uses a perspective camera.
        let projection = match view {
            View::Perspective => Projection::Perspective,
            _ => Projection::Orthographic,
        };
        let mut camera = Camera {
            target: Vec3::ZERO,
            distance: MIN_DISTANCE,
            yaw,
            pitch,
            fov_degrees: 50.0,
            projection,
        };
        camera.fit_room_in(room, viewport, insets);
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
        self.distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Multiplies the distance by `factor` while keeping `anchor` on the same
    /// pixel. This is the zoom-to-cursor behaviour every CAD app has.
    pub fn zoom_at(&mut self, factor: f64, anchor: Option<Vec3>) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let new_distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
        if let Some(anchor) = anchor {
            let k = new_distance / self.distance;
            self.target = anchor + (self.target - anchor) * k;
        }
        self.distance = new_distance;
    }

    /// Half the visible height at the target distance.
    pub fn half_height(&self) -> f64 {
        self.distance * (self.fov_degrees.to_radians() * 0.5).tan()
    }

    /// Pans by a screen delta in pixels: `dx`/`dy` are the pointer's motion,
    /// so the model follows the cursor at the same rate at any zoom level.
    pub fn pan_pixels(&mut self, dx: f64, dy: f64, viewport: (f64, f64)) {
        let (right, up) = self.screen_basis();
        let k = 2.0 * self.half_height() / viewport.1.max(1.0);
        self.target = self.target - right * (dx * k) + up * (dy * k);
    }

    /// The world point's depth along the view direction.
    pub fn depth(&self, point: Vec3) -> f64 {
        (point - self.position()).dot(self.view_direction())
    }

    /// Clips a polygon against the near plane. Points in front of the camera
    /// survive; edges crossing the plane are cut at the intersection. The
    /// result may be empty (the whole polygon is behind the camera).
    ///
    /// An orthographic projection has no near plane: the camera is a direction,
    /// not a viewpoint, so geometry behind it still projects. This also keeps
    /// standard views intact when zooming the camera inside the room.
    pub fn clip_polygon_near(&self, points: &[Vec3]) -> Vec<Vec3> {
        if points.is_empty() {
            return Vec::new();
        }
        if self.is_orthographic() {
            return points.to_vec();
        }
        let mut out: Vec<Vec3> = Vec::with_capacity(points.len() + 1);
        let push = |point: Vec3, out: &mut Vec<Vec3>| {
            if out
                .last()
                .is_none_or(|last| (point - *last).length() > 1e-9)
            {
                out.push(point);
            }
        };
        for i in 0..points.len() {
            let a = points[i];
            let b = points[(i + 1) % points.len()];
            let da = self.depth(a) - NEAR_DEPTH;
            let db = self.depth(b) - NEAR_DEPTH;
            if da >= 0.0 {
                push(a, &mut out);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let t = da / (da - db);
                push(a + (b - a) * t, &mut out);
            }
        }
        // A segment's first and last point are the same edge; the closing
        // intersection was already pushed at the start.
        if out.len() > 1 && (out[0] - out[out.len() - 1]).length() <= 1e-9 {
            out.pop();
        }
        out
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
        self.fit_bounds(&room.bounds(), viewport);
    }

    /// [`Camera::fit_room`] for a viewport whose edges are partly covered by
    /// Dockers: the room is framed inside the free area.
    pub fn fit_room_in(&mut self, room: &Room, viewport: (f64, f64), insets: ViewInsets) {
        self.fit_bounds_in(&room.bounds(), viewport, insets);
    }

    /// Fits `bounds` in the viewport, keeping the current orientation. The
    /// fit uses the bounding sphere against the smaller of the horizontal
    /// and vertical half-angles, so the whole box stays visible for any
    /// aspect ratio.
    pub fn fit_bounds(&mut self, bounds: &Aabb, viewport: (f64, f64)) {
        self.fit_bounds_in(bounds, viewport, ViewInsets::default());
    }

    /// [`Camera::fit_bounds`] for a viewport with insets: the box is sized to
    /// the free area and centred in it, while the projection still covers the
    /// whole viewport.
    ///
    /// The free area is a fraction of the viewport, so the half-angles it
    /// offers are the frustum's half-angles scaled by that fraction: the
    /// vertical one by `free height / viewport height`, the horizontal one by
    /// `free width / viewport height` (the aspect cancels).
    pub fn fit_bounds_in(&mut self, bounds: &Aabb, viewport: (f64, f64), insets: ViewInsets) {
        self.target = bounds.center();
        let half_diagonal = bounds.size().length() / 2.0;
        let tan_v = (self.fov_degrees.to_radians() * 0.5).tan();
        let window_height = viewport.1.max(1.0);
        let (free_width, free_height) = insets.free_size(viewport);
        let half_v = (tan_v * free_height / window_height).atan();
        let half_h = (tan_v * free_width / window_height).atan();
        let min_half_angle = half_v.min(half_h);
        self.distance =
            (half_diagonal / min_half_angle.sin()).clamp(MIN_DISTANCE, MAX_DISTANCE) * 1.05;
        // 5% margin
        //
        // Centre the model in the free area rather than in the window. The
        // pan moves the model by the offset, in the model's screen plane.
        let (dx, dy) = insets.center_offset();
        self.pan_pixels(dx, dy, viewport);
    }

    /// The camera's yaw and pitch in degrees, for the status readout and
    /// automated scenarios.
    pub fn view_angles(&self) -> ViewAngles {
        ViewAngles {
            yaw_deg: wrap_degrees(self.yaw.to_degrees()),
            pitch_deg: self.pitch.to_degrees().clamp(-90.0, 90.0),
        }
    }

    /// World point → screen pixels. The screen origin is the TOP-LEFT
    /// corner, so the result is in `0..viewport.0 × 0..viewport.1`.
    /// Returns `None` when a perspective point is behind the camera; an
    /// orthographic projection has no viewpoint and always projects.
    pub fn project(&self, world: Vec3, viewport: (f64, f64)) -> Option<(f64, f64)> {
        let (right, up, forward, tan_h, tan_v) = self.basis(viewport);
        let rel = world - self.position();
        let depth = rel.dot(forward);
        if self.projection == Projection::Perspective && depth <= 0.0 {
            return None;
        }
        let (ndc_x, ndc_y) = match self.projection {
            Projection::Perspective => (
                (rel.dot(right) / depth) / tan_h,
                (rel.dot(up) / depth) / tan_v,
            ),
            Projection::Orthographic => {
                // A parallel projection has no depth division: the visible
                // world half-height is the same at every depth.
                let half_h = self.distance * tan_v;
                let half_w = self.distance * tan_h;
                (rel.dot(right) / half_w, rel.dot(up) / half_h)
            }
        };
        Some((
            (0.5 + ndc_x / 2.0) * viewport.0,
            (0.5 - ndc_y / 2.0) * viewport.1,
        ))
    }

    /// Screen pixel → (ray origin, ray direction). Inverse of `project`
    /// along the ray. An orthographic ray starts on the camera plane at the
    /// pixel's offset and travels parallel to the view direction; a
    /// perspective ray starts at the camera position.
    pub fn unproject(&self, screen: (f64, f64), viewport: (f64, f64)) -> Option<(Vec3, Vec3)> {
        let (right, up, forward, tan_h, tan_v) = self.basis(viewport);
        let ndc_x = (screen.0 / viewport.0) * 2.0 - 1.0;
        let ndc_y = (0.5 - screen.1 / viewport.1) * 2.0;
        let (origin, direction) = match self.projection {
            Projection::Perspective => (
                self.position(),
                forward + right * (ndc_x * tan_h) + up * (ndc_y * tan_v),
            ),
            Projection::Orthographic => (
                // Start far behind the scene: a parallel ray has no meaningful
                // start point, and this keeps every room point in front of it
                // even when the camera zooms inside the room.
                self.position()
                    + right * (ndc_x * self.distance * tan_h)
                    + up * (ndc_y * self.distance * tan_v)
                    - forward * MAX_DISTANCE,
                forward,
            ),
        };
        Some((origin, direction.normalized()))
    }

    /// True for a parallel projection.
    pub fn is_orthographic(&self) -> bool {
        self.projection == Projection::Orthographic
    }

    /// The world-space (right, up) vectors of the camera's screen plane.
    /// The app layer passes these to `keyboard_move_axes`.
    pub fn screen_basis(&self) -> (Vec3, Vec3) {
        let (right, up, _, _, _) = self.basis((1000.0, 1000.0));
        (right, up)
    }

    /// Near/far planes that keep a scene inside `bounds` visible. In
    /// perspective the near plane stays positive; the orthographic camera may
    /// stand inside the scene, so its near plane may be negative.
    pub fn clip(&self, bounds: &Aabb) -> (f64, f64) {
        let radius = bounds.size().length() * 0.5 + (bounds.center() - self.target).length();
        match self.projection {
            Projection::Perspective => {
                let near = (self.distance - 2.0 * radius)
                    .max(self.distance * 1e-3)
                    .max(NEAR_DEPTH);
                let far = (self.distance + 2.0 * radius + 1.0).max(near + 1.0);
                (near, far)
            }
            Projection::Orthographic => {
                let near = self.distance - 2.0 * radius - 1.0;
                let far = (self.distance + 2.0 * radius + 1.0).max(near + 1.0);
                (near, far)
            }
        }
    }

    /// The view matrix: world → view, the camera looking down −Z.
    pub fn view_matrix(&self) -> Mat4 {
        let (right, up) = self.screen_basis();
        let back = Vec3::ZERO - self.view_direction();
        let eye = self.position();
        Mat4([
            [right.x, up.x, back.x, 0.0],
            [right.y, up.y, back.y, 0.0],
            [right.z, up.z, back.z, 0.0],
            [-right.dot(eye), -up.dot(eye), -back.dot(eye), 1.0],
        ])
    }

    /// The projection matrix: depth 0 at the near plane and 1 at the far one.
    pub fn projection_matrix(&self, aspect: f64, near: f64, far: f64) -> Mat4 {
        let aspect = if aspect.is_finite() && aspect > 1e-6 {
            aspect
        } else {
            1.0
        };
        let near = near.max(-1e9);
        let far = far.max(near + 1e-6);
        let tan_v = (self.fov_degrees.to_radians() * 0.5).tan();
        match self.projection {
            Projection::Perspective => {
                let f = 1.0 / tan_v;
                Mat4([
                    [f / aspect, 0.0, 0.0, 0.0],
                    [0.0, f, 0.0, 0.0],
                    [0.0, 0.0, far / (near - far), -1.0],
                    [0.0, 0.0, near * far / (near - far), 0.0],
                ])
            }
            Projection::Orthographic => {
                let half_h = self.distance * tan_v;
                let half_w = half_h * aspect;
                Mat4([
                    [1.0 / half_w, 0.0, 0.0, 0.0],
                    [0.0, 1.0 / half_h, 0.0, 0.0],
                    [0.0, 0.0, 1.0 / (near - far), 0.0],
                    [0.0, 0.0, near / (near - far), 1.0],
                ])
            }
        }
    }

    /// The CPU view-projection: depth 0 near, 1 far.
    pub fn view_projection(&self, aspect: f64, bounds: &Aabb) -> Mat4 {
        let (near, far) = self.clip(bounds);
        self.projection_matrix(aspect, near, far)
            .mul(&self.view_matrix())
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

/// The insets of the viewport rectangle, in logical pixels: the part of the
/// window the Dockers cover. Projection and picking ignore them — the scene
/// owns the whole rectangle — but the fit frames the model inside the free
/// area, so a Docker never eats the model.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewInsets {
    pub top: f64,
    pub bottom: f64,
    pub left: f64,
    pub right: f64,
}

impl ViewInsets {
    /// The size of the area the Dockers leave free, never smaller than a
    /// pixel so the fit stays defined in a collapsed window.
    pub fn free_size(&self, viewport: (f64, f64)) -> (f64, f64) {
        (
            (viewport.0 - self.left - self.right).max(1.0),
            (viewport.1 - self.top - self.bottom).max(1.0),
        )
    }

    /// The free area's centre, as an offset from the viewport's centre, in
    /// pixels. Positive `y` is downward, matching screen coordinates.
    pub fn center_offset(&self) -> (f64, f64) {
        (
            (self.left - self.right) / 2.0,
            (self.top - self.bottom) / 2.0,
        )
    }
}

/// A camera's yaw and pitch in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewAngles {
    pub yaw_deg: f64,
    pub pitch_deg: f64,
}

/// Brings an angle in degrees into (-180, 180].
fn wrap_degrees(angle: f64) -> f64 {
    let mut angle = angle % 360.0;
    if angle <= -180.0 {
        angle += 360.0;
    }
    if angle > 180.0 {
        angle -= 360.0;
    }
    angle
}

/// Ease in-out, the curve view transitions use.
pub fn ease_in_out(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        2.0 * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(2) / 2.0
    }
}

impl Camera {
    /// Blends two cameras: target, distance and field of view linearly, yaw
    /// and pitch along the shorter arc. The result is always valid.
    pub fn interpolate(a: &Camera, b: &Camera, t: f64) -> Camera {
        if !t.is_finite() || t <= 0.0 {
            return *a;
        }
        if t >= 1.0 {
            return *b;
        }
        let two_pi = std::f64::consts::TAU;
        let mut dy = (b.yaw - a.yaw) % two_pi;
        if dy > std::f64::consts::PI {
            dy -= two_pi;
        } else if dy < -std::f64::consts::PI {
            dy += two_pi;
        }
        Camera {
            target: a.target + (b.target - a.target) * t,
            distance: a.distance + (b.distance - a.distance) * t,
            yaw: a.yaw + dy * t,
            pitch: a.pitch + (b.pitch - a.pitch) * t,
            fov_degrees: a.fov_degrees + (b.fov_degrees - a.fov_degrees) * t,
            // Two projections cannot be blended meaningfully; switch at the
            // midpoint so the transition reaches the target projection.
            projection: if t < 0.5 { a.projection } else { b.projection },
        }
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
            let screen = camera.project(corner, VIEWPORT).unwrap_or_else(|| {
                panic!("corner {corner:?} must be visible in the standard view")
            });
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
        assert!(
            b.distance > a.distance,
            "a bigger room needs the camera further away"
        );
    }

    #[test]
    fn the_front_view_looks_along_the_depth_axis() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let dir = camera.view_direction();
        assert!(
            dir.y.abs() > 0.9,
            "the front view looks along Y, got {dir:?}"
        );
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
        let fitted = camera;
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

    #[test]
    fn zooming_at_an_anchor_keeps_it_on_the_same_pixel() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let anchor = Vec3::new(1200.0, 800.0, 400.0);
        let before = camera.project(anchor, VIEWPORT).unwrap();
        camera.zoom_at(0.4, Some(anchor));
        let after = camera.project(anchor, VIEWPORT).unwrap();
        assert!(
            (before.0 - after.0).abs() < 0.5,
            "x moved: {before:?} -> {after:?}"
        );
        assert!(
            (before.1 - after.1).abs() < 0.5,
            "y moved: {before:?} -> {after:?}"
        );
    }

    #[test]
    fn panning_uses_the_view_height_not_the_room_width() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let before = camera.target;
        camera.pan_pixels(100.0, 0.0, VIEWPORT);
        let moved = camera.target.sub(before).length();
        let expected = 2.0 * camera.half_height() / VIEWPORT.1 * 100.0;
        assert!((moved - expected).abs() < 1e-6, "{moved} vs {expected}");
    }

    #[test]
    fn fitting_without_insets_is_the_plain_fit() {
        // Pinned against the formula the fit used before the Dockers existed,
        // computed here independently: a zero-inset fit must not drift.
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        camera.fit_bounds_in(&room.bounds(), VIEWPORT, ViewInsets::default());

        let half_diagonal = room.bounds().size().length() / 2.0;
        let fov_v = camera.fov_degrees.to_radians();
        let aspect = VIEWPORT.0 / VIEWPORT.1;
        let fov_h = 2.0 * ((fov_v / 2.0).tan() * aspect).atan();
        let min_half_angle = fov_v.min(fov_h) / 2.0;
        let expected =
            (half_diagonal / min_half_angle.sin()).clamp(MIN_DISTANCE, MAX_DISTANCE) * 1.05;
        assert!(
            (camera.distance - expected).abs() <= expected * 1e-9,
            "the zero-inset fit drifted: {} vs {expected}",
            camera.distance
        );
        assert_eq!(
            camera.target,
            room.bounds().center(),
            "a zero-inset fit must not pan"
        );
    }

    #[test]
    fn the_dockers_pull_the_fit_back() {
        // The free area is smaller than the window, so the room has to be
        // framed from further away — otherwise the Dockers would cut into it.
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let viewport = (1200.0, 800.0);
        let plain = Camera::for_view(View::Perspective, &room, viewport);
        let inset = Camera::for_view_in(
            View::Perspective,
            &room,
            viewport,
            ViewInsets {
                top: 36.0,
                bottom: 36.0,
                ..ViewInsets::default()
            },
        );
        assert!(
            inset.distance > plain.distance + 1.0,
            "the insets must pull the camera back: {} vs {}",
            inset.distance,
            plain.distance
        );
    }

    #[test]
    fn fitting_with_insets_keeps_the_room_inside_the_free_area() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let viewport = (1200.0, 800.0);
        let insets = ViewInsets {
            top: 36.0,
            bottom: 36.0,
            ..ViewInsets::default()
        };
        let (free_width, free_height) = insets.free_size(viewport);
        let camera = Camera::for_view_in(View::Perspective, &room, viewport, insets);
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
                .project(corner, viewport)
                .unwrap_or_else(|| panic!("corner {corner:?} must be visible"));
            assert!(
                screen.1 >= insets.top - 1.0,
                "corner {corner:?} hides under the top Docker at y={}",
                screen.1
            );
            assert!(
                screen.1 <= insets.top + free_height + 1.0,
                "corner {corner:?} hides under the bottom Docker at y={}",
                screen.1
            );
            assert!(
                screen.0 >= -1.0 && screen.0 <= free_width + 1.0,
                "corner {corner:?} leaves the free area at x={}",
                screen.0
            );
        }
    }

    /// With the shipped Dockers (one top, one bottom, equal height) the free
    /// area's centre IS the window's centre, so this only documents the
    /// shipped case: the pan offset is zero and cannot be observed. The
    /// asymmetric case below is the one that would catch a lost pan.
    #[test]
    fn fitting_with_insets_centres_the_room_in_the_free_area() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let viewport = (1200.0, 800.0);
        let insets = ViewInsets {
            top: 36.0,
            bottom: 36.0,
            ..ViewInsets::default()
        };
        let camera = Camera::for_view_in(View::Perspective, &room, viewport, insets);
        let centre = camera.project(room.bounds().center(), viewport).unwrap();
        let (dx, dy) = insets.center_offset();
        let free_centre = (viewport.0 / 2.0 + dx, viewport.1 / 2.0 + dy);
        assert!(
            (centre.0 - free_centre.0).abs() < 0.5 && (centre.1 - free_centre.1).abs() < 0.5,
            "the room centre {centre:?} is not the free area centre {free_centre:?}"
        );
    }

    #[test]
    fn every_standard_view_frames_the_room_inside_the_free_area() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let viewport = (1200.0, 800.0);
        let insets = ViewInsets {
            top: 36.0,
            bottom: 36.0,
            ..ViewInsets::default()
        };
        let (free_width, free_height) = insets.free_size(viewport);
        for view in [
            View::Perspective,
            View::Front,
            View::Rear,
            View::Top,
            View::Bottom,
        ] {
            let camera = Camera::for_view_in(view, &room, viewport, insets);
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
                    .project(corner, viewport)
                    .unwrap_or_else(|| panic!("{view:?}: corner {corner:?} must be visible"));
                assert!(
                    screen.1 >= insets.top - 1.0
                        && screen.1 <= insets.top + free_height + 1.0
                        && screen.0 >= -1.0
                        && screen.0 <= free_width + 1.0,
                    "{view:?}: corner {corner:?} leaves the free area at {screen:?}"
                );
            }
        }
    }

    #[test]
    fn a_left_docker_moves_the_room_right_and_a_right_one_moves_it_left() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let viewport = (1200.0, 800.0);
        let centre = room.bounds().center();
        let left = Camera::for_view_in(
            View::Perspective,
            &room,
            viewport,
            ViewInsets {
                left: 200.0,
                ..ViewInsets::default()
            },
        );
        let right = Camera::for_view_in(
            View::Perspective,
            &room,
            viewport,
            ViewInsets {
                right: 200.0,
                ..ViewInsets::default()
            },
        );
        let left_centre = left.project(centre, viewport).unwrap();
        let right_centre = right.project(centre, viewport).unwrap();
        assert!(
            left_centre.0 > right_centre.0,
            "a left Docker pushes the room right: {left_centre:?} vs {right_centre:?}"
        );
    }

    #[test]
    fn the_fit_keeps_the_room_visible_at_a_narrow_aspect() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let viewport = (400.0, 1200.0);
        let mut camera = Camera::for_view(View::Perspective, &room, viewport);
        camera.fit_bounds(&room.bounds(), viewport);
        for corner in [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(4000.0, 0.0, 0.0),
            Vec3::new(0.0, 3000.0, 0.0),
            Vec3::new(0.0, 0.0, 2500.0),
            Vec3::new(4000.0, 3000.0, 2500.0),
        ] {
            let screen = camera.project(corner, viewport).unwrap();
            assert!(
                screen.0 >= 0.0 && screen.0 <= viewport.0,
                "corner {corner:?} outside at {screen:?}"
            );
            assert!(
                screen.1 >= 0.0 && screen.1 <= viewport.1,
                "corner {corner:?} outside at {screen:?}"
            );
        }
    }

    #[test]
    fn interpolation_takes_the_short_way_round_and_reaches_both_ends() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut a = Camera::for_view(View::Front, &room, VIEWPORT);
        let mut b = a;
        a.yaw = 3.0;
        b.yaw = -3.0;
        let mid = Camera::interpolate(&a, &b, 0.5);
        assert!(
            (mid.yaw.abs() - std::f64::consts::PI).abs() < 0.2,
            "the short way crosses the back, got {}",
            mid.yaw
        );
        assert_eq!(Camera::interpolate(&a, &b, 0.0), a);
        assert_eq!(Camera::interpolate(&a, &b, 1.0), b);
    }

    #[test]
    fn clipping_cuts_a_polygon_crossing_the_near_plane() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let clipped = camera.clip_polygon_near(&[camera.position(), camera.target]);
        assert_eq!(clipped.len(), 2, "the segment is cut at the near plane");
        for point in clipped {
            assert!(camera.depth(point) >= 0.0, "no point is behind the camera");
        }
    }

    #[test]
    fn only_perspective_uses_a_perspective_projection() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        for view in [
            View::Perspective,
            View::Front,
            View::Rear,
            View::Top,
            View::Bottom,
        ] {
            let camera = Camera::for_view(view, &room, VIEWPORT);
            match view {
                View::Perspective => {
                    assert!(!camera.is_orthographic(), "Perspective stays perspective")
                }
                _ => assert!(
                    camera.is_orthographic(),
                    "{view:?} must be an orthographic projection"
                ),
            }
        }
    }

    #[test]
    fn an_orthographic_view_does_not_foreshorten_depth() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        // The front view looks along +Y, so two points differing only in Y
        // (depth) project to the same pixel.
        let near = Vec3::new(1000.0, 0.0, 1200.0);
        let far = Vec3::new(1000.0, 3000.0, 1200.0);
        let a = camera.project(near, VIEWPORT).unwrap();
        let b = camera.project(far, VIEWPORT).unwrap();
        assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    }

    #[test]
    fn parallel_world_edges_keep_their_length_in_an_orthographic_view() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let a0 = camera
            .project(Vec3::new(0.0, 0.0, 1000.0), VIEWPORT)
            .unwrap();
        let a1 = camera
            .project(Vec3::new(1000.0, 0.0, 1000.0), VIEWPORT)
            .unwrap();
        let b0 = camera
            .project(Vec3::new(0.0, 3000.0, 1000.0), VIEWPORT)
            .unwrap();
        let b1 = camera
            .project(Vec3::new(1000.0, 3000.0, 1000.0), VIEWPORT)
            .unwrap();
        let near_length = ((a1.0 - a0.0).powi(2) + (a1.1 - a0.1).powi(2)).sqrt();
        let far_length = ((b1.0 - b0.0).powi(2) + (b1.1 - b0.1).powi(2)).sqrt();
        assert!(
            (near_length - far_length).abs() < 1e-9,
            "parallel edges must keep their length: {near_length} vs {far_length}"
        );
    }

    #[test]
    fn a_perspective_view_still_foreshortens() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let ortho = Camera::for_view(View::Front, &room, VIEWPORT);
        let perspective = Camera {
            projection: Projection::Perspective,
            ..ortho
        };
        let near = perspective.project(Vec3::new(1000.0, 0.0, 1200.0), VIEWPORT);
        let far = perspective.project(Vec3::new(1000.0, 3000.0, 1200.0), VIEWPORT);
        let (Some(near), Some(far)) = (near, far) else {
            panic!("both points are in front of the camera");
        };
        assert!(
            (near.0 - far.0).abs() > 1.0,
            "perspective must change the projection with depth"
        );
    }

    #[test]
    fn an_orthographic_projection_round_trips_through_unprojection() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let point = Vec3::new(1234.0, 2000.0, 777.0);
        let screen = camera.project(point, VIEWPORT).unwrap();
        let (origin, dir) = camera.unproject(screen, VIEWPORT).unwrap();
        let t = point.sub(origin).dot(dir) / dir.dot(dir);
        let back = origin.add(dir * t);
        assert!((back.x - point.x).abs() < 1e-6, "round trip x: {back:?}");
        assert!((back.y - point.y).abs() < 1e-6, "round trip y: {back:?}");
        assert!((back.z - point.z).abs() < 1e-6, "round trip z: {back:?}");
    }

    #[test]
    fn an_orthographic_view_survives_extreme_zoom() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Front, &room, VIEWPORT);
        // Zoom until the camera is inside the room; a parallel projection
        // must still project every room corner and clip nothing away.
        camera.zoom(0.0001);
        let corners = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(4000.0, 3000.0, 2500.0),
            Vec3::new(4000.0, 0.0, 0.0),
            Vec3::new(0.0, 3000.0, 2500.0),
        ];
        for corner in corners {
            assert!(
                camera.project(corner, VIEWPORT).is_some(),
                "corner {corner:?} must stay projected"
            );
        }
        let clipped = camera.clip_polygon_near(&corners);
        assert_eq!(clipped.len(), 4, "orthographic views clip nothing");
    }

    #[test]
    fn interpolation_reaches_the_target_projection() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let a = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let b = Camera::for_view(View::Front, &room, VIEWPORT);
        assert_eq!(
            Camera::interpolate(&a, &b, 0.25).projection,
            Projection::Perspective
        );
        assert_eq!(
            Camera::interpolate(&a, &b, 1.0).projection,
            Projection::Orthographic
        );
    }

    #[test]
    fn view_angles_read_a_standard_view() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Top, &room, VIEWPORT);
        let angles = camera.view_angles();
        assert!(
            angles.pitch_deg > 89.0,
            "the top view looks almost straight down, got {angles:?}"
        );
    }
}

#[cfg(test)]
mod matrix_tests {
    use super::*;
    use crate::geometry::Vec3;

    fn camera(projection: Projection) -> Camera {
        Camera {
            target: Vec3::new(2000.0, 1500.0, 1250.0),
            distance: 6000.0,
            yaw: -std::f64::consts::FRAC_PI_4,
            pitch: 0.5,
            fov_degrees: 50.0,
            projection,
        }
    }

    fn room() -> Aabb {
        Aabb::new(Vec3::ZERO, Vec3::new(4000.0, 3000.0, 2500.0))
    }

    fn points() -> [Vec3; 8] {
        [
            Vec3::ZERO,
            Vec3::new(4000.0, 3000.0, 2500.0),
            Vec3::new(0.0, 3000.0, 0.0),
            Vec3::new(4000.0, 0.0, 2500.0),
            Vec3::new(2000.0, 1500.0, 1250.0),
            Vec3::new(600.0, 400.0, 16.0),
            Vec3::new(3400.0, 2600.0, 2400.0),
            Vec3::new(1200.0, 900.0, 800.0),
        ]
    }

    #[test]
    fn the_matrix_matches_the_cpu_projection_in_perspective() {
        let camera = camera(Projection::Perspective);
        let bounds = room();
        let viewport = (1000.0, 800.0);
        let aspect = viewport.0 / viewport.1;
        let vp = camera.view_projection(aspect, &bounds);
        for point in points() {
            let Some(ndc) = vp.project(point) else {
                continue;
            };
            let (x, y) = camera.project(point, viewport).expect("in front");
            let expected_x = (0.5 + ndc[0] / 2.0) * viewport.0;
            let expected_y = (0.5 - ndc[1] / 2.0) * viewport.1;
            assert!(
                (x - expected_x).abs() < 1e-6 && (y - expected_y).abs() < 1e-6,
                "point {point:?}: cpu ({x}, {y}) vs matrix ({expected_x}, {expected_y})"
            );
        }
    }

    #[test]
    fn the_matrix_matches_the_cpu_projection_in_orthographic() {
        let camera = camera(Projection::Orthographic);
        let bounds = room();
        let viewport = (1000.0, 800.0);
        let aspect = viewport.0 / viewport.1;
        let vp = camera.view_projection(aspect, &bounds);
        for point in points() {
            let ndc = vp.project(point).expect("orthographic always projects");
            let (x, y) = camera.project(point, viewport).expect("projects");
            let expected_x = (0.5 + ndc[0] / 2.0) * viewport.0;
            let expected_y = (0.5 - ndc[1] / 2.0) * viewport.1;
            assert!(
                (x - expected_x).abs() < 1e-6 && (y - expected_y).abs() < 1e-6,
                "point {point:?}: cpu ({x}, {y}) vs matrix ({expected_x}, {expected_y})"
            );
        }
    }

    #[test]
    fn clip_puts_near_at_zero_and_far_at_one() {
        for projection in [Projection::Perspective, Projection::Orthographic] {
            let camera = camera(projection);
            let bounds = room();
            let (near, far) = camera.clip(&bounds);
            assert!(far > near);
            let vp = camera.view_projection(1.0, &bounds);
            let eye = camera.position();
            let forward = camera.view_direction();
            let z = |distance: f64| vp.project(eye + forward * distance).expect("projects")[2];
            assert!(
                (z(near) - 0.0).abs() < 1e-4,
                "{projection:?} near z {}",
                z(near)
            );
            assert!(
                (z(far) - 1.0).abs() < 1e-3,
                "{projection:?} far z {}",
                z(far)
            );
        }
    }
}
