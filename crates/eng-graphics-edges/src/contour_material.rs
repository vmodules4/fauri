//! A fill with its *contour* drawn on it: a flat colour, and a line of a fixed pixel width where
//! the surface turns edge-on - found per pixel from the interpolated normal, so the line is as
//! smooth and unbroken as the shading (a mesh's silhouette edges zigzag over a smooth body and
//! break up). Each eye of a headset draws its own contour, where the surface ends for that eye,
//! as a screen-space edge pass would. Writes depth, like [`crate::FillMaterial`]; the edge lines
//! still draw creases and boundaries.

use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{AsBindGroup, AsBindGroupShaderType, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::render::texture::GpuImage;
use bevy::shader::ShaderRef;
use eng_graphics_native::{Blend, Cull, CustomState, NO_TEXTURES, NativeMaterialDesc, NativeShader, std140};

pub(crate) const SHADER: &str = "embedded://eng_graphics_edges/shaders/contour.wgsl";
pub(crate) const NATIVE: &str = concat!(include_str!("shaders/native/contour.wgsl"), include_str!("shaders/native/contour_vertex.wgsl"));
pub(crate) const NATIVE_SKINNED: &str = concat!(include_str!("shaders/native/contour.wgsl"), include_str!("shaders/native/contour_vertex_skinned.wgsl"));

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[uniform(0, ContourUniform)]
pub struct ContourMaterial {
    /// The fill (linear).
    pub color: LinearRgba,
    /// The contour line (linear).
    pub line_color: LinearRgba,
    /// The line's width in pixels at `reference_height`, scaled with the render target's height
    /// like the edge lines, never thinner than `min_width_px`.
    pub width_px: f32,
    pub reference_height: f32,
    pub min_width_px: f32,
    /// The line also where the surface faces the eyes less than this (cosine): on a coarse mesh
    /// the interpolated normals still face the eyes somewhat where the surface ends.
    pub rim_floor: f32,
}

impl Default for ContourMaterial {
    fn default() -> Self {
        Self { color: LinearRgba::BLACK, line_color: LinearRgba::WHITE, width_px: 1.0, reference_height: 1080.0, min_width_px: 1.0, rim_floor: 0.25 }
    }
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct ContourUniform {
    pub color: Vec4,
    pub line_color: Vec4,
    /// Width, reference height, minimum width (pixels), rim floor.
    pub line: Vec4,
}

impl ContourMaterial {
    pub fn uniform(&self) -> ContourUniform {
        ContourUniform { color: self.color.to_vec4(), line_color: self.line_color.to_vec4(), line: Vec4::new(self.width_px, self.reference_height, self.min_width_px, self.rim_floor) }
    }
}

impl AsBindGroupShaderType<ContourUniform> for ContourMaterial {
    fn as_bind_group_shader_type(&self, _: &RenderAssets<GpuImage>) -> ContourUniform {
        self.uniform()
    }
}

impl Material for ContourMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, _: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        let mut attributes = vec![Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1)];
        attributes.extend(crate::skinning_attributes(layout));
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        Ok(())
    }
}

/// The native port for unskinned meshes, or for skinned ones.
pub(crate) fn native(skinned: bool) -> NativeMaterialDesc<ContourMaterial> {
    NativeMaterialDesc {
        shader: NativeShader::Text(if skinned { NATIVE_SKINNED } else { NATIVE }),
        skinned,
        uniform: |material| std140(&material.uniform()),
        textures: |_| NO_TEXTURES,
        state: |_| CustomState { blend: Blend::Opaque, cull: Cull::Back, depth_write: true, color_write: true, order: 0.0 },
    }
}
