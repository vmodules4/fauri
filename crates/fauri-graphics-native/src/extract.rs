//! What the native renderer needs from the app's world, copied out of it each frame.
//!
//! Mesh, image and material data is converted when an asset appears or changes (before Bevy's
//! own extraction can drop the CPU copy of render-only images); lights, sky and custom draws are
//! read every frame. `StandardMaterial` draws are kept between frames (`retained`).

use bevy::asset::{AssetEvent, RenderAssetUsages};
use bevy::light::Skybox;
use bevy::prelude::*;
use bevy::render::Extract;

use crate::convert::{ImageData, MeshData, image_data, mesh_data};
use crate::custom::CustomDraw;
use crate::lights::PointLightData;
use crate::material::MaterialData;
use crate::skinned::SkinnedDraw;

/// Assets that appeared, changed (`Some`) or went away (`None`) since the last frame.
#[derive(Default)]
pub struct Captured {
    pub meshes: Vec<(AssetId<Mesh>, Option<MeshData>)>,
    pub images: Vec<(AssetId<Image>, Option<ImageData>)>,
    pub materials: Vec<(AssetId<StandardMaterial>, Option<MaterialData>)>,
}

/// The frame to draw, in the render world.
#[derive(Resource, Default)]
pub struct SceneFrame {
    /// Draws of materials registered with `add_native_material`.
    pub custom: Vec<CustomDraw>,
    /// Joint matrices of skinned custom draws (`CustomDraw::joints` index into it).
    pub joints: Vec<Mat4>,
    /// `StandardMaterial` draws of skinned meshes (their joints are in `joints` too).
    pub skinned: Vec<SkinnedDraw>,
    /// Direction towards each light, and its colour times illuminance (linear).
    pub lights: Vec<(Vec3, Vec3)>,
    /// The visible point lights (`lights::MAX_POINT_LIGHTS` of them are drawn).
    pub point_lights: Vec<PointLightData>,
    pub ambient: Vec3,
    /// The camera's clear colour (linear), where nothing is drawn and the sky is not.
    pub clear: Vec3,
    pub sky: Option<(AssetId<Image>, f32)>,
    /// A window's camera (`NativeView`): world from view, vertical field of view, near plane.
    pub camera: Option<(Mat4, f32, f32)>,
    /// Seconds since start, wrapped as Bevy's `globals.time` (shaders' `fauri::time()`).
    pub time: f32,
    /// The scene's depth is drawn for the materials (`depth_pass`): the view's camera has
    /// `DepthPrepass`, as in Bevy's renderer.
    pub scene_depth: bool,
    pub captured: Captured,
}

/// A camera the native renderer draws from: its sky is drawn, and a window target takes its
/// pose and field of view. The XR target marks the eyes' cameras itself. A window's Bevy camera
/// should see nothing of its own (a render layer no entity is on).
#[derive(Component, Clone, Copy, Default)]
pub struct NativeView;

/// Materials lit per vertex instead of per pixel: flat plates, where the light barely varies
/// across a triangle. Their pixels then cost a texture sample instead of the lighting model.
#[derive(Resource, Default)]
pub struct VertexLitMaterials(pub bevy::platform::collections::HashSet<AssetId<StandardMaterial>>);

/// Hands captured assets from the main world to the render world (the same `Arc` in both).
#[derive(Resource, Clone, Default)]
pub struct CapturedQueue(pub std::sync::Arc<std::sync::Mutex<Captured>>);

/// Main world, `Last`: converts assets that changed this frame.
///
/// What this renderer takes, Bevy's renderer would upload too (its cameras exist but never
/// draw): the taken meshes and images are marked main-world only, so Bevy leaves them out of its
/// render world. Pixels that were for rendering only (`RENDER_WORLD`) are dropped once taken.
pub fn capture_assets(
    queue: Res<CapturedQueue>,
    mut mesh_events: MessageReader<AssetEvent<Mesh>>,
    mut image_events: MessageReader<AssetEvent<Image>>,
    mut material_events: MessageReader<AssetEvent<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    materials: Res<Assets<StandardMaterial>>,
    vertex_lit: Res<VertexLitMaterials>,
) {
    let mut captured = queue.0.lock().unwrap();
    for event in mesh_events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(data) = meshes.get(*id).and_then(mesh_data) {
                    captured.meshes.push((*id, Some(data)));
                    if let Some(mesh) = meshes.get_mut_untracked(*id) {
                        mesh.asset_usage = RenderAssetUsages::MAIN_WORLD;
                    }
                }
            }
            AssetEvent::Removed { id } => captured.meshes.push((*id, None)),
            _ => {}
        }
    }
    for event in image_events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(data) = images.get(*id).and_then(image_data) {
                    captured.images.push((*id, Some(data)));
                    if let Some(image) = images.get_mut_untracked(*id) {
                        // Only the renderer needed the pixels: it has them now.
                        if image.asset_usage == RenderAssetUsages::RENDER_WORLD {
                            image.data = None;
                        }
                        image.asset_usage = RenderAssetUsages::MAIN_WORLD;
                    }
                }
            }
            AssetEvent::Removed { id } => captured.images.push((*id, None)),
            _ => {}
        }
    }
    let material_data = |id: AssetId<StandardMaterial>| {
        let material = materials.get(id)?;
        let data = MaterialData::from(material);
        Some(if vertex_lit.0.contains(&id) { data.vertex_lit(material) } else { data })
    };
    for event in material_events.read() {
        match event {
            AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                if let Some(data) = material_data(*id) {
                    captured.materials.push((*id, Some(data)));
                }
            }
            AssetEvent::Removed { id } => captured.materials.push((*id, None)),
            _ => {}
        }
    }
    // The set changed: its materials may have been captured before they were in it.
    if vertex_lit.is_changed() {
        captured.materials.extend(vertex_lit.0.iter().filter_map(|&id| Some((id, Some(material_data(id)?)))));
    }
}

/// The view's camera wants the scene's depth.
type DepthView = (With<NativeView>, With<bevy::core_pipeline::prepass::DepthPrepass>);

/// Render world, `ExtractSchedule`: the frame's lights, sky and camera. Runs before the
/// custom materials' and skinned meshes' extraction (which append to the cleared lists).
#[allow(clippy::too_many_arguments)]
pub fn extract_frame(
    mut frame: ResMut<SceneFrame>,
    queue: Res<CapturedQueue>,
    lights: Extract<Query<(&GlobalTransform, &DirectionalLight)>>,
    points: Extract<Query<(&GlobalTransform, &PointLight, &InheritedVisibility)>>,
    sky: Extract<Query<&Skybox, With<NativeView>>>,
    camera: Extract<Query<(&GlobalTransform, &Projection, &Camera), With<NativeView>>>,
    ambient: Extract<Option<Res<GlobalAmbientLight>>>,
    clear: Extract<Option<Res<ClearColor>>>,
    time: Extract<Res<Time>>,
    depth: Extract<Query<(), DepthView>>,
) {
    frame.time = time.elapsed_secs_wrapped();
    frame.scene_depth = !depth.is_empty();
    // Appended: what the renderer could not take yet (no session) waits for it.
    let new = std::mem::take(&mut *queue.0.lock().unwrap());
    frame.captured.meshes.extend(new.meshes);
    frame.captured.images.extend(new.images);
    frame.captured.materials.extend(new.materials);
    frame.custom.clear();
    frame.joints.clear();
    frame.skinned.clear();
    frame.lights = lights
        .iter()
        .map(|(transform, light)| (transform.back().as_vec3(), light.color.to_linear().to_vec3() * light.illuminance))
        .collect();
    frame.point_lights = points
        .iter()
        .filter(|(_, _, visible)| visible.get())
        .map(|(transform, light, _)| PointLightData::new(transform.translation(), light))
        .collect();
    frame.ambient = ambient.as_ref().map(|a| a.color.to_linear().to_vec3() * a.brightness).unwrap_or(Vec3::ZERO);
    let default_clear = clear.as_ref().map_or(Color::BLACK, |clear| clear.0);
    frame.clear = match camera.iter().next().map(|(_, _, camera)| &camera.clear_color) {
        Some(ClearColorConfig::Custom(color)) => color.to_linear().to_vec3(),
        Some(ClearColorConfig::None) => Vec3::ZERO,
        _ => default_clear.to_linear().to_vec3(),
    };
    frame.camera = camera.iter().next().map(|(transform, projection, _)| {
        let (fov, near) = match projection {
            Projection::Perspective(perspective) => (perspective.fov, perspective.near),
            _ => (std::f32::consts::FRAC_PI_4, 0.1),
        };
        (transform.to_matrix(), fov, near)
    });
    frame.sky = sky.iter().next().and_then(|sky| Some((sky.image.as_ref()?.id(), sky.brightness)));
}
