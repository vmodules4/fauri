//! [`ShaderMaterial`] in the native renderer: one registration, each material brings its shader.

use bevy::prelude::*;
use eng_graphics_native::{Blend, Cull, CustomState, NativeMaterialDesc, NativeShader};

use crate::material::{MaterialBlend, MaterialCull, ShaderMaterial};

pub(crate) fn desc() -> NativeMaterialDesc<ShaderMaterial> {
    NativeMaterialDesc {
        shader: NativeShader::PerMaterial(|material| material.shader.id()),
        skinned: false,
        uniform: |material| param_bytes(&material.block()),
        textures: |material| material.textures().map(|texture| texture.map(Handle::id)),
        state,
    }
}

/// The parameter block as bytes (16-byte vectors: std140 as it is).
fn param_bytes(block: &[Vec4]) -> Vec<u8> {
    block.iter().flat_map(|value| value.to_array()).flat_map(f32::to_le_bytes).collect()
}

fn state(material: &ShaderMaterial) -> CustomState {
    let blend = match material.blend {
        MaterialBlend::Opaque => Blend::Opaque,
        MaterialBlend::Mask => Blend::Mask,
        MaterialBlend::Blend => Blend::Blend,
        MaterialBlend::Add => Blend::Add,
    };
    let cull = match material.cull {
        MaterialCull::Back => Cull::Back,
        MaterialCull::Front => Cull::Front,
        MaterialCull::None => Cull::None,
    };
    CustomState { blend, cull, depth_write: material.depth_write && !blend.translucent(), color_write: true, order: material.order }
}
