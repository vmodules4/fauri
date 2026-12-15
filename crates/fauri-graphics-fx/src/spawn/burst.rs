//! Spawning a burst of particles.

use bevy::prelude::*;

use super::{Looks, Shot};
use crate::{
    def::{BurstDef, Range, Scaled},
    params::FxParams,
    particle::Particle,
    sprite::quad,
};

/// What a burst's particles are drawn with.
enum Skin {
    /// Sprites of this texture: the material depends on each particle's colour.
    Sprite,
    /// Solid fragments, all alike.
    Solid(Handle<Mesh>, Handle<StandardMaterial>),
}

pub(super) fn burst(commands: &mut Commands, looks: Looks, params: &mut FxParams, root: Entity, def: &BurstDef, shot: &Shot) {
    let call = &shot.call;
    let skin = if def.mesh.is_empty() {
        Skin::Sprite
    } else {
        // Fragments of a code that has no fragment material: nothing to show.
        let (Some(mesh), Some(material)) = (params.mesh(&def.mesh), looks.shard(call.tint)) else {
            return;
        };
        Skin::Solid(mesh, material)
    };
    let grown = |what| if def.scaled.contains(&what) { call.scale } else { 1.0 };
    let (start_k, speed_k, size_k) = (grown(Scaled::Start), grown(Scaled::Speed), grown(Scaled::Size));
    let tint = looks.tint(call.tint);

    for index in 0..def.count {
        let direction = params.direction(def.shape);
        let distance = if def.fill {
            // The square root makes the density even over the area.
            def.start.0 + (def.start.1 - def.start.0) * params.random().sqrt()
        } else {
            params.pick(def.start)
        };
        let at = call.at + direction * distance * start_k * Vec3::from(def.squash) + shot.back * def.back;
        let speed = params.pick(def.speed) * params.pick(def.speed_mul) * speed_k;
        let [push_x, push_y, push_z] = def.push.map(|range| params.pick(range));
        let base = if def.size_xy == [0.0; 2] {
            Vec3::splat(params.pick(def.size) * size_k)
        } else {
            Vec3::new(def.size_xy[0] * size_k, def.size_xy[1] * size_k, 1.0)
        };
        let cycle = if def.delay_cycle.is_empty() { 0.0 } else { def.delay_cycle[index as usize % def.delay_cycle.len()] };
        let particle = Particle {
            velocity: direction * speed + shot.back * def.back_speed + Vec3::new(push_x, push_y, push_z),
            acceleration: Vec3::from(def.gravity),
            drag: def.drag,
            delay: params.pick(def.delay) + cycle,
            age: 0.0,
            life: params.pick(def.life),
            size: def.over_life,
            base,
            roll: params.pick(def.roll),
            tumble: params.pick3(def.tumble),
            stretched: def.stretched,
        };
        let rotation = if def.facing == Range::ZERO {
            Quat::IDENTITY
        } else {
            let facing = params.pick3(def.facing);
            Quat::from_euler(EulerRot::XYZ, facing.x, facing.y, facing.z)
        };

        let entity = match &skin {
            Skin::Sprite => {
                let color = params.paint(&def.color, tint, index, def.count);
                let Some(material) = params.material(&def.texture, [color[0], color[1], color[2], def.alpha], !def.blend) else {
                    return;
                };
                let entity = quad(commands, params.fx.quad.clone(), root, material, at);
                if rotation != Quat::IDENTITY {
                    commands.entity(entity).insert(Transform::from_translation(at).with_rotation(rotation).with_scale(Vec3::splat(0.0001)));
                }
                entity
            }
            Skin::Solid(mesh, material) => commands
                .spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_translation(at).with_rotation(rotation).with_scale(base),
                    bevy::light::NotShadowCaster,
                    ChildOf(root),
                ))
                .id(),
        };
        commands.entity(entity).insert(particle);
    }
}
