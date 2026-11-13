//! Column-major 4×4 matrices for the camera. The UI and picking work in
//! `f64`; the GPU gets `f32` at the boundary.
//!
//! `Mat4` stores columns, as WGSL and wgpu expect: `m[column][row]`.

use crate::geometry::Vec3;

/// A 4×4 column-major matrix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4(pub [[f64; 4]; 4]);

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    /// Column-major product `self * other`.
    pub fn mul(&self, other: &Mat4) -> Mat4 {
        let mut out = [[0.0_f64; 4]; 4];
        for (column, out_column) in out.iter_mut().enumerate() {
            for (row, value) in out_column.iter_mut().enumerate() {
                *value = (0..4).map(|k| self.0[k][row] * other.0[column][k]).sum();
            }
        }
        Mat4(out)
    }

    /// The homogeneous clip-space vector of `point` (before the divide).
    pub fn apply(&self, point: Vec3) -> [f64; 4] {
        let p = [point.x, point.y, point.z, 1.0];
        let mut out = [0.0_f64; 4];
        for (column, value) in p.iter().enumerate() {
            for (result, element) in out.iter_mut().zip(self.0[column]) {
                *result += element * value;
            }
        }
        out
    }

    /// The perspective divide, or `None` when the point is at/behind the eye.
    pub fn project(&self, point: Vec3) -> Option<[f64; 3]> {
        let clip = self.apply(point);
        if clip[3].abs() <= 1e-12 || clip[3] < 0.0 {
            return None;
        }
        Some([clip[0] / clip[3], clip[1] / clip[3], clip[2] / clip[3]])
    }

    /// The matrix in the GPU's precision and column layout.
    pub fn to_f32(&self) -> [[f32; 4]; 4] {
        self.0.map(|column| column.map(|value| value as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identity_keeps_a_point() {
        let m = Mat4::IDENTITY;
        assert_eq!(m.apply(Vec3::new(1.0, 2.0, 3.0)), [1.0, 2.0, 3.0, 1.0]);
    }

    #[test]
    fn multiplication_is_column_major() {
        // A translation in column 3 moves a point by its first three values.
        let mut m = Mat4::IDENTITY;
        m.0[3] = [10.0, 20.0, 30.0, 1.0];
        let p = m.apply(Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(p, [11.0, 22.0, 33.0, 1.0]);
        // Multiplying two translations adds them.
        let composed = m.mul(&m);
        assert_eq!(composed.apply(Vec3::ZERO), [20.0, 40.0, 60.0, 1.0]);
    }
}
