//! Built-in panel decors. The only non-flat decor in P4 is wood: a procedural,
//! seamless sRGB texture whose grain runs along U (the panel's length).
//!
//! The same bytes feed the GPU texture and the PropertyManager preview, so the
//! palette tile and the 3D panel cannot drift apart. The generator is
//! deterministic and periodic: all frequencies are integers over 0..1.

use crate::geometry::Vec3;

/// The flat (untextured) decor: the panel's colour alone.
pub const FLAT: u8 = 0;
/// The procedural wood decor.
pub const WOOD: u8 = 1;

/// One texture tile in millimetres: U along the panel's length, V across it.
pub const TILE_MM: [f32; 2] = [1200.0, 600.0];

/// The base texture side, in pixels; mips go down to 1 x 1.
pub const TEXTURE_SIZE: u32 = 256;

/// The wood texture at the standard size, RGBA8 in sRGB.
pub fn wood_texture() -> Vec<u8> {
    wood_texture_at(TEXTURE_SIZE)
}

/// The wood texture at any power-of-two side, for previews.
pub fn wood_texture_at(size: u32) -> Vec<u8> {
    assert!(size > 0, "a texture needs at least one pixel");
    let size = size as usize;
    let mut data = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            data.extend_from_slice(&wood_pixel(x as f64 / size as f64, y as f64 / size as f64));
        }
    }
    data
}

/// The wood texture plus its mip chain, largest first.
pub fn wood_mip_chain() -> Vec<(u32, Vec<u8>)> {
    let mut levels = vec![(TEXTURE_SIZE, wood_texture())];
    let mut size = TEXTURE_SIZE;
    while size > 1 {
        let previous = &levels.last().expect("a base level").1;
        let half = size / 2;
        let mut data = Vec::with_capacity((half * half * 4) as usize);
        for y in 0..half {
            for x in 0..half {
                let mut sum = [0u32; 4];
                for dy in 0..2 {
                    for dx in 0..2 {
                        let index = (((y * 2 + dy) * size + (x * 2 + dx)) * 4) as usize;
                        for channel in 0..4 {
                            sum[channel] += u32::from(previous[index + channel]);
                        }
                    }
                }
                for channel in sum {
                    data.push((channel / 4) as u8);
                }
            }
        }
        levels.push((half, data));
        size = half;
    }
    levels
}

/// The UV of a panel-local point on a face whose normal lies along
/// `normal_axis`. Large faces use length × width; the two side faces use
/// length × thickness; the two end faces use width × thickness, as the spec
/// requires. The returned coordinates are in `tile_mm` units.
pub fn panel_uv(
    local: Vec3,
    half: Vec3,
    length_axis: usize,
    width_axis: usize,
    normal_axis: usize,
) -> [f64; 2] {
    let thickness_axis = 3 - length_axis - width_axis;
    let (u_axis, v_axis) = if normal_axis == length_axis {
        (width_axis, thickness_axis)
    } else if normal_axis == width_axis {
        (length_axis, thickness_axis)
    } else {
        (length_axis, width_axis)
    };
    [
        (local.component(u_axis) + half.component(u_axis)) / f64::from(TILE_MM[0]),
        (local.component(v_axis) + half.component(v_axis)) / f64::from(TILE_MM[1]),
    ]
}

fn wood_pixel(u: f64, v: f64) -> [u8; 4] {
    let tau = std::f64::consts::TAU;
    // The ring phase warps slowly along the grain, so the stripes are not
    // perfectly straight; every term is periodic over 0..1.
    let warp = 0.10 * (tau * 2.0 * u).sin() + 0.05 * (tau * 5.0 * u + 0.4).sin();
    let ring = 0.5 + 0.5 * (tau * (8.0 * v + warp)).sin();
    let fine = 0.5 + 0.5 * (tau * (36.0 * v + 0.6 * (tau * 3.0 * u).sin())).sin();
    let fibre = 0.5 + 0.5 * (tau * (5.0 * u + 0.7 * (tau * 2.0 * v).sin())).sin();
    let t = 0.55 * ring + 0.25 * fine + 0.20 * fibre;
    let light = [0.94, 0.88, 0.78];
    let dark = [0.70, 0.58, 0.43];
    let channel = |index: usize| {
        let value = light[index] * (1.0 - t) + dark[index] * t;
        (value.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [channel(0), channel(1), channel(2), 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texture_is_opaque_rgba_of_the_expected_size() {
        let texture = wood_texture();
        assert_eq!(texture.len(), (TEXTURE_SIZE * TEXTURE_SIZE * 4) as usize);
        assert!(texture
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn the_texture_wraps_seamlessly() {
        let texture = wood_texture();
        let size = TEXTURE_SIZE as usize;
        let pixel = |x: usize, y: usize| -> [i32; 4] {
            let index = (y * size + x) * 4;
            texture[index..index + 4]
                .try_into()
                .map(|channel: [u8; 4]| channel.map(i32::from))
                .expect("four channels")
        };
        let mut seam = 0i64;
        let mut interior = 0i64;
        for y in 0..size {
            for channel in 0..4 {
                seam += i64::from((pixel(0, y)[channel] - pixel(size - 1, y)[channel]).abs());
                interior += i64::from((pixel(1, y)[channel] - pixel(2, y)[channel]).abs());
            }
        }
        assert!(
            seam <= interior * 3,
            "the wrap seam {seam} should not exceed a few interior steps {interior}"
        );
    }

    #[test]
    fn the_grain_runs_along_u() {
        let texture = wood_texture();
        let size = TEXTURE_SIZE as usize;
        let pixel = |x: usize, y: usize| -> i32 { i32::from(texture[(y * size + x) * 4]) };
        let mut along_u = 0i64;
        let mut along_v = 0i64;
        for y in 0..size - 1 {
            for x in 0..size - 1 {
                along_u += i64::from((pixel(x, y) - pixel(x + 1, y)).abs());
                along_v += i64::from((pixel(x, y) - pixel(x, y + 1)).abs());
            }
        }
        assert!(
            along_u < along_v,
            "grain along U: horizontal steps {along_u} must be smaller than vertical {along_v}"
        );
    }

    #[test]
    fn mips_halve_down_to_one_pixel() {
        let levels = wood_mip_chain();
        assert_eq!(levels.len(), 9, "256, 128, ..., 1");
        assert_eq!(levels[0].0, 256);
        assert_eq!(levels.last().expect("a smallest level").0, 1);
        for (size, data) in levels {
            assert_eq!(data.len(), (size * size * 4) as usize);
        }
    }

    #[test]
    fn a_large_face_maps_u_to_length_and_v_to_width() {
        let half = Vec3::new(500.0, 300.0, 8.0);
        let local = Vec3::new(-250.0, 100.0, 8.0);
        let uv = panel_uv(local, half, 0, 1, 2);
        assert!((uv[0] - 250.0 / 1200.0).abs() < 1e-9);
        assert!((uv[1] - 400.0 / 600.0).abs() < 1e-9);
    }

    #[test]
    fn an_end_face_maps_u_to_width() {
        let half = Vec3::new(500.0, 300.0, 8.0);
        let local = Vec3::new(500.0, 100.0, 4.0);
        let uv = panel_uv(local, half, 0, 1, 0);
        assert!((uv[0] - 400.0 / 1200.0).abs() < 1e-9);
        assert!((uv[1] - 12.0 / 600.0).abs() < 1e-9);
    }

    #[test]
    fn a_side_face_maps_u_to_length() {
        let half = Vec3::new(500.0, 300.0, 8.0);
        let local = Vec3::new(100.0, 300.0, 4.0);
        let uv = panel_uv(local, half, 0, 1, 1);
        assert!((uv[0] - 600.0 / 1200.0).abs() < 1e-9);
        assert!((uv[1] - 12.0 / 600.0).abs() < 1e-9);
    }

    #[test]
    fn rotated_orientations_keep_u_along_length() {
        // Length along Y, width along Z: a large face still uses length x width.
        let half = Vec3::new(300.0, 500.0, 8.0);
        let local = Vec3::new(0.0, 500.0, 8.0);
        let uv = panel_uv(local, half, 1, 2, 0);
        assert!((uv[0] - 1000.0 / 1200.0).abs() < 1e-9);
        assert!((uv[1] - 16.0 / 600.0).abs() < 1e-9);
    }

    #[test]
    fn the_tile_is_the_spec_size() {
        assert_eq!(TILE_MM, [1200.0, 600.0]);
    }
}
