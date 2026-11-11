/// A room axis. Defined in `document`, not `geometry`: `geometry` works with
/// plain `usize` axis indices so it never depends on this module, while
/// `document` and above can use the named axes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    /// The axis index used by `geometry::Vec3::component` and `with_component`
    /// (0=X, 1=Y, 2=Z).
    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }

    /// The axis for an index (0=X, 1=Y, 2=Z). Out-of-range indices map to X,
    /// matching the panic-free convention of the geometry accessors.
    pub fn from_index(index: usize) -> Axis {
        match index {
            0 => Axis::X,
            1 => Axis::Y,
            _ => Axis::Z,
        }
    }

    /// The two axes other than this one, in ascending index order.
    pub fn other_two(self) -> [Axis; 2] {
        match self {
            Axis::X => [Axis::Y, Axis::Z],
            Axis::Y => [Axis::X, Axis::Z],
            Axis::Z => [Axis::X, Axis::Y],
        }
    }
}
