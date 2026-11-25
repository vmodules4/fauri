//! Recording one frame's pass: opaque geometry front to back, the sky behind it, translucent
//! geometry back to front. Custom materials sort in with the rest.

use ash::vk;
use bevy::prelude::*;

use crate::assets::GpuAssets;
use crate::custom::CustomShaders;
use crate::customs::Customs;
use crate::extract::SceneFrame;
use crate::gpu::{Buffer, Gpu};
use crate::material::{Blend, PushConstants};
use crate::materials::Materials;
use crate::motion::MotionPass;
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
    pub shaders: &'a CustomShaders,
    pub materials: &'a mut Materials,
    pub assets: &'a GpuAssets,
    pub ubo: &'a Buffer,
    pub frame_set: vk::DescriptorSet,
    /// SpaceWarp: the motion vector pass and the images acquired for it.
    pub motion: Option<(&'a mut MotionPass, (u32, u32))>,
    /// The tracking space in the world, and the near plane.
    pub root: Mat4,
    /// The compositor draws the sky (`sky_cube`): the background here is transparent.
    pub sky_layer: bool,
    /// The eyes: world from view.
    pub views: [Mat4; 2],
    /// Draw the background's motion vectors (else the compositor works them out, over a whole frame).
    pub motion_sky: bool,
    pub near: f32,
}

struct Prepared {
    pipeline: vk::Pipeline,
    layout: vk::PipelineLayout,
    set: vk::DescriptorSet,
    /// Custom materials: their set and dynamic offsets.
    custom: Option<(vk::DescriptorSet, [u32; 2])>,
    mesh: (vk::Buffer, Option<vk::Buffer>, vk::Buffer, u32),
    push: PushConstants,
    /// Distance from the eyes: opaque draws nearest first, translucent ones farthest first.
    sort: f32,
    /// `StandardMaterial` draws that write motion vectors: the entity.
    entity: Option<Entity>,
}

/// Returns what the compositor needs for SpaceWarp, if motion vectors were drawn.
pub fn record(cx: Context, cb: vk::CommandBuffer, frame: &SceneFrame, uniforms: &FrameUniforms) -> Option<bevy_mod_openxr::space_warp::OxrSpaceWarpFrame> {
    let device = &cx.gpu.device;
    let center = uniforms.center();
    let (mut opaque, mut translucent) = (Vec::new(), Vec::new());
    for item in &frame.draws {
        let Some(mesh) = cx.assets.meshes.get(&item.mesh) else { continue };
        let Some((data, set)) = cx.materials.bind(cx.gpu, cx.assets, item.material) else { continue };
        let (key, params) = (data.key, data.params);
        let prepared = Prepared {
            pipeline: cx.pipelines.get(device, key),
            layout: cx.pipelines.layout,
            set,
            custom: None,
            mesh: (mesh.vertices.raw, None, mesh.indices.raw, mesh.count),
            push: PushConstants { model: item.model.to_cols_array_2d(), material: params },
            sort: item.model.w_axis.truncate().distance(center),
            // Surfaces, blended ones too (a game board's plate, say); not glows, which have none.
            entity: (!matches!(key.blend, Blend::Add | Blend::Multiply)).then_some(item.entity),
        };
        if key.blend.translucent() { translucent.push(prepared) } else { opaque.push(prepared) }
    }
    cx.customs.begin_frame();
    for item in &frame.custom {
        let Some(mesh) = cx.assets.meshes.get(&item.mesh) else { continue };
        let skinned = cx.shaders.0[item.shader].1;
        if skinned && (mesh.skin.is_none() || item.joints.is_none()) {
            continue;
        }
        let joints = match item.joints {
            Some((first, count)) if skinned => cx.customs.push_joints(&frame.joints[first..first + count]),
            _ => Some(cx.customs.no_joints()),
        };
        let (Some(uniform), Some(joints)) = (cx.customs.push_uniform(&item.uniform), joints) else { continue };
        let prepared = Prepared {
            pipeline: cx.customs.pipeline(cx.gpu, cx.pipelines, cx.shaders, item.shader, item.state),
            layout: cx.customs.layout,
            set: cx.materials.texture_set(cx.gpu, cx.assets, item.texture),
            custom: Some((cx.customs.set, [uniform, joints])),
            mesh: (mesh.vertices.raw, mesh.skin.as_ref().map(|skin| skin.raw), mesh.indices.raw, mesh.count),
            push: PushConstants { model: item.model.to_cols_array_2d(), ..default() },
            sort: item.model.w_axis.truncate().distance(center) - item.state.order,
            entity: None,
        };
        if item.state.blend.translucent() { translucent.push(prepared) } else { opaque.push(prepared) }
    }
    // Front to back: what is hidden fails the early depth test instead of being shaded.
    opaque.sort_by(|a, b| a.sort.total_cmp(&b.sort));
    translucent.sort_by(|a, b| b.sort.total_cmp(&a.sort));
    let sky = frame.sky.filter(|_| !cx.sky_layer).and_then(|(image, _)| cx.materials.sky(cx.gpu, cx.assets, image));

    unsafe {
        device.cmd_update_buffer(cb, cx.ubo.raw, 0, bytemuck::bytes_of(uniforms));
        let barrier = vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::TRANSFER_WRITE).dst_access_mask(vk::AccessFlags::UNIFORM_READ);
        let shaders = vk::PipelineStageFlags::VERTEX_SHADER | vk::PipelineStageFlags::FRAGMENT_SHADER;
        device.cmd_pipeline_barrier(cb, vk::PipelineStageFlags::TRANSFER, shaders, vk::DependencyFlags::empty(), &[barrier], &[], &[]);

        let clear = cx.pass.clear_values(cx.sky_layer);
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
        for prepared in &opaque {
            draw(device, cb, &mut bound, prepared);
        }
        if let Some(set) = sky {
            device.cmd_bind_pipeline(cb, vk::PipelineBindPoint::GRAPHICS, cx.pipelines.sky);
            device.cmd_bind_descriptor_sets(cb, vk::PipelineBindPoint::GRAPHICS, cx.pipelines.layout, 1, &[set], &[]);
            device.cmd_draw(cb, 3, 1, 0, 0);
            bound.pipeline = cx.pipelines.sky;
            bound.set = set;
        }
        for prepared in &translucent {
            draw(device, cb, &mut bound, prepared);
        }
        device.cmd_end_render_pass(cb);
    }
    // SpaceWarp: the same surfaces again, small, as motion vectors and depth; then the sky.
    let (motion, index) = cx.motion?;
    motion.begin(cx.gpu, cb, index, cx.frame_set);
    for p in opaque.iter().chain(&translucent) {
        if let Some(entity) = p.entity {
            motion.draw(device, cb, entity, Mat4::from_cols_array_2d(&p.push.model), (p.mesh.0, p.mesh.2, p.mesh.3));
        }
    }
    if cx.motion_sky {
        motion.sky(device, cb);
    }
    Some(motion.end(device, cb, cx.views, cx.root, cx.near))
}

/// What is bound, so that only changes are recorded.
#[derive(Default)]
struct Bound {
    pipeline: vk::Pipeline,
    set: vk::DescriptorSet,
    vertices: (vk::Buffer, Option<vk::Buffer>),
}

unsafe fn draw(device: &ash::Device, cb: vk::CommandBuffer, bound: &mut Bound, p: &Prepared) {
    let graphics = vk::PipelineBindPoint::GRAPHICS;
    unsafe {
        if bound.pipeline != p.pipeline {
            device.cmd_bind_pipeline(cb, graphics, p.pipeline);
            bound.pipeline = p.pipeline;
        }
        if bound.set != p.set {
            device.cmd_bind_descriptor_sets(cb, graphics, p.layout, 1, &[p.set], &[]);
            bound.set = p.set;
        }
        if let Some((set, offsets)) = p.custom {
            device.cmd_bind_descriptor_sets(cb, graphics, p.layout, 2, &[set], &offsets);
        }
        let (vertices, skin, indices, count) = p.mesh;
        if bound.vertices != (vertices, skin) {
            device.cmd_bind_vertex_buffers(cb, 0, &[vertices], &[0]);
            if let Some(skin) = skin {
                device.cmd_bind_vertex_buffers(cb, 1, &[skin], &[0]);
            }
            device.cmd_bind_index_buffer(cb, indices, 0, vk::IndexType::UINT32);
            bound.vertices = (vertices, skin);
        }
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        device.cmd_push_constants(cb, p.layout, stages, 0, bytemuck::bytes_of(&p.push));
        device.cmd_draw_indexed(cb, count, 1, 0, 0, 0);
    }
}
