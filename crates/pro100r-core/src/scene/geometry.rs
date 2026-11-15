//! Geometry shared by the GPU scene: room surfaces and grid, the axis triad,
//! panel shadows, visible box edges and conflict regions. This is pure data;
//! there is no painter and no draw order.

use crate::collision::EngineConflictReport;
use crate::document::{Panel, Project, Room};
use crate::geometry::{Aabb, Vec3};
use crate::scene::camera::Camera;
use crate::scene::pick::ActiveSurface;
use crate::theme::SceneTokens;

const GRID_STEP: f64 = super::GRID_STEP_MM;
const AXIS_LENGTH_FRACTION: f64 = 0.4;

/// One axis of the world triad, ready to become a scene line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AxisLine {
    pub from: Vec3,
    pub to: Vec3,
    pub color: [f32; 4],
    pub width: f32,
}

/// One face of a box: its corners and outward normal.
struct Face {
    corners: [Vec3; 4],
    normal: Vec3,
}

/// True when a face's outward normal points toward the camera. For an
/// orthographic camera the position is irrelevant: every ray travels along
/// the view direction, so the normal is compared with −view.
fn face_toward_camera(face: &Face, camera: &Camera) -> bool {
    if camera.is_orthographic() {
        face.normal.dot(camera.view_direction()) < -1e-9
    } else {
        let center = (face.corners[0] + face.corners[1] + face.corners[2] + face.corners[3]) * 0.25;
        face.normal.dot(camera.position() - center) > 1e-9
    }
}

/// The selected panel's footprint on a visible room surface: its extent on
/// the two in-plane axes, clipped to the surface, inset half a millimetre into
/// the room so it paints over the surface instead of z-fighting with it.
pub(crate) fn shadow_quad(panel: &Panel, surface: ActiveSurface, room: &Aabb) -> Option<[Vec3; 4]> {
    const INSET: f64 = 0.5;
    let aabb = panel.aabb();
    let (room_min, room_max) = (room.min, room.max);
    let (min, max) = (aabb.min, aabb.max);
    let clamp = |value: f64, low: f64, high: f64| value.clamp(low, high);
    match surface {
        ActiveSurface::Floor | ActiveSurface::Ceiling => {
            let z = if surface == ActiveSurface::Floor {
                room_min.z + INSET
            } else {
                room_max.z - INSET
            };
            let x0 = clamp(min.x, room_min.x, room_max.x);
            let x1 = clamp(max.x, room_min.x, room_max.x);
            let y0 = clamp(min.y, room_min.y, room_max.y);
            let y1 = clamp(max.y, room_min.y, room_max.y);
            if x1 <= x0 || y1 <= y0 {
                return None;
            }
            Some([
                Vec3::new(x0, y0, z),
                Vec3::new(x1, y0, z),
                Vec3::new(x1, y1, z),
                Vec3::new(x0, y1, z),
            ])
        }
        ActiveSurface::Left | ActiveSurface::Right => {
            let x = if surface == ActiveSurface::Left {
                room_min.x + INSET
            } else {
                room_max.x - INSET
            };
            let y0 = clamp(min.y, room_min.y, room_max.y);
            let y1 = clamp(max.y, room_min.y, room_max.y);
            let z0 = clamp(min.z, room_min.z, room_max.z);
            let z1 = clamp(max.z, room_min.z, room_max.z);
            if y1 <= y0 || z1 <= z0 {
                return None;
            }
            Some([
                Vec3::new(x, y0, z0),
                Vec3::new(x, y1, z0),
                Vec3::new(x, y1, z1),
                Vec3::new(x, y0, z1),
            ])
        }
        ActiveSurface::Front | ActiveSurface::Back => {
            let y = if surface == ActiveSurface::Back {
                room_min.y + INSET
            } else {
                room_max.y - INSET
            };
            let x0 = clamp(min.x, room_min.x, room_max.x);
            let x1 = clamp(max.x, room_min.x, room_max.x);
            let z0 = clamp(min.z, room_min.z, room_max.z);
            let z1 = clamp(max.z, room_min.z, room_max.z);
            if x1 <= x0 || z1 <= z0 {
                return None;
            }
            Some([
                Vec3::new(x0, y, z0),
                Vec3::new(x1, y, z0),
                Vec3::new(x1, y, z1),
                Vec3::new(x0, y, z1),
            ])
        }
    }
}

/// The conflict region of a panel: the intersection with its first partner,
/// or the part outside the room.
pub(crate) fn conflict_region(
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
    if min.x < max.x && min.y < max.y && min.z < max.z {
        Some(Aabb::new(min, max))
    } else {
        None
    }
}

/// The world axes as three coloured lines from the visible interior corner
/// of the room: X red, Y green, Z blue. The corner is the common corner of
/// the visible surfaces, and each axis runs from it along that surface's
/// inward normal. Its length scales with the smallest room dimension.
pub(crate) fn axis_triad(
    room: &Room,
    surfaces: &[ActiveSurface],
    palette: &SceneTokens,
) -> [AxisLine; 3] {
    let bounds = room.bounds();
    let mut corner = Vec3::ZERO;
    let mut directions = [Vec3::new(1.0, 1.0, 1.0); 3];
    for surface in surfaces {
        let (index, plane, inward) = match surface {
            ActiveSurface::Left => (0, bounds.min.x, 1.0),
            ActiveSurface::Right => (0, bounds.max.x, -1.0),
            ActiveSurface::Back => (1, bounds.min.y, 1.0),
            ActiveSurface::Front => (1, bounds.max.y, -1.0),
            ActiveSurface::Floor => (2, bounds.min.z, 1.0),
            ActiveSurface::Ceiling => (2, bounds.max.z, -1.0),
        };
        corner = corner.with_component(index, plane);
        directions[index] = Vec3::ZERO.with_component(index, inward);
    }
    let length = room.width.min(room.depth).min(room.height) * AXIS_LENGTH_FRACTION;
    let line = |direction: Vec3, color: [f32; 4]| AxisLine {
        from: corner,
        to: corner + direction * length,
        color,
        width: 1.0,
    };
    [
        line(directions[0], palette.axis_x),
        line(directions[1], palette.axis_y),
        line(directions[2], palette.axis_z),
    ]
}

/// The surface's four corners, wound consistently.
pub(crate) fn surface_quad(surface: ActiveSurface, bounds: &Aabb) -> [Vec3; 4] {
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
pub(crate) fn surface_grid(surface: ActiveSurface, bounds: &Aabb) -> Vec<(Vec3, Vec3)> {
    let mut lines = Vec::new();
    let (min, max) = (bounds.min, bounds.max);
    match surface {
        ActiveSurface::Floor | ActiveSurface::Ceiling => {
            let z = if surface == ActiveSurface::Floor {
                min.z
            } else {
                max.z
            };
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
            let x = if surface == ActiveSurface::Left {
                min.x
            } else {
                max.x
            };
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
            let y = if surface == ActiveSurface::Back {
                min.y
            } else {
                max.y
            };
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

/// The six faces of an axis-aligned box.
fn box_faces(aabb: &Aabb) -> Vec<Face> {
    let (min, max) = (aabb.min, aabb.max);
    vec![
        Face {
            corners: [
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
            normal: Vec3::new(0.0, 0.0, 1.0),
        },
        Face {
            corners: [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(min.x, max.y, min.z),
            ],
            normal: Vec3::new(0.0, 0.0, -1.0),
        },
        Face {
            corners: [
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, min.y, max.z),
            ],
            normal: Vec3::new(1.0, 0.0, 0.0),
        },
        Face {
            corners: [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(min.x, min.y, max.z),
            ],
            normal: Vec3::new(-1.0, 0.0, 0.0),
        },
        Face {
            corners: [
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
            normal: Vec3::new(0.0, 1.0, 0.0),
        },
        Face {
            corners: [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(min.x, min.y, max.z),
            ],
            normal: Vec3::new(0.0, -1.0, 0.0),
        },
    ]
}

/// One edge of a box and its two adjacent faces in [`box_faces`] order.
struct Edge {
    from: Vec3,
    to: Vec3,
    faces: [usize; 2],
}

/// The 12 edges of an axis-aligned box. Face order is `[+Z, -Z, +X, -X, +Y, -Y]`.
fn box_edges(aabb: &Aabb) -> Vec<Edge> {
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
    let edge = |from: usize, to: usize, faces: [usize; 2]| Edge {
        from: c[from],
        to: c[to],
        faces,
    };
    vec![
        edge(0, 1, [1, 5]),
        edge(1, 2, [1, 2]),
        edge(2, 3, [1, 4]),
        edge(3, 0, [1, 3]),
        edge(4, 5, [0, 5]),
        edge(5, 6, [0, 2]),
        edge(6, 7, [0, 4]),
        edge(7, 4, [0, 3]),
        edge(0, 4, [3, 5]),
        edge(1, 5, [2, 5]),
        edge(2, 6, [2, 4]),
        edge(3, 7, [3, 4]),
    ]
}

/// The edges of a box that border at least one face pointing toward the
/// camera. Hidden edges are not drawn at all, so their thick screen-space
/// quads cannot leak past a panel's silhouette; depth still hides edges
/// behind other panels.
pub(crate) fn visible_box_edges(aabb: &Aabb, camera: &Camera, xray: bool) -> Vec<(Vec3, Vec3)> {
    let faces = box_faces(aabb);
    let visible: Vec<bool> = faces
        .iter()
        .map(|face| xray || face_toward_camera(face, camera))
        .collect();
    box_edges(aabb)
        .into_iter()
        .filter(|edge| visible[edge.faces[0]] || visible[edge.faces[1]])
        .map(|edge| (edge.from, edge.to))
        .collect()
}
