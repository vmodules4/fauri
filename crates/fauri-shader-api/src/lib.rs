//! The shader API of materials: a material shader imports the `fauri` module (`#import fauri`, then
//! `fauri::standard_vertex(v)`, `fauri::time()`...) and is one file for both renderers. Each
//! renderer has its own module of the same names: `shaders/fauri_bevy.wgsl` for Bevy's
//! ([`ShaderApiPlugin`]) and `shaders/fauri_native.wgsl` for the native one ([`NATIVE_MODULE`],
//! composed by `fauri-graphics-native`). See "Shader API" in engine/README.md.
//!
//! A material type whose shader is written against the API calls [`api_pipeline`] from
//! `Material::specialize` and registers the same text with the native renderer.

use bevy::mesh::{MeshVertexAttribute, MeshVertexBufferLayoutRef};
use bevy::prelude::*;
use bevy::render::render_resource::{RenderPipelineDescriptor, SpecializedMeshPipelineError};

/// The `fauri` module of the native renderer.
pub const NATIVE_MODULE: &str = include_str!("shaders/fauri_native.wgsl");

/// The `fauri` module for Bevy's renderer. Crates add it with [`add_shader_api`].
pub struct ShaderApiPlugin;

impl Plugin for ShaderApiPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "shaders/fauri_bevy.wgsl");
    }
}

/// Adds [`ShaderApiPlugin`] unless some other crate's materials already did.
pub fn add_shader_api(app: &mut App) {
    if !app.is_plugin_added::<ShaderApiPlugin>() {
        app.add_plugins(ShaderApiPlugin);
    }
}

/// Bevy specializes the prepass and shadow pipelines with `Material::specialize` too; they
/// keep Bevy's own shaders.
fn is_prepass(descriptor: &RenderPipelineDescriptor) -> bool {
    descriptor.label.as_deref() == Some("prepass_pipeline")
}

/// For a material type whose shader (`Material::vertex_shader` and `fragment_shader`, the same
/// file) is written against the shader API: call from `Material::specialize`.
///
/// * Defines what the API tests: `FAURI_BEVY`, and `FAURI_SCENE_DEPTH` when the view has a depth
///   prepass (`SKINNED` is Bevy's own).
/// * Gives the vertex shader `fauri::VertexIn` (position, normal, UV at locations 0 to 2) and,
///   for a skinned mesh, `fauri::SkinIn`. A mesh without normals or UVs gets its positions
///   there, so that it is drawn at all (the native renderer gives such a mesh a constant).
///
/// Returns `false` for the prepass and shadow pipelines, which it leaves as they are: the
/// caller should change nothing there that would break Bevy's own shaders.
pub fn api_pipeline(descriptor: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef) -> Result<bool, SpecializedMeshPipelineError> {
    if is_prepass(descriptor) {
        return Ok(false);
    }
    let or_position = |attribute: MeshVertexAttribute| if layout.0.contains(attribute.id) { attribute } else { Mesh::ATTRIBUTE_POSITION };
    let mut attributes = vec![
        Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
        or_position(Mesh::ATTRIBUTE_NORMAL).at_shader_location(1),
        or_position(Mesh::ATTRIBUTE_UV_0).at_shader_location(2),
    ];
    if layout.0.contains(Mesh::ATTRIBUTE_JOINT_INDEX) && layout.0.contains(Mesh::ATTRIBUTE_JOINT_WEIGHT) {
        attributes.extend([Mesh::ATTRIBUTE_JOINT_INDEX.at_shader_location(6), Mesh::ATTRIBUTE_JOINT_WEIGHT.at_shader_location(7)]);
    }
    descriptor.vertex.buffers = vec![layout.0.get_layout(&attributes)?];
    let depth = descriptor.vertex.shader_defs.contains(&"DEPTH_PREPASS".into());
    let mut defs = vec!["FAURI_BEVY".into()];
    if depth {
        defs.push("FAURI_SCENE_DEPTH".into());
    }
    descriptor.vertex.shader_defs.extend(defs.iter().cloned());
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.shader_defs.extend(defs);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    /// What a module declares for material shaders: its functions and structs by name, with
    /// the functions' parameter lists and return types (bodies and bindings differ).
    fn declared(module: &str, private: &[&str]) -> BTreeSet<String> {
        module
            .lines()
            .filter(|line| line.starts_with("fn ") || line.starts_with("struct "))
            .map(|line| line.trim_end_matches('{').trim().to_owned())
            .filter(|line| !private.iter().any(|name| line.starts_with(name)))
            .collect()
    }

    /// Both renderers' modules declare the same names with the same signatures: a shader
    /// written for one compiles for the other.
    #[test]
    fn both_modules_declare_the_same() {
        // The native module's own uniforms.
        let native = declared(super::NATIVE_MODULE, &["struct Frame", "struct Draw"]);
        let bevy = declared(include_str!("shaders/fauri_bevy.wgsl"), &[]);
        let only_native: Vec<_> = native.difference(&bevy).collect();
        let only_bevy: Vec<_> = bevy.difference(&native).collect();
        assert!(only_native.is_empty() && only_bevy.is_empty(), "native only: {only_native:?}\nBevy only: {only_bevy:?}");
        assert!(native.len() > 15, "{native:?}");
    }
}
