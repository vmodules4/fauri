//! The light a scene file brings (`fauri_scene::SceneLighting`, the imported `RenderSettings`) on
//! the 3D cameras: the flat ambient light, the sky (a strip of six faces made a cube texture),
//! the exposure pinned to [`UNIT_EXPOSURE_EV100`] so the imported intensities apply unchanged,
//! 4x MSAA, and - unless the project turns it off - the scene's depth for materials that read
//! it (`DepthPrepass`; shaders see `FAURI_SCENE_DEPTH`).

use bevy::camera::Exposure;
use bevy::core_pipeline::prepass::DepthPrepass;
use bevy::light::Skybox;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureViewDescriptor, TextureViewDimension};
use fauri_scene::SceneLighting;

use crate::UNIT_EXPOSURE_EV100;

pub struct SceneLightPlugin {
    /// The depth prepass on the cameras: materials see the scene's depth (exact ground fog) at
    /// the cost of drawing the opaque geometry's depth twice. A project turns it off when that
    /// costs its frame too much.
    pub scene_depth: bool,
}

impl Default for SceneLightPlugin {
    fn default() -> Self {
        Self { scene_depth: true }
    }
}

#[derive(Resource, Clone, Copy)]
struct SceneDepth(bool);

/// The sky being made a cube texture.
#[derive(Resource)]
struct Sky(Handle<Image>);

impl Plugin for SceneLightPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(SceneDepth(self.scene_depth)).add_systems(Update, (apply_lighting, prepare_sky).chain());
    }
}

/// When a scene's light appears, on the 3D cameras there are then (cameras made later, a
/// menu's say, are the application's to light).
fn apply_lighting(mut commands: Commands, server: Res<AssetServer>, depth: Res<SceneDepth>, settings: Query<&SceneLighting, Added<SceneLighting>>, cameras: Query<Entity, With<Camera3d>>) {
    for lighting in &settings {
        commands.insert_resource(GlobalAmbientLight { color: Color::LinearRgba(lighting.ambient), brightness: 1.0, ..default() });
        let sky = (!lighting.sky.is_empty()).then(|| server.load::<Image>(lighting.sky.clone()));
        for camera in &cameras {
            let mut camera = commands.entity(camera);
            camera.insert((Exposure { ev100: UNIT_EXPOSURE_EV100 }, Msaa::Sample4));
            if depth.0 {
                camera.insert(DepthPrepass);
            }
            match &sky {
                Some(sky) => camera.insert(Skybox { image: Some(sky.clone()), brightness: lighting.sky_brightness, ..default() }),
                // The sky of the scene shown before is not this one's.
                None => camera.remove::<Skybox>(),
            };
        }
        if let Some(sky) = sky {
            commands.insert_resource(Sky(sky));
        }
    }
}

/// The sky is a strip of six faces; make it a cube texture once loaded.
fn prepare_sky(sky: Option<Res<Sky>>, mut images: ResMut<Assets<Image>>, mut done: Local<Option<AssetId<Image>>>) {
    let Some(sky) = sky.as_ref().map(|sky| &sky.0) else { return };
    if *done == Some(sky.id()) {
        return;
    }
    let Some(mut image) = images.get_mut(sky) else { return };
    if image.texture_descriptor.array_layer_count() == 1 {
        let layers = image.height() / image.width();
        image.reinterpret_stacked_2d_as_array(layers).expect("the sky is six square faces");
        image.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    }
    *done = Some(sky.id());
}
