//! The solid things of a scene as static bodies (the physics never writes their transforms:
//! what the scene animates - a lid, a page - stays the scene's): by the colliders it was
//! authored with
//! (`fauri-scene`: boxes, spheres, capsules, meshes - a convex one as its hull; not triggers, not
//! disabled ones), or by its meshes as drawn. The application says under which entities to
//! look and what to leave out.

use std::collections::HashMap;

use avian3d::prelude::*;
use bevy::{
    ecs::{entity::EntityHashSet, system::SystemParam},
    prelude::*,
};
use fauri_scene::{Axis3, BoxCollider, CapsuleCollider, MeshCollider, SphereCollider};

/// A static mesh is solid in about this many triangles at most, a convex one in this many
/// corners: a body lying on it touches few of them (`mesh`).
const TRIANGLES: usize = 400;
const HULL_CORNERS: usize = 32;

type Authored = (Option<&'static BoxCollider>, Option<&'static SphereCollider>, Option<&'static CapsuleCollider>, Option<&'static MeshCollider>);
/// A part of an entity's collider: where it is in the entity, and its shape.
type Part = (Vec3, Quat, Collider);

/// What [`Statics::add_authored`] and [`Statics::add_drawn`] read.
#[derive(SystemParam)]
pub struct StaticSources<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    authored: Query<'w, 's, Authored>,
    drawn: Query<'w, 's, (&'static Mesh3d, &'static InheritedVisibility)>,
    meshes: Res<'w, Assets<Mesh>>,
    assets: Res<'w, AssetServer>,
}

/// An entity [`Statics`] made solid.
#[derive(Component, Debug, Clone, Copy)]
struct MadeStatic;

/// The entities made solid so far.
#[derive(Resource, Default)]
pub struct Statics {
    /// The meshes of mesh colliders, by asset path: kept loaded.
    kept: HashMap<String, Handle<Mesh>>,
    /// The collider of a mesh, made once: as it is, and as its hull.
    shapes: HashMap<(AssetId<Mesh>, bool), Option<Collider>>,
    made: EntityHashSet,
    /// A mesh was not loaded yet at an adding since this was last set to false: add again.
    pub pending: bool,
}

fn capsule(capsule: &CapsuleCollider) -> Part {
    // Avian's capsule lies along y.
    let turn = match capsule.axis {
        Axis3::X => Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
        Axis3::Y => Quat::IDENTITY,
        Axis3::Z => Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
    };
    (capsule.center, turn, Collider::capsule(capsule.radius, (capsule.height - 2.0 * capsule.radius).max(0.0)))
}

impl Statics {
    /// How many entities are solid.
    pub fn len(&self) -> usize {
        self.made.len()
    }

    pub fn is_empty(&self) -> bool {
        self.made.is_empty()
    }

    /// Makes nothing solid any more (the colliders made of meshes are kept for the next adding).
    pub fn clear(&mut self, commands: &mut Commands) {
        for entity in self.made.drain() {
            if let Ok(mut entity) = commands.get_entity(entity) {
                entity.try_remove::<(MadeStatic, RigidBody, Collider)>();
            }
        }
        self.pending = false;
    }

    /// The collider of a mesh. A mesh that is not loaded yet leaves `pending` set.
    fn known(&mut self, mesh: &Handle<Mesh>, hull: bool, meshes: &Assets<Mesh>) -> Option<Collider> {
        if let Some(known) = self.shapes.get(&(mesh.id(), hull)) {
            return known.clone();
        }
        let Some(data) = meshes.get(mesh) else {
            self.pending = true;
            return None;
        };
        let known = if hull { crate::hull_of(data, HULL_CORNERS) } else { crate::trimesh_of(data, TRIANGLES) };
        self.shapes.insert((mesh.id(), hull), known.clone());
        known
    }

    /// Makes solid the colliders authored on `root` and under it. `skip` leaves out an entity
    /// with all that is under it. Call again while `pending`.
    pub fn add_authored(&mut self, commands: &mut Commands, root: Entity, sources: &StaticSources, skip: impl Fn(Entity) -> bool) {
        self.add(commands, root, sources, skip, |statics, entity, parts| {
            let Ok((boxed, ball, round, mesh)) = sources.authored.get(entity) else { return };
            if let Some(boxed) = boxed.filter(|boxed| boxed.enabled && !boxed.trigger && boxed.size.min_element() > 0.0) {
                parts.push((boxed.center, Quat::IDENTITY, Collider::cuboid(boxed.size.x, boxed.size.y, boxed.size.z)));
            }
            if let Some(ball) = ball.filter(|ball| ball.enabled && !ball.trigger && ball.radius > 0.0) {
                parts.push((ball.center, Quat::IDENTITY, Collider::sphere(ball.radius)));
            }
            if let Some(round) = round.filter(|round| round.enabled && !round.trigger && round.radius > 0.0) {
                parts.push(capsule(round));
            }
            if let Some(mesh) = mesh.filter(|mesh| mesh.enabled && !mesh.trigger && !mesh.mesh.is_empty()) {
                let handle = statics.kept.entry(mesh.mesh.clone()).or_insert_with(|| sources.assets.load(mesh.mesh.clone())).clone();
                parts.extend(statics.known(&handle, mesh.convex, &sources.meshes).map(|collider| (Vec3::ZERO, Quat::IDENTITY, collider)));
            }
        });
    }

    /// Makes solid the visible meshes of `root` and under it, as drawn. `skip` leaves out an
    /// entity with all that is under it. Call again while `pending`.
    pub fn add_drawn(&mut self, commands: &mut Commands, root: Entity, sources: &StaticSources, skip: impl Fn(Entity) -> bool) {
        self.add(commands, root, sources, skip, |statics, entity, parts| {
            if let Ok((mesh, visible)) = sources.drawn.get(entity)
                && visible.get()
            {
                parts.extend(statics.known(&mesh.0, false, &sources.meshes).map(|collider| (Vec3::ZERO, Quat::IDENTITY, collider)));
            }
        });
    }

    fn add(&mut self, commands: &mut Commands, root: Entity, sources: &StaticSources, skip: impl Fn(Entity) -> bool, parts_of: impl Fn(&mut Self, Entity, &mut Vec<Part>)) {
        let mut stack = vec![root];
        let mut parts: Vec<Part> = Vec::new();
        let mut waiting = self.pending;
        while let Some(entity) = stack.pop() {
            if skip(entity) {
                continue;
            }
            stack.extend(sources.children.get(entity).into_iter().flatten());
            if self.made.contains(&entity) {
                continue;
            }
            self.pending = false;
            parts_of(self, entity, &mut parts);
            // With a mesh of its own still loading the entity waits whole.
            if self.pending || parts.is_empty() {
                waiting |= self.pending;
                parts.clear();
                continue;
            }
            let collider = match parts.as_slice() {
                [(center, turn, collider)] if *center == Vec3::ZERO && *turn == Quat::IDENTITY => collider.clone(),
                _ => Collider::compound(parts.clone()),
            };
            parts.clear();
            commands.entity(entity).insert((MadeStatic, RigidBody::Static, collider));
            self.made.insert(entity);
        }
        self.pending = waiting;
    }
}
