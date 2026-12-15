//! Lighting and sky, every value given by the application.
//!
//! Unity (URP, linear) works in unit-less light intensities; Bevy is physically based. To keep
//! numbers taken from a Unity scene meaningful, pin the camera exposure at
//! [`UNIT_EXPOSURE_EV100`] (the exposure factor is then exactly 1) and use Unity's values
//! directly: a directional light of intensity `I` becomes an illuminance of `I * PI` (URP folds
//! the Lambert `1/PI` into the light).

use bevy::{
    camera::Exposure,
    core_pipeline::tonemapping::Tonemapping,
    light::Skybox,
    prelude::*,
    render::render_resource::{TextureViewDescriptor, TextureViewDimension},
};

use crate::SkyAssets;

/// `ev100` at which Bevy's exposure factor `1 / (2^ev100 * 1.2)` equals 1.
pub const UNIT_EXPOSURE_EV100: f32 = -0.263_034_4;

/// The lights, the background and the sky of the scene. Every `Camera3d` the application
/// spawns (a flat-screen camera, each XR eye) gets the exposure, no tonemapping and - unless
/// hidden - the sky of the [`SkyAssets`] set, which the application registers for its screens.
#[derive(Clone)]
pub struct EnvironmentPlugin {
    pub clear_color: Color,
    pub ambient: GlobalAmbientLight,
    /// Spawned at start-up, in this order.
    pub lights: Vec<(DirectionalLight, Transform)>,
    /// Multiplies the sky texture.
    pub sky_brightness: f32,
    pub exposure: Exposure,
    /// Do not draw the sky (passthrough, or to rule it out when debugging a device).
    pub hide_sky: bool,
}

/// What [`decorate_cameras`] puts on a camera.
#[derive(Resource, Clone)]
struct CameraLook {
    exposure: Exposure,
    sky_brightness: f32,
    hide_sky: bool,
}

impl Plugin for EnvironmentPlugin {
    fn build(&self, app: &mut App) {
        let lights = self.lights.clone();
        app.insert_resource(CameraLook { exposure: self.exposure, sky_brightness: self.sky_brightness, hide_sky: self.hide_sky })
            .insert_resource(ClearColor(self.clear_color))
            .insert_resource(self.ambient.clone())
            .add_systems(Startup, move |mut commands: Commands| {
                for (light, transform) in &lights {
                    commands.spawn((light.clone(), *transform));
                }
            })
            .add_systems(Update, (prepare_skybox, decorate_cameras));
    }
}

/// The sky is stored as a strip of six faces; turn it into a cube texture once loaded.
fn prepare_skybox(assets: Res<SkyAssets>, mut images: ResMut<Assets<Image>>, mut done: Local<bool>) {
    if *done {
        return;
    }
    let Some(mut image) = images.get_mut(&assets.skybox) else {
        return;
    };
    if image.texture_descriptor.array_layer_count() == 1 {
        let layers = image.height() / image.width();
        image
            .reinterpret_stacked_2d_as_array(layers)
            .expect("skybox strip is six square faces");
        image.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..default()
        });
        // From here on it is only drawn: let the pixels go once they are on the GPU.
        image.asset_usage = bevy::asset::RenderAssetUsages::RENDER_WORLD;
    }
    *done = true;
}

#[derive(Component)]
struct Decorated;

/// Every 3D camera (the desktop camera, or each XR eye) gets the sky and the exposure.
fn decorate_cameras(
    mut commands: Commands,
    assets: Res<SkyAssets>,
    look: Res<CameraLook>,
    cameras: Query<Entity, (With<Camera3d>, Without<Decorated>)>,
) {
    for camera in &cameras {
        let mut camera = commands.entity(camera);
        camera.insert((
            Decorated,
            look.exposure,
            Tonemapping::None,
            // The scene is lit by directional lights only. Clustering point / spot lights
            // on the default grid costs about 1 MB of buffer allocations every frame for nothing
            // (`None` is not usable: the renderer then creates a zero-sized texture).
            bevy::light::cluster::ClusterConfig::Single,
        ));
        if !look.hide_sky {
            camera.insert(Skybox { image: Some(assets.skybox.clone()), brightness: look.sky_brightness, ..default() });
        }
    }
}
