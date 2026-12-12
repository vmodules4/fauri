//! Keeps each material's parameter block (`ShaderMaterial::block`) laid out by its shader:
//! again when the material changes (a file edit) or its shader does (a member added or moved).

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::shader::Shader;

use crate::material::ShaderMaterial;
use crate::params::{Member, members, pack};

/// The parameter structs of the shaders seen (`None`: the shader did not compile), and the
/// problems already reported.
#[derive(Resource, Default)]
pub(crate) struct Layouts {
    members: HashMap<AssetId<Shader>, Option<Vec<Member>>>,
    told: HashSet<String>,
}

pub(crate) fn pack_params(
    mut layouts: ResMut<Layouts>,
    mut shader_events: MessageReader<AssetEvent<Shader>>,
    mut material_events: MessageReader<AssetEvent<ShaderMaterial>>,
    shaders: Res<Assets<Shader>>,
    mut materials: ResMut<Assets<ShaderMaterial>>,
    server: Res<AssetServer>,
) {
    let mut new_shaders = HashSet::new();
    for event in shader_events.read() {
        match *event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } | AssetEvent::LoadedWithDependencies { id } | AssetEvent::Removed { id } => {
                layouts.members.remove(&id);
                new_shaders.insert(id);
            }
            AssetEvent::Unused { .. } => {}
        }
    }
    let mut dirty: HashSet<AssetId<ShaderMaterial>> = material_events
        .read()
        .filter_map(|event| match *event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } | AssetEvent::LoadedWithDependencies { id } => Some(id),
            _ => None,
        })
        .collect();
    if !new_shaders.is_empty() {
        dirty.extend(materials.iter().filter(|(_, material)| new_shaders.contains(&material.shader.id())).map(|(id, _)| id));
    }
    for id in dirty {
        let Some(material) = materials.get(id) else { continue };
        let shader = material.shader.id();
        if !layouts.members.contains_key(&shader) {
            // Not loaded yet: its load event brings the material back here.
            let Some(file) = shaders.get(shader) else { continue };
            let layout = members(file.source.as_str(), &file.path).inspect_err(|error| error!("{error}")).ok();
            layouts.members.insert(shader, layout);
        }
        let Some(Some(layout)) = layouts.members.get(&shader) else { continue };
        let (block, problems) = pack(layout, &material.params);
        let name = server.get_path(id).map_or_else(|| format!("{id:?}"), |path| path.to_string());
        for problem in problems {
            let message = format!("material {name}: {problem}");
            if layouts.told.insert(message.clone()) {
                warn!("{message}");
            }
        }
        // Written only when it differs: the write is a change, which brings it back here once.
        if block != material.block
            && let Some(mut material) = materials.get_mut(id)
        {
            material.block = block;
        }
    }
}
