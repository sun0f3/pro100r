//! Face-to-face contacts between panels: the "contact patch" the viewport
//! highlights. A patch is the exact rectangle where a face of one panel meets
//! the opposite face of another, within [`CONTACT_TOLERANCE`].
//!
//! Detection is deliberately domain-only: O(n²) over AABBs, no GPU, no UI.
//! Overlapping volumes are conflicts, not contacts, and are skipped; an edge
//! or corner touch has zero area and is skipped too.

use crate::document::{Panel, Project};
use crate::geometry::{Aabb, Vec3};

/// The largest face-to-face gap that still counts as a contact, in mm.
pub const CONTACT_TOLERANCE: f64 = 0.5;

/// Numerical slack for exact touching.
const EPS: f64 = 1e-6;

/// Face index in the `[+Z, -Z, +X, -X, +Y, -Y]` order used by the scene.
const PLUS_FACE: [u8; 3] = [2, 4, 0];
const MINUS_FACE: [u8; 3] = [3, 5, 1];

/// Which contacts the viewport highlights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactMode {
    /// Patches touching the selected panels (default).
    #[default]
    Selected,
    /// Every patch in the project.
    All,
    /// No patches.
    Off,
}

impl ContactMode {
    /// True when this patch is shown for `selection`.
    pub fn shows(self, patch: &ContactPatch, selection: &[usize]) -> bool {
        match self {
            ContactMode::Off => false,
            ContactMode::All => true,
            ContactMode::Selected => patch.panels.iter().any(|index| selection.contains(index)),
        }
    }
}

/// One face-to-face contact rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactPatch {
    /// The two panels, in project order.
    pub panels: [usize; 2],
    /// The touching faces, in [`ContactPatch::panels`] order.
    pub faces: [u8; 2],
    /// The patch centre in room millimetres.
    pub center: Vec3,
    /// In-plane axes (world units) and half extents.
    pub u: Vec3,
    pub v: Vec3,
    pub half_u: f64,
    pub half_v: f64,
    /// Unit normal from the first panel toward the second.
    pub normal: Vec3,
    /// The face gap, clamped to zero; at most [`CONTACT_TOLERANCE`].
    pub gap: f64,
}

impl ContactPatch {
    /// The four corners, counter-clockwise around the patch.
    pub fn corners(&self) -> [Vec3; 4] {
        let du = self.u * self.half_u;
        let dv = self.v * self.half_v;
        [
            self.center - du - dv,
            self.center + du - dv,
            self.center + du + dv,
            self.center - du + dv,
        ]
    }

    pub fn area(&self) -> f64 {
        4.0 * self.half_u * self.half_v
    }
}

/// Every face-to-face contact in the project.
pub fn contact_patches(project: &Project) -> Vec<ContactPatch> {
    let boxes: Vec<Aabb> = project.panels.iter().map(Panel::aabb).collect();
    let mut patches = Vec::new();
    for first in 0..boxes.len() {
        for second in first + 1..boxes.len() {
            if let Some(patch) = between(first, boxes[first], second, boxes[second]) {
                patches.push(patch);
            }
        }
    }
    patches
}

fn between(first: usize, a: Aabb, second: usize, b: Aabb) -> Option<ContactPatch> {
    for axis in 0..3 {
        let (u, v) = tangent_axes(axis);
        let overlap_u = overlap(a, b, u);
        let overlap_v = overlap(a, b, v);
        if overlap_u <= EPS || overlap_v <= EPS {
            continue;
        }

        let gap_ab = b.min.component(axis) - a.max.component(axis);
        let gap_ba = a.min.component(axis) - b.max.component(axis);
        let (gap, faces, sign, plane) = if (-EPS..=CONTACT_TOLERANCE).contains(&gap_ab) {
            (
                gap_ab.max(0.0),
                [PLUS_FACE[axis], MINUS_FACE[axis]],
                1.0,
                (a.max.component(axis) + b.min.component(axis)) * 0.5,
            )
        } else if (-EPS..=CONTACT_TOLERANCE).contains(&gap_ba) {
            (
                gap_ba.max(0.0),
                [MINUS_FACE[axis], PLUS_FACE[axis]],
                -1.0,
                (a.min.component(axis) + b.max.component(axis)) * 0.5,
            )
        } else {
            continue;
        };

        // The AABBs may touch on two axes at an edge or corner; only a real
        // face rectangle (positive overlap on both tangents) counts.
        let u_center = overlap_center(a, b, u);
        let v_center = overlap_center(a, b, v);
        let normal = axis_unit(axis) * sign;
        let center = axis_unit(axis) * plane + axis_unit(u) * u_center + axis_unit(v) * v_center;

        return Some(ContactPatch {
            panels: [first, second],
            faces,
            center,
            u: axis_unit(u),
            v: axis_unit(v),
            half_u: overlap_u * 0.5,
            half_v: overlap_v * 0.5,
            normal,
            gap,
        });
    }
    None
}

fn tangent_axes(axis: usize) -> (usize, usize) {
    match axis {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

fn axis_unit(axis: usize) -> Vec3 {
    match axis {
        0 => Vec3::new(1.0, 0.0, 0.0),
        1 => Vec3::new(0.0, 1.0, 0.0),
        _ => Vec3::new(0.0, 0.0, 1.0),
    }
}

fn overlap(a: Aabb, b: Aabb, axis: usize) -> f64 {
    a.max.component(axis).min(b.max.component(axis))
        - a.min.component(axis).max(b.min.component(axis))
}

fn overlap_center(a: Aabb, b: Aabb, axis: usize) -> f64 {
    let lo = a.min.component(axis).max(b.min.component(axis));
    let hi = a.max.component(axis).min(b.max.component(axis));
    (lo + hi) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Orientation, Room};

    fn project() -> Project {
        Project::new("Contacts", Room::new(4000.0, 3000.0, 2500.0).unwrap())
    }

    fn panel(x: f64) -> Panel {
        let mut panel = Panel::new(Vec3::new(x, 0.0, 8.0), Orientation::LengthAlongX);
        panel.length = 600.0;
        panel.width = 400.0;
        panel.thickness = 16.0;
        panel
    }

    fn face_to_face(gap: f64) -> Project {
        let mut project = project();
        project.panels.push(panel(0.0));
        project.panels.push(panel(600.0 + gap));
        project
    }

    #[test]
    fn two_panels_face_to_face_have_one_patch() {
        let patches = contact_patches(&face_to_face(0.0));
        assert_eq!(patches.len(), 1);
        let patch = patches[0];
        assert_eq!(patch.panels, [0, 1]);
        assert_eq!(
            patch.faces,
            [2, 3],
            "+X of the first meets -X of the second"
        );
        assert_eq!(patch.center, Vec3::new(300.0, 0.0, 8.0));
        assert_eq!(patch.normal, Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(patch.half_u, 200.0);
        assert_eq!(patch.half_v, 8.0);
        assert_eq!(patch.area(), 6400.0);
        assert_eq!(patch.gap, 0.0);
    }

    #[test]
    fn a_small_gap_is_a_contact() {
        let patches = contact_patches(&face_to_face(0.4));
        assert_eq!(patches.len(), 1);
        assert!((patches[0].gap - 0.4).abs() < 1e-9);
    }

    #[test]
    fn a_gap_larger_than_tolerance_is_not() {
        assert!(contact_patches(&face_to_face(CONTACT_TOLERANCE + 0.1)).is_empty());
    }

    #[test]
    fn overlapping_volumes_are_conflicts_not_contacts() {
        // The second panel starts 10 mm inside the first.
        assert!(contact_patches(&face_to_face(-10.0)).is_empty());
    }

    #[test]
    fn adjacent_but_not_overlapping_tangents_is_not_a_contact() {
        let mut project = project();
        project.panels.push(panel(0.0));
        let mut shifted = panel(600.0);
        shifted.position.y = 500.0;
        project.panels.push(shifted);
        assert!(contact_patches(&project).is_empty());
    }

    #[test]
    fn an_edge_touch_has_no_area() {
        let mut project = project();
        project.panels.push(panel(0.0));
        let mut shifted = panel(600.0);
        shifted.position.y = 400.0; // only the width edge touches
        project.panels.push(shifted);
        assert!(contact_patches(&project).is_empty());
    }
}
