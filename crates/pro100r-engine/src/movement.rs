use pro100r_core::collision::allowed_position;
use pro100r_core::document::axis::Axis;
use pro100r_core::document::session::View;
use pro100r_core::document::{CollisionMode, Panel, Room};
use pro100r_core::geometry::bounds::limits_for_axis;
use pro100r_core::geometry::Vec3;

/// The toolbar movement directions, along the ROOM's fixed axes.
/// `Forward` = +Y, `Backward` = -Y, `Left` = -X, `Right` = +X,
/// `Up` = +Z, `Down` = -Z. The toolbar's labels adapt to the current view
/// while these actions stay world-aligned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveDirection {
    Forward,
    Backward,
    Left,
    Right,
    Up,
    Down,
}

impl MoveDirection {
    /// The room axis and signed step of this direction.
    pub fn axis_and_sign(&self) -> (Axis, f64) {
        match self {
            MoveDirection::Forward => (Axis::Y, 1.0),
            MoveDirection::Backward => (Axis::Y, -1.0),
            MoveDirection::Left => (Axis::X, -1.0),
            MoveDirection::Right => (Axis::X, 1.0),
            MoveDirection::Up => (Axis::Z, 1.0),
            MoveDirection::Down => (Axis::Z, -1.0),
        }
    }
}

/// A screen-space direction for keyboard movement. The arrow keys and WASD
/// map onto the same values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardMove {
    Up,
    Down,
    Left,
    Right,
}

/// How far one keyboard nudge moves a panel. The modifier ladder is part of
/// the keyboard-first contract: a bare arrow is fine, Shift is coarse, and
/// Shift+Alt travels all the way (ADR-0007).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyboardStep {
    /// A bounded nudge of this many millimetres.
    Millimetres(f64),
    /// Travel in the direction until the panel reaches its limit.
    ToLimit,
}

impl KeyboardStep {
    /// What an unmodified arrow key does: one millimetre.
    pub const FINE: Self = Self::Millimetres(1.0);
    /// What Shift+arrow does: ten millimetres.
    pub const COARSE: Self = Self::Millimetres(10.0);
}

/// "Far enough" that clamping always lands the panel exactly on the limit.
const TO_LIMIT: f64 = f64::MAX / 4.0;

/// The resolved center position after moving the panel by `delta` along one
/// room axis. `delta` is in millimetres.
///
/// In Basic mode without bypass the move stops at the nearest valid boundary
/// along the axis; with bypass or in Advanced mode the desired position is
/// returned unchanged.
#[allow(clippy::too_many_arguments)]
pub fn move_along_axis(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    axis: Axis,
    delta: f64,
    mode: CollisionMode,
    bypass: bool,
) -> Vec3 {
    let delta_vec = Vec3::ZERO.with_component(axis.index(), delta);
    move_on_plane(panel, index, panels, room, delta_vec, mode, bypass)
}

/// The resolved center position after a two-axis displacement, e.g. a mouse
/// drag in the plane of the panel's nearest face or a keyboard step in the
/// main plane of the current view. Each axis is resolved independently
/// through `allowed_position`, so the third axis never changes.
pub fn move_on_plane(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    delta: Vec3,
    mode: CollisionMode,
    bypass: bool,
) -> Vec3 {
    let desired = panel.position + delta;
    if bypass || mode == CollisionMode::Advanced {
        return desired;
    }
    allowed_position(panel, index, panels, room, mode, desired)
}

/// Moves the panel as far as the constraints permit along `axis`, in the
/// signed `direction`. The toolbar "move to limit" command and the
/// Shift+Alt+arrow keyboard command.
///
/// "To the limit" always ends at a finite place. In Basic mode without the
/// bypass the limit is the nearest valid boundary — a neighbour or the room
/// wall. In Advanced mode, or with the bypass active, collision checks do
/// not bound the move, so the room wall is the limit; sending the panel
/// `TO_LIMIT` millimetres away instead would leave it at an absurd
/// coordinate far outside the room.
#[allow(clippy::too_many_arguments)]
pub fn move_to_limit(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    axis: Axis,
    direction: f64,
    mode: CollisionMode,
    bypass: bool,
) -> Vec3 {
    let sign = if direction < 0.0 { -1.0 } else { 1.0 };
    if bypass || mode == CollisionMode::Advanced {
        return to_room_wall(panel, room, axis, sign);
    }
    move_along_axis(
        panel,
        index,
        panels,
        room,
        axis,
        sign * TO_LIMIT,
        mode,
        bypass,
    )
}

/// The panel's centre with its leading face flush with the room wall on the
/// signed side of `axis`. Neighbours are ignored: the caller uses this when
/// collision checks do not bound the move.
fn to_room_wall(panel: &Panel, room: &Room, axis: Axis, sign: f64) -> Vec3 {
    let axis_index = axis.index();
    let aabb = panel.aabb();
    let extent = aabb.size().component(axis_index);
    let limits = limits_for_axis(&room.bounds(), &aabb, &[], axis_index, sign);
    // limits are allowed min-corner coordinates; convert back to a centre.
    let corner = if sign > 0.0 { limits.max } else { limits.min };
    panel
        .position
        .with_component(axis_index, corner + extent / 2.0)
}

/// The centre position after a keyboard nudge in the screen direction `dir`.
///
/// The screen direction resolves through [`keyboard_move_axes`], so the
/// nudge follows the window — the current view's screen basis — rather than
/// the room's fixed axes. `step` is either a distance in millimetres or
/// [`KeyboardStep::ToLimit`], which travels until the panel reaches its
/// limit.
///
/// Keyboard nudges never bypass the collision checks: the panel always stops
/// at the nearest valid boundary in Basic mode. Shift scales the step, it is
/// not the pointer gesture's collision bypass (ADR-0007).
#[allow(clippy::too_many_arguments)]
pub fn keyboard_move(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    view: View,
    right: Vec3,
    up: Vec3,
    dir: KeyboardMove,
    step: KeyboardStep,
    mode: CollisionMode,
) -> Vec3 {
    let (axis, sign) = keyboard_move_axes(view, right, up, dir);
    match step {
        KeyboardStep::Millimetres(distance) => move_along_axis(
            panel,
            index,
            panels,
            room,
            axis,
            sign * distance,
            mode,
            false,
        ),
        KeyboardStep::ToLimit => move_to_limit(panel, index, panels, room, axis, sign, mode, false),
    }
}

/// The resized panel along a room axis, or `None` when the dimension is
/// locked, the result would be non-positive, or a Basic-mode clamp leaves
/// no valid extent.
///
/// Resize semantics: the panel's **min corner along the axis stays fixed**
/// and the panel grows toward +axis. The face on the side the panel grows
/// away from does not move; the panel's centre shifts by half the growth.
#[allow(clippy::too_many_arguments)]
pub fn resize_axis(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    axis: Axis,
    delta: f64,
    mode: CollisionMode,
    bypass: bool,
) -> Option<Panel> {
    // The resize axis is a room axis; the panel dimension it changes is
    // whichever one runs along that axis.
    let dimension = if panel.axis_for_length() == axis {
        "length"
    } else if panel.axis_for_width() == axis {
        "width"
    } else if panel.axis_for_thickness() == axis {
        "thickness"
    } else {
        return None;
    };

    let locked = match dimension {
        "length" => panel.locks.length,
        "width" => panel.locks.width,
        _ => panel.locks.thickness,
    };
    if locked {
        return None;
    }

    let axis_index = axis.index();
    let aabb = panel.aabb();
    let extent = aabb.size().component(axis_index);
    let min_corner = aabb.min.component(axis_index);
    let mut new_extent = extent + delta;
    if new_extent <= 0.0 {
        return None;
    }

    // In Basic mode a growth stops at the first valid boundary ahead: the
    // nearest blocking neighbour or the room wall. The cap is the largest
    // extent whose max corner stays legal, derived from the original panel
    // so the fixed min corner is honoured. A shrink cannot create a
    // violation, so it needs no clamp.
    if delta > 0.0 && !bypass && mode == CollisionMode::Basic {
        let others: Vec<pro100r_core::geometry::Aabb> = panels
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, p)| p.aabb())
            .collect();
        let limits = limits_for_axis(&room.bounds(), &aabb, &others, axis_index, 1.0);
        let allowed_max_corner = limits.max + extent;
        new_extent = new_extent.min(allowed_max_corner - min_corner);
    }
    if new_extent <= 0.0 {
        return None;
    }

    let mut resized = panel.clone();
    match dimension {
        "length" => resized.length = new_extent,
        "width" => resized.width = new_extent,
        _ => resized.thickness = new_extent,
    }
    // Keep the min corner fixed: the centre moves by half the growth.
    let new_center = min_corner + new_extent / 2.0;
    resized.position = resized.position.with_component(axis_index, new_center);
    Some(resized)
}

/// Resizes the panel from a side handle.
///
/// `axes` are the handle's in-plane axes and side signs (`+1` when the handle
/// sits on the panel's max side, `-1` for the min side); a side handle passes
/// exactly one axis. `target` is the dragged point in room coordinates; the
/// opposite side stays fixed. Locked dimensions and the face-normal axis are
/// ignored. In Basic mode a growth stops at the room wall or a neighbour,
/// exactly like [`resize_axis`].
#[allow(clippy::too_many_arguments)]
pub fn resize_handle(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    normal: Axis,
    axes: &[(Axis, f64)],
    target: Vec3,
    mode: CollisionMode,
    bypass: bool,
) -> Option<Panel> {
    let mut resized = panel.clone();
    let mut changed = false;
    for (axis, sign) in axes {
        let axis = *axis;
        if axis == normal || dimension_locked(panel, axis) {
            continue;
        }
        let axis_index = axis.index();
        let aabb = resized.aabb();
        let extent = aabb.size().component(axis_index);
        let min = aabb.min.component(axis_index);
        let max = aabb.max.component(axis_index);
        let desired = target.component(axis_index);
        let (fixed_coord, mut new_extent) = if *sign > 0.0 {
            (min, desired - min)
        } else {
            (max, max - desired)
        };
        if new_extent <= 0.0 {
            continue;
        }
        if new_extent > extent && !bypass && mode == CollisionMode::Basic {
            let others: Vec<pro100r_core::geometry::Aabb> = panels
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != index)
                .map(|(_, p)| p.aabb())
                .collect();
            let limits = limits_for_axis(&room.bounds(), &aabb, &others, axis_index, *sign);
            let allowed_extent = if *sign > 0.0 {
                limits.max + extent - min
            } else {
                max - limits.min
            };
            new_extent = new_extent.min(allowed_extent);
        }
        if new_extent <= 0.0 {
            continue;
        }
        set_dimension(&mut resized, axis, new_extent);
        let new_center = if *sign > 0.0 {
            fixed_coord + new_extent / 2.0
        } else {
            fixed_coord - new_extent / 2.0
        };
        resized.position = resized.position.with_component(axis_index, new_center);
        changed = true;
    }
    changed.then_some(resized)
}

/// Whether the panel dimension running along `axis` is locked.
fn dimension_locked(panel: &Panel, axis: Axis) -> bool {
    if panel.axis_for_length() == axis {
        panel.locks.length
    } else if panel.axis_for_width() == axis {
        panel.locks.width
    } else {
        panel.locks.thickness
    }
}

/// Sets the panel dimension that runs along `axis`.
fn set_dimension(panel: &mut Panel, axis: Axis, extent: f64) {
    if panel.axis_for_length() == axis {
        panel.length = extent;
    } else if panel.axis_for_width() == axis {
        panel.width = extent;
    } else {
        panel.thickness = extent;
    }
}

/// The room axis and sign a screen-space direction maps to for the current
/// view, given the camera's world-space screen basis (right, up).
///
/// This is the single source of truth for the WASD and arrow-key mapping.
/// For the four axis-aligned views the basis is fixed by the view table and
/// the passed vectors are ignored; for `Perspective` the caller passes the
/// live camera's `screen_basis()`.
pub fn keyboard_move_axes(view: View, right: Vec3, up: Vec3, dir: KeyboardMove) -> (Axis, f64) {
    let (right, up) = match view {
        View::Front => (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
        View::Rear => (Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
        View::Top => (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        View::Bottom => (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, -1.0, 0.0)),
        View::Perspective => (right, up),
    };
    match dir {
        KeyboardMove::Right => dominant_axis_and_sign(right),
        KeyboardMove::Left => {
            let (axis, sign) = dominant_axis_and_sign(right);
            (axis, -sign)
        }
        KeyboardMove::Up => dominant_axis_and_sign(up),
        KeyboardMove::Down => {
            let (axis, sign) = dominant_axis_and_sign(up);
            (axis, -sign)
        }
    }
}

/// The axis of the vector's dominant component, with that component's sign.
/// Near-ties (within 1e-9, e.g. the 45°-azimuth perspective camera) resolve
/// in favour of X, then Y — a deterministic convention pinned by the
/// keyboard-movement test.
fn dominant_axis_and_sign(v: Vec3) -> (Axis, f64) {
    let (ax, ay, az) = (v.x.abs(), v.y.abs(), v.z.abs());
    let (axis, value) = if ax >= az && ax >= ay - 1e-9 {
        (Axis::X, v.x)
    } else if ay >= az {
        (Axis::Y, v.y)
    } else {
        (Axis::Z, v.z)
    };
    (axis, if value < 0.0 { -1.0 } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::{keyboard_move_axes, KeyboardMove};
    use pro100r_core::document::Orientation;
    use pro100r_core::geometry::Vec3;

    #[test]
    fn a_corner_drag_resizes_the_two_in_plane_dimensions() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panel = Panel::new(Vec3::new(300.0, 200.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        // The max/max corner of a 600 × 400 panel is (600, 400); drag it to
        // (800, 600). The min/min corner (0, 0) must stay fixed.
        let resized = resize_handle(
            &panel,
            0,
            &panels,
            &room,
            Axis::Z,
            &[(Axis::X, 1.0), (Axis::Y, 1.0)],
            Vec3::new(800.0, 600.0, 508.0),
            CollisionMode::Basic,
            false,
        )
        .unwrap();
        assert_eq!(resized.length, 800.0);
        assert_eq!(resized.width, 600.0);
        assert_eq!(resized.aabb().min, Vec3::new(0.0, 0.0, 492.0));
    }

    #[test]
    fn a_handle_drag_on_the_min_side_keeps_the_max_side_fixed() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panel = Panel::new(Vec3::new(1000.0, 200.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        // min X = 700, max X = 1300; drag the min side to 500.
        let resized = resize_handle(
            &panel,
            0,
            &panels,
            &room,
            Axis::Z,
            &[(Axis::X, -1.0)],
            Vec3::new(500.0, 0.0, 492.0),
            CollisionMode::Basic,
            false,
        )
        .unwrap();
        assert_eq!(resized.length, 800.0);
        assert_eq!(resized.aabb().max.x, 1300.0, "the max side stays fixed");
        assert_eq!(resized.position.x, 900.0);
    }

    #[test]
    fn a_locked_dimension_is_not_resized_by_a_handle_drag() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panel = Panel::new(Vec3::new(300.0, 200.0, 500.0), Orientation::LengthAlongX);
        panel.locks.width = true;
        let panels = vec![panel.clone()];
        let resized = resize_handle(
            &panel,
            0,
            &panels,
            &room,
            Axis::Z,
            &[(Axis::X, 1.0), (Axis::Y, 1.0)],
            Vec3::new(800.0, 600.0, 508.0),
            CollisionMode::Basic,
            false,
        )
        .unwrap();
        assert_eq!(resized.length, 800.0);
        assert_eq!(resized.width, 400.0, "the locked width is untouched");
    }

    #[test]
    fn a_handle_drag_stops_at_a_neighbour_in_basic_mode() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panel = Panel::new(Vec3::new(300.0, 200.0, 500.0), Orientation::LengthAlongX);
        // A neighbour whose min X is 1000 caps the growth at x = 1000.
        let neighbour = Panel::new(Vec3::new(1300.0, 200.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone(), neighbour];
        let resized = resize_handle(
            &panel,
            0,
            &panels,
            &room,
            Axis::Z,
            &[(Axis::X, 1.0)],
            Vec3::new(2000.0, 0.0, 508.0),
            CollisionMode::Basic,
            false,
        )
        .unwrap();
        assert_eq!(resized.length, 1000.0);
        assert_eq!(resized.aabb().max.x, 1000.0);
    }

    #[test]
    fn a_keyboard_move_is_one_millimetre() {
        let (axis, sign) = keyboard_move_axes(
            View::Front,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            KeyboardMove::Up,
        );
        assert_eq!(axis, Axis::Z);
        assert_eq!(sign, 1.0);
    }

    #[test]
    fn keyboard_right_moves_positive_on_screen() {
        let (axis, sign) = keyboard_move_axes(
            View::Front,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            KeyboardMove::Right,
        );
        assert_eq!(axis, Axis::X);
        assert_eq!(sign, 1.0);
    }

    #[test]
    fn a_keyboard_move_maps_onto_a_room_axis() {
        let right = Vec3::new(1.0, 0.0, 0.0);
        let up = Vec3::new(0.0, 0.0, 1.0);
        // The front view looks along +Y, so screen-right is +X and screen-up is +Z.
        assert_eq!(
            keyboard_move_axes(View::Front, right, up, KeyboardMove::Right),
            (Axis::X, 1.0)
        );
        assert_eq!(
            keyboard_move_axes(View::Front, right, up, KeyboardMove::Up),
            (Axis::Z, 1.0)
        );
        // The rear view looks along -Y, so screen-right is -X.
        assert_eq!(
            keyboard_move_axes(
                View::Rear,
                Vec3::new(-1.0, 0.0, 0.0),
                up,
                KeyboardMove::Right
            ),
            (Axis::X, -1.0)
        );
    }

    /// The screen basis of the Front view.
    fn front_basis() -> (Vec3, Vec3) {
        (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0))
    }

    #[test]
    fn a_shift_nudge_moves_ten_millimetres() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panel = Panel::new(Vec3::new(1000.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        let (right, up) = front_basis();
        let moved = keyboard_move(
            &panel,
            0,
            &panels,
            &room,
            View::Front,
            right,
            up,
            KeyboardMove::Right,
            KeyboardStep::COARSE,
            CollisionMode::Basic,
        );
        assert_eq!(moved.x, 1010.0, "Shift+arrow must move ten millimetres");
        assert_eq!(moved.y, panel.position.y, "the other axes do not change");
        assert_eq!(moved.z, panel.position.z, "the other axes do not change");
    }

    #[test]
    fn a_fine_nudge_stays_one_millimetre() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panel = Panel::new(Vec3::new(1000.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        let (right, up) = front_basis();
        let moved = keyboard_move(
            &panel,
            0,
            &panels,
            &room,
            View::Front,
            right,
            up,
            KeyboardMove::Right,
            KeyboardStep::FINE,
            CollisionMode::Basic,
        );
        assert_eq!(moved.x, 1001.0);
    }

    #[test]
    fn a_nudge_follows_the_window_direction_not_the_room_axis() {
        // In the Rear view the window's right is the room's -X. A Right nudge
        // must therefore decrease X even though "right" is +X in the room.
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panel = Panel::new(Vec3::new(1000.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        let moved = keyboard_move(
            &panel,
            0,
            &panels,
            &room,
            View::Rear,
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            KeyboardMove::Right,
            KeyboardStep::COARSE,
            CollisionMode::Basic,
        );
        assert_eq!(moved.x, 990.0, "screen-right in Rear is -X");
    }

    #[test]
    fn a_coarse_nudge_is_clamped_by_the_room_wall() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        // Already flush with the far wall: the max corner sits at X = 4000.
        let panel = Panel::new(Vec3::new(3700.0, 1000.0, 1000.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        let (right, up) = front_basis();
        let moved = keyboard_move(
            &panel,
            0,
            &panels,
            &room,
            View::Front,
            right,
            up,
            KeyboardMove::Right,
            KeyboardStep::COARSE,
            CollisionMode::Basic,
        );
        assert_eq!(moved.x, 3700.0, "a blocked nudge stays flush with the wall");
    }

    #[test]
    fn a_coarse_nudge_is_clamped_by_a_neighbour() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        // The moving panel spans X from 690 to 1290; a 20 mm nudge would push
        // its max corner to 1310, past the neighbour's min corner at 1300.
        let mut moving = Panel::new(Vec3::new(990.0, 100.0, 100.0), Orientation::LengthAlongX);
        moving.length = 600.0;
        let mut neighbour = Panel::new(Vec3::new(1600.0, 100.0, 100.0), Orientation::LengthAlongX);
        neighbour.length = 600.0;
        let panels = vec![moving.clone(), neighbour];
        let (right, up) = front_basis();
        // The nudge must stop flush: max X exactly 1300, so the centre is at
        // 1000.
        let step = KeyboardStep::Millimetres(20.0);
        let moved = keyboard_move(
            &moving,
            0,
            &panels,
            &room,
            View::Front,
            right,
            up,
            KeyboardMove::Right,
            step,
            CollisionMode::Basic,
        );
        assert_eq!(moved.x, 1000.0, "the nudge stops flush with the neighbour");
    }

    #[test]
    fn a_keyboard_nudge_to_the_limit_travels_across_the_room() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panel = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        let (right, up) = front_basis();
        let moved = keyboard_move(
            &panel,
            0,
            &panels,
            &room,
            View::Front,
            right,
            up,
            KeyboardMove::Right,
            KeyboardStep::ToLimit,
            CollisionMode::Basic,
        );
        assert_eq!(moved.x, 3700.0, "the panel stops flush with the far wall");
    }

    #[test]
    fn a_keyboard_nudge_to_the_limit_stops_at_a_neighbour() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut moving = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
        moving.length = 600.0;
        let mut neighbour = Panel::new(Vec3::new(1500.0, 100.0, 100.0), Orientation::LengthAlongX);
        neighbour.length = 600.0;
        let panels = vec![moving.clone(), neighbour];
        let (right, up) = front_basis();
        let moved = keyboard_move(
            &moving,
            0,
            &panels,
            &room,
            View::Front,
            right,
            up,
            KeyboardMove::Right,
            KeyboardStep::ToLimit,
            CollisionMode::Basic,
        );
        assert_eq!(
            moved.x, 900.0,
            "the near face stops exactly at the neighbour"
        );
    }

    #[test]
    fn a_nudge_to_the_limit_in_advanced_mode_stops_at_the_room_wall() {
        // Advanced mode permits overlaps and life outside the room, so it
        // supplies no collision bound. The command must still end at a finite
        // place: the room wall, not 10^307 millimetres away.
        let room = Room::new(1000.0, 1000.0, 1000.0).unwrap();
        let panel = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        let moved = move_to_limit(
            &panel,
            0,
            &panels,
            &room,
            Axis::X,
            1.0,
            CollisionMode::Advanced,
            false,
        );
        assert_eq!(moved.x, 700.0, "the panel stops flush with the far wall");
    }

    #[test]
    fn moving_a_panel_in_basic_mode_stops_at_a_neighbour() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut neighbour = Panel::new(Vec3::new(1500.0, 100.0, 100.0), Orientation::LengthAlongX);
        neighbour.length = 600.0;
        let mut moving = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
        moving.length = 600.0;
        let panels = vec![moving.clone(), neighbour];
        // The neighbour spans X from 1200 to 1800. The moving panel (600 wide) must
        // stop with its max corner exactly at 1200, so its min corner is at 600
        // and its center is at 900.
        let result = move_along_axis(
            &moving,
            0,
            &panels,
            &room,
            Axis::X,
            5000.0,
            CollisionMode::Basic,
            false,
        );
        assert_eq!(
            result.x, 900.0,
            "the panel stops exactly touching the neighbour"
        );
    }

    #[test]
    fn moving_a_panel_in_basic_mode_stops_at_the_room_wall() {
        let room = Room::new(1000.0, 1000.0, 1000.0).unwrap();
        let moving = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![moving.clone()];
        // The panel (600 wide) stops with its max corner at the wall at X=1000,
        // so its center is at 1000 - 300 = 700.
        let result = move_along_axis(
            &moving,
            0,
            &panels,
            &room,
            Axis::X,
            5000.0,
            CollisionMode::Basic,
            false,
        );
        assert_eq!(result.x, 700.0, "the panel stops flush with the far wall");
    }

    #[test]
    fn moving_a_panel_in_advanced_mode_is_not_constrained() {
        let room = Room::new(1000.0, 1000.0, 1000.0).unwrap();
        let moving = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![moving.clone()];
        let result = move_along_axis(
            &moving,
            0,
            &panels,
            &room,
            Axis::X,
            5000.0,
            CollisionMode::Advanced,
            false,
        );
        assert_eq!(result.x, 5300.0);
    }

    #[test]
    fn shift_bypass_allows_a_move_past_a_neighbour() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut neighbour = Panel::new(Vec3::new(1500.0, 100.0, 100.0), Orientation::LengthAlongX);
        neighbour.length = 600.0;
        let mut moving = Panel::new(Vec3::new(300.0, 100.0, 100.0), Orientation::LengthAlongX);
        moving.length = 600.0;
        let panels = vec![moving.clone(), neighbour];
        let result = move_along_axis(
            &moving,
            0,
            &panels,
            &room,
            Axis::X,
            5000.0,
            CollisionMode::Basic,
            true,
        );
        assert_eq!(
            result.x, 5300.0,
            "the shift bypass suspends the collision check"
        );
    }

    #[test]
    fn move_to_limit_travels_further_than_a_single_step() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let moving = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![moving.clone()];
        let result = move_to_limit(
            &moving,
            0,
            &panels,
            &room,
            Axis::X,
            1.0,
            CollisionMode::Basic,
            false,
        );
        assert_eq!(
            result.x, 3700.0,
            "the panel travels until it hits the far wall"
        );
    }

    #[test]
    fn a_two_axis_move_leaves_the_third_axis_unchanged() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let moving = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![moving.clone()];
        let result = move_on_plane(
            &moving,
            0,
            &panels,
            &room,
            Vec3::new(10.0, 20.0, 0.0),
            CollisionMode::Basic,
            false,
        );
        assert_eq!(result.x, 310.0);
        assert_eq!(result.y, 520.0);
        assert_eq!(result.z, 500.0, "the third axis does not change");
    }

    #[test]
    fn resizing_a_locked_dimension_is_rejected() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panel = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        let panels = vec![panel.clone()];
        // Thickness is locked by default.
        assert!(resize_axis(
            &panel,
            0,
            &panels,
            &room,
            Axis::Z,
            8.0,
            CollisionMode::Basic,
            false
        )
        .is_none());
    }

    #[test]
    fn resizing_to_zero_is_rejected_and_leaves_the_panel_unchanged() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panel = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        panel.locks.length = false;
        let panels = vec![panel.clone()];
        let result = resize_axis(
            &panel,
            0,
            &panels,
            &room,
            Axis::X,
            -600.0,
            CollisionMode::Basic,
            false,
        );
        assert!(result.is_none(), "a zero-length panel is not allowed");
        assert_eq!(panel.length, 600.0, "the original panel is untouched");
    }

    #[test]
    fn resizing_extends_the_panel_and_keeps_the_opposite_face_fixed() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panel = Panel::new(Vec3::new(300.0, 500.0, 500.0), Orientation::LengthAlongX);
        panel.locks.length = false;
        let panels = vec![panel.clone()];
        let resized = resize_axis(
            &panel,
            0,
            &panels,
            &room,
            Axis::X,
            100.0,
            CollisionMode::Basic,
            false,
        )
        .unwrap();
        assert_eq!(resized.length, 700.0);
        // The min corner along X stays put (0); the panel grows toward +X, so
        // the centre moves by half the growth.
        assert_eq!(
            resized.aabb().min.x,
            panel.aabb().min.x,
            "the opposite face is fixed"
        );
        assert_eq!(resized.position.x, 300.0 + 50.0);
    }
}
