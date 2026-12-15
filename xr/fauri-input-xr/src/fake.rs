//! Fake hands, for bring-up and scripted runs with nobody in the headset: a side of
//! [`XrFakeHands`] that is set replaces what the devices reported for that hand (between
//! [`XrInputSystems::Sample`](crate::XrInputSystems) and `Pointers`). It becomes a tracked hand
//! with a full skeleton ([`crate::skeleton`]) whose far ray points at `aim`, so the pointers,
//! the near / far switch, the hand visuals and the viewer layer all see a hand like any other,
//! and a pinch presses as a real one does. The hand is a real hand's size times `ViewerScale`.

use bevy::prelude::*;
use bevy_mod_xr::hands::HandBone;
use fauri_input_core::ViewerScale;

use crate::{ActiveSource, HANDS, XrHands, sample::{pinch_strength, thumb_point}, skeleton::skeleton};

/// One fake hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FakeHand {
    /// World pose of the wrist (-Z along the hand, +Y out of its back).
    pub wrist: Transform,
    /// Thumb to little finger, 0 straight to 1 curled.
    pub curls: [f32; 5],
    /// The thumb tip on the index tip: the hand ray presses.
    pub pinched: bool,
    /// What the far ray points at; none: along the hand.
    pub aim: Option<Vec3>,
}

/// The fake hands, left and right; `None` leaves that side to the devices.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct XrFakeHands {
    pub sides: [Option<FakeHand>; 2],
}

pub(crate) fn apply_fake_hands(fake: Res<XrFakeHands>, scale: Res<ViewerScale>, mut hands: ResMut<XrHands>) {
    for (index, fake) in fake.sides.iter().enumerate() {
        let Some(fake) = fake else { continue };
        let joints = skeleton(HANDS[index], &fake.wrist.with_scale(Vec3::splat(scale.0)), fake.curls, fake.pinched);
        let at = |bone: HandBone| joints[bone as usize].position;
        let origin = (at(HandBone::IndexProximal) + at(HandBone::ThumbProximal)) * 0.5;
        let aim = fake.aim.unwrap_or(origin + fake.wrist.forward() * 1.0);
        let side = &mut hands.sides[index];
        side.source = ActiveSource::Hand;
        side.controller = None;
        side.pinch = pinch_strength(thumb_point(&joints, HandBone::IndexTip), at(HandBone::IndexTip), scale.0);
        side.coasting = false;
        side.hand_ray = Some(Ray3d::new(origin, Dir3::new(aim - origin).unwrap_or(Dir3::NEG_Z)));
        side.joints = Some(joints);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fake_hand_replaces_its_side_only() {
        let mut app = App::new();
        app.init_resource::<XrHands>().init_resource::<XrFakeHands>().init_resource::<ViewerScale>().add_systems(Update, apply_fake_hands);
        let target = Vec3::new(0.0, 1.0, -1.0);
        let wrist = Transform::from_xyz(0.2, 1.0, -0.3);
        app.world_mut().resource_mut::<XrFakeHands>().sides[1] = Some(FakeHand { wrist, curls: [0.2; 5], pinched: true, aim: Some(target) });
        app.update();
        let hands = app.world().resource::<XrHands>();
        let (left, right) = (&hands.sides[0], &hands.sides[1]);
        assert_eq!((left.source, right.source), (ActiveSource::None, ActiveSource::Hand));
        let ray = right.hand_ray.expect("a ray");
        let to_target = (target - ray.origin).normalize();
        assert!(ray.direction.distance(to_target) < 1e-5 && right.pinch > 0.99);
        assert!(right.joint(HandBone::Wrist).unwrap().position.distance(wrist.translation) < 1e-6);
        // Three times a real hand in a world scaled by 3, pinching all the same.
        let tip = |hands: &XrHands| hands.sides[1].joint(HandBone::MiddleTip).unwrap().position.distance(wrist.translation);
        let real = tip(app.world().resource::<XrHands>());
        app.insert_resource(ViewerScale(3.0));
        app.update();
        let hands = app.world().resource::<XrHands>();
        assert!((tip(hands) - 3.0 * real).abs() < 1e-4 && hands.sides[1].pinch > 0.99);
    }
}
