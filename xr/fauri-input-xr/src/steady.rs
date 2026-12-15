//! A tracked hand made steady, between the device and everything that reads [`XrHands`]
//! (as Meta's First Steps does it, `HandTrackingFilterComponent`):
//!
//! * **A hand that hardly moves does not shake.** The wrist shown goes only part of the way to
//!   the tracked one while they are close ([`NEAR`] to [`FAR`] apart, [`TURN_NEAR`] to
//!   [`TURN_FAR`] turned) and all of the way beyond: small noise is damped, a real motion is
//!   not delayed. The fingers move with the wrist shown, as they are tracked.
//! * **A hand not seen well coasts.** A frame without the hand, with the very same wrist as
//!   the frame before (tracking stood still) or with a wrist that cannot have moved so
//!   ([`MAX_SPEED`], [`MAX_ACCELERATION`]) is a bad one: the hand goes on as it last went,
//!   slowing down, for up to [`COAST_SECONDS`], and is said to be coasting
//!   ([`HandState::coasting`](crate::HandState)) - what reads the hand takes no decision from
//!   it then. Seen again, it comes back to the tracked hand over [`BACK_SECONDS`].
//!
//! Lengths are a real hand's (metres): in the world they are that times `ViewerScale`.

use bevy::prelude::*;
use bevy_mod_xr::hands::{HAND_JOINT_COUNT, HandBone};

use crate::Joint;

/// The wrist shown stays [`HOLD`] of the way back from the tracked one when they are [`NEAR`]
/// apart or less, and is the tracked one from [`FAR`] on (a frame at [`RATE`] frames a second).
const NEAR: f32 = 0.002;
const FAR: f32 = 0.01;
const HOLD: f32 = 0.875;
/// The same for its turn (degrees).
const TURN_NEAR: f32 = 0.5;
const TURN_FAR: f32 = 3.0;
const TURN_HOLD: f32 = 0.75;
const RATE: f32 = 72.0;
/// No wrist goes faster (metres a second) or changes its speed faster (metres a second, a
/// second) than this: such a frame is tracking gone wrong.
const MAX_SPEED: f32 = 20.0;
const MAX_ACCELERATION: f32 = 1000.0;
/// A hand not seen well goes on for this long (seconds), no faster than [`COAST_SPEED`]
/// (metres a second), keeping [`COAST_KEEPS`] of its speed every frame.
const COAST_SECONDS: f32 = 0.3;
const COAST_SPEED: f32 = 0.8;
const COAST_KEEPS: f32 = 0.96;
/// Seen again, the hand is back at the tracked one after this long (seconds).
const BACK_SECONDS: f32 = 0.1;

type Joints = [Joint; HAND_JOINT_COUNT];

/// One hand's steadying, frame by frame.
#[derive(Default)]
pub(crate) struct Steady {
    /// The wrist as it is shown, and the joints given out last.
    shown: Option<(Vec3, Quat)>,
    last: Option<Joints>,
    /// The tracked wrist a frame ago and how it went then (world units a second).
    before: Option<(Vec3, Vec3)>,
    /// How the hand goes on when it coasts; for how long it has; how long until it is back.
    velocity: Vec3,
    coasted: f32,
    back: f32,
}

/// How much of the way to the tracked value the shown one goes in `delta` seconds when they
/// are `apart`.
fn share(apart: f32, near: f32, far: f32, hold: f32, delta: f32) -> f32 {
    let stays = hold * (1.0 - ((apart - near) / (far - near)).clamp(0.0, 1.0));
    1.0 - stays.powf(delta * RATE)
}

impl Steady {
    /// Whether a wrist tracked at `at` can be where the hand is, `delta` seconds on.
    fn plausible(&self, at: Vec3, delta: f32, scale: f32) -> bool {
        let Some((was, went)) = self.before else { return true };
        let velocity = (at - was) / delta;
        at != was && velocity.length() <= MAX_SPEED * scale && (velocity - went).length() / delta <= MAX_ACCELERATION * scale
    }

    /// The next frame, `delta` seconds on, with these joints tracked: the joints to use, and
    /// whether the hand coasts.
    pub(crate) fn next(&mut self, tracked: Option<Joints>, delta: f32, scale: f32) -> (Option<Joints>, bool) {
        let delta = delta.max(1e-4);
        let wrist = tracked.map(|joints| joints[HandBone::Wrist as usize]);
        let good = wrist.filter(|wrist| self.plausible(wrist.position, delta, scale));
        let went = wrist.zip(self.before).map_or(Vec3::ZERO, |(wrist, (was, _))| (wrist.position - was) / delta);
        self.before = wrist.map(|wrist| (wrist.position, went));
        let Some((joints, wrist)) = tracked.zip(good) else {
            return self.coast(delta, scale);
        };
        let (at, turn) = match self.shown {
            Some((at, turn)) => {
                // Back from coasting: the rest of the way evenly over the time left.
                let most = if self.back > 0.0 { (delta / self.back).min(1.0) } else { 1.0 };
                self.back = (self.back - delta).max(0.0);
                let moved = share(at.distance(wrist.position) / scale, NEAR, FAR, HOLD, delta).min(most);
                let turned = share(turn.angle_between(wrist.rotation).to_degrees(), TURN_NEAR, TURN_FAR, TURN_HOLD, delta).min(most);
                (at.lerp(wrist.position, moved), turn.slerp(wrist.rotation, turned))
            }
            None => (wrist.position, wrist.rotation),
        };
        let by = turn * wrist.rotation.inverse();
        let steady = joints.map(|joint| Joint { position: at + by * (joint.position - wrist.position), rotation: (by * joint.rotation).normalize(), radius: joint.radius });
        self.velocity = self.velocity.lerp(went, 0.5);
        (self.shown, self.last, self.coasted) = (Some((at, turn)), Some(steady), 0.0);
        (Some(steady), false)
    }

    fn coast(&mut self, delta: f32, scale: f32) -> (Option<Joints>, bool) {
        let Some(last) = self.last.filter(|_| self.coasted < COAST_SECONDS) else {
            *self = Self { before: self.before, ..default() };
            return (None, false);
        };
        self.velocity = (self.velocity * COAST_KEEPS.powf(delta * RATE)).clamp_length_max(COAST_SPEED * scale);
        let step = self.velocity * delta;
        let coasted = last.map(|joint| Joint { position: joint.position + step, ..joint });
        self.shown = self.shown.map(|(at, turn)| (at + step, turn));
        (self.last, self.coasted, self.back) = (Some(coasted), self.coasted + delta, BACK_SECONDS);
        (Some(coasted), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::skeleton;
    use fauri_input_core::Handedness;

    const FRAME: f32 = 1.0 / 72.0;

    fn hand(at: Vec3) -> Option<Joints> {
        Some(skeleton(Handedness::Right, &Transform::from_translation(at), [0.0; 5], false))
    }

    fn wrist(joints: Option<Joints>) -> Vec3 {
        joints.expect("a hand")[HandBone::Wrist as usize].position
    }

    #[test]
    fn a_shaking_hand_is_steadied_and_a_moving_one_is_not_delayed() {
        let mut steady = Steady::default();
        let rest = Vec3::new(0.2, 1.0, -0.3);
        assert_eq!(wrist(steady.next(hand(rest), FRAME, 1.0).0), rest);
        // A millimetre of noise either way: a fraction of it is left.
        let mut most: f32 = 0.0;
        for frame in 0..40 {
            let noise = Vec3::X * if frame % 2 == 0 { 0.001 } else { -0.001 };
            let (joints, coasting) = steady.next(hand(rest + noise), FRAME, 1.0);
            most = most.max(wrist(joints).distance(rest));
            assert!(!coasting);
        }
        assert!(most < 0.0003, "{most}");
        // A reach: the hand shown is there with it, and the fingers come along.
        let far = rest + Vec3::X * 0.05;
        let joints = steady.next(hand(far), FRAME, 1.0).0;
        assert!(wrist(joints).distance(far) < 1e-6);
        let tip = joints.unwrap()[HandBone::MiddleTip as usize].position;
        assert!(tip.distance(hand(far).unwrap()[HandBone::MiddleTip as usize].position) < 1e-5);
    }

    #[test]
    fn a_hand_not_seen_well_coasts_and_comes_back() {
        let mut steady = Steady::default();
        let mut at = Vec3::new(0.0, 1.0, -0.3);
        for _ in 0..10 {
            at += Vec3::X * 0.02;
            assert!(!steady.next(hand(at), FRAME, 1.0).1);
        }
        // Lost in a swing: it goes on the same way, slower, and is said to coast.
        let (joints, coasting) = steady.next(None, FRAME, 1.0);
        let step = wrist(joints).x - at.x;
        assert!(coasting && step > 0.005 && step < 0.02, "{step}");
        // A frame that cannot be (half a metre away) and a frame that stood still: bad ones.
        let mut jumped = Steady::default();
        jumped.next(hand(at), FRAME, 1.0);
        assert!(jumped.next(hand(at + Vec3::Y * 0.5), FRAME, 1.0).1);
        let mut still = Steady::default();
        assert!(!still.next(hand(at), FRAME, 1.0).1 && still.next(hand(at), FRAME, 1.0).1);
        // Seen again a little off: it is back there within a tenth of a second, not at once.
        let mut steady = Steady::default();
        steady.next(hand(at), FRAME, 1.0);
        steady.next(hand(at + Vec3::X * 0.02), FRAME, 1.0);
        steady.next(None, FRAME, 1.0);
        let back = at + Vec3::new(0.1, 0.1, 0.0);
        steady.next(hand(back - Vec3::Y * 0.004), FRAME, 1.0);
        let (first, coasting) = steady.next(hand(back), FRAME, 1.0);
        assert!(!coasting && wrist(first).distance(back) > 0.05);
        let mut last = first;
        for step in 1..9 {
            last = steady.next(hand(back + Vec3::Y * 0.004 * step as f32), FRAME, 1.0).0;
        }
        assert!(wrist(last).distance(back + Vec3::Y * 0.032) < 0.01);
        // Gone for long: no hand.
        let mut gone = Steady::default();
        gone.next(hand(at), FRAME, 1.0);
        assert!((0..30).map(|_| gone.next(None, FRAME, 1.0)).last().unwrap().0.is_none());
    }
}
