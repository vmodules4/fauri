//! What material types on the shader API do in Bevy's pipelines: the shader and its
//! definitions, prepass and shadows.

use bevy::prelude::*;
use bevy::render::render_resource::RenderPipelineDescriptor;
use bevy::shader::Shader;

use crate::material::{MaterialBlend, ShaderMaterial};

/// Translucent materials cast no shadow (Bevy would cast one with their whole shape).
pub(crate) fn translucent_casts_no_shadow(
    mut commands: Commands,
    draws: Query<(Entity, &MeshMaterial3d<ShaderMaterial>, Has<bevy::light::NotShadowCaster>)>,
    materials: Res<Assets<ShaderMaterial>>,
) {
    for (entity, material, casts_none) in &draws {
        let Some(material) = materials.get(&material.0) else { continue };
        let translucent = matches!(material.blend, MaterialBlend::Blend | MaterialBlend::Add);
        if translucent && !casts_none {
            commands.entity(entity).insert(bevy::light::NotShadowCaster);
        } else if !translucent && casts_none {
            commands.entity(entity).remove::<bevy::light::NotShadowCaster>();
        }
    }
}

/// For [`ShaderMaterial`]: makes `shader` the vertex and fragment shader, then [`api_defs`].
pub(crate) fn api_shader(descriptor: &mut RenderPipelineDescriptor, shader: &Handle<Shader>) -> bool {
    if is_prepass(descriptor) {
        return false;
    }
    descriptor.vertex.shader = shader.clone();
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.shader = shader.clone();
    }
    api_defs(descriptor)
}

/// Bevy specializes the prepass and shadow pipelines with `Material::specialize` too; they
/// keep Bevy's own shaders.
fn is_prepass(descriptor: &RenderPipelineDescriptor) -> bool {
    descriptor.label.as_deref() == Some("prepass_pipeline")
}

/// For a material type whose shader (`Material::vertex_shader` and `fragment_shader`, both the
/// same file) is written against the shader API: call from `Material::specialize`. Defines what
/// the API tests (`ENG_BEVY`; `ENG_SCENE_DEPTH` when the view has a depth prepass). Returns
/// `false` for the prepass and shadow pipelines (left as they are: the caller should change
/// nothing there that would break Bevy's own shaders).
pub fn api_defs(descriptor: &mut RenderPipelineDescriptor) -> bool {
    if is_prepass(descriptor) {
        return false;
    }
    let depth = descriptor.vertex.shader_defs.contains(&"DEPTH_PREPASS".into());
    let mut defs = vec!["ENG_BEVY".into()];
    if depth {
        defs.push("ENG_SCENE_DEPTH".into());
    }
    descriptor.vertex.shader_defs.extend(defs.iter().cloned());
    if let Some(fragment) = descriptor.fragment.as_mut() {
        fragment.shader_defs.extend(defs);
    }
    true
}
