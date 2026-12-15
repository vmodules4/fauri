//! The scene's `StandardMaterial` draws, kept in the render world between frames and changed only
//! where the app's world changed: an entity moved, changed mesh or material, was hidden, shown,
//! added or removed. A frame where little moves costs little; the renderer rebuilds only the
//! groups that changed (or all of them when the camera moved, for culling and order).

use bevy::mesh::skinning::SkinnedMesh;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::Extract;

/// What draws are grouped by: one instanced draw per material and mesh.
pub type DrawKey = (AssetId<StandardMaterial>, AssetId<Mesh>);

/// The draws of one material and mesh.
#[derive(Default)]
pub struct StoreGroup {
    /// Main-world entities, and their model matrices at the same index.
    pub entities: Vec<Entity>,
    pub models: Vec<Mat4>,
    /// Changes whenever the group does (counts from 1).
    pub version: u64,
}

#[derive(Resource, Default)]
pub struct Retained {
    pub groups: HashMap<DrawKey, StoreGroup>,
    /// Where each entity is.
    slots: HashMap<Entity, (DrawKey, usize)>,
    tick: u64,
}

impl Retained {
    fn touch(&mut self, key: DrawKey) -> &mut StoreGroup {
        self.tick += 1;
        let group = self.groups.entry(key).or_default();
        group.version = self.tick;
        group
    }

    fn upsert(&mut self, entity: Entity, key: DrawKey, model: Mat4) {
        match self.slots.get(&entity) {
            Some(&(at, index)) if at == key => self.touch(key).models[index] = model,
            Some(_) => {
                self.remove(entity);
                self.insert(entity, key, model);
            }
            None => self.insert(entity, key, model),
        }
    }

    fn insert(&mut self, entity: Entity, key: DrawKey, model: Mat4) {
        let group = self.touch(key);
        group.entities.push(entity);
        group.models.push(model);
        let index = group.entities.len() - 1;
        self.slots.insert(entity, (key, index));
    }

    fn remove(&mut self, entity: Entity) {
        let Some((key, index)) = self.slots.remove(&entity) else { return };
        let group = self.touch(key);
        group.entities.swap_remove(index);
        group.models.swap_remove(index);
        let moved = group.entities.get(index).copied();
        if group.entities.is_empty() {
            self.groups.remove(&key);
        }
        if let Some(moved) = moved {
            self.slots.insert(moved, (key, index));
        }
    }
}

type Draw3d<'a> = (Entity, &'a GlobalTransform, &'a Mesh3d, &'a MeshMaterial3d<StandardMaterial>, &'a InheritedVisibility);
type Changed3d = (Or<(Changed<GlobalTransform>, Changed<Mesh3d>, Changed<MeshMaterial3d<StandardMaterial>>, Changed<InheritedVisibility>)>, Without<SkinnedMesh>);

/// Render world, `ExtractSchedule`: applies what changed in the app's world since the last frame.
/// Skinned meshes are drawn every frame instead (`skinned`).
pub fn extract_retained(
    mut retained: ResMut<Retained>,
    changed: Extract<Query<Draw3d, Changed3d>>,
    mut removed_meshes: Extract<RemovedComponents<Mesh3d>>,
    mut removed_materials: Extract<RemovedComponents<MeshMaterial3d<StandardMaterial>>>,
    skinned: Extract<Query<Entity, Added<SkinnedMesh>>>,
) {
    // Removals first: an entity that lost its material and got it back this frame stays.
    for entity in removed_meshes.read().chain(removed_materials.read()).chain(&skinned) {
        retained.remove(entity);
    }
    for (entity, transform, mesh, material, visible) in &changed {
        if visible.get() {
            retained.upsert(entity, (material.id(), mesh.id()), transform.to_matrix());
        } else {
            retained.remove(entity);
        }
    }
}
