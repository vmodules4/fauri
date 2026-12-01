//! Binding a spawned [`SceneSkin`] to Bevy's `SkinnedMesh`: its joint paths are resolved to
//! the scene's entities (all of a scene is spawned at once, so they are there), and the
//! inverse bind matrices come from the glTF the mesh was loaded from. The mesh gets dynamic
//! skinned bounds, so culling follows the bones.

use bevy::camera::visibility::DynamicSkinnedMeshBounds;
use bevy::gltf::GltfAssetLabel;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;

use crate::data::SceneSkin;

pub(crate) fn bind_skins(
    mut commands: Commands,
    server: Res<AssetServer>,
    skins: Query<(Entity, &SceneSkin), Without<SkinnedMesh>>,
    parents: Query<&ChildOf>,
    children: Query<&Children>,
    names: Query<&Name>,
) {
    for (entity, skin) in &skins {
        let joints: Option<Vec<Entity>> = skin.joints.iter().map(|path| find(entity, path, &parents, &children, &names)).collect();
        let Some(joints) = joints else {
            warn!("skin of {entity}: a joint of {:?} is missing", skin.skin);
            commands.entity(entity).remove::<SceneSkin>();
            continue;
        };
        let inverse_bindposes = server.load(GltfAssetLabel::InverseBindMatrices(0).from_asset(skin.skin.clone()));
        commands.entity(entity).insert((SkinnedMesh { inverse_bindposes, joints }, DynamicSkinnedMeshBounds));
    }
}

/// The entity at `path` (names separated by `/`, `..` the parent) from `from`.
pub fn find(from: Entity, path: &str, parents: &Query<&ChildOf>, children: &Query<&Children>, names: &Query<&Name>) -> Option<Entity> {
    let mut at = from;
    for part in path.split('/').filter(|part| !part.is_empty()) {
        at = if part == ".." {
            parents.get(at).ok()?.parent()
        } else {
            children.get(at).ok()?.iter().find(|child| names.get(*child).is_ok_and(|name| name.as_str() == part))?
        };
    }
    Some(at)
}
