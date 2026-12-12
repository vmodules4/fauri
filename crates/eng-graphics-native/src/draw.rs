//! Recording one frame's pass: opaque geometry front to back, the sky behind it, translucent
//! geometry back to front. Custom materials sort in with the rest.

use ash::vk;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::assets::GpuAssets;
use crate::batch::{Bound, Prepared, draw, key, runs};
use crate::cull::{Cache, Shown, world_sphere};
use crate::retained::{DrawKey, Retained};
use crate::custom::CustomShaders;
use crate::customs::Customs;
use crate::depth_pass::DepthPass;
use crate::extract::SceneFrame;
use crate::gpu::{Buffer, Gpu};
use crate::material::{Blend, PushConstants};
use crate::pipelines::INSTANCE_BINDING;
use crate::materials::Materials;
use crate::pass::Pass;
use crate::pipelines::Pipelines;
use crate::uniforms::FrameUniforms;

/// Everything a frame is drawn with.
pub struct Context<'a> {
    pub gpu: &'a Gpu,
    pub pass: &'a Pass,
    pub framebuffer: vk::Framebuffer,
    pub pipelines: &'a mut Pipelines,
    pub customs: &'a mut Customs,
    /// The scene's depth pass, when the frame draws it.
    pub depth: Option<&'a mut DepthPass>,
    pub shaders: &'a CustomShaders,
    pub materials: &'a mut Materials,
    pub assets: &'a GpuAssets,
    pub ubo: &'a Buffer,
    pub frame_set: vk::DescriptorSet,
    /// Something else draws the background (an XR compositor's sky layer or the room): it is
    /// left transparent.
    pub sky_layer: bool,
    /// This frame's buffer of the translucent draws' model matrices.
    pub instances: &'a mut Buffer,
    /// The retained draws, and which of them this frame shows (`Cache::prepare`).
    pub retained: &'a Retained,
    pub cache: &'a Cache,
    pub shown: Shown,
}

/// An opaque draw: a retained group (its instance buffer and count, and its key), or a custom
/// draw (neither).
pub type Opaque = (Prepared, Option<(vk::Buffer, u32)>, Option<DrawKey>);

/// The draws of a frame, by kind, as drawn.
pub struct Drawn {
    /// Opaque, nearest first: a retained group (its instance buffer, count and key), or a
    /// custom draw.
    pub opaque: Vec<Opaque>,
    pub translucent: Vec<Prepared>,
}

/// The pipeline, set and mesh a `StandardMaterial` group is drawn with (the push constants'
/// model is for custom draws only: instanced draws read theirs per instance), and whether it
/// has motion vectors.
fn standard(cx: &mut Context, key: DrawKey) -> Option<(Prepared, bool)> {
    let mesh = cx.assets.meshes.get(&key.1)?;
    let (data, set) = cx.materials.bind(cx.gpu, cx.assets, key.0)?;
    let (blend, params) = (data.key.blend, data.params);
    let pipeline = cx.pipelines.get(&cx.gpu.device, data.key);
    let push = PushConstants { material: params, ..default() };
    let depth = match cx.depth.as_deref_mut() {
        Some(pass) if blend == Blend::Opaque => Some(pass.standard(&cx.gpu.device, cx.pipelines, data.key.cull)),
        _ => None,
    };
    let prepared = Prepared {
        pipeline,
        layout: cx.pipelines.layout,
        set,
        custom: None,
        mesh: (mesh.vertices.raw, None, mesh.indices.raw, mesh.count),
        key: Some(self::key(pipeline, set, mesh.vertices.raw, &push)),
        push,
        sort: 0.0,
        entity: None,
        depth,
    };
    // Surfaces, blended ones too (a game board's plate, say), have motion vectors; glows do not.
    Some((prepared, !matches!(blend, Blend::Add | Blend::Multiply)))
}

/// `prepared` with the point lights whose highlights the object at `sphere` (world centre,
/// radius) shows; they are part of what instanced draws must share.
pub(crate) fn with_lights(prepared: Prepared, uniforms: &FrameUniforms, sphere: Vec4) -> Prepared {
    let push = PushConstants { lights: uniforms.pick_lights(sphere.truncate(), sphere.w), ..prepared.push };
    Prepared { push, key: Some(self::key(prepared.pipeline, prepared.set, prepared.mesh.0, &push)), ..prepared }
}

fn lists(cx: &mut Context, frame: &SceneFrame, uniforms: &FrameUniforms) -> Drawn {
    let mut lists = Drawn { opaque: Vec::new(), translucent: Vec::new() };
    let shown = std::mem::take(&mut cx.shown);
    for ready in &shown.opaque {
        let Some((prepared, _)) = standard(cx, ready.key) else { continue };
        let prepared = with_lights(Prepared { sort: ready.nearest, ..prepared }, uniforms, ready.sphere);
        lists.opaque.push((prepared, Some((ready.buffer, ready.count)), Some(ready.key)));
    }
    let mut templates: HashMap<DrawKey, Option<(Prepared, bool)>> = HashMap::default();
    for &(key, index, sort) in &shown.translucent {
        let template = match templates.get(&key) {
            Some(&template) => template,
            None => *templates.entry(key).or_insert(standard(cx, key)),
        };
        let Some((prepared, moves)) = template else { continue };
        let group = &cx.retained.groups[&key];
        let model = group.models[index as usize];
        let entity = moves.then_some(group.entities[index as usize]);
        let sphere = cx.assets.meshes.get(&key.1).map_or(Vec4::ZERO, |mesh| {
            let world = world_sphere(mesh.sphere, &model);
            Vec3::from(world.center).extend(world.radius)
        });
        let prepared = Prepared { push: PushConstants { model: model.to_cols_array_2d(), ..prepared.push }, sort, entity, ..prepared };
        lists.translucent.push(with_lights(prepared, uniforms, sphere));
    }
    cx.customs.begin_frame(cx.gpu);
    for item in &frame.custom {
        let Some(mesh) = cx.assets.meshes.get(&item.mesh) else { continue };
        let skinned = cx.shaders.0[item.shader].skinned;
        if skinned && (mesh.skin.is_none() || item.joints.is_none()) {
            continue;
        }
        let joints = match item.joints {
            Some((first, count)) if skinned => cx.customs.push_joints(&frame.joints[first..first + count]),
            _ => Some(cx.customs.no_joints()),
        };
        let Some(pipeline) = cx.customs.pipeline(cx.gpu, cx.pipelines, cx.shaders, item.shader, item.state) else { continue };
        let depth = match cx.depth.as_deref() {
            Some(pass) if item.state.blend == Blend::Opaque && item.state.depth_write && !skinned => cx.customs.depth_pipeline(cx.gpu, cx.pipelines, pass.render_pass, item.shader, item.state.cull),
            _ => None,
        };
        let (Some(uniform), Some(joints)) = (cx.customs.push_uniform(&item.uniform), joints) else { continue };
        let prepared = Prepared {
            pipeline,
            layout: cx.customs.material_layout,
            set: cx.materials.texture_set(cx.gpu, cx.assets, item.textures),
            custom: Some((cx.customs.set, [uniform, joints])),
            mesh: (mesh.vertices.raw, mesh.skin.as_ref().map(|skin| skin.raw), mesh.indices.raw, mesh.count),
            push: PushConstants { model: item.model.to_cols_array_2d(), ..default() },
            sort: uniforms.depth(item.model.transform_point3(mesh.sphere.truncate())) - item.state.order,
            entity: None,
            key: None,
            depth,
        };
        if item.state.blend.translucent() { lists.translucent.push(prepared) } else { lists.opaque.push((prepared, None, None)) }
    }
    // After `begin_frame`: their joints go into the same ring.
    crate::skinned::list(cx, frame, uniforms, &mut lists);
    // Front to back: what is hidden fails the early depth test instead of being shaded.
    lists.opaque.sort_by(|a, b| a.0.sort.total_cmp(&b.0.sort));
    lists.translucent.sort_by(|a, b| b.sort.total_cmp(&a.sort));
    lists
}

/// Records the frame's render pass; returns what it drew.
pub fn record(mut cx: Context, cb: vk::CommandBuffer, frame: &SceneFrame, uniforms: &FrameUniforms) -> Drawn {
    let Drawn { opaque, translucent } = lists(&mut cx, frame, uniforms);
    let device = &cx.gpu.device;
    // The translucent draws' model matrices, this frame's (a run of one key is one instanced draw).
    let models: &mut [[[f32; 4]; 4]] = bytemuck::cast_slice_mut(&mut cx.instances.mapped()[..translucent.len() * 64]);
    for (slot, p) in models.iter_mut().zip(&translucent) {
        *slot = p.push.model;
    }
    let sky = frame.sky.filter(|_| !cx.sky_layer).and_then(|(image, _)| cx.materials.sky(cx.gpu, cx.assets, image));

    unsafe {
        device.cmd_update_buffer(cb, cx.ubo.raw, 0, bytemuck::bytes_of(uniforms));
        let barrier = vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::TRANSFER_WRITE).dst_access_mask(vk::AccessFlags::UNIFORM_READ);
        let shaders = vk::PipelineStageFlags::VERTEX_SHADER | vk::PipelineStageFlags::FRAGMENT_SHADER;
        device.cmd_pipeline_barrier(cb, vk::PipelineStageFlags::TRANSFER, shaders, vk::DependencyFlags::empty(), &[barrier], &[], &[]);
        if let Some(depth) = cx.depth.as_deref() {
            crate::depth_pass::record(device, cb, depth, cx.pipelines.layout, cx.frame_set, &opaque);
        }

        let clear = cx.pass.clear_values(cx.sky_layer, frame.clear);
        let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: cx.pass.size.x, height: cx.pass.size.y } };
        let begin = vk::RenderPassBeginInfo::default().render_pass(cx.pass.render_pass).framebuffer(cx.framebuffer).render_area(area).clear_values(&clear);
        device.cmd_begin_render_pass(cb, &begin, vk::SubpassContents::INLINE);
        // Negative height: Y up as in wgpu (and Bevy's projections), as wgpu-hal does it.
        let (w, h) = (cx.pass.size.x as f32, cx.pass.size.y as f32);
        device.cmd_set_viewport(cb, 0, &[vk::Viewport { x: 0.0, y: h, width: w, height: -h, min_depth: 0.0, max_depth: 1.0 }]);
        device.cmd_set_scissor(cb, 0, &[area]);
        // Set 0 stays bound across both pipeline layouts (they share their first two sets).
        device.cmd_bind_descriptor_sets(cb, vk::PipelineBindPoint::GRAPHICS, cx.pipelines.layout, 0, &[cx.frame_set], &[]);

        let mut bound = Bound::default();
        for (prepared, instances, _) in &opaque {
            match instances {
                Some((buffer, count)) => {
                    device.cmd_bind_vertex_buffers(cb, INSTANCE_BINDING, &[*buffer], &[0]);
                    draw(device, cb, &mut bound, prepared, *count, 0);
                }
                None => draw(device, cb, &mut bound, prepared, 1, 0),
            }
        }
        if let Some(set) = sky {
            device.cmd_bind_pipeline(cb, vk::PipelineBindPoint::GRAPHICS, cx.pipelines.sky);
            device.cmd_bind_descriptor_sets(cb, vk::PipelineBindPoint::GRAPHICS, cx.pipelines.layout, 1, &[set], &[]);
            device.cmd_draw(cb, 3, 1, 0, 0);
            bound.pipeline = cx.pipelines.sky;
            bound.set = set;
        }
        device.cmd_bind_vertex_buffers(cb, INSTANCE_BINDING, &[cx.instances.raw], &[0]);
        for (run, count) in runs(&translucent) {
            draw(device, cb, &mut bound, &translucent[run], count, run as u32);
        }
        device.cmd_end_render_pass(cb);
    }
    Drawn { opaque, translucent }
}

impl Drawn {
    /// The drawn surfaces that move with their entity, for motion vectors: entity, model matrix,
    /// and the mesh (vertex buffer, index buffer, index count). Glows (additive, multiplied) have
    /// none.
    pub fn surfaces<'a>(&'a self, retained: &'a Retained, cache: &'a Cache, materials: &'a Materials) -> impl Iterator<Item = (Entity, Mat4, (vk::Buffer, vk::Buffer, u32))> + 'a {
        let groups = self.opaque.iter().filter_map(|(p, _, key)| Some((p, (*key)?))).flat_map(move |(p, key)| {
            let group = &retained.groups[&key];
            let moves = materials.data(key.0).is_some_and(|data| !matches!(data.key.blend, Blend::Add | Blend::Multiply));
            let visible = if moves { cache.visible(&key) } else { &[] };
            visible.iter().map(move |&index| (group.entities[index as usize], group.models[index as usize], (p.mesh.0, p.mesh.2, p.mesh.3)))
        });
        let translucent = self.translucent.iter().filter_map(|p| Some((p.entity?, Mat4::from_cols_array_2d(&p.push.model), (p.mesh.0, p.mesh.2, p.mesh.3))));
        groups.chain(translucent)
    }
}
