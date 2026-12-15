//! Finger curls from tracked joints: how far each finger is bent, 0 straight to 1 curled, for
//! the viewer layer (`ViewerHand::curls`) and anything that animates a hand from a few numbers.
//!
//! A finger's bend is the sum of the angles between its consecutive bones (base to tip: at the
//! knuckle, the middle and the last joint; the thumb's at its two outer joints), measured on
//! joint positions only, so it does not depend on any runtime's joint axes. A relaxed open hand
//! still bends a little ([`STRAIGHT`]) and a fist reaches about [`CURLED`]; the curl maps that
//! range to 0..1. It is a measure of bending, not a pose: a thumb laid across the palm without
//! bending reads straight, a finger bent backwards reads as bent.

use bevy::prelude::*;
use bevy_mod_xr::hands::HAND_JOINT_COUNT;

use crate::Joint;

/// Total bend (degrees) read as 0: the thumb, the other fingers.
pub const STRAIGHT: [f32; 2] = [10.0, 15.0];
/// Total bend (degrees) read as 1.
pub const CURLED: [f32; 2] = [100.0, 220.0];

/// The joints of finger `finger` (0 thumb .. 4 little) from its base to its tip, as indices of
/// `HandBone` (the thumb has no intermediate joint).
pub fn finger_joints(finger: usize) -> std::ops::RangeInclusive<usize> {
    if finger == 0 {
        2..=5
    } else {
        let first = 6 + 5 * (finger - 1);
        first..=first + 4
    }
}

/// The range of finger `finger` (degrees): straight and curled.
pub fn bend_range(finger: usize) -> (f32, f32) {
    let kind = usize::from(finger > 0);
    (STRAIGHT[kind], CURLED[kind])
}

/// The total bend (radians) along joint positions from base to tip.
pub fn total_bend(positions: &[Vec3]) -> f32 {
    let bones: Vec<Vec3> = positions.windows(2).filter_map(|pair| (pair[1] - pair[0]).try_normalize()).collect();
    bones.windows(2).map(|pair| pair[0].angle_between(pair[1])).sum()
}

/// Curls of the five fingers, thumb to little finger.
pub fn finger_curls(joints: &[Joint; HAND_JOINT_COUNT]) -> [f32; 5] {
    std::array::from_fn(|finger| {
        let positions: Vec<Vec3> = finger_joints(finger).map(|index| joints[index].position).collect();
        let (straight, curled) = bend_range(finger);
        ((total_bend(&positions).to_degrees() - straight) / (curled - straight)).clamp(0.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::skeleton;
    use fauri_input_core::Handedness;

    #[test]
    fn joint_ranges_cover_the_fingers() {
        assert_eq!(finger_joints(0), 2..=5);
        assert_eq!(finger_joints(1), 6..=10);
        assert_eq!(finger_joints(4), 21..=25);
    }

    #[test]
    fn bends_add_up_along_the_finger() {
        let straight = [Vec3::ZERO, Vec3::NEG_Z, Vec3::NEG_Z * 2.0];
        assert!(total_bend(&straight).abs() < 1e-6);
        // Two right angles: forward, down, back.
        let hook = [Vec3::ZERO, Vec3::NEG_Z, Vec3::new(0.0, -1.0, -1.0), Vec3::new(0.0, -1.0, 0.0)];
        assert!((total_bend(&hook) - std::f32::consts::PI).abs() < 1e-5);
    }

    #[test]
    fn curls_read_back_from_a_bent_skeleton() {
        let wrist = Transform::from_xyz(0.3, 1.1, -0.4).with_rotation(Quat::from_euler(EulerRot::YXZ, 0.7, -0.4, 0.2));
        for hand in [Handedness::Left, Handedness::Right] {
            for curls in [[0.0; 5], [1.0; 5], [0.3, 1.0, 0.0, 0.5, 0.8]] {
                let read = finger_curls(&skeleton(hand, &wrist, curls, false));
                for (read, wanted) in read.iter().zip(curls) {
                    assert!((read - wanted).abs() < 1e-3, "{hand:?} {curls:?}: read {read:?}");
                }
            }
        }
    }
}
