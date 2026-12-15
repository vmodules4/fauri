//! Spawning a flight: its body, its ribbons, and the component that moves it.

use bevy::prelude::*;
use fauri_graphics_core::spawn_model;

use super::Looks;
use crate::{
    FxCall,
    def::{Body, FlightDef},
    flight::Flight,
    params::FxParams,
    ribbon::ribbon,
};

pub(super) fn flight(commands: &mut Commands, looks: Looks, params: &mut FxParams, root: Entity, def: &FlightDef, call: &FxCall) {
    let offset = Vec3::from(def.offset);
    let from = call.at + offset;
    let to = call.to + offset + Vec3::from(def.land);
    let heading = (call.to - call.at).truncate();
    let angle = if def.face && heading != Vec2::ZERO { heading.y.atan2(heading.x) } else { 0.0 };
    let head = commands
        .spawn((
            Transform::from_translation(from).with_rotation(Quat::from_rotation_z(angle)).with_scale(Vec3::splat(def.scale)),
            Visibility::default(),
            Flight { from, to, age: 0.0, time: call.time, arc: call.arc, trail: def.trail.clone(), arrival: def.arrival.clone(), call: *call },
            ChildOf(root),
        ))
        .id();
    match &def.body {
        Body::Nothing => {}
        Body::Item => spawn_model(commands, head, looks.parts(call.item)),
        Body::Sprite(sprite) => {
            let color = params.paint(&sprite.color, looks.tint(call.tint), 0, 1);
            if let Some(material) = params.material(&sprite.texture, [color[0], color[1], color[2], sprite.alpha], !sprite.blend) {
                commands.entity(head).insert((Mesh3d(params.fx.quad.clone()), MeshMaterial3d(material), bevy::light::NotShadowCaster));
            }
        }
    }
    for def in &def.ribbons {
        ribbon(commands, params, root, head, from, def);
    }
}
