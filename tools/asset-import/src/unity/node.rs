//! One game object -> an entity (and one child entity per extra submesh): name, transform,
//! active flag (`Visibility::Hidden`), mesh and materials, lights, colliders, clips, and the
//! game's components the import list asks for.

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use eng_scene::SceneClips;

use super::components::{self, Light};
use super::convert;
use super::graph::{Node, UnityFile, class};
use super::import::Importer;
use crate::common::MaterialRef;
use super::value::flag;
use super::yaml::Value;
use crate::config_unity::SceneJob;

/// Spawns `node` and its children; `None` when the import list leaves it out.
pub fn spawn(importer: &mut Importer, file: &UnityFile, node: &Node, parent: Option<Entity>, job: &SceneJob) -> Result<Option<Entity>, String> {
    let object = file.get(node.game_object).unwrap();
    let name = object.body.get("m_Name").and_then(Value::str).unwrap_or_default().to_owned();
    let active = flag(&object.body, "m_IsActive", true);
    if job.drop.contains(&name) {
        importer.report.skipped.push(format!("{}: {name:?} and its children (dropped by the import list)", job.target));
        return Ok(None);
    }
    if !active && job.drop_inactive {
        let count = node.walk().len();
        importer.report.skipped.push(format!("{}: {name:?} inactive ({count} objects)", job.target));
        return Ok(None);
    }
    let transform = convert::transform(&file.get(node.transform).unwrap().body);
    let visibility = if active { Visibility::Inherited } else { Visibility::Hidden };
    let world = importer.writer.world();
    let mut entity = world.spawn((Name::new(name.clone()), transform, visibility));
    if let Some(parent) = parent {
        entity.insert(ChildOf(parent));
    }
    let entity = entity.id();
    importer.report.entities += 1;

    let layer = object.body.get("m_Layer").and_then(Value::i64).unwrap_or(0) as u32;
    let mut patches: Vec<_> = importer.layers.get(&layer).cloned().unwrap_or_default();
    patches.extend(importer.names.get(&name).cloned().unwrap_or_default());
    let (mut mesh, mut renderer, mut skinned) = (None, None, None);
    for component in file.components(node.game_object) {
        let body = &component.body;
        match component.class_id {
            class::TRANSFORM | class::RECT_TRANSFORM => {}
            class::MESH_FILTER => mesh = body.get("m_Mesh").and_then(Value::object_ref).filter(|r| !r.is_null()),
            class::MESH_RENDERER => renderer = Some(component),
            class::LIGHT if flag(body, "m_Enabled", true) => {
                let world = importer.writer.world();
                match components::light(body)? {
                    Light::Point(light) => world.entity_mut(entity).insert(light),
                    Light::Spot(light) => world.entity_mut(entity).insert(light),
                    Light::Directional(light) => world.entity_mut(entity).insert(light),
                };
            }
            class::BOX_COLLIDER => {
                importer.writer.world().entity_mut(entity).insert(components::box_collider(body));
            }
            class::SPHERE_COLLIDER => {
                importer.writer.world().entity_mut(entity).insert(components::sphere_collider(body));
            }
            class::CAPSULE_COLLIDER => {
                importer.writer.world().entity_mut(entity).insert(components::capsule_collider(body));
            }
            class::MESH_COLLIDER => {
                let reference = body.get("m_Mesh").and_then(Value::object_ref).filter(|r| !r.is_null()).or(mesh.clone());
                let path = match reference {
                    Some(reference) => importer.meshes.resolve(&reference)?.submeshes[0].clone(),
                    None => String::new(),
                };
                importer.writer.world().entity_mut(entity).insert(components::mesh_collider(body, path));
            }
            class::ANIMATION => clips(importer, entity, body, &name)?,
            class::CAMERA => {
                if flag(body, "orthographic", false) {
                    importer.report.notes.push(format!("{name:?}: orthographic camera kept as perspective"));
                }
                importer.writer.world().entity_mut(entity).insert(components::camera(body));
            }
            class::MONO_BEHAVIOUR => {
                let script = body.get("m_Script").and_then(Value::object_ref).and_then(|r| r.guid).unwrap_or_default();
                match importer.scripts.get(&script) {
                    Some(found) => patches.extend(found.iter().cloned()),
                    None => *importer.report.ignored.entry(format!("MonoBehaviour {}", importer.project.path(&script).unwrap_or("?"))).or_default() += 1,
                }
            }
            class::SKINNED_MESH_RENDERER => skinned = Some(component),
            class::ANIMATOR => super::animator::insert(importer, entity, body, &name)?,
            _ => *importer.report.ignored.entry(component.type_name.clone()).or_default() += 1,
        }
    }
    // A MeshFilter may come before or after its renderer. A disabled renderer draws nothing
    // and is left out.
    for renderer in renderer.iter().chain(&skinned) {
        if !flag(&renderer.body, "m_Enabled", true) {
            importer.report.skipped.push(format!("{}: renderer of {name:?} (disabled)", job.target));
        } else if renderer.class_id == class::SKINNED_MESH_RENDERER {
            super::skinned::draw(importer, file, node, entity, &name, &renderer.body, job)?;
        } else {
            let mesh = mesh.clone().ok_or_else(|| format!("{name:?}: a renderer without a mesh"))?;
            let asset = importer.meshes.resolve(&mesh)?;
            draw(importer, entity, &name, &asset.submeshes, &renderer.body, job)?;
        }
    }
    for patch in patches {
        importer.writer.add_patch(entity, patch);
    }
    for child in &node.children {
        spawn(importer, file, child, Some(entity), job)?;
    }
    Ok(Some(entity))
}

/// A renderer's submeshes with its materials: submesh 0 on the entity, submesh `i` on a child
/// `"<name> [i]"`. Returns the entity of each submesh drawn.
pub fn draw(importer: &mut Importer, entity: Entity, name: &str, submeshes: &[String], body: &Value, job: &SceneJob) -> Result<Vec<Entity>, String> {
    let materials: Vec<_> = body.get("m_Materials").map(Value::seq).unwrap_or_default().iter().filter_map(Value::object_ref).collect();
    if materials.len() != submeshes.len() {
        importer.report.notes.push(format!("{}: {name:?} has {} materials for {} submeshes", job.target, materials.len(), submeshes.len()));
    }
    let cast = body.get("m_CastShadows").and_then(Value::i64).unwrap_or(1) != 0;
    let receive = flag(body, "m_ReceiveShadows", true);
    let mut drawn = Vec::new();
    for (index, (submesh, material)) in submeshes.iter().zip(&materials).enumerate() {
        let guid = material.guid.clone().ok_or_else(|| format!("{name:?}: material slot {index} is empty"))?;
        let converted = importer.material(&guid)?;
        let mesh: Handle<Mesh> = importer.writer.load(submesh);
        let world = importer.writer.world();
        let target = if index == 0 {
            entity
        } else {
            importer.report.entities += 1;
            world.spawn((Name::new(format!("{name} [{index}]")), Transform::IDENTITY, Visibility::Inherited, ChildOf(entity))).id()
        };
        let mut target_entity = world.entity_mut(target);
        target_entity.insert(Mesh3d(mesh));
        if !cast {
            target_entity.insert(NotShadowCaster);
        }
        if !receive {
            target_entity.insert(NotShadowReceiver);
        }
        match converted {
            MaterialRef::Standard(handle) => {
                target_entity.insert(MeshMaterial3d(handle));
            }
            MaterialRef::Custom(type_path, file) => importer.writer.add_material(target, &type_path, &file),
        }
        drawn.push(target);
    }
    Ok(drawn)
}

/// A legacy `Animation` component: the clips the import list converted.
fn clips(importer: &mut Importer, entity: Entity, body: &Value, name: &str) -> Result<(), String> {
    let default = local_guid(body.get("m_Animation"));
    let mut list: Vec<String> = default.into_iter().collect();
    for clip in body.get("m_Animations").map(Value::seq).unwrap_or_default() {
        list.extend(local_guid(Some(clip)).filter(|guid| !list.contains(guid)));
    }
    let mut converted = Vec::new();
    for guid in list {
        match importer.clips.get(&guid) {
            Some(clip) => converted.push(clip.target.clone()),
            None => importer.report.notes.push(format!("{name:?}: clip {} not in the import list", importer.project.path(&guid).unwrap_or(&guid))),
        }
    }
    if !converted.is_empty() {
        let play_automatically = flag(body, "m_PlayAutomatically", false);
        importer.writer.world().entity_mut(entity).insert(SceneClips { clips: converted, play_automatically });
    }
    Ok(())
}

fn local_guid(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::object_ref).filter(|r| !r.is_null()).and_then(|r| r.guid)
}
