//! What the Inspector shows of an entity, read from the world: its name, its Transform (position,
//! rotation in degrees, scale), each component with its fields by reflection, a component
//! without reflection by name only, and the components the editor does not know as the scene
//! file spells them. The engine's own bookkeeping (global transforms, computed visibility,
//! hierarchy links, the outline the editor draws) is left out.

use bevy::asset::ReflectHandle;
use bevy::ecs::reflect::{AppTypeRegistry, ReflectComponent};
use bevy::prelude::*;
use bevy::reflect::{PartialReflect, ReflectRef, TypeRegistry};
use eng_scene::{UnknownComponents, unknown::short};

/// Components not shown, by short type name.
const HIDDEN: &[&str] = &[
    "Name", "Transform", "GlobalTransform", "PreviousGlobalTransform", "TransformTreeChanged", "InheritedVisibility", "ViewVisibility", "VisibilityClass", "Children", "ChildOf",
    "UnknownComponents", "SceneSpawned", "EdgeOutline", "HasEdgeLines", "SelectionOutline", "Aabb", "MeshTag",
];
/// How deep nested values are written out before `…`.
const DEPTH: usize = 2;

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Inspected {
    pub title: String,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Section {
    pub title: String,
    /// Not applied: the editor does not know this type.
    pub unknown: bool,
    pub fields: Vec<(String, String)>,
}

pub(crate) fn inspect(world: &World, entity: Entity) -> Option<Inspected> {
    let entity_ref = world.get_entity(entity).ok()?;
    let registry = world.resource::<AppTypeRegistry>().read();
    let title = entity_ref.get::<Name>().map_or_else(|| format!("Entity {entity}"), |name| name.as_str().to_owned());
    let mut sections = Vec::new();
    if let Some(transform) = entity_ref.get::<Transform>() {
        let (y, x, z) = transform.rotation.to_euler(EulerRot::YXZ);
        let fields = vec![
            ("Position".into(), triple(transform.translation)),
            ("Rotation".into(), triple(Vec3::new(x, y, z) * (180.0 / std::f32::consts::PI))),
            ("Scale".into(), triple(transform.scale)),
        ];
        sections.push(Section { title: "Transform".into(), unknown: false, fields });
    }
    for info in world.inspect_entity(entity).ok()? {
        let Some(type_id) = info.type_id() else { continue };
        let registration = registry.get(type_id);
        let name = registration.map_or_else(|| info.name().shortname().to_string(), |registration| registration.type_info().type_path_table().short_path().to_owned());
        if HIDDEN.iter().any(|hidden| name == *hidden || name.starts_with(&format!("{hidden}<"))) {
            continue;
        }
        let value = registration.and_then(|registration| registration.data::<ReflectComponent>()).and_then(|component| component.reflect(entity_ref));
        let fields = value.map_or_else(|| vec![(String::new(), "(no reflection)".into())], |value| fields(value.as_partial_reflect(), &registry));
        sections.push(Section { title: name, unknown: false, fields });
    }
    for component in entity_ref.get::<UnknownComponents>().map(|unknown| unknown.0.as_slice()).unwrap_or_default() {
        sections.push(Section { title: short(&component.type_path).to_owned(), unknown: true, fields: component.fields.clone() });
    }
    Some(Inspected { title, sections })
}

fn triple(value: Vec3) -> String {
    format!("{}  {}  {}", number(value.x), number(value.y), number(value.z))
}

/// Three decimals, without a minus on a value that rounds to zero.
fn number(value: f32) -> String {
    let text = format!("{value:.3}");
    if text == "-0.000" { "0.000".to_owned() } else { text }
}

/// A component's fields, named (a tuple's by index); a value with no fields is one line.
fn fields(value: &dyn PartialReflect, registry: &TypeRegistry) -> Vec<(String, String)> {
    if let Some(path) = handle_path(value, registry) {
        return vec![(String::new(), path)];
    }
    match value.reflect_ref() {
        ReflectRef::Struct(data) => (0..data.field_len()).map(|index| (data.name_at(index).unwrap_or("?").to_owned(), text(data.field_at(index).unwrap(), registry, 0))).collect(),
        ReflectRef::TupleStruct(data) if data.field_len() == 1 => fields(data.field(0).unwrap(), registry),
        ReflectRef::TupleStruct(data) => (0..data.field_len()).map(|index| (index.to_string(), text(data.field(index).unwrap(), registry, 0))).collect(),
        _ => vec![(String::new(), text(value, registry, 0))],
    }
}

/// A value as one line: numbers to three decimals, nested values `{a: 1, b: 2}` down to
/// [`DEPTH`], an asset handle as its path.
fn text(value: &dyn PartialReflect, registry: &TypeRegistry, depth: usize) -> String {
    if let Some(path) = handle_path(value, registry) {
        return path;
    }
    if let Some(value) = value.try_downcast_ref::<f32>() {
        return number(*value);
    }
    if let Some(value) = value.try_downcast_ref::<f64>() {
        return number(*value as f32);
    }
    let nested = |items: Vec<String>, open: &str, close: &str| if depth >= DEPTH { "…".to_owned() } else { format!("{open}{}{close}", items.join(", ")) };
    match value.reflect_ref() {
        ReflectRef::Struct(data) => nested((0..data.field_len()).map(|index| format!("{}: {}", data.name_at(index).unwrap_or("?"), text(data.field_at(index).unwrap(), registry, depth + 1))).collect(), "{", "}"),
        ReflectRef::TupleStruct(data) => nested((0..data.field_len()).map(|index| text(data.field(index).unwrap(), registry, depth + 1)).collect(), "(", ")"),
        ReflectRef::Tuple(data) => nested((0..data.field_len()).map(|index| text(data.field(index).unwrap(), registry, depth + 1)).collect(), "(", ")"),
        ReflectRef::Enum(data) => {
            let items: Vec<String> = (0..data.field_len()).map(|index| text(data.field_at(index).unwrap(), registry, depth + 1)).collect();
            if items.is_empty() { data.variant_name().to_owned() } else { format!("{}{}", data.variant_name(), nested(items, "(", ")")) }
        }
        ReflectRef::List(data) => format!("[{} items]", data.len()),
        ReflectRef::Array(data) => format!("[{} items]", data.len()),
        ReflectRef::Map(data) => format!("{{{} entries}}", data.len()),
        ReflectRef::Set(data) => format!("{{{} items}}", data.len()),
        _ => {
            let debug = format!("{value:?}");
            if debug.chars().count() > 60 { format!("{}…", debug.chars().take(60).collect::<String>()) } else { debug }
        }
    }
}

/// An asset handle as the asset's path (or `(made in code)`).
fn handle_path(value: &dyn PartialReflect, registry: &TypeRegistry) -> Option<String> {
    let reflected = value.try_as_reflect()?;
    let handle = registry.get_type_data::<ReflectHandle>(reflected.reflect_type_info().type_id())?.downcast_handle_untyped(reflected.as_any())?;
    Some(handle.path().map_or_else(|| "(made in code)".to_owned(), ToString::to_string))
}
