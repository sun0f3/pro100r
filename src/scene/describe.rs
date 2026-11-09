use crate::document::{Panel, Project, Room};
use crate::engine::collision::EngineConflictReport;
use crate::geometry::{Aabb, Vec3};
use crate::scene::camera::Camera;
use crate::scene::pick::{visible_surfaces, ActiveSurface};
use crate::theme::scene;

/// One drawable primitive. Quads are filled faces; lines are silhouette
/// edges. Colors are RGBA in 0..1; the alpha is honoured by the front end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScenePrimitive {
    Quad {
        corners: [Vec3; 4],
        color: [f32; 4],
    },
    Line {
        from: Vec3,
        to: Vec3,
        color: [f32; 4],
    },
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

const GRID_STEP: f64 = 500.0; // room grid, 500 mm

/// The axis length as a fraction of the room's smallest dimension.
const AXIS_LENGTH_FRACTION: f64 = 0.4;

impl SceneDescription {
    /// Describes the scene: the room's interior surfaces (the far walls and
    /// the floor or ceiling) with a grid, the world axes at the room origin,
    /// then every panel with six lit faces and silhouette edges, selection
    /// highlighting, and conflict markers.
    pub fn build(
        project: &Project,
        camera: &Camera,
        selection: Option<usize>,
        hover: Option<usize>,
        conflicts: &EngineConflictReport,
    ) -> SceneDescription {
        let room = &project.room;
        let bounds = room.bounds();
        let mut primitives = Vec::new();

        // The room's interior surfaces and a grid on them. The near walls
        // are left out: the camera stands outside the room and looks in.
        for surface in visible_surfaces(camera) {
            let quad = surface_quad(surface, &bounds);
            primitives.push(ScenePrimitive::Quad {
                corners: quad,
                color: scene::ROOM,
            });
            for line in surface_grid(surface, &bounds) {
                primitives.push(ScenePrimitive::Line {
                    from: line.0,
                    to: line.1,
                    color: scene::GRID,
                });
            }
        }

        // The world axes at the visible interior corner, over the room and
        // under the panels.
        primitives.extend(axis_triad(room, camera));

        for (index, panel) in project.panels.iter().enumerate() {
            let selected = selection == Some(index);
            let hovered = hover == Some(index);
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
                    color: if selected {
                        scene::SELECTION
                    } else if hovered {
                        scene::HOVER
                    } else {
                        scene::EDGE
                    },
                });
            }
            // Conflict markers: red edges for every conflicting panel.
            if conflicting {
                for edge in box_edges(&panel.aabb()) {
                    primitives.push(ScenePrimitive::Line {
                        from: edge.0,
                        to: edge.1,
                        color: scene::CONFLICT,
                    });
                }
                // The selected conflicting panel additionally shows a
                // translucent red volume over the conflict region.
                if selected {
                    if let Some(region) = conflict_region(index, panel, project, conflicts) {
                        for face in box_faces(&region) {
                            primitives.push(ScenePrimitive::Quad {
                                corners: face.corners,
                                color: scene::CONFLICT_VOLUME,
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

/// The world axes as three coloured lines from the visible interior corner
/// of the room: X red, Y green, Z blue. The corner is the common corner of
/// the three visible surfaces, and each axis runs from it along that
/// surface's inward normal — so the triad lies exactly on the room edges
/// that meet in the corner. Its length scales with the smallest room
/// dimension so the triad reads at any room size.
fn axis_triad(room: &Room, camera: &Camera) -> [ScenePrimitive; 3] {
    let bounds = room.bounds();
    let mut corner = Vec3::ZERO;
    let mut directions = [Vec3::ZERO; 3];
    for surface in visible_surfaces(camera) {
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
    let line = |direction: Vec3, color: [f32; 4]| ScenePrimitive::Line {
        from: corner,
        to: corner + direction * length,
        color,
    };
    [
        line(directions[0], scene::AXIS_X),
        line(directions[1], scene::AXIS_Y),
        line(directions[2], scene::AXIS_Z),
    ]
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

/// One face of a box: its corners and outward normal.
struct Face {
    corners: [Vec3; 4],
    normal: Vec3,
}

/// The six faces of an axis-aligned box.
fn box_faces(aabb: &Aabb) -> Vec<Face> {
    let (min, max) = (aabb.min, aabb.max);
    vec![
        Face {
            // +Z top
            corners: [
                Vec3::new(min.x, min.y, max.z),
                Vec3::new(max.x, min.y, max.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
            normal: Vec3::new(0.0, 0.0, 1.0),
        },
        Face {
            // -Z bottom
            corners: [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(min.x, max.y, min.z),
            ],
            normal: Vec3::new(0.0, 0.0, -1.0),
        },
        Face {
            // +X
            corners: [
                Vec3::new(max.x, min.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(max.x, min.y, max.z),
            ],
            normal: Vec3::new(1.0, 0.0, 0.0),
        },
        Face {
            // -X
            corners: [
                Vec3::new(min.x, min.y, min.z),
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(min.x, max.y, max.z),
                Vec3::new(min.x, min.y, max.z),
            ],
            normal: Vec3::new(-1.0, 0.0, 0.0),
        },
        Face {
            // +Y
            corners: [
                Vec3::new(min.x, max.y, min.z),
                Vec3::new(max.x, max.y, min.z),
                Vec3::new(max.x, max.y, max.z),
                Vec3::new(min.x, max.y, max.z),
            ],
            normal: Vec3::new(0.0, 1.0, 0.0),
        },
        Face {
            // -Y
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
        (c[0], c[1]),
        (c[1], c[2]),
        (c[2], c[3]),
        (c[3], c[0]),
        (c[4], c[5]),
        (c[5], c[6]),
        (c[6], c[7]),
        (c[7], c[4]),
        (c[0], c[4]),
        (c[1], c[5]),
        (c[2], c[6]),
        (c[3], c[7]),
    ]
}

/// The panel's color with a simple directional-light factor per face so the
/// orientation is readable. The selected panel gets the highlight color.
fn lit_color(panel: &Panel, normal: Vec3, selected: bool) -> [f32; 4] {
    if selected {
        return scene::SELECTION;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::View;
    use crate::engine::collision::EngineConflictReport;
    use crate::scene::camera::{Camera, VIEWPORT};

    fn project() -> Project {
        Project::new("Test", Room::new(4000.0, 3000.0, 2500.0).unwrap())
    }

    fn scene(camera: &Camera) -> SceneDescription {
        SceneDescription::build(
            &project(),
            camera,
            None,
            None,
            &EngineConflictReport::default(),
        )
    }

    #[test]
    fn the_room_is_drawn_as_an_open_corner_of_its_interior_surfaces() {
        let camera = Camera::for_view(View::Perspective, &project().room, VIEWPORT);
        let scene = scene(&camera);
        let mut room_quads = 0;
        for primitive in &scene.primitives {
            let ScenePrimitive::Quad { corners, color } = primitive else {
                continue;
            };
            if *color != scene::ROOM {
                continue;
            }
            room_quads += 1;
            let interior = corners.iter().all(|c| c.x == 0.0)
                || corners.iter().all(|c| c.y == 3000.0)
                || corners.iter().all(|c| c.z == 0.0);
            assert!(
                interior,
                "the scene draws a near wall instead of the room interior: {corners:?}"
            );
        }
        assert_eq!(room_quads, 3, "the three interior surfaces are drawn");
    }

    #[test]
    fn the_scene_draws_the_three_world_axes_at_the_visible_corner() {
        let camera = Camera::for_view(View::Perspective, &project().room, VIEWPORT);
        let scene = scene(&camera);
        let axes: Vec<(Vec3, Vec3, [f32; 4])> = scene
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                ScenePrimitive::Line { from, to, color }
                    if [scene::AXIS_X, scene::AXIS_Y, scene::AXIS_Z].contains(color) =>
                {
                    Some((*from, *to, *color))
                }
                _ => None,
            })
            .collect();
        assert_eq!(axes.len(), 3, "one line per world axis");
        // The default perspective camera stands on the +X, -Y, +Z side, so
        // the interior corner is (0, depth, 0) and the axes point into the
        // room from it.
        let corner = Vec3::new(0.0, 3000.0, 0.0);
        for (from, _, _) in &axes {
            assert_eq!(*from, corner, "the axes start at the visible corner");
        }
        assert_eq!(axes[0].2, scene::AXIS_X);
        assert_eq!(axes[1].2, scene::AXIS_Y);
        assert_eq!(axes[2].2, scene::AXIS_Z);
        assert!(axes[0].1.x > corner.x, "X runs along +X");
        assert!(axes[1].1.y < corner.y, "Y runs along -Y");
        assert!(axes[2].1.z > corner.z, "Z runs along +Z");
    }
}
