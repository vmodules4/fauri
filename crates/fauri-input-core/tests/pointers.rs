//! Headless checks of the interaction layer with scripted pointers: the same code paths a
//! mouse, an XR controller ray, a pinch ray and a poking fingertip go through.

use bevy::prelude::*;
use fauri_input_core::{
    Handedness, InteractPlugin, InteractState, Interactable, Interaction3d, Phase, Pointer, PointerDevice, PointerMode,
    PointerState,
};

#[derive(Resource, Default)]
struct Log(Vec<(Entity, Phase)>);

fn record(mut reader: MessageReader<Interaction3d>, mut log: ResMut<Log>) {
    log.0.extend(reader.read().map(|i| (i.target, i.phase)));
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, InteractPlugin))
        .init_resource::<Log>()
        .add_systems(Update, record);
    app
}

fn phases(app: &mut App) -> Vec<Phase> {
    std::mem::take(&mut app.world_mut().resource_mut::<Log>().0).into_iter().map(|(_, phase)| phase).collect()
}

fn ray(origin: Vec3, direction: Vec3) -> Option<Ray3d> {
    Some(Ray3d::new(origin, Dir3::new(direction).unwrap()))
}

#[test]
fn ray_pointer_hover_press_drag_click() {
    let mut app = app();
    // A 0.2 x 0.1 button facing +Z, one metre in front of the origin.
    let button = app
        .world_mut()
        .spawn((Interactable::cuboid(Vec3::new(0.1, 0.05, 0.01)), Transform::from_xyz(0.0, 0.0, -1.0)))
        .id();
    let pointer = app.world_mut().spawn(Pointer::ray(PointerDevice::XrController(Handedness::Right))).id();
    let mut set = |app: &mut App, r: Option<Ray3d>, pressed: bool| {
        let mut p = app.world_mut().get_mut::<Pointer>(pointer).unwrap();
        p.ray = r;
        p.pressed = pressed;
        app.update();
        // Messages written in PreUpdate are read by `record` in the same frame's Update.
    };

    set(&mut app, ray(Vec3::ZERO, Vec3::new(1.0, 0.0, -1.0)), false);
    assert_eq!(phases(&mut app), vec![]);

    set(&mut app, ray(Vec3::ZERO, Vec3::NEG_Z), false);
    assert_eq!(phases(&mut app), vec![Phase::Enter]);
    assert_eq!(app.world().get::<InteractState>(button).unwrap().hovered, 1);
    let hit = app.world().get::<PointerState>(pointer).unwrap().hover.unwrap();
    assert!((hit.distance - 0.99).abs() < 1e-4, "hits the front face, got {}", hit.distance);

    set(&mut app, ray(Vec3::ZERO, Vec3::NEG_Z), true);
    assert_eq!(phases(&mut app), vec![Phase::Down]);
    assert_eq!(app.world().get::<InteractState>(button).unwrap().pressed, 1);

    // Dragging outside the button keeps it captured and keeps reporting plane positions.
    set(&mut app, ray(Vec3::ZERO, Vec3::new(0.5, 0.0, -1.0)), true);
    assert_eq!(phases(&mut app), vec![Phase::Drag]);

    set(&mut app, ray(Vec3::ZERO, Vec3::NEG_Z), true);
    set(&mut app, ray(Vec3::ZERO, Vec3::NEG_Z), false);
    assert_eq!(phases(&mut app), vec![Phase::Drag, Phase::Up, Phase::Click]);

    // Press, slide off, release elsewhere: no click.
    set(&mut app, ray(Vec3::ZERO, Vec3::NEG_Z), true);
    set(&mut app, ray(Vec3::ZERO, Vec3::new(0.5, 0.0, -1.0)), false);
    assert_eq!(phases(&mut app), vec![Phase::Down, Phase::Up, Phase::Leave]);
}

#[test]
fn nearest_interactable_wins_and_disabled_ones_are_ignored() {
    let mut app = app();
    let far = app.world_mut().spawn((Interactable::cuboid(Vec3::splat(0.1)), Transform::from_xyz(0.0, 0.0, -2.0))).id();
    let near = app.world_mut().spawn((Interactable::cuboid(Vec3::splat(0.1)), Transform::from_xyz(0.0, 0.0, -1.0))).id();
    let mut pointer = Pointer::ray(PointerDevice::Mouse);
    pointer.ray = ray(Vec3::ZERO, Vec3::NEG_Z);
    let pointer = app.world_mut().spawn(pointer).id();
    app.update();
    assert_eq!(app.world().get::<PointerState>(pointer).unwrap().hover.unwrap().entity, near);

    app.world_mut().get_mut::<Interactable>(near).unwrap().enabled = false;
    app.update();
    assert_eq!(app.world().get::<PointerState>(pointer).unwrap().hover.unwrap().entity, far);
}

#[test]
fn fingertip_poke_presses_only_from_the_front() {
    let mut app = app();
    app.world_mut().spawn((Interactable::cuboid(Vec3::new(0.1, 0.05, 0.01)), Transform::from_xyz(0.0, 0.0, -0.5)));
    let finger = app.world_mut().spawn(Pointer::poke(PointerDevice::XrHandPoke(Handedness::Left), 0.008)).id();
    // The front face is at z = -0.49. Move the fingertip along -Z.
    let mut tip = |app: &mut App, z: f32| {
        app.world_mut().get_mut::<Pointer>(finger).unwrap().ray = ray(Vec3::new(0.0, 0.0, z), Vec3::NEG_Z);
        app.update();
    };

    tip(&mut app, -0.3);
    assert_eq!(phases(&mut app), vec![]);
    tip(&mut app, -0.45);
    assert_eq!(phases(&mut app), vec![Phase::Enter]);
    tip(&mut app, -0.485); // sphere surface crosses the face
    let pressed = phases(&mut app);
    assert_eq!(pressed, vec![Phase::Down]);
    tip(&mut app, -0.495);
    assert_eq!(phases(&mut app), vec![Phase::Drag]);
    tip(&mut app, -0.46);
    assert_eq!(phases(&mut app), vec![Phase::Up, Phase::Click]);

    // Coming through from behind must not press.
    tip(&mut app, -0.9);
    phases(&mut app);
    tip(&mut app, -0.52);
    tip(&mut app, -0.495);
    assert!(!phases(&mut app).contains(&Phase::Down));
}

#[test]
fn fingertip_pushes_a_button_through_its_travel() {
    let mut app = app();
    // Front face at z = -0.49, 1 cm of travel.
    let button = app
        .world_mut()
        .spawn((
            Interactable::cuboid(Vec3::new(0.1, 0.05, 0.01)).with_poke_travel(0.01),
            Transform::from_xyz(0.0, 0.0, -0.5),
        ))
        .id();
    let finger = app.world_mut().spawn(Pointer::poke(PointerDevice::XrHandPoke(Handedness::Right), 0.008)).id();
    let mut tip = |app: &mut App, x: f32, z: f32| {
        app.world_mut().get_mut::<Pointer>(finger).unwrap().ray = ray(Vec3::new(x, 0.0, z), Vec3::NEG_Z);
        app.update();
    };
    let push = |app: &App| app.world().get::<InteractState>(button).unwrap().push;
    let state = |app: &App| app.world().get::<PointerState>(finger).unwrap().clone();

    // Far away: only the distance to the button is known.
    tip(&mut app, 0.0, -0.2);
    assert!((state(&app).proximity.unwrap() - 0.29).abs() < 1e-4);
    assert_eq!(phases(&mut app), vec![]);

    tip(&mut app, 0.0, -0.46);
    assert_eq!(phases(&mut app), vec![Phase::Enter]);
    // Touching: the cap follows the finger, nothing is selected yet.
    tip(&mut app, 0.0, -0.487); // sphere surface 5 mm in
    assert_eq!(phases(&mut app), vec![]);
    assert!((push(&app) - 0.005).abs() < 1e-4, "push {}", push(&app));
    // Bottom of the travel: selected, the cap stays at the bottom, the hand is held back.
    tip(&mut app, 0.0, -0.50);
    assert_eq!(phases(&mut app), vec![Phase::Down]);
    assert!((push(&app) - 0.01).abs() < 1e-5);
    let contact = state(&app).contact.unwrap();
    assert!((contact.overshoot() - 0.008).abs() < 1e-4 && contact.normal.distance(Vec3::Z) < 1e-5);
    // Easing off a little does not release; going most of the way back does.
    tip(&mut app, 0.0, -0.489);
    assert_eq!(phases(&mut app), vec![Phase::Drag]);
    tip(&mut app, 0.0, -0.483);
    assert_eq!(phases(&mut app), vec![Phase::Up, Phase::Click]);
    assert!(push(&app) > 0.0);
    tip(&mut app, 0.0, -0.45);
    assert_eq!(push(&app), 0.0);
    phases(&mut app);

    // Sliding in from the side while already below the surface must not press.
    tip(&mut app, 0.3, -0.50);
    tip(&mut app, 0.0, -0.50);
    assert!(!phases(&mut app).contains(&Phase::Down));
    assert!(state(&app).contact.is_none());
}

#[test]
fn activation_gesture_depends_on_pointer_type() {
    let interaction = |mode, phase| Interaction3d {
        pointer: Entity::PLACEHOLDER,
        target: Entity::PLACEHOLDER,
        phase,
        device: PointerDevice::Virtual,
        mode,
        world: Vec3::ZERO,
        local: Vec3::ZERO,
    };
    let ray = PointerMode::Ray { max_distance: 10.0 };
    let poke = PointerMode::Poke { radius: 0.01 };
    assert!(interaction(ray, Phase::Click).is_activate());
    assert!(!interaction(ray, Phase::Down).is_activate());
    assert!(interaction(poke, Phase::Down).is_activate());
    assert!(!interaction(poke, Phase::Click).is_activate());
}
