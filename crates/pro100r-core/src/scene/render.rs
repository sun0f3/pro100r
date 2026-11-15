//! The GPU-facing scene: flat arrays of quads, panel instances and lines.
//!
//! It stays headless: no wgpu, no egui, just data that `pro100r-gpu` uploads.
//! Room surfaces, grid and axes are unlit; panels are instances of one cube;
//! edges are screen-space lines.

use crate::collision::EngineConflictReport;
use crate::document::{Panel, Project, View};
use crate::geometry::{Aabb, Vec3};
use crate::scene::camera::Camera;
use crate::scene::contact::contact_patches;
use crate::scene::geometry::{
    axis_triad, conflict_region, shadow_quad, surface_grid, surface_quad, visible_box_edges,
};
use crate::scene::options::SceneOptions;
use crate::scene::pick::{active_surfaces, painted_surfaces};
use crate::theme::Tokens;

/// A coloured quad, wound counter-clockwise seen from its front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub corners: [Vec3; 4],
    pub color: [u8; 4],
}

/// One panel drawn as an instance of the unit cube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelInstance {
    pub center: [f32; 3],
    /// Half extents along the room axes.
    pub half: [f32; 3],
    /// sRGB colour after selection tinting.
    pub color: [u8; 4],
    /// Bit 0: selected.
    pub flags: u32,
    /// Room-axis indices of `length` and `width`, for P4's UVs.
    pub length_axis: u8,
    pub width_axis: u8,
    /// Built-in decor id; `0` is a flat colour (P4).
    pub decor: u8,
}

/// What a line is for; the renderer only needs the colour today, but the
/// hidden-line and highlight passes will read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    Grid,
    Axis,
    Body,
    Selection,
    Hover,
    Conflict,
    /// The bounding box around a selected or hovered group.
    Group,
}

/// One line segment. `width` is in logical pixels; the P1 line pipeline is
/// one pixel wide and ignores it until P2's screen-space quads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeSegment {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub color: [u8; 4],
    pub width: f32,
    pub kind: EdgeKind,
}

/// One contact patch's fill and rim, ready for the always-on-top pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactDraw {
    pub corners: [Vec3; 4],
    pub fill: [u8; 4],
    pub rim: [u8; 4],
    pub rim_width: f32,
}

/// Everything one GPU frame needs.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderScene {
    /// Painted room surfaces (ADR-0002).
    pub room: Vec<Quad>,
    /// Panels as cube instances.
    pub panels: Vec<PanelInstance>,
    /// Grid, axes, panel edges and highlight edges.
    pub lines: Vec<EdgeSegment>,
    /// Translucent quads: the Dev shadow footprint and the conflict volume.
    pub decals: Vec<Quad>,
    /// Contact patches; drawn after the scene with depth `Always`, so a patch
    /// between two panels stays visible through them.
    pub contacts: Vec<ContactDraw>,
    /// The scene's bounds, for the camera's near/far planes.
    pub bounds: Aabb,
    pub camera: Camera,
    /// The viewport's background, as sRGB bytes.
    pub background: [u8; 4],
    /// The selection overlay colour (sRGB); the panel shader mixes it after
    /// lighting, matching the selection fill over the room.
    pub selection: [f32; 4],
}

impl RenderScene {
    /// Builds the GPU scene from the document, camera and options.
    pub fn build(
        project: &Project,
        camera: &Camera,
        conflicts: &EngineConflictReport,
        options: &SceneOptions,
    ) -> RenderScene {
        let room_bounds = project.room.bounds();
        let palette = &options.palette;
        // The working set stays the three far surfaces; the painted set follows
        // the eye: a face is drawn only when we see its inside (ADR-0002).
        let working = active_surfaces(options.view, camera);
        let surfaces = painted_surfaces(options.view, camera, &project.room);

        let mut room = Vec::with_capacity(surfaces.len());
        let mut lines = Vec::new();
        for surface in &surfaces {
            room.push(Quad {
                corners: surface_quad(*surface, &room_bounds),
                color: rgba(palette.room),
            });
            for (from, to) in surface_grid(*surface, &room_bounds) {
                lines.push(line(from, to, palette.grid, 1.0, EdgeKind::Grid));
            }
        }

        for axis in axis_triad(&project.room, &working, palette) {
            lines.push(line(
                axis.from,
                axis.to,
                axis.color,
                axis.width,
                EdgeKind::Axis,
            ));
        }

        let mut panels = Vec::with_capacity(project.panels.len());
        let mut decals = Vec::new();
        let mut bounds = room_bounds;

        for (index, panel) in project.panels.iter().enumerate() {
            // A hidden panel is not part of the viewport at all: no instance,
            // no edges, no conflict volume and no shadow.
            if options.is_hidden(index) {
                continue;
            }
            let aabb = panel.aabb();
            bounds = union(&bounds, &aabb);
            let selected = options.is_selected(index);
            let hovered = options.hover == Some(index);
            let conflicting = conflicts.conflicting.contains(&index);

            panels.push(PanelInstance {
                center: f32_vec(aabb.center()),
                half: f32_vec(aabb.size() * 0.5),
                color: panel_color(panel),
                flags: u32::from(selected),
                length_axis: panel.axis_for_length().index() as u8,
                width_axis: panel.axis_for_width().index() as u8,
                decor: panel.decor,
            });

            let (edge_color, edge_width, edge_kind) = if selected {
                (palette.selection_edge, 3.0, EdgeKind::Selection)
            } else if hovered {
                (palette.hover, 2.0, EdgeKind::Hover)
            } else {
                (palette.edge, 1.0, EdgeKind::Body)
            };
            for (from, to) in visible_box_edges(&aabb, camera, options.xray) {
                lines.push(line(from, to, edge_color, edge_width, edge_kind));
            }
            if conflicting {
                for (from, to) in visible_box_edges(&aabb, camera, options.xray) {
                    lines.push(line(from, to, palette.conflict, 2.0, EdgeKind::Conflict));
                }
                // The selected conflicting panel also shows the translucent
                // red conflict region.
                if selected {
                    if let Some(region) = conflict_region(index, panel, project, conflicts) {
                        for corners in box_face_quads(&region) {
                            decals.push(Quad {
                                corners,
                                color: rgba(palette.conflict_volume),
                            });
                        }
                    }
                }
            }
        }

        // Group boxes: the union of the visible members, drawn when the whole
        // group is selected (strong) or one of its panels is hovered (faint).
        // A group with fewer than two visible members has no meaningful box.
        for group in &project.groups {
            let members: Vec<usize> = project
                .group_members(group.id)
                .into_iter()
                .filter(|index| !options.is_hidden(*index))
                .collect();
            if members.len() < 2 {
                continue;
            }
            let selected = members.iter().all(|index| options.is_selected(*index));
            let hovered = options.hover.is_some_and(|hover| members.contains(&hover));
            if !selected && !hovered {
                continue;
            }
            let mut group_aabb = project.panels[members[0]].aabb();
            for index in &members[1..] {
                group_aabb = union(&group_aabb, &project.panels[*index].aabb());
            }
            let (color, width) = if selected {
                (palette.group_edge, 2.0)
            } else {
                (palette.group_edge_hover, 1.5)
            };
            for (from, to) in visible_box_edges(&group_aabb, camera, options.xray) {
                lines.push(line(from, to, color, width, EdgeKind::Group));
            }
        }

        if options.shadows && options.view == View::Perspective {
            if let Some(index) = options.selection.last() {
                if let Some(panel) = project.panels.get(*index) {
                    for surface in &working {
                        if let Some(corners) = shadow_quad(panel, *surface, &room_bounds) {
                            decals.push(Quad {
                                corners,
                                color: rgba(palette.shadow),
                            });
                        }
                    }
                }
            }
        }

        let contacts = contact_patches(project)
            .into_iter()
            .filter(|patch| {
                !options.is_hidden(patch.panels[0]) && !options.is_hidden(patch.panels[1])
            })
            .filter(|patch| options.contacts.shows(patch, &options.selection))
            .map(|patch| ContactDraw {
                corners: patch.corners(),
                fill: rgba(palette.contact),
                rim: rgba(palette.contact_rim),
                rim_width: 2.0,
            })
            .collect();

        RenderScene {
            room,
            panels,
            lines,
            decals,
            contacts,
            bounds,
            camera: *camera,
            background: space_color(),
            selection: palette.selection,
        }
    }
}

fn space_color() -> [u8; 4] {
    let space = Tokens::get().space;
    [
        ((space >> 16) & 0xff) as u8,
        ((space >> 8) & 0xff) as u8,
        (space & 0xff) as u8,
        255,
    ]
}

fn panel_color(panel: &Panel) -> [u8; 4] {
    [panel.color[0], panel.color[1], panel.color[2], 255]
}

fn line(from: Vec3, to: Vec3, color: [f32; 4], width: f32, kind: EdgeKind) -> EdgeSegment {
    EdgeSegment {
        from: f32_vec(from),
        to: f32_vec(to),
        color: rgba(color),
        width,
        kind,
    }
}

fn f32_vec(value: Vec3) -> [f32; 3] {
    [value.x as f32, value.y as f32, value.z as f32]
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn rgba(color: [f32; 4]) -> [u8; 4] {
    [
        byte(color[0]),
        byte(color[1]),
        byte(color[2]),
        byte(color[3]),
    ]
}

fn box_face_quads(aabb: &Aabb) -> [[Vec3; 4]; 6] {
    let (min, max) = (aabb.min, aabb.max);
    [
        [
            Vec3::new(min.x, min.y, max.z),
            Vec3::new(max.x, min.y, max.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(min.x, max.y, max.z),
        ],
        [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(min.x, max.y, min.z),
        ],
        [
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(max.x, min.y, max.z),
        ],
        [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(min.x, max.y, min.z),
            Vec3::new(min.x, max.y, max.z),
            Vec3::new(min.x, min.y, max.z),
        ],
        [
            Vec3::new(min.x, max.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(min.x, max.y, max.z),
        ],
        [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, min.y, max.z),
            Vec3::new(min.x, min.y, max.z),
        ],
    ]
}

fn union(a: &Aabb, b: &Aabb) -> Aabb {
    Aabb::new(
        Vec3::new(
            a.min.x.min(b.min.x),
            a.min.y.min(b.min.y),
            a.min.z.min(b.min.z),
        ),
        Vec3::new(
            a.max.x.max(b.max.x),
            a.max.y.max(b.max.y),
            a.max.z.max(b.max.z),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Group, GroupId, Orientation, Panel, Room};
    use crate::scene::contact::ContactMode;
    use crate::theme::SceneTokens;

    fn project() -> Project {
        let mut project = Project::new("GPU", Room::new(4000.0, 3000.0, 2500.0).unwrap());
        project.panels.push(Panel::new(
            Vec3::new(2000.0, 1500.0, 800.0),
            Orientation::LengthAlongX,
        ));
        project
    }

    fn camera() -> Camera {
        Camera::for_view(View::Perspective, &project().room, (1000.0, 800.0))
    }

    fn rendered(project: &Project, options: &SceneOptions) -> RenderScene {
        RenderScene::build(
            project,
            &camera(),
            &EngineConflictReport::default(),
            options,
        )
    }

    #[test]
    fn the_scene_has_room_panels_and_edges() {
        let project = project();
        let scene = rendered(&project, &SceneOptions::new(View::Perspective));
        assert_eq!(
            scene.room.len(),
            3,
            "the room paints the three faces it shows from inside"
        );
        assert_eq!(scene.panels.len(), 1);
        assert_eq!(
            scene
                .lines
                .iter()
                .filter(|line| line.kind == EdgeKind::Body)
                .count(),
            9,
            "a perspective view draws the edges of the three visible faces"
        );
        assert_eq!(
            scene
                .lines
                .iter()
                .filter(|line| line.kind == EdgeKind::Axis)
                .count(),
            3
        );
        assert!(scene.decals.is_empty(), "no shadows without the option");
        assert!(scene.contacts.is_empty(), "Selected with no selection");
        assert!(scene.bounds.contains(&project.panels[0].aabb()));
    }

    #[test]
    fn the_perspective_room_hides_the_faces_seen_from_outside() {
        let project = project();
        let scene = rendered(&project, &SceneOptions::new(View::Perspective));
        let (min, max) = (project.room.bounds().min, project.room.bounds().max);
        let has_quad_on = |axis: usize, plane: f64| {
            scene.room.iter().any(|quad| {
                quad.corners
                    .iter()
                    .all(|corner| (corner.component(axis) - plane).abs() < 1e-3)
            })
        };
        assert!(has_quad_on(0, min.x), "the left wall is seen from inside");
        assert!(has_quad_on(1, max.y), "the front wall is seen from inside");
        assert!(has_quad_on(2, min.z), "the floor is seen from inside");
        assert!(
            !has_quad_on(0, max.x),
            "the right wall is seen from outside and must be hidden"
        );
        assert!(
            !has_quad_on(2, max.z),
            "the ceiling is seen from outside and must be hidden"
        );
        assert!(
            !has_quad_on(1, min.y),
            "the back wall is seen from outside and must be hidden"
        );
    }

    #[test]
    fn the_perspective_room_paints_the_right_wall_and_the_ceiling_from_inside() {
        let project = project();
        // An eye inside the room's footprint: between the side walls and below
        // the ceiling. The room's right wall and ceiling then show their insides.
        let mut camera = Camera::for_view(View::Perspective, &project.room, (1000.0, 800.0));
        camera.target = Vec3::new(2000.0, 1500.0, 1200.0);
        camera.distance = 2500.0;
        let scene = RenderScene::build(
            &project,
            &camera,
            &EngineConflictReport::default(),
            &SceneOptions::new(View::Perspective),
        );
        let max = project.room.bounds().max;
        let has_quad_on = |axis: usize, plane: f64| {
            scene.room.iter().any(|quad| {
                quad.corners
                    .iter()
                    .all(|corner| (corner.component(axis) - plane).abs() < 1e-3)
            })
        };
        assert!(
            has_quad_on(0, max.x),
            "the right wall is seen from inside and must be painted"
        );
        assert!(
            has_quad_on(2, max.z),
            "the ceiling is seen from inside and must be painted"
        );
        assert_eq!(scene.room.len(), 5);
    }

    #[test]
    fn a_standard_view_paints_only_its_wall() {
        let project = project();
        let camera = Camera::for_view(View::Front, &project.room, (1000.0, 800.0));
        let scene = RenderScene::build(
            &project,
            &camera,
            &EngineConflictReport::default(),
            &SceneOptions::new(View::Front),
        );
        assert_eq!(scene.room.len(), 1, "a standard view paints one wall");
    }

    #[test]
    fn the_axis_triad_stays_at_the_working_corner() {
        let project = project();
        let scene = rendered(&project, &SceneOptions::new(View::Perspective));
        let starts: Vec<[f32; 3]> = scene
            .lines
            .iter()
            .filter(|line| line.kind == EdgeKind::Axis)
            .map(|line| line.from)
            .collect();
        assert_eq!(starts.len(), 3);
        let corner = [0.0, project.room.depth as f32, 0.0];
        assert!(
            starts.iter().all(|start| *start == corner),
            "the triad belongs to the active far surfaces, not the painted near walls: {starts:?}"
        );
    }

    #[test]
    fn selection_tints_the_panel_and_its_edges() {
        let project = project();
        let mut options = SceneOptions::new(View::Perspective);
        options.selection = vec![0];
        let selected = rendered(&project, &options);
        let plain = rendered(&project, &SceneOptions::new(View::Perspective));
        assert_eq!(selected.panels[0].color, plain.panels[0].color);
        assert_eq!(selected.panels[0].flags & 1, 1);
        assert_eq!(selected.selection, SceneTokens::DARK.selection);
        assert!(selected
            .lines
            .iter()
            .any(|line| line.kind == EdgeKind::Selection));
    }

    #[test]
    fn the_dev_shadow_becomes_a_decal() {
        let project = project();
        let mut options = SceneOptions::new(View::Perspective);
        options.selection = vec![0];
        options.shadows = true;
        assert!(!rendered(&project, &options).decals.is_empty());
    }

    #[test]
    fn the_selected_conflict_shows_a_volume() {
        let mut project = project();
        let mut partner = project.panels[0].clone();
        partner.position.x += 300.0;
        project.panels.push(partner);
        let mut conflicts = EngineConflictReport::default();
        conflicts.conflicting.insert(0);
        conflicts.conflicting.insert(1);
        conflicts.partners.insert(0, vec![1]);
        let mut options = SceneOptions::new(View::Perspective);
        options.selection = vec![0];
        let scene = RenderScene::build(&project, &camera(), &conflicts, &options);
        let volume = scene
            .decals
            .iter()
            .filter(|quad| quad.color == rgba(SceneTokens::DARK.conflict_volume))
            .count();
        assert_eq!(volume, 6, "the conflict region is a translucent box");
    }

    #[test]
    fn hover_draws_thicker_edges() {
        let project = project();
        let mut options = SceneOptions::new(View::Perspective);
        options.hover = Some(0);
        let hovered: Vec<_> = rendered(&project, &options)
            .lines
            .into_iter()
            .filter(|line| line.kind == EdgeKind::Hover)
            .collect();
        assert!(!hovered.is_empty());
        assert!(hovered.iter().all(|line| line.width == 2.0));
    }

    #[test]
    fn hidden_panels_are_left_out_of_the_scene() {
        let mut project = project();
        let mut second = project.panels[0].clone();
        second.position.y += 700.0;
        project.panels.push(second);
        let mut options = SceneOptions::new(View::Perspective);
        options.hidden = vec![0];
        let scene = rendered(&project, &options);
        assert_eq!(scene.panels.len(), 1, "only the visible panel is drawn");
        assert_eq!(
            scene.panels[0].center,
            f32_vec(project.panels[1].aabb().center()),
            "the remaining instance belongs to the visible panel"
        );
        assert!(
            scene
                .lines
                .iter()
                .filter(|line| line.kind == EdgeKind::Body)
                .count()
                < rendered(&project, &SceneOptions::new(View::Perspective))
                    .lines
                    .iter()
                    .filter(|line| line.kind == EdgeKind::Body)
                    .count(),
            "a hidden panel draws no body edges"
        );
    }

    #[test]
    fn hidden_panels_contribute_no_contacts() {
        let mut project = project();
        let mut neighbour = project.panels[0].clone();
        neighbour.position.x += 600.0;
        project.panels.push(neighbour);

        let mut all = SceneOptions::new(View::Perspective);
        all.contacts = ContactMode::All;
        assert_eq!(rendered(&project, &all).contacts.len(), 1);

        all.hidden = vec![1];
        assert!(
            rendered(&project, &all).contacts.is_empty(),
            "a contact touching a hidden panel is not drawn"
        );
    }

    #[test]
    fn contact_modes_filter_patches() {
        let mut project = project();
        let mut neighbour = project.panels[0].clone();
        neighbour.position.x += 600.0;
        project.panels.push(neighbour);

        let mut all = SceneOptions::new(View::Perspective);
        all.contacts = ContactMode::All;
        let scene = rendered(&project, &all);
        assert_eq!(scene.contacts.len(), 1);
        assert_eq!(scene.contacts[0].fill, rgba(SceneTokens::DARK.contact));

        assert!(
            rendered(&project, &SceneOptions::new(View::Perspective))
                .contacts
                .is_empty(),
            "Selected with no selection shows nothing"
        );

        let mut selected = SceneOptions::new(View::Perspective);
        selected.selection = vec![0];
        assert_eq!(rendered(&project, &selected).contacts.len(), 1);

        let mut off = SceneOptions::new(View::Perspective);
        off.contacts = ContactMode::Off;
        assert!(rendered(&project, &off).contacts.is_empty());
    }
    fn grouped_project() -> Project {
        let mut project = project();
        project.panels.push(Panel::new(
            Vec3::new(2500.0, 1500.0, 800.0),
            Orientation::LengthAlongY,
        ));
        let id = GroupId::new(1);
        project.panels[0].group = Some(id);
        project.panels[1].group = Some(id);
        project.groups.push(Group::new(id, "Frame"));
        project
    }

    #[test]
    fn a_selected_group_draws_its_box_edges() {
        let project = grouped_project();
        let mut options = SceneOptions::new(View::Perspective);
        options.selection = vec![0, 1];
        let scene = rendered(&project, &options);
        let box_lines: Vec<_> = scene
            .lines
            .iter()
            .filter(|line| line.kind == EdgeKind::Group)
            .collect();
        assert!(!box_lines.is_empty(), "the group box is drawn");
        assert!(
            box_lines
                .iter()
                .all(|line| line.color == rgba(SceneTokens::DARK.group_edge)),
            "the selected box uses the strong group colour"
        );
    }

    #[test]
    fn an_unselected_group_draws_no_box() {
        let project = grouped_project();
        let scene = rendered(&project, &SceneOptions::new(View::Perspective));
        assert!(
            scene.lines.iter().all(|line| line.kind != EdgeKind::Group),
            "an unselected, unhovered group has no box"
        );
    }

    #[test]
    fn a_hovered_group_draws_a_faint_box() {
        let project = grouped_project();
        let mut options = SceneOptions::new(View::Perspective);
        options.hover = Some(0);
        let scene = rendered(&project, &options);
        let box_lines: Vec<_> = scene
            .lines
            .iter()
            .filter(|line| line.kind == EdgeKind::Group)
            .collect();
        assert!(!box_lines.is_empty());
        assert!(box_lines
            .iter()
            .all(|line| line.color == rgba(SceneTokens::DARK.group_edge_hover)));
    }
}
