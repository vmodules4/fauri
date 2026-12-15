//! Taking the solid things of a scene: by the colliders it was authored with (`fauri-scene`:
//! `MeshCollider`, `BoxCollider`, `CapsuleCollider` as a box around it; not triggers, not
//! disabled ones), or by its meshes as drawn. The application says under which entities to
//! look and what to leave out.

use std::sync::Arc;

use bevy::{ecs::system::SystemParam, prelude::*};
use fauri_scene::{Axis3, BoxCollider, CapsuleCollider, MeshCollider};

use super::{Shape, Shapes, Solid, Solids};

type Authored = (Option<&'static BoxCollider>, Option<&'static CapsuleCollider>, Option<&'static MeshCollider>);

/// What [`Solids::add_authored`] and [`Solids::add_drawn`] read.
#[derive(SystemParam)]
pub struct SolidSources<'w, 's> {
    children: Query<'w, 's, &'static Children>,
    globals: Query<'w, 's, &'static GlobalTransform>,
    authored: Query<'w, 's, Authored>,
    drawn: Query<'w, 's, (&'static Mesh3d, &'static InheritedVisibility)>,
    meshes: Res<'w, Assets<Mesh>>,
    assets: Res<'w, AssetServer>,
}

fn capsule(capsule: &CapsuleCollider) -> Option<Shape> {
    let mut half = Vec3::splat(capsule.radius);
    let axis = match capsule.axis {
        Axis3::X => 0,
        Axis3::Y => 1,
        Axis3::Z => 2,
    };
    half[axis] = half[axis].max(capsule.height * 0.5);
    Shape::boxed(capsule.center, half)
}

/// The shape of a mesh, made once. A mesh that is not loaded yet leaves `pending` set.
fn known(shapes: &mut Shapes, pending: &mut bool, mesh: &Handle<Mesh>, meshes: &Assets<Mesh>) -> Option<Arc<Shape>> {
    if let Some(known) = shapes.get(&mesh.id()) {
        return known.clone();
    }
    let Some(data) = meshes.get(mesh) else {
        *pending = true;
        return None;
    };
    let known = Shape::of(data).map(Arc::new);
    shapes.insert(mesh.id(), known.clone());
    known
}

impl Solids {
    /// Forgets the solid things (the shapes made of meshes are kept for the next taking).
    pub fn clear(&mut self) {
        self.solids.clear();
        self.pending = false;
    }

    /// Adds the colliders authored on `root` and under it. `skip` leaves out an entity with
    /// all that is under it.
    pub fn add_authored(&mut self, root: Entity, sources: &SolidSources, skip: impl Fn(Entity) -> bool) {
        self.add(root, sources, skip, |solids, entity, shapes| {
            let Ok((boxed, round, mesh)) = sources.authored.get(entity) else { return };
            if let Some(boxed) = boxed.filter(|boxed| boxed.enabled && !boxed.trigger) {
                shapes.extend(Shape::boxed(boxed.center, boxed.size * 0.5).map(Arc::new));
            }
            if let Some(round) = round.filter(|round| round.enabled && !round.trigger) {
                shapes.extend(capsule(round).map(Arc::new));
            }
            if let Some(mesh) = mesh.filter(|mesh| mesh.enabled && !mesh.trigger && !mesh.mesh.is_empty()) {
                let handle = solids.kept.entry(mesh.mesh.clone()).or_insert_with(|| sources.assets.load(mesh.mesh.clone())).clone();
                shapes.extend(known(&mut solids.shapes, &mut solids.pending, &handle, &sources.meshes));
            }
        });
    }

    /// Adds the visible meshes of `root` and under it, as drawn. `skip` leaves out an entity
    /// with all that is under it.
    pub fn add_drawn(&mut self, root: Entity, sources: &SolidSources, skip: impl Fn(Entity) -> bool) {
        self.add(root, sources, skip, |solids, entity, shapes| {
            if let Ok((mesh, visible)) = sources.drawn.get(entity)
                && visible.get()
            {
                shapes.extend(known(&mut solids.shapes, &mut solids.pending, &mesh.0, &sources.meshes));
            }
        });
    }

    fn add(&mut self, root: Entity, sources: &SolidSources, skip: impl Fn(Entity) -> bool, shapes_of: impl Fn(&mut Self, Entity, &mut Vec<Arc<Shape>>)) {
        let mut stack = vec![root];
        let mut shapes: Vec<Arc<Shape>> = Vec::new();
        while let Some(entity) = stack.pop() {
            if skip(entity) {
                continue;
            }
            stack.extend(sources.children.get(entity).into_iter().flatten());
            let Ok(transform) = sources.globals.get(entity) else { continue };
            shapes_of(self, entity, &mut shapes);
            let world = transform.affine();
            self.solids.extend(shapes.drain(..).map(|shape| Solid { entity, world, local: world.inverse(), shape }));
        }
    }
}
