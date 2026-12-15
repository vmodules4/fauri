//! A plausible hand skeleton from a wrist pose and five curls: what a fake hand
//! ([`crate::XrFakeHands`]) reports as its tracked joints, so the pointers, the hand visuals and
//! the viewer layer treat it like a real hand. The bends are those [`crate::curls`] reads back.
//!
//! Joint frames follow OpenXR: -Z along the bone toward the fingertip, +Y out of the back of
//! the hand; the wrist's -Z runs along the hand. Sizes are an adult's hand, roughly.

use bevy::prelude::*;
use bevy_mod_xr::hands::{HAND_JOINT_COUNT, HandBone};
use fauri_input_core::Handedness;

use crate::{Joint, curls::{bend_range, finger_joints}};

/// Per finger (thumb to little), in the wrist frame of a left hand (+X toward the thumb):
/// where the metacarpal starts and where the proximal joint (the knuckle) is.
pub(crate) const BASES: [(Vec3, Vec3); 5] = [
    (Vec3::new(0.020, -0.010, -0.025), Vec3::new(0.045, -0.020, -0.055)),
    (Vec3::new(0.012, 0.0, -0.015), Vec3::new(0.022, 0.0, -0.085)),
    (Vec3::new(0.0, 0.0, -0.015), Vec3::new(0.0, 0.0, -0.088)),
    (Vec3::new(-0.012, 0.0, -0.015), Vec3::new(-0.020, 0.0, -0.083)),
    (Vec3::new(-0.024, 0.0, -0.015), Vec3::new(-0.038, 0.0, -0.075)),
];
/// Bone lengths beyond the knuckle (the thumb has two) and how the bend is shared between the
/// joints from the knuckle out.
pub(crate) const PHALANGES: [&[(f32, f32)]; 5] = [
    &[(0.033, 0.5), (0.030, 0.5)],
    &[(0.042, 0.37), (0.025, 0.40), (0.022, 0.23)],
    &[(0.046, 0.37), (0.028, 0.40), (0.023, 0.23)],
    &[(0.043, 0.37), (0.027, 0.40), (0.022, 0.23)],
    &[(0.033, 0.37), (0.019, 0.40), (0.020, 0.23)],
];
/// A pinched thumb tip rests this far from the index tip (a pinch starts at 18 mm).
const PINCH_GAP: f32 = 0.004;

/// The 26 joints of a `hand` with its wrist at `wrist` (world), the fingers bent by `curls`
/// (thumb to little, 0..1); `pinched` brings the thumb tip to the index tip.
pub fn skeleton(hand: Handedness, wrist: &Transform, curls: [f32; 5], pinched: bool) -> [Joint; HAND_JOINT_COUNT] {
    // A right hand is the left one mirrored across the wrist's YZ plane.
    let side = if hand == Handedness::Left { Vec3::ONE } else { Vec3::new(-1.0, 1.0, 1.0) };
    let palm_normal = Vec3::NEG_Y;
    let mut local = [(Vec3::ZERO, Vec3::NEG_Z); HAND_JOINT_COUNT];
    for (finger, ((base, knuckle), phalanges)) in BASES.iter().zip(PHALANGES).enumerate() {
        let (base, knuckle) = (*base * side, *knuckle * side);
        let indices: Vec<usize> = finger_joints(finger).collect();
        let (straight, curled) = bend_range(finger);
        let bend = (straight + curls[finger].clamp(0.0, 1.0) * (curled - straight)).to_radians();
        let mut direction = (knuckle - base).normalize();
        let axis = direction.cross(palm_normal).normalize();
        local[indices[0]] = (base, direction);
        let mut at = knuckle;
        for (index, (length, share)) in indices[1..].iter().zip(phalanges.iter()) {
            direction = Quat::from_axis_angle(axis, bend * share) * direction;
            local[*index] = (at, direction);
            at += direction * *length;
        }
        local[*indices.last().expect("five joints")] = (at, direction);
    }
    if pinched {
        let (index_tip, direction) = local[HandBone::IndexTip as usize];
        local[HandBone::ThumbTip as usize] = (index_tip + palm_normal * PINCH_GAP, direction);
    }
    let middle = (local[HandBone::MiddleMetacarpal as usize].0 + local[HandBone::MiddleProximal as usize].0) * 0.5;
    local[HandBone::Palm as usize] = (middle, Vec3::NEG_Z);
    local[HandBone::Wrist as usize] = (Vec3::ZERO, Vec3::NEG_Z);
    let back = wrist.rotation * Vec3::Y;
    std::array::from_fn(|index| {
        let (position, direction) = local[index];
        let rotation = Transform::IDENTITY.looking_to(wrist.rotation * direction, back).rotation;
        let tip = matches!(index, 5 | 10 | 15 | 20 | 25);
        Joint { position: wrist.transform_point(position), rotation, radius: if tip { 0.006 } else { 0.008 } }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_is_on_the_inner_side() {
        let wrist = Transform::IDENTITY;
        for (hand, sign) in [(Handedness::Left, 1.0), (Handedness::Right, -1.0)] {
            let joints = skeleton(hand, &wrist, [0.0; 5], false);
            let (thumb, little) = (joints[HandBone::ThumbTip as usize].position, joints[HandBone::LittleTip as usize].position);
            assert!(sign * (thumb.x - little.x) > 0.05, "{hand:?}: thumb {thumb}, little {little}");
            assert!(joints[HandBone::MiddleTip as usize].position.z < -0.15, "fingers along -Z");
        }
    }

    #[test]
    fn curled_fingers_bend_toward_the_palm_and_a_pinch_closes() {
        let joints = skeleton(Handedness::Right, &Transform::IDENTITY, [0.0, 1.0, 1.0, 1.0, 1.0], true);
        assert!(joints[HandBone::IndexTip as usize].position.y < -0.02, "the fist folds under the hand");
        let gap = joints[HandBone::ThumbTip as usize].position.distance(joints[HandBone::IndexTip as usize].position);
        assert!(gap < 0.01, "{gap}");
        let index = &joints[HandBone::IndexProximal as usize];
        assert!((index.rotation * Vec3::Y).y > 0.0, "+Y out of the back");
    }
}
