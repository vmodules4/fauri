//! Materials with their own shaders, drawn by the native renderer with a WGSL port that the
//! material's crate registers (whether or not the app ends up with a native renderer):
//!
//! ```ignore
//! app.add_native_material::<MyMaterial>(NativeMaterialDesc { shader: MY_WGSL, skinned: false, .. });
//! ```
//!
//! The port is written against `shaders/custom_prelude.wgsl` (prepended to it): the frame
//! uniforms, the per-draw push constants, an optional texture (group 1) and the material's
//! uniform at group 2 binding 0 (plus the joint matrices at binding 1 for skinned meshes).

use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;
use bevy::render::render_resource::encase::{UniformBuffer, internal::WriteInto};
use bevy::render::{Extract, ExtractSchedule, RenderApp};

use crate::extract::{SceneFrame, extract_frame};
use crate::material::{Blend, Cull};

/// Most joints a skinned draw may have (the shaders' joint array).
pub const MAX_JOINTS: usize = 32;
/// Largest material uniform (bytes).
pub const MAX_UNIFORM: usize = 256;

#[derive(Clone, Copy, Debug)]
pub struct CustomState {
    pub blend: Blend,
    pub cull: Cull,
    pub depth_write: bool,
    pub color_write: bool,
    /// Among translucent draws at the same distance, a larger order draws later.
    pub order: f32,
}

impl CustomState {
    /// Translucent: blended, no depth writes, ordered among draws at the same place (Bevy's
    /// `Material::depth_bias`).
    pub const fn translucent(cull: Cull, order: f32) -> Self {
        Self { blend: Blend::Blend, cull, depth_write: false, color_write: true, order }
    }
}

/// A material uniform in the std140 layout the ports read (for `NativeMaterialDesc::uniform`).
pub fn std140<T: ShaderType + WriteInto>(value: &T) -> Vec<u8> {
    let mut buffer = UniformBuffer::new(Vec::new());
    buffer.write(value).expect("uniform");
    buffer.into_inner()
}

pub struct NativeMaterialDesc<M> {
    /// WGSL written against `shaders/custom_prelude.wgsl`, with `vertex` and `fragment`.
    pub shader: &'static str,
    /// The vertex shader reads joints (vertex buffer 1 and the joint matrices). A material
    /// registered once each way draws its skinned meshes with one and the rest with the other;
    /// registered one way only, it draws only the meshes of that kind.
    pub skinned: bool,
    /// The material's uniform, std140 (at most `MAX_UNIFORM` bytes).
    pub uniform: fn(&M) -> Vec<u8>,
    pub texture: fn(&M) -> Option<AssetId<Image>>,
    pub state: fn(&M) -> CustomState,
}

pub struct CustomDraw {
    pub shader: usize,
    pub mesh: AssetId<Mesh>,
    pub model: Mat4,
    pub uniform: Vec<u8>,
    pub texture: Option<AssetId<Image>>,
    pub state: CustomState,
    /// First joint matrix in `SceneFrame::joints` and how many, for skinned draws.
    pub joints: Option<(usize, usize)>,
}

/// Registered shaders (render world): source and whether it is skinned.
#[derive(Resource, Default)]
pub struct CustomShaders(pub Vec<(&'static str, bool)>);

pub trait NativeMaterialApp {
    /// Draws `M` with the native renderer, whenever the app has one: it may be added before or
    /// after this call, or never (then this does nothing).
    fn add_native_material<M: Material>(&mut self, desc: NativeMaterialDesc<M>) -> &mut Self;
}

/// Main world: a native renderer target was added (`crate::install`).
#[derive(Resource)]
struct NativeActive;

/// A registration waiting for a target.
type Registration = Box<dyn FnOnce(&mut App) + Send + Sync>;

/// Main world: registrations made before any target was added.
#[derive(Resource, Default)]
struct Pending(Vec<Registration>);

/// From now on materials are registered at once; the ones waiting are registered now.
pub(crate) fn activate(app: &mut App) {
    app.insert_resource(NativeActive);
    let pending = app.world_mut().remove_resource::<Pending>().unwrap_or_default();
    for register in pending.0 {
        register(app);
    }
}

impl NativeMaterialApp for App {
    fn add_native_material<M: Material>(&mut self, desc: NativeMaterialDesc<M>) -> &mut Self {
        if !self.world().contains_resource::<NativeActive>() {
            self.world_mut().get_resource_or_init::<Pending>().0.push(Box::new(move |app: &mut App| register(app, desc)));
            return self;
        }
        register(self, desc);
        self
    }
}

fn register<M: Material>(app: &mut App, desc: NativeMaterialDesc<M>) {
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    let mut shaders = render_app.world_mut().get_resource_or_init::<CustomShaders>();
    let shader = shaders.0.len();
    shaders.0.push((desc.shader, desc.skinned));
    let (uniform, texture, state, skinned) = (desc.uniform, desc.texture, desc.state, desc.skinned);
    let extract = move |mut frame: ResMut<SceneFrame>,
                        draws: Extract<Query<(&GlobalTransform, &Mesh3d, &MeshMaterial3d<M>, &InheritedVisibility, Option<&SkinnedMesh>)>>,
                        materials: Extract<Res<Assets<M>>>,
                        transforms: Extract<Query<&GlobalTransform>>,
                        bindposes: Extract<Res<Assets<SkinnedMeshInverseBindposes>>>| {
        for (transform, mesh, material, visible, skin) in &draws {
            let Some(material) = materials.get(&material.0).filter(|_| visible.get() && skin.is_some() == skinned) else { continue };
            let joints = match skin {
                None => None,
                Some(skin) => {
                    let Some(poses) = bindposes.get(&skin.inverse_bindposes) else { continue };
                    let first = frame.joints.len();
                    let matrices: Option<Vec<Mat4>> = skin
                        .joints
                        .iter()
                        .take(MAX_JOINTS)
                        .zip(poses.iter())
                        .map(|(joint, pose)| transforms.get(*joint).ok().map(|joint| joint.to_matrix() * *pose))
                        .collect();
                    let Some(matrices) = matrices else { continue };
                    let count = matrices.len();
                    frame.joints.extend(matrices);
                    Some((first, count))
                }
            };
            frame.custom.push(CustomDraw {
                shader,
                mesh: mesh.id(),
                model: transform.to_matrix(),
                uniform: uniform(material),
                texture: texture(material),
                state: state(material),
                joints,
            });
        }
    };
    render_app.add_systems(ExtractSchedule, extract.after(extract_frame));
}
