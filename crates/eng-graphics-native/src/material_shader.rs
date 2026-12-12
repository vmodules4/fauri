//! Material shaders written against the engine's shader API (`#import eng`, see "Shader API" in
//! engine/README.md): one file for both renderers. Bevy composes them with naga_oil and its own
//! `eng` module; this composes them the same way with the native renderer's `eng` module
//! (`shaders/eng_api.wgsl`), so the same syntax (`eng::name`, `#ifdef`, `#{DEF}`) works here.

use std::collections::HashMap;

use naga_oil::compose::{ComposableModuleDescriptor, Composer, NagaModuleDescriptor, ShaderDefValue, ShaderLanguage, ShaderType};

const ENG_API: &str = include_str!("shaders/eng_api.wgsl");

/// The bind group of the material's parameters in the native renderer (what
/// `#{MATERIAL_BIND_GROUP}` is in a composed module).
pub const MATERIAL_BIND_GROUP: u32 = 2;

/// The composed module of a material shader (`path` names it in errors), or the composer's
/// message; without the scene's depth.
pub fn compose_material_shader(source: &str, path: &str) -> Result<naga::Module, String> {
    compose_material_shader_with(source, path, false)
}

/// The same; `scene_depth`: the renderer reads the scene's depth (`ENG_SCENE_DEPTH`).
pub fn compose_material_shader_with(source: &str, path: &str, scene_depth: bool) -> Result<naga::Module, String> {
    let mut composer = Composer::default().with_capabilities(crate::spirv::CAPABILITIES);
    let api = composer.add_composable_module(ComposableModuleDescriptor {
        source: ENG_API,
        file_path: "eng_api.wgsl",
        language: ShaderLanguage::Wgsl,
        shader_defs: defs(scene_depth),
        ..Default::default()
    });
    if let Err(error) = api {
        return Err(error.emit_to_string(&composer));
    }
    let module = composer.make_naga_module(NagaModuleDescriptor {
        source,
        file_path: path,
        shader_type: ShaderType::Wgsl,
        shader_defs: defs(scene_depth),
        additional_imports: &[],
    });
    module.map_err(|error| error.emit_to_string(&composer))
}

/// What a material shader can test: the bind group, the renderer (`ENG_NATIVE`; Bevy's
/// renderer defines `ENG_BEVY`), the scene's depth (`ENG_SCENE_DEPTH`).
fn defs(scene_depth: bool) -> HashMap<String, ShaderDefValue> {
    let mut defs = HashMap::from([
        ("MATERIAL_BIND_GROUP".to_owned(), ShaderDefValue::UInt(MATERIAL_BIND_GROUP)),
        ("ENG_NATIVE".to_owned(), ShaderDefValue::Bool(true)),
    ]);
    if scene_depth {
        defs.insert("ENG_SCENE_DEPTH".to_owned(), ShaderDefValue::Bool(true));
    }
    defs
}

/// Composes a material shader and compiles both entry points (`vertex`, `fragment`) to SPIR-V
/// as the renderer will; panics with the message if that fails. For tests on the PC.
pub fn validate_material_shader(source: &str, path: &str) {
    for scene_depth in [false, true] {
        let module = compose_material_shader_with(source, path, scene_depth).unwrap_or_else(|error| panic!("{error}"));
        crate::spirv::module_spirv(&module, naga::ShaderStage::Vertex, "vertex");
        crate::spirv::module_spirv(&module, naga::ShaderStage::Fragment, "fragment");
    }
}

/// The module of a registered shader: composed with the shader API if it imports it (not for
/// skinned meshes yet), else a port behind the prelude. `name` names it in errors.
pub(crate) fn custom_module(source: &str, skinned: bool, name: &str, scene_depth: bool) -> Result<naga::Module, String> {
    if source.contains("#import eng") {
        if skinned {
            return Err(format!("{name}: the shader API has no skinned vertex yet"));
        }
        return compose_material_shader_with(source, name, scene_depth);
    }
    let full = crate::shaders::custom_source(source, skinned);
    naga::front::wgsl::parse_str(&full).map_err(|error| format!("{name}: {}", error.emit_to_string(&full)))
}

#[cfg(test)]
mod tests {
    /// A shader that does not compile is an error to log, not a panic: the renderer keeps the
    /// previous version (a file being edited).
    #[test]
    fn broken_shaders_are_errors() {
        let broken_api = "#import eng\n@vertex fn vertex(v: eng::VertexIn) -> eng::VertexOut { return eng::no_such(v); }";
        assert!(super::custom_module(broken_api, false, "api", false).is_err());
        let broken_port = "@vertex fn vertex(v: VertexIn) -> VertexOut { return standard_vertex(v) }";
        assert!(super::custom_module(broken_port, false, "port", false).is_err());
        // Parses, but has no fragment entry point.
        let port = "@vertex fn vertex(v: VertexIn) -> VertexOut { return standard_vertex(v); }";
        let module = super::custom_module(port, false, "port", false).expect("parses");
        assert!(crate::spirv::try_module_spirv(&module, naga::ShaderStage::Fragment, "fragment").is_err());
    }
}
