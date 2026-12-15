//! A hand closed around what it holds (`fauri_input_core::ViewerGrasps`): while the application
//! says a hand holds a thing, the hand that is drawn stops copying the tracked fingers. It is
//! the hand of `hand` on the tracked wrist, closed on the thing joint by joint (`close`); the
//! result is [`HandState::shown`](crate::HandState), which the hand visuals draw instead of
//! the tracked joints. The fingers close from where they are and open back to the tracked
//! hand over a moment ([`CLOSE_RATE`], [`BLEND_RATE`]), and the curls shown are reported back
//! in `ViewerGrasps::curls` for the other players' view of this hand.
//!
//! Closing a hand on a thing's surface points is done off the frame, once per thing and place
//! in the hand (`ready`), with the points in a grid (`near`): taking a thing costs the frame
//! nothing. An application says what its hands may take when the things appear
//! (`ViewerGrasps::ahead`), so those poses are ready long before.

pub mod close;
pub mod hand;
mod near;
mod ready;

use bevy::prelude::*;
use bevy_mod_xr::hands::{HAND_JOINT_COUNT, HandBone};
use fauri_input_core::{Handedness, ViewerGrasps, ViewerScale};

use crate::{HANDS, Joint, XrHands, curls::finger_curls};

pub use close::{FINGER_RADIUS, closed};
pub use hand::HandPose;
use ready::Poses;

/// How fast the fingers go to the closed pose, and the drawn hand between the tracked one and
/// it (1 / seconds).
pub const CLOSE_RATE: f32 = 14.0;
pub const BLEND_RATE: f32 = 16.0;

/// The world joints of `hand` in `pose` on a wrist at `wrist` (its scale is the viewer's).
pub fn joints(hand: Handedness, wrist: &Transform, pose: &HandPose) -> [Joint; HAND_JOINT_COUNT] {
    hand::local(hand, pose, wrist.scale.x).map(|joint| Joint {
        position: wrist.translation + wrist.rotation * joint.position,
        rotation: wrist.rotation * joint.rotation,
        radius: joint.radius,
    })
}

/// One side's closing: the pose drawn now and how much of it is drawn (0: the tracked hand).
#[derive(Default)]
pub(crate) struct Closing {
    pose: HandPose,
    weight: f32,
}

pub(crate) fn show_grasps(
    time: Res<Time>,
    scale: Res<ViewerScale>,
    mut grasps: ResMut<ViewerGrasps>,
    mut hands: ResMut<XrHands>,
    mut closing: Local<[Closing; 2]>,
    mut poses: Local<Poses>,
) {
    let delta = time.delta_secs();
    // Grasps said ahead: their poses are on their way before a hand takes them.
    if !grasps.ahead.is_empty() {
        for (hand, grasp) in std::mem::take(&mut grasps.ahead) {
            poses.pose(hand, &grasp, scale.0);
        }
    }
    for (index, hand) in HANDS.into_iter().enumerate() {
        let state = &mut closing[index];
        let Some(tracked) = hands.sides[index].joints else {
            state.weight = 0.0;
            clear(&mut hands, &mut grasps, index);
            continue;
        };
        if state.weight <= 0.0 {
            state.pose = hand::read(&tracked);
        }
        // A pose still being worked out: the tracked hand until it is there.
        match grasps.sides[index].as_ref().and_then(|grasp| poses.pose(hand, grasp, scale.0)) {
            Some(target) => {
                state.pose = state.pose.toward(target, 1.0 - (-CLOSE_RATE * delta).exp());
                state.weight = (state.weight + BLEND_RATE * delta).min(1.0);
            }
            None => state.weight = (state.weight - BLEND_RATE * delta).max(0.0),
        }
        if state.weight <= 0.0 {
            clear(&mut hands, &mut grasps, index);
            continue;
        }
        let wrist = tracked[HandBone::Wrist as usize];
        let wrist = Transform { translation: wrist.position, rotation: wrist.rotation, scale: Vec3::splat(scale.0) };
        let closed = joints(hand, &wrist, &state.pose);
        let share = state.weight * state.weight * (3.0 - 2.0 * state.weight);
        let shown = std::array::from_fn(|joint| Joint {
            position: tracked[joint].position.lerp(closed[joint].position, share),
            rotation: tracked[joint].rotation.slerp(closed[joint].rotation, share),
            radius: tracked[joint].radius,
        });
        hands.sides[index].shown = Some(shown);
        let (real, held) = (finger_curls(&tracked), state.pose.curls());
        let curls = Some(std::array::from_fn(|finger| real[finger] + (held[finger] - real[finger]) * share));
        if grasps.curls[index] != curls {
            grasps.curls[index] = curls;
        }
    }
}

fn clear(hands: &mut XrHands, grasps: &mut ViewerGrasps, index: usize) {
    if hands.sides[index].shown.is_some() {
        hands.sides[index].shown = None;
    }
    if grasps.curls[index].is_some() {
        grasps.curls[index] = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::skeleton;
    use fauri_input_core::{GraspShape, HandGrasp};

    #[test]
    fn the_shown_hand_closes_on_the_tracked_wrist_and_opens_back() {
        let mut app = App::new();
        app.init_resource::<Time>().init_resource::<XrHands>().init_resource::<ViewerGrasps>().insert_resource(ViewerScale(1.0)).add_systems(Update, show_grasps);
        let wrist = Transform::from_xyz(0.2, 1.0, -0.3).with_rotation(Quat::from_rotation_y(0.4));
        app.world_mut().resource_mut::<XrHands>().sides[1].joints = Some(skeleton(Handedness::Right, &wrist, [0.0; 5], false));
        let step = |app: &mut App, frames: usize| {
            for _ in 0..frames {
                app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(16));
                app.update();
            }
        };
        step(&mut app, 2);
        assert!(app.world().resource::<XrHands>().sides[1].shown.is_none());
        let handle = HandGrasp { shape: GraspShape::Round { axis: 0, radius: 0.02, half: 0.1 }, position: Vec3::new(0.0, -0.035, -0.085), rotation: Quat::IDENTITY };
        // Said ahead: the pose is worked out by the time the hand takes it.
        app.world_mut().resource_mut::<ViewerGrasps>().ahead.push((Handedness::Right, handle.clone()));
        step(&mut app, 1);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(app.world().resource::<ViewerGrasps>().ahead.is_empty() && app.world().resource::<XrHands>().sides[1].shown.is_none());
        app.world_mut().resource_mut::<ViewerGrasps>().sides[1] = Some(handle.clone());
        step(&mut app, 40);
        let target = closed(Handedness::Right, &handle, 1.0).curls();
        let curls = app.world().resource::<ViewerGrasps>().curls[1].expect("the curls shown");
        assert!(curls.iter().zip(target).all(|(a, b)| (a - b).abs() < 0.02) && curls[2] > 0.4, "{curls:?} for {target:?}");
        let hands = app.world().resource::<XrHands>();
        let shown = hands.sides[1].shown.expect("a closed hand");
        assert!(shown[HandBone::Wrist as usize].position.distance(wrist.translation) < 1e-5);
        let tip = |joints: &[Joint; HAND_JOINT_COUNT]| joints[HandBone::MiddleTip as usize].position;
        assert!(tip(&shown).distance(tip(&hands.sides[1].joints.unwrap())) > 0.05, "the fingers are not the tracked ones");
        assert!(hands.sides[0].shown.is_none());
        app.world_mut().resource_mut::<ViewerGrasps>().sides[1] = None;
        step(&mut app, 10);
        assert!(app.world().resource::<XrHands>().sides[1].shown.is_none() && app.world().resource::<ViewerGrasps>().curls[1].is_none());
    }
}
