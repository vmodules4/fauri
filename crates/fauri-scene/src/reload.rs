//! Hot reload: a scene file, or a prefab it instances at any depth, changed on disk and was
//! loaded again, so every instance of it is spawned again. It only happens when the asset server
//! watches the files (Bevy's `file_watcher`, as a scene viewer has it); an app without it never
//! sees a file change. Materials, meshes and textures need nothing here: the asset server loads
//! them again into the same handles.
//!
//! An instance that could not be spawned (a file that did not parse, a missing prefab) is tried
//! again when one of its files loads.

use bevy::platform::collections::HashSet;
use bevy::prelude::*;

use crate::{SceneInstance, loader::SceneFile, spawn::SceneSpawned};

pub(crate) fn respawn_changed(
    mut commands: Commands,
    mut events: MessageReader<AssetEvent<SceneFile>>,
    server: Res<AssetServer>,
    files: Res<Assets<SceneFile>>,
    instances: Query<(Entity, &SceneInstance, &SceneSpawned)>,
) {
    let (mut modified, mut added) = (HashSet::new(), HashSet::new());
    for event in events.read() {
        let (set, id) = match event {
            AssetEvent::Modified { id } => (&mut modified, id),
            AssetEvent::Added { id } => (&mut added, id),
            _ => continue,
        };
        if let Some(path) = server.get_path(*id) {
            set.insert(key(path.path()));
        }
    }
    if modified.is_empty() && added.is_empty() {
        return;
    }
    for (root, instance, spawned) in &instances {
        let used = files_of(&instance.0, &server, &files);
        // A first load is `Added` too: only an instance that is still empty is retried then.
        let stale = used.iter().any(|file| modified.contains(file)) || (spawned.roots.is_empty() && used.iter().any(|file| added.contains(file)));
        if !stale {
            continue;
        }
        info!("scene {} changed: spawned again", used.first().map_or("?", String::as_str));
        for &entity in &spawned.roots {
            commands.entity(entity).try_despawn();
        }
        commands.entity(root).remove::<SceneSpawned>();
    }
}

/// The scene's own file first, then every prefab file it instances, at any depth.
fn files_of(handle: &Handle<SceneFile>, server: &AssetServer, files: &Assets<SceneFile>) -> Vec<String> {
    let Some(own) = handle.path().map(|path| key(path.path())) else { return Vec::new() };
    let mut found = vec![own];
    let mut next = 0;
    while next < found.len() {
        let file = server.get_handle::<SceneFile>(found[next].clone()).and_then(|handle| files.get(&handle));
        for prefab in file.map(|file| file.prefab_keys.as_slice()).unwrap_or_default() {
            if !found.contains(prefab) {
                found.push(prefab.clone());
            }
        }
        next += 1;
    }
    found
}

fn key(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
