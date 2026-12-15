//! Headless checks of taking and throwing, through the whole interaction layer.

use bevy::prelude::*;
use fauri_input_core::{Grab3d, Grabbable, Grabs, Handedness, InteractPlugin, Interactable, Pointer, PointerDevice, Release3d};

#[derive(Resource, Default)]
struct Log {
    grabs: Vec<Entity>,
    releases: Vec<Release3d>,
}

fn record(mut grabs: MessageReader<Grab3d>, mut releases: MessageReader<Release3d>, mut log: ResMut<Log>) {
    log.grabs.extend(grabs.read().map(|grab| grab.target));
    log.releases.extend(releases.read().copied());
}

/// A can at the origin and a pinch pointer; the clock steps 10 ms a frame.
fn app() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, InteractPlugin)).init_resource::<Log>().add_systems(Update, record);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(10)));
    let can = app.world_mut().spawn((Interactable::cuboid(Vec3::splat(0.05)), Grabbable::default())).id();
    let hand = app.world_mut().spawn(Pointer::pinch(PointerDevice::XrHandPinch(Handedness::Right), 0.03)).id();
    (app, can, hand)
}

fn hand_at(app: &mut App, hand: Entity, at: Option<Vec3>, pressed: bool) {
    let mut pointer = app.world_mut().get_mut::<Pointer>(hand).unwrap();
    pointer.ray = at.map(|at| Ray3d::new(at, Dir3::NEG_Z));
    pointer.pressed = pressed;
    app.update();
}

#[test]
fn a_pinch_takes_a_thing_and_a_swing_throws_it() {
    let (mut app, can, hand) = app();
    hand_at(&mut app, hand, Some(Vec3::ZERO), false);
    hand_at(&mut app, hand, Some(Vec3::ZERO), true);
    assert_eq!(app.world().resource::<Log>().grabs, vec![can]);
    assert_eq!(app.world().resource::<Grabs>().holder(can), Some(hand));
    // Far from where it was taken the hand still holds it; it swings at 5 m/s and opens.
    for _ in 0..30 {
        hand_at(&mut app, hand, Some(Vec3::Y), true);
    }
    for step in 1..=10 {
        hand_at(&mut app, hand, Some(Vec3::new(0.05 * step as f32, 1.0, 0.0)), true);
    }
    assert!(app.world().resource::<Log>().releases.is_empty());
    hand_at(&mut app, hand, Some(Vec3::new(0.5, 1.0, 0.0)), false);
    let log = app.world().resource::<Log>();
    let [release] = log.releases[..] else { panic!("{:?}", log.releases) };
    assert_eq!((release.target, release.pointer), (can, hand));
    assert!(release.at.distance(Vec3::new(0.5, 1.0, 0.0)) < 1e-5);
    assert!(release.velocity.distance(Vec3::X * 5.0) < 0.3, "{}", release.velocity);
    assert_eq!(app.world().resource::<Grabs>().holder(can), None);
}

#[test]
fn a_hand_lost_from_sight_lets_go_and_a_disabled_thing_is_not_taken() {
    let (mut app, can, hand) = app();
    hand_at(&mut app, hand, Some(Vec3::ZERO), false);
    hand_at(&mut app, hand, Some(Vec3::ZERO), true);
    hand_at(&mut app, hand, None, true);
    assert_eq!(app.world().resource::<Log>().releases.len(), 1);

    app.world_mut().get_mut::<Grabbable>(can).unwrap().enabled = false;
    hand_at(&mut app, hand, Some(Vec3::ZERO), false);
    hand_at(&mut app, hand, Some(Vec3::ZERO), true);
    assert_eq!(app.world().resource::<Log>().grabs, vec![can]);
}
