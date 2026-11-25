//! What the native renderer needs from the app's world, copied out of it each frame.
//!
//! Mesh, image and material data is converted when an asset appears or changes (before Bevy's
//! own extraction can drop the CPU copy of render-only images); the draw list, lights and sky
//! are read every frame.

use bevy::asset::{AssetEvent, RenderAssetUsages};
use bevy::light::Skybox;
use bevy::prelude::*;
use bevy::render::Extract;
use bevy_mod_xr::camera::XrCamera;

use crate::convert::{ImageData, MeshData, image_data, mesh_data};
use crate::custom::CustomDraw;
use crate::material::MaterialData;

/// Assets that appeared, changed (`Some`) or went away (`None`) since the last frame.
#[derive(Default)]
pub struct Captured {
    pub meshes: Vec<(AssetId<Mesh>, Option<MeshData>)>,
    pub images: Vec<(AssetId<Image>, Option<ImageData>)>,
    pub materials: Vec<(AssetId<StandardMaterial>, Option<MaterialData>)>,
}

pub struct DrawItem {
    /// Main-world entity: tells the objects apart from frame to frame (motion vectors).
    pub entity: Entity,
    pub mesh: AssetId<Mesh>,
    pub material: AssetId<StandardMaterial>,
    pub model: Mat4,
}

/// The frame to draw, in the render world.
#[derive(Resource, Default)]
pub struct SceneFrame {
    pub draws: Vec<DrawItem>,
    /// Draws of materials registered with `add_native_material`.
    pub custom: Vec<CustomDraw>,
    /// Joint matrices of skinned custom draws (`CustomDraw::joints` index into it).
    pub joints: Vec<Mat4>,
    /// Direction towards each light, and its colour times illuminance (linear).
    pub lights: Vec<(Vec3, Vec3)>,
    pub ambient: Vec3,
    pub sky: Option<(AssetId<Image>, f32)>,
    pub captured: Captured,
}

/// Materials lit per vertex instead of per pixel: flat plates, where the light barely varies
/// across a triangle. Their pixels then cost a texture sample instead of the lighting model.
#[derive(Resource, Default)]
pub struct VertexLitMaterials(pub bevy::platform::collections::HashSet<AssetId<StandardMaterial>>);

/// Main world: show the room around the player (the headset's cameras) instead of the sky.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub struct Passthrough(pub bool);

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

/// Render world, `ExtractSchedule`: the frame's draw list, lights and sky. Runs before the
/// custom materials' extraction (which appends to the cleared lists).
pub fn extract_frame(
    mut frame: ResMut<SceneFrame>,
    queue: Res<CapturedQueue>,
    draws: Extract<Query<(Entity, &GlobalTransform, &Mesh3d, &MeshMaterial3d<StandardMaterial>, &InheritedVisibility)>>,
    lights: Extract<Query<(&GlobalTransform, &DirectionalLight)>>,
    sky: Extract<Query<&Skybox, With<XrCamera>>>,
    ambient: Extract<Option<Res<GlobalAmbientLight>>>,
    passthrough: Extract<Option<Res<Passthrough>>>,
    room: Option<ResMut<bevy_mod_openxr::passthrough::OxrPassthroughLayer>>,
) {
    // Appended: what the renderer could not take yet (no session) waits for it.
    let new = std::mem::take(&mut *queue.0.lock().unwrap());
    frame.captured.meshes.extend(new.meshes);
    frame.captured.images.extend(new.images);
    frame.captured.materials.extend(new.materials);
    frame.custom.clear();
    frame.joints.clear();
    frame.draws.clear();
    frame.draws.extend(draws.iter().filter(|(.., visible)| visible.get()).map(|(entity, transform, mesh, material, _)| DrawItem {
        entity,
        mesh: mesh.id(),
        material: material.id(),
        model: transform.to_matrix(),
    }));
    frame.lights = lights
        .iter()
        .map(|(transform, light)| (transform.back().as_vec3(), light.color.to_linear().to_vec3() * light.illuminance))
        .collect();
    frame.ambient = ambient.as_ref().map(|a| a.color.to_linear().to_vec3() * a.brightness).unwrap_or(Vec3::ZERO);
    // Passthrough: asked of the compositor; the renderer follows once it is shown.
    let wanted = passthrough.as_ref().is_some_and(|passthrough| passthrough.0);
    if let Some(mut room) = room.filter(|room| room.wanted != wanted) {
        room.wanted = wanted;
    }
    frame.sky = sky.iter().next().and_then(|sky| Some((sky.image.as_ref()?.id(), sky.brightness)));
}
