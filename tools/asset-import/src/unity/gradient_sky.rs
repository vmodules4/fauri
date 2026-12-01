//! A gradient skybox baked into a cube map: the colour is a ramp texture sampled at
//! `u = dot(direction, axis) * 0.5 + 0.5`, the axis tilted by a pitch and turned by a yaw (both
//! in half turns), plus an optional dither of `0.01 * hash(direction)` against banding - the
//! skybox shader's math, run once per cube texel. The ramp is filtered as Unity's import
//! settings say (point or bilinear, sRGB or linear data), in linear space, then written as
//! sRGB. Output: six square faces stacked vertically (+X, -X, +Y, -Y, +Z, -Z), as
//! `eng-graphics-core` reads skies.

use std::f32::consts::PI;
use std::path::Path;

use image::{Rgb, RgbImage, RgbaImage};

use super::material::{UnityMaterial, srgb_to_linear};
use super::project::Project;
use crate::config_unity::GradientSky;

pub fn bake(project: &Project, material: &UnityMaterial, sky: &GradientSky, target: &Path) -> Result<(), String> {
    let slot = material.texture(&sky.ramp).ok_or_else(|| format!("{}: no ramp texture {}", material.name, sky.ramp))?;
    let ramp_path = project.path(slot.guid.as_deref().unwrap()).ok_or("ramp texture not in the project")?.to_owned();
    let importer = project.meta(&ramp_path)?.get("TextureImporter").cloned().unwrap_or(super::yaml::Value::Null);
    let linear_data = importer.get("sRGBTexture").and_then(|v| v.i64()) == Some(0);
    let point = importer.path("textureSettings.filterMode").and_then(|v| v.i64()) == Some(0);
    let ramp = image::open(project.abs(&ramp_path)).map_err(|error| format!("{ramp_path}: {error}"))?.to_rgba8();
    let yaw = material.float(&sky.yaw, 0.0) * PI;
    let pitch = material.float(&sky.pitch, 0.0) * PI;
    let axis = [pitch.sin() * yaw.sin(), pitch.cos(), pitch.sin() * yaw.cos()];
    let dither = sky.dither.as_ref().map_or(0.0, |name| material.float(name, 1.0)) * 0.01;

    let face = sky.face;
    let mut strip = RgbImage::new(face, face * 6);
    for index in 0..6u32 {
        for y in 0..face {
            for x in 0..face {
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
                // Bevy direction -> Unity direction.
                let dir = [d[0] / length, d[1] / length, -d[2] / length];
                let t = (dir[0] * axis[0] + dir[1] * axis[1] + dir[2] * axis[2]) * 0.5 + 0.5;
                let color = sample(&ramp, t, linear_data, point);
                let hash = ((dir[0] * 12.9898 + dir[1] * 78.233 + dir[2] * 45.164).sin() * 43758.547).rem_euclid(1.0);
                strip.put_pixel(x, index * face + y, Rgb(color.map(|c| encode(c + dither * hash))));
            }
        }
    }
    std::fs::create_dir_all(target.parent().unwrap()).map_err(|error| error.to_string())?;
    strip.save(target).map_err(|error| error.to_string())
}

/// The ramp at `u` (clamped), row in the middle, in linear colour.
fn sample(ramp: &RgbaImage, u: f32, linear_data: bool, point: bool) -> [f32; 3] {
    let (w, h) = (ramp.width(), ramp.height());
    let row = h / 2;
    let texel = |x: i64| {
        let p = ramp.get_pixel(x.clamp(0, w as i64 - 1) as u32, row);
        [0, 1, 2].map(|i| if linear_data { p[i] as f32 / 255.0 } else { srgb_to_linear(p[i] as f32 / 255.0) })
    };
    let x = u.clamp(0.0, 1.0) * w as f32 - 0.5;
    if point {
        return texel((x + 0.5).floor() as i64);
    }
    let x0 = x.floor();
    let (a, b, t) = (texel(x0 as i64), texel(x0 as i64 + 1), x - x0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

fn encode(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let srgb = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (srgb * 255.0).round() as u8
}
