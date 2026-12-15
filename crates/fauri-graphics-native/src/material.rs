//! `StandardMaterial` as the native renderer draws it: the pipeline it needs (blending, culling)
//! and the per-draw constants the shader reads.

use bevy::prelude::*;
use bevy::render::render_resource::Face;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Blend {
    Opaque,
    Mask,
    AlphaToCoverage,
    Blend,
    Premultiplied,
    Add,
    Multiply,
}

impl Blend {
    /// Drawn after the opaque geometry, back to front, without writing depth.
    pub fn translucent(self) -> bool {
        matches!(self, Blend::Blend | Blend::Premultiplied | Blend::Add | Blend::Multiply)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cull {
    Back,
    Front,
    None,
}

/// What a pipeline depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PipelineKey {
    pub blend: Blend,
    pub cull: Cull,
    /// An opaque draw's depth bias, in the depth buffer's units (`StandardMaterial::depth_bias`
    /// as Bevy applies it: positive is nearer); 0 for a translucent one, which sorts by it.
    pub depth_bias: i32,
}

/// Flags in `MaterialParams::emissive.w`.
pub const FLAG_UNLIT: u32 = 1;
pub const FLAG_DOUBLE_SIDED: u32 = 2;
/// The emissive texture is the base colour texture: one sample serves both.
pub const FLAG_EMISSIVE_IS_BASE: u32 = 4;
/// No emissive texture (or no emission): nothing to sample.
pub const FLAG_EMISSIVE_WHITE: u32 = 8;
/// Lit in the vertex shader (`VertexLitMaterials`).
pub const FLAG_VERTEX_LIT: u32 = 16;

/// The material half of the push constants (`standard.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct MaterialParams {
    /// Linear RGBA.
    pub base_color: [f32; 4],
    /// Linear RGB; w holds the `FLAG_*` bits.
    pub emissive: [f32; 4],
    /// metallic, perceptual roughness, reflectance, alpha cutoff.
    pub surface: [f32; 4],
}

/// Per draw: the model matrix, the material and the point lights with highlights on it (128
/// bytes: every Vulkan device has that much).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PushConstants {
    pub model: [[f32; 4]; 4],
    pub material: MaterialParams,
    /// Indices + 1 of up to two point lights (`lights::pick`), 0 for none.
    pub lights: [u32; 4],
}

pub struct MaterialData {
    pub key: PipelineKey,
    pub params: MaterialParams,
    pub base_texture: Option<AssetId<Image>>,
    pub emissive_texture: Option<AssetId<Image>>,
    /// `StandardMaterial::depth_bias`: a translucent draw sorts this much nearer the eyes, as
    /// Bevy's transparent phase does (a larger bias draws later, over the others).
    pub depth_bias: f32,
}

impl MaterialData {
    /// Lit per vertex, where the shader can: lit, one-sided non-metals.
    pub fn vertex_lit(mut self, material: &StandardMaterial) -> Self {
        if !material.unlit && !material.double_sided && material.metallic == 0.0 {
            self.params.emissive[3] += FLAG_VERTEX_LIT as f32;
        }
        self
    }
}

impl From<&StandardMaterial> for MaterialData {
    fn from(material: &StandardMaterial) -> Self {
        let (blend, cutoff) = match material.alpha_mode {
            AlphaMode::Opaque => (Blend::Opaque, 0.0),
            AlphaMode::Mask(cutoff) => (Blend::Mask, cutoff),
            AlphaMode::AlphaToCoverage => (Blend::AlphaToCoverage, 0.0),
            AlphaMode::Blend => (Blend::Blend, 0.0),
            AlphaMode::Premultiplied => (Blend::Premultiplied, 0.0),
            AlphaMode::Add => (Blend::Add, 0.0),
            AlphaMode::Multiply => (Blend::Multiply, 0.0),
        };
        let cull = match material.cull_mode {
            Some(Face::Back) => Cull::Back,
            Some(Face::Front) => Cull::Front,
            None => Cull::None,
        };
        let emissive = material.emissive;
        let emissive_texture = material.emissive_texture.as_ref().map(Handle::id);
        let base_texture = material.base_color_texture.as_ref().map(Handle::id);
        let emits = emissive.red > 0.0 || emissive.green > 0.0 || emissive.blue > 0.0;
        let emissive_flag = match emissive_texture {
            _ if !emits => FLAG_EMISSIVE_WHITE,
            None => FLAG_EMISSIVE_WHITE,
            Some(id) if Some(id) == base_texture => FLAG_EMISSIVE_IS_BASE,
            Some(_) => 0,
        };
        let flags = if material.unlit { FLAG_UNLIT } else { 0 } | if material.double_sided { FLAG_DOUBLE_SIDED } else { 0 } | emissive_flag;
        Self {
            key: PipelineKey { blend, cull, depth_bias: if blend.translucent() { 0 } else { material.depth_bias as i32 } },
            params: MaterialParams {
                base_color: material.base_color.to_linear().to_f32_array(),
                emissive: [emissive.red, emissive.green, emissive.blue, flags as f32],
                surface: [material.metallic, material.perceptual_roughness, material.reflectance, cutoff],
            },
            base_texture,
            emissive_texture,
            depth_bias: material.depth_bias,
        }
    }
}
