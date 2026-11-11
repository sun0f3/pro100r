use crate::geometry::Aabb;

/// The allowed range of a scalar coordinate — the panel's min corner —
/// along one axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovementLimits {
    pub min: f64,
    pub max: f64,
}

/// The range the panel's **min corner** may take along `axis` so that it
/// stays in the room and does not overlap `others`.
///
/// `movement` is the signed desired displacement; the returned range is the
/// *allowed* range (may exclude the desired value). Neighbours only block
/// movement in the direction they stand in: a neighbour to the right caps
/// `max`, one to the left raises `min`.
///
/// `axis` is an index (0=X, 1=Y, 2=Z) so `geometry` stays independent of
/// `document`, which owns the `Axis` enum.
///
/// Touching is allowed: a panel stopped by a neighbour at min corner 1200
/// with a 600 extent ends with its own max corner exactly at 1200.
pub fn limits_for_axis(
    room: &Aabb,
    panel: &Aabb,
    others: &[Aabb],
    axis: usize,
    movement: f64,
) -> MovementLimits {
    let panel_size = panel.size().component(axis);
    let room_min = room.min.component(axis);
    let room_max = room.max.component(axis);
    let mut min = room_min;
    let mut max = room_max - panel_size;

    for other in others {
        // Only neighbours that overlap the panel on the other two axes can
        // block movement along this axis. Strict inequality: boxes that
        // merely touch along one of those axes do not block this axis.
        if !overlaps_on_other_axes(panel, other, axis) {
            continue;
        }
        // A neighbour only blocks movement in the direction it stands in:
        // the first valid boundary along the movement direction. A neighbour
        // behind the panel does not cap a forward move, and one ahead does
        // not cap a backward move.
        if movement >= 0.0 {
            if other.min.component(axis) >= panel.min.component(axis) {
                max = max.min(other.min.component(axis) - panel_size);
            }
        } else if other.max.component(axis) <= panel.max.component(axis) {
            min = min.max(other.max.component(axis));
        }
    }
    MovementLimits { min, max }
}

/// True when the two boxes overlap on both axes other than `axis`.
/// Uses strict inequality, so boxes that merely touch along one of those
/// axes do not block movement along `axis`.
fn overlaps_on_other_axes(panel: &Aabb, other: &Aabb, axis: usize) -> bool {
    for a in 0..3 {
        if a == axis {
            continue;
        }
        let overlaps = panel.min.component(a) < other.max.component(a)
            && other.min.component(a) < panel.max.component(a);
        if !overlaps {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Vec3;

    #[test]
    fn a_panel_may_move_up_to_the_room_wall() {
        let room = Aabb::new(Vec3::ZERO, Vec3::new(1000.0, 1000.0, 1000.0));
        let panel = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
        let limits = limits_for_axis(&room, &panel, &[], 0, 500.0);
        // The panel's min corner may range from 0 to 1000 - 600 = 400.
        assert_eq!(limits.min, 0.0);
        assert_eq!(limits.max, 400.0);
    }

    #[test]
    fn a_panel_may_not_move_past_a_neighbouring_panel() {
        let room = Aabb::new(Vec3::ZERO, Vec3::new(2000.0, 1000.0, 1000.0));
        let panel = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
        let neighbour = Aabb::new(Vec3::new(1200.0, 0.0, 0.0), Vec3::new(1800.0, 400.0, 16.0));
        let limits = limits_for_axis(&room, &panel, &[neighbour], 0, 1000.0);
        // The panel may extend exactly to the neighbour: 1200 - 600 = 600.
        assert_eq!(limits.max, 600.0);
    }

    #[test]
    fn a_panel_may_move_left_up_to_the_neighbour() {
        let room = Aabb::new(Vec3::ZERO, Vec3::new(2000.0, 1000.0, 1000.0));
        let panel = Aabb::new(Vec3::new(1000.0, 0.0, 0.0), Vec3::new(1600.0, 400.0, 16.0));
        let neighbour = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(400.0, 400.0, 16.0));
        let limits = limits_for_axis(&room, &panel, &[neighbour], 0, -1000.0);
        assert_eq!(
            limits.min, 400.0,
            "the panel may touch the neighbour exactly"
        );
    }

    #[test]
    fn limits_on_different_axes_are_independent() {
        let room = Aabb::new(Vec3::ZERO, Vec3::new(2000.0, 1000.0, 1000.0));
        let panel = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
        let neighbour = Aabb::new(Vec3::new(1200.0, 0.0, 0.0), Vec3::new(1800.0, 400.0, 16.0));
        let x = limits_for_axis(&room, &panel, &[neighbour], 0, 1000.0);
        let y = limits_for_axis(&room, &panel, &[neighbour], 1, 1000.0);
        assert_eq!(x.max, 600.0);
        assert_eq!(
            y.max, 600.0,
            "the neighbour does not block movement along Y"
        );
    }

    #[test]
    fn a_neighbour_behind_the_panel_does_not_block_forward_movement() {
        // Review Focus #5: the nearest valid boundary is the first limit hit
        // along the movement direction. A neighbour to the LEFT of the panel
        // is not a boundary ahead of a rightward move.
        let room = Aabb::new(Vec3::ZERO, Vec3::new(2000.0, 1000.0, 1000.0));
        let panel = Aabb::new(Vec3::new(1000.0, 0.0, 0.0), Vec3::new(1600.0, 400.0, 16.0));
        let behind = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(400.0, 400.0, 16.0));
        let limits = limits_for_axis(&room, &panel, &[behind], 0, 10.0);
        assert_eq!(limits.min, 0.0);
        assert_eq!(
            limits.max,
            2000.0 - 600.0,
            "the neighbour behind must not cap the range"
        );
    }
}
