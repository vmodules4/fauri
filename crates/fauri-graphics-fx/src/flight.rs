//! Flights: things crossing the scene (a model carried along, a sprite with ribbon trails).

use bevy::prelude::*;

use crate::{
    FxCall, FxLooks,
    params::FxParams,
    spawn::{Looks, Shot, start},
};

/// Something flying across the scene and removed on arrival.
#[derive(Component)]
pub struct Flight {
    pub(crate) from: Vec3,
    pub(crate) to: Vec3,
    pub(crate) age: f32,
    pub(crate) time: f32,
    pub(crate) arc: f32,
    /// Effect shed every frame (empty: none).
    pub(crate) trail: String,
    /// Effect left behind on arrival (empty: none).
    pub(crate) arrival: String,
    /// The call that started the flight: its trail and arrival inherit the size and the codes.
    pub(crate) call: FxCall,
}

pub(crate) fn flights(
    mut commands: Commands,
    time: Res<Time>,
    looks: Res<FxLooks>,
    mut params: FxParams,
    mut query: Query<(Entity, &mut Flight, &mut Transform, &ChildOf)>,
) {
    let looks: Looks = &looks;
    let dt = time.delta_secs();
    for (entity, mut flight, mut transform, parent) in &mut query {
        flight.age += dt;
        let t = (flight.age / flight.time.max(1e-4)).min(1.0);
        let lift = Vec3::new(0.0, 0.2, 1.0).normalize() * flight.arc * (4.0 * t - 4.0 * t * t);
        let position = flight.from.lerp(flight.to, t) + lift;
        let step = position - transform.translation;
        transform.translation = position;
        let root = parent.parent();

        // Trail and arrival are effects of their own, placed by the flight: one level down.
        let shot = Shot { call: FxCall { at: position, to: position, ..flight.call }, back: -step.normalize_or_zero(), depth: 1 };
        if !flight.trail.is_empty() {
            start(&mut commands, looks, &mut params, root, &flight.trail, &shot);
        }
        if t < 1.0 {
            continue;
        }
        if !flight.arrival.is_empty() {
            start(&mut commands, looks, &mut params, root, &flight.arrival, &shot);
        }
        commands.entity(entity).try_despawn();
    }
}
