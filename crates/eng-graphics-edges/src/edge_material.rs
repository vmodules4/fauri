//! The material of edge meshes: keeps an edge when it is a silhouette (one face toward the eye,
//! one away), a crease between two faces toward the eye, or a boundary of a face toward the
//! eye, and draws it as a screen-space line of a fixed pixel width (silhouettes and boundaries
//! on their outer side, so the surface they bound does not hide them; creases centred).

use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{AsBindGroup, AsBindGroupShaderType, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::render::texture::GpuImage;
use bevy::shader::ShaderRef;
use eng_graphics_native::{Blend, Cull, CustomState, NO_TEXTURES, NativeMaterialDesc, NativeShader, std140};

use crate::mask::DiscMask;

pub(crate) const SHADER: &str = "embedded://eng_graphics_edges/shaders/edges.wgsl";
pub(crate) const NATIVE: &str = concat!(include_str!("shaders/native/edges.wgsl"), include_str!("shaders/native/edges_vertex.wgsl"));
pub(crate) const NATIVE_SKINNED: &str = concat!(include_str!("shaders/native/edges.wgsl"), include_str!("shaders/native/edges_vertex_skinned.wgsl"));

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
#[uniform(0, EdgeUniform)]
pub struct EdgeMaterial {
    /// Linear.
    pub color: LinearRgba,
    /// Line width in pixels at `reference_height`; it scales with the render target's height
    /// (per eye in a headset) and never gets thinner than `min_width_px`.
    pub width_px: f32,
    pub reference_height: f32,
    pub min_width_px: f32,
    /// The lines move this fraction of their distance toward the eye, so the surface they lie
    /// on does not hide them (a depth bias that holds at any distance).
    pub depth_pull: f32,
    pub mask: DiscMask,
    /// Silhouette lines too (creases and boundaries always). Off where something else draws
    /// the outline ([`crate::ContourMaterial`]).
    pub silhouettes: bool,
}

impl Default for EdgeMaterial {
    fn default() -> Self {
        Self { color: LinearRgba::WHITE, width_px: 1.0, reference_height: 1080.0, min_width_px: 1.0, depth_pull: 0.004, mask: DiscMask::default(), silhouettes: true }
    }
}

#[derive(ShaderType, Clone, Copy, Debug)]
pub struct EdgeUniform {
    pub color: Vec4,
    /// Width, reference height, minimum width (pixels), depth pull.
    pub line: Vec4,
    pub mask_disc: Vec4,
    pub mask_shape: Vec4,
    pub mask_second: Vec4,
    pub mask_sphere: Vec4,
    /// x: 1 to draw silhouettes.
    pub options: Vec4,
}

impl EdgeMaterial {
    pub fn uniform(&self) -> EdgeUniform {
        let [mask_disc, mask_shape, mask_second, mask_sphere] = self.mask.uniform();
        EdgeUniform {
            color: self.color.to_vec4(),
            line: Vec4::new(self.width_px, self.reference_height, self.min_width_px, self.depth_pull),
            mask_disc,
            mask_shape,
            mask_second,
            mask_sphere,
            options: Vec4::new(if self.silhouettes { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0),
        }
    }
}

impl AsBindGroupShaderType<EdgeUniform> for EdgeMaterial {
    fn as_bind_group_shader_type(&self, _: &RenderAssets<GpuImage>) -> EdgeUniform {
        self.uniform()
    }
}

impl Material for EdgeMaterial {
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
        descriptor.primitive.cull_mode = None;
        let mut attributes = vec![Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1), Mesh::ATTRIBUTE_UV_0.at_shader_location(2)];
        attributes.extend(crate::skinning_attributes(layout));
        descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
        Ok(())
    }
}

/// The native port for unskinned meshes, or for skinned ones.
pub(crate) fn native(skinned: bool) -> NativeMaterialDesc<EdgeMaterial> {
    NativeMaterialDesc {
        shader: NativeShader::Text(if skinned { NATIVE_SKINNED } else { NATIVE }),
        skinned,
        uniform: |material| std140(&material.uniform()),
        textures: |_| NO_TEXTURES,
        state: |_| CustomState { blend: Blend::Opaque, cull: Cull::None, depth_write: true, color_write: true, order: 0.0 },
    }
}
