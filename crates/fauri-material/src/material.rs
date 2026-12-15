//! [`ShaderMaterial`]: one material type for every shader written against the shader API. The
//! shader is a field of the material (not of its type), so a material file names its shader,
//! its pipeline state, parameters and textures, and no Rust type is needed per material.
//!
//! In a material file (`// jackdaw asset fauri_material::ShaderMaterial`):
//!
//! ```text
//! fauri_material::ShaderMaterial {
//!     shader: "shaders/glow.wgsl",
//!     blend: Add,
//!     cull: None,
//!     params: map[("color", [1.0, 0.8, 0.2, 1.0]), ("speed", [3.0])],
//!     texture0: "textures/noise.png",
//! }
//! ```

use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{MaterialPipeline, MaterialPipelineKey};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, AsBindGroupShaderType, Face, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy::render::texture::GpuImage;
use bevy::render::render_asset::RenderAssets;
use bevy::shader::Shader;

/// Most parameter vectors: the shader's `struct Material` (binding 0) is at most 256 bytes, the
/// native renderer's limit.
pub const MAX_PARAMS: usize = 16;

/// How the material's colour meets what is behind it.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MaterialBlend {
    #[default]
    Opaque,
    /// Opaque, the shader discards the fragments it does not draw.
    Mask,
    /// Alpha blended, drawn after the opaque geometry, back to front.
    Blend,
    /// Added (the shader returns `fauri::additive(rgb)`).
    Add,
}

/// Which faces are not drawn.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MaterialCull {
    #[default]
    Back,
    Front,
    None,
}

#[derive(Asset, Reflect, AsBindGroup, Clone, Debug)]
#[type_path = "fauri_material"]
#[bind_group_data(ShaderMaterialKey)]
#[uniform(0, ParamsBlock)]
#[reflect(Default)]
pub struct ShaderMaterial {
    /// The WGSL file (`vertex` and `fragment`, `#import fauri`).
    pub shader: Handle<Shader>,
    pub blend: MaterialBlend,
    pub cull: MaterialCull,
    /// Writes depth (opaque and masked only; translucent never do).
    pub depth_write: bool,
    /// Among translucent draws at the same distance, a larger order draws later.
    pub order: f32,
    /// Values of the shader's parameter struct (binding 0) by member name: one number for a
    /// scalar, two to four for a vector. Members without a value are zero.
    pub params: HashMap<String, Vec<f32>>,
    /// `params` laid out as the shader reads them (`params::pack`, kept up to date by
    /// `pack_params` when the material or its shader changes).
    #[reflect(ignore)]
    pub block: [Vec4; MAX_PARAMS],
    #[texture(1)]
    #[sampler(2)]
    pub texture0: Option<Handle<Image>>,
    #[texture(3)]
    #[sampler(4)]
    pub texture1: Option<Handle<Image>>,
    #[texture(5)]
    #[sampler(6)]
    pub texture2: Option<Handle<Image>>,
    #[texture(7)]
    #[sampler(8)]
    pub texture3: Option<Handle<Image>>,
}

impl Default for ShaderMaterial {
    fn default() -> Self {
        Self {
            shader: Handle::default(),
            blend: MaterialBlend::Opaque,
            cull: MaterialCull::Back,
            depth_write: true,
            order: 0.0,
            params: HashMap::default(),
            block: [Vec4::ZERO; MAX_PARAMS],
            texture0: None,
            texture1: None,
            texture2: None,
            texture3: None,
        }
    }
}

impl ShaderMaterial {
    pub fn textures(&self) -> [Option<&Handle<Image>>; 4] {
        [self.texture0.as_ref(), self.texture1.as_ref(), self.texture2.as_ref(), self.texture3.as_ref()]
    }
}

/// Binding 0: the parameters.
#[derive(ShaderType, Clone, Copy, Debug)]
pub struct ParamsBlock {
    values: [Vec4; MAX_PARAMS],
}

impl AsBindGroupShaderType<ParamsBlock> for ShaderMaterial {
    fn as_bind_group_shader_type(&self, _: &RenderAssets<GpuImage>) -> ParamsBlock {
        ParamsBlock { values: self.block }
    }
}

/// What a pipeline depends on: the shader is part of it.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ShaderMaterialKey {
    shader: Handle<Shader>,
    cull: MaterialCull,
    depth_write: bool,
}

impl From<&ShaderMaterial> for ShaderMaterialKey {
    fn from(material: &ShaderMaterial) -> Self {
        Self { shader: material.shader.clone(), cull: material.cull, depth_write: material.depth_write }
    }
}

impl Material for ShaderMaterial {
    fn alpha_mode(&self) -> AlphaMode {
        match self.blend {
            MaterialBlend::Opaque => AlphaMode::Opaque,
            MaterialBlend::Mask => AlphaMode::Mask(0.5),
            MaterialBlend::Blend => AlphaMode::Blend,
            MaterialBlend::Add => AlphaMode::Add,
        }
    }

    fn depth_bias(&self) -> f32 {
        self.order
    }

    // Opaque and masked materials are in the depth prepass and cast shadows with Bevy's own
    // prepass shaders (the mesh as it is: a shader that moves vertices casts the unmoved
    // shape; a masked one casts it whole); translucent ones get `NotShadowCaster`
    // (`translucent_casts_no_shadow`). The shader is the material's (the key), not the type's.
    fn specialize(_: &MaterialPipeline, descriptor: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, key: MaterialPipelineKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        let key = key.bind_group_data;
        descriptor.primitive.cull_mode = match key.cull {
            MaterialCull::Back => Some(Face::Back),
            MaterialCull::Front => Some(Face::Front),
            MaterialCull::None => None,
        };
        if !fauri_shader_api::api_pipeline(descriptor, layout)? {
            return Ok(());
        }
        descriptor.vertex.shader = key.shader.clone();
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader = key.shader.clone();
        }
        if !key.depth_write && let Some(depth) = descriptor.depth_stencil.as_mut() {
            depth.depth_write_enabled = Some(false);
        }
        Ok(())
    }
}
