//! One glTF node -> an entity: name, transform, mesh (primitive 0 on the entity, primitive `i`
//! on a child `"<name> [i]"`, as the Unity import splits submeshes), materials, punctual light,
//! the Skein components (`BEVY_skein` extension) and components kept as BSN text in extras
//! (`bsn:<type path>`).

use std::f32::consts::PI;

use bevy::prelude::*;
use gltf::khr_lights_punctual::Kind;
use serde_json::Value;

use super::Job;
use crate::unity::import::MaterialRef;
use crate::unity::writer::parse_component;

const VISIBILITY: &str = "bevy_camera::visibility::Visibility";

pub fn spawn(job: &mut Job, node: gltf::Node, parent: Option<Entity>) -> Result<Entity, String> {
    let name = node.name().unwrap_or("Node").to_owned();
    let (t, r, s) = node.transform().decomposed();
    let transform = Transform { translation: Vec3::from(t), rotation: Quat::from_array(r), scale: Vec3::from(s) };
    let world = job.writer.world();
    let mut entity = world.spawn((Name::new(name.clone()), transform, Visibility::Inherited));
    if let Some(parent) = parent {
        entity.insert(ChildOf(parent));
    }
    let entity = entity.id();
    job.report.entities += 1;
    if let Some(mesh) = node.mesh() {
        draw(job, entity, &name, &mesh)?;
    }
    if let Some(light) = node.light() {
        light_on(job, entity, &light);
    }
    for (type_path, value) in skein(&node) {
        if type_path == VISIBILITY {
            let visibility = if value.as_str() == Some("Hidden") { Visibility::Hidden } else { Visibility::Inherited };
            job.writer.world().entity_mut(entity).insert(visibility);
            continue;
        }
        let text = job.types.component(&type_path, &value).map_err(|error| format!("{name:?}: {error}"))?;
        job.writer.add_patch(entity, parse_component(&text)?);
    }
    for text in kept(&node) {
        job.writer.add_patch(entity, parse_component(&text).map_err(|error| format!("{name:?}: {error}"))?);
    }
    if node.camera().is_some() {
        job.report.notes.push(format!("{name:?}: glTF camera left out (put eng_scene's SceneCamera on it in Skein)"));
    }
    for child in node.children() {
        spawn(job, child, Some(entity))?;
    }
    Ok(entity)
}

fn draw(job: &mut Job, entity: Entity, name: &str, mesh: &gltf::Mesh) -> Result<(), String> {
    let parts = job.meshes.parts(mesh, &job.blob, &job.assets)?;
    for (index, part) in parts.iter().enumerate() {
        let material = match part.material {
            Some(i) => job.document.materials().nth(i).ok_or("material index out of range")?,
            None => return Err(format!("{name:?}: a mesh without a material")),
        };
        let converted = job.materials.get(material, &job.blob, &mut job.writer, &job.assets, &job.types)?;
        let mesh: Handle<Mesh> = job.writer.load(&part.path);
        let world = job.writer.world();
        let target = if index == 0 {
            entity
        } else {
            job.report.entities += 1;
            world.spawn((Name::new(format!("{name} [{index}]")), Transform::IDENTITY, Visibility::Inherited, ChildOf(entity))).id()
        };
        world.entity_mut(target).insert(Mesh3d(mesh));
        match converted {
            MaterialRef::Standard(handle) => {
                world.entity_mut(target).insert(MeshMaterial3d(handle));
            }
            MaterialRef::Custom(type_path, file) => job.writer.add_material(target, &type_path, &file),
        }
    }
    Ok(())
}

/// glTF punctual lights: candela -> lumens for point and spot lights, lux for directional (as
/// Blender's export writes them, Bevy's lumens are Blender's watts x 683); colour as sRGB.
fn light_on(job: &mut Job, entity: Entity, light: &gltf::khr_lights_punctual::Light) {
    let [r, g, b] = light.color();
    let color = Color::Srgba(super::material::srgba(r, g, b, 1.0));
    let lumens = light.intensity() * 4.0 * PI;
    let range = light.range().unwrap_or(20.0);
    let mut target = job.writer.world().entity_mut(entity);
    match light.kind() {
        Kind::Point => {
            target.insert(PointLight { color, intensity: lumens, range, ..default() });
        }
        Kind::Spot { inner_cone_angle, outer_cone_angle } => {
            target.insert(SpotLight { color, intensity: lumens, range, inner_angle: inner_cone_angle, outer_angle: outer_cone_angle, ..default() });
        }
        Kind::Directional => {
            target.insert(DirectionalLight { color, illuminance: light.intensity(), ..default() });
        }
    }
}

/// The node's Skein components, in order.
fn skein(node: &gltf::Node) -> Vec<(String, Value)> {
    let list = node.extensions().and_then(|e| e.get("BEVY_skein")).and_then(|s| s.get("components")).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_object).flat_map(|one| one.iter().map(|(k, v)| (k.clone(), v.clone()))).collect()
}

/// Components kept as BSN text in the node's extras (`bsn:<type path>`).
fn kept(node: &gltf::Node) -> Vec<String> {
    let extras: Option<Value> = node.extras().as_ref().and_then(|raw| serde_json::from_str(raw.get()).ok());
    let Some(Value::Object(map)) = extras else { return Vec::new() };
    map.iter().filter(|(key, _)| key.starts_with("bsn:")).filter_map(|(_, value)| value.as_str().map(str::to_owned)).collect()
}
