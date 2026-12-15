//! Headless checks of fingertip swipes and taps on a swipeable surface, through the whole
//! interaction layer.

use bevy::prelude::*;
use fauri_input_core::{Handedness, InteractPlugin, Interactable, Pointer, PointerDevice, Swipe3d, Swipeable, Swipes, Tap3d};

#[derive(Resource, Default)]
struct Log {
    swipes: Vec<bool>,
    taps: Vec<Entity>,
}

fn record(mut swipes: MessageReader<Swipe3d>, mut taps: MessageReader<Tap3d>, mut log: ResMut<Log>) {
    log.swipes.extend(swipes.read().map(|swipe| swipe.positive));
    log.taps.extend(taps.read().map(|tap| tap.target));
}

/// A page 0.6 wide facing +Z (front face at z = -0.49, 1 cm of travel), swiped along +X, and a
/// fingertip.
fn app() -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, InteractPlugin)).init_resource::<Log>().add_systems(Update, record);
    let page = app
        .world_mut()
        .spawn((Interactable::cuboid(Vec3::new(0.3, 0.2, 0.01)).with_poke_travel(0.01), Swipeable::new(Vec3::X), Transform::from_xyz(0.0, 0.0, -0.5)))
        .id();
    let finger = app.world_mut().spawn(Pointer::poke(PointerDevice::XrHandPoke(Handedness::Right), 0.008)).id();
    (app, page, finger)
}

fn tip(app: &mut App, finger: Entity, x: f32, z: f32) {
    app.world_mut().get_mut::<Pointer>(finger).unwrap().ray = Some(Ray3d::new(Vec3::new(x, 0.0, z), Dir3::NEG_Z));
    app.update();
}

fn log(app: &mut App) -> (Vec<bool>, Vec<Entity>) {
    let mut log = app.world_mut().resource_mut::<Log>();
    (std::mem::take(&mut log.swipes), std::mem::take(&mut log.taps))
}

#[test]
fn a_fingertip_swipes_along_the_page_and_taps_it() {
    let (mut app, page, finger) = app();
    tip(&mut app, finger, 0.1, -0.46);
    // Touching (not pushed through), sliding against the axis: one swipe, then no more.
    for x in [0.1, 0.07, 0.04, 0.01, -0.02, -0.05] {
        tip(&mut app, finger, x, -0.487);
    }
    assert_eq!(log(&mut app), (vec![false], vec![]));
    assert!(app.world().resource::<Swipes>().busy(page), "a fingertip on it");
    // Pushed through at the end of the swipe and let go: not a tap.
    tip(&mut app, finger, -0.05, -0.50);
    tip(&mut app, finger, -0.05, -0.45);
    assert_eq!(log(&mut app), (vec![], vec![]));
}

#[test]
fn a_still_press_is_a_tap() {
    let (mut app, page, finger) = app();
    tip(&mut app, finger, 0.0, -0.46);
    tip(&mut app, finger, 0.0, -0.487);
    tip(&mut app, finger, 0.005, -0.50);
    tip(&mut app, finger, 0.005, -0.45);
    assert_eq!(log(&mut app), (vec![], vec![page]));
}
