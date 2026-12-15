//! Rigid bodies by [Avian](https://github.com/avianphysics/avian): bodies that collide with
//! the scene and with each other, turn by what hits them, rub, roll and fall asleep.
//!
//! * [`PhysicsPlugin`]: Avian's plugins at a gravity, stepped once a frame by the frame's
//!   time (no more than [`PhysicsPlugin::longest_step`] of it: a slow frame slows the bodies
//!   down instead of asking for more steps, which would make the next frame slower still).
//!   [`PhysicsLoad`] says what the steps cost.
//! * [`Statics`]: what is solid in a scene, taken from its colliders as authored
//!   ([`Statics::add_authored`]) or its meshes as drawn ([`Statics::add_drawn`]): each such
//!   entity becomes a static body with a collider of its own, so a hit names it. Meshes
//!   made to be looked at are redrawn coarsely.
//! * [`hull_of`], [`trimesh_of`]: a mesh as a collider, for a body that moves and for one
//!   that does not, in no more corners or triangles than asked.
//! * [`Impacts`] on a body: every time it starts touching something an [`Impact`] says what,
//!   where and how fast.
//!
//! The application spawns the bodies themselves with Avian's components ([`avian`]).

mod impact;
mod mesh;
mod statics;

use avian3d::prelude::*;
use bevy::prelude::*;

/// Avian's components and resources.
pub use avian3d::prelude as avian;
pub use impact::{Impact, Impacts};
pub use mesh::{hull_of, trimesh_of};
pub use statics::{StaticSources, Statics};

pub struct PhysicsPlugin {
    /// The longest time one step simulates (seconds).
    pub longest_step: f64,
    /// World units a second squared, down.
    pub gravity: f32,
    /// How many times a step solves its contacts: more is stiffer stacks at more cost.
    pub substeps: u32,
    /// A body slow enough (its `SleepThreshold`) for this long (seconds) falls asleep.
    pub sleep_seconds: f32,
}

impl Default for PhysicsPlugin {
    fn default() -> Self {
        Self { longest_step: 1.0 / 45.0, gravity: 9.81, substeps: 6, sleep_seconds: 0.3 }
    }
}

/// The longest time one step simulates (seconds).
#[derive(Resource, Debug, Clone, Copy)]
struct LongestStep(f64);

/// What the physics cost: the last step and the longest one since the application last set
/// `worst` to zero (milliseconds), and how many contacts they solved.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct PhysicsLoad {
    pub last: f32,
    pub worst: f32,
    /// Contacts the last step solved, and the most since `most_contacts` was last set to zero.
    pub contacts: u32,
    pub most_contacts: u32,
    started: Option<std::time::Instant>,
}

impl Plugin for PhysicsPlugin {
    fn build(&self, app: &mut App) {
        // In `PostUpdate`: one step a frame, before the transforms are propagated.
        // Avian writes every body's transform back from its own copy of it, a static one's
        // too - and that copy is of the frame before, so what the scene animates (a lid, a
        // page) would be put back a frame each frame. Only what the physics moves is written
        // (`write_back`).
        app.insert_resource(avian3d::physics_transform::PhysicsTransformConfig { propagate_before_physics: false, position_to_transform: false, ..default() })
            .add_plugins(PhysicsPlugins::new(PostUpdate))
            .insert_resource(LongestStep(self.longest_step))
            .insert_resource(Gravity(Vec3::NEG_Y * self.gravity))
            .insert_resource(SubstepCount(self.substeps))
            .insert_resource(TimeToSleep(self.sleep_seconds))
            .init_resource::<Statics>()
            .init_resource::<PhysicsLoad>()
            .add_message::<Impact>()
            .add_systems(PreUpdate, pace)
            .add_systems(
                PostUpdate,
                (
                    (|mut load: ResMut<PhysicsLoad>| load.started = Some(std::time::Instant::now())).in_set(PhysicsSystems::First),
                    impact::report.after(PhysicsSystems::StepSimulation).before(PhysicsSystems::Last),
                    write_back.in_set(PhysicsSystems::Writeback),
                    measure.in_set(PhysicsSystems::Last),
                ),
            );
    }
}

/// A frame longer than the longest step is simulated slower, as one step of that length.
fn pace(time: Res<Time<Virtual>>, longest: Res<LongestStep>, mut physics: ResMut<Time<Physics>>) {
    let frame = time.delta_secs_f64();
    let speed = if frame > longest.0 { longest.0 / frame } else { 1.0 };
    if physics.relative_speed_f64() != speed {
        physics.set_relative_speed_f64(speed);
    }
}

/// The transforms of the bodies the physics moved, under their parents.
fn write_back(mut bodies: Query<(&RigidBody, &mut Transform, &Position, &Rotation, Option<&ChildOf>), Or<(Changed<Position>, Changed<Rotation>)>>, parents: Query<&GlobalTransform>) {
    for (body, mut transform, position, rotation, parent) in &mut bodies {
        if body.is_static() {
            continue;
        }
        let (at, turned) = match parent.and_then(|parent| parents.get(parent.parent()).ok()) {
            Some(parent) => (parent.affine().inverse().transform_point3(position.0), (parent.to_scale_rotation_translation().1.inverse() * rotation.0).normalize()),
            None => (position.0, rotation.0),
        };
        if transform.translation != at || transform.rotation != turned {
            (transform.translation, transform.rotation) = (at, turned);
        }
    }
}

fn measure(mut load: ResMut<PhysicsLoad>, solver: Option<Res<avian3d::dynamics::solver::SolverDiagnostics>>) {
    if let Some(started) = load.started.take() {
        load.last = started.elapsed().as_secs_f32() * 1000.0;
        load.contacts = solver.map_or(0, |solver| solver.contact_constraint_count);
        load.most_contacts = load.most_contacts.max(load.contacts);
        load.worst = load.worst.max(load.last);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, time::TimeUpdateStrategy};

    use super::*;

    #[derive(Resource, Default)]
    struct Heard(Vec<Impact>);

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default())).init_asset::<Mesh>();
        app.add_plugins(PhysicsPlugin::default()).insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 90.0)));
        app.init_resource::<Heard>().add_systems(Update, |mut impacts: MessageReader<Impact>, mut heard: ResMut<Heard>| heard.0.extend(impacts.read().copied()));
        app.finish();
        app
    }

    #[test]
    fn a_dropped_ball_hits_the_floor_and_falls_asleep_on_it() {
        let mut app = app();
        let floor = app.world_mut().spawn((RigidBody::Static, Collider::cuboid(10.0, 1.0, 10.0), Transform::from_xyz(0.0, -0.5, 0.0))).id();
        let ball = app.world_mut().spawn((RigidBody::Dynamic, Collider::sphere(0.2), Restitution::new(0.3), Impacts, Transform::from_xyz(0.0, 2.0, 0.0))).id();
        for _ in 0..600 {
            app.update();
        }
        let height = app.world().get::<Transform>(ball).unwrap().translation.y;
        assert!((height - 0.2).abs() < 0.02, "it lies on the floor: {height}");
        assert!(app.world().get::<Sleeping>(ball).is_some(), "asleep");
        let first = app.world().resource::<Heard>().0.first().copied().expect("an impact");
        // From 1.8 up it lands at 5.9 a second.
        assert!(first.body == ball && first.other == floor && first.normal.y > 0.99 && (first.speed - 5.9).abs() < 0.4, "{first:?}");
    }

    #[test]
    fn the_physics_leaves_a_static_body_where_the_scene_moves_it() {
        let mut app = app();
        let lid = app.world_mut().spawn((RigidBody::Static, Collider::cuboid(1.0, 0.1, 1.0), Transform::default())).id();
        for step in 1..=20 {
            // The scene's animation, each frame.
            app.world_mut().get_mut::<Transform>(lid).unwrap().translation.x = step as f32 * 0.1;
            app.update();
            assert_eq!(app.world().get::<Transform>(lid).unwrap().translation.x, step as f32 * 0.1, "frame {step}");
        }
        // And the collider follows, a frame behind at most.
        assert!((app.world().get::<Position>(lid).unwrap().x - 2.0).abs() < 0.11);
    }

    #[test]
    fn a_box_knocks_another_one_off_a_table() {
        let mut app = app();
        app.world_mut().spawn((RigidBody::Static, Collider::cuboid(4.0, 1.0, 1.0), Transform::from_xyz(0.0, -0.5, 0.0)));
        let still = app.world_mut().spawn((RigidBody::Dynamic, Collider::cuboid(0.2, 0.2, 0.2), Transform::from_xyz(1.0, 0.1, 0.0))).id();
        let thrown = app.world_mut().spawn((RigidBody::Dynamic, Collider::cuboid(0.2, 0.2, 0.2), Transform::from_xyz(0.0, 0.1, 0.0), LinearVelocity(Vec3::X * 6.0))).id();
        for _ in 0..300 {
            app.update();
        }
        let [still, thrown] = [still, thrown].map(|entity| app.world().get::<Transform>(entity).unwrap().translation);
        assert!(still.x > 1.3 && thrown.x < still.x - 0.19, "bodies push each other and do not pass through: {thrown} {still}");
    }

    #[test]
    fn a_mesh_is_a_hull_or_a_trimesh_unless_it_is_on_the_graphics_card_only() {
        let cube = Mesh::from(Cuboid::new(1.0, 2.0, 3.0));
        assert!(hull_of(&cube, 32).is_some() && trimesh_of(&cube, 400).is_some());
        let lines = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]);
        assert!(hull_of(&lines, 32).is_none() && trimesh_of(&lines, 400).is_none());
    }
}
