//! The hand a grasp is drawn with: the skeleton of [`crate::skeleton`] (an adult's hand) with
//! every joint bent on its own. A finger bends at its knuckle, its middle and its last joint;
//! the thumb comes round under the palm ([`HandPose::thumb`]'s first number, 0 beside the palm
//! to 1 pointing down from it) and bends at its two outer joints.
//!
//! Frames follow OpenXR: a joint's -Z runs along its bone toward the tip, +Y out of the back
//! of the finger; the wrist's -Z runs along the hand, +Y out of its back.

use bevy::prelude::*;
use bevy_mod_xr::hands::{HAND_JOINT_COUNT, HandBone};
use fauri_input_core::Handedness;

use crate::{
    Joint,
    curls::finger_joints,
    skeleton::{BASES, PHALANGES},
};

/// How far the joints of a finger bend (radians): the knuckle, the middle, the last.
pub const FINGER_MOST: [f32; 3] = [1.5, 1.85, 1.2];
/// How far the thumb's two outer joints bend (radians).
pub const THUMB_MOST: [f32; 2] = [1.0, 1.35];
/// Where the thumb points once it has come all the way round, in a left hand's wrist frame.
const THUMB_ROUND: Vec3 = Vec3::new(0.1, -1.0, -0.15);

/// The bends of a hand (radians): index to little finger - knuckle, middle, last joint; the
/// thumb - how far round under the palm (0 to 1), then its two outer joints.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HandPose {
    pub fingers: [[f32; 3]; 4],
    pub thumb: [f32; 3],
}

impl HandPose {
    /// This pose `share` of the way to `target`.
    pub fn toward(self, target: Self, share: f32) -> Self {
        let mix = |from: f32, to: f32| from + (to - from) * share;
        Self {
            fingers: std::array::from_fn(|finger| std::array::from_fn(|joint| mix(self.fingers[finger][joint], target.fingers[finger][joint]))),
            thumb: std::array::from_fn(|joint| mix(self.thumb[joint], target.thumb[joint])),
        }
    }

    /// The curls (thumb to little, 0 straight to 1 curled) a hand in this pose reads as.
    pub fn curls(&self) -> [f32; 5] {
        let curl = |bends: &[f32], most: &[f32]| (bends.iter().sum::<f32>() / most.iter().sum::<f32>()).clamp(0.0, 1.0);
        std::array::from_fn(|finger| if finger == 0 { curl(&self.thumb[1..], &THUMB_MOST).max(self.thumb[0] * 0.5) } else { curl(&self.fingers[finger - 1], &FINGER_MOST) })
    }
}

/// The positions of the joints of `finger` (0 thumb .. 4 little) from its base to its tip, and
/// the axis it bends about, in the wrist's frame of a hand `scale` times a real one.
pub fn chain(hand: Handedness, finger: usize, pose: &HandPose, scale: f32) -> (Vec<Vec3>, Vec3) {
    // A right hand is the left one mirrored across the wrist's YZ plane.
    let side = if hand == Handedness::Left { Vec3::ONE } else { Vec3::new(-1.0, 1.0, 1.0) };
    let (base, knuckle) = (BASES[finger].0 * side, BASES[finger].1 * side);
    let lengths = PHALANGES[finger].iter().map(|(length, _)| *length);
    let (mut direction, axis, mut at, bends): (Vec3, Vec3, Vec3, &[f32]) = if finger == 0 {
        // The thumb's first bone swings from beside the palm to pointing down from it.
        let open = (knuckle - base).normalize();
        let direction = open.slerp((THUMB_ROUND * side).normalize(), pose.thumb[0].clamp(0.0, 1.0));
        (direction, direction.cross(Vec3::NEG_Z).normalize(), base + direction * knuckle.distance(base), &pose.thumb[1..])
    } else {
        let direction = (knuckle - base).normalize();
        (direction, direction.cross(Vec3::NEG_Y).normalize(), knuckle, &pose.fingers[finger - 1])
    };
    let mut joints = vec![base * scale, at * scale];
    for (index, length) in lengths.enumerate() {
        direction = Quat::from_axis_angle(axis, bends[index]) * direction;
        at += direction * length;
        joints.push(at * scale);
    }
    (joints, axis)
}

/// The 26 joints of `hand` in `pose`, in the wrist's frame, the hand `scale` times a real one.
pub fn local(hand: Handedness, pose: &HandPose, scale: f32) -> [Joint; HAND_JOINT_COUNT] {
    let mut joints = [Joint { position: Vec3::ZERO, rotation: Quat::IDENTITY, radius: 0.008 }; HAND_JOINT_COUNT];
    for finger in 0..5 {
        let (chain, axis) = chain(hand, finger, pose, scale);
        let indices: Vec<usize> = finger_joints(finger).collect();
        for (place, index) in indices.iter().enumerate() {
            // A joint looks along its bone to the next one; the tip as the bone before it.
            let along = if place + 1 < chain.len() { chain[place + 1] - chain[place] } else { chain[place] - chain[place - 1] };
            let along = along.try_normalize().unwrap_or(Vec3::NEG_Z);
            let rotation = Transform::IDENTITY.looking_to(along, along.cross(axis)).rotation;
            joints[*index] = Joint { position: chain[place], rotation, radius: if place + 1 == chain.len() { 0.006 } else { 0.008 } };
        }
    }
    let middle = (joints[HandBone::MiddleMetacarpal as usize].position + joints[HandBone::MiddleProximal as usize].position) * 0.5;
    joints[HandBone::Palm as usize].position = middle;
    joints
}

/// The pose a tracked hand is in, as far as bends tell: each joint's bend is the angle between
/// the bones it joins; the thumb is taken to be beside the palm.
pub fn read(joints: &[Joint; HAND_JOINT_COUNT]) -> HandPose {
    let bends = |finger: usize| {
        let at: Vec<Vec3> = finger_joints(finger).map(|index| joints[index].position).collect();
        let bones: Vec<Vec3> = at.windows(2).map(|pair| (pair[1] - pair[0]).normalize_or_zero()).collect();
        bones.windows(2).map(|pair| pair[0].angle_between(pair[1])).collect::<Vec<f32>>()
    };
    let mut pose = HandPose::default();
    for finger in 1..5 {
        for (joint, bend) in bends(finger).into_iter().take(3).enumerate() {
            pose.fingers[finger - 1][joint] = bend.min(FINGER_MOST[joint]);
        }
    }
    for (joint, bend) in bends(0).into_iter().take(2).enumerate() {
        pose.thumb[joint + 1] = bend.min(THUMB_MOST[joint]);
    }
    pose
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::skeleton;

    #[test]
    fn an_open_hand_is_the_skeletons_and_bends_fold_it_under_the_palm() {
        for hand in [Handedness::Left, Handedness::Right] {
            let open = local(hand, &HandPose::default(), 1.0);
            let tip = open[HandBone::MiddleTip as usize].position;
            assert!(tip.z < -0.17 && tip.y.abs() < 1e-5, "{tip}");
            let back = open[HandBone::IndexProximal as usize].rotation * Vec3::Y;
            assert!(back.y > 0.99, "+Y out of the back: {back}");
            let fist = local(hand, &HandPose { fingers: [FINGER_MOST; 4], ..default() }, 1.0);
            let tip = fist[HandBone::MiddleTip as usize].position;
            assert!(tip.y < -0.01 && tip.z > -0.11, "folded under the palm: {tip}");
            // Bone lengths stay.
            let length = |joints: &[Joint; HAND_JOINT_COUNT]| joints[HandBone::IndexIntermediate as usize].position.distance(joints[HandBone::IndexProximal as usize].position);
            assert!((length(&fist) - length(&open)).abs() < 1e-6);
            assert!((local(hand, &HandPose::default(), 3.0)[HandBone::MiddleTip as usize].position - open[HandBone::MiddleTip as usize].position * 3.0).length() < 1e-5);
        }
    }

    #[test]
    fn the_thumb_comes_round_under_the_palm() {
        let (beside, _) = chain(Handedness::Left, 0, &HandPose::default(), 1.0);
        let (round, axis) = chain(Handedness::Left, 0, &HandPose { thumb: [1.0, 0.0, 0.0], ..default() }, 1.0);
        assert!(beside[3].x > 0.08 && round[3].y < -0.09 && round[3].x < 0.05, "{:?} {:?}", beside[3], round[3]);
        // Bent there, its tip goes forward under the palm, toward the fingers.
        let (bent, _) = chain(Handedness::Left, 0, &HandPose { thumb: [1.0, 1.0, 1.0], ..default() }, 1.0);
        assert!(bent[3].z < round[3].z - 0.03 && axis.x > 0.9, "{:?} against {:?}", bent[3], round[3]);
        let (right, _) = chain(Handedness::Right, 0, &HandPose { thumb: [1.0, 1.0, 1.0], ..default() }, 1.0);
        assert!((right[3] - bent[3] * Vec3::new(-1.0, 1.0, 1.0)).length() < 1e-6, "mirrored");
    }

    #[test]
    fn bends_read_back_from_joints() {
        let pose = HandPose { fingers: [[0.4, 0.9, 0.3], [0.0; 3], [1.2, 1.5, 1.0], [0.2, 0.1, 0.0]], thumb: [0.0, 0.5, 0.7] };
        let found = read(&local(Handedness::Right, &pose, 3.0));
        for finger in 0..4 {
            for joint in 0..3 {
                assert!((found.fingers[finger][joint] - pose.fingers[finger][joint]).abs() < 1e-3, "{found:?}");
            }
        }
        assert!((found.thumb[1] - 0.5).abs() < 1e-3 && (found.thumb[2] - 0.7).abs() < 1e-3);
        // The skeleton's fist reads as bent fingers, and curls go from 0 to 1.
        let fist = read(&skeleton(Handedness::Left, &Transform::IDENTITY, [0.0, 1.0, 1.0, 1.0, 1.0], false));
        assert!(fist.fingers.iter().all(|finger| finger.iter().sum::<f32>() > 3.0) && fist.curls()[1] > 0.7, "{fist:?}");
        assert_eq!(HandPose::default().curls(), [0.0; 5]);
    }
}
