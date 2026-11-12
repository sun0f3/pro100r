use std::collections::HashMap;
use std::path::Path;

use pro100r_core::collision::EngineConflictReport;
use pro100r_core::document::{Project, View};
use pro100r_core::geometry::{Aabb, Vec3};
use pro100r_core::io::storage;
use pro100r_core::scene::camera::{Camera, Projection, VIEWPORT};
use pro100r_core::scene::describe::{SceneDescription, SceneOptions, ScenePrimitive};
use pro100r_core::scene::pick::ray_aabb;
use pro100r_core::theme::scene;

/// A quad's corners as order-independent bit patterns.
type QuadKey = [[u64; 3]; 4];
/// Quad corners → panel index.
type QuadOwners = HashMap<QuadKey, usize>;

/// The checked-in `qqq` fixture; never the user's data directory.
fn qqq_project() -> Project {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/qqq.json");
    let (project, _view, _mode) = storage::load(&path).expect("the qqq fixture must load");
    project
}

/// The six faces of a panel box, in `describe::box_faces` order. The oracle
/// must recognise painted quads by exact corners, not by colour or plane.
fn faces(aabb: &Aabb) -> [[Vec3; 4]; 6] {
    let (min, max) = (aabb.min, aabb.max);
    [
        // +Z top
        [
            Vec3::new(min.x, min.y, max.z),
            Vec3::new(max.x, min.y, max.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(min.x, max.y, max.z),
        ],
        // -Z bottom
        [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(min.x, max.y, min.z),
        ],
        // +X
        [
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(max.x, min.y, max.z),
        ],
        // -X
        [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(min.x, max.y, min.z),
            Vec3::new(min.x, max.y, max.z),
            Vec3::new(min.x, min.y, max.z),
        ],
        // +Y
        [
            Vec3::new(min.x, max.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(min.x, max.y, max.z),
        ],
        // -Y
        [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, min.y, max.z),
            Vec3::new(min.x, min.y, max.z),
        ],
    ]
}

/// Order-independent key for a quad's corners: bit patterns, sorted.
fn quad_key(corners: &[Vec3; 4]) -> QuadKey {
    let mut key = [[0u64; 3]; 4];
    for (slot, corner) in corners.iter().enumerate() {
        key[slot] = [corner.x.to_bits(), corner.y.to_bits(), corner.z.to_bits()];
    }
    key.sort_unstable();
    key
}

/// Quad corners → panel index. Panics when two panels share a face exactly:
/// the oracle needs a unique owner, and the fixture has none.
fn quad_owners(project: &Project) -> QuadOwners {
    let mut owners = HashMap::new();
    for (index, panel) in project.panels.iter().enumerate() {
        for face in faces(&panel.aabb()) {
            let previous = owners.insert(quad_key(&face), index);
            assert!(
                previous.is_none(),
                "two panels share a face quad: {previous:?} and {index}"
            );
        }
    }
    owners
}

/// Panel indices in quad-paint order, consecutive duplicates collapsed.
fn quad_owner_runs(scene: &SceneDescription, owners: &QuadOwners) -> Vec<usize> {
    let mut runs = Vec::new();
    for primitive in &scene.primitives {
        let ScenePrimitive::Quad { corners, .. } = primitive else {
            continue;
        };
        let Some(&owner) = owners.get(&quad_key(corners)) else {
            continue;
        };
        if runs.last() != Some(&owner) {
            runs.push(owner);
        }
    }
    runs
}

/// A box edge's two endpoints as order-independent bit patterns.
type EdgeKey = ([u64; 3], [u64; 3]);

fn point_key(point: Vec3) -> [u64; 3] {
    [point.x.to_bits(), point.y.to_bits(), point.z.to_bits()]
}

fn edge_key(from: Vec3, to: Vec3) -> EdgeKey {
    let a = point_key(from);
    let b = point_key(to);
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// The twelve edges of a panel box, in `describe::box_edges` pairing.
fn edge_keys(aabb: &Aabb) -> Vec<EdgeKey> {
    let (min, max) = (aabb.min, aabb.max);
    let corner = [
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
    EDGES
        .iter()
        .map(|&(from, to)| edge_key(corner[from], corner[to]))
        .collect()
}

/// Edge endpoints → panel index. Panics when two panels share an entire
/// edge exactly: the group check needs a unique owner.
fn edge_owners(project: &Project) -> HashMap<EdgeKey, usize> {
    let mut owners = HashMap::new();
    for (index, panel) in project.panels.iter().enumerate() {
        for key in edge_keys(&panel.aabb()) {
            let previous = owners.insert(key, index);
            assert!(
                previous.is_none(),
                "two panels share an edge exactly: {previous:?} and {index}"
            );
        }
    }
    owners
}

/// Conflict-volume quads → panel index, by exact face corners.
fn conflict_volume_owners(conflicts: &EngineConflictReport) -> QuadOwners {
    let mut owners = HashMap::new();
    for (&panel, region) in &conflicts.outside_room {
        for face in faces(region) {
            owners.insert(quad_key(&face), panel);
        }
    }
    owners
}

/// Panel indices of every owned primitive in paint order, consecutive
/// duplicates collapsed. A panel that appears twice is split into two runs.
fn panel_runs(
    scene: &SceneDescription,
    face_owners: &QuadOwners,
    edge_owners: &HashMap<EdgeKey, usize>,
    volume_owners: &QuadOwners,
) -> Vec<usize> {
    let mut runs = Vec::new();
    for primitive in &scene.primitives {
        let owner = match primitive {
            ScenePrimitive::Quad { corners, .. } => face_owners
                .get(&quad_key(corners))
                .or_else(|| volume_owners.get(&quad_key(corners)))
                .copied(),
            ScenePrimitive::Line { from, to, .. } => {
                edge_owners.get(&edge_key(*from, *to)).copied()
            }
        };
        let Some(owner) = owner else {
            continue;
        };
        if runs.last() != Some(&owner) {
            runs.push(owner);
        }
    }
    runs
}

fn scene_for(
    project: &Project,
    camera: &Camera,
    options: &SceneOptions,
    conflicts: &EngineConflictReport,
) -> SceneDescription {
    SceneDescription::build(project, camera, conflicts, options)
}

#[test]
fn qqq_paints_the_near_vertical_panel_last() {
    let project = qqq_project();
    let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    let scene = scene_for(
        &project,
        &camera,
        &SceneOptions::new(View::Perspective),
        &EngineConflictReport::default(),
    );
    let order = quad_owner_runs(&scene, &quad_owners(&project));
    assert_eq!(
        order,
        vec![1, 2, 0],
        "qqq must paint the far vertical panel (1) before the bottom panel (2) \
         before the near vertical panel (0); got {order:?}"
    );
}

#[test]
fn overlays_stay_inside_their_panel_group() {
    let project = qqq_project();
    let face_owners = quad_owners(&project);
    let edge_owners = edge_owners(&project);
    let mut conflicts = EngineConflictReport::default();
    conflicts.conflicting.insert(1);
    // Force the conflict-volume branch: with no partner and no outside
    // region the branch is skipped and the volume would go untested.
    let panel = project.panels[1].aabb();
    let region = Aabb::new(
        panel.min + Vec3::new(1.0, 1.0, 1.0),
        panel.max - Vec3::new(1.0, 1.0, 1.0),
    );
    conflicts.outside_room.insert(1, region);
    let volume_owners = conflict_volume_owners(&conflicts);

    let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    let mut options = SceneOptions::new(View::Perspective);
    options.selection = vec![0, 1]; // both selected; 1 is the primary
    options.hover = Some(2);
    let scene = scene_for(&project, &camera, &options, &conflicts);

    // Faces, edge styling, red conflict lines, and the conflict volume all
    // belong to a panel: any overlay painted in a second pass after every
    // panel would put its owner into a second run.
    let runs = panel_runs(&scene, &face_owners, &edge_owners, &volume_owners);
    assert_eq!(
        runs,
        vec![1, 2, 0],
        "every Panel's faces, edges, selection/hover styling and conflict \
         markers must form one contiguous run; got {runs:?}"
    );

    let mut selection_edges = 0;
    let mut hover_edges = 0;
    let mut conflict_lines = 0;
    let mut volume_quads = 0;
    for primitive in &scene.primitives {
        match primitive {
            ScenePrimitive::Quad { corners, color } if *color == scene::CONFLICT_VOLUME => {
                assert!(
                    volume_owners.contains_key(&quad_key(corners)),
                    "a conflict-volume quad must belong to a panel group"
                );
                volume_quads += 1;
            }
            ScenePrimitive::Line {
                from, to, color, ..
            } => {
                let Some(&owner) = edge_owners.get(&edge_key(*from, *to)) else {
                    continue;
                };
                if *color == scene::SELECTION_EDGE {
                    assert!(
                        owner == 0 || owner == 1,
                        "selection edge belongs to panel {owner}, not a selected panel"
                    );
                    selection_edges += 1;
                } else if *color == scene::HOVER {
                    assert_eq!(owner, 2, "hover edge must belong to panel 2");
                    hover_edges += 1;
                } else if *color == scene::CONFLICT {
                    assert_eq!(owner, 1, "conflict edge must belong to panel 1");
                    conflict_lines += 1;
                }
            }
            _ => {}
        }
    }
    assert!(selection_edges > 0, "selection styling must be present");
    assert!(hover_edges > 0, "hover styling must be present");
    assert!(conflict_lines > 0, "conflict styling must be present");
    assert_eq!(volume_quads, 6, "the selected conflict volume is drawn");
}

/// Screen sample grid: 24 × 18 cell centres.
const GRID: (usize, usize) = (24, 18);
/// Two panel hits within this fraction of the room diagonal are a shared face.
const DEPTH_TOLERANCE_FRACTION: f64 = 1e-6;
/// A projected quad of (almost) zero area covers nothing.
const DEGENERATE_AREA: f64 = 1e-6; // px²
/// Faces flatter than this are edge-on and are not point-sampled.
const FACE_MIN_AREA: f64 = 1.0; // px²
const NUDGE_PIXELS: f64 = 0.3;

fn grid_points() -> Vec<(f64, f64)> {
    let mut points = Vec::with_capacity(GRID.0 * GRID.1);
    for row in 0..GRID.1 {
        for column in 0..GRID.0 {
            points.push((
                (column as f64 + 0.5) * VIEWPORT.0 / GRID.0 as f64,
                (row as f64 + 0.5) * VIEWPORT.1 / GRID.1 as f64,
            ));
        }
    }
    points
}

/// The quad's polygon after near-plane clipping and projection; `None` when
/// it clips away or a vertex is behind a perspective camera.
fn projected_polygon(camera: &Camera, corners: &[Vec3]) -> Option<Vec<(f64, f64)>> {
    let clipped = camera.clip_polygon_near(corners);
    if clipped.len() < 3 {
        return None;
    }
    clipped
        .iter()
        .map(|corner| camera.project(*corner, VIEWPORT))
        .collect()
}

fn polygon_area2(polygon: &[(f64, f64)]) -> f64 {
    let mut twice = 0.0;
    for (index, &(ax, ay)) in polygon.iter().enumerate() {
        let (bx, by) = polygon[(index + 1) % polygon.len()];
        twice += ax * by - bx * ay;
    }
    twice
}

/// Sign-agnostic point-in-convex-polygon test; the winding depends on the
/// face orientation, so accept either.
fn point_in_convex_polygon(point: (f64, f64), polygon: &[(f64, f64)]) -> bool {
    let mut positive = false;
    let mut negative = false;
    for (index, &(ax, ay)) in polygon.iter().enumerate() {
        let (bx, by) = polygon[(index + 1) % polygon.len()];
        let cross = (bx - ax) * (point.1 - ay) - (by - ay) * (point.0 - ax);
        if cross > 1e-9 {
            positive = true;
        }
        if cross < -1e-9 {
            negative = true;
        }
    }
    !(positive && negative)
}

/// The panel whose face quad paints last over `point`, with its primitive
/// index. Only quads whose corners match one of a panel's six AABB faces
/// count; room surfaces, shadows, and conflict volumes do not.
fn painted_panel(
    scene: &SceneDescription,
    owners: &QuadOwners,
    camera: &Camera,
    point: (f64, f64),
) -> Option<(usize, usize)> {
    let mut last = None;
    for (primitive_index, primitive) in scene.primitives.iter().enumerate() {
        let ScenePrimitive::Quad { corners, .. } = primitive else {
            continue;
        };
        let Some(&panel) = owners.get(&quad_key(corners)) else {
            continue;
        };
        let Some(polygon) = projected_polygon(camera, corners) else {
            continue;
        };
        if polygon_area2(&polygon).abs() < DEGENERATE_AREA {
            continue;
        }
        if point_in_convex_polygon(point, &polygon) {
            last = Some((panel, primitive_index));
        }
    }
    last
}

/// Panels whose entry distance ties the nearest hit within the shared-face
/// tolerance. `None` when the ray misses every panel.
fn nearest_panels(project: &Project, camera: &Camera, point: (f64, f64)) -> Option<Vec<usize>> {
    let (origin, direction) = camera.unproject(point, VIEWPORT)?;
    let hits: Vec<(f64, usize)> = project
        .panels
        .iter()
        .enumerate()
        .filter_map(|(index, panel)| ray_aabb(origin, direction, &panel.aabb()).map(|t| (t, index)))
        .collect();
    let nearest = hits.iter().map(|(t, _)| *t).fold(f64::INFINITY, f64::min);
    if !nearest.is_finite() {
        return None;
    }
    let tolerance = DEPTH_TOLERANCE_FRACTION * project.room.bounds().size().length();
    Some(
        hits.into_iter()
            .filter(|(t, _)| *t <= nearest + tolerance)
            .map(|(_, index)| index)
            .collect(),
    )
}

fn check_pixel(
    project: &Project,
    scene: &SceneDescription,
    owners: &QuadOwners,
    camera: &Camera,
    point: (f64, f64),
) -> Result<(), String> {
    let Some(candidates) = nearest_panels(project, camera, point) else {
        return Ok(()); // the ray hits no panel: nothing to judge
    };
    let angles = camera.view_angles();
    let context = format!(
        "yaw {:.1}°, pitch {:.1}°, {:?}, pixel ({:.2}, {:.2})",
        angles.yaw_deg, angles.pitch_deg, camera.projection, point.0, point.1
    );
    match painted_panel(scene, owners, camera, point) {
        None => Err(format!(
            "{context}: the ray hits panel(s) {candidates:?} but no panel face is painted"
        )),
        Some((painted, _)) if candidates.contains(&painted) => Ok(()),
        Some((painted, primitive)) => Err(format!(
            "{context}: the nearest panel is {candidates:?} but panel {painted} \
             painted last (primitive {primitive})"
        )),
    }
}

/// Grid plus targeted face samples, checked against the oracle.
fn check_all(
    project: &Project,
    scene: &SceneDescription,
    owners: &QuadOwners,
    camera: &Camera,
) -> Result<(), String> {
    for point in grid_points() {
        check_pixel(project, scene, owners, camera, point)?;
    }
    for point in targeted_points(project, camera) {
        check_pixel(project, scene, owners, camera, point)?;
    }
    Ok(())
}

/// Projected face centroid, corners, and edge midpoints, nudged inside the
/// face. The `qqq` artifact is a 1–2 px strip that a grid can miss; a face
/// centroid cannot.
fn targeted_points(project: &Project, camera: &Camera) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for panel in &project.panels {
        for face in faces(&panel.aabb()) {
            let Some(polygon) = projected_polygon(camera, &face) else {
                continue;
            };
            if polygon_area2(&polygon).abs() < FACE_MIN_AREA {
                continue; // edge-on: no interior to sample
            }
            let centroid = centroid_of(&polygon);
            let mut candidates = vec![centroid];
            for (index, &corner) in polygon.iter().enumerate() {
                candidates.push(corner);
                candidates.push(midpoint(corner, polygon[(index + 1) % polygon.len()]));
            }
            for candidate in candidates {
                let point = nudge_toward(candidate, centroid, NUDGE_PIXELS);
                if (0.0..VIEWPORT.0).contains(&point.0) && (0.0..VIEWPORT.1).contains(&point.1) {
                    points.push(point);
                }
            }
        }
    }
    points
}

fn centroid_of(polygon: &[(f64, f64)]) -> (f64, f64) {
    let count = polygon.len() as f64;
    let (x, y) = polygon
        .iter()
        .fold((0.0, 0.0), |(x, y), point| (x + point.0, y + point.1));
    (x / count, y / count)
}

fn midpoint(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5)
}

fn nudge_toward(from: (f64, f64), to: (f64, f64), pixels: f64) -> (f64, f64) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = (dx * dx + dy * dy).sqrt();
    if length <= pixels {
        return to;
    }
    (from.0 + dx / length * pixels, from.1 + dy / length * pixels)
}

#[test]
fn the_camera_sweep_paints_the_nearest_panel_last() {
    let project = qqq_project();
    let owners = quad_owners(&project);
    let conflicts = EngineConflictReport::default();
    let base = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    for projection in [Projection::Perspective, Projection::Orthographic] {
        for step in 0..24 {
            for pitch_degrees in [-60.0_f64, -30.0, 0.0, 30.0, 60.0] {
                let camera = Camera {
                    yaw: step as f64 * std::f64::consts::TAU / 24.0,
                    pitch: pitch_degrees.to_radians(),
                    projection,
                    ..base
                };
                let scene = scene_for(
                    &project,
                    &camera,
                    &SceneOptions::new(View::Perspective),
                    &conflicts,
                );
                if let Err(message) = check_all(&project, &scene, &owners, &camera) {
                    panic!("{message}");
                }
            }
        }
    }
}

/// The same panel quads, grouped in document order instead of paint order.
fn document_order_scene(
    scene: &SceneDescription,
    owners: &QuadOwners,
    panels: usize,
) -> SceneDescription {
    let mut groups = vec![Vec::new(); panels];
    let mut shared = Vec::new(); // room, shadows, lines
    for primitive in &scene.primitives {
        match primitive {
            ScenePrimitive::Quad { corners, .. } => match owners.get(&quad_key(corners)) {
                Some(&panel) => groups[panel].push(*primitive),
                None => shared.push(*primitive),
            },
            ScenePrimitive::Line { .. } => shared.push(*primitive),
        }
    }
    let mut primitives = shared;
    for mut group in groups {
        primitives.append(&mut group);
    }
    SceneDescription { primitives }
}

#[test]
fn the_oracle_rejects_document_order() {
    let project = qqq_project();
    let owners = quad_owners(&project);
    let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    let conflicts = EngineConflictReport::default();
    let options = SceneOptions::new(View::Perspective);
    let scene = scene_for(&project, &camera, &options, &conflicts);
    assert!(
        check_all(&project, &scene, &owners, &camera).is_ok(),
        "the geometric paint order must pass the oracle"
    );
    let document = document_order_scene(&scene, &owners, project.panels.len());
    assert!(
        check_all(&project, &document, &owners, &camera).is_err(),
        "the oracle must reject document order: that is the bug this plan fixes"
    );
}

#[test]
fn every_view_paints_the_nearest_panel_last() {
    let project = qqq_project();
    let owners = quad_owners(&project);
    let conflicts = EngineConflictReport::default();
    for view in [
        View::Perspective,
        View::Front,
        View::Rear,
        View::Top,
        View::Bottom,
    ] {
        let camera = Camera::for_view(view, &project.room, VIEWPORT);
        let scene = scene_for(&project, &camera, &SceneOptions::new(view), &conflicts);
        if let Err(message) = check_all(&project, &scene, &owners, &camera) {
            panic!("{view:?}: {message}");
        }
    }
}

/// Cameras whose position crosses the plane `x = seam_x`, 0.01 rad to either
/// side of each yaw that puts the camera on that plane. Two yaw solutions
/// exist for every seam, hence four cameras.
fn flip_cameras(base: &Camera, seam_x: f64) -> Vec<Camera> {
    let ratio = (seam_x - base.target.x) / (base.distance * base.pitch.cos());
    if ratio.abs() > 1.0 {
        return Vec::new();
    }
    let yaw = ratio.acos();
    let mut cameras = Vec::new();
    for sign in [-1.0, 1.0] {
        for step in [-0.01, 0.01] {
            cameras.push(Camera {
                yaw: sign * yaw + step,
                ..*base
            });
        }
    }
    cameras
}

#[test]
fn the_order_is_right_on_both_sides_of_each_separating_plane() {
    let project = qqq_project();
    let owners = quad_owners(&project);
    let conflicts = EngineConflictReport::default();
    let base = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    // A and C share x = 589.73; B and C share x = 45.93.
    let seams = [
        project.panels[0].aabb().min.x,
        project.panels[1].aabb().max.x,
    ];
    for seam in seams {
        let cameras = flip_cameras(&base, seam);
        assert!(
            !cameras.is_empty(),
            "the fixture must place the camera on both sides of x = {seam}"
        );
        for camera in cameras {
            for projection in [Projection::Perspective, Projection::Orthographic] {
                let camera = Camera {
                    projection,
                    ..camera
                };
                let scene = scene_for(
                    &project,
                    &camera,
                    &SceneOptions::new(View::Perspective),
                    &conflicts,
                );
                if let Err(message) = check_all(&project, &scene, &owners, &camera) {
                    panic!("seam x = {seam}: {message}");
                }
            }
        }
    }
}
