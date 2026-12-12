//! Spawning a loaded scene: resolve its prefab instances, then create its entities
//! parent-first, applying each component by reflection.

use std::any::TypeId;
use std::path::{Path, PathBuf};

use bevy::asset::RecursiveDependencyLoadState;
use bevy::ecs::reflect::AppTypeRegistry;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::reflect::{FromReflect, TypeRegistry};
use jackdaw_bsn::{BsnPatch, BsnSceneAssets, BsnValue, SceneBsnAst};

use crate::{SceneInstance, loader::SceneFile, loader::instances};

/// The scene of this [`SceneInstance`] has been spawned (or could not be): the entities made
/// for its top nodes, children of the instance. Removed when the file changes and the scene is
/// spawned again (`reload`).
#[derive(Component, Debug, Default)]
pub struct SceneSpawned {
    pub roots: Vec<Entity>,
}

pub(crate) fn spawn_scenes(world: &mut World) {
    let pending: Vec<(Entity, Handle<SceneFile>)> = world
        .query_filtered::<(Entity, &SceneInstance), Without<SceneSpawned>>()
        .iter(world)
        .map(|(entity, instance)| (entity, instance.0.clone()))
        .collect();
    for (root, handle) in pending {
        match world.resource::<AssetServer>().get_recursive_dependency_load_state(&handle) {
            Some(RecursiveDependencyLoadState::Loaded) => {}
            Some(RecursiveDependencyLoadState::Failed(error)) => {
                warn!("cannot spawn scene {:?}: {error}", handle.path());
                world.entity_mut(root).insert(SceneSpawned::default());
                continue;
            }
            // A scene made in code (`SceneFile::from_text`) is not the asset server's.
            None if world.resource::<Assets<SceneFile>>().contains(&handle) => {}
            _ => continue,
        }
        let mut roots = Vec::new();
        if let Some(ast) = resolved_document(world, &handle) {
            // Handle fields name assets by path; no scene-local asset table is needed.
            world.insert_resource(BsnSceneAssets::default());
            let registry = world.resource::<AppTypeRegistry>().clone();
            roots = ast.roots.iter().filter_map(|&node| spawn_node(world, &ast, node, root, &registry)).collect();
        }
        world.entity_mut(root).insert(SceneSpawned { roots });
    }
}

/// The scene's document with every prefab instance materialized.
fn resolved_document(world: &World, handle: &Handle<SceneFile>) -> Option<SceneBsnAst> {
    let files = world.resource::<Assets<SceneFile>>();
    let server = world.resource::<AssetServer>();
    let path = handle.path().map(|path| path.path().to_path_buf()).unwrap_or_default();
    let mut ast = parse(&files.get(handle)?.text, &path)?;
    point_instances_at_keys(&mut ast, path.parent().unwrap_or(Path::new("")));

    let mut prefabs: HashMap<PathBuf, SceneBsnAst> = HashMap::default();
    let mut queue = files.get(handle)?.prefab_keys.clone();
    while let Some(key) = queue.pop() {
        if prefabs.contains_key(Path::new(&key)) {
            continue;
        }
        let Some(file) = server.get_handle::<SceneFile>(key.clone()).and_then(|prefab| files.get(&prefab)) else {
            warn!("prefab {key} is not loaded");
            continue;
        };
        let key_path = PathBuf::from(&key);
        let Some(mut prefab) = parse(&file.text, &key_path) else { continue };
        let stem = key_path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("prefab");
        jackdaw_prefab::normalize_as_prefab_source(&mut prefab, stem);
        point_instances_at_keys(&mut prefab, key_path.parent().unwrap_or(Path::new("")));
        queue.extend(file.prefab_keys.iter().cloned());
        prefabs.insert(key_path, prefab);
    }
    let lookup = |path: &Path| prefabs.get(path);
    match jackdaw_prefab::resolve_scene(&ast, &lookup) {
        Ok(resolved) => Some(resolved),
        Err(error) => {
            warn!("prefabs of {} not resolved: {error}", path.display());
            Some(ast)
        }
    }
}

fn parse(text: &str, path: &Path) -> Option<SceneBsnAst> {
    jackdaw_bsn::parse_bsn_text(text).map_err(|error| warn!("cannot parse {}: {error}", path.display())).ok()
}

/// Rewrites each `IsA.source` to the asset key its prefab was loaded under (the lookup key).
fn point_instances_at_keys(ast: &mut SceneBsnAst, document_dir: &Path) {
    for (node, key) in instances(ast, document_dir) {
        let deleted = jackdaw_prefab::read_isa_deleted(ast, node);
        jackdaw_prefab::set_whole_component(ast, node, jackdaw_prefab::ISA_TYPE, jackdaw_prefab::isa_value(&key, &deleted));
    }
}

/// Spawns `node` under `parent`, then its children. Transform and visibility go in with the
/// entity (with its global values already right, so insert hooks see them); the other
/// components follow by reflection.
fn spawn_node(world: &mut World, ast: &SceneBsnAst, node: Entity, parent: Entity, registry: &AppTypeRegistry) -> Option<Entity> {
    let patches = ast.get_patches(node).map(|patches| patches.0.clone()).filter(|patches| !patches.is_empty())?;
    let (mut name, mut children, mut transform, mut visibility, mut deferred) = (None, Vec::new(), Transform::default(), Visibility::default(), Vec::new());
    let mut unknown = Vec::new();
    {
        let registry = registry.read();
        for patch in patches.iter().filter_map(|&patch| ast.get_patch(patch)) {
            match patch {
                BsnPatch::Name(text) => name = Some(text.clone()),
                BsnPatch::Children(nodes) => children = nodes.clone(),
                BsnPatch::Type(_) | BsnPatch::Struct(_) | BsnPatch::TupleStruct(_) => match component_type(&registry, patch) {
                    Some(id) if id == TypeId::of::<Transform>() => transform = convert(patch, &registry).unwrap_or(transform),
                    Some(id) if id == TypeId::of::<Visibility>() => visibility = convert(patch, &registry).unwrap_or(visibility),
                    Some(_) => deferred.push(patch.clone()),
                    None => unknown.extend(crate::unknown::describe(patch)),
                },
                _ => {}
            }
        }
    }
    let global = world.get::<GlobalTransform>(parent).copied().unwrap_or_default().mul_transform(transform);
    let inherited = match visibility {
        Visibility::Hidden => InheritedVisibility::HIDDEN,
        Visibility::Visible => InheritedVisibility::VISIBLE,
        Visibility::Inherited => world.get::<InheritedVisibility>(parent).copied().unwrap_or(InheritedVisibility::VISIBLE),
    };
    let entity = world.spawn((transform, visibility, global, inherited, ChildOf(parent))).id();
    if let Some(name) = name {
        world.entity_mut(entity).insert(Name::new(name));
    }
    if !unknown.is_empty() {
        world.entity_mut(entity).insert(crate::UnknownComponents(unknown));
    }
    for patch in &deferred {
        jackdaw_bsn::apply_component_patch(world, entity, patch);
    }
    for child in children {
        spawn_node(world, ast, child, entity, registry);
    }
    Some(entity)
}

fn patch_value(patch: &BsnPatch) -> Option<BsnValue> {
    match patch {
        BsnPatch::Type(path) => Some(BsnValue::Type(path.clone())),
        BsnPatch::Struct(data) => Some(BsnValue::Struct(data.clone())),
        BsnPatch::TupleStruct(data) => Some(BsnValue::TupleStruct(data.clone())),
        _ => None,
    }
}

/// The component a patch names; an enum variant path (`Visibility::Hidden`) names its enum.
fn component_type(registry: &TypeRegistry, patch: &BsnPatch) -> Option<TypeId> {
    let path = match patch {
        BsnPatch::Type(path) => path.as_str(),
        BsnPatch::Struct(data) => data.type_path.as_str(),
        BsnPatch::TupleStruct(data) => data.type_path.as_str(),
        _ => return None,
    };
    let registration = registry
        .get_with_type_path(path)
        .or_else(|| path.rfind("::").and_then(|split| registry.get_with_type_path(&path[..split])))?;
    Some(registration.type_id())
}

fn convert<T: FromReflect>(patch: &BsnPatch, registry: &TypeRegistry) -> Option<T> {
    let reflected = jackdaw_bsn::bsn_value_to_reflect(&patch_value(patch)?, TypeId::of::<T>(), registry, None)?;
    T::from_reflect(reflected.as_ref())
}
