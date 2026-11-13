use crate::collision::EngineConflictReport;
use crate::document::{Panel, Project, Room, View};
use crate::geometry::{Aabb, Vec3};
use crate::scene::camera::Camera;
use crate::scene::contact::ContactMode;
use crate::scene::pick::{active_surfaces, ActiveSurface};
use crate::theme::scene;

/// One drawable primitive. Quads are filled faces; lines are silhouette
/// edges. Colors are RGBA in 0..1; the alpha is honoured by the front end.
/// `width` is in logical pixels.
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
        width: f32,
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

/// What the scene should show beyond the document itself. Rendering options
/// are presentation state: they never enter the document or the undo history.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneOptions {
    /// Which standard view is active. Decides the room surfaces on screen.
    pub view: View,
    /// Every selected panel. The last entry is the primary selection, which
    /// owns the resize handles.
    pub selection: Vec<usize>,
    /// The panel under the pointer.
    pub hover: Option<usize>,
    /// Draw the selected panel's footprint on the visible room surfaces.
    /// Only effective in Perspective.
    pub shadows: bool,
    /// The future X-ray mode: show hidden faces and edges too. Off by default.
    pub xray: bool,
    /// Which contact patches to highlight. Selected by default.
    pub contacts: ContactMode,
}

impl SceneOptions {
    /// Options for a view with nothing selected and every presentation
    /// feature off.
    pub fn new(view: View) -> Self {
        Self {
            view,
            selection: Vec::new(),
            hover: None,
            shadows: false,
            xray: false,
            contacts: ContactMode::Selected,
        }
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selection.contains(&index)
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
    /// Describes the scene: the room's visible surfaces with a grid, the
    /// world axes at the visible interior corner, then every panel in paint
    /// order with lit faces and silhouette edges, selection highlighting, and
    /// conflict markers.
    ///
    /// `options.view` decides which room surfaces exist on screen:
    /// Perspective shows the three far surfaces, a standard view exactly one.
    /// The near walls are never painted, so the user can never see five
    /// interior planes at once.
    pub fn build(
        project: &Project,
        camera: &Camera,
        conflicts: &EngineConflictReport,
        options: &SceneOptions,
    ) -> SceneDescription {
        let room = &project.room;
        let bounds = room.bounds();
        let mut primitives = Vec::new();
        let surfaces = active_surfaces(options.view, camera);

        // The room's visible surfaces and a grid on them. The near walls are
        // left out: the camera stands outside the room and looks in.
        for surface in &surfaces {
            let quad = surface_quad(*surface, &bounds);
            primitives.push(ScenePrimitive::Quad {
                corners: quad,
                color: scene::ROOM,
            });
            for line in surface_grid(*surface, &bounds) {
                primitives.push(ScenePrimitive::Line {
                    from: line.0,
                    to: line.1,
                    color: scene::GRID,
                    width: 1.0,
                });
            }
        }

        // The world axes at the visible interior corner, over the room and
        // under the panels.
        primitives.extend(axis_triad(room, &surfaces));

        // The Dev tab's shadow setting: project the selected panel onto every
        // visible room surface. Perspective only, and only with a selection.
        if options.shadows && options.view == View::Perspective {
            if let Some(index) = options.selection.last() {
                if let Some(panel) = project.panels.get(*index) {
                    for surface in &surfaces {
                        if let Some(quad) = shadow_quad(panel, *surface, &bounds) {
                            primitives.push(ScenePrimitive::Quad {
                                corners: quad,
                                color: scene::SHADOW,
                            });
                        }
                    }
                }
            }
        }

        // Panels paint back to front, not in document order: with no depth
        // buffer the last group painted is the one on top. Faces, edges,
        // selection and conflict markers stay one contiguous group per panel.
        let boxes: Vec<Aabb> = project.panels.iter().map(Panel::aabb).collect();
        let order = crate::scene::order::paint_order(&boxes, camera);
        for index in order {
            let panel = &project.panels[index];
            let selected = options.is_selected(index);
            let hovered = options.hover == Some(index);
            let conflicting = conflicts.conflicting.contains(&index);
            let aabb = panel.aabb();
            let faces = box_faces(&aabb);
            // A face is visible when its outward normal points toward the
            // camera. The hidden faces are not painted unless the X-ray
            // option asks for them, so the panel reads as a solid.
            let face_visible: Vec<bool> = faces
                .iter()
                .map(|face| face_toward_camera(face, camera))
                .collect();
            for (face, visible) in faces.iter().zip(&face_visible) {
                if !*visible && !options.xray {
                    continue;
                }
                let color = if *visible {
                    lit_color(panel, face.normal, selected)
                } else {
                    with_alpha(lit_color(panel, face.normal, selected), 0.25)
                };
                primitives.push(ScenePrimitive::Quad {
                    corners: face.corners,
                    color,
                });
            }
            // Only edges touching a visible face are drawn. An edge with two
            // hidden faces lies behind the solid and stays invisible by
            // default; the X-ray option brings it back.
            for edge in box_edges(&aabb) {
                if !options.xray && !edge.faces.iter().any(|face| face_visible[*face]) {
                    continue;
                }
                let (color, width) = if selected {
                    (scene::SELECTION_EDGE, 3.0)
                } else if hovered {
                    (scene::HOVER, 2.0)
                } else {
                    (scene::EDGE, 1.0)
                };
                primitives.push(ScenePrimitive::Line {
                    from: edge.from,
                    to: edge.to,
                    color,
                    width,
                });
            }
            // Conflict markers: red edges for every conflicting panel.
            if conflicting {
                for edge in box_edges(&aabb) {
                    if !options.xray && !edge.faces.iter().any(|face| face_visible[*face]) {
                        continue;
                    }
                    primitives.push(ScenePrimitive::Line {
                        from: edge.from,
                        to: edge.to,
                        color: scene::CONFLICT,
                        width: 2.0,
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

/// The colour with a replaced alpha.
fn with_alpha(mut color: [f32; 4], alpha: f32) -> [f32; 4] {
    color[3] = alpha;
    color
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
    // A non-empty intersection only.
    if min.x < max.x && min.y < max.y && min.z < max.z {
        Some(Aabb::new(min, max))
    } else {
        None
    }
}

/// The world axes as three coloured lines from the visible interior corner
/// of the room: X red, Y green, Z blue. The corner is the common corner of
/// the visible surfaces, and each axis runs from it along that surface's
/// inward normal — so the triad lies exactly on the room edges that meet in
/// the corner. Surfaces that are not painted in the current view leave their
/// axis pointing into the room from the origin corner, so the triad stays
/// three-dimensional in the standard views. Its length scales with the
/// smallest room dimension so the triad reads at any room size.
pub(crate) fn axis_triad(room: &Room, surfaces: &[ActiveSurface]) -> [ScenePrimitive; 3] {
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
    let line = |direction: Vec3, color: [f32; 4]| ScenePrimitive::Line {
        from: corner,
        to: corner + direction * length,
        color,
        width: 1.0,
    };
    [
        line(directions[0], scene::AXIS_X),
        line(directions[1], scene::AXIS_Y),
        line(directions[2], scene::AXIS_Z),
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

/// One edge of a box and the indices of its two adjacent faces in
/// [`box_faces`] order.
struct Edge {
    from: Vec3,
    to: Vec3,
    faces: [usize; 2],
}

/// The 12 edges of an axis-aligned box with their adjacent faces. Face order
/// is `[+Z, -Z, +X, -X, +Y, -Y]`.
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
    use crate::collision::EngineConflictReport;
    use crate::document::{Orientation, Panel, View};
    use crate::scene::camera::{Camera, VIEWPORT};

    fn project() -> Project {
        Project::new("Test", Room::new(4000.0, 3000.0, 2500.0).unwrap())
    }

    fn scene(camera: &Camera) -> SceneDescription {
        scene_for(View::Perspective, camera)
    }

    /// A project with one shelf panel in the middle of the room.
    fn project_with_panel() -> Project {
        let mut project = project();
        project.panels.push(Panel::new(
            Vec3::new(2000.0, 1500.0, 1000.0),
            Orientation::LengthAlongX,
        ));
        project
    }

    /// Builds the scene for `project` with explicit options.
    fn scene_of(project: &Project, camera: &Camera, options: SceneOptions) -> SceneDescription {
        SceneDescription::build(project, camera, &EngineConflictReport::default(), &options)
    }

    /// The panel's face quads: everything that is not the room fill.
    fn panel_quads(scene: &SceneDescription) -> Vec<[Vec3; 4]> {
        scene
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                ScenePrimitive::Quad { corners, color } if *color != scene::ROOM => Some(*corners),
                _ => None,
            })
            .collect()
    }

    /// The ordinary panel edge lines (not axes, grid, or conflict markers).
    fn panel_edges(scene: &SceneDescription) -> Vec<(Vec3, Vec3, f32)> {
        scene
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                ScenePrimitive::Line {
                    from,
                    to,
                    color,
                    width,
                } if *color == scene::EDGE => Some((*from, *to, *width)),
                _ => None,
            })
            .collect()
    }

    fn scene_for(view: View, camera: &Camera) -> SceneDescription {
        SceneDescription::build(
            &project(),
            camera,
            &EngineConflictReport::default(),
            &SceneOptions::new(view),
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

    /// Every `scene::ROOM` quad in the description.
    fn room_quads(scene: &SceneDescription) -> Vec<[Vec3; 4]> {
        scene
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                ScenePrimitive::Quad { corners, color } if *color == scene::ROOM => Some(*corners),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_standard_view_paints_exactly_one_room_surface() {
        let room = project().room;
        let cases = [
            (View::Front, 1, 3000.0),
            (View::Rear, 1, 0.0),
            (View::Top, 2, 0.0),
            (View::Bottom, 2, 2500.0),
        ];
        for (view, axis, plane) in cases {
            let camera = Camera::for_view(view, &room, VIEWPORT);
            let quads = room_quads(&scene_for(view, &camera));
            assert_eq!(
                quads.len(),
                1,
                "{view:?} must paint exactly one room surface"
            );
            for corner in &quads[0] {
                assert_eq!(
                    corner.component(axis),
                    plane,
                    "{view:?} must paint the surface with {} = {plane}",
                    ["X", "Y", "Z"][axis]
                );
            }
        }
    }

    #[test]
    fn perspective_never_paints_more_than_three_room_surfaces() {
        let room = project().room;
        let mut camera = Camera::for_view(View::Perspective, &room, VIEWPORT);
        // A full orbit, including the angles that would expose the interior
        // planes if the near walls were painted.
        for _ in 0..24 {
            let quads = room_quads(&scene(&camera));
            assert_eq!(quads.len(), 3, "Perspective paints the three far surfaces");
            camera.orbit(std::f64::consts::TAU / 24.0, 0.1);
        }
    }

    #[test]
    fn a_panel_paints_only_the_faces_toward_the_camera() {
        let project = project_with_panel();
        let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
        let scene = scene_of(&project, &camera, SceneOptions::new(View::Perspective));
        let quads = panel_quads(&scene);
        assert_eq!(quads.len(), 3, "a solid panel shows three visible faces");
        // The default perspective camera stands on +X, -Y, +Z, so the visible
        // faces are x = max, y = min, z = max.
        for corners in &quads {
            let on_visible_plane = corners.iter().all(|c| c.x == 2300.0)
                || corners.iter().all(|c| c.y == 1300.0)
                || corners.iter().all(|c| c.z == 1008.0);
            assert!(on_visible_plane, "a hidden face was painted: {corners:?}");
        }
    }

    #[test]
    fn only_edges_belonging_to_a_visible_face_are_painted() {
        let project = project_with_panel();
        let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
        let scene = scene_of(&project, &camera, SceneOptions::new(View::Perspective));
        // Three visible faces of a box contribute nine distinct edges; the
        // three edges hidden behind the solid are omitted.
        assert_eq!(panel_edges(&scene).len(), 9);
    }

    #[test]
    fn the_visible_face_set_follows_the_camera() {
        let project = project_with_panel();
        let mut camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
        camera.orbit(std::f64::consts::PI, 0.0);
        let scene = scene_of(&project, &camera, SceneOptions::new(View::Perspective));
        let quads = panel_quads(&scene);
        assert_eq!(quads.len(), 3);
        for corners in &quads {
            // Orbiting by π puts the camera on -X, +Y, +Z: the visible
            // faces are x = min, y = max, z = max.
            let on_visible_plane = corners.iter().all(|c| c.x == 1700.0)
                || corners.iter().all(|c| c.y == 1700.0)
                || corners.iter().all(|c| c.z == 1008.0);
            assert!(
                on_visible_plane,
                "the face set must flip with the camera: {corners:?}"
            );
        }
    }

    #[test]
    fn xray_shows_every_face_and_edge() {
        let project = project_with_panel();
        let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
        let mut options = SceneOptions::new(View::Perspective);
        options.xray = true;
        let scene = scene_of(&project, &camera, options);
        assert_eq!(panel_quads(&scene).len(), 6, "X-ray shows all six faces");
        assert_eq!(
            panel_edges(&scene).len(),
            12,
            "X-ray shows all twelve edges"
        );
        // Hidden faces are translucent, the visible ones stay opaque.
        let mut hidden = 0;
        for primitive in &scene.primitives {
            let ScenePrimitive::Quad { corners, color } = primitive else {
                continue;
            };
            if *color == scene::ROOM {
                continue;
            }
            let fully_on_visible_plane = corners.iter().all(|c| c.x == 2300.0)
                || corners.iter().all(|c| c.y == 1300.0)
                || corners.iter().all(|c| c.z == 1008.0);
            if fully_on_visible_plane {
                assert_eq!(color[3], 1.0, "a visible face stays opaque");
            } else {
                hidden += 1;
                assert_eq!(color[3], 0.25, "a hidden face is translucent in X-ray");
            }
        }
        assert_eq!(hidden, 3, "three faces are hidden from the camera");
    }

    #[test]
    fn a_selected_panel_is_blue_and_thirty_percent_translucent() {
        let project = project_with_panel();
        let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
        let mut options = SceneOptions::new(View::Perspective);
        options.selection.push(0);
        let scene = scene_of(&project, &camera, options);
        let mut selected_faces = 0;
        for primitive in &scene.primitives {
            let ScenePrimitive::Quad { color, .. } = primitive else {
                continue;
            };
            if *color == scene::ROOM {
                continue;
            }
            selected_faces += 1;
            assert_eq!(color[3], 0.30, "selection fill is 30 % opaque");
            assert!(
                color[2] > color[0],
                "the selection fill must be blue, got {color:?}"
            );
        }
        assert_eq!(selected_faces, 3, "all visible faces are highlighted");
        let bold_black: Vec<&ScenePrimitive> = scene
            .primitives
            .iter()
            .filter(|primitive| {
                matches!(
                    primitive,
                    ScenePrimitive::Line {
                        color,
                        width,
                        ..
                    } if *color == scene::SELECTION_EDGE && *width >= 3.0
                )
            })
            .collect();
        assert_eq!(bold_black.len(), 9, "the visible edges are bold black");
    }

    #[test]
    fn an_unselected_panel_keeps_its_material_color() {
        let project = project_with_panel();
        let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
        let scene = scene_of(&project, &camera, SceneOptions::new(View::Perspective));
        for primitive in &scene.primitives {
            let ScenePrimitive::Quad { color, .. } = primitive else {
                continue;
            };
            if *color == scene::ROOM {
                continue;
            }
            assert_eq!(color[3], 1.0, "an unselected face is opaque");
            assert_ne!(*color, scene::SELECTION, "no selection highlight");
        }
    }

    fn shadow_quads(scene: &SceneDescription) -> Vec<[Vec3; 4]> {
        scene
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                ScenePrimitive::Quad { corners, color } if *color == scene::SHADOW => {
                    Some(*corners)
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn shadows_project_the_selected_panel_onto_the_visible_surfaces() {
        let project = project_with_panel();
        let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
        let mut options = SceneOptions::new(View::Perspective);
        options.selection.push(0);
        options.shadows = true;
        let scene = scene_of(&project, &camera, options);
        let shadows = shadow_quads(&scene);
        assert_eq!(shadows.len(), 3, "one shadow per visible surface");
        for corners in &shadows {
            let on_left = corners.iter().all(|c| c.x == 0.5);
            let on_front = corners.iter().all(|c| c.y == 2999.5);
            let on_floor = corners.iter().all(|c| c.z == 0.5);
            assert!(
                on_left || on_front || on_floor,
                "the shadow must lie on a visible surface: {corners:?}"
            );
        }
    }

    #[test]
    fn shadows_render_only_in_perspective() {
        let project = project_with_panel();
        let camera = Camera::for_view(View::Front, &project.room, VIEWPORT);
        let mut options = SceneOptions::new(View::Front);
        options.selection.push(0);
        options.shadows = true;
        let scene = scene_of(&project, &camera, options);
        assert!(shadow_quads(&scene).is_empty());
    }

    #[test]
    fn shadows_need_a_selected_panel() {
        let project = project_with_panel();
        let camera = Camera::for_view(View::Perspective, &project.room, VIEWPORT);
        let mut options = SceneOptions::new(View::Perspective);
        options.shadows = true;
        let scene = scene_of(&project, &camera, options);
        assert!(shadow_quads(&scene).is_empty());
    }

    #[test]
    fn the_scene_draws_the_three_world_axes_at_the_visible_corner() {
        let camera = Camera::for_view(View::Perspective, &project().room, VIEWPORT);
        let scene = scene(&camera);
        let axes: Vec<(Vec3, Vec3, [f32; 4])> = scene
            .primitives
            .iter()
            .filter_map(|primitive| match primitive {
                ScenePrimitive::Line {
                    from, to, color, ..
                } if [scene::AXIS_X, scene::AXIS_Y, scene::AXIS_Z].contains(color) => {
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
