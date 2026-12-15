//! Reads the devices into [`XrHands`] every frame.

use bevy::prelude::*;
use bevy_mod_openxr::session::OxrSession;
use bevy_mod_xr::{
    camera::XrCamera,
    hands::{HAND_JOINT_COUNT, HandBone, LeftHand, RightHand, XrHandBoneRadius},
    session::{XrState, XrTrackingRoot},
    spaces::XrSpaceLocationFlags,
};
use fauri_input_core::{Handedness, ViewerScale};

use crate::{
    PINCH_STRENGTH_CLOSED, PINCH_STRENGTH_OPEN, SHOULDER_OFFSET,
    actions::{AimSpace, PointerActions},
    hand_state::{ActiveSource, HANDS, HandState, Joint, XrHands, side_index},
    steady::Steady,
};

type JointQuery<'w, 's, Side, Other> = Query<
    'w,
    's,
    (&'static HandBone, &'static Transform, &'static XrHandBoneRadius, &'static XrSpaceLocationFlags),
    (With<Side>, Without<Other>),
>;

/// Reads controllers and hand joints into [`XrHands`] (world space: through the tracking root,
/// so scaled by `ViewerScale` as it is) and picks each side's active source.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sample_devices(
    state: Option<Res<XrState>>,
    actions: Option<Res<PointerActions>>,
    session: Option<Res<OxrSession>>,
    root: Query<&GlobalTransform, With<XrTrackingRoot>>,
    head: Query<&Transform, With<XrCamera>>,
    aims: Query<(&AimSpace, &Transform, &XrSpaceLocationFlags)>,
    left: JointQuery<LeftHand, RightHand>,
    right: JointQuery<RightHand, LeftHand>,
    scale: Res<ViewerScale>,
    time: Res<Time>,
    mut hands: ResMut<XrHands>,
    mut steady: Local<[Steady; 2]>,
) {
    let scale = scale.0;
    if !matches!(state.as_deref(), Some(XrState::Running)) {
        for side in &mut hands.sides {
            *side = HandState::default();
        }
        return;
    }
    // Poses are tracking-space and the rig can be moved, so go through the tracking root here
    // rather than wait a frame for transform propagation.
    let root = root.single().copied().unwrap_or_default();
    let to_world = |local: &Transform| root.mul_transform(*local).compute_transform();
    let head = head.iter().next().map(to_world);

    for hand in HANDS {
        let index = side_index(hand);
        let side = &mut hands.sides[index];

        let aim = aims
            .iter()
            .find(|(space, _, flags)| space.0 == hand && flags.position_tracked && flags.rotation_tracked)
            .map(|(_, transform, _)| to_world(transform));
        let trigger = actions.as_ref().zip(session.as_ref()).and_then(|(actions, session)| {
            actions.select[index]
                .state(session, openxr::Path::NULL)
                .ok()
                .filter(|state| state.is_active)
                .map(|state| state.current_state)
        });
        side.controller = aim.zip(trigger);
        let grip = actions.as_ref().zip(session.as_ref()).and_then(|(actions, session)| {
            actions.grip[index].state(session, openxr::Path::NULL).ok().filter(|state| state.is_active).map(|state| state.current_state)
        });

        let mut joints = [None; HAND_JOINT_COUNT];
        let mut read = |(bone, transform, radius, flags): (
            &HandBone,
            &Transform,
            &XrHandBoneRadius,
            &XrSpaceLocationFlags,
        )| {
            if flags.position_tracked {
                let world = to_world(transform);
                joints[*bone as usize] =
                    Some(Joint { position: world.translation, rotation: world.rotation, radius: radius.0 * scale });
            }
        };
        match hand {
            Handedness::Left => left.iter().for_each(&mut read),
            Handedness::Right => right.iter().for_each(&mut read),
        }
        let tracked = joints.iter().all(Option::is_some).then(|| joints.map(|joint| joint.expect("checked")));
        // A hand on a controller is posed by the controller: steady as it is.
        (side.joints, side.coasting) = if side.controller.is_some() {
            steady[index] = Steady::default();
            (tracked, false)
        } else {
            steady[index].next(tracked, time.delta_secs(), scale)
        };

        side.hand_ray = side.joints.as_ref().map(|joints| {
            let at = |bone: HandBone| joints[bone as usize].position;
            let origin = (at(HandBone::IndexProximal) + at(HandBone::ThumbProximal)) * 0.5;
            let fallback = at(HandBone::IndexProximal) - at(HandBone::Wrist);
            let direction = match head {
                Some(head) => {
                    let yaw = Quat::from_rotation_y(head.rotation.to_euler(EulerRot::YXZ).0);
                    let sign = if hand == Handedness::Left { -1.0 } else { 1.0 };
                    let shoulder =
                        head.translation + yaw * Vec3::new(sign * SHOULDER_OFFSET.x, SHOULDER_OFFSET.y, 0.0) * scale;
                    origin - shoulder
                }
                None => fallback,
            };
            Ray3d::new(origin, Dir3::new(direction).or_else(|_| Dir3::new(fallback)).unwrap_or(Dir3::NEG_Z))
        });

        // One source per hand: the controller while the runtime reports it active, else the
        // tracked hand (on Quest the two hand over to each other).
        side.source = if side.controller.is_some() {
            ActiveSource::Controller
        } else if side.joints.is_some() {
            ActiveSource::Hand
        } else {
            ActiveSource::None
        };
        side.pinch = match side.source {
            ActiveSource::Controller => side.controller.map_or(0.0, |(_, trigger)| trigger),
            ActiveSource::Hand => side
                .joints
                .as_ref()
                .map_or(0.0, |joints| pinch_strength(thumb_point(joints, HandBone::IndexTip), joints[HandBone::IndexTip as usize].position, scale)),
            ActiveSource::None => 0.0,
        };
        side.grip = if side.source == ActiveSource::Controller { grip.unwrap_or(0.0) } else { 0.0 };
    }
}

/// The point of the thumb's last bone nearest the tip of a finger: a pinch is as closed with
/// the fingertip a little down the thumb as on its tip (`FingerPinchGrabAPI` of the Meta
/// Interaction SDK), so a pinch that slides in a swing does not open.
pub(crate) fn thumb_point(joints: &[Joint; HAND_JOINT_COUNT], finger: HandBone) -> Vec3 {
    let (from, to, tip) = (joints[HandBone::ThumbDistal as usize].position, joints[HandBone::ThumbTip as usize].position, joints[finger as usize].position);
    let along = to - from;
    from + along * ((tip - from).dot(along) / along.length_squared().max(1e-9)).clamp(0.0, 1.0)
}

/// 0..1 pinch strength from the thumb and index tips, in a world `scale` times a real hand.
pub(crate) fn pinch_strength(thumb: Vec3, index: Vec3, scale: f32) -> f32 {
    let distance = thumb.distance(index) / scale;
    ((PINCH_STRENGTH_OPEN - distance) / (PINCH_STRENGTH_OPEN - PINCH_STRENGTH_CLOSED)).clamp(0.0, 1.0)
}
