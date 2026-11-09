use crate::document::{Panel, Project};
use crate::engine::collision::EngineConflictReport;
use crate::geometry::{Aabb, Vec3};
use crate::scene::camera::Camera;
use crate::scene::pick::ActiveSurface;

/// One drawable primitive. Quads are filled faces; lines are silhouette
/// edges. Colors are RGBA in 0..1; the alpha is honoured by the front end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScenePrimitive {
    Quad { corners: [Vec3; 4], color: [f32; 4] },
    Line { from: Vec3, to: Vec3, color: [f32; 4] },
}

impl ScenePrimitive {
    /// True when the primitive uses the conflict colour.
    pub fn is_red(&self) -> bool {
        let color = match self {
            ScenePrimitive::Quad { color, .. } => color,
            ScenePrimitive::Line { color, .. } => color,
        };
        color[0] > 0.6 && color[1] < 0.35 && color[2] < 0.35
    }
}

/// A drawable 3D scene: pure data, no GPUI. Turns a document + camera into
/// primitives any front end can render.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneDescription {
    pub primitives: Vec<ScenePrimitive>,
}

// Named colors (the exact values are free choices; named for review).
const SELECTION_COLOR: [f32; 4] = [1.0, 0.84, 0.0, 1.0]; // amber outline
const CONFLICT_COLOR: [f32; 4] = [1.0, 0.1, 0.1, 1.0]; // solid red edges
const CONFLICT_VOLUME_COLOR: [f32; 4] = [1.0, 0.15, 0.15, 0.35]; // translucent red volume
const EDGE_COLOR: [f32; 4] = [0.15, 0.12, 0.08, 1.0]; // dark silhouette
const GRID_COLOR: [f32; 4] = [0.6, 0.6, 0.6, 0.5]; // room grid
const ROOM_SURFACE_COLOR: [f32; 4] = [0.93, 0.93, 0.9, 1.0]; // pale walls
const GRID_STEP: f64 = 500.0; // room grid, 500 mm

impl SceneDescription {
    /// Describes the scene: the room's camera-facing surfaces with a grid,
    /// then every panel with six lit faces and silhouette edges, selection
    /// highlighting, and conflict markers.
    pub fn build(
        project: &Project,
        camera: &Camera,
        selection: Option<usize>,
        conflicts: &EngineConflictReport,
    ) -> SceneDescription {
        let room = &project.room;
        let bounds = room.bounds();
        let mut primitives = Vec::new();

        // The room's camera-facing surfaces and a grid on them.
        for surface in visible_surfaces(camera) {
            let quad = surface_quad(surface, &bounds);
            primitives.push(ScenePrimitive::Quad {
                corners: quad,
                color: ROOM_SURFACE_COLOR,
            });
            for line in surface_grid(surface, &bounds) {
                primitives.push(ScenePrimitive::Line {
                    from: line.0,
                    to: line.1,
                    color: GRID_COLOR,
                });
            }
        }

        for (index, panel) in project.panels.iter().enumerate() {
            let selected = selection == Some(index);
            let conflicting = conflicts.conflicting.contains(&index);

            // Six lit faces.
            for face in box_faces(&panel.aabb()) {
                primitives.push(ScenePrimitive::Quad {
                    corners: face.corners,
                    color: lit_color(panel, face.normal, selected),
                });
            }
            // Silhouette edges.
            for edge in box_edges(&panel.aabb()) {
                primitives.push(ScenePrimitive::Line {
                    from: edge.0,
                    to: edge.1,
                    color: if selected { SELECTION_COLOR } else { EDGE_COLOR },
                });
            }
            // Conflict markers: red edges for every conflicting panel.
            if conflicting {
                for edge in box_edges(&panel.aabb()) {
                    primitives.push(ScenePrimitive::Line {
                        from: edge.0,
                        to: edge.1,
                        color: CONFLICT_COLOR,
                    });
                }
                // The selected conflicting panel additionally shows a
                // translucent red volume over the conflict region.
                if selected {
                    if let Some(region) = conflict_region(index, panel, project, conflicts) {
                        for face in box_faces(&region) {
                            primitives.push(ScenePrimitive::Quad {
                                corners: face.corners,
                                color: CONFLICT_VOLUME_COLOR,
                            });
                        }
                    }
                }
            }
        }

        SceneDescription { primitives }
    }
}

/// The conflict region of a panel: the intersection with its first partner,
/// or the part outside the room.
fn conflict_region(
    index: usize,
    panel: &Panel,
    project: &Project,
    conflicts: &EngineConflictReport,
) -> Option<Aabb> {
    if let Some(outside) = conflicts.outside_room.get(&index) {
        return Some(*outside);
    }
    let partner_index = conflicts.partners.get(&index)?.first()?;
    let partner_aabb = project.panels.get(*partner_index)?.aabb();
    let aabb = panel.aabb();
    let min = Vec3::new(
        aabb.min.x.max(partner_aabb.min.x),
        aabb.min.y.max(partner_aabb.min.y),
        aabb.min.z.max(partner_aabb.min.z),
    );
    let max = Vec3::new(
        aabb.max.x.min(partner_aabb.max.x),
        aabb.max.y.min(partner_aabb.max.y),
        aabb.max.z.min(partner_aabb.max.z),
    );
    // A non-empty intersection only.
    if min.x < max.x && min.y < max.y && min.z < max.z {
        Some(Aabb::new(min, max))
    } else {
        None
    }
}

/// The room surfaces currently facing the camera (the camera-position rule;
/// works for side views too, since their cameras stand on their side).
fn visible_surfaces(camera: &Camera) -> Vec<ActiveSurface> {
    let position = camera.position();
    let center = camera.target;
    let mut surfaces = Vec::with_capacity(3);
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

/// The surface's four corners, wound consistently.
fn surface_quad(surface: ActiveSurface, bounds: &Aabb) -> [Vec3; 4] {
    let (min, max) = (bounds.min, bounds.max);
    match surface {
        ActiveSurface::Floor => [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(min.x, max.y, min.z),
        ],
        ActiveSurface::Ceiling => [
            Vec3::new(min.x, min.y, max.z),
            Vec3::new(max.x, min.y, max.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(min.x, max.y, max.z),
        ],
        ActiveSurface::Left => [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(min.x, max.y, min.z),
            Vec3::new(min.x, max.y, max.z),
            Vec3::new(min.x, min.y, max.z),
        ],
        ActiveSurface::Right => [
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(max.x, min.y, max.z),
        ],
        ActiveSurface::Front => [
            Vec3::new(min.x, max.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(min.x, max.y, max.z),
        ],
        ActiveSurface::Back => [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, min.y, max.z),
            Vec3::new(min.x, min.y, max.z),
        ],
    }
}

/// Grid lines across the surface, every `GRID_STEP` millimetres.
fn surface_grid(surface: ActiveSurface, bounds: &Aabb) -> Vec<(Vec3, Vec3)> {
    let mut lines = Vec::new();
    let (min, max) = (bounds.min, bounds.max);
    match surface {
        ActiveSurface::Floor | ActiveSurface::Ceiling => {
            let z = if surface == ActiveSurface::Floor { min.z } else { max.z };
            let mut x = min.x;
            while x <= max.x + 1e-6 {
                lines.push((Vec3::new(x, min.y, z), Vec3::new(x, max.y, z)));
                x += GRID_STEP;
            }
            let mut y = min.y;
            while y <= max.y + 1e-6 {
                lines.push((Vec3::new(min.x, y, z), Vec3::new(max.x, y, z)));
                y += GRID_STEP;
            }
        }
        ActiveSurface::Left | ActiveSurface::Right => {
            let x = if surface == ActiveSurface::Left { min.x } else { max.x };
            let mut y = min.y;
            while y <= max.y + 1e-6 {
                lines.push((Vec3::new(x, y, min.z), Vec3::new(x, y, max.z)));
                y += GRID_STEP;
            }
            let mut z = min.z;
            while z <= max.z + 1e-6 {
                lines.push((Vec3::new(x, min.y, z), Vec3::new(x, max.y, z)));
                z += GRID_STEP;
            }
        }
        ActiveSurface::Front | ActiveSurface::Back => {
            let y = if surface == ActiveSurface::Back { min.y } else { max.y };
            let mut x = min.x;
            while x <= max.x + 1e-6 {
                lines.push((Vec3::new(x, y, min.z), Vec3::new(x, y, max.z)));
                x += GRID_STEP;
            }
            let mut z = min.z;
            while z <= max.z + 1e-6 {
                lines.push((Vec3::new(min.x, y, z), Vec3::new(max.x, y, z)));
                z += GRID_STEP;
            }
        }
    }
    lines
}

/// One face of a box: its corners and outward normal.
struct Face {
    corners: [Vec3; 4],
    normal: Vec3,
}

/// The six faces of an axis-aligned box.
fn box_faces(aabb: &Aabb) -> Vec<Face> {
    let (min, max) = (aabb.min, aabb.max);
    vec![
        Face { // +Z top
            corners: [Vec3::new(min.x, min.y, max.z), Vec3::new(max.x, min.y, max.z), Vec3::new(max.x, max.y, max.z), Vec3::new(min.x, max.y, max.z)],
            normal: Vec3::new(0.0, 0.0, 1.0),
        },
        Face { // -Z bottom
            corners: [Vec3::new(min.x, min.y, min.z), Vec3::new(max.x, min.y, min.z), Vec3::new(max.x, max.y, min.z), Vec3::new(min.x, max.y, min.z)],
            normal: Vec3::new(0.0, 0.0, -1.0),
        },
        Face { // +X
            corners: [Vec3::new(max.x, min.y, min.z), Vec3::new(max.x, max.y, min.z), Vec3::new(max.x, max.y, max.z), Vec3::new(max.x, min.y, max.z)],
            normal: Vec3::new(1.0, 0.0, 0.0),
        },
        Face { // -X
            corners: [Vec3::new(min.x, min.y, min.z), Vec3::new(min.x, max.y, min.z), Vec3::new(min.x, max.y, max.z), Vec3::new(min.x, min.y, max.z)],
            normal: Vec3::new(-1.0, 0.0, 0.0),
        },
        Face { // +Y
            corners: [Vec3::new(min.x, max.y, min.z), Vec3::new(max.x, max.y, min.z), Vec3::new(max.x, max.y, max.z), Vec3::new(min.x, max.y, max.z)],
            normal: Vec3::new(0.0, 1.0, 0.0),
        },
        Face { // -Y
            corners: [Vec3::new(min.x, min.y, min.z), Vec3::new(max.x, min.y, min.z), Vec3::new(max.x, min.y, max.z), Vec3::new(min.x, min.y, max.z)],
            normal: Vec3::new(0.0, -1.0, 0.0),
        },
    ]
}

/// The 12 silhouette edges of an axis-aligned box.
fn box_edges(aabb: &Aabb) -> Vec<(Vec3, Vec3)> {
    let (min, max) = (aabb.min, aabb.max);
    let c = [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(max.x, max.y, max.z),
        Vec3::new(min.x, max.y, max.z),
    ];
    vec![
        (c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0]),
        (c[4], c[5]), (c[5], c[6]), (c[6], c[7]), (c[7], c[4]),
        (c[0], c[4]), (c[1], c[5]), (c[2], c[6]), (c[3], c[7]),
    ]
}

/// The panel's color with a simple directional-light factor per face so the
/// orientation is readable. The selected panel gets the highlight color.
fn lit_color(panel: &Panel, normal: Vec3, selected: bool) -> [f32; 4] {
    if selected {
        return SELECTION_COLOR;
    }
    // A light from above and slightly to the front.
    let light = Vec3::new(0.3, -0.3, 1.0).normalized();
    let factor = 0.55 + 0.45 * normal.dot(light).abs();
    [
        (panel.color[0] as f32 / 255.0) * factor as f32,
        (panel.color[1] as f32 / 255.0) * factor as f32,
        (panel.color[2] as f32 / 255.0) * factor as f32,
        1.0,
    ]
}
