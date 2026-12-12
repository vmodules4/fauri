//! Materials made of a shader file and data, one shader for both renderers.
//!
//! A material shader imports the engine's shader API (`#import eng`, then `eng::standard_vertex`,
//! `eng::time()`...): the same names in Bevy's renderer ([`ShaderApiPlugin`], `shaders/eng_api.wgsl`)
//! and in the native one (`eng-graphics-native`, composed with naga_oil the same way). See
//! "Shader API" in engine/README.md; `shaders/samples` shows each part of it.
//!
//! [`ShaderMaterial`] draws any such shader: which one, the pipeline state, parameters and
//! textures are the material's data (a material file), not its type. [`ShaderMaterialPlugin`]
//! registers it with both renderers and the scene loader.

mod material;
mod native;
mod pack;
pub mod params;
mod pipeline;

use bevy::asset::ReflectHandle;
use bevy::prelude::*;
use bevy::shader::Shader;
use eng_graphics_native::NativeMaterialApp;
use eng_scene::SceneMaterialApp;

pub use pipeline::api_defs;
pub use material::{MAX_PARAMS, MaterialBlend, MaterialCull, ParamsBlock, ShaderMaterial, ShaderMaterialKey};

/// The `eng` shader module for Bevy's renderer.
pub struct ShaderApiPlugin;

impl Plugin for ShaderApiPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "shaders/eng_api.wgsl");
    }
}

/// [`ShaderMaterial`] in Bevy's renderer, the native renderer (when the app has one) and the
/// scene loader (`// jackdaw asset eng_material::ShaderMaterial`). Add after the engine's
/// plugins (the scene plugin).
pub struct ShaderMaterialPlugin;

impl Plugin for ShaderMaterialPlugin {
    fn build(&self, app: &mut App) {
        // Material types of a game may have added the shader API already.
        if !app.is_plugin_added::<ShaderApiPlugin>() {
            app.add_plugins(ShaderApiPlugin);
        }
        app.add_plugins(MaterialPlugin::<ShaderMaterial>::default())
            // A material file names its shader by path.
            .register_type::<Handle<Shader>>()
            .register_type_data::<Handle<Shader>, ReflectHandle>()
            .register_type::<bevy::platform::collections::HashMap<String, Vec<f32>>>()
            .register_type::<MaterialBlend>()
            .register_type::<MaterialCull>()
            .add_native_material(native::desc())
            .add_scene_material::<ShaderMaterial>()
            .init_resource::<pack::Layouts>()
            .add_systems(PostUpdate, (pack::pack_params, pipeline::translucent_casts_no_shadow));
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
            // As git writes them on Windows.
            eng_graphics_native::validate_material_shader(&source.replace('\n', "\r\n"), path);
        }
    }
}
