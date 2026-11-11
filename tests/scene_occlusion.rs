use std::collections::HashMap;
use std::path::Path;

use pro100r::document::{Project, View};
use pro100r::engine::collision::EngineConflictReport;
use pro100r::geometry::{Aabb, Vec3};
use pro100r::io::storage;
use pro100r::scene::camera::{Camera, VIEWPORT};
use pro100r::scene::describe::{SceneDescription, SceneOptions, ScenePrimitive};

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
    let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
    let mut options = SceneOptions::new(View::Perspective);
    options.selection = vec![0];
    options.hover = Some(1);
    let mut conflicts = EngineConflictReport::default();
    conflicts.conflicting.insert(1);
    let scene = scene_for(&project, &camera, &options, &conflicts);
    let runs = quad_owner_runs(&scene, &quad_owners(&project));
    assert_eq!(
        runs,
        vec![1, 2, 0],
        "selection, hover, and conflict styling must not split a panel group \
         or change the paint order; got {runs:?}"
    );
}
