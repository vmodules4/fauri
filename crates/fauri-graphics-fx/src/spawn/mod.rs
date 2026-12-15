//! Starting an effect: walking its elements and spawning what each describes.

mod burst;
mod flight;

use bevy::prelude::*;

use self::{burst::burst, flight::flight};
use crate::{
    FxCall, FxLooks,
    def::{Element, GlowDef, GlowScaled},
    glow::Glow,
    params::FxParams,
    sprite::quad,
};

/// Effects starting effects stop here: a table that refers to itself must not hang the application.
const MAX_DEPTH: u8 = 4;

/// The looks effects take colours, fragments and models from.
pub(crate) type Looks<'a> = &'a FxLooks;

/// An effect being started.
pub(crate) struct Shot {
    pub(crate) call: FxCall,
    /// Against the direction of travel (zero when nothing moves).
    pub(crate) back: Vec3,
    /// 0 = started by the application, more = by another effect.
    pub(crate) depth: u8,
}

/// Starts the effect called `name` under `root`. An unknown name is reported once (warn) and ignored.
pub fn spawn(commands: &mut Commands, looks: &FxLooks, params: &mut FxParams, root: Entity, name: &str, call: &FxCall) {
    let shot = Shot { call: *call, back: (call.at - call.to).normalize_or_zero(), depth: 0 };
    start(commands, looks, params, root, name, &shot);
}

pub(crate) fn start(commands: &mut Commands, looks: Looks, params: &mut FxParams, root: Entity, name: &str, shot: &Shot) {
    let table = params.fx.table.clone();
    let Some(effect) = table.effects.get(name) else {
        params.report("effect", name);
        return;
    };
    if shot.depth > MAX_DEPTH {
        params.report("effect (it starts itself)", name);
        return;
    }
    let mut call = shot.call;
    if shot.depth == 0 {
        call.at.z += effect.front;
    }
    let shot = Shot { call, ..*shot };
    for element in &effect.elements {
        match element {
            Element::Burst(def) => burst(commands, looks, params, root, def, &shot),
            Element::Glow(def) => glow(commands, looks, params, root, def, &call),
            Element::Flight(def) => flight(commands, looks, params, root, def, &call),
            Element::Sub(def) => {
                let sub = Shot { call: FxCall { scale: def.scale, ..call }, back: shot.back, depth: shot.depth + 1 };
                start(commands, looks, params, root, &def.effect, &sub);
            }
        }
    }
}

fn glow(commands: &mut Commands, looks: Looks, params: &mut FxParams, root: Entity, def: &GlowDef, call: &FxCall) {
    let color = params.paint(&def.color, looks.tint(call.tint), 0, 1);
    let Some(material) = params.unique(&def.texture, [color[0], color[1], color[2], def.alpha[0].1]) else {
        return;
    };
    let (from, to) = match def.scaled {
        GlowScaled::No => (1.0, 1.0),
        GlowScaled::To => (1.0, call.scale),
        GlowScaled::Both => (call.scale, call.scale),
    };
    let entity = quad(commands, params.fx.quad.clone(), root, material.clone(), call.at);
    commands.entity(entity).insert(Glow {
        age: 0.0,
        life: def.life,
        scale: (def.scale.0 * from, def.scale.1 * to),
        alpha: def.alpha,
        color,
        material,
    });
}
