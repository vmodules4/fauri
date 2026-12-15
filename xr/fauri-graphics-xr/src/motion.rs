//! Application SpaceWarp: a second, low-resolution pass that draws the scene's motion vectors
//! and depth (surfaces, then the background) into the two swapchains OpenXR made for them (`OxrSpaceWarp`). With them
//! the compositor extrapolates every other frame, and this renderer draws half as many.

use bevy::platform::collections::HashMap;

use ash::vk;
use ash::vk::Handle as _;
use bevy::prelude::*;
use bevy_mod_openxr::space_warp::{MOTION_FORMAT, OxrSpaceWarp, OxrSpaceWarpFrame};

use fauri_graphics_native::gpu::Gpu;
use crate::motion_pipeline::pipeline;

/// Per draw: where the object is and where it was a frame ago.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Push {
    model: [[f32; 4]; 4],
    prev_model: [[f32; 4]; 4],
}

/// The distance (metres) reported for the far end of the depth range.
const FAR: f32 = 10_000.0;

/// The compositor shows each frame twice, moved a quarter of its motion vectors back and a
/// quarter forward (the frame stands for the middle of its two refreshes). It scales the vectors
/// linearly, but a turning view does not move pixels linearly: with vectors measured over the
/// whole frame the two refreshes miss in opposite directions towards the edges of the view, and
/// the background shimmers as the head turns. So the vectors are measured over that quarter
/// (against the poses a quarter of a frame back) and scaled up to a frame: exact where it counts.
pub const STEP: f32 = 0.25;

pub struct MotionPass {
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    /// The background: no vertices, no depth written.
    sky: vk::Pipeline,
    images: (Vec<u64>, Vec<u64>),
    formats: (vk::Format, vk::Format),
    size: UVec2,
    /// By (motion image, depth image): the views and the framebuffer.
    targets: HashMap<(u32, u32), ([vk::ImageView; 2], vk::Framebuffer)>,
    /// The previous frame: the eyes (world from view), the objects, the tracking space.
    pub prev_views: Option<[Mat4; 2]>,
    /// The fraction of a frame the motion vectors look back (they are scaled up to a frame).
    pub step: f32,
    prev_models: HashMap<Entity, Mat4>,
    models: HashMap<Entity, Mat4>,
    prev_root: Option<Mat4>,
    /// Debugging: report the far plane as infinite (as Meta's sample does) instead of `FAR`.
    pub far_infinite: bool,
}

impl MotionPass {
    /// The pass for the session's SpaceWarp swapchains: kept while they are the same.
    pub fn ensure(slot: &mut Option<Self>, gpu: &Gpu, warp: &OxrSpaceWarp, frame_layout: vk::DescriptorSetLayout, cache: vk::PipelineCache) {
        if slot.as_ref().is_some_and(|pass| pass.images.0 == warp.motion_images && pass.images.1 == warp.depth_images) {
            return;
        }
        if let Some(old) = slot.take() {
            old.destroy(gpu);
        }
        *slot = Some(unsafe { Self::new(gpu, warp, frame_layout, cache) });
    }

    unsafe fn new(gpu: &Gpu, warp: &OxrSpaceWarp, frame_layout: vk::DescriptorSetLayout, cache: vk::PipelineCache) -> Self {
        let device = &gpu.device;
        let formats = (vk::Format::from_raw(MOTION_FORMAT as i32), vk::Format::from_raw(warp.depth_format as i32));
        let attachment = |format: vk::Format, layout: vk::ImageLayout| {
            vk::AttachmentDescription::default()
                .format(format)
                .samples(vk::SampleCountFlags::TYPE_1)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(layout)
        };
        let (color_layout, depth_layout) = (vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
        let attachments = [attachment(formats.0, color_layout), attachment(formats.1, depth_layout)];
        let color_ref = [vk::AttachmentReference::default().attachment(0).layout(color_layout)];
        let depth_ref = vk::AttachmentReference::default().attachment(1).layout(depth_layout);
        let subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_ref)
            .depth_stencil_attachment(&depth_ref);
        let masks = [0b11];
        let mut multiview = vk::RenderPassMultiviewCreateInfo::default().view_masks(&masks).correlation_masks(&masks);
        let info = vk::RenderPassCreateInfo::default().attachments(&attachments).subpasses(std::slice::from_ref(&subpass)).push_next(&mut multiview);
        let render_pass = unsafe { device.create_render_pass(&info, None).expect("motion pass") };

        let push = vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT).size(size_of::<Push>() as u32);
        let sets = [frame_layout];
        let layout_info = vk::PipelineLayoutCreateInfo::default().set_layouts(&sets).push_constant_ranges(std::slice::from_ref(&push));
        let layout = unsafe { device.create_pipeline_layout(&layout_info, None).expect("motion layout") };
        let sky = unsafe { pipeline(device, render_pass, layout, cache, true) };
        let pipeline = unsafe { pipeline(device, render_pass, layout, cache, false) };
        Self {
            render_pass,
            layout,
            pipeline,
            sky,
            images: (warp.motion_images.clone(), warp.depth_images.clone()),
            formats,
            size: warp.size,
            targets: HashMap::new(),
            prev_views: None,
            step: STEP,
            prev_models: HashMap::new(),
            models: HashMap::new(),
            prev_root: None,
            far_infinite: false,
        }
    }

    /// Applies the debug switches (`NativeRenderSettings::motion_debug`); returns where the eyes
    /// were a frame ago and the fraction of a frame the vectors look back.
    pub fn configure(&mut self, debug: u32) -> (Option<[Mat4; 2]>, f32) {
        self.far_infinite = debug & 2 != 0;
        self.step = if debug & 4 != 0 { 1.0 } else { STEP };
        (self.prev_views, self.step)
    }

    fn target(&mut self, gpu: &Gpu, index: (u32, u32)) -> vk::Framebuffer {
        if let Some((_, framebuffer)) = self.targets.get(&index) {
            return *framebuffer;
        }
        let view = |raw: u64, format: vk::Format, aspect: vk::ImageAspectFlags| {
            let info = vk::ImageCreateInfo::default().format(format).mip_levels(1).array_layers(2);
            unsafe { gpu.view(vk::Image::from_raw(raw), &info, vk::ImageViewType::TYPE_2D_ARRAY, aspect) }
        };
        let views = [
            view(self.images.0[index.0 as usize], self.formats.0, vk::ImageAspectFlags::COLOR),
            view(self.images.1[index.1 as usize], self.formats.1, vk::ImageAspectFlags::DEPTH),
        ];
        let info = vk::FramebufferCreateInfo::default().render_pass(self.render_pass).attachments(&views).width(self.size.x).height(self.size.y).layers(1);
        let framebuffer = unsafe { gpu.device.create_framebuffer(&info, None).expect("motion framebuffer") };
        self.targets.insert(index, (views, framebuffer));
        framebuffer
    }

    /// Starts the pass into the acquired images (`frame_set`: the frame's uniforms).
    pub fn begin(&mut self, gpu: &Gpu, cb: vk::CommandBuffer, index: (u32, u32), frame_set: vk::DescriptorSet) {
        let framebuffer = self.target(gpu, index);
        let device = &gpu.device;
        // Where nothing is drawn: alpha 1 (drawn pixels have 0), as in Meta's sample - the
        // compositor then works the background's motion out itself; far depth.
        let clear = [vk::ClearValue { color: vk::ClearColorValue { float32: [0.0, 0.0, 0.0, 1.0] } }, vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } }];
        let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: self.size.x, height: self.size.y } };
        let begin = vk::RenderPassBeginInfo::default().render_pass(self.render_pass).framebuffer(framebuffer).render_area(area).clear_values(&clear);
        let (w, h) = (self.size.x as f32, self.size.y as f32);
        unsafe {
            device.cmd_begin_render_pass(cb, &begin, vk::SubpassContents::INLINE);
            device.cmd_set_viewport(cb, 0, &[vk::Viewport { x: 0.0, y: h, width: w, height: -h, min_depth: 0.0, max_depth: 1.0 }]);
            device.cmd_set_scissor(cb, 0, &[area]);
            device.cmd_bind_pipeline(cb, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            device.cmd_bind_descriptor_sets(cb, vk::PipelineBindPoint::GRAPHICS, self.layout, 0, &[frame_set], &[]);
        }
        self.models.clear();
    }

    /// One object.
    pub fn draw(&mut self, device: &ash::Device, cb: vk::CommandBuffer, entity: Entity, model: Mat4, mesh: (vk::Buffer, vk::Buffer, u32)) {
        let prev = self.prev_models.get(&entity).map_or(model, |&prev| model * (1.0 - self.step) + prev * self.step);
        self.models.insert(entity, model);
        let push = Push { model: model.to_cols_array_2d(), prev_model: prev.to_cols_array_2d() };
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        unsafe {
            device.cmd_bind_vertex_buffers(cb, 0, &[mesh.0], &[0]);
            device.cmd_bind_index_buffer(cb, mesh.1, 0, vk::IndexType::UINT32);
            device.cmd_push_constants(cb, self.layout, stages, 0, bytemuck::bytes_of(&push));
            device.cmd_draw_indexed(cb, mesh.2, 1, 0, 0, 0);
        }
    }

    /// The background, where nothing was drawn.
    pub fn sky(&self, device: &ash::Device, cb: vk::CommandBuffer) {
        unsafe {
            device.cmd_bind_pipeline(cb, vk::PipelineBindPoint::GRAPHICS, self.sky);
            device.cmd_draw(cb, 3, 1, 0, 0);
        }
    }

    /// Ends the pass and remembers this frame for the next one. `root`: the tracking space in
    /// the world; the result is what the compositor needs to know about the frame.
    pub fn end(&mut self, device: &ash::Device, cb: vk::CommandBuffer, views: [Mat4; 2], root: Mat4, near: f32) -> OxrSpaceWarpFrame {
        unsafe { device.cmd_end_render_pass(cb) };
        std::mem::swap(&mut self.prev_models, &mut self.models);
        self.prev_views = Some(views);
        // How the application moved the tracking space: inverse(previous) * current.
        let delta = self.prev_root.map_or(Mat4::IDENTITY, |prev| prev.inverse() * root);
        self.prev_root = Some(root);
        let (_, rotation, translation) = delta.to_scale_rotation_translation();
        OxrSpaceWarpFrame {
            delta: openxr::Posef {
                orientation: openxr::Quaternionf { x: rotation.x, y: rotation.y, z: rotation.z, w: rotation.w },
                position: openxr::Vector3f { x: translation.x, y: translation.y, z: translation.z },
            },
            // This pass's depth: 0 is the near plane, 1 infinitely far - given as a finite distance
            // (at 10 km the depth differs from it by a millionth), safe for the compositor's maths.
            depth_0: near,
            depth_1: if self.far_infinite { f32::INFINITY } else { FAR },
        }
    }

    pub fn destroy(self, gpu: &Gpu) {
        unsafe {
            for (views, framebuffer) in self.targets.into_values() {
                gpu.device.destroy_framebuffer(framebuffer, None);
                for view in views {
                    gpu.device.destroy_image_view(view, None);
                }
            }
            gpu.device.destroy_pipeline(self.pipeline, None);
            gpu.device.destroy_pipeline(self.sky, None);
            gpu.device.destroy_pipeline_layout(self.layout, None);
            gpu.device.destroy_render_pass(self.render_pass, None);
        }
    }
}
