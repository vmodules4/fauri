//! Panorama -> cubemap, reproducing a "Cubemap Horizon HSV"-style skybox material: rotation
//! about Y, a vertical offset of the lookup and a saturation change, all taken from the
//! import list ([`Skybox`]). Exposure is left to the renderer (`Skybox::brightness`) so it
//! stays tunable.
//!
//! Output: a vertical strip of 6 square faces in the order +X, -X, +Y, -Y, +Z, -Z, which Bevy
//! reinterprets as a cube texture.

use std::{f32::consts::PI, path::Path};

use image::{Rgb, RgbImage};

use crate::config::Skybox;

pub fn convert(source: &Path, target: &Path, sky: &Skybox) -> Result<(), String> {
    let face = sky.face;
    let panorama = image::open(source).map_err(|error| error.to_string())?.to_rgb8();
    let mut strip = RgbImage::new(face, face * 6);
    let (sin, cos) = sky.rotation_degrees.to_radians().sin_cos();

    for index in 0..6u32 {
        for y in 0..face {
            for x in 0..face {
                // Face-local coordinates in -1..1 (u right, v down), standard cubemap layout.
                let u = (x as f32 + 0.5) / face as f32 * 2.0 - 1.0;
                let v = (y as f32 + 0.5) / face as f32 * 2.0 - 1.0;
                let d = match index {
                    0 => [1.0, -v, -u],
                    1 => [-1.0, -v, u],
                    2 => [u, 1.0, v],
                    3 => [u, -1.0, -v],
                    4 => [u, -v, 1.0],
                    _ => [-u, -v, -1.0],
                };
                let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                // Renderer direction (right-handed) -> Unity direction (left-handed).
                let (dx, dy, dz) = (d[0] / length, d[1] / length, -d[2] / length);
                // The original shader: rotate about Y, then shift the lookup vertically.
                let (rx, rz) = (dx * cos - dz * sin, dx * sin + dz * cos);
                let ry = dy + sky.vertical_offset;
                let norm = (rx * rx + ry * ry + rz * rz).sqrt();
                let longitude = rx.atan2(rz);
                let latitude = (ry / norm).clamp(-1.0, 1.0).asin();
                let px = (longitude / (2.0 * PI) + 0.5) * panorama.width() as f32;
                let py = (0.5 - latitude / PI) * panorama.height() as f32;
                strip.put_pixel(x, index * face + y, saturate(sample(&panorama, px, py), sky.saturation));
            }
        }
    }
    std::fs::create_dir_all(target.parent().unwrap()).map_err(|error| error.to_string())?;
    strip.save(target).map_err(|error| error.to_string())
}

/// Bilinear lookup, wrapping horizontally and clamping vertically.
fn sample(image: &RgbImage, x: f32, y: f32) -> [f32; 3] {
    let (w, h) = (image.width() as i64, image.height() as i64);
    let (fx, fy) = (x - 0.5, y - 0.5);
    let (x0, y0) = (fx.floor() as i64, fy.floor() as i64);
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let texel = |x: i64, y: i64| {
        let pixel = image.get_pixel(x.rem_euclid(w) as u32, y.clamp(0, h - 1) as u32);
        [pixel[0] as f32, pixel[1] as f32, pixel[2] as f32]
    };
    let (a, b, c, d) = (texel(x0, y0), texel(x0 + 1, y0), texel(x0, y0 + 1), texel(x0 + 1, y0 + 1));
    let mut out = [0.0; 3];
    for i in 0..3 {
        let top = a[i] + (b[i] - a[i]) * tx;
        let bottom = c[i] + (d[i] - c[i]) * tx;
        out[i] = top + (bottom - top) * ty;
    }
    out
}

fn saturate(color: [f32; 3], saturation: f32) -> Rgb<u8> {
    let grey = color[0] * 0.299 + color[1] * 0.587 + color[2] * 0.114;
    Rgb(color.map(|channel| (grey + (channel - grey) * saturation).round().clamp(0.0, 255.0) as u8))
}
