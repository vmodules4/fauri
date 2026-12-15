//! Headless checks of pinch pointers (a hand taking hold of what is next to it) and of the
//! viewer's scale on hand-sized lengths.

use bevy::prelude::*;
use fauri_input_core::{
    Handedness, InteractPlugin, Interactable, Interaction3d, Phase, Pointer, PointerDevice, PointerState, ViewerScale,
};

#[derive(Resource, Default)]
struct Log(Vec<(Entity, Phase, bool)>);

fn record(mut reader: MessageReader<Interaction3d>, mut log: ResMut<Log>) {
    log.0.extend(reader.read().map(|i| (i.target, i.phase, i.is_activate())));
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, InteractPlugin)).init_resource::<Log>().add_systems(Update, record);
    app
}

fn set(app: &mut App, pointer: Entity, at: Vec3, pressed: bool) {
    let mut p = app.world_mut().get_mut::<Pointer>(pointer).unwrap();
    p.ray = Some(Ray3d::new(at, Dir3::NEG_Z));
    p.pressed = pressed;
    app.update();
}

fn activated(app: &mut App) -> Vec<Entity> {
    std::mem::take(&mut app.world_mut().resource_mut::<Log>().0).into_iter().filter(|(_, _, activate)| *activate).map(|(target, _, _)| target).collect()
}

#[test]
fn a_pinch_takes_the_nearest_and_the_smallest_it_is_inside() {
    let mut app = app();
    // A case with a wire lying on it and a second wire 6 cm to the side.
    let case = app.world_mut().spawn((Interactable::cuboid(Vec3::new(0.3, 0.05, 0.2)), Transform::from_xyz(0.0, 0.0, -0.5))).id();
    let wire = app.world_mut().spawn((Interactable::cuboid(Vec3::new(0.1, 0.005, 0.005)), Transform::from_xyz(0.0, 0.05, -0.5))).id();
    let other = app.world_mut().spawn((Interactable::cuboid(Vec3::new(0.1, 0.005, 0.005)), Transform::from_xyz(0.0, 0.05, -0.44))).id();
    let pinch = app.world_mut().spawn(Pointer::pinch(PointerDevice::XrHandPinch(Handedness::Right), 0.03)).id();

    // Inside both the case and the wire: the wire.
    set(&mut app, pinch, Vec3::new(0.02, 0.05, -0.5), false);
    assert_eq!(app.world().get::<PointerState>(pinch).unwrap().hover.map(|hit| hit.entity), Some(wire));
    set(&mut app, pinch, Vec3::new(0.02, 0.05, -0.5), true);
    assert_eq!(activated(&mut app), vec![wire], "the pinch closing acts");
    // Held, drawn a little away (beyond the reach, within the hold): still the wire's.
    set(&mut app, pinch, Vec3::new(0.02, 0.1, -0.5), true);
    assert_eq!(app.world().get::<PointerState>(pinch).unwrap().captured, Some(wire));
    set(&mut app, pinch, Vec3::new(0.02, 0.1, -0.5), false);
    assert!(activated(&mut app).is_empty());

    // Above the case, 1.5 cm over the second wire and farther from the first: the second.
    set(&mut app, pinch, Vec3::new(0.0, 0.07, -0.45), false);
    assert_eq!(app.world().get::<PointerState>(pinch).unwrap().hover.map(|hit| hit.entity), Some(other));
    // Out of reach of everything: nothing.
    set(&mut app, pinch, Vec3::new(0.0, 0.2, -0.45), true);
    assert!(app.world().get::<PointerState>(pinch).unwrap().hover.is_none() && activated(&mut app).is_empty());
    let _ = case;
}

#[test]
fn hand_lengths_grow_with_the_viewer_scale() {
    let mut app = app();
    let button = app.world_mut().spawn((Interactable::cuboid(Vec3::new(0.3, 0.3, 0.01)), Transform::from_xyz(0.0, 0.0, -1.0))).id();
    let finger = app.world_mut().spawn(Pointer::poke(PointerDevice::XrHandPoke(Handedness::Left), 0.015)).id();
    // 15 cm in front of the face: beyond a real hand's hover range...
    set(&mut app, finger, Vec3::new(0.0, 0.0, -0.84), false);
    assert!(app.world().get::<PointerState>(finger).unwrap().hover.is_none());
    // ...within three times it in a world three times a real hand.
    app.insert_resource(ViewerScale(3.0));
    set(&mut app, finger, Vec3::new(0.0, 0.0, -0.84), false);
    assert_eq!(app.world().get::<PointerState>(finger).unwrap().hover.map(|hit| hit.entity), Some(button));
    // And it presses as it reaches the face.
    set(&mut app, finger, Vec3::new(0.0, 0.0, -0.99), false);
    assert_eq!(activated(&mut app), vec![button]);
}
