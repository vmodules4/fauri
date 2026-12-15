//! The near / far switch and the pinch pointer, at a real hand's size and in a world scaled up.

use fauri_input_core::{InteractPlugin, InteractSet, Interactable, Interaction3d, PointerDevice, ViewerScale};

use super::*;
use crate::{FakeHand, XrFakeHands, fake::apply_fake_hands};

#[derive(Resource, Default)]
struct Activated(Vec<(Entity, PointerDevice)>);

fn record(mut reader: MessageReader<Interaction3d>, mut log: ResMut<Activated>) {
    log.0.extend(reader.read().filter(|i| i.is_activate()).map(|i| (i.target, i.device)));
}

fn app(scale: f32, far: bool) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, InteractPlugin))
        .insert_resource(ViewerScale(scale))
        .insert_resource(XrFarRays(far))
        .init_resource::<XrHands>()
        .init_resource::<XrFakeHands>()
        .init_resource::<Activated>()
        .add_systems(Startup, spawn_pointers)
        .add_systems(PreUpdate, (apply_fake_hands, update_pointers).chain().in_set(InteractSet::Input))
        .add_systems(Update, record);
    app
}

/// A right hand, index out, whose index tip is at `tip`, pointing down and ahead.
fn hand_at(scale: f32, tip: Vec3, pinched: bool) -> FakeHand {
    let rotation = Transform::IDENTITY.looking_to(Vec3::new(0.0, -1.0, -1.0), Vec3::Y).rotation;
    let probe = crate::skeleton::skeleton(Handedness::Right, &Transform::from_rotation(rotation).with_scale(Vec3::splat(scale)), [0.4, 0.0, 0.7, 0.8, 0.8], pinched);
    let offset = probe[HandBone::IndexTip as usize].position;
    FakeHand { wrist: Transform::from_translation(tip - offset).with_rotation(rotation), curls: [0.4, 0.0, 0.7, 0.8, 0.8], pinched, aim: None }
}

fn run(scale: f32, far: bool) -> (Vec<(Entity, PointerDevice)>, bool) {
    let mut app = app(scale, far);
    // A wire 3 cm by 1 cm (real), its long side along X.
    let wire = app.world_mut().spawn((Interactable::cuboid(Vec3::new(0.05, 0.005, 0.015) * scale), Transform::from_xyz(0.0, 1.0, -0.5))).id();
    let tip = Vec3::new(0.0, 1.0, -0.5);
    for pinched in [false, false, false, true, true] {
        app.world_mut().resource_mut::<XrFakeHands>().sides[1] = Some(hand_at(scale, tip, pinched));
        app.update();
    }
    let near = app.world().resource::<XrHands>().sides[1].near;
    let log = std::mem::take(&mut app.world_mut().resource_mut::<Activated>().0);
    assert!(log.iter().all(|(target, _)| *target == wire));
    (log, near)
}

#[test]
fn a_pinch_on_a_wire_cuts_it_without_a_ray_at_any_scale() {
    for (scale, far) in [(1.0, true), (3.0, true), (3.0, false)] {
        let (log, near) = run(scale, far);
        assert!(near, "scale {scale}: the hand is near");
        assert_eq!(log.iter().map(|(_, device)| *device).collect::<Vec<_>>(), vec![PointerDevice::XrHandPinch(Handedness::Right)], "scale {scale}");
    }
}

#[test]
fn thresholds_are_a_real_hands_in_a_scaled_world() {
    let scale = 3.0;
    let mut side = HandState { source: ActiveSource::Hand, ..default() };
    let open = hand_at(scale, Vec3::ZERO, false);
    side.joints = Some(crate::skeleton::skeleton(Handedness::Right, &open.wrist.with_scale(Vec3::splat(scale)), open.curls, false));
    // An open hand three times a real one is not pinching, though its tips are 3 x apart.
    assert!(pinch_point(&side, false, scale).is_some_and(|(_, pressed)| !pressed));
    let mut joints = side.joints.unwrap();
    // Thumb tip 15 mm (real) from the index tip: closed at any scale.
    joints[HandBone::ThumbTip as usize].position = joints[HandBone::IndexTip as usize].position + Vec3::X * 0.015 * scale;
    side.joints = Some(joints);
    assert!(pinch_point(&side, false, scale).is_some_and(|(_, pressed)| pressed));
    assert!(pinch_point(&side, false, 1.0).is_some_and(|(_, pressed)| !pressed), "45 mm at a real hand's size is open");
}
