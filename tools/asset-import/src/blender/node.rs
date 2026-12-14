//! One glTF node -> an entity: name, transform, mesh (primitive 0 on the entity, primitive `i`
//! on a child `"<name> [i]"`, as the Unity import splits submeshes), materials, punctual light,
//! the Skein components (`BEVY_skein` extension) and components kept as BSN text in extras
//! (`bsn:<type path>`), and the object's lasting id (`eng_id` in extras -> `SourceId`). A node whose extras name a prefab (`bsn_prefab`, an instance of a
//! collection) is an `IsA` instance of that file; the expanded copy below it is left out.

use std::f32::consts::PI;

use bevy::prelude::*;
use gltf::khr_lights_punctual::Kind;
use serde_json::Value;

use super::Job;
use crate::unity::import::MaterialRef;
use crate::unity::writer::parse_component;

const VISIBILITY: &str = "bevy_camera::visibility::Visibility";
const SOURCE_ID: &str = "eng_scene::data::SourceId";

pub fn spawn(job: &mut Job, node: gltf::Node, parent: Option<Entity>) -> Result<Entity, String> {
    let extras = extras(&node);
    // Blender's names are unique in a file; the entity's own (`Candle_Glow`, not `.001`) is kept.
    let name = extras.get("bsn_name").and_then(Value::as_str).or(node.name()).unwrap_or("Node").to_owned();
    let prefab = extras.get("bsn_prefab").and_then(Value::as_str).map(str::to_owned);
    let mut transform = local(&node);
    if prefab.is_some() {
        // The instance is the prefab's root: Blender places the root inside the instance, Jackdaw
        // takes the instance's transform as the root's.
        let roots: Vec<gltf::Node> = node.children().collect();
        match roots.as_slice() {
            [] => {}
            [root] => transform = transform * local(root),
            _ => return Err(format!("{name:?}: the prefab it instances has {} roots, a prefab has one", roots.len())),
        }
    }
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
        let shadows = extras.get("bsn_shadows").and_then(Value::as_bool).unwrap_or(false);
        light_on(job, entity, &light, shadows);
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
    // The object's lasting id (the export gives every object one).
    if let Some(id) = extras.get("eng_id").and_then(Value::as_str) {
        job.writer.add_patch(entity, parse_component(&format!("{SOURCE_ID}({id:?})"))?);
    }
    if let Some(source) = &prefab {
        let text = format!("jackdaw::prefab::components::IsA {{ source: {source:?}, deleted: [] }}");
        job.writer.add_patch(entity, parse_component(&text)?);
    }
    for text in kept(&extras) {
        job.types.known(&text).map_err(|error| format!("{name:?}: {error}"))?;
        job.writer.add_patch(entity, parse_component(&text).map_err(|error| format!("{name:?}: {error}"))?);
    }
    if node.camera().is_some() {
        job.report.notes.push(format!("{name:?}: glTF camera left out (put eng_scene's SceneCamera on it in Skein)"));
    }
    // An instance's children are the expanded copy of its prefab.
    for child in node.children().filter(|_| prefab.is_none()) {
        spawn(job, child, Some(entity))?;
    }
    Ok(entity)
}

fn draw(job: &mut Job, entity: Entity, name: &str, mesh: &gltf::Mesh) -> Result<(), String> {
    let parts = job.meshes.parts(mesh, &job.blob, &job.assets, &mut job.writer.outputs)?;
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

/// glTF punctual lights: candela -> lumens for point and spot lights, lux for directional (the
/// engine's export writes watts / 4pi as candela, so the lumens are Blender's watts); colour as sRGB;
/// shadows from the light's Shadow box in Blender (`bsn_shadows`; glTF has none).
fn light_on(job: &mut Job, entity: Entity, light: &gltf::khr_lights_punctual::Light, shadows: bool) {
    let [r, g, b] = light.color();
    let color = Color::Srgba(super::material::srgba(r, g, b, 1.0));
    let lumens = light.intensity() * 4.0 * PI;
    let range = light.range().unwrap_or(20.0);
    let mut target = job.writer.world().entity_mut(entity);
    match light.kind() {
        Kind::Point => {
            target.insert(PointLight { color, intensity: lumens, range, shadow_maps_enabled: shadows, ..default() });
        }
        Kind::Spot { inner_cone_angle, outer_cone_angle } => {
            target.insert(SpotLight { color, intensity: lumens, range, inner_angle: inner_cone_angle, outer_angle: outer_cone_angle, shadow_maps_enabled: shadows, ..default() });
        }
        Kind::Directional => {
            target.insert(DirectionalLight { color, illuminance: light.intensity(), shadow_maps_enabled: shadows, ..default() });
        }
    }
}

/// The node's Skein components, in order.
fn skein(node: &gltf::Node) -> Vec<(String, Value)> {
    let list = node.extensions().and_then(|e| e.get("BEVY_skein")).and_then(|s| s.get("components")).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_object).flat_map(|one| one.iter().map(|(k, v)| (k.clone(), v.clone()))).collect()
}

fn local(node: &gltf::Node) -> Transform {
    let (t, r, s) = node.transform().decomposed();
    Transform { translation: Vec3::from(t), rotation: Quat::from_array(r), scale: Vec3::from(s) }
}

fn extras(node: &gltf::Node) -> serde_json::Map<String, Value> {
    match node.extras().as_ref().and_then(|raw| serde_json::from_str(raw.get()).ok()) {
        Some(Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    }
}

/// Components kept as BSN text in the node's extras (`bsn:<type path>`).
fn kept(map: &serde_json::Map<String, Value>) -> Vec<String> {
    map.iter().filter(|(key, _)| key.starts_with("bsn:")).filter_map(|(_, value)| value.as_str().map(str::to_owned)).collect()
}
