//! Headless runs: effects are started, take their looks, play out to nothing.

use std::time::Duration;

use bevy::{ecs::system::RunSystemOnce, prelude::*, time::TimeUpdateStrategy};
use fauri_graphics_core::Part;

use super::table;
use crate::{Flight, FxAssets, FxCall, FxLook, FxLooks, FxParams, FxPlugin, Glow, Particle, Ribbon, spawn};

fn count<C: Component>(world: &mut World) -> usize {
    world.query::<&C>().iter(world).count()
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, FxPlugin { table: "fx" }));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)));
    app.insert_resource(Assets::<StandardMaterial>::default());
    let mut meshes = Assets::<Mesh>::default();
    let assets = FxAssets::new(table(), &mut meshes, |_| Handle::default(), |_| Handle::default());
    app.insert_resource(meshes).insert_resource(assets);
    app
}

/// Code 1 is red and breaks into fragments, code 2 has a model of one part.
fn give_looks(app: &mut App) -> Handle<StandardMaterial> {
    let shard = app.world_mut().resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial::default());
    let part = Part { mesh: Handle::default(), material: Handle::default(), transform: Transform::default(), spin: 0.0 };
    app.world_mut().resource_mut::<FxLooks>().replace([
        (1, FxLook { tint: [1.0, 0.0, 0.0], shard: Some(shard.clone()), parts: Vec::new() }),
        (2, FxLook { tint: [1.0; 3], shard: None, parts: vec![part] }),
    ]);
    shard
}

fn start(app: &mut App, names: &[&str], scale: f32) -> Entity {
    let root = app.world_mut().spawn(Transform::default()).id();
    let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    app.world_mut()
        .run_system_once(move |mut commands: Commands, looks: Res<FxLooks>, mut params: FxParams| {
            let call = FxCall { at: Vec3::new(1.0, 2.0, 0.0), to: Vec3::new(4.0, 2.0, 0.0), time: 0.3, arc: 0.5, scale, tint: Some(1), item: Some(2) };
            for name in &names {
                spawn(&mut commands, &looks, &mut params, root, name, &call);
            }
        })
        .unwrap();
    root
}

#[test]
fn effects_take_their_looks_and_play_out() {
    let mut app = app();
    let shard = give_looks(&mut app);
    start(&mut app, &["pop", "break", "fly", "twice", "streaks"], 1.0);
    let world = app.world_mut();
    // pop 5 + break 3 fragments and 2 sprites + twice (pop again) 5 + streaks 4.
    assert_eq!(count::<Particle>(world), 19);
    assert_eq!((count::<Glow>(world), count::<Flight>(world), count::<Ribbon>(world)), (2, 1, 1));
    let fragments = world.query::<(&Particle, &MeshMaterial3d<StandardMaterial>)>().iter(world).filter(|(_, material)| material.0 == shard).count();
    assert_eq!(fragments, 3);
    // The tinted sprites are red; the carried model is the flight's child.
    let red = world.resource::<Assets<StandardMaterial>>().iter().filter(|(_, material)| material.base_color == Color::srgba(1.0, 0.0, 0.0, 1.0)).count();
    assert_eq!(red, 1);
    let carried = world.query_filtered::<&Children, With<Flight>>().iter(world).map(|children| children.len()).sum::<usize>();
    assert_eq!(carried, 1);
    assert!(world.resource::<FxAssets>().unknown_names().is_empty());

    // The flight takes 0.3 s, shedding sparks, and starts a pop where it lands.
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(count::<Flight>(app.world_mut()), 0);
    for _ in 0..100 {
        app.update();
    }
    let world = app.world_mut();
    assert_eq!((count::<Particle>(world), count::<Glow>(world), count::<Ribbon>(world)), (0, 0, 0));
}

#[test]
fn without_looks_effects_are_white_and_carry_nothing() {
    let mut app = app();
    start(&mut app, &["break", "fly"], 1.0);
    let world = app.world_mut();
    // No fragment material: the fragments are left out, the sprites stay.
    assert_eq!(count::<Particle>(world), 2);
    // The tinted sprites and the ribbon (two textures, two materials).
    let white = world.resource::<Assets<StandardMaterial>>().iter().filter(|(_, material)| material.base_color == Color::srgba(1.0, 1.0, 1.0, 1.0)).count();
    assert_eq!(white, 2);
    assert_eq!(world.query_filtered::<&Children, With<Flight>>().iter(world).count(), 0);
}

#[test]
fn an_unknown_effect_is_reported_once_and_ignored() {
    let mut app = app();
    start(&mut app, &["no_such_effect", "no_such_effect"], 1.0);
    let world = app.world_mut();
    assert_eq!(count::<Particle>(world) + count::<Glow>(world) + count::<Flight>(world), 0);
    assert_eq!(world.resource::<FxAssets>().unknown_names().len(), 1);
}

#[test]
fn scale_grows_what_is_marked() {
    let mut app = app();
    start(&mut app, &["pop", "twice", "streaks"], 1.8);
    let world = app.world_mut();
    // pop's glow grows to 2.0 times the call's scale; `twice` starts it at a scale of its own.
    let mut ends: Vec<f32> = world.query::<&Glow>().iter(world).map(|glow| glow.scale.1).collect();
    ends.sort_by(f32::total_cmp);
    assert_eq!(ends, [2.0 * 1.8, 2.0 * 2.0]);
    let streaks: Vec<Vec3> = world.query::<&Particle>().iter(world).filter(|particle| particle.stretched).map(|particle| particle.base).collect();
    assert_eq!(streaks.len(), 4);
    assert!(streaks.iter().all(|base| *base == Vec3::new(1.6 * 1.8, 0.35 * 1.8, 1.0)));
    // `front` applies to effects the application starts, not to those another effect starts.
    let mut glow_z: Vec<f32> = world.query::<(&Glow, &Transform)>().iter(world).map(|(_, transform)| transform.translation.z).collect();
    glow_z.sort_by(f32::total_cmp);
    assert_eq!(glow_z, [0.0, 0.3]);
}
