use crate::document::room::Room;
use crate::document::session::View;
use crate::document::{Axis, Panel};
use crate::geometry::{Aabb, Vec3};
use crate::scene::camera::Camera;

/// A room surface. The names refer to the ROOM's faces, not to the views:
/// the `Front` view looks at the room's `Front` wall (a camera on the -Y
/// side, looking toward +Y, sees the wall at y = depth).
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
            ActiveSurface::Floor | ActiveSurface::Ceiling => {
                (0.0..=w).contains(&x) && (0.0..=d).contains(&y)
            }
            ActiveSurface::Left | ActiveSurface::Right => {
                (0.0..=d).contains(&y) && (0.0..=h).contains(&z)
            }
            ActiveSurface::Front | ActiveSurface::Back => {
                (0.0..=w).contains(&x) && (0.0..=h).contains(&z)
            }
        }
    }
}

/// The three room surfaces the camera looks toward: the far wall on each
/// axis. The direction of the view is what decides — the camera may stand
/// outside or inside the room, and the wall behind it is never drawn.
///
/// A level camera (no vertical component) uses the floor, so the furniture's
/// floor stays visible; a camera looking up swaps the floor for the ceiling.
/// When a horizontal component is exactly zero, the camera's position
/// against the room centre breaks the tie (Left, Back, Floor), keeping the
/// side views deterministic.
pub fn visible_surfaces(camera: &Camera) -> [ActiveSurface; 3] {
    let center = camera.target;
    let position = camera.position();
    let dir = camera.view_direction();
    const EPS: f64 = 1e-9;
    [
        if dir.x > EPS {
            ActiveSurface::Right
        } else if dir.x < -EPS || position.x >= center.x {
            ActiveSurface::Left
        } else {
            ActiveSurface::Right
        },
        if dir.y > EPS {
            ActiveSurface::Front
        } else if dir.y < -EPS || position.y >= center.y {
            ActiveSurface::Back
        } else {
            ActiveSurface::Front
        },
        if dir.z > EPS {
            ActiveSurface::Ceiling
        } else {
            ActiveSurface::Floor
        },
    ]
}

/// The room surfaces the camera can see and click, in a stable order.
///
/// Side views give exactly one surface: the `Front` view shows the room's
/// `Front` wall, the `Rear` view the `Back` wall, the `Top` view the
/// `Floor`, the `Bottom` view the `Ceiling`. Perspective gives the three
/// far surfaces from [`visible_surfaces`]. Looking upward places the camera
/// below the room, so the ceiling replaces the floor.
pub fn active_surfaces(view: View, camera: &Camera) -> Vec<ActiveSurface> {
    match view {
        View::Front => vec![ActiveSurface::Front],
        View::Rear => vec![ActiveSurface::Back],
        View::Top => vec![ActiveSurface::Floor],
        View::Bottom => vec![ActiveSurface::Ceiling],
        View::Perspective => visible_surfaces(camera).to_vec(),
    }
}

/// Every room surface, in a stable order.
const ALL_SURFACES: [ActiveSurface; 6] = [
    ActiveSurface::Floor,
    ActiveSurface::Ceiling,
    ActiveSurface::Left,
    ActiveSurface::Right,
    ActiveSurface::Front,
    ActiveSurface::Back,
];

/// The room surfaces the viewport paints, in a stable order.
///
/// A standard view paints the single surface it looks at. Perspective paints a
/// surface when the camera is on its inside: we draw the face the room shows
/// us, never its back. A wall or the ceiling seen from outside is hidden
/// (ADR-0002). The rule is per face, so it gives three surfaces from outside
/// the room and more — up to all six — when the camera is inside.
///
/// The painted set can be wider than [`active_surfaces`]: the near faces are
/// drawn when the camera is inside them, but only the active (far) surfaces are
/// clickable and carry panel placement, shadow footprints and the axis triad.
pub fn painted_surfaces(view: View, camera: &Camera, room: &Room) -> Vec<ActiveSurface> {
    match view {
        View::Perspective => ALL_SURFACES
            .into_iter()
            .filter(|surface| camera_sees_the_inside(*surface, camera, room))
            .collect(),
        _ => active_surfaces(view, camera),
    }
}

/// True when the camera lies on the room's side of the surface's plane, so we
/// look at the surface's inside face. A face seen from outside is hidden, and
/// a face the camera stands exactly on counts as outside.
fn camera_sees_the_inside(surface: ActiveSurface, camera: &Camera, room: &Room) -> bool {
    let (axis, plane) = surface.plane(room);
    let inside = surface.inward_normal().component(axis);
    (camera.position().component(axis) - plane) * inside > 0.0
}

/// The angle, in degrees, between the surface's outward normal and the
/// camera's view direction. The visible surfaces lie on the far side of the
/// room, so their outward normal points out of the room interior — roughly
/// the way the camera looks. The smallest angle is the surface the camera
/// faces most directly.
fn surface_angle(surface: ActiveSurface, view_direction: Vec3) -> f64 {
    let normal = surface.inward_normal() * -1.0;
    let cos = normal.dot(view_direction).clamp(-1.0, 1.0);
    cos.acos().to_degrees()
}

/// The visible surface whose outward normal forms the smallest angle with
/// the camera's view direction — the surface the camera faces most directly.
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
            let normal =
                Vec3::new(0.0, 0.0, 0.0).with_component(index, if face_min { -1.0 } else { 1.0 });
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

/// The active surface hit by the ray and the hit point. Only the active
/// (visible) surfaces take part: the hidden near walls are not clickable, so
/// a panel is never placed on a surface the user cannot see. The NEAREST hit
/// along the ray wins. When two hits are equally close (a shared edge), the
/// current view's main surface is preferred.
pub fn pick_surface(
    ray_origin: Vec3,
    ray_dir: Vec3,
    room: &Room,
    view: View,
    camera: &Camera,
) -> Option<(ActiveSurface, Vec3)> {
    let preferred = main_surface(view, camera);
    let mut best: Option<(f64, ActiveSurface, Vec3)> = None;
    for surface in active_surfaces(view, camera) {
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
        let replace = match best {
            None => true,
            Some((t_best, best_surface, _)) => {
                t < t_best - 1e-6
                    || ((t - t_best).abs() <= 1e-6
                        && surface == preferred
                        && best_surface != preferred)
            }
        };
        if replace {
            best = Some((t, surface, hit));
        }
    }
    best.map(|(_, surface, hit)| (surface, hit))
}

/// A panel hit by a picking ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelHit {
    pub index: usize,
    /// Distance along the ray, in millimetres.
    pub t: f64,
    pub point: Vec3,
}

/// Where a ray enters an axis-aligned box, if it does. `None` when the ray
/// misses or the box is entirely behind the origin.
pub fn ray_aabb(origin: Vec3, dir: Vec3, aabb: &Aabb) -> Option<f64> {
    let mut t_enter = f64::NEG_INFINITY;
    let mut t_exit = f64::INFINITY;
    for axis in 0..3 {
        let o = origin.component(axis);
        let d = dir.component(axis);
        let (lo, hi) = (aabb.min.component(axis), aabb.max.component(axis));
        if d.abs() < 1e-12 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let a = (lo - o) / d;
        let b = (hi - o) / d;
        let (near, far) = if a < b { (a, b) } else { (b, a) };
        t_enter = t_enter.max(near);
        t_exit = t_exit.min(far);
    }
    if t_enter > t_exit || t_exit < 0.0 {
        return None;
    }
    Some(t_enter.max(0.0))
}

/// The panel under `cursor` (viewport pixels), nearest along the ray.
///
/// This is a world-space ray test, so it is correct for panels that are
/// partially behind the camera, overlapped in screen space, or occluded by
/// another panel. It is also the same test the drag plane uses.
pub fn pick_panel_hit(
    panels: &[Panel],
    camera: &Camera,
    viewport: (f64, f64),
    cursor: (f64, f64),
) -> Option<PanelHit> {
    pick_panel_hit_visible(panels, camera, viewport, cursor, &[])
}

/// The panel under `cursor`, ignoring the temporarily hidden panels.
///
/// A hidden panel is skipped entirely: the ray continues to whatever is
/// behind it, so clicking where a hidden panel used to be selects the panel
/// behind it or nothing at all.
pub fn pick_panel_hit_visible(
    panels: &[Panel],
    camera: &Camera,
    viewport: (f64, f64),
    cursor: (f64, f64),
    hidden: &[usize],
) -> Option<PanelHit> {
    let (origin, dir) = camera.unproject(cursor, viewport)?;
    let mut best: Option<PanelHit> = None;
    for (index, panel) in panels.iter().enumerate() {
        if hidden.contains(&index) {
            continue;
        }
        let Some(t) = ray_aabb(origin, dir, &panel.aabb()) else {
            continue;
        };
        if best.is_none_or(|previous| t < previous.t - 1e-9) {
            best = Some(PanelHit {
                index,
                t,
                point: origin + dir * t,
            });
        }
    }
    best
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
    pub fn main_surface(
        &mut self,
        view: View,
        camera: &Camera,
        angle_margin_degrees: f64,
    ) -> ActiveSurface {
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
    pub fn tracked_nearest_face(
        &mut self,
        aabb: &Aabb,
        camera: &Camera,
        angle_margin_degrees: f64,
    ) -> Axis {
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
    use crate::document::{Material, Orientation, Room, View};
    use crate::geometry::{Aabb, Vec3};
    use crate::scene::camera::{Camera, VIEWPORT};

    #[test]
    fn a_ray_picks_the_panel_it_crosses() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let mut panel = Panel::new(Vec3::new(2000.0, 1500.0, 1000.0), Orientation::LengthAlongX);
        panel.material = Material::Chipboard;
        let screen = camera
            .project(Vec3::new(2000.0, 1500.0, 1000.0), VIEWPORT)
            .unwrap();
        let hit = pick_panel_hit(&[panel], &camera, VIEWPORT, screen).unwrap();
        assert_eq!(hit.index, 0);
        assert!(hit.t > 0.0);
    }

    #[test]
    fn the_nearest_panel_wins() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let mut far = Panel::new(Vec3::new(2000.0, 2500.0, 1000.0), Orientation::LengthAlongX);
        far.position = Vec3::new(2000.0, 2500.0, 1000.0);
        let mut near = Panel::new(Vec3::new(2000.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        near.position = Vec3::new(2000.0, 1000.0, 1000.0);
        let screen = camera
            .project(Vec3::new(2000.0, 1000.0, 1000.0), VIEWPORT)
            .unwrap();
        let hit = pick_panel_hit(&[far, near], &camera, VIEWPORT, screen).unwrap();
        assert_eq!(hit.index, 1, "the panel nearer the camera is picked");
    }

    #[test]
    fn a_ray_missing_every_panel_picks_nothing() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let panel = Panel::new(Vec3::new(2000.0, 1500.0, 1000.0), Orientation::LengthAlongX);
        assert!(pick_panel_hit(&[panel], &camera, VIEWPORT, (0.0, 0.0)).is_none());
    }

    #[test]
    fn hidden_panels_are_not_picked() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let panel = Panel::new(Vec3::new(2000.0, 1500.0, 1000.0), Orientation::LengthAlongX);
        let screen = camera
            .project(Vec3::new(2000.0, 1500.0, 1000.0), VIEWPORT)
            .unwrap();
        assert!(pick_panel_hit_visible(
            std::slice::from_ref(&panel),
            &camera,
            VIEWPORT,
            screen,
            &[0]
        )
        .is_none());
        assert_eq!(
            pick_panel_hit_visible(&[panel], &camera, VIEWPORT, screen, &[])
                .unwrap()
                .index,
            0,
            "the visible panel is still picked"
        );
    }

    #[test]
    fn hiding_the_near_panel_picks_the_one_behind_it() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        let far = Panel::new(Vec3::new(2000.0, 2500.0, 1000.0), Orientation::LengthAlongX);
        let near = Panel::new(Vec3::new(2000.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        let screen = camera
            .project(Vec3::new(2000.0, 1000.0, 1000.0), VIEWPORT)
            .unwrap();
        let hit = pick_panel_hit_visible(&[far, near], &camera, VIEWPORT, screen, &[1]).unwrap();
        assert_eq!(hit.index, 0, "the ray must reach the visible panel behind");
    }

    #[test]
    fn a_box_inside_the_ray_origin_is_a_hit_at_zero() {
        let aabb = Aabb::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0));
        assert_eq!(
            ray_aabb(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), &aabb),
            Some(0.0)
        );
    }

    #[test]
    fn a_box_behind_the_ray_is_not_picked() {
        let aabb = Aabb::new(Vec3::new(-2.0, -1.0, -1.0), Vec3::new(-1.0, 1.0, 1.0));
        assert_eq!(ray_aabb(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), &aabb), None);
    }

    #[test]
    fn an_interior_camera_sees_the_far_wall_and_the_floor() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        camera.target = Vec3::new(1000.0, 1500.0, 1200.0);
        camera.distance = 800.0;
        camera.yaw = 0.0;
        camera.pitch = 0.0;
        let surfaces = visible_surfaces(&camera);
        assert!(surfaces.contains(&ActiveSurface::Left));
        assert!(surfaces.contains(&ActiveSurface::Floor));
        assert!(!surfaces.contains(&ActiveSurface::Right));
    }

    #[test]
    fn a_perspective_view_has_three_active_surfaces() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        assert_eq!(active_surfaces(View::Perspective, &camera).len(), 3);
    }

    #[test]
    fn a_perspective_view_paints_the_faces_seen_from_inside_the_room() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        // The default camera stands outside the room on +X, -Y, +Z: it sees the
        // inside of the far faces only. The right wall, the back wall and the
        // ceiling are all seen from outside, so they are not painted.
        assert_eq!(
            painted_surfaces(View::Perspective, &camera, &room),
            vec![
                ActiveSurface::Floor,
                ActiveSurface::Left,
                ActiveSurface::Front
            ]
        );
    }

    #[test]
    fn a_standard_view_paints_only_the_surface_it_looks_at() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        assert_eq!(
            painted_surfaces(View::Front, &camera, &room),
            vec![ActiveSurface::Front]
        );
    }

    #[test]
    fn the_right_wall_and_the_ceiling_appear_when_the_camera_is_inside() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        // Move the eye inside the room's footprint: between the side walls and
        // below the ceiling, just outside the back wall. Their inside faces now
        // face the camera, so the room's right wall and ceiling are painted.
        camera.target = Vec3::new(2000.0, 1500.0, 1200.0);
        camera.distance = 2500.0;
        assert!(camera.position().x < room.width);
        assert!(camera.position().z < room.height);
        let painted = painted_surfaces(View::Perspective, &camera, &room);
        assert!(
            painted.contains(&ActiveSurface::Right),
            "the right wall is seen from inside"
        );
        assert!(
            painted.contains(&ActiveSurface::Ceiling),
            "the ceiling is seen from inside"
        );
        assert!(
            !painted.contains(&ActiveSurface::Back),
            "the back wall is seen from outside"
        );
        assert_eq!(painted.len(), 5);
    }

    #[test]
    fn a_camera_above_the_ceiling_hides_the_ceiling() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        camera.target = room.bounds().center();
        camera.distance = 9000.0;
        assert!(camera.position().z > room.height);
        let painted = painted_surfaces(View::Perspective, &camera, &room);
        assert!(
            !painted.contains(&ActiveSurface::Ceiling),
            "a ceiling seen from outside is hidden"
        );
        assert!(
            !painted.contains(&ActiveSurface::Right),
            "a wall seen from outside is hidden"
        );
        assert!(painted.contains(&ActiveSurface::Floor));
    }

    #[test]
    fn an_interior_camera_paints_every_room_surface() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        camera.target = room.bounds().center();
        camera.distance = 100.0;
        assert_eq!(
            painted_surfaces(View::Perspective, &camera, &room).len(),
            6,
            "inside the room every face shows its inside"
        );
    }

    #[test]
    fn a_side_view_has_one_active_surface() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        assert_eq!(active_surfaces(View::Front, &camera).len(), 1);
    }

    #[test]
    fn the_perspective_view_shows_the_far_surfaces() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        // The default perspective camera stands on the +X, -Y, +Z side, so
        // the interior it looks into is bounded by x = 0, y = depth, z = 0.
        assert_eq!(
            active_surfaces(View::Perspective, &camera),
            vec![
                ActiveSurface::Left,
                ActiveSurface::Front,
                ActiveSurface::Floor
            ]
        );
    }

    #[test]
    fn a_level_camera_uses_the_floor_and_the_far_wall() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        assert_eq!(
            visible_surfaces(&camera),
            [
                ActiveSurface::Left,
                ActiveSurface::Front,
                ActiveSurface::Floor
            ],
            "a level camera must not fall back to the ceiling"
        );
    }

    #[test]
    fn looking_up_replaces_the_floor_with_the_ceiling() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        camera.orbit(0.0, -3.0); // pitch far below horizontal: looking upward
        assert!(camera.position().z < camera.target.z);
        let surfaces = active_surfaces(View::Perspective, &camera);
        assert!(surfaces.contains(&ActiveSurface::Ceiling));
        assert!(!surfaces.contains(&ActiveSurface::Floor));
    }

    #[test]
    fn the_main_surface_has_the_smallest_angle_with_the_camera() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        assert_eq!(main_surface(View::Front, &camera), ActiveSurface::Front);
    }

    #[test]
    fn a_ray_through_the_hidden_near_wall_hits_the_visible_far_wall() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Front, &room, VIEWPORT);
        // A ray from in front of the room points +Y. It passes through the
        // hidden near wall (y = 0) and must hit the visible far wall
        // (y = depth), because the near wall is not active.
        let (surface, point) = pick_surface(
            Vec3::new(1000.0, -1000.0, 1000.0),
            Vec3::new(0.0, 1.0, 0.0),
            &room,
            View::Front,
            &camera,
        )
        .unwrap();
        assert_eq!(surface, ActiveSurface::Front);
        assert!(
            (point.y - 3000.0).abs() < 1.0,
            "the hit is on the far wall, got {point:?}"
        );
    }

    #[test]
    fn picking_returns_only_an_active_surface() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let (surface, _) = pick_surface(
            camera.position(),
            camera.view_direction(),
            &room,
            View::Perspective,
            &camera,
        )
        .expect("a ray through the room hits a surface");
        assert!(
            active_surfaces(View::Perspective, &camera).contains(&surface),
            "picked a hidden surface: {surface:?}"
        );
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
        let mut nudged = camera;
        nudged.orbit(0.001, 0.0);
        let second = tracker.main_surface(View::Perspective, &nudged, 5.0);
        assert_eq!(
            first, second,
            "the main surface must be stable under small movements"
        );
    }

    #[test]
    fn the_main_surface_changes_when_the_camera_moves_a_lot() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        let mut tracker = SurfaceTracker::new();
        let first = tracker.main_surface(View::Perspective, &camera, 5.0);

        let mut turned = camera;
        turned.orbit(std::f64::consts::PI, 0.0);
        let second = tracker.main_surface(View::Perspective, &turned, 5.0);
        assert_ne!(
            first, second,
            "a large camera movement must change the main surface"
        );
    }
}
