//! The messages gameplay and UI read.

use bevy::prelude::*;

use crate::{PointerDevice, PointerMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Enter,
    Leave,
    Down,
    /// Sent every frame while the pointer is held after `Down` on this target.
    Drag,
    Up,
    /// `Up` while still pointing at the target that received `Down`.
    Click,
}

#[derive(Message, Debug, Clone, Copy)]
pub struct Interaction3d {
    pub pointer: Entity,
    pub target: Entity,
    pub phase: Phase,
    pub device: PointerDevice,
    pub mode: PointerMode,
    pub world: Vec3,
    /// Position in the target's local space. For `Drag` this is the pointer projected onto the
    /// target's (unbounded) front plane, so it keeps tracking outside the target's bounds.
    pub local: Vec3,
}

impl Interaction3d {
    /// The gesture that should fire a button for this pointer type: ray pointers click
    /// (press + release on target), poke pointers fire as soon as the surface is pushed and
    /// pinch pointers as soon as the pinch closes on the target.
    pub fn is_activate(&self) -> bool {
        match self.mode {
            PointerMode::Ray { .. } => self.phase == Phase::Click,
            PointerMode::Poke { .. } | PointerMode::Pinch { .. } => self.phase == Phase::Down,
        }
    }
}
