//! Textured quads: the sprite every flat particle is drawn with.

use bevy::prelude::*;

pub(crate) fn sprite_material(texture: Handle<Image>, color: [f32; 4], additive: bool) -> StandardMaterial {
    StandardMaterial {
        base_color: Color::srgba(color[0], color[1], color[2], color[3]),
        base_color_texture: Some(texture),
        unlit: true,
        alpha_mode: if additive { AlphaMode::Add } else { AlphaMode::Blend },
        cull_mode: None,
        double_sided: true,
        ..default()
    }
}

/// A sprite under `root`; invisibly small until whatever animates it sets its size.
pub(crate) fn quad(commands: &mut Commands, mesh: Handle<Mesh>, root: Entity, material: Handle<StandardMaterial>, at: Vec3) -> Entity {
    commands
        .spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_translation(at).with_scale(Vec3::splat(0.0001)),
            bevy::light::NotShadowCaster,
            ChildOf(root),
        ))
        .id()
}
