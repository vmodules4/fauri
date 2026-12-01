//! A `SkinnedMeshRenderer` -> the renderer's entities, drawn as a `MeshRenderer` is
//! (`node::draw`: submesh 0 on the object, the others on children), each with an
//! `eng_scene::SceneSkin`: the `.glb` its submesh came from and the bone objects by path.
//!
//! The skin's joints are the FBX clusters' bones; each is matched by name to one of the
//! renderer's `m_Bones` transforms, and its path is taken from the renderer's object. The
//! bones stay ordinary objects of the scene: whatever moves them (animation, code) bends the
//! mesh. The renderer's root bone, bounds and quality settings are not carried over (Bevy
//! computes bounds from the skin).

use bevy::prelude::*;
use eng_scene::SceneSkin;

use super::graph::{Node, UnityFile};
use super::import::Importer;
use super::node;
use super::yaml::Value;
use crate::config_unity::SceneJob;

pub fn draw(importer: &mut Importer, file: &UnityFile, unity_node: &Node, entity: Entity, name: &str, body: &Value, job: &SceneJob) -> Result<(), String> {
    let mesh = body.get("m_Mesh").and_then(Value::object_ref).filter(|r| !r.is_null()).ok_or_else(|| format!("{name:?}: a skinned renderer without a mesh"))?;
    let bones: Vec<i64> = body.get("m_Bones").map(Value::seq).unwrap_or_default().iter().filter_map(|bone| bone.get("fileID").and_then(Value::i64)).collect();
    let bone_named = |joint: &str| bones.iter().copied().find(|bone| file.transform_name(*bone) == Some(joint));
    let asset = importer.meshes.resolve_skinned(&mesh)?;
    let mut joints = Vec::new();
    for joint in &asset.joints {
        let bone = bone_named(joint).ok_or_else(|| format!("{name:?}: joint {joint:?} of the mesh is not one of the renderer's bones"))?;
        let path = file.relative_path(unity_node.transform, bone).ok_or_else(|| format!("{name:?}: no path to bone {joint:?}"))?;
        joints.push(path);
    }
    let submeshes: Vec<String> = (0..asset.files.len()).map(|index| asset.primitive(index)).collect();
    let drawn = node::draw(importer, entity, name, &submeshes, body, job)?;
    for (index, target) in drawn.into_iter().enumerate() {
        // A submesh child is one level further down.
        let joints = if target == entity { joints.clone() } else { joints.iter().map(|path| below(path)).collect() };
        importer.writer.world().entity_mut(target).insert(SceneSkin { skin: asset.files[index].clone(), joints });
    }
    Ok(())
}

fn below(path: &str) -> String {
    if path.is_empty() { "..".to_owned() } else { format!("../{path}") }
}
