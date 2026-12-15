//! Drawing the edges of a mesh entity: put [`EdgeOutline`] on an entity with a `Mesh3d` and the
//! plugin adds a child ([`EdgeLines`]) drawing its edge mesh with the given material. Edge
//! meshes are built once per source mesh ([`EdgeMeshes`]), when the source mesh is loaded.
//! Changing the component's material changes the child's; removing the component removes the
//! child. A skinned entity's child gets the same `SkinnedMesh` (its edge mesh carries joints)
//! and is never frustum culled (its bounds would be the bind pose's).

use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::{EdgeMaterial, pack::build_edge_mesh};

/// Draws the edges of this entity's mesh with this material.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct EdgeOutline(pub Handle<EdgeMaterial>);

/// The child that draws an [`EdgeOutline`]'s edges.
#[derive(Component, Debug)]
pub struct EdgeLines;

/// On an outlined entity: its [`EdgeLines`] child (`None`: its mesh has no edges to draw).
#[derive(Component, Debug)]
pub struct HasEdgeLines(pub Option<Entity>);

/// How edges are found (see `find_edges`); changing it does not rebuild meshes already built.
#[derive(Resource, Clone, Copy, Debug)]
pub struct EdgeSettings {
    /// Cosine of the crease angle.
    pub crease_cos: f32,
}

impl EdgeSettings {
    /// The crease angle a Roberts-cross edge detector on a normal buffer finds with this
    /// threshold, for an edge across the pixel grid: it compares `|n_a - n_b| / 2` over both
    /// diagonals of a 2 x 2 block, so a jump of angle `θ` scores `sqrt(2) * sin(θ / 2)`, which
    /// passes `t` where `cos θ < 1 - t²`.
    pub fn from_normal_threshold(threshold: f32) -> Self {
        Self { crease_cos: 1.0 - threshold * threshold }
    }
}

impl Default for EdgeSettings {
    /// About 20 degrees (a normal threshold of 0.25).
    fn default() -> Self {
        Self::from_normal_threshold(0.25)
    }
}

/// Edge meshes by source mesh (`None`: no edges to draw).
#[derive(Resource, Default)]
pub struct EdgeMeshes(pub HashMap<AssetId<Mesh>, Option<Handle<Mesh>>>);

impl EdgeMeshes {
    /// The edge mesh of `source`, built now if it is not yet (`None` until the source mesh is
    /// loaded, `Some(None)` if it has no edges).
    pub fn get_or_build(&mut self, source: AssetId<Mesh>, meshes: &mut Assets<Mesh>, settings: EdgeSettings) -> Option<Option<Handle<Mesh>>> {
        if let Some(built) = self.0.get(&source) {
            return Some(built.clone());
        }
        let edges = build_edge_mesh(meshes.get(source)?, settings.crease_cos).map(|mesh| meshes.add(mesh));
        self.0.insert(source, edges.clone());
        Some(edges)
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<EdgeMeshes>()
        .init_resource::<EdgeSettings>()
        .add_systems(PostUpdate, (attach, follow_material, detach).before(TransformSystems::Propagate));
}

fn attach(
    mut commands: Commands,
    mut cache: ResMut<EdgeMeshes>,
    settings: Res<EdgeSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    outlined: Query<(Entity, &Mesh3d, &EdgeOutline, Option<&SkinnedMesh>), Without<HasEdgeLines>>,
) {
    for (entity, mesh, outline, skin) in &outlined {
        let Some(edges) = cache.get_or_build(mesh.id(), &mut meshes, *settings) else { continue };
        let child = edges.map(|edges| {
            let lines = (EdgeLines, Mesh3d(edges), MeshMaterial3d(outline.0.clone()), Transform::IDENTITY, NotShadowCaster, ChildOf(entity));
            let mut child = commands.spawn(lines);
            if let Some(skin) = skin {
                // Its bounds are the bind pose's, not where the skin puts it.
                child.insert((skin.clone(), NoFrustumCulling));
            }
            child.id()
        });
        commands.entity(entity).insert(HasEdgeLines(child));
    }
}

fn follow_material(outlined: Query<(&EdgeOutline, &HasEdgeLines), Changed<EdgeOutline>>, mut lines: Query<&mut MeshMaterial3d<EdgeMaterial>, With<EdgeLines>>) {
    for (outline, has) in &outlined {
        if let Some(mut material) = has.0.and_then(|child| lines.get_mut(child).ok())
            && material.0 != outline.0
        {
            material.0 = outline.0.clone();
        }
    }
}

fn detach(mut commands: Commands, mut removed: RemovedComponents<EdgeOutline>, has: Query<&HasEdgeLines, Without<EdgeOutline>>) {
    for entity in removed.read() {
        let Ok(has) = has.get(entity) else { continue };
        if let Some(child) = has.0 {
            commands.entity(child).try_despawn();
        }
        commands.entity(entity).remove::<HasEdgeLines>();
    }
}
