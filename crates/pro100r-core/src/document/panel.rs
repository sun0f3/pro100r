use crate::document::axis::Axis;
use crate::document::group::GroupId;
use crate::geometry::{Aabb, Vec3};

/// The sheet material a panel is made from. Does not affect rendering;
/// `Panel::color` does.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "PascalCase")]
pub enum Material {
    Chipboard,
    Mdf,
}

impl Material {
    /// The material's name as the interface writes it.
    pub fn label(self) -> &'static str {
        match self {
            Material::Chipboard => "Chipboard",
            Material::Mdf => "MDF",
        }
    }
}

/// The panel's orientation relative to the room: the room axis the material
/// texture (and therefore the panel's `length`) runs along, plus which of
/// the other two axes carries the width.
///
/// Mapping — the single source of truth for `size_along`, `aabb`,
/// `axis_for_length`, `axis_for_width`, and `axis_for_thickness`:
///
/// | Orientation              | length along | width along | thickness along |
/// |--------------------------|--------------|-------------|-----------------|
/// | `LengthAlongX`           | X            | Y           | Z               |
/// | `LengthAlongY`           | Y            | X           | Z               |
/// | `LengthAlongZ`           | Z            | X           | Y               |
/// | `LengthAlongYWidthAlongZ`| Y            | Z           | X               |
/// | `LengthAlongZWidthAlongY`| Z            | Y           | X               |
///
/// The last two variants complete the rotation space so a panel can lie
/// parallel to ANY room surface: placing a panel on the left/right walls
/// requires its thickness to run along X, which the first three variants
/// cannot express.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum Orientation {
    LengthAlongX,
    LengthAlongY,
    LengthAlongZ,
    LengthAlongYWidthAlongZ,
    LengthAlongZWidthAlongY,
}

/// One independent lock per panel dimension. A locked dimension cannot be
/// resized at all. Locks are persisted with the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DimensionLocks {
    pub length: bool,
    pub width: bool,
    pub thickness: bool,
}

impl DimensionLocks {
    /// The locks of a new panel: only thickness is locked.
    pub fn default_new() -> Self {
        Self {
            length: false,
            width: false,
            thickness: true,
        }
    }
}

/// Why a dimension change was rejected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DimensionError {
    NotPositive { value: f64 },
    Locked { dimension: &'static str },
}

/// A sheet piece of chipboard or MDF: the primary domain entity.
///
/// **`position` is the panel's CENTER**, in millimetres, in room coordinates —
/// not its min corner. `aabb()` converts to the corner representation.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// The panel's center in room coordinates, in millimetres.
    pub position: Vec3,
    /// Length runs along the material texture.
    pub length: f64,
    /// Width runs across the material texture.
    pub width: f64,
    pub thickness: f64,
    pub orientation: Orientation,
    pub material: Material,
    pub color: [u8; 3],
    /// Built-in decor: `0` flat, `1` wood (see [`crate::decor`]).
    pub decor: u8,
    pub name: Option<String>,
    pub locks: DimensionLocks,
    /// The group the panel belongs to, if any. Membership is part of the
    /// panel so complete-panel undo snapshots restore it for free.
    pub group: Option<GroupId>,
}

/// The default furniture color: a warm light wood tone.
const DEFAULT_COLOR: [u8; 3] = [0xd2, 0xb4, 0x8c];

impl Panel {
    /// A standard new panel: 600 × 400 × 16 mm, only thickness locked,
    /// chipboard, default furniture color, no name. `position` is the CENTER.
    pub fn new(position: Vec3, orientation: Orientation) -> Panel {
        Panel {
            position,
            length: 600.0,
            width: 400.0,
            thickness: 16.0,
            orientation,
            material: Material::Chipboard,
            color: DEFAULT_COLOR,
            decor: crate::decor::FLAT,
            name: None,
            locks: DimensionLocks::default_new(),
            group: None,
        }
    }

    /// A descriptive name for a panel the user has not named, e.g. `"Panel 1"`.
    /// The panel's stored `name` stays `None` until the user types one.
    pub fn generated_name(&self, index: usize) -> String {
        format!("Panel {}", index + 1)
    }

    /// The panel's size along room X, Y, Z, derived from the orientation
    /// mapping documented on `Orientation`.
    pub fn size_along(&self) -> (f64, f64, f64) {
        match self.orientation {
            Orientation::LengthAlongX => (self.length, self.width, self.thickness),
            Orientation::LengthAlongY => (self.width, self.length, self.thickness),
            Orientation::LengthAlongZ => (self.width, self.thickness, self.length),
            Orientation::LengthAlongYWidthAlongZ => (self.thickness, self.length, self.width),
            Orientation::LengthAlongZWidthAlongY => (self.thickness, self.width, self.length),
        }
    }

    /// The panel's box, built from its CENTER position and its oriented size.
    pub fn aabb(&self) -> Aabb {
        let (sx, sy, sz) = self.size_along();
        Aabb::from_center_size(self.position, Vec3::new(sx, sy, sz))
    }

    /// The room axis the panel's length runs along.
    pub fn axis_for_length(&self) -> Axis {
        match self.orientation {
            Orientation::LengthAlongX => Axis::X,
            Orientation::LengthAlongY | Orientation::LengthAlongYWidthAlongZ => Axis::Y,
            Orientation::LengthAlongZ | Orientation::LengthAlongZWidthAlongY => Axis::Z,
        }
    }

    /// The room axis the panel's width runs along.
    pub fn axis_for_width(&self) -> Axis {
        match self.orientation {
            Orientation::LengthAlongX => Axis::Y,
            Orientation::LengthAlongY => Axis::X,
            Orientation::LengthAlongZ => Axis::X,
            Orientation::LengthAlongYWidthAlongZ => Axis::Z,
            Orientation::LengthAlongZWidthAlongY => Axis::Y,
        }
    }

    /// Whether this panel's size can grow along `axis`, i.e. the dimension
    /// running along that axis is Length or Width and its lock is off.
    /// Thickness never stretches, and a group stretch uses exactly this rule
    /// to decide which members lengthen and which merely move.
    pub fn is_stretchable_along(&self, axis: Axis) -> bool {
        if self.axis_for_length() == axis {
            !self.locks.length
        } else if self.axis_for_width() == axis {
            !self.locks.width
        } else {
            false
        }
    }

    /// The room axis the panel's thickness runs along.
    pub fn axis_for_thickness(&self) -> Axis {
        match self.orientation {
            Orientation::LengthAlongX | Orientation::LengthAlongY => Axis::Z,
            Orientation::LengthAlongZ => Axis::Y,
            Orientation::LengthAlongYWidthAlongZ | Orientation::LengthAlongZWidthAlongY => Axis::X,
        }
    }

    /// Sets the length; rejects non-positive values and a locked dimension,
    /// leaving the value unchanged on error.
    pub fn set_length(&mut self, value: f64) -> Result<(), DimensionError> {
        if self.locks.length {
            return Err(DimensionError::Locked {
                dimension: "length",
            });
        }
        Self::validate_positive(value)?;
        self.length = value;
        Ok(())
    }

    /// Sets the width; rejects non-positive values and a locked dimension,
    /// leaving the value unchanged on error.
    pub fn set_width(&mut self, value: f64) -> Result<(), DimensionError> {
        if self.locks.width {
            return Err(DimensionError::Locked { dimension: "width" });
        }
        Self::validate_positive(value)?;
        self.width = value;
        Ok(())
    }

    /// Sets the thickness; rejects non-positive values and a locked dimension,
    /// leaving the value unchanged on error.
    pub fn set_thickness(&mut self, value: f64) -> Result<(), DimensionError> {
        if self.locks.thickness {
            return Err(DimensionError::Locked {
                dimension: "thickness",
            });
        }
        Self::validate_positive(value)?;
        self.thickness = value;
        Ok(())
    }

    fn validate_positive(value: f64) -> Result<(), DimensionError> {
        if value > 0.0 {
            Ok(())
        } else {
            Err(DimensionError::NotPositive { value })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_panel_has_the_standard_size_and_locks() {
        let p = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongX);
        assert_eq!(p.length, 600.0);
        assert_eq!(p.width, 400.0);
        assert_eq!(p.thickness, 16.0);
        assert!(p.locks.thickness, "thickness must be locked by default");
        assert!(!p.locks.length);
        assert!(!p.locks.width);
    }

    #[test]
    fn panel_thickness_cannot_be_set_to_zero() {
        let mut p = Panel::new(Vec3::ZERO, Orientation::LengthAlongX);
        assert!(p.set_thickness(0.0).is_err());
        assert_eq!(
            p.thickness, 16.0,
            "a rejected set must not change the value"
        );
    }

    #[test]
    fn panel_length_cannot_be_set_to_zero() {
        let mut p = Panel::new(Vec3::ZERO, Orientation::LengthAlongX);
        assert!(p.set_length(0.0).is_err());
        assert!(p.set_length(-5.0).is_err());
        assert_eq!(p.length, 600.0);
    }

    #[test]
    fn unlocked_thickness_accepts_any_positive_value() {
        let mut p = Panel::new(Vec3::ZERO, Orientation::LengthAlongX);
        p.locks.thickness = false;
        assert!(p.set_thickness(25.0).is_ok());
        assert_eq!(p.thickness, 25.0);
    }

    #[test]
    fn panel_aabb_uses_orientation_to_place_length_and_width() {
        let p = Panel::new(Vec3::new(1000.0, 500.0, 100.0), Orientation::LengthAlongY);
        let b = p.aabb();
        // length (600) runs along Y, width (400) along X, thickness (16) along Z
        assert_eq!(b.size().x, 400.0);
        assert_eq!(b.size().y, 600.0);
        assert_eq!(b.size().z, 16.0);
    }

    #[test]
    fn rotating_orientation_swaps_the_axes_of_the_panel() {
        // LengthAlongZ: length runs along Z, width along X, thickness along Y.
        let p = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongZ);
        let b = p.aabb();
        assert_eq!(b.size().x, 400.0, "width runs along X");
        assert_eq!(b.size().y, 16.0, "thickness runs along Y");
        assert_eq!(b.size().z, 600.0, "length runs along Z");
    }

    #[test]
    fn length_along_y_puts_width_on_x_and_thickness_on_z() {
        let p = Panel::new(Vec3::new(0.0, 0.0, 0.0), Orientation::LengthAlongY);
        let b = p.aabb();
        assert_eq!(b.size().x, 400.0);
        assert_eq!(b.size().y, 600.0);
        assert_eq!(b.size().z, 16.0);
    }

    #[test]
    fn the_panel_aabb_is_centred_on_its_position() {
        let p = Panel::new(Vec3::new(1000.0, 500.0, 100.0), Orientation::LengthAlongX);
        let b = p.aabb();
        assert_eq!(b.center(), Vec3::new(1000.0, 500.0, 100.0));
        assert_eq!(b.min, Vec3::new(700.0, 300.0, 92.0));
        assert_eq!(b.max, Vec3::new(1300.0, 700.0, 108.0));
    }

    #[test]
    fn wall_orientations_put_the_thickness_along_x() {
        // The two wall orientations complete the rotation space so a panel
        // can lie parallel to the left/right room walls: thickness along X.
        for orientation in [
            Orientation::LengthAlongYWidthAlongZ,
            Orientation::LengthAlongZWidthAlongY,
        ] {
            let p = Panel::new(Vec3::new(0.0, 0.0, 0.0), orientation);
            assert_eq!(p.axis_for_thickness(), Axis::X, "{orientation:?}");
            assert_eq!(p.aabb().size().x, 16.0, "{orientation:?}");
        }
    }

    #[test]
    fn a_new_panel_has_no_group() {
        let p = Panel::new(Vec3::ZERO, Orientation::LengthAlongX);
        assert_eq!(p.group, None);
    }

    #[test]
    fn only_unlocked_length_and_width_stretch() {
        let mut p = Panel::new(Vec3::ZERO, Orientation::LengthAlongX);
        assert!(p.is_stretchable_along(Axis::X), "length runs along X");
        assert!(p.is_stretchable_along(Axis::Y), "width runs along Y");
        assert!(
            !p.is_stretchable_along(Axis::Z),
            "thickness never stretches"
        );

        p.locks.length = true;
        assert!(!p.is_stretchable_along(Axis::X));
        p.locks.width = true;
        assert!(!p.is_stretchable_along(Axis::Y));
    }
}
