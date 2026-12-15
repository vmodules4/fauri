//! Model pieces ([`Part`], [`Shadow`]) and spawning them into the world.

use bevy::prelude::*;

/// One renderable piece of a model: mesh + material + placement inside the model.
#[derive(Clone)]
pub struct Part {
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    pub transform: Transform,
    /// Non-zero marks a spinning part (a fan, a propeller); the rate is set while active.
    pub spin: f32,
}

/// A flat shadow sprite lying under a model.
#[derive(Clone)]
pub struct Shadow {
    pub material: Handle<StandardMaterial>,
    pub transform: Transform,
}

/// Spawns the parts of a model as children of `parent`. Spinning parts get a [`Spin`] at rate 0.
pub fn spawn_model(commands: &mut Commands, parent: Entity, parts: &[Part]) {
    for part in parts {
        let mut entity = commands.spawn((
            Mesh3d(part.mesh.clone()),
            MeshMaterial3d(part.material.clone()),
            part.transform,
            ChildOf(parent),
        ));
        if part.spin != 0.0 {
            entity.insert(Spin(0.0));
        }
    }
}

/// A part turning about its local Y axis, radians per second.
#[derive(Component)]
pub struct Spin(pub f32);

/// Turns every [`Spin`] part (add it to `Update`).
pub fn spin_parts(time: Res<Time>, mut parts: Query<(&Spin, &mut Transform)>) {
    for (spin, mut transform) in &mut parts {
        transform.rotate_local_y(spin.0 * time.delta_secs());
    }
}
