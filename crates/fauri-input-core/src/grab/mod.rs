//! Things a hand takes, carries and throws.
//!
//! An [`Interactable`](crate::Interactable) with a [`Grabbable`] is taken by a ray or a pinch
//! pointer pressing on it ([`Grab3d`]) and let go when the press ends ([`Release3d`], with the
//! hand's velocity: a throw). A poke pointer (a fingertip) takes nothing.
//!
//! * One hand per thing and one thing per hand ([`Grabs::holder`], [`Grabs::held`]).
//! * Nothing here moves the thing: the application carries it with the pointer
//!   ([`Pointer::ray`]) and sends it flying.
//! * The velocity is the hand's (the pointer ray's origin), at the peak of its last swing
//!   ([`Motion::velocity`]). A hand that stops being tracked lets go the same way: a swing that
//!   leaves the cameras' sight is still a throw.
//! * A pointer that does not move with a hand (a mouse) lets go with no velocity; what its
//!   press and release mean is the application's.

mod motion;

use bevy::prelude::*;

use crate::{Interaction3d, Phase, Pointer, PointerDevice, PointerMode};

pub use motion::Motion;

/// Something hands take.
#[derive(Component, Reflect, Clone, Copy, Debug, PartialEq, Eq)]
#[reflect(Component, Default)]
pub struct Grabbable {
    pub enabled: bool,
}

impl Default for Grabbable {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// A pointer took hold of a grabbable.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct Grab3d {
    pub pointer: Entity,
    pub target: Entity,
    pub device: PointerDevice,
}

/// A pointer let go of what it held, at `at` (world) with the hand going at `velocity`.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct Release3d {
    pub pointer: Entity,
    pub target: Entity,
    pub device: PointerDevice,
    pub at: Vec3,
    pub velocity: Vec3,
}

/// How a hand's velocity is measured (seconds).
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct GrabSettings {
    /// How long a hand's path is kept.
    pub keep_seconds: f32,
    /// A velocity is measured over this long.
    pub span_seconds: f32,
    /// The fastest velocity of this long before letting go is the throw's.
    pub peak_seconds: f32,
}

impl Default for GrabSettings {
    fn default() -> Self {
        Self { keep_seconds: 0.3, span_seconds: 0.06, peak_seconds: 0.12 }
    }
}

/// What the pointers hold.
#[derive(Resource, Debug, Default)]
pub struct Grabs {
    /// Pointer, target and the pointer's device.
    held: Vec<(Entity, Entity, PointerDevice)>,
    /// The path of each pointer that moves with a hand.
    motion: Vec<(Entity, Motion)>,
}

impl Grabs {
    /// The pointer holding `target`.
    pub fn holder(&self, target: Entity) -> Option<Entity> {
        self.held.iter().find(|(_, held, _)| *held == target).map(|(pointer, ..)| *pointer)
    }

    /// What `pointer` holds.
    pub fn held(&self, pointer: Entity) -> Option<Entity> {
        self.held.iter().find(|(holder, ..)| *holder == pointer).map(|(_, target, _)| *target)
    }

    fn release(&self, index: usize, now: f32, settings: &GrabSettings) -> Release3d {
        let (pointer, target, device) = self.held[index];
        let motion = self.motion.iter().find(|(moving, _)| *moving == pointer).map(|(_, motion)| motion);
        let at = motion.and_then(Motion::latest).unwrap_or_default();
        let velocity = motion.map_or(Vec3::ZERO, |motion| motion.velocity(now, settings));
        Release3d { pointer, target, device, at, velocity }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn grabs(
    time: Res<Time>,
    settings: Res<GrabSettings>,
    pointers: Query<(Entity, &Pointer)>,
    grabbables: Query<&Grabbable>,
    mut interactions: MessageReader<Interaction3d>,
    mut state: ResMut<Grabs>,
    mut grabbed: MessageWriter<Grab3d>,
    mut released: MessageWriter<Release3d>,
) {
    let now = time.elapsed_secs();
    let state = &mut *state;
    for (entity, pointer) in &pointers {
        let (Some(ray), false) = (pointer.ray, matches!(pointer.mode, PointerMode::Poke { .. })) else { continue };
        let index = state.motion.iter().position(|(moving, _)| *moving == entity).unwrap_or_else(|| {
            state.motion.push((entity, Motion::default()));
            state.motion.len() - 1
        });
        state.motion[index].1.push(now, ray.origin, &settings);
    }
    for interaction in interactions.read().filter(|interaction| !matches!(interaction.mode, PointerMode::Poke { .. })) {
        let (pointer, target) = (interaction.pointer, interaction.target);
        match interaction.phase {
            Phase::Down if grabbables.get(target).is_ok_and(|grabbable| grabbable.enabled) && state.holder(target).is_none() && state.held(pointer).is_none() => {
                state.held.push((pointer, target, interaction.device));
                grabbed.write(Grab3d { pointer, target, device: interaction.device });
            }
            Phase::Up => {
                if let Some(index) = state.held.iter().position(|(holder, held, _)| *holder == pointer && *held == target) {
                    released.write(state.release(index, now, &settings));
                    state.held.swap_remove(index);
                }
            }
            _ => {}
        }
    }
    // A pointer that went away lets go; a thing that went away is held no more.
    while let Some(index) = state.held.iter().position(|(pointer, ..)| !pointers.contains(*pointer)) {
        released.write(state.release(index, now, &settings));
        state.held.swap_remove(index);
    }
    state.held.retain(|(_, target, _)| grabbables.contains(*target));
    state.motion.retain(|(pointer, _)| pointers.contains(*pointer));
}
