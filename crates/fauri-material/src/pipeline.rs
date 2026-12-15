//! [`ShaderMaterial`] and shadows in Bevy's renderer.

use bevy::prelude::*;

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
