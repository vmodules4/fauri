//! The headset's part of the viewer layer of `fauri-input-core`:
//!
//! * [`ViewerKind::Headset`];
//! * [`Viewer`] on an entity of its own ([`XrViewer`], a root entity whose `Transform` is the
//!   head): the middle of the eyes with the head's rotation, in the world through the tracking
//!   root. The eyes are the views located last frame (`bevy_mod_openxr` locates them in
//!   `PostUpdate`), so in `PreUpdate` the head is a frame old, as the hand rays' shoulders
//!   are. A headset is never focused: the player leans in;
//! * [`ViewCamera`] on both eye cameras as they appear;
//! * [`ViewerHand`] left and right, from [`XrHands`] after the pointers ran (they decide near /
//!   far): the wrist joint as the pose, the curls of [`crate::curls`], the pinch, a controller's grip,
//!   and as the
//!   pointing ray the one that acts - the controller's aim or the hand ray when far, the index
//!   fingertip (along the finger) when near; whether it coasts (`steady`); the palm joint as the palm (a controller held
//!   without hand joints: its aim pose's origin).
//!
//! A controller held without hand joints (a runtime without `XR_EXT_hand_tracking_data_source`)
//! points and pinches with its trigger, but the hand has no pose and no curls: `pose: None`
//! means "not tracked, animate it" to applications, which is what such a hand needs. With
//! joints (Quest reports the hand holding the controller) the hand is tracked as any other.

use bevy::prelude::*;
use bevy_mod_xr::{
    camera::XrCamera,
    hands::HandBone,
    session::{XrState, XrTrackingRoot},
};
use fauri_input_core::{Handedness, ViewCamera, Viewer, ViewerHand};

use crate::{ActiveSource, HANDS, HandState, XrHands, curls::finger_curls, side_index};

/// The headset's [`Viewer`] entity.
#[derive(Component)]
pub struct XrViewer;

/// The headset's [`ViewerHand`] entities.
#[derive(Component)]
pub struct XrViewerHand;

/// The head: the middle of the eyes, turned halfway between them. `None` without eyes.
pub fn head_pose(eyes: &[Transform]) -> Option<Transform> {
    let (first, last) = (eyes.first()?, eyes.last()?);
    let translation = eyes.iter().map(|eye| eye.translation).sum::<Vec3>() / eyes.len() as f32;
    Some(Transform::from_translation(translation).with_rotation(first.rotation.slerp(last.rotation, 0.5)))
}

/// One hand of the viewer layer from the sampled state of its side.
pub fn viewer_hand(hand: Handedness, side: &HandState) -> ViewerHand {
    let joints = side.joints.as_ref();
    let pose = side.joint(HandBone::Wrist).map(|wrist| Transform::from_translation(wrist.position).with_rotation(wrist.rotation));
    let controller = || side.controller.map(|(aim, _)| Ray3d::new(aim.translation, aim.forward()));
    let fingertip = || {
        let (tip, distal) = side.joint(HandBone::IndexTip).zip(side.joint(HandBone::IndexDistal))?;
        Some(Ray3d::new(tip.position, Dir3::new(tip.position - distal.position).unwrap_or(Dir3::NEG_Z)))
    };
    let pointing = match side.source {
        ActiveSource::None => None,
        _ if side.near => fingertip().or_else(controller),
        ActiveSource::Controller => controller(),
        ActiveSource::Hand => side.hand_ray,
    };
    let palm = match side.source {
        ActiveSource::None => None,
        _ => side.joint(HandBone::Palm).map(|palm| palm.position).or(side.controller.map(|(aim, _)| aim.translation)),
    };
    ViewerHand { hand, pose, pointing, palm, coasting: side.coasting, pinch: side.pinch, grip: (side.source == ActiveSource::Controller).then_some(side.grip), curls: joints.map(finger_curls) }
}

pub(crate) fn spawn_viewer(mut commands: Commands) {
    commands.spawn((Name::new("XR viewer"), XrViewer, Viewer::default()));
    for hand in HANDS {
        commands.spawn((Name::new(format!("XR viewer hand {hand:?}")), XrViewerHand, ViewerHand::new(hand)));
    }
}

pub(crate) fn tag_view_cameras(mut commands: Commands, cameras: Query<Entity, (With<XrCamera>, Without<ViewCamera>)>) {
    for camera in &cameras {
        commands.entity(camera).insert(ViewCamera);
    }
}

type Eyes<'w, 's> = Query<'w, 's, (&'static XrCamera, &'static Transform), Without<XrViewer>>;
type Root<'w, 's> = Query<'w, 's, &'static Transform, (With<XrTrackingRoot>, Without<XrViewer>)>;

pub(crate) fn sync_viewer(state: Option<Res<XrState>>, root: Root, eyes: Eyes, mut viewer: Query<(&mut Viewer, &mut Transform), With<XrViewer>>) {
    if !matches!(state.as_deref(), Some(XrState::Running)) {
        return;
    }
    let mut located: Vec<(u32, Transform)> = eyes.iter().map(|(camera, transform)| (camera.0, *transform)).collect();
    located.sort_by_key(|(index, _)| *index);
    let located: Vec<Transform> = located.into_iter().map(|(_, eye)| eye).collect();
    let Some(head) = head_pose(&located) else { return };
    // The root is a root entity: its `Transform` is already this frame's (a seat may just have
    // moved it). The head is a pose: the root's scale moves it, but is not its own.
    let pose = root.single().copied().unwrap_or_default().mul_transform(head).with_scale(Vec3::ONE);
    for (mut viewer, mut transform) in &mut viewer {
        viewer.set_if_neq(Viewer { pose, focused: false });
        transform.set_if_neq(pose);
    }
}

pub(crate) fn sync_hands(hands: Res<XrHands>, mut viewer_hands: Query<&mut ViewerHand, With<XrViewerHand>>) {
    for mut current in &mut viewer_hands {
        let hand = current.hand;
        current.set_if_neq(viewer_hand(hand, &hands.sides[side_index(hand)]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skeleton::skeleton;

    #[test]
    fn the_head_is_between_the_eyes() {
        let turn = Quat::from_rotation_y(0.4);
        let left = Transform::from_xyz(-0.032, 1.6, 0.0).with_rotation(turn * Quat::from_rotation_y(0.02));
        let right = Transform::from_xyz(0.032, 1.6, 0.0).with_rotation(turn * Quat::from_rotation_y(-0.02));
        let head = head_pose(&[left, right]).unwrap();
        assert!(head.translation.distance(Vec3::new(0.0, 1.6, 0.0)) < 1e-6 && head.rotation.angle_between(turn) < 1e-3);
        assert!(head_pose(&[]).is_none());
    }

    #[test]
    fn a_hand_points_with_what_acts() {
        let wrist = Transform::from_xyz(0.2, 1.0, -0.3);
        let joints = skeleton(Handedness::Right, &wrist, [0.0, 0.0, 1.0, 1.0, 1.0], false);
        let ray = Ray3d::new(Vec3::new(0.2, 1.0, -0.4), Dir3::NEG_Z);
        let mut side = HandState { source: ActiveSource::Hand, joints: Some(joints), hand_ray: Some(ray), pinch: 0.4, ..default() };
        let far = viewer_hand(Handedness::Right, &side);
        assert_eq!((far.pointing, far.pinch, far.grip), (Some(ray), 0.4, None));
        assert!(far.pose.unwrap().translation.distance(wrist.translation) < 1e-6);
        assert_eq!(far.palm, Some(joints[HandBone::Palm as usize].position));
        let curls = far.curls.expect("tracked fingers");
        assert!(curls[1] < 0.01 && curls[2] > 0.99, "{curls:?}");
        side.near = true;
        let tip = joints[HandBone::IndexTip as usize].position;
        assert_eq!(viewer_hand(Handedness::Right, &side).pointing.map(|ray| ray.origin), Some(tip));
        // A controller without hand joints: it points and presses, the hand is not tracked.
        let aim = Transform::from_xyz(0.1, 1.0, 0.0).looking_to(Vec3::X, Vec3::Y);
        let held = HandState { source: ActiveSource::Controller, controller: Some((aim, 0.8)), pinch: 0.8, grip: 0.6, ..default() };
        let hand = viewer_hand(Handedness::Left, &held);
        assert!(hand.pose.is_none() && hand.curls.is_none() && hand.grip == Some(0.6));
        assert_eq!(hand.palm, Some(aim.translation));
        assert!(hand.pointing.unwrap().direction.distance(Vec3::X) < 1e-6);
        assert!(viewer_hand(Handedness::Left, &HandState::default()).pointing.is_none());
    }
}
