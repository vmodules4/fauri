//! Glow sprites: quads that scale up and fade.

use bevy::prelude::*;

/// A sprite that scales and fades (an animated glow).
#[derive(Component)]
pub struct Glow {
    pub(crate) age: f32,
    pub(crate) life: f32,
    /// Size at birth and at death.
    pub scale: (f32, f32),
    /// Alpha keys `(normalised time, alpha)`.
    pub(crate) alpha: [(f32, f32); 3],
    pub(crate) color: [f32; 3],
    /// Not shared: its alpha is animated.
    pub(crate) material: Handle<StandardMaterial>,
}

pub(crate) fn glows(
    mut commands: Commands,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut query: Query<(Entity, &mut Glow, &mut Transform)>,
) {
    for (entity, mut glow, mut transform) in &mut query {
        glow.age += time.delta_secs();
        let t = (glow.age / glow.life).min(1.0);
        let eased = 1.0 - (1.0 - t) * (1.0 - t);
        transform.scale = Vec3::splat(glow.scale.0 + (glow.scale.1 - glow.scale.0) * eased);
        let [a, b, c] = glow.alpha;
        let alpha = if t < b.0 {
            a.1 + (b.1 - a.1) * (t / b.0.max(1e-4))
        } else {
            b.1 + (c.1 - b.1) * ((t - b.0) / (c.0 - b.0).max(1e-4))
        };
        if let Some(mut material) = materials.get_mut(&glow.material) {
            material.base_color = Color::srgba(glow.color[0], glow.color[1], glow.color[2], alpha.clamp(0.0, 1.0));
        }
        if t >= 1.0 {
            commands.entity(entity).try_despawn();
        }
    }
}
