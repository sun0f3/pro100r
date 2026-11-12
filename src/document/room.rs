use crate::geometry::{Aabb, Vec3};

/// The room: a finite axis-aligned box occupying
/// `[0, width] × [0, depth] × [0, height]`, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
}

impl Room {
    pub const MIN_DIMENSION: f64 = 100.0;
    pub const MAX_DIMENSION: f64 = 20000.0;

    /// Validates every dimension: a whole number of millimetres within
    /// `MIN_DIMENSION..=MAX_DIMENSION`.
    pub fn new(width: f64, depth: f64, height: f64) -> Result<Room, RoomError> {
        for value in [width, depth, height] {
            if value < Self::MIN_DIMENSION {
                return Err(RoomError::TooSmall { value });
            }
            if value > Self::MAX_DIMENSION {
                return Err(RoomError::TooLarge { value });
            }
            if value.fract().abs() > 1e-6 {
                return Err(RoomError::NotAWholeMillimetre { value });
            }
        }
        Ok(Room {
            width,
            depth,
            height,
        })
    }

    /// The room's box, spanning the origin to the dimensions.
    pub fn bounds(&self) -> Aabb {
        Aabb::new(Vec3::ZERO, Vec3::new(self.width, self.depth, self.height))
    }
}

/// Why a set of room dimensions was rejected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RoomError {
    TooSmall { value: f64 },
    TooLarge { value: f64 },
    NotAWholeMillimetre { value: f64 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_accepts_the_minimum_dimension() {
        assert!(Room::new(100.0, 100.0, 100.0).is_ok());
    }

    #[test]
    fn room_accepts_the_maximum_dimension() {
        assert!(Room::new(20000.0, 20000.0, 20000.0).is_ok());
    }

    #[test]
    fn room_rejects_dimensions_below_the_minimum() {
        assert!(matches!(
            Room::new(99.0, 100.0, 100.0),
            Err(RoomError::TooSmall { .. })
        ));
    }

    #[test]
    fn room_rejects_dimensions_above_the_maximum() {
        assert!(matches!(
            Room::new(20001.0, 100.0, 100.0),
            Err(RoomError::TooLarge { .. })
        ));
    }

    #[test]
    fn room_rejects_a_dimension_that_is_not_a_whole_millimetre() {
        // The spec requires 1 mm increments.
        assert!(matches!(
            Room::new(100.5, 100.0, 100.0),
            Err(RoomError::NotAWholeMillimetre { .. })
        ));
    }

    #[test]
    fn room_accepts_whole_millimetre_dimensions() {
        assert!(Room::new(4000.0, 3000.0, 2500.0).is_ok());
        assert!(Room::new(4000.5 - 0.5, 3000.0, 2500.0).is_ok());
    }

    #[test]
    fn room_bounds_span_the_origin_to_the_dimensions() {
        let room = Room::new(4000.0, 3000.0, 2500.0).unwrap();
        let b = room.bounds();
        assert_eq!(b.min, Vec3::new(0.0, 0.0, 0.0));
        assert_eq!(b.max, Vec3::new(4000.0, 3000.0, 2500.0));
    }
}
