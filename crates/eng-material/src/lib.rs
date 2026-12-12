//! Materials made of a shader file and data, one shader for both renderers.
//!
//! A material shader imports the engine's shader API (`#import eng`, then `eng::standard_vertex`,
//! `eng::time()`...): the same names in Bevy's renderer ([`ShaderApiPlugin`], `shaders/eng_api.wgsl`)
//! and in the native one (`eng-graphics-native`, composed with naga_oil the same way). See
//! "Shader API" in engine/README.md; `shaders/samples` shows each part of it.

use bevy::prelude::*;

/// The `eng` shader module for Bevy's renderer.
pub struct ShaderApiPlugin;

impl Plugin for ShaderApiPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "shaders/eng_api.wgsl");
    }
}

#[cfg(test)]
mod tests {
    /// The samples, as the native renderer composes and compiles them. Bevy's side compiles
    /// them when it draws them (see engine/README.md, "Shader API").
    #[test]
    fn samples_compile_for_the_native_renderer() {
        let samples = [
            ("textured_unlit.wgsl", include_str!("shaders/samples/textured_unlit.wgsl")),
            ("billboard_glow.wgsl", include_str!("shaders/samples/billboard_glow.wgsl")),
            ("lit_ramp.wgsl", include_str!("shaders/samples/lit_ramp.wgsl")),
            ("height_fog.wgsl", include_str!("shaders/samples/height_fog.wgsl")),
        ];
        for (path, source) in samples {
            eng_graphics_native::validate_material_shader(source, path);
        }
    }
}
