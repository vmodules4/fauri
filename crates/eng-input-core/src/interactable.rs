//! Interactables: the shapes pointers can hit and their feedback counters.

use bevy::prelude::*;

/// Something pointers can hit. The shape is an oriented box in the entity's local space; its
/// local +Z face is the "front" that poke pointers push.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component, Default)]
#[require(InteractState, Transform)]
pub struct Interactable {
    pub center: Vec3,
    pub half_extents: Vec3,
    pub enabled: bool,
    /// Poke only: how far (local units along -Z) a fingertip pushes the front face in before
    /// it selects. 0 selects on touch (a flat surface, e.g. a game board); a button's key travel
    /// makes it a physical push button.
    pub poke_travel: f32,
}

impl Default for Interactable {
    fn default() -> Self {
        Self::cuboid(Vec3::splat(0.05))
    }
}

impl Interactable {
    pub fn cuboid(half_extents: Vec3) -> Self {
        Self {
            center: Vec3::ZERO,
            half_extents,
            enabled: true,
            poke_travel: 0.0,
        }
    }

    pub fn with_poke_travel(mut self, travel: f32) -> Self {
        self.poke_travel = travel;
        self
    }

    pub fn with_center(mut self, center: Vec3) -> Self {
        self.center = center;
        self
    }

    pub(crate) fn front_z(&self) -> f32 {
        self.center.z + self.half_extents.z
    }
}

/// How many pointers currently hover / press an interactable (for visual feedback).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct InteractState {
    pub hovered: u8,
    pub pressed: u8,
    /// How far a fingertip currently pushes the front face in (local units, at most
    /// [`Interactable::poke_travel`]).
    pub push: f32,
}
