//! The sampled state of both hands, published as [`XrHands`].

use bevy::prelude::*;
use bevy_mod_xr::hands::{HAND_JOINT_COUNT, HandBone};
use fauri_input_core::Handedness;

/// Which device currently speaks for a hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveSource {
    #[default]
    None,
    Controller,
    Hand,
}

#[derive(Debug, Clone, Copy)]
pub struct Joint {
    pub position: Vec3,
    pub rotation: Quat,
    pub radius: f32,
}

/// World-space snapshot of one side, refreshed every frame before the pointers.
#[derive(Debug, Clone, Default)]
pub struct HandState {
    pub source: ActiveSource,
    /// Controller aim pose (ray along -Z) and trigger value, while the controller is tracked.
    pub controller: Option<(Transform, f32)>,
    /// Tracked hand joints, indexed by [`HandBone`].
    pub joints: Option<[Joint; HAND_JOINT_COUNT]>,
    /// Far-pointing ray of the tracked hand.
    pub hand_ray: Option<Ray3d>,
    /// 0..1: index pinch of the hand, or the trigger of the controller - whichever is active.
    pub pinch: f32,
    /// 0..1: the grip of the controller (the squeeze under the middle finger) while it is the
    /// active source; a bare hand has none.
    pub grip: f32,
    /// The hand is not seen well this frame: its joints are carried on from where it last was
    /// (`steady`). What reads it takes no decision from such a frame.
    pub coasting: bool,
    /// Direct touch is on and the ray is off: the fingertip is next to something interactive.
    pub near: bool,
    /// The joints to draw instead of the tracked ones: the hand closed around what it holds
    /// (`grasp`). Input goes on reading [`Self::joints`].
    pub shown: Option<[Joint; HAND_JOINT_COUNT]>,
}

impl HandState {
    /// The joints the hand is drawn with: the closed hand's while it holds something.
    pub fn drawn(&self) -> Option<&[Joint; HAND_JOINT_COUNT]> {
        self.shown.as_ref().or(self.joints.as_ref())
    }

    pub fn joint(&self, bone: HandBone) -> Option<Joint> {
        self.joints.as_ref().map(|joints| joints[bone as usize])
    }
}

#[derive(Resource, Debug, Default)]
pub struct XrHands {
    pub sides: [HandState; 2],
}

impl XrHands {
    pub fn side(&self, hand: Handedness) -> &HandState {
        &self.sides[side_index(hand)]
    }
}

/// Index of a hand in [`XrHands::sides`].
pub fn side_index(hand: Handedness) -> usize {
    match hand {
        Handedness::Left => 0,
        Handedness::Right => 1,
    }
}

pub const HANDS: [Handedness; 2] = [Handedness::Left, Handedness::Right];
