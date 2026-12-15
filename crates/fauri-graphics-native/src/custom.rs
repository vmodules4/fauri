//! Materials with their own shaders, drawn by the native renderer with the shader the
//! material's crate registers (whether or not the app ends up with a native renderer):
//!
//! ```ignore
//! app.add_native_material::<MyMaterial>(NativeMaterialDesc { shader: NativeShader::Text(MY_WGSL), skinned: false, .. });
//! ```
//!
//! The shader is the one Bevy's renderer draws the material with, written against the shader
//! API (`#import fauri`, see "Shader API" in engine/README.md) and composed with the native
//! renderer's module of it (`material_shader`): texture slots in group 1, the material's
//! uniform at group 2 binding 0, the joint matrices at binding 1 for skinned meshes. It is built
//! in or a file in the assets, compiled again when the file changes (`shader_sync`).

use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::render::render_resource::ShaderType;
use bevy::render::render_resource::encase::{UniformBuffer, internal::WriteInto};
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy::shader::Shader;

use crate::extract::{SceneFrame, extract_frame};
use crate::material::{Blend, Cull};

/// Most joints a skinned draw may have (the shaders' joint array).
pub const MAX_JOINTS: usize = 32;
/// Largest material uniform (bytes).
pub const MAX_UNIFORM: usize = 256;
/// Texture slots of a material (group 1: slot `i` is the texture at binding `2i` and its sampler
/// at `2i + 1`).
pub const TEXTURE_SLOTS: usize = 4;

/// A material's textures by slot (`None`: white).
pub type Textures = [Option<AssetId<Image>>; TEXTURE_SLOTS];

/// No textures.
pub const NO_TEXTURES: Textures = [None; TEXTURE_SLOTS];

/// Where a material's native shader comes from.
pub enum NativeShader<M> {
    /// Built into the program.
    Text(&'static str),
    /// A `.wgsl` file in the assets (path), compiled again when it changes (Bevy's `file_watcher`).
    Asset(&'static str),
    /// Each material names its own file (a material type for any shader).
    PerMaterial(fn(&M) -> AssetId<Shader>),
}

#[derive(Clone, Copy, Debug)]
pub struct CustomState {
    pub blend: Blend,
    pub cull: Cull,
    pub depth_write: bool,
    pub color_write: bool,
    /// Drawn into the scene's depth too (`depth_pass`), with its vertex shader alone: what
    /// `Material::enable_prepass` is in Bevy's renderer. Not for translucent draws.
    pub scene_depth: bool,
    /// Among translucent draws at the same distance, a larger order draws later.
    pub order: f32,
}

impl CustomState {
    /// Translucent: blended, no depth writes, ordered among draws at the same place (Bevy's
    /// `Material::depth_bias`).
    pub const fn translucent(cull: Cull, order: f32) -> Self {
        Self { blend: Blend::Blend, cull, depth_write: false, color_write: true, scene_depth: false, order }
    }

    /// Opaque: depth written, not in the scene's depth.
    pub const fn opaque(cull: Cull) -> Self {
        Self { blend: Blend::Opaque, cull, depth_write: true, color_write: true, scene_depth: false, order: 0.0 }
    }
}

/// A material uniform in the std140 layout its shader reads (for `NativeMaterialDesc::uniform`).
pub fn std140<T: ShaderType + WriteInto>(value: &T) -> Vec<u8> {
    let mut buffer = UniformBuffer::new(Vec::new());
    buffer.write(value).expect("uniform");
    buffer.into_inner()
}

pub struct NativeMaterialDesc<M> {
    /// WGSL with `vertex` and `fragment`, on the shader API.
    pub shader: NativeShader<M>,
    /// For skinned meshes: the shader is compiled with `SKINNED` and reads joints (vertex
    /// buffer 1 and the joint matrices). A material registered once each way draws its skinned
    /// meshes with one and the rest with the other; registered one way only, it draws only the
    /// meshes of that kind.
    pub skinned: bool,
    /// The material's uniform, std140 (at most `MAX_UNIFORM` bytes).
    pub uniform: fn(&M) -> Vec<u8>,
    pub textures: fn(&M) -> Textures,
    pub state: fn(&M) -> CustomState,
}

pub struct CustomDraw {
    pub shader: usize,
    pub mesh: AssetId<Mesh>,
    pub model: Mat4,
    pub uniform: Vec<u8>,
    pub textures: Textures,
    pub state: CustomState,
    /// First joint matrix in `SceneFrame::joints` and how many, for skinned draws.
    pub joints: Option<(usize, usize)>,
}

/// A registered shader (render world).
pub struct CustomShader {
    /// The WGSL; `None` while its file is loading.
    pub source: Option<String>,
    pub skinned: bool,
    /// Its file, or what it is, for messages.
    pub name: String,
    /// Changes whenever `source` does: pipelines built from an older one are rebuilt.
    pub version: u32,
    /// The file it comes from, if any.
    pub asset: Option<AssetId<Shader>>,
}

/// Registered shaders (render world), indexed by `CustomDraw::shader`.
#[derive(Resource, Default)]
pub struct CustomShaders(pub Vec<CustomShader>);

impl CustomShaders {
    /// The index of the shader file `asset` for skinned meshes or the rest, added on first
    /// use: its text comes with `shader_sync`.
    pub fn of_asset(&mut self, asset: AssetId<Shader>, skinned: bool) -> usize {
        if let Some(index) = self.0.iter().position(|shader| shader.asset == Some(asset) && shader.skinned == skinned) {
            return index;
        }
        self.0.push(CustomShader { source: None, skinned, name: String::new(), version: 0, asset: Some(asset) });
        self.0.len() - 1
    }
}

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
    if app.get_sub_app(RenderApp).is_none() {
        return;
    }
    let fixed = match desc.shader {
        NativeShader::Text(text) => Some((Some(text.to_owned()), None, format!("the built-in shader of {}", M::type_path()))),
        NativeShader::Asset(path) => Some((None, Some(crate::shader_sync::load(app, path)), path.to_owned())),
        NativeShader::PerMaterial(_) => None,
    };
    let per_material = match desc.shader {
        NativeShader::PerMaterial(of) => Some(of),
        _ => None,
    };
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    let mut shaders = render_app.world_mut().get_resource_or_init::<CustomShaders>();
    let fixed = fixed.map(|(source, asset, name)| {
        shaders.0.push(CustomShader { source, skinned: desc.skinned, name, version: 0, asset });
        shaders.0.len() - 1
    });
    let (uniform, textures, state, skinned) = (desc.uniform, desc.textures, desc.state, desc.skinned);
    let extract = move |mut frame: ResMut<SceneFrame>,
                        mut shaders: ResMut<CustomShaders>,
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
            let shader = match (fixed, per_material) {
                (Some(index), _) => index,
                (None, Some(of)) => shaders.of_asset(of(material), skinned),
                (None, None) => continue,
            };
            frame.custom.push(CustomDraw {
                shader,
                mesh: mesh.id(),
                model: transform.to_matrix(),
                uniform: uniform(material),
                textures: textures(material),
                state: state(material),
                joints,
            });
        }
    };
    render_app.add_systems(ExtractSchedule, extract.after(extract_frame));
}
