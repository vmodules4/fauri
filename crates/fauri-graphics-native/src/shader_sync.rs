//! Custom shaders from asset files: loaded through the asset server (so Bevy's `file_watcher`
//! reloads them), their text copied to the render world whenever it changes. `Customs` then
//! compiles the new text; until it compiles, the old pipelines keep drawing.

use bevy::prelude::*;
use bevy::render::Extract;
use bevy::shader::Shader;

use crate::custom::CustomShaders;

/// Main world: the handles that keep the files loaded.
#[derive(Resource, Default)]
struct Loaded(Vec<Handle<Shader>>);

/// Starts loading the shader file at `path` (in the assets).
pub(crate) fn load(app: &mut App, path: &'static str) -> AssetId<Shader> {
    let handle = app.world().resource::<AssetServer>().load::<Shader>(path);
    let id = handle.id();
    app.world_mut().get_resource_or_init::<Loaded>().0.push(handle);
    id
}

/// Render world: takes a file's text when it differs from the one compiled (a few short strings
/// compared per frame).
pub(crate) fn sync(mut shaders: ResMut<CustomShaders>, files: Extract<Res<Assets<Shader>>>) {
    for shader in shaders.bypass_change_detection().0.iter_mut() {
        let Some(file) = shader.asset.and_then(|id| files.get(id)) else { continue };
        if shader.name.is_empty() {
            shader.name = file.path.clone();
        }
        let text = file.source.as_str();
        if shader.source.as_deref() != Some(text) {
            shader.source = Some(text.to_owned());
            shader.version += 1;
        }
    }
}
