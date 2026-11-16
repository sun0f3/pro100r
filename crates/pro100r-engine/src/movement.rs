use std::collections::BTreeSet;

use pro100r_core::collision::allowed_position;
use pro100r_core::document::axis::Axis;
use pro100r_core::document::session::View;
use pro100r_core::document::{CollisionMode, Panel, Room};
use pro100r_core::geometry::bounds::limits_for_axis;
use pro100r_core::geometry::{Aabb, Vec3};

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

/// A keyboard movement direction, in the window's frame. The arrow keys and
/// WASD map onto the four screen directions; Q and E add the two directions
/// along the view depth, so the selected Panel can be pushed into and out of
/// the screen as well as across it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardMove {
    Up,
    Down,
    Left,
    Right,
    /// Out of the screen, toward the viewer (Q).
    Toward,
    /// Into the scene, away from the viewer (E).
    Away,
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

/// Growth below this, in millimetres, is the same limit recomputed rather
/// than a reach: the extension skips it and records no Command.
const EXTEND_EPS: f64 = 1e-6;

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

/// The centre position after a keyboard nudge in the window's direction `dir`.
///
/// The direction resolves through [`keyboard_move_axes`], so the nudge
/// follows the window — the current view's screen basis — rather than the
/// room's fixed axes. `dir` is one of the four screen directions, or one of
/// the two depth directions: [`KeyboardMove::Toward`] out of the screen and
/// [`KeyboardMove::Away`] into it. `step` is either a distance in millimetres
/// or [`KeyboardStep::ToLimit`], which travels until the panel reaches its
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

/// The Panel grown along `axis` until both of its ends reach what stands in
/// the way: in Basic mode the nearest perpendicular neighbour or the room
/// wall, and in Advanced mode the room wall alone, exactly like
/// [`move_to_limit`]. Both ends grow, so a shelf fixed against one side reaches
/// across to the other and a shelf hanging in the middle reaches both sides; an
/// end that already abuts something stays where it is.
///
/// The Panel never shrinks, so a press against a limit leaves it untouched and
/// records nothing. Only the dimension running along `axis` changes: the
/// other two are kept, the orientation stays, and the centre moves by half of
/// each reach. The thickness never stretches, and neither does a locked
/// dimension; either case returns `None`.
///
/// This is the R command (ADR-0014): one key press stretches panels out to
/// their perpendicular neighbours instead of dragging a resize handle.
pub fn extend_to_limit(
    panel: &Panel,
    index: usize,
    panels: &[Panel],
    room: &Room,
    axis: Axis,
    mode: CollisionMode,
) -> Option<Panel> {
    if !panel.is_stretchable_along(axis) {
        return None;
    }
    let axis_index = axis.index();
    let aabb = panel.aabb();
    let extent = aabb.size().component(axis_index);
    let min = aabb.min.component(axis_index);
    let max = aabb.max.component(axis_index);

    // Advanced mode ignores neighbours: the room wall is the only limit, so
    // the search is the same as a Basic-mode one against no other panel.
    let others: Vec<Aabb> = if mode == CollisionMode::Basic {
        panels
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, panel)| panel.aabb())
            .collect()
    } else {
        Vec::new()
    };
    let bounds = room.bounds();
    // `limits_for_axis` bounds the panel's min corner, so the far limit is a
    // corner too; adding the extent turns it back into the face the user sees.
    let near = limits_for_axis(&bounds, &aabb, &others, axis_index, -1.0).min;
    let far = limits_for_axis(&bounds, &aabb, &others, axis_index, 1.0).max + extent;
    let new_min = min.min(near);
    let new_max = max.max(far);
    if new_max - max < EXTEND_EPS && min - new_min < EXTEND_EPS {
        return None;
    }

    let mut extended = panel.clone();
    set_dimension(&mut extended, axis, new_max - new_min);
    extended.position = extended
        .position
        .with_component(axis_index, (new_min + new_max) / 2.0);
    Some(extended)
}

/// Moves several panels by one common delta, as a rigid body.
///
/// The anchors are the panels' snapshots at the start of the gesture, so every
/// pointer position resolves from the same state. In Basic mode each member's
/// allowed range is computed against the panels that are NOT moving, and the
/// common delta is the intersection of those ranges along each axis. The
/// result contains only panels that actually moved.
pub fn move_selection(
    anchors: &[(usize, Panel)],
    panels: &[Panel],
    room: &Room,
    delta: Vec3,
    mode: CollisionMode,
    bypass: bool,
) -> Vec<(usize, Panel)> {
    if anchors.is_empty() {
        return Vec::new();
    }
    let moving: BTreeSet<usize> = anchors.iter().map(|(index, _)| *index).collect();
    let external: Vec<Aabb> = panels
        .iter()
        .enumerate()
        .filter(|(index, _)| !moving.contains(index))
        .map(|(_, panel)| panel.aabb())
        .collect();
    let mut clamped = delta;
    if !bypass && mode == CollisionMode::Basic {
        let room_bounds = room.bounds();
        for axis in [0usize, 1, 2] {
            let desired = delta.component(axis);
            if desired == 0.0 {
                continue;
            }
            let mut allowed = desired;
            for (_, panel) in anchors {
                let aabb = panel.aabb();
                let limits = limits_for_axis(&room_bounds, &aabb, &external, axis, desired);
                let offset = if desired > 0.0 {
                    limits.max - aabb.min.component(axis)
                } else {
                    limits.min - aabb.min.component(axis)
                };
                if desired > 0.0 {
                    allowed = allowed.min(offset);
                } else {
                    allowed = allowed.max(offset);
                }
            }
            // A member that already sits past its limit must not reverse the
            // group's movement: the clamp is a limit, not a spring.
            let value = if desired > 0.0 {
                allowed.max(0.0)
            } else {
                allowed.min(0.0)
            };
            clamped = clamped.with_component(axis, value);
        }
    }
    if clamped == Vec3::ZERO {
        return Vec::new();
    }
    anchors
        .iter()
        .filter_map(|(index, panel)| {
            let mut moved = panel.clone();
            moved.position = moved.position + clamped;
            (*panel != moved).then_some((*index, moved))
        })
        .collect()
}

/// The toolbar "move to limit" command for a rigid selection: the common
/// travel that brings the first member to its boundary. In Basic mode the
/// boundary is the nearest wall or outside neighbour; Advanced and the Shift
/// bypass stop at the room wall.
pub fn move_selection_to_limit(
    anchors: &[(usize, Panel)],
    panels: &[Panel],
    room: &Room,
    axis: Axis,
    direction: f64,
    mode: CollisionMode,
    bypass: bool,
) -> Vec<(usize, Panel)> {
    if anchors.is_empty() {
        return Vec::new();
    }
    let sign = if direction < 0.0 { -1.0 } else { 1.0 };
    let axis_index = axis.index();
    let moving: BTreeSet<usize> = anchors.iter().map(|(index, _)| *index).collect();
    let external: Vec<Aabb> = panels
        .iter()
        .enumerate()
        .filter(|(index, _)| !moving.contains(index))
        .map(|(_, panel)| panel.aabb())
        .collect();
    let room_bounds = room.bounds();
    let mut travel = f64::INFINITY;
    for (_, panel) in anchors {
        let aabb = panel.aabb();
        let others: &[Aabb] = if bypass || mode == CollisionMode::Advanced {
            &[]
        } else {
            &external
        };
        let limits = limits_for_axis(&room_bounds, &aabb, others, axis_index, sign);
        let offset = if sign > 0.0 {
            limits.max - aabb.min.component(axis_index)
        } else {
            limits.min - aabb.min.component(axis_index)
        };
        travel = travel.min((offset * sign).max(0.0));
    }
    let delta = Vec3::ZERO.with_component(axis_index, sign * travel);
    move_selection(anchors, panels, room, delta, mode, bypass)
}

/// Stretches a group along `axis` from a side handle.
///
/// `anchors` are the selected members' snapshots at gesture start; `sign` is
/// `+1` for the max side and `-1` for the min side. The opposite side stays
/// fixed. Along the axis the group is split into **fixed spans** (the
/// non-stretchable members: thickness-aligned panels and locked dimensions)
/// and **free spans** (gaps plus the stretchable members' lengths). A stretch
/// scales only the free spans, so a cabinet's sides keep their thickness, its
/// shelves take the whole growth, and touching parts stay touching.
///
/// Basic-mode growth is clamped by a binary search on the scale factor,
/// exactly like a single panel's resize stops at a wall or neighbour. Returns
/// `None` when the group has no member that can stretch along the axis, when
/// the target collapses the group below its fixed content, or when nothing
/// changes.
#[allow(clippy::too_many_arguments)]
pub fn resize_group(
    anchors: &[(usize, Panel)],
    panels: &[Panel],
    room: &Room,
    axis: Axis,
    sign: f64,
    target: f64,
    mode: CollisionMode,
    bypass: bool,
) -> Option<Vec<(usize, Panel)>> {
    if anchors.len() < 2
        || sign == 0.0
        || !anchors
            .iter()
            .any(|(_, panel)| panel.is_stretchable_along(axis))
    {
        return None;
    }
    let layout = StretchLayout::new(anchors, axis, sign)?;
    let desired_extent = (target - layout.fixed_side()) * sign;
    if !desired_extent.is_finite() || desired_extent <= 0.0 {
        return None;
    }
    let desired_factor = desired_extent / layout.extent();
    if !desired_factor.is_finite() || desired_factor <= 0.0 {
        return None;
    }
    // The free spans must stay non-negative: a group cannot shrink below the
    // total thickness of its fixed members.
    layout.free_factor(desired_factor)?;

    let moving: BTreeSet<usize> = anchors.iter().map(|(index, _)| *index).collect();
    let external: Vec<Aabb> = panels
        .iter()
        .enumerate()
        .filter(|(index, _)| !moving.contains(index))
        .map(|(_, panel)| panel.aabb())
        .collect();
    let room_bounds = room.bounds();
    let fits = |factor: f64| {
        let Some(free_scale) = layout.free_factor(factor) else {
            return false;
        };
        anchors.iter().all(|(_, panel)| {
            let resized = layout.transform(panel, axis, free_scale);
            let aabb = resized.aabb();
            room_bounds.contains(&aabb) && !external.iter().any(|other| aabb.overlaps(other))
        })
    };

    // Shrinking cannot create a room violation, and an already conflicting
    // group cannot be improved by clamping; only growth is searched.
    let factor = if desired_factor > 1.0 && !bypass && mode == CollisionMode::Basic {
        if !fits(1.0) {
            desired_factor
        } else {
            let mut low = 1.0;
            let mut high = desired_factor;
            for _ in 0..32 {
                let middle = (low + high) * 0.5;
                if fits(middle) {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            low
        }
    } else {
        desired_factor
    };
    if (factor - 1.0).abs() < 1e-9 {
        return None;
    }

    let free_scale = layout.free_factor(factor)?;
    let changes: Vec<(usize, Panel)> = anchors
        .iter()
        .filter_map(|(index, panel)| {
            let resized = layout.transform(panel, axis, free_scale);
            (*panel != resized).then_some((*index, resized))
        })
        .collect();
    (!changes.is_empty()).then_some(changes)
}

/// The 1D layout of a group along the stretched axis.
///
/// Coordinates are mirrored for the `-1` side so both sides walk from the
/// fixed boundary. The layout is independent of the requested factor: only
/// the scale applied to its free spans changes.
struct StretchLayout {
    group_min: f64,
    group_max: f64,
    sign: f64,
    /// Merged fixed spans in mirrored axis coordinates: `(start, end)` from
    /// the fixed side.
    fixed_spans: Vec<(f64, f64)>,
    fixed_total: f64,
    free_total: f64,
}

impl StretchLayout {
    fn new(anchors: &[(usize, Panel)], axis: Axis, sign: f64) -> Option<Self> {
        let axis_index = axis.index();
        let mut group_min = f64::INFINITY;
        let mut group_max = f64::NEG_INFINITY;
        for (_, panel) in anchors {
            let aabb = panel.aabb();
            group_min = group_min.min(aabb.min.component(axis_index));
            group_max = group_max.max(aabb.max.component(axis_index));
        }
        let extent = group_max - group_min;
        if !extent.is_finite() || extent <= 0.0 {
            return None;
        }

        let mut spans = Vec::new();
        for (_, panel) in anchors {
            if panel.is_stretchable_along(axis) {
                continue;
            }
            let aabb = panel.aabb();
            let low = aabb.min.component(axis_index).max(group_min);
            let high = aabb.max.component(axis_index).min(group_max);
            if high <= low {
                continue;
            }
            let (start, end) = if sign > 0.0 {
                (low - group_min, high - group_min)
            } else {
                (group_max - high, group_max - low)
            };
            spans.push((start, end));
        }
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for (start, end) in spans {
            if let Some(last) = merged.last_mut() {
                if start <= last.1 + 1e-9 {
                    last.1 = last.1.max(end);
                    continue;
                }
            }
            merged.push((start, end));
        }
        let fixed_total = merged.iter().map(|(start, end)| end - start).sum();
        let free_total = extent - fixed_total;
        if free_total <= 1e-9 {
            return None;
        }
        Some(Self {
            group_min,
            group_max,
            sign,
            fixed_spans: merged,
            fixed_total,
            free_total,
        })
    }

    fn extent(&self) -> f64 {
        self.group_max - self.group_min
    }

    fn fixed_side(&self) -> f64 {
        if self.sign > 0.0 {
            self.group_min
        } else {
            self.group_max
        }
    }

    /// The scale applied to the free spans for a desired group factor.
    fn free_factor(&self, factor: f64) -> Option<f64> {
        let target = self.extent() * factor;
        let free = target - self.fixed_total;
        if !free.is_finite() || free <= 0.0 {
            None
        } else {
            Some(free / self.free_total)
        }
    }

    fn to_mirrored(&self, x: f64) -> f64 {
        if self.sign > 0.0 {
            x - self.group_min
        } else {
            self.group_max - x
        }
    }

    fn world_from_mirrored(&self, u: f64) -> f64 {
        if self.sign > 0.0 {
            self.group_min + u
        } else {
            self.group_max - u
        }
    }

    /// Maps one coordinate through the piecewise-linear stretch: fixed spans
    /// keep their length, free spans scale by `free_scale`.
    fn map(&self, x: f64, free_scale: f64) -> f64 {
        let u = self.to_mirrored(x).clamp(0.0, self.extent());
        let mut old_cursor = 0.0;
        let mut new_cursor = 0.0;
        for &(start, end) in &self.fixed_spans {
            if u <= start {
                return self.world_from_mirrored(new_cursor + (u - old_cursor) * free_scale);
            }
            new_cursor += (start - old_cursor) * free_scale;
            old_cursor = start;
            if u <= end {
                return self.world_from_mirrored(new_cursor + (u - old_cursor));
            }
            new_cursor += end - start;
            old_cursor = end;
        }
        self.world_from_mirrored(new_cursor + (u - old_cursor) * free_scale)
    }

    /// One member under the stretch. A stretchable member takes the mapped
    /// length of its interval; a fixed member keeps its size, moves by the
    /// mapped centre, and a face that lies on a group boundary is pinned to
    /// the mapped boundary so the box follows the handle exactly.
    fn transform(&self, panel: &Panel, axis: Axis, free_scale: f64) -> Panel {
        let axis_index = axis.index();
        let aabb = panel.aabb();
        let mut resized = panel.clone();
        if panel.is_stretchable_along(axis) {
            let new_min = self.map(aabb.min.component(axis_index), free_scale);
            let new_max = self.map(aabb.max.component(axis_index), free_scale);
            let extent = new_max - new_min;
            if extent > 0.0 {
                set_dimension(&mut resized, axis, extent);
                resized.position = resized
                    .position
                    .with_component(axis_index, (new_min + new_max) / 2.0);
            }
            return resized;
        }

        let old_min = aabb.min.component(axis_index);
        let old_max = aabb.max.component(axis_index);
        let half = aabb.size().component(axis_index) / 2.0;
        let mut center = self.map(aabb.center().component(axis_index), free_scale);
        let at_min = (old_min - self.group_min).abs() < 1e-9;
        let at_max = (old_max - self.group_max).abs() < 1e-9;
        if self.sign > 0.0 {
            if at_max {
                center = self.map(self.group_max, free_scale) - half;
            } else if at_min {
                center = self.map(self.group_min, free_scale) + half;
            }
        } else if at_min {
            center = self.map(self.group_min, free_scale) + half;
        } else if at_max {
            center = self.map(self.group_max, free_scale) - half;
        }
        resized.position = resized.position.with_component(axis_index, center);
        resized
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

/// The camera basis of the View in world space: the screen right and up
/// vectors. The four axis-aligned views are pinned to the room axes, so the
/// basis does not depend on the orbit; `Perspective` uses the live camera's
/// `screen_basis()`.
fn view_basis(view: View, right: Vec3, up: Vec3) -> (Vec3, Vec3) {
    match view {
        View::Front => (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
        View::Rear => (Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
        View::Top => (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        View::Bottom => (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, -1.0, 0.0)),
        View::Perspective => (right, up),
    }
}

/// The room axis the current View's **main plane** is perpendicular to: the
/// axis the camera looks along, reduced to its dominant room axis the same way
/// the Q and E keys reduce the view depth. The other two room axes lie in the
/// main plane — the plane the user sees, which in a standard view is the
/// projection plane (in Front it is the room's back wall).
pub fn view_depth_axis(view: View, right: Vec3, up: Vec3) -> Axis {
    let (right, up) = view_basis(view, right, up);
    // The screen basis is orthonormal, so its cross product is the direction
    // the camera looks in.
    dominant_axis_and_sign(up.cross(right)).0
}

/// The room axis and sign a screen-space direction maps to for the current
/// view, given the camera's world-space screen basis (right, up).
///
/// This is the single source of truth for the WASD, arrow-key and Q/E
/// mapping. For the four axis-aligned views the basis is fixed by the view
/// table and the passed vectors are ignored; for `Perspective` the caller
/// passes the live camera's `screen_basis()`.
pub fn keyboard_move_axes(view: View, right: Vec3, up: Vec3, dir: KeyboardMove) -> (Axis, f64) {
    let (right, up) = view_basis(view, right, up);
    // The screen basis is orthonormal, so its cross product is the direction
    // the camera looks in: the depth the Q and E keys travel along.
    let forward = up.cross(right);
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
        KeyboardMove::Away => dominant_axis_and_sign(forward),
        KeyboardMove::Toward => {
            let (axis, sign) = dominant_axis_and_sign(forward);
            (axis, -sign)
        }
    }
}

/// The room axis the R command stretches a Panel along in the current View:
/// the longer of its two stretchable sides, as long as that side lies in the
/// View's main plane. The thickness never stretches and a locked dimension is
/// not a candidate, so the answer is `None` when no free side lies in the
/// main plane (for example when the only unlocked side runs into the screen).
///
/// Taking the longer side is what makes the press feel like "stretch the
/// strip": in the standard views the side the user sees as long is the one
/// that stays on screen, while the side pointing away from the viewer is
/// shortened to nothing by the projection (ADR-0014).
pub fn extend_axis(panel: &Panel, view: View, right: Vec3, up: Vec3) -> Option<Axis> {
    let depth = view_depth_axis(view, right, up);
    let mut best: Option<(Axis, f64)> = None;
    for (axis, extent) in [
        (panel.axis_for_length(), panel.length),
        (panel.axis_for_width(), panel.width),
    ] {
        if axis == depth || !panel.is_stretchable_along(axis) {
            continue;
        }
        // Strictly longer wins, so a tie keeps the length (the first side).
        let longer = match best {
            None => true,
            Some((_, best_extent)) => extent > best_extent,
        };
        if longer {
            best = Some((axis, extent));
        }
    }
    best.map(|(axis, _)| axis)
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
    use pro100r_core::scene::camera::{Camera, VIEWPORT};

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
    fn q_and_e_move_along_the_view_depth() {
        let (right, up) = front_basis();
        // The front view looks along +Y: away from the viewer is +Y and
        // toward the viewer is -Y.
        assert_eq!(
            keyboard_move_axes(View::Front, right, up, KeyboardMove::Away),
            (Axis::Y, 1.0)
        );
        assert_eq!(
            keyboard_move_axes(View::Front, right, up, KeyboardMove::Toward),
            (Axis::Y, -1.0)
        );
    }

    #[test]
    fn the_depth_keys_follow_the_view_in_the_top_and_bottom_views() {
        // The top view looks down, so toward the viewer is +Z and away is -Z.
        assert_eq!(
            keyboard_move_axes(
                View::Top,
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                KeyboardMove::Toward
            ),
            (Axis::Z, 1.0)
        );
        assert_eq!(
            keyboard_move_axes(
                View::Top,
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                KeyboardMove::Away
            ),
            (Axis::Z, -1.0)
        );
        // The bottom view looks up, so the two depth directions swap.
        assert_eq!(
            keyboard_move_axes(
                View::Bottom,
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(0.0, -1.0, 0.0),
                KeyboardMove::Toward
            ),
            (Axis::Z, -1.0)
        );
    }

    #[test]
    fn the_depth_keys_follow_the_perspective_camera() {
        // In Perspective the depth comes from the passed screen basis. The
        // camera's forward vector is the cross product of that basis, so
        // "away" must resolve to the dominant axis of the view direction.
        let camera = Camera::for_view(
            View::Perspective,
            &Room::new(4000.0, 3000.0, 2500.0).unwrap(),
            VIEWPORT,
        );
        let (right, up) = camera.screen_basis();
        assert_eq!(
            keyboard_move_axes(View::Perspective, right, up, KeyboardMove::Away),
            dominant_axis_and_sign(camera.view_direction())
        );
        let (away_axis, away_sign) =
            keyboard_move_axes(View::Perspective, right, up, KeyboardMove::Away);
        assert_eq!(
            keyboard_move_axes(View::Perspective, right, up, KeyboardMove::Toward),
            (away_axis, -away_sign),
            "toward is the exact opposite of away"
        );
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
    // --- extending out to the neighbours (R) ----------------------------

    /// The cabinet with a shelf that leaves a gap on each side: its length is
    /// 400 mm against a clear opening of 582 mm.
    fn cabinet_with_gap() -> Vec<Panel> {
        let mut panels = cabinet();
        panels[1].length = 400.0;
        panels
    }

    #[test]
    fn extending_reaches_both_perpendicular_neighbours() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panels = cabinet_with_gap();
        let shelf = &panels[1];
        let extended = extend_to_limit(shelf, 1, &panels, &room, Axis::X, CollisionMode::Basic)
            .expect("the shelf has room on both sides");
        assert!(
            (extended.length - 582.0).abs() < 1e-6,
            "the shelf spans the clear opening, got {}",
            extended.length
        );
        assert!((extended.aabb().min.x - 1009.0).abs() < 1e-6);
        assert!((extended.aabb().max.x - 1591.0).abs() < 1e-6);
        assert!(
            (extended.position.x - 1300.0).abs() < 1e-6,
            "it grows both ways, so the centre stays in the opening"
        );
        assert_eq!(extended.width, shelf.width, "the other side is untouched");
        assert_eq!(extended.thickness, shelf.thickness);
    }

    #[test]
    fn an_end_that_already_abuts_a_neighbour_stays_put() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panels = cabinet_with_gap();
        // Slide the shelf until its min face touches the left side (1009).
        panels[1].position.x = 1209.0;
        let extended =
            extend_to_limit(&panels[1], 1, &panels, &room, Axis::X, CollisionMode::Basic)
                .expect("the right side is still reachable");
        assert!(
            (extended.aabb().min.x - 1009.0).abs() < 1e-6,
            "the abutting end does not move"
        );
        assert!((extended.aabb().max.x - 1591.0).abs() < 1e-6);
        assert!((extended.length - 582.0).abs() < 1e-6);
    }

    #[test]
    fn extending_without_neighbours_stops_at_the_room_walls() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panel = shelf(1300.0);
        panel.length = 400.0;
        let panels = vec![panel.clone()];
        let extended = extend_to_limit(&panel, 0, &panels, &room, Axis::X, CollisionMode::Basic)
            .expect("the room walls are the limit");
        assert_eq!(extended.length, 4000.0, "the panel spans the room");
        assert_eq!(extended.position.x, 2000.0);
    }

    #[test]
    fn advanced_mode_ignores_the_neighbours_and_reaches_the_walls() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panels = cabinet_with_gap();
        let basic = extend_to_limit(&panels[1], 1, &panels, &room, Axis::X, CollisionMode::Basic)
            .expect("a Basic stretch stops at the sides");
        let advanced = extend_to_limit(
            &panels[1],
            1,
            &panels,
            &room,
            Axis::X,
            CollisionMode::Advanced,
        )
        .expect("an Advanced stretch reaches the walls");
        assert!((basic.length - 582.0).abs() < 1e-6);
        assert_eq!(advanced.length, 4000.0, "the walls are the only limit");
    }

    #[test]
    fn extending_a_locked_dimension_or_the_thickness_is_rejected() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panels = cabinet_with_gap();
        panels[1].locks.length = true;
        assert!(
            extend_to_limit(&panels[1], 1, &panels, &room, Axis::X, CollisionMode::Basic).is_none(),
            "a locked dimension does not stretch"
        );
        panels[1].locks.length = false;
        panels[1].locks.thickness = false;
        assert!(
            extend_to_limit(&panels[1], 1, &panels, &room, Axis::Z, CollisionMode::Basic).is_none(),
            "the thickness never stretches, even unlocked"
        );
    }

    #[test]
    fn a_panel_that_already_reaches_its_limits_changes_nothing() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        // The cabinet's shelf already spans the opening.
        let panels = cabinet();
        assert!(
            extend_to_limit(&panels[1], 1, &panels, &room, Axis::X, CollisionMode::Basic).is_none()
        );
    }

    #[test]
    fn the_extend_axis_lies_in_the_main_plane_of_the_view() {
        let (right, up) = (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        // Front looks along Y: the shelf's length (X) is in the main plane and
        // its width runs into the screen.
        let shelf = shelf(1300.0);
        assert_eq!(extend_axis(&shelf, View::Front, right, up), Some(Axis::X));
        // The side panel's length runs up Z and its width along Y, so Front
        // stretches its height and Top its width.
        let side = side_panel(1000.0);
        assert_eq!(extend_axis(&side, View::Front, right, up), Some(Axis::Z));
        assert_eq!(
            extend_axis(&side, View::Top, right, up),
            Some(Axis::Y),
            "in Top the depth is Z, so the width is the side in the main plane"
        );
    }

    #[test]
    fn the_longer_side_wins_when_both_lie_in_the_main_plane() {
        let mut panel = Panel::new(Vec3::new(2000.0, 1500.0, 500.0), Orientation::LengthAlongX);
        panel.length = 400.0;
        panel.width = 700.0;
        let (right, up) = (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(extend_axis(&panel, View::Top, right, up), Some(Axis::Y));
        panel.locks.width = true;
        assert_eq!(
            extend_axis(&panel, View::Top, right, up),
            Some(Axis::X),
            "a locked long side falls back to the short one"
        );
    }

    #[test]
    fn a_panel_whose_only_free_side_runs_into_the_screen_does_not_stretch() {
        let mut side = side_panel(1000.0);
        side.locks.length = true;
        let (right, up) = (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(extend_axis(&side, View::Front, right, up), None);
    }
    // --- group movement and stretch -------------------------------------

    /// A cabinet: two 18 mm side panels (thickness along X) with a shelf
    /// spanning the clear opening between them. Group X extent is 618 mm.
    fn cabinet() -> Vec<Panel> {
        vec![side_panel(1000.0), shelf(1300.0), side_panel(1600.0)]
    }

    fn side_panel(x: f64) -> Panel {
        let mut panel = Panel::new(
            Vec3::new(x, 1500.0, 350.0),
            Orientation::LengthAlongZWidthAlongY,
        );
        panel.length = 700.0;
        panel.width = 500.0;
        panel.thickness = 18.0;
        panel
    }

    fn shelf(center_x: f64) -> Panel {
        let mut panel = Panel::new(
            Vec3::new(center_x, 1500.0, 650.0),
            Orientation::LengthAlongX,
        );
        panel.length = 582.0;
        panel.width = 500.0;
        panel.thickness = 18.0;
        panel
    }

    fn anchors(panels: &[Panel]) -> Vec<(usize, Panel)> {
        panels
            .iter()
            .cloned()
            .enumerate()
            .collect::<Vec<(usize, Panel)>>()
    }

    #[test]
    fn a_group_moves_every_member_by_one_delta() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panels = cabinet();
        let anchors = anchors(&panels);
        let moved = move_selection(
            &anchors,
            &panels,
            &room,
            Vec3::new(50.0, 0.0, 0.0),
            CollisionMode::Basic,
            false,
        );
        assert_eq!(moved.len(), 3);
        for (index, panel) in &moved {
            assert_eq!(panel.position.x, panels[*index].position.x + 50.0);
        }
    }

    #[test]
    fn a_rigid_move_stops_every_member_at_the_first_neighbour() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panels = cabinet();
        let blocker = side_panel(1709.0); // its min face is at x = 1700
        panels.push(blocker);
        let anchors = anchors(&panels[..3]);
        let moved = move_selection(
            &anchors,
            &panels,
            &room,
            Vec3::new(200.0, 0.0, 0.0),
            CollisionMode::Basic,
            false,
        );
        // The right side's max face is at 1609, so the body may travel 91 mm.
        let right = &moved[2].1;
        assert!((right.aabb().max.x - 1700.0).abs() < 1e-6);
        assert_eq!(
            moved[0].1.position.x - panels[0].position.x,
            moved[2].1.position.x - panels[2].position.x,
            "every member moves by the same delta"
        );
    }

    #[test]
    fn stretching_a_cabinet_lengthens_the_shelf_and_keeps_the_sides_thickness() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panels = cabinet();
        let anchors = anchors(&panels);
        let changes = resize_group(
            &anchors,
            &panels,
            &room,
            Axis::X,
            1.0,
            2227.0, // 991 + 2 * 618: double the group extent
            CollisionMode::Basic,
            false,
        )
        .expect("the shelf stretches");

        let by_index = |index: usize| {
            changes
                .iter()
                .find(|(i, _)| *i == index)
                .map(|(_, panel)| panel.clone())
                .unwrap_or_else(|| panels[index].clone())
        };
        let left = by_index(0);
        let shelf = by_index(1);
        let right = by_index(2);

        let near = |value: f64, expected: f64| (value - expected).abs() < 1e-6;
        assert!(
            near(left.position.x, 1000.0),
            "the fixed side does not move"
        );
        assert!(near(left.thickness, 18.0));
        assert!(
            near(shelf.length, 1200.0),
            "the shelf takes the whole growth"
        );
        assert!(near(shelf.aabb().min.x, 1009.0));
        assert!(near(shelf.aabb().max.x, 2209.0));
        assert!(near(right.thickness, 18.0), "a fixed member does not scale");
        assert!(near(right.aabb().min.x, 2209.0));
        assert!(near(right.aabb().max.x, 2227.0));
    }

    #[test]
    fn a_group_stretch_keeps_the_opposite_side_fixed() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panels = cabinet();
        let anchors = anchors(&panels);
        let changes = resize_group(
            &anchors,
            &panels,
            &room,
            Axis::X,
            -1.0,
            373.0, // 991 - 618
            CollisionMode::Basic,
            false,
        )
        .expect("the shelf stretches the other way");

        let by_index = |index: usize| {
            changes
                .iter()
                .find(|(i, _)| *i == index)
                .map(|(_, panel)| panel.clone())
                .unwrap_or_else(|| panels[index].clone())
        };
        let near = |value: f64, expected: f64| (value - expected).abs() < 1e-6;
        assert!(near(by_index(2).position.x, 1600.0), "the fixed side stays");
        assert!(near(by_index(1).length, 1200.0));
        assert!(near(by_index(1).aabb().min.x, 391.0));
        assert!(near(by_index(1).aabb().max.x, 1591.0));
        assert!(near(by_index(0).aabb().min.x, 373.0));
        assert!(near(by_index(0).aabb().max.x, 391.0));
    }

    #[test]
    fn a_group_stretch_stops_at_a_neighbour_in_basic_mode() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panels = cabinet();
        panels.push(side_panel(2509.0)); // its min face is at x = 2500
        let anchors = anchors(&panels[..3]);
        let changes = resize_group(
            &anchors,
            &panels,
            &room,
            Axis::X,
            1.0,
            3000.0,
            CollisionMode::Basic,
            false,
        )
        .expect("a clamped stretch still applies");

        let right = changes
            .iter()
            .find(|(index, _)| *index == 2)
            .map(|(_, panel)| panel)
            .expect("the right side moved");
        assert!(
            right.aabb().max.x <= 2500.0 + 1e-6,
            "the group stops at the neighbour, got {}",
            right.aabb().max.x
        );
    }

    #[test]
    fn a_locked_member_keeps_its_size_when_the_group_stretches() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let mut panels = cabinet();
        // Two half-width shelves: the left one locked, the right one free.
        let mut locked = shelf(1154.5);
        locked.length = 291.0;
        locked.position.z = 400.0;
        locked.locks.length = true;
        let mut unlocked = shelf(1445.5);
        unlocked.length = 291.0;
        panels[1] = locked.clone();
        panels.insert(2, unlocked);

        let anchors = anchors(&panels);
        let changes = resize_group(
            &anchors,
            &panels,
            &room,
            Axis::X,
            1.0,
            2227.0,
            CollisionMode::Basic,
            false,
        )
        .expect("the unlocked shelf stretches");

        let locked = changes
            .iter()
            .find(|(index, _)| *index == 1)
            .map(|(_, panel)| panel.clone())
            .unwrap_or_else(|| panels[1].clone());
        assert!(
            (locked.length - 291.0).abs() < 1e-6,
            "a locked length never scales"
        );
        let unlocked = changes
            .iter()
            .find(|(index, _)| *index == 2)
            .map(|(_, panel)| panel)
            .expect("the unlocked shelf stretches");
        assert!(
            (unlocked.length - 909.0).abs() < 1e-6,
            "the free span takes the whole growth, got {}",
            unlocked.length
        );
    }

    #[test]
    fn a_group_without_a_stretchable_member_cannot_stretch() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panels = vec![side_panel(1000.0), side_panel(1600.0)];
        let anchors = anchors(&panels);
        assert!(resize_group(
            &anchors,
            &panels,
            &room,
            Axis::X,
            1.0,
            2227.0,
            CollisionMode::Basic,
            false,
        )
        .is_none());
    }

    #[test]
    fn a_group_stretch_cannot_shrink_below_its_fixed_thickness() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let panels = cabinet();
        let anchors = anchors(&panels);
        // 30 mm is smaller than the two 18 mm sides.
        assert!(resize_group(
            &anchors,
            &panels,
            &room,
            Axis::X,
            1.0,
            991.0 + 30.0,
            CollisionMode::Basic,
            false,
        )
        .is_none());
    }
}
