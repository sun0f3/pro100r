use std::collections::{BTreeMap, BTreeSet};

pub use crate::document::CollisionMode;
use crate::document::{Panel, Room};
use crate::geometry::bounds::limits_for_axis;
use crate::geometry::{Aabb, Vec3};

/// What kind of conflict a panel is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictKind {
    /// The panel's box shares interior volume with another panel's box.
    OverlapsPanel,
    /// Part of the panel lies outside the room.
    OutsideRoom,
}

/// One conflict of a panel. `with` names the other panel for
/// `OverlapsPanel` conflicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub kind: ConflictKind,
    pub with: Option<usize>,
}

/// The conflicts of every panel, as the engine computes them. The app layer
/// keeps a copy for rendering; the computation and its tests live here.
#[derive(Default)]
pub struct EngineConflictReport {
    /// Indices of panels that are in conflict.
    pub conflicting: BTreeSet<usize>,
    /// For each conflicting panel, the panels it conflicts with.
    pub partners: BTreeMap<usize, Vec<usize>>,
    /// For each conflicting panel, the part of it that lies outside the room.
    pub outside_room: BTreeMap<usize, Aabb>,
}

/// An overlap with another panel is always a conflict, in both modes.
/// An extent outside the room is a conflict in Advanced mode, where the
/// spec permits it to persist; in Basic mode the move/resize clamp prevents
/// it from arising, so it is not reported.
pub fn conflicts_for(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    mode: CollisionMode,
) -> Vec<Conflict> {
    let mut conflicts = Vec::new();
    let aabb = panel.aabb();
    for (i, other) in panels.iter().enumerate() {
        if i == index {
            continue;
        }
        if aabb.overlaps(&other.aabb()) {
            conflicts.push(Conflict {
                kind: ConflictKind::OverlapsPanel,
                with: Some(i),
            });
        }
    }
    if mode == CollisionMode::Advanced && !room.bounds().contains(&aabb) {
        conflicts.push(Conflict {
            kind: ConflictKind::OutsideRoom,
            with: None,
        });
    }
    conflicts
}

impl EngineConflictReport {
    /// Computes the conflicts of every panel in the project.
    pub fn build(panels: &[Panel], room: &Room, mode: CollisionMode) -> Self {
        let mut report = Self::default();
        for (i, panel) in panels.iter().enumerate() {
            for conflict in conflicts_for(panel, i, panels, room, mode) {
                match conflict.kind {
                    ConflictKind::OverlapsPanel => {
                        let j = conflict
                            .with
                            .expect("an overlap conflict names its partner");
                        // Each overlapping pair is seen twice — once from
                        // each panel's own conflict list. Record it once,
                        // from the smaller index, so partner lists stay clean.
                        if j <= i {
                            continue;
                        }
                        report.conflicting.insert(i);
                        report.conflicting.insert(j);
                        report.partners.entry(i).or_default().push(j);
                        report.partners.entry(j).or_default().push(i);
                    }
                    ConflictKind::OutsideRoom => {
                        report.conflicting.insert(i);
                        let region = outside_region(&panel.aabb(), &room.bounds());
                        report.outside_room.insert(i, region);
                    }
                }
            }
        }
        report
    }
}

/// The part of `panel` that lies beyond `room`: the out-of-room region, not
/// the whole box. On each axis where the panel pokes past a wall the region
/// spans the poking slab; on the other axes it keeps the panel's footprint,
/// so the result can be drawn as one translucent volume.
fn outside_region(panel: &Aabb, room: &Aabb) -> Aabb {
    let mut min = panel.min;
    let mut max = panel.max;
    for axis in 0..3 {
        let p_min = panel.min.component(axis);
        let p_max = panel.max.component(axis);
        let r_min = room.min.component(axis);
        let r_max = room.max.component(axis);
        if p_min < r_min {
            // Pokes past the low wall: the outside slab is below the wall.
            min = min.with_component(axis, p_min);
            max = max.with_component(axis, p_max.min(r_min));
        } else if p_max > r_max {
            // Pokes past the high wall.
            min = min.with_component(axis, p_min.max(r_max));
            max = max.with_component(axis, p_max);
        }
        // Fully inside on this axis: keep the panel's footprint.
    }
    Aabb::new(min, max)
}

/// The signed displacement of `desired` relative to the panel's current
/// centre, along `axis`. Positive means "moving toward +axis".
fn direction_of(desired: Vec3, current_center: Vec3, axis: usize) -> f64 {
    desired.component(axis) - current_center.component(axis)
}

/// The allowed center position for the panel in the current collision mode.
/// `desired` is a center; the returned position is also a center.
///
/// In Basic mode the center is clamped so the panel stays in the room and
/// does not overlap any other panel; each axis is clamped against its own
/// limit set, so a diagonal move stops at whichever limit is hit first along
/// each axis independently. In Advanced mode `desired` is returned unchanged.
pub fn allowed_position(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    mode: CollisionMode,
    desired: Vec3,
) -> Vec3 {
    if mode == CollisionMode::Advanced {
        return desired;
    }
    let aabb = panel.aabb();
    let others: Vec<Aabb> = panels
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, p)| p.aabb())
        .collect();
    let center = aabb.center();
    let mut result = desired;
    for axis in [0usize, 1, 2] {
        let direction = direction_of(desired, center, axis);
        let limits = limits_for_axis(&room.bounds(), &aabb, &others, axis, direction);
        // Convert the desired centre to the desired min corner.
        let desired_corner = aabb.min.component(axis) + direction;
        // A panel larger than the room yields an inverted range; clamp into
        // the ordered range so the movement still lands at a wall instead of
        // panicking.
        let clamped = desired_corner.clamp(limits.min.min(limits.max), limits.min.max(limits.max));
        // Convert the clamped min corner back to a centre.
        let new_center = center.component(axis) + (clamped - aabb.min.component(axis));
        result = result.with_component(axis, new_center);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Orientation;
    use crate::geometry::Vec3;
    use std::collections::BTreeSet;

    #[test]
    fn overlapping_panels_are_in_conflict() {
        let a = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongX);
        let mut b = Panel::new(Vec3::new(300.0, 0.0, 0.0), Orientation::LengthAlongX);
        b.length = 600.0;
        let panels = vec![a, b];
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let conflicts = conflicts_for(&panels[1], 1, &panels, &room, CollisionMode::Advanced);
        assert!(conflicts
            .iter()
            .any(|c| matches!(c.kind, ConflictKind::OverlapsPanel)));
    }

    #[test]
    fn touching_panels_are_not_in_conflict() {
        let a = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongX);
        let b = Panel::new(Vec3::new(600.0, 0.0, 0.0), Orientation::LengthAlongX);
        let panels = vec![a, b];
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let conflicts = conflicts_for(&panels[1], 1, &panels, &room, CollisionMode::Advanced);
        assert!(
            !conflicts
                .iter()
                .any(|c| matches!(c.kind, ConflictKind::OverlapsPanel)),
            "panels that meet at an edge are not in conflict"
        );
    }

    #[test]
    fn a_panel_outside_the_room_is_in_conflict_in_advanced_mode() {
        let mut p = Panel::new(Vec3::new(-100.0, 0.0, 0.0), Orientation::LengthAlongX);
        p.length = 600.0;
        let panels = vec![p];
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let conflicts = conflicts_for(&panels[0], 0, &panels, &room, CollisionMode::Advanced);
        assert!(conflicts
            .iter()
            .any(|c| matches!(c.kind, ConflictKind::OutsideRoom)));
    }

    #[test]
    fn a_panel_flush_with_the_wall_is_not_outside_the_room() {
        // The panel's centre is at x=3700, so its max corner is exactly at the
        // room's x=4000 wall — flush, and therefore inside the room.
        let p = Panel::new(Vec3::new(3700.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        assert_eq!(
            p.aabb().max.x,
            4000.0,
            "the fixture must be flush with the wall"
        );
        let panels = vec![p];
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let conflicts = conflicts_for(&panels[0], 0, &panels, &room, CollisionMode::Advanced);
        assert!(
            !conflicts
                .iter()
                .any(|c| matches!(c.kind, ConflictKind::OutsideRoom)),
            "a panel flush with the wall is inside the room"
        );
    }

    #[test]
    fn both_overlapping_panels_are_marked() {
        let a = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
        let b = Panel::new(Vec3::new(600.0, 100.0, 100.0), Orientation::LengthAlongX);
        let panels = vec![a, b];
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let report = EngineConflictReport::build(&panels, &room, CollisionMode::Advanced);
        assert!(report.conflicting.contains(&0));
        assert!(report.conflicting.contains(&1));
    }

    #[test]
    fn the_conflict_report_names_the_partners_of_each_panel() {
        let a = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
        let b = Panel::new(Vec3::new(600.0, 100.0, 100.0), Orientation::LengthAlongX);
        let panels = vec![a, b];
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let report = EngineConflictReport::build(&panels, &room, CollisionMode::Advanced);
        assert_eq!(report.conflicting, BTreeSet::from([0, 1]));
        assert_eq!(report.partners.get(&0), Some(&vec![1]));
        assert_eq!(report.partners.get(&1), Some(&vec![0]));
    }

    #[test]
    fn the_conflict_report_records_the_part_outside_the_room() {
        let mut p = Panel::new(Vec3::new(-100.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        p.length = 600.0;
        let panels = vec![p];
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let report = EngineConflictReport::build(&panels, &room, CollisionMode::Advanced);
        let outside = report
            .outside_room
            .get(&0)
            .expect("the panel is outside the room");
        // The panel's centre is at x=-100 and it is 600 wide, so its box spans
        // x from -400 to 200. The part outside the room is x from -400 to 0.
        assert_eq!(outside.min.x, -400.0);
        assert_eq!(outside.max.x, 0.0);
    }

    #[test]
    fn in_basic_mode_a_panel_outside_the_room_is_not_permitted() {
        let mut p = Panel::new(Vec3::new(-100.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        p.length = 600.0;
        let panels = vec![p];
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        // In Basic mode the panel cannot legally be outside; the allowed centre
        // is clamped back so the panel's min corner sits on the room's wall.
        let allowed = allowed_position(
            &panels[0],
            0,
            &panels,
            &room,
            CollisionMode::Basic,
            Vec3::new(-100.0, 1000.0, 1000.0),
        );
        assert_eq!(allowed.x, 300.0, "the panel is moved back inside the room");
        assert_eq!(
            allowed.x - 300.0,
            0.0,
            "the panel's min corner sits on the wall"
        );
    }
}
