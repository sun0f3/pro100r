use crate::geometry::Vec3;

/// An axis-aligned bounding box. `min` and `max` are the box's lower and
/// upper corners, NOT a center and a size.
///
/// A panel's `position` is its center; `Aabb::from_center_size` converts
/// between the two representations. Limit arithmetic is done on corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    /// The box with the given center and full size along each axis.
    pub fn from_center_size(center: Vec3, size: Vec3) -> Self {
        let half = size * 0.5;
        Self {
            min: center - half,
            max: center + half,
        }
    }

    /// The full size along each axis.
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }

    /// The center of the box.
    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// True when the two boxes share interior volume.
    /// Touching at a face, edge, or corner is NOT an overlap.
    pub fn overlaps(&self, other: &Aabb) -> bool {
        self.min.x < other.max.x
            && other.min.x < self.max.x
            && self.min.y < other.max.y
            && other.min.y < self.max.y
            && self.min.z < other.max.z
            && other.min.z < self.max.z
    }

    /// True when `other` lies entirely within this box. Inclusive of the boundary:
    /// a panel flush with the wall counts as contained.
    pub fn contains(&self, other: &Aabb) -> bool {
        self.min.x <= other.min.x
            && other.max.x <= self.max.x
            && self.min.y <= other.min.y
            && other.max.y <= self.max.y
            && self.min.z <= other.min.z
            && other.max.z <= self.max.z
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn touching_boxes_do_not_overlap() {
        let a = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));
        let b = Aabb::new(Vec3::new(10.0, 0.0, 0.0), Vec3::new(20.0, 10.0, 10.0));
        assert!(
            !a.overlaps(&b),
            "touching panels must not count as overlapping"
        );
    }

    #[test]
    fn partially_overlapping_boxes_overlap() {
        let a = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));
        let b = Aabb::new(Vec3::new(9.0, 0.0, 0.0), Vec3::new(19.0, 10.0, 10.0));
        assert!(a.overlaps(&b));
    }

    #[test]
    fn a_box_fully_inside_another_overlaps() {
        let outer = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 10.0));
        let inner = Aabb::new(Vec3::new(2.0, 2.0, 2.0), Vec3::new(4.0, 4.0, 4.0));
        assert!(outer.overlaps(&inner));
    }

    #[test]
    fn containment_is_inclusive_of_the_boundary() {
        // Review Focus #1: a panel flush with the room wall is inside the room.
        let room = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4000.0, 3000.0, 2500.0));
        let flush = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
        assert!(
            room.contains(&flush),
            "a panel flush with the wall is inside the room"
        );
    }

    #[test]
    fn a_box_extending_past_the_boundary_is_not_contained() {
        let room = Aabb::new(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4000.0, 3000.0, 2500.0));
        let outside = Aabb::new(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(600.0, 400.0, 16.0));
        assert!(!room.contains(&outside));
    }
}
