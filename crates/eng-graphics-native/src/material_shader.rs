//! Material shaders written against the engine's shader API (`#import eng`, see "Shader API" in
//! engine/README.md): one file for both renderers. Bevy composes them with naga_oil and its own
//! `eng` module; this composes them the same way with the native renderer's `eng` module
//! (`shaders/eng_api.wgsl`), so the same syntax (`eng::name`, `#ifdef`, `#{DEF}`) works here.

use std::collections::HashMap;

use naga_oil::compose::{ComposableModuleDescriptor, Composer, NagaModuleDescriptor, ShaderDefValue, ShaderLanguage, ShaderType};

const ENG_API: &str = include_str!("shaders/eng_api.wgsl");

/// The bind group of the material's parameters in the native renderer.
const MATERIAL_BIND_GROUP: u32 = 2;

/// The composed module of a material shader (`path` names it in errors), or the composer's
/// message.
pub fn compose_material_shader(source: &str, path: &str) -> Result<naga::Module, String> {
    let mut composer = Composer::default().with_capabilities(crate::spirv::CAPABILITIES);
    let api = composer.add_composable_module(ComposableModuleDescriptor {
        source: ENG_API,
        file_path: "eng_api.wgsl",
        language: ShaderLanguage::Wgsl,
        shader_defs: defs(),
        ..Default::default()
    });
    if let Err(error) = api {
        return Err(error.emit_to_string(&composer));
    }
    let module = composer.make_naga_module(NagaModuleDescriptor {
        source,
        file_path: path,
        shader_type: ShaderType::Wgsl,
        shader_defs: defs(),
        additional_imports: &[],
    });
    module.map_err(|error| error.emit_to_string(&composer))
}

/// What a material shader can test: the bind group, and the renderer (`ENG_NATIVE`; Bevy's
/// renderer defines `ENG_BEVY`).
fn defs() -> HashMap<String, ShaderDefValue> {
    HashMap::from([
        ("MATERIAL_BIND_GROUP".to_owned(), ShaderDefValue::UInt(MATERIAL_BIND_GROUP)),
        ("ENG_NATIVE".to_owned(), ShaderDefValue::Bool(true)),
    ])
}

/// Composes a material shader and compiles both entry points (`vertex`, `fragment`) to SPIR-V
/// as the renderer will; panics with the message if that fails. For tests on the PC.
pub fn validate_material_shader(source: &str, path: &str) {
    let module = compose_material_shader(source, path).unwrap_or_else(|error| panic!("{error}"));
    crate::spirv::module_spirv(&module, naga::ShaderStage::Vertex, "vertex");
    crate::spirv::module_spirv(&module, naga::ShaderStage::Fragment, "fragment");
}
