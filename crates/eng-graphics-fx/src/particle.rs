//! Particles: small entities that fly, shrink and die.

use bevy::prelude::*;

/// One particle of a burst.
#[derive(Component)]
pub struct Particle {
    pub(crate) velocity: Vec3,
    /// Constant acceleration (gravity).
    pub(crate) acceleration: Vec3,
    /// Fraction of velocity lost per second (Unity "limit velocity" dampen / drag).
    pub(crate) drag: f32,
    pub(crate) delay: f32,
    pub(crate) age: f32,
    pub(crate) life: f32,
    /// Size at birth and at death (size over lifetime), applied to `base`.
    pub(crate) size: (f32, f32),
    /// Size of the sprite / fragment before size is applied.
    pub base: Vec3,
    /// Roll about the view axis, radians per second.
    pub(crate) roll: f32,
    /// Tumbling of 3D shards, radians per second about each axis.
    pub(crate) tumble: Vec3,
    /// Long axis follows the velocity (Unity "stretched billboard").
    pub stretched: bool,
}

pub(crate) fn particles(mut commands: Commands, time: Res<Time>, mut query: Query<(Entity, &mut Particle, &mut Transform)>) {
    let dt = time.delta_secs();
    for (entity, mut particle, mut transform) in &mut query {
        if particle.delay > 0.0 {
            particle.delay -= dt;
            continue;
        }
        particle.age += dt;
        let t = particle.age / particle.life;
        if t >= 1.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        let acceleration = particle.acceleration;
        particle.velocity += acceleration * dt;
        let brake = (1.0 - particle.drag * dt).max(0.0);
        particle.velocity *= brake;
        transform.translation += particle.velocity * dt;

        let size = particle.size.0 + (particle.size.1 - particle.size.0) * t;
        transform.scale = particle.base * size.max(0.0001);
        if particle.stretched {
            let v = particle.velocity.truncate();
            if v.length_squared() > 1e-6 {
                transform.rotation = Quat::from_rotation_z(v.y.atan2(v.x));
            }
        } else if particle.tumble != Vec3::ZERO {
            let spin = particle.tumble * dt;
            transform.rotate(Quat::from_euler(EulerRot::XYZ, spin.x, spin.y, spin.z));
        } else if particle.roll != 0.0 {
            transform.rotate_z(particle.roll * dt);
        }
    }
}
