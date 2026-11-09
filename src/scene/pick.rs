use crate::document::Axis;
use crate::document::session::View;
use crate::document::room::Room;
use crate::geometry::{Aabb, Vec3};
use crate::scene::camera::Camera;

/// A room surface. The names refer to the ROOM's faces, not to the views:
/// the `Front` view looks at the room's `Back` wall (a camera on the -Y
/// side, looking toward +Y, sees the wall at y = 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveSurface {
    Floor,
    Ceiling,
    Left,
    Right,
    Front,
    Back,
}

impl ActiveSurface {
    /// The surface's plane: (axis index, coordinate along that axis).
    fn plane(self, room: &Room) -> (usize, f64) {
        match self {
            ActiveSurface::Floor => (2, 0.0),
            ActiveSurface::Ceiling => (2, room.height),
            ActiveSurface::Left => (0, 0.0),
            ActiveSurface::Right => (0, room.width),
            ActiveSurface::Front => (1, room.depth),
            ActiveSurface::Back => (1, 0.0),
        }
    }

    /// The inward normal — pointing into the room.
    fn inward_normal(self) -> Vec3 {
        match self {
            ActiveSurface::Floor => Vec3::new(0.0, 0.0, 1.0),
            ActiveSurface::Ceiling => Vec3::new(0.0, 0.0, -1.0),
            ActiveSurface::Left => Vec3::new(1.0, 0.0, 0.0),
            ActiveSurface::Right => Vec3::new(-1.0, 0.0, 0.0),
            ActiveSurface::Front => Vec3::new(0.0, -1.0, 0.0),
            ActiveSurface::Back => Vec3::new(0.0, 1.0, 0.0),
        }
    }

    /// True when the point lies within the surface's rectangle.
    fn rectangle_contains(self, point: Vec3, room: &Room) -> bool {
        let (w, d, h) = (room.width, room.depth, room.height);
        let (x, y, z) = (point.x, point.y, point.z);
        match self {
            ActiveSurface::Floor | ActiveSurface::Ceiling => (0.0..=w).contains(&x) && (0.0..=d).contains(&y),
            ActiveSurface::Left | ActiveSurface::Right => (0.0..=d).contains(&y) && (0.0..=h).contains(&z),
            ActiveSurface::Front | ActiveSurface::Back => (0.0..=w).contains(&x) && (0.0..=h).contains(&z),
        }
    }
}

/// All six surfaces, in a stable order.
const ALL_SURFACES: [ActiveSurface; 6] = [
    ActiveSurface::Floor,
    ActiveSurface::Ceiling,
    ActiveSurface::Left,
    ActiveSurface::Right,
    ActiveSurface::Front,
    ActiveSurface::Back,
];

/// The room surfaces facing the camera.
///
/// Side views give exactly one surface: the `Front` view shows the room's
/// `Back` wall, the `Rear` view the `Front` wall, the `Top` view the
/// `Floor`, the `Bottom` view the `Ceiling`. Perspective gives the three
/// surfaces whose outward normals point toward the camera — exactly one of
/// each opposite pair, chosen by where the camera stands relative to the
/// room's centre. Looking upward replaces the floor with the ceiling.
pub fn active_surfaces(view: View, camera: &Camera) -> Vec<ActiveSurface> {
    match view {
        View::Front => vec![ActiveSurface::Back],
        View::Rear => vec![ActiveSurface::Front],
        View::Top => vec![ActiveSurface::Floor],
        View::Bottom => vec![ActiveSurface::Ceiling],
        View::Perspective => {
            // A representative point of the room the camera is compared
            // against: the room centre is not enough for a camera roughly
            // level with it, so compare against each axis' mid-range of the
            // camera's own view of the room. The centre works for the MVP:
            // the camera is always outside the room, so for each pair it is
            // unambiguously on one side.
            let mut surfaces = Vec::with_capacity(3);
            // The room centre comes from the camera's fitted target only
            // indirectly; derive it from the camera-free rule: the camera
            // position against the centre of each pair's plane span. We need
            // the room, so the caller's camera must have been fitted; use
            // the target as the room centre proxy.
            let center = camera.target;
            let position = camera.position();
            if position.x > center.x {
                surfaces.push(ActiveSurface::Right);
            } else {
                surfaces.push(ActiveSurface::Left);
            }
            if position.y > center.y {
                surfaces.push(ActiveSurface::Front);
            } else {
                surfaces.push(ActiveSurface::Back);
            }
            if position.z > center.z {
                surfaces.push(ActiveSurface::Ceiling);
            } else {
                surfaces.push(ActiveSurface::Floor);
            }
            surfaces
        }
    }
}

/// The angle, in degrees, between the surface's inward normal and the
/// camera's view direction.
fn surface_angle(surface: ActiveSurface, view_direction: Vec3) -> f64 {
    let normal = surface.inward_normal();
    let cos = normal.dot(view_direction).clamp(-1.0, 1.0);
    cos.acos().to_degrees()
}

/// The surface whose inward normal forms the smallest angle with the
/// camera's view direction. Using the inward normal is what makes the rule
/// work: the surface the camera faces is the one whose inward normal points
/// the same way the camera looks.
pub fn main_surface(view: View, camera: &Camera) -> ActiveSurface {
    let view_direction = camera.view_direction();
    active_surfaces(view, camera)
        .into_iter()
        .min_by(|a, b| {
            surface_angle(*a, view_direction)
                .partial_cmp(&surface_angle(*b, view_direction))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .expect("there is always at least one active surface")
}

/// The normal axis of the panel face closest to the camera: the face whose
/// outward normal points most toward the camera. For a camera looking along
/// +Y at a panel, the near face's normal axis is `Y`; the two in-plane axes
/// are the other two.
pub fn nearest_face(aabb: &Aabb, camera: &Camera) -> Axis {
    let position = camera.position();
    let mut best = (f64::NEG_INFINITY, Axis::X);
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let index = axis.index();
        for face_min in [true, false] {
            let normal = Vec3::new(0.0, 0.0, 0.0).with_component(
                index,
                if face_min { -1.0 } else { 1.0 },
            );
            let plane = if face_min {
                aabb.min.component(index)
            } else {
                aabb.max.component(index)
            };
            // The face's centre: the panel centre on the other two axes.
            let mut face_center = aabb.center();
            face_center = face_center.with_component(index, plane);
            let toward_camera = (position - face_center).normalized();
            let score = normal.dot(toward_camera);
            if score > best.0 {
                best = (score, axis);
            }
        }
    }
    best.1
}

/// The surface hit by the ray and the hit point. All six surfaces take
/// part; the NEAREST hit along the ray wins. When two hits are equally
/// close, the current view provides the tie-break: the view's main surface
/// is preferred.
pub fn pick_surface(
    ray_origin: Vec3,
    ray_dir: Vec3,
    room: &Room,
    view: View,
    camera: &Camera,
) -> Option<(ActiveSurface, Vec3)> {
    let preferred = main_surface(view, camera);
    let mut best: Option<(f64, ActiveSurface, Vec3)> = None;
    for surface in ALL_SURFACES {
        let (axis_index, plane_coord) = surface.plane(room);
        let d = ray_dir.component(axis_index);
        if d.abs() < 1e-9 {
            continue;
        }
        let t = (plane_coord - ray_origin.component(axis_index)) / d;
        if t <= 0.0 {
            continue;
        }
        let hit = ray_origin + ray_dir * t;
        if !surface.rectangle_contains(hit, room) {
            continue;
        }
        match best {
            // An existing hit strictly nearer (with a small epsilon for the
            // shared-edge tie) stays; the preferred surface wins ties.
            Some((t_best, _, _)) if t_best < t - 1e-6 => {}
            Some((_, s, _)) if s == preferred => {}
            Some((t_best, _, _)) if t_best <= t + 1e-6 => {
                // Equal within epsilon and not the preferred one: keep it
                // only if the candidate is not nearer.
                if t < t_best {
                    best = Some((t, surface, hit));
                }
            }
            _ => best = Some((t, surface, hit)),
        }
    }
    best.map(|(_, surface, hit)| (surface, hit))
}

/// Holds the hysteresis state so the main surface and nearest face do not
/// flicker during small camera movements.
#[derive(Default)]
pub struct SurfaceTracker {
    main_surface: Option<ActiveSurface>,
    nearest_face: Option<Axis>,
}

impl SurfaceTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// The main surface, keeping the previous one while it is still within
    /// `angle_margin_degrees` of the best candidate's angle.
    pub fn main_surface(&mut self, view: View, camera: &Camera, angle_margin_degrees: f64) -> ActiveSurface {
        let view_direction = camera.view_direction();
        let candidates = active_surfaces(view, camera);
        let best = candidates
            .iter()
            .copied()
            .min_by(|a, b| {
                surface_angle(*a, view_direction)
                    .partial_cmp(&surface_angle(*b, view_direction))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .expect("there is always at least one active surface");
        match self.main_surface {
            Some(previous) if candidates.contains(&previous) => {
                let best_angle = surface_angle(best, view_direction);
                let previous_angle = surface_angle(previous, view_direction);
                if previous_angle <= best_angle + angle_margin_degrees {
                    previous
                } else {
                    self.main_surface = Some(best);
                    best
                }
            }
            _ => {
                self.main_surface = Some(best);
                best
            }
        }
    }

    /// The nearest face's normal axis, keeping the previous one while it is
    /// still within `angle_margin_degrees` of the best candidate.
    pub fn tracked_nearest_face(&mut self, aabb: &Aabb, camera: &Camera, angle_margin_degrees: f64) -> Axis {
        let best = nearest_face(aabb, camera);
        match self.nearest_face {
            Some(previous) if previous == best => previous,
            Some(previous) => {
                // The previous axis stays while it is nearly as good as the
                // best candidate.
                let previous_score = face_score(aabb, camera, previous);
                let best_score = face_score(aabb, camera, best);
                let previous_angle = previous_score.acos().clamp(-1.0, 1.0).to_degrees();
                let best_angle = best_score.acos().clamp(-1.0, 1.0).to_degrees();
                if previous_angle <= best_angle + angle_margin_degrees {
                    previous
                } else {
                    self.nearest_face = Some(best);
                    best
                }
            }
            None => {
                self.nearest_face = Some(best);
                best
            }
        }
    }

    /// Forgets the tracked state (e.g. the selection changed).
    pub fn reset(&mut self) {
        self.main_surface = None;
        self.nearest_face = None;
    }
}

/// How strongly the face on `axis` points toward the camera: the best dot
/// product of the two opposite faces' outward normals with the direction to
/// the camera.
fn face_score(aabb: &Aabb, camera: &Camera, axis: Axis) -> f64 {
    let position = camera.position();
    let index = axis.index();
    let mut best = f64::NEG_INFINITY;
    for sign in [-1.0, 1.0] {
        let plane = if sign < 0.0 {
            aabb.min.component(index)
        } else {
            aabb.max.component(index)
        };
        let face_center = aabb.center().with_component(index, plane);
        let toward_camera = (position - face_center).normalized();
        let normal = Vec3::ZERO.with_component(index, sign);
        best = best.max(normal.dot(toward_camera));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Room, View};
    use crate::geometry::{Aabb, Vec3};
    use crate::scene::camera::{Camera, VIEWPORT};

    #[test]
    fn a_perspective_view_has_three_active_surfaces() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        assert_eq!(active_surfaces(View::Perspective, &camera).len(), 3);
    }

    #[test]
    fn a_side_view_has_one_active_surface() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        assert_eq!(active_surfaces(View::Front, &camera).len(), 1);
    }

    #[test]
    fn looking_up_replaces_the_floor_with_the_ceiling() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        camera.orbit(0.0, 2.5); // pitch far past horizontal, looking upward
        let surfaces = active_surfaces(View::Perspective, &camera);
        assert!(surfaces.contains(&ActiveSurface::Ceiling));
        assert!(!surfaces.contains(&ActiveSurface::Floor));
    }

    #[test]
    fn the_main_surface_has_the_smallest_angle_with_the_camera() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        assert_eq!(main_surface(View::Front, &camera), ActiveSurface::Back);
    }

    #[test]
    fn a_ray_hits_the_surface_it_points_at() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        // A ray from outside the room, on the +Y side, pointing at -Y.
        // It crosses the room's Front wall (y = depth = 3000) first.
        let (surface, point) = pick_surface(
            Vec3::new(1000.0, 5000.0, 1000.0),
            Vec3::new(0.0, -1.0, 0.0),
            &room,
            View::Front,
            &camera,
        )
        .unwrap();
        assert_eq!(surface, ActiveSurface::Front);
        assert!((point.y - 3000.0).abs() < 1.0, "the hit is on the front wall, got {point:?}");
    }

    #[test]
    fn a_ray_hits_the_back_wall_when_it_points_at_it() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        // A ray from the -Y side pointing at +Y hits the room's Back wall (y = 0).
        let (surface, point) = pick_surface(
            Vec3::new(1000.0, -1000.0, 1000.0),
            Vec3::new(0.0, 1.0, 0.0),
            &room,
            View::Front,
            &camera,
        )
        .unwrap();
        assert_eq!(surface, ActiveSurface::Back);
        assert!((point.y - 0.0).abs() < 1.0, "the hit is on the back wall, got {point:?}");
    }

    #[test]
    fn the_nearest_face_of_a_panel_is_the_one_toward_the_camera() {
        let aabb = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        assert_eq!(nearest_face(&aabb, &camera), Axis::Y);
    }

    #[test]
    fn the_main_surface_does_not_flicker_during_small_camera_movements() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let mut tracker = SurfaceTracker::new();
        let first = tracker.main_surface(View::Perspective, &camera, 5.0);

        // A tiny camera movement that changes the raw smallest-angle winner
        // slightly must not change the reported surface.
        let mut nudged = camera.clone();
        nudged.orbit(0.001, 0.0);
        let second = tracker.main_surface(View::Perspective, &nudged, 5.0);
        assert_eq!(first, second, "the main surface must be stable under small movements");
    }

    #[test]
    fn the_main_surface_changes_when_the_camera_moves_a_lot() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let mut tracker = SurfaceTracker::new();
        let first = tracker.main_surface(View::Perspective, &camera, 5.0);

        let mut turned = camera.clone();
        turned.orbit(std::f64::consts::PI, 0.0);
        let second = tracker.main_surface(View::Perspective, &turned, 5.0);
        assert_ne!(first, second, "a large camera movement must change the main surface");
    }

    #[test]
    fn the_camera_never_passes_through_the_room_wall() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        // Zoom all the way in; the camera must stop outside the room.
        for _ in 0..200 {
            camera.zoom(0.5);
        }
        camera.constrain_to_room(&room);
        let bounds = room.bounds();
        assert!(
            !bounds.contains(&Aabb::from_center_size(camera.position(), Vec3::new(1.0, 1.0, 1.0))),
            "the camera must stay outside the room, got {:?}",
            camera.position()
        );
    }
}
