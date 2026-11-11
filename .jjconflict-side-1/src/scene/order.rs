//! Geometric panel paint order.
//!
//! The Viewport has no depth buffer: a nearer Panel is visible only because it
//! paints after a farther one. Pairs whose silhouettes overlap with positive
//! area are ordered by the separating axis between their boxes; pairs that
//! share no pixel are left to the centre-depth fallback. The result is exact
//! for non-intersecting panels and deterministic for the rest.

use crate::geometry::{Aabb, Vec3};
use crate::scene::camera::{Camera, VIEWPORT};

/// Two boxes touching within this tolerance are treated as disjoint: fixture
/// and drag values are computed floats, so an exact seam is not guaranteed.
const TOUCHING_EPSILON: f64 = 1e-9; // millimetres

/// The two silhouettes touching within this tolerance do not overlap.
const SILHOUETTE_EPSILON: f64 = 1e-9; // pixels

/// The back-to-front paint order of `boxes`: every input index exactly once.
///
/// Pairs whose near-plane-clipped silhouettes overlap with positive area are
/// ordered by the separating axis between their boxes. Pairs that share no
/// pixel carry no ordering constraint and fall back to centre depth. The
/// result is exact for non-intersecting boxes and deterministic otherwise.
pub fn paint_order(boxes: &[Aabb], camera: &Camera) -> Vec<usize> {
    let depth: Vec<f64> = boxes
        .iter()
        .map(|box_| camera.depth(box_.center()))
        .collect();
    // One footprint per box, never one per pair.
    let footprints: Vec<Vec<(f64, f64)>> =
        boxes.iter().map(|box_| footprint(box_, camera)).collect();

    let mut edges = Vec::new();
    for i in 0..boxes.len() {
        for j in (i + 1)..boxes.len() {
            if footprints[i].len() < 3 || footprints[j].len() < 3 {
                continue;
            }
            if !silhouettes_overlap(&footprints[i], &footprints[j]) {
                continue;
            }
            match in_front(&boxes[i], &boxes[j], camera) {
                // (far, near): the far box must paint before the near one.
                Some(true) => edges.push((j, i)),
                Some(false) => edges.push((i, j)),
                None => {}
            }
        }
    }
    order_from_constraints(boxes.len(), &edges, &depth)
}

/// The box's screen footprint: the convex hull of its near-plane-clipped,
/// projected corners. Empty when the box is entirely behind the near plane.
fn footprint(box_: &Aabb, camera: &Camera) -> Vec<(f64, f64)> {
    let (min, max) = (box_.min, box_.max);
    let corners = [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(max.x, max.y, max.z),
        Vec3::new(min.x, max.y, max.z),
    ];
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    // Clipping every edge of the box against the near plane leaves exactly
    // the clipped box's vertices: an edge crossing the plane contributes the
    // intersection, and every surviving corner is an endpoint of some edge.
    let mut projected = Vec::with_capacity(EDGES.len() * 2);
    for (from, to) in EDGES {
        for point in camera.clip_polygon_near(&[corners[from], corners[to]]) {
            if let Some(screen) = camera.project(point, VIEWPORT) {
                projected.push(screen);
            }
        }
    }
    convex_hull(projected)
}

/// The 2D convex hull of `points` in counter-clockwise order, collinear
/// points dropped. Fewer than three distinct non-collinear points means the
/// footprint has no area and is returned empty.
fn convex_hull(mut points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
    points.dedup();
    if points.len() < 3 {
        return Vec::new();
    }
    let mut lower: Vec<(f64, f64)> = Vec::new();
    for &point in &points {
        while lower.len() >= 2
            && cross(lower[lower.len() - 2], lower[lower.len() - 1], point) <= 0.0
        {
            lower.pop();
        }
        lower.push(point);
    }
    let mut upper: Vec<(f64, f64)> = Vec::new();
    for &point in points.iter().rev() {
        while upper.len() >= 2
            && cross(upper[upper.len() - 2], upper[upper.len() - 1], point) <= 0.0
        {
            upper.pop();
        }
        upper.push(point);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    if lower.len() < 3 {
        Vec::new()
    } else {
        lower
    }
}

/// The signed area of the triangle `o → p → q`, doubled.
fn cross(o: (f64, f64), p: (f64, f64), q: (f64, f64)) -> f64 {
    (p.0 - o.0) * (q.1 - o.1) - (p.1 - o.1) * (q.0 - o.0)
}

/// True when the two convex hulls overlap with positive area. A separating
/// axis test over both hulls' edge normals: zero-area contact is not overlap.
fn silhouettes_overlap(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    if a.len() < 3 || b.len() < 3 {
        return false;
    }
    for hull in [a, b] {
        for index in 0..hull.len() {
            let from = hull[index];
            let to = hull[(index + 1) % hull.len()];
            let normal = (-(to.1 - from.1), to.0 - from.0);
            let (a_min, a_max) = interval(a, normal);
            let (b_min, b_max) = interval(b, normal);
            if a_max <= b_min + SILHOUETTE_EPSILON || b_max <= a_min + SILHOUETTE_EPSILON {
                return false;
            }
        }
    }
    true
}

/// The interval the hull covers when projected onto `normal`.
fn interval(hull: &[(f64, f64)], normal: (f64, f64)) -> (f64, f64) {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for point in hull {
        let projection = point.0 * normal.0 + point.1 * normal.1;
        min = min.min(projection);
        max = max.max(projection);
    }
    (min, max)
}

/// Whether `a` must paint after `b`. `Some(true)` means `a` is in front;
/// `None` means the pair carries no ordering: the boxes intersect, share no
/// pixel, or the camera lies where no ray can hit both.
fn in_front(a: &Aabb, b: &Aabb, camera: &Camera) -> Option<bool> {
    // The separating axis with the largest gap; ties go to X, then Y, then Z.
    let mut chosen: Option<(usize, f64)> = None;
    for axis in 0..3 {
        let (a_min, a_max) = (a.min.component(axis), a.max.component(axis));
        let (b_min, b_max) = (b.min.component(axis), b.max.component(axis));
        let candidate = if a_max <= b_min + TOUCHING_EPSILON {
            Some((axis, b_min - a_max))
        } else if b_max <= a_min + TOUCHING_EPSILON {
            Some((axis, a_min - b_max))
        } else {
            None
        };
        if let Some((candidate_axis, gap)) = candidate {
            if chosen.is_none_or(|(_, best)| gap > best) {
                chosen = Some((candidate_axis, gap));
            }
        }
    }
    // No separating axis: the boxes intersect. Their exact occlusion is not
    // promised; the depth fallback keeps the order deterministic.
    let (axis, _) = chosen?;
    let a_is_low = a.max.component(axis) <= b.min.component(axis) + TOUCHING_EPSILON;
    let (low, high) = if a_is_low { (a, b) } else { (b, a) };

    let high_in_front = if camera.is_orthographic() {
        let forward = camera.view_direction().component(axis);
        if forward < 0.0 {
            true
        } else if forward > 0.0 {
            false
        } else {
            // A parallel ray has constant `axis` and cannot hit both boxes.
            return None;
        }
    } else {
        let position = camera.position().component(axis);
        if position >= high.min.component(axis) {
            // Kept first: a camera exactly on the shared face resolves to the
            // high box.
            true
        } else if position <= low.max.component(axis) + TOUCHING_EPSILON {
            false
        } else {
            // The camera lies in the gap; no ray can hit both boxes.
            return None;
        }
    };
    Some(high_in_front != a_is_low)
}

/// Kahn's algorithm, farthest first. `key(i) = (depth[i], -i)`: the largest
/// depth wins; on an exact tie the smaller project index wins.
fn order_from_constraints(n: usize, edges: &[(usize, usize)], depth: &[f64]) -> Vec<usize> {
    let mut indegree = vec![0usize; n];
    let mut outgoing = vec![Vec::<usize>::new(); n];
    for &(far, near) in edges {
        outgoing[far].push(near);
        indegree[near] += 1;
    }
    let rank = |a: usize, b: usize| depth[a].total_cmp(&depth[b]).then_with(|| b.cmp(&a));
    let mut emitted = vec![false; n];
    let mut order = Vec::with_capacity(n);
    for _ in 0..n {
        let next = (0..n)
            .filter(|&index| !emitted[index] && indegree[index] == 0)
            .max_by(|&a, &b| rank(a, b))
            .or_else(|| {
                // A cycle: no correct painter's order exists, so the fallback
                // is chosen for determinism, not visual optimality.
                (0..n)
                    .filter(|&index| !emitted[index])
                    .max_by(|&a, &b| rank(a, b))
            });
        let Some(next) = next else { break };
        emitted[next] = true;
        order.push(next);
        for &other in &outgoing[next] {
            indegree[other] -= 1;
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Room, View};
    use crate::scene::camera::Projection;

    fn box_at(min: [f64; 3], max: [f64; 3]) -> Aabb {
        Aabb::new(
            Vec3::new(min[0], min[1], min[2]),
            Vec3::new(max[0], max[1], max[2]),
        )
    }

    fn room() -> Room {
        Room::new(4000.0, 3000.0, 2500.0).unwrap()
    }

    /// The camera the app builds for the saved `qqq` project.
    fn shipped_camera() -> Camera {
        Camera::for_view(View::Perspective, &room(), VIEWPORT)
    }

    /// On +X, looking along -X, no perspective.
    fn orthographic_from_plus_x() -> Camera {
        Camera {
            target: Vec3::ZERO,
            distance: 1000.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Orthographic,
        }
    }

    /// `qqq` in document order: 0 = near vertical A, 1 = far vertical B,
    /// 2 = bottom horizontal C. The AABBs are the fixture's exact values.
    fn qqq_boxes() -> [Aabb; 3] {
        [
            box_at(
                [589.7303025918791, 2400.0, 0.0],
                [605.7303025918791, 3000.0, 1545.1617345545296],
            ),
            box_at(
                [29.927436180812947, 2370.7750854566657, 0.0],
                [45.92743618081295, 3000.0, 1681.8827847020602],
            ),
            box_at(
                [45.92743618081295, 2540.2249419721616, 0.0],
                [589.7303025918791, 2940.2249419721616, 16.0],
            ),
        ]
    }

    #[test]
    fn the_qqq_assembly_paints_bottom_before_near_vertical() {
        // A touches C at x = 589.73 and C touches B at x = 45.93; the shipped
        // camera is on A's side, so the paint order is B, C, A.
        assert_eq!(paint_order(&qqq_boxes(), &shipped_camera()), vec![1, 2, 0]);
    }

    #[test]
    fn every_panel_is_emitted_exactly_once() {
        let order = paint_order(&qqq_boxes(), &shipped_camera());
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![0, 1, 2]);
    }

    #[test]
    fn orthographic_depth_puts_the_camera_side_panel_in_front() {
        let near = box_at([20.0, -50.0, -50.0], [30.0, 50.0, 50.0]);
        let far = box_at([0.0, -50.0, -50.0], [10.0, 50.0, 50.0]);
        assert_eq!(
            paint_order(&[near, far], &orthographic_from_plus_x()),
            vec![1, 0]
        );
    }

    #[test]
    fn a_camera_between_two_panels_adds_no_ordering() {
        // Position (50, 0, 0), looking along -X; the panels sit on both sides.
        let camera = Camera {
            target: Vec3::new(-50.0, 0.0, 0.0),
            distance: 100.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Perspective,
        };
        let low = box_at([20.0, -50.0, -50.0], [30.0, 50.0, 50.0]);
        let high = box_at([70.0, -50.0, -50.0], [80.0, 50.0, 50.0]);
        assert_eq!(in_front(&low, &high, &camera), None);
        // Only the depth fallback remains: x = 25 is farther than x = 75.
        assert_eq!(paint_order(&[low, high], &camera), vec![0, 1]);
    }

    #[test]
    fn a_camera_on_the_shared_face_is_deterministic() {
        // Position (10, 0, 0) is exactly the shared face of the two boxes;
        // the high box is in front.
        let camera = Camera {
            target: Vec3::new(-20.0, 0.0, 0.0),
            distance: 30.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Perspective,
        };
        let low = box_at([0.0, -50.0, -50.0], [10.0, 50.0, 50.0]);
        let high = box_at([10.0, -50.0, -50.0], [20.0, 50.0, 50.0]);
        assert_eq!(in_front(&low, &high, &camera), Some(false));
    }

    #[test]
    fn zero_area_silhouette_contact_adds_no_ordering() {
        // Same x and z, separated in y: from +X their silhouettes only touch.
        let lower = box_at([0.0, -50.0, -50.0], [10.0, 0.0, 50.0]);
        let upper = box_at([0.0, 0.0, -50.0], [10.0, 50.0, 50.0]);
        let camera = orthographic_from_plus_x();
        assert!(!silhouettes_overlap(
            &footprint(&lower, &camera),
            &footprint(&upper, &camera)
        ));
    }

    #[test]
    fn a_cycle_is_broken_by_the_depth_key() {
        // 0 -> 1 -> 2 -> 0 has no painter's order; the largest depth goes first.
        assert_eq!(
            order_from_constraints(3, &[(0, 1), (1, 2), (2, 0)], &[10.0, 20.0, 30.0]),
            vec![2, 0, 1]
        );
    }

    #[test]
    fn equal_depth_ties_follow_the_project_index() {
        assert_eq!(
            order_from_constraints(3, &[], &[5.0, 5.0, 5.0]),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn a_panel_straddling_the_near_plane_still_has_a_footprint() {
        // Position (-0.3, 0, 0) looking along +X; the near plane at 0.5 mm
        // cuts into the panel that starts at x = 0.
        let camera = Camera {
            target: Vec3::new(49.7, 0.0, 0.0),
            distance: 50.0,
            yaw: std::f64::consts::PI,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Perspective,
        };
        let panel = box_at([0.0, -50.0, -50.0], [100.0, 50.0, 50.0]);
        assert!(!footprint(&panel, &camera).is_empty());
        assert_eq!(paint_order(&[panel], &camera), vec![0]);
    }

    #[test]
    fn a_pair_that_shares_no_pixel_adds_no_ordering() {
        // The boxes are separated along Y, and the camera is on the second
        // box's side, so the separating-axis rule WOULD put box 1 in front.
        // Their silhouettes share no pixel, so the rule must stay silent and
        // the centre-depth fallback must paint the farther box 1 first.
        // Removing the silhouette gate adds the bogus relation and returns
        // [0, 1] instead: the conservative-overlap alternative ADR-0005
        // rejected.
        let camera = Camera {
            target: Vec3::ZERO,
            distance: 1000.0,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 50.0,
            projection: Projection::Perspective,
        };
        let a = box_at([-1.05, -773.35, -256.14], [76.27, -766.80, 64.54]);
        let b = box_at([-636.65, -109.29, 255.44], [-411.84, 24.47, 465.18]);
        assert!(
            !silhouettes_overlap(&footprint(&a, &camera), &footprint(&b, &camera)),
            "the two silhouettes must share no pixel"
        );
        assert_eq!(
            in_front(&a, &b, &camera),
            Some(false),
            "box 1 is on the camera's side of the separating plane"
        );
        assert_eq!(paint_order(&[a, b], &camera), vec![1, 0]);
    }
}
