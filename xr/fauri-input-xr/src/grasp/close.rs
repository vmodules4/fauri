//! Closing a hand on a thing, joint by joint, the way a hand wraps what it takes: a finger
//! bends at its knuckle until one of its bones meets the thing, then at its middle joint until
//! a bone beyond that meets it, then at its last joint. The thumb takes, of all its poses
//! that stay out of the thing, the one that lies on it with the most bones and is the furthest
//! round under the palm ([`thumb`]): it goes round a handle and rests on a ball. A finger that
//! meets nothing at all (the thing ends before it) takes the bends of the nearest finger that
//! met it, so the hand grips with all its fingers; and none closes far beyond the finger
//! beside it.
//!
//! A bone is a few balls of [`FINGER_RADIUS`] along it; it has met the thing when one of them
//! touches its surface. The hand must start clear of the thing (open, the thing under its
//! palm): the application places it so.

use bevy::prelude::*;
use fauri_input_core::{GraspShape, HandGrasp, Handedness};

use super::{
    hand::{FINGER_MOST, HandPose, THUMB_MOST, chain},
    near::Near,
};

/// Half the thickness of a finger (metres).
pub const FINGER_RADIUS: f32 = 0.009;
/// A joint closes in steps of this (radians), then the last step is halved a few times.
const STEP: f32 = 0.07;
/// Only the part of a thing this near the palm (metres) can be met.
const REACH: f32 = 0.24;
/// The middle of the palm, in the wrist's frame (metres).
const PALM: Vec3 = Vec3::new(0.0, 0.0, -0.07);
/// A finger bends no more than this (radians, all its joints together) beyond the finger
/// beside it, toward the middle one.
const BEYOND: f32 = 0.7;
/// The bends of fingers that close on nothing.
const LOOSE: [f32; 3] = [0.9, 1.1, 0.6];
/// The thumb: how many poses are tried round and at each bend; how deep (in its radii) it may
/// go into the thing; and how near (in its radii) a bone is to count as on it.
const THUMB_TRIES: [usize; 3] = [10, 6, 6];
const THUMB_IN: f32 = 0.35;
const THUMB_ON: f32 = 0.6;
/// The thumb's last joint bends no more than this (radians) beyond the one before it.
const THUMB_TIP: f32 = 0.35;
/// The thumb is not asked how far it is from the thing beyond this many of its radii.
const THUMB_FAR: f32 = 6.0;
/// Where along a bone it is tried.
const ALONG: [f32; 3] = [0.34, 0.67, 1.0];

/// A thing as the hand meets it: its surface points near the palm with the way the surface
/// faces there, in the wrist's frame, or its shape.
struct Thing<'a> {
    grasp: &'a HandGrasp,
    near: Option<Near>,
    far: f32,
}

impl<'a> Thing<'a> {
    fn new(grasp: &'a HandGrasp, scale: f32) -> Self {
        let near = match &grasp.shape {
            GraspShape::Cloud { points, normals, scale: size } => {
                let (palm, reach) = (PALM * scale, REACH * scale);
                let placed = points.iter().zip(normals.iter()).map(|(point, normal)| (grasp.position + grasp.rotation * (*point * *size), grasp.rotation * *normal));
                Some(Near::new(placed.filter(|(point, _)| point.distance_squared(palm) < reach * reach).collect(), FINGER_RADIUS * scale))
            }
            _ => None,
        };
        Self { grasp, near, far: THUMB_FAR * FINGER_RADIUS * scale }
    }

    /// How far `point` is from its surface; negative inside.
    fn gap(&self, point: Vec3) -> f32 {
        self.near.as_ref().map_or_else(|| self.grasp.distance(point), |near| near.gap(point, self.far))
    }

    /// Whether a ball of `radius` at `point` touches it.
    fn touches(&self, point: Vec3, radius: f32) -> bool {
        match &self.near {
            Some(near) => near.touches(point, radius),
            None => self.grasp.distance(point) < radius,
        }
    }

    /// Whether a bone of the chain from joint `from` on touches it.
    fn meets(&self, chain: &[Vec3], from: usize, radius: f32) -> bool {
        chain[from..].windows(2).any(|bone| ALONG.iter().any(|along| self.touches(bone[0].lerp(bone[1], *along), radius)))
    }
}

/// The least bend up to `most` at which `meeting` turns true, and whether it does at all (it
/// is taken to stay true from there; already true unbent: no bend).
fn sweep(most: f32, meeting: impl Fn(f32) -> bool) -> (f32, bool) {
    if meeting(0.0) {
        return (0.0, true);
    }
    let mut clear = 0.0;
    while clear < most {
        let next = (clear + STEP).min(most);
        if meeting(next) {
            let (mut low, mut high) = (clear, next);
            for _ in 0..4 {
                let middle = (low + high) * 0.5;
                if meeting(middle) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            return (high, true);
        }
        clear = next;
    }
    (most, false)
}

/// The pose of `hand` (`scale` times a real one) closed on `grasp`.
pub fn closed(hand: Handedness, grasp: &HandGrasp, scale: f32) -> HandPose {
    let thing = Thing::new(grasp, scale);
    let radius = FINGER_RADIUS * scale;
    let mut pose = HandPose::default();
    let mut met = [false; 4];
    for finger in 0..4 {
        for joint in 0..3 {
            let (bend, touched) = sweep(FINGER_MOST[joint], |bend| {
                let mut tried = pose;
                tried.fingers[finger][joint] = bend;
                // Joint `joint` moves the bones from the one after it on (the chain starts at
                // the base of the palm bone).
                thing.meets(&chain(hand, finger + 1, &tried, scale).0, joint + 1, radius)
            });
            pose.fingers[finger][joint] = bend;
            met[finger] |= touched;
        }
    }
    // Fingers past the end of the thing close with their nearest neighbour that is on it.
    for finger in 0..4 {
        if !met[finger] {
            let nearest = (0..4).filter(|other| met[*other]).min_by_key(|other| other.abs_diff(finger));
            pose.fingers[finger] = nearest.map_or(LOOSE, |other| pose.fingers[other]);
        }
    }
    // Nor does a finger close far beyond the one beside it: where the thing ends or thins
    // under it, it would grab air.
    for (finger, beside) in [(0, 1), (2, 1), (3, 2)] {
        if pose.fingers[finger].iter().sum::<f32>() > pose.fingers[beside].iter().sum::<f32>() + BEYOND {
            pose.fingers[finger] = pose.fingers[beside];
        }
    }
    pose.thumb = thumb(hand, &thing, scale);
    pose
}

/// The thumb's pose on the thing: of the poses tried (round under the palm, and its two bends)
/// that go no deeper into the thing than a third of the thumb's thickness, the one with the
/// most bones on the thing, then the furthest round and the most bent; if all go in, the one
/// that goes in least.
fn thumb(hand: Handedness, thing: &Thing, scale: f32) -> [f32; 3] {
    let radius = FINGER_RADIUS * scale;
    let mut best = (f32::MIN, [0.6, 0.4, 0.4]);
    for round in 0..=THUMB_TRIES[0] {
        for first in 0..=THUMB_TRIES[1] {
            for second in 0..=THUMB_TRIES[2] {
                let tried = [round as f32 / THUMB_TRIES[0] as f32, THUMB_MOST[0] * first as f32 / THUMB_TRIES[1] as f32, THUMB_MOST[1] * second as f32 / THUMB_TRIES[2] as f32];
                // A thumb does not bend at its tip alone.
                if tried[2] > tried[1] + THUMB_TIP {
                    continue;
                }
                let (chain, _) = chain(hand, 0, &HandPose { thumb: tried, ..default() }, scale);
                // The bone in the palm is not tried: it is where the palm is.
                let gaps: Vec<f32> = chain[1..].windows(2).map(|bone| ALONG.iter().map(|along| thing.gap(bone[0].lerp(bone[1], *along)) - radius).fold(f32::MAX, f32::min)).collect();
                let deepest = gaps.iter().copied().fold(f32::MAX, f32::min);
                let score = if deepest < -radius * THUMB_IN {
                    -100.0 + deepest / radius
                } else {
                    let on = gaps.iter().filter(|gap| **gap < radius * THUMB_ON).count() as f32;
                    on * 10.0 + tried[0] * 2.0 + (first + second) as f32 * 0.1
                };
                if score > best.0 {
                    best = (score, tried);
                }
            }
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A handle across the palm, under it: along the wrist's X.
    fn handle(radius: f32, half: f32, x: f32) -> HandGrasp {
        HandGrasp { shape: GraspShape::Round { axis: 0, radius, half }, position: Vec3::new(x, -radius - 0.015, -0.085), rotation: Quat::IDENTITY }
    }

    fn total(pose: &HandPose, finger: usize) -> f32 {
        pose.fingers[finger].iter().sum()
    }

    #[test]
    fn fingers_wrap_a_handle_joint_by_joint() {
        for hand in [Handedness::Left, Handedness::Right] {
            let (thin, thick) = (closed(hand, &handle(0.012, 0.1, 0.0), 1.0), closed(hand, &handle(0.03, 0.1, 0.0), 1.0));
            for finger in 0..4 {
                assert!(total(&thin, finger) > total(&thick, finger) + 0.3, "{hand:?} finger {finger}: {thin:?} against {thick:?}");
                assert!(thick.fingers[finger][0] > 0.2 && thick.fingers[finger][1] > 0.3, "it wraps with more than one joint: {thick:?}");
                // Its bones lie on the handle: none goes into it.
                let (chain, _) = chain(hand, finger + 1, &thick, 1.0);
                let grasp = handle(0.03, 0.1, 0.0);
                let deepest = chain[1..].windows(2).flat_map(|bone| ALONG.map(|along| grasp.distance(bone[0].lerp(bone[1], along)))).fold(f32::MAX, f32::min);
                assert!((FINGER_RADIUS * 0.4..FINGER_RADIUS * 1.01).contains(&deepest), "{hand:?} finger {finger}: {deepest}");
            }
            // The thumb comes round the thin handle and bends under it; it stays out of both.
            assert!(thin.thumb[0] > 0.5 && thin.thumb[1] + thin.thumb[2] > 0.5, "{thin:?}");
            for (pose, grasp) in [(thin, handle(0.012, 0.1, 0.0)), (thick, handle(0.03, 0.1, 0.0))] {
                let (chain, _) = chain(hand, 0, &pose, 1.0);
                let deepest = chain[1..].windows(2).flat_map(|bone| ALONG.map(|along| grasp.distance(bone[0].lerp(bone[1], along)))).fold(f32::MAX, f32::min);
                assert!((FINGER_RADIUS * 0.6..FINGER_RADIUS * 1.7).contains(&deepest), "{hand:?}: the thumb lies on it: {deepest} in {pose:?}");
            }
        }
    }

    #[test]
    fn a_hand_three_times_as_large_closes_the_same_on_a_thing_three_times_as_large() {
        let small = handle(0.02, 0.1, 0.0);
        let large = HandGrasp { shape: GraspShape::Round { axis: 0, radius: 0.06, half: 0.3 }, position: small.position * 3.0, rotation: Quat::IDENTITY };
        let (one, three) = (closed(Handedness::Right, &small, 1.0), closed(Handedness::Right, &large, 3.0));
        assert!((0..4).all(|finger| (total(&one, finger) - total(&three, finger)).abs() < 0.02), "{one:?} {three:?}");
    }

    #[test]
    fn fingers_past_the_end_close_with_their_neighbour_and_a_hand_on_nothing_closes_loosely() {
        // A short handle under the left index and middle fingers (+X) only.
        let short = closed(Handedness::Left, &handle(0.02, 0.012, 0.012), 1.0);
        assert_eq!((short.fingers[2], short.fingers[3]), (short.fingers[1], short.fingers[1]), "{short:?}");
        assert!(total(&short, 0) > 1.0);
        let away = HandGrasp { shape: GraspShape::Ball { radius: 0.02 }, position: Vec3::new(0.0, 0.5, 0.0), rotation: Quat::IDENTITY };
        assert_eq!(closed(Handedness::Left, &away, 1.0).fingers, [LOOSE; 4]);
    }

    #[test]
    fn a_cloud_closes_as_its_shape_does() {
        // The same handle as points on its surface, turned and placed by the grasp.
        let (radius, half) = (0.025, 0.1);
        let (mut points, mut normals) = (Vec::new(), Vec::new());
        for ring in 0..=40 {
            for turn in 0..24 {
                let angle = turn as f32 * std::f32::consts::TAU / 24.0;
                points.push(Vec3::new(radius * angle.cos(), (ring as f32 / 20.0 - 1.0) * half, radius * angle.sin()) * 2.0);
                normals.push(Vec3::new(angle.cos(), 0.0, angle.sin()));
            }
        }
        let shape = handle(radius, half, 0.0);
        let cloud = HandGrasp { shape: GraspShape::Cloud { points: Arc::from(points), normals: Arc::from(normals), scale: Vec3::splat(0.5) }, position: shape.position, rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) };
        let (solid, dotted) = (closed(Handedness::Right, &shape, 1.0), closed(Handedness::Right, &cloud, 1.0));
        for finger in 0..4 {
            assert!((total(&solid, finger) - total(&dotted, finger)).abs() < 0.25, "finger {finger}: {solid:?} against {dotted:?}");
        }
        assert!((solid.thumb[0] - dotted.thumb[0]).abs() < 0.21, "{solid:?} against {dotted:?}");
    }
}
