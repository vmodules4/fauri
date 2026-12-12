//! A flat, unlit fill that writes depth (what the edge lines are depth-tested against), clipped
//! to the material's [`DiscMask`]. Where the mask cuts a surface, the cut can be lined in a
//! colour of its own, a fixed number of pixels wide (an edge a depth or normal buffer edge
//! detector would find there: the cut surface stands in front of what is behind it).

use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{AsBindGroup, AsBindGroupShaderType, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::render::texture::GpuImage;
use bevy::shader::ShaderRef;
use eng_graphics_native::{Blend, Cull, CustomState, NO_TEXTURES, NativeMaterialDesc, NativeShader, std140};

use crate::mask::DiscMask;

pub(crate) const SHADER: &str = "embedded://eng_graphics_edges/shaders/fill.wgsl";
pub(crate) const NATIVE: &str = concat!(include_str!("shaders/native/fill.wgsl"), include_str!("shaders/native/fill_vertex.wgsl"));
pub(crate) const NATIVE_SKINNED: &str = concat!(include_str!("shaders/native/fill.wgsl"), include_str!("shaders/native/fill_vertex_skinned.wgsl"));

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[uniform(0, FillUniform)]
pub struct FillMaterial {
    /// Linear.
    pub color: LinearRgba,
    /// The line along the mask's cut (linear); `cut_width_px` 0 draws none.
    pub cut_color: LinearRgba,
    /// At `reference_height`, scaled with the render target's height like the edge lines.
    pub cut_width_px: f32,
    pub reference_height: f32,
    pub mask: DiscMask,
}

impl Default for FillMaterial {
    fn default() -> Self {
        Self { color: LinearRgba::BLACK, cut_color: LinearRgba::WHITE, cut_width_px: 0.0, reference_height: 1080.0, mask: DiscMask::default() }
    }
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct FillUniform {
    pub color: Vec4,
    pub cut_color: Vec4,
    /// Cut width, reference height, unused, unused.
    pub cut: Vec4,
    pub mask_disc: Vec4,
    pub mask_shape: Vec4,
    pub mask_second: Vec4,
    pub mask_sphere: Vec4,
}

impl FillMaterial {
    pub fn uniform(&self) -> FillUniform {
        let [mask_disc, mask_shape, mask_second, mask_sphere] = self.mask.uniform();
        FillUniform {
            color: self.color.to_vec4(),
            cut_color: self.cut_color.to_vec4(),
            cut: Vec4::new(self.cut_width_px, self.reference_height, 0.0, 0.0),
            mask_disc,
            mask_shape,
            mask_second,
            mask_sphere,
        }
    }
}

impl AsBindGroupShaderType<FillUniform> for FillMaterial {
    fn as_bind_group_shader_type(&self, _: &RenderAssets<GpuImage>) -> FillUniform {
        self.uniform()
    }
}

impl Material for FillMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    /// A depth prepass would hold the surface the mask cuts away.
    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        let mut attributes = vec![Mesh::ATTRIBUTE_POSITION.at_shader_location(0)];
        attributes.extend(crate::skinning_attributes(layout));
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        Ok(())
    }
}

/// The native port for unskinned meshes, or for skinned ones.
pub(crate) fn native(skinned: bool) -> NativeMaterialDesc<FillMaterial> {
    NativeMaterialDesc {
        shader: NativeShader::Text(if skinned { NATIVE_SKINNED } else { NATIVE }),
        skinned,
        uniform: |material| std140(&material.uniform()),
        textures: |_| NO_TEXTURES,
        state: |_| CustomState { blend: Blend::Opaque, cull: Cull::Back, depth_write: true, color_write: true, order: 0.0 },
    }
}
