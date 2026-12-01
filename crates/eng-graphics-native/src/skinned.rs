//! `StandardMaterial` on skinned meshes (avatars from Unity): drawn every frame with their joint
//! matrices, like skinned custom draws (the same ring of joints, the same 32-joint limit), by a
//! skinned variant of the standard pipeline: its own vertex shader, the standard fragment
//! shaders. They are not retained, instanced or culled (a scene has a few), and have no motion
//! vectors. A skin with more joints than the limit is not drawn (with a warning).

use ash::vk;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::render::Extract;

use crate::batch::Prepared;
use crate::custom::MAX_JOINTS;
use crate::draw::{Context, Drawn, with_lights};
use crate::extract::SceneFrame;
use crate::material::{PipelineKey, PushConstants};
use crate::pipelines::{Pipelines, State, Vertices};
use crate::shaders::standard_skinned;

/// A skinned `StandardMaterial` draw of the frame.
pub struct SkinnedDraw {
    pub material: AssetId<StandardMaterial>,
    pub mesh: AssetId<Mesh>,
    /// First joint matrix in `SceneFrame::joints` and how many.
    pub joints: (usize, usize),
}

type Skinned<'a> = (Entity, &'a Mesh3d, &'a MeshMaterial3d<StandardMaterial>, &'a InheritedVisibility, &'a SkinnedMesh);

/// Render world, `ExtractSchedule`, after `extract_frame`: the frame's skinned draws and their
/// joints (world matrices: the entity's own transform is not used, as in Bevy).
pub fn extract_skinned(
    mut frame: ResMut<SceneFrame>,
    draws: Extract<Query<Skinned>>,
    transforms: Extract<Query<&GlobalTransform>>,
    bindposes: Extract<Res<Assets<SkinnedMeshInverseBindposes>>>,
    mut warned: Local<HashSet<Entity>>,
) {
    for (entity, mesh, material, visible, skin) in &draws {
        if !visible.get() {
            continue;
        }
        if skin.joints.len() > MAX_JOINTS {
            if warned.insert(entity) {
                warn!("native renderer: {entity} has {} joints (at most {MAX_JOINTS}), not drawn", skin.joints.len());
            }
            continue;
        }
        let Some(poses) = bindposes.get(&skin.inverse_bindposes) else { continue };
        let matrices: Option<Vec<Mat4>> =
            skin.joints.iter().zip(poses.iter()).map(|(joint, pose)| transforms.get(*joint).ok().map(|joint| joint.to_matrix() * *pose)).collect();
        let Some(matrices) = matrices else { continue };
        let joints = (frame.joints.len(), matrices.len());
        frame.joints.extend(matrices);
        frame.skinned.push(SkinnedDraw { material: material.id(), mesh: mesh.id(), joints });
    }
}

/// The skinned pipelines of a target, made when first needed (most scenes have none).
#[derive(Default)]
pub struct SkinnedPipelines {
    vertex: Option<vk::ShaderModule>,
    by_key: HashMap<PipelineKey, vk::Pipeline>,
}

impl SkinnedPipelines {
    /// The pipeline for `key`, with the custom materials' `layout` (its set 2 holds the joints).
    pub fn get(&mut self, device: &ash::Device, pipelines: &Pipelines, layout: vk::PipelineLayout, key: PipelineKey) -> vk::Pipeline {
        if let Some(&pipeline) = self.by_key.get(&key) {
            return pipeline;
        }
        let vertex = *self.vertex.get_or_insert_with(|| {
            let code = crate::spirv::spirv(&standard_skinned(pipelines.f16, pipelines.lighting), naga::ShaderStage::Vertex, "vertex");
            unsafe { device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None).expect("shader") }
        });
        let (fragment, entry) = pipelines.fragment(key.blend);
        let state = State { blend: key.blend, cull: key.cull, depth_write: !key.blend.translucent(), color_write: true };
        let pipeline = unsafe { pipelines.build(device, layout, [vertex, fragment], entry, Vertices::Skinned, state) };
        self.by_key.insert(key, pipeline);
        pipeline
    }
}

/// Adds the frame's skinned draws to `lists` (after the custom draws: their joints share the
/// ring, which `Customs::begin_frame` has moved on).
pub fn list(cx: &mut Context, frame: &SceneFrame, uniforms: &crate::uniforms::FrameUniforms, lists: &mut Drawn) {
    for item in &frame.skinned {
        let Some(mesh) = cx.assets.meshes.get(&item.mesh) else { continue };
        let Some(skin) = mesh.skin.as_ref() else { continue };
        let Some((data, set)) = cx.materials.bind(cx.gpu, cx.assets, item.material) else { continue };
        let (key, params) = (data.key, data.params);
        let (first, count) = item.joints;
        let Some(joints) = cx.customs.push_joints(&frame.joints[first..first + count]) else { continue };
        let layout = cx.customs.layout;
        let pipeline = cx.customs.skinned.get(&cx.gpu.device, cx.pipelines, layout, key);
        // Where the skin is: its bounds as the first joint carries them.
        let world = frame.joints[first].transform_point3(mesh.sphere.truncate());
        let prepared = Prepared {
            pipeline,
            layout,
            set,
            custom: Some((cx.customs.set, [cx.customs.no_joints(), joints])),
            mesh: (mesh.vertices.raw, Some(skin.raw), mesh.indices.raw, mesh.count),
            push: PushConstants { material: params, ..default() },
            sort: uniforms.depth(world),
            entity: None,
            key: None,
        };
        let prepared = Prepared { key: None, ..with_lights(prepared, uniforms, world.extend(mesh.sphere.w)) };
        if key.blend.translucent() { lists.translucent.push(prepared) } else { lists.opaque.push((prepared, None, None)) }
    }
}
