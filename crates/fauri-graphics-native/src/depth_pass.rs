//! The scene's depth for materials that read it (`fauri::scene_depth`, `FAURI_SCENE_DEPTH`): before
//! the frame's pass, the opaque geometry's depth is drawn into a texture of its own - one
//! sample, a layer per view (multiview), stored and then read by the frame's shaders. Like a
//! depth prepass: the opaque geometry's vertices go through twice. On while the view's camera
//! has `DepthPrepass` (`SceneFrame::scene_depth`, set by the scene's light where the project
//! wants the scene's depth).
//!
//! What is in it: opaque `StandardMaterial` draws that are not skinned, and the materials with
//! their own shaders that ask for it (`CustomState::scene_depth`; their vertex shader alone, so
//! a masked one is there whole, as in Bevy's prepass with Bevy's own shaders). Left out: masked
//! and skinned `StandardMaterial` draws, everything translucent, the sky.

use ash::vk;
use bevy::math::UVec2;
use bevy::platform::collections::HashMap;

use crate::batch::{Bound, Prepared, draw};
use crate::draw::Opaque;
use crate::gpu::{Gpu, GpuImage};
use crate::material::Cull;
use crate::pipelines::{INSTANCE_BINDING, Pipelines, Vertices};

pub struct DepthPass {
    pub render_pass: vk::RenderPass,
    pub image: GpuImage,
    pub framebuffer: vk::Framebuffer,
    pub size: UVec2,
    /// Depth pipelines of the instanced standard vertex shader, by culling.
    standard: HashMap<Cull, vk::Pipeline>,
}

impl DepthPass {
    /// # Safety
    /// `gpu`'s device outlives the pass (destroyed with [`DepthPass::destroy`]).
    pub unsafe fn new(gpu: &mut Gpu, size: UVec2, views: u32, format: vk::Format) -> Self {
        let attachment = vk::AttachmentDescription::default()
            .format(format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL);
        let depth_ref = vk::AttachmentReference::default().attachment(0).layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
        let subpass = vk::SubpassDescription::default().pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS).depth_stencil_attachment(&depth_ref);
        let tests = vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
        let dependencies = [
            // The previous frame's shaders are done reading it before it is cleared.
            vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
                .dst_stage_mask(tests)
                .src_access_mask(vk::AccessFlags::SHADER_READ)
                .dst_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE),
            // The frame's shaders read what was written.
            vk::SubpassDependency::default()
                .src_subpass(0)
                .dst_subpass(vk::SUBPASS_EXTERNAL)
                .src_stage_mask(tests)
                .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
                .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ),
        ];
        let masks = [(1u32 << views) - 1];
        let mut multiview = vk::RenderPassMultiviewCreateInfo::default().view_masks(&masks).correlation_masks(&masks);
        let info = vk::RenderPassCreateInfo::default()
            .attachments(std::slice::from_ref(&attachment))
            .subpasses(std::slice::from_ref(&subpass))
            .dependencies(&dependencies)
            .push_next(&mut multiview);
        let render_pass = unsafe { gpu.device.create_render_pass(&info, None).expect("depth render pass") };
        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D { width: size.x, height: size.y, depth: 1 })
            .mip_levels(1)
            .array_layers(views)
            .samples(vk::SampleCountFlags::TYPE_1)
            .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED);
        let image = gpu.image(&image_info, vk::ImageViewType::TYPE_2D_ARRAY, vk::ImageAspectFlags::DEPTH, "scene depth");
        let views_of = [image.view];
        let framebuffer_info = vk::FramebufferCreateInfo::default().render_pass(render_pass).attachments(&views_of).width(size.x).height(size.y).layers(1);
        let framebuffer = unsafe { gpu.device.create_framebuffer(&framebuffer_info, None).expect("depth framebuffer") };
        Self { render_pass, image, framebuffer, size, standard: HashMap::default() }
    }

    /// The depth pipeline of instanced `StandardMaterial` draws culled `cull`.
    pub fn standard(&mut self, device: &ash::Device, pipelines: &Pipelines, cull: Cull) -> vk::Pipeline {
        let render_pass = self.render_pass;
        *self.standard.entry(cull).or_insert_with(|| unsafe { pipelines.build_depth(device, render_pass, pipelines.layout, pipelines.standard_vertex(), Vertices::Instanced, cull) })
    }

    pub fn destroy(self, gpu: &mut Gpu) {
        unsafe {
            for pipeline in self.standard.into_values() {
                gpu.device.destroy_pipeline(pipeline, None);
            }
            gpu.device.destroy_framebuffer(self.framebuffer, None);
            gpu.device.destroy_render_pass(self.render_pass, None);
        }
        gpu.free_image(self.image);
    }
}

impl Pipelines {
    /// The standard vertex shader (instanced `StandardMaterial` draws).
    pub fn standard_vertex(&self) -> vk::ShaderModule {
        self.standard[0]
    }

    /// A pipeline that only writes depth, for `render_pass` (one depth attachment, one sample:
    /// `depth_pass`), from a vertex shader alone.
    ///
    /// # Safety
    /// `layout` and `vertex` belong to `device`; `layout` matches what the shader reads.
    pub unsafe fn build_depth(&self, device: &ash::Device, render_pass: vk::RenderPass, layout: vk::PipelineLayout, vertex: vk::ShaderModule, vertices: Vertices, cull: Cull) -> vk::Pipeline {
        let stages = [vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::VERTEX).module(vertex).name(crate::pipelines::ENTRY_VERTEX)];
        let (buffers, attributes) = crate::pipelines::vertex_input(vertices);
        let input = vk::PipelineVertexInputStateCreateInfo::default().vertex_binding_descriptions(&buffers).vertex_attribute_descriptions(&attributes);
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default().cull_mode(crate::pipelines::cull_mode(cull)).front_face(vk::FrontFace::COUNTER_CLOCKWISE).line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default().depth_test_enable(true).depth_write_enable(true).depth_compare_op(vk::CompareOp::GREATER_OR_EQUAL);
        let blending = vk::PipelineColorBlendStateCreateInfo::default();
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&input)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blending)
            .dynamic_state(&dynamic)
            .layout(layout)
            .render_pass(render_pass);
        let started = std::time::Instant::now();
        let pipeline = unsafe { device.create_graphics_pipelines(self.cache, &[info], None).expect("depth pipeline")[0] };
        crate::spirv::PIPELINE_MICROS.fetch_add(started.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
        pipeline
    }
}

/// The scene's depth pass: the opaque draws that have a depth pipeline, into `depth`'s texture.
///
/// # Safety
/// `cb` is recording, outside a render pass.
pub(crate) unsafe fn record(device: &ash::Device, cb: vk::CommandBuffer, depth: &DepthPass, layout: vk::PipelineLayout, frame_set: vk::DescriptorSet, opaque: &[Opaque]) {
    // Reversed depth: far is 0.
    let clear = [vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 0.0, stencil: 0 } }];
    let area = vk::Rect2D { offset: vk::Offset2D::default(), extent: vk::Extent2D { width: depth.size.x, height: depth.size.y } };
    let begin = vk::RenderPassBeginInfo::default().render_pass(depth.render_pass).framebuffer(depth.framebuffer).render_area(area).clear_values(&clear);
    unsafe {
        device.cmd_begin_render_pass(cb, &begin, vk::SubpassContents::INLINE);
        let (w, h) = (depth.size.x as f32, depth.size.y as f32);
        device.cmd_set_viewport(cb, 0, &[vk::Viewport { x: 0.0, y: h, width: w, height: -h, min_depth: 0.0, max_depth: 1.0 }]);
        device.cmd_set_scissor(cb, 0, &[area]);
        device.cmd_bind_descriptor_sets(cb, vk::PipelineBindPoint::GRAPHICS, layout, 0, &[frame_set], &[]);
        let mut bound = Bound::default();
        for (prepared, instances, _) in opaque {
            let Some(pipeline) = prepared.depth else { continue };
            let prepared = Prepared { pipeline, ..*prepared };
            match instances {
                Some((buffer, count)) => {
                    device.cmd_bind_vertex_buffers(cb, INSTANCE_BINDING, &[*buffer], &[0]);
                    draw(device, cb, &mut bound, &prepared, *count, 0);
                }
                None => draw(device, cb, &mut bound, &prepared, 1, 0),
            }
        }
        device.cmd_end_render_pass(cb);
    }
}
