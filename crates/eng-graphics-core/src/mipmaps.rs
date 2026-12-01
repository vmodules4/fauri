//! Mip chains for loaded textures that ask for them. PNG has no mip levels, so a large texture
//! drawn small aliases (shimmering, moire). An image whose sampler filters between mip levels
//! linearly (`mipmap_filter: Linear`, as the Unity importer writes for textures Unity
//! mip-maps) but arrives with one level gets its chain built on load: 2x2 box filter, in
//! linear light for sRGB textures, alpha averaged as stored. A renderer that builds the chains
//! itself on upload (the native one blits them on the GPU) turns this off with
//! [CpuMipChains]: on a headset's CPU the chains of a level's textures cost seconds of load.

use bevy::asset::AssetEvent;
use bevy::image::{ImageFilterMode, ImageSampler};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

/// Builds mip chains for images that ask for them (see the module docs).
pub struct MipmapPlugin;

impl Plugin for MipmapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CpuMipChains>().add_systems(PostUpdate, build_mip_chains);
    }
}

/// Whether [MipmapPlugin] builds the chains (default) or leaves them to the renderer, which
/// then gets textures with one level.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuMipChains(pub bool);

impl Default for CpuMipChains {
    fn default() -> Self {
        Self(true)
    }
}

fn wants_mips(image: &Image) -> bool {
    let trilinear = matches!(&image.sampler, ImageSampler::Descriptor(d) if d.mipmap_filter == ImageFilterMode::Linear);
    let format = image.texture_descriptor.format;
    trilinear
        && image.texture_descriptor.mip_level_count == 1
        && image.texture_descriptor.size.depth_or_array_layers == 1
        && matches!(format, TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm)
        && image.width().max(image.height()) > 1
        && image.data.is_some()
}

fn build_mip_chains(mut events: MessageReader<AssetEvent<Image>>, mut images: ResMut<Assets<Image>>, cpu: Res<CpuMipChains>) {
    if !cpu.0 {
        events.clear();
        return;
    }
    for event in events.read() {
        let AssetEvent::Added { id } = event else { continue };
        let Some(image) = images.get(*id) else { continue };
        if !wants_mips(image) {
            continue;
        }
        let srgb = image.texture_descriptor.format == TextureFormat::Rgba8UnormSrgb;
        let (width, height) = (image.width(), image.height());
        let (data, levels) = mip_chain(image.data.as_ref().unwrap(), width, height, srgb);
        let Some(mut image) = images.get_mut(*id) else { continue };
        image.data = Some(data);
        image.texture_descriptor.mip_level_count = levels;
    }
}

/// The level-0 RGBA8 pixels followed by every smaller level down to 1x1, and the level count.
pub fn mip_chain(base: &[u8], width: u32, height: u32, srgb: bool) -> (Vec<u8>, u32) {
    let decode: Vec<f32> = (0..256).map(|v| if srgb { srgb_to_linear(v as f32 / 255.0) } else { v as f32 / 255.0 }).collect();
    let mut out = base.to_vec();
    let (mut w, mut h) = (width as usize, height as usize);
    let mut level: Vec<u8> = base.to_vec();
    let mut levels = 1;
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = vec![0u8; nw * nh * 4];
        for y in 0..nh {
            for x in 0..nw {
                let (x0, y0) = (x * 2, y * 2);
                let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                for c in 0..4 {
                    let at = |px: usize, py: usize| level[(py * w + px) * 4 + c];
                    let samples = [at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)];
                    let value = if c == 3 {
                        samples.iter().map(|&s| s as f32 / 255.0).sum::<f32>() / 4.0
                    } else {
                        let linear = samples.iter().map(|&s| decode[s as usize]).sum::<f32>() / 4.0;
                        if srgb { linear_to_srgb(linear) } else { linear }
                    };
                    next[(y * nw + x) * 4 + c] = (value * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
        out.extend_from_slice(&next);
        level = next;
        (w, h) = (nw, nh);
        levels += 1;
    }
    (out, levels)
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chain_runs_down_to_one_pixel() {
        let base: Vec<u8> = (0..4 * 2).flat_map(|i| [if i % 2 == 0 { 255 } else { 0 }, 0, 0, 255]).collect();
        let (data, levels) = mip_chain(&base, 4, 2, true);
        assert_eq!(levels, 3); // 4x2, 2x1, 1x1
        assert_eq!(data.len(), (8 + 2 + 1) * 4);
        // Half white, half black in linear light is sRGB 188, not 128.
        assert_eq!(data[8 * 4], 188);
        assert_eq!(data[data.len() - 1], 255);
    }
}
