//! Material shaders are written against the engine's shader API (`#import fauri`, see "Shader
//! API" in docs/notes-ru.md): one file for both renderers. Bevy composes them with naga_oil and
//! its own `fauri` module; this composes them the same way with the native renderer's `fauri`
//! module (`fauri_shader_api::NATIVE_MODULE`), so the same syntax (`fauri::name`, `#ifdef`,
//! `#{DEF}`) works here.

use std::collections::HashMap;

use naga_oil::compose::{ComposableModuleDescriptor, Composer, NagaModuleDescriptor, ShaderDefValue, ShaderLanguage, ShaderType};

/// The bind group of the material's parameters in the native renderer (what
/// `#{MATERIAL_BIND_GROUP}` is in a composed module).
pub const MATERIAL_BIND_GROUP: u32 = 2;

/// What a shader is compiled for: each combination is a module of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ShaderVariant {
    /// For skinned meshes (`SKINNED`: `fauri::SkinIn`, `fauri::skin_model`).
    pub skinned: bool,
    /// The renderer draws the scene's depth (`FAURI_SCENE_DEPTH`: `fauri::scene_depth`).
    pub scene_depth: bool,
}

impl ShaderVariant {
    /// Every combination: a shader has to compile in each.
    pub const ALL: [ShaderVariant; 4] = [
        ShaderVariant { skinned: false, scene_depth: false },
        ShaderVariant { skinned: false, scene_depth: true },
        ShaderVariant { skinned: true, scene_depth: false },
        ShaderVariant { skinned: true, scene_depth: true },
    ];

    /// What a material shader can test: the bind group, the renderer (`FAURI_NATIVE`; Bevy's
    /// renderer defines `FAURI_BEVY`), and this variant.
    fn defs(self) -> HashMap<String, ShaderDefValue> {
        let mut defs = HashMap::from([
            ("MATERIAL_BIND_GROUP".to_owned(), ShaderDefValue::UInt(MATERIAL_BIND_GROUP)),
            ("FAURI_NATIVE".to_owned(), ShaderDefValue::Bool(true)),
        ]);
        if self.skinned {
            defs.insert("SKINNED".to_owned(), ShaderDefValue::Bool(true));
        }
        if self.scene_depth {
            defs.insert("FAURI_SCENE_DEPTH".to_owned(), ShaderDefValue::Bool(true));
        }
        defs
    }
}

/// The composed module of a material shader (`path` names it in errors), or the composer's
/// message.
pub fn compose_material_shader(source: &str, path: &str, variant: ShaderVariant) -> Result<naga::Module, String> {
    let mut composer = Composer::default().with_capabilities(crate::spirv::CAPABILITIES);
    let api = composer.add_composable_module(ComposableModuleDescriptor {
        source: fauri_shader_api::NATIVE_MODULE,
        file_path: "fauri_native.wgsl",
        language: ShaderLanguage::Wgsl,
        shader_defs: variant.defs(),
        ..Default::default()
    });
    if let Err(error) = api {
        return Err(error.emit_to_string(&composer));
    }
    let module = composer.make_naga_module(NagaModuleDescriptor {
        source,
        file_path: path,
        shader_type: ShaderType::Wgsl,
        shader_defs: variant.defs(),
        additional_imports: &[],
    });
    module.map_err(|error| error.emit_to_string(&composer))
}

/// Composes a material shader in every variant and compiles both entry points (`vertex`,
/// `fragment`) to SPIR-V as the renderer will; panics with the message if that fails. For the
/// tests of the crates and games that own shaders: they are compiled at start-up on the
/// headset, this catches their errors on the PC.
pub fn validate_material_shader(source: &str, path: &str) {
    for variant in ShaderVariant::ALL {
        let module = compose_material_shader(source, path, variant).unwrap_or_else(|error| panic!("{variant:?}: {error}"));
        crate::spirv::module_spirv(&module, naga::ShaderStage::Vertex, "vertex");
        crate::spirv::module_spirv(&module, naga::ShaderStage::Fragment, "fragment");
    }
}

#[cfg(test)]
mod tests {
    use super::{ShaderVariant, compose_material_shader};

    /// A shader that does not compile is an error to log, not a panic: the renderer keeps the
    /// previous version (a file being edited).
    #[test]
    fn broken_shaders_are_errors() {
        let broken = "#import fauri\n@vertex fn vertex(v: fauri::VertexIn) -> fauri::VertexOut { return fauri::no_such(v); }";
        assert!(compose_material_shader(broken, "broken", ShaderVariant::default()).is_err());
        // Composes, but has no fragment entry point.
        let half = "#import fauri\n@vertex fn vertex(v: fauri::VertexIn) -> fauri::VertexOut { return fauri::standard_vertex(v); }";
        let module = compose_material_shader(half, "half", ShaderVariant::default()).expect("composes");
        assert!(crate::spirv::try_module_spirv(&module, naga::ShaderStage::Fragment, "fragment").is_err());
    }

    /// The skinned vertex of the API, and the joints only where the mesh has them.
    #[test]
    fn skinning_is_a_variant() {
        let shader = "#import fauri
@vertex
fn vertex(
    v: fauri::VertexIn,
#ifdef SKINNED
    skin: fauri::SkinIn,
#endif
) -> fauri::VertexOut {
#ifdef SKINNED
    return fauri::model_vertex(v, fauri::skin_model(v, skin.joint_indices, skin.joint_weights));
#else
    return fauri::standard_vertex(v);
#endif
}
@fragment fn fragment(in: fauri::VertexOut) -> @location(0) vec4<f32> { return vec4(fauri::viewport_size(), 0.0, 1.0); }";
        super::validate_material_shader(shader, "skinned");
        let joints = |variant| compose_material_shader(shader, "skinned", variant).expect("composes").global_variables.iter().any(|(_, global)| global.name.as_deref().is_some_and(|name| name.contains("joint_matrices")));
        assert!(joints(ShaderVariant { skinned: true, scene_depth: false }));
        assert!(!joints(ShaderVariant::default()));
    }
}
