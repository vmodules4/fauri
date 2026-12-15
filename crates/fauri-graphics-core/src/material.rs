//! Unity material parameters and the helpers that turn them into engine handles.
//!
//! Unity's stock URP Lit / SimpleLit shaders map onto Bevy's PBR `StandardMaterial`: base map +
//! colour, metallic, smoothness (= 1 - roughness) and an emission colour multiplied by the
//! albedo texture (the albedo doubles as the emission map).

use bevy::{gltf::GltfAssetLabel, prelude::*};
use fauri_assets_core::SetLoader;
use serde::Deserialize;

/// A material as written in a content table (RON):
/// `(texture: "textures/x.png", base: (1, 1, 1), metallic: 0, smoothness: 0.5, emission: (0, 0, 0))`.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct MaterialDesc {
    /// Albedo map, also used as the emission map.
    pub texture: String,
    /// `_BaseColor` (sRGB).
    pub base: [f32; 3],
    pub metallic: f32,
    pub smoothness: f32,
    /// `_EmissionColor` (linear), multiplied by the albedo texture.
    pub emission: [f32; 3],
}

impl MaterialDesc {
    /// Loads the texture through the set's loader and adds the material.
    pub fn build(&self, loader: &SetLoader, materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
        let texture = loader.load_texture(&self.texture);
        let e = self.emission;
        materials.add(StandardMaterial {
            base_color: Color::srgb(self.base[0], self.base[1], self.base[2]),
            base_color_texture: Some(texture.clone()),
            metallic: self.metallic,
            perceptual_roughness: 1.0 - self.smoothness,
            emissive: LinearRgba::rgb(e[0], e[1], e[2]),
            emissive_texture: Some(texture),
            ..default()
        })
    }
}

/// The first mesh of a glTF file (its first primitive) - one converted model piece per file.
pub fn first_mesh(loader: &SetLoader, path: &str) -> Handle<Mesh> {
    loader.load_mesh(GltfAssetLabel::Primitive { mesh: 0, primitive: 0 }, path)
}
