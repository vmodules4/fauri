//! The one render pass of a frame: every view at once (multiview: an XR swapchain's two array
//! layers), MSAA colour and depth that never leave tile memory, resolved straight into the
//! target's image (a window's, an XR swapchain's) at the end of the pass.

use ash::vk;
use bevy::math::{UVec2, Vec3};

use crate::gpu::{Gpu, GpuImage};

/// Fixed foveation: a fragment density map for each swapchain image (same order; OpenXR makes them),
/// 2 layers of `R8G8_UNORM`, kept in `FRAGMENT_DENSITY_MAP_OPTIMAL_EXT` layout.
pub struct DensityMaps<'a> {
    pub images: &'a [vk::Image],
    pub size: UVec2,
}

const DENSITY_LAYOUT: vk::ImageLayout = vk::ImageLayout::FRAGMENT_DENSITY_MAP_OPTIMAL_EXT;

pub struct Pass {
    pub render_pass: vk::RenderPass,
    pub size: UVec2,
    /// Views drawn at once (multiview layers).
    pub views: u32,
    color: Option<GpuImage>,
    depth: GpuImage,
    density: bool,
    /// Per swapchain image: its views (swapchain layers, density map) and the framebuffer.
    targets: Vec<(Vec<vk::ImageView>, vk::Framebuffer)>,
}

impl Pass {
    /// # Safety
    /// `swapchain` are the session's swapchain images (`views` layers each, `format`), `density`
    /// their density maps if the swapchain is foveated. A window passes no images and makes its
    /// framebuffers with [`Pass::window_framebuffer`].
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn new(
        gpu: &mut Gpu,
        swapchain: &[vk::Image],
        density: Option<DensityMaps>,
        format: vk::Format,
        size: UVec2,
        samples: vk::SampleCountFlags,
        depth_format: vk::Format,
        views: u32,
    ) -> Self {
        let multisampled = samples != vk::SampleCountFlags::TYPE_1;
        let attachment = |format: vk::Format, samples: vk::SampleCountFlags| {
            vk::AttachmentDescription::default()
                .format(format)
                .samples(samples)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
        };
        // The target image: everything in it is redrawn, only the result is stored, and it stays
        // in the layout its owner (wgpu, OpenXR) expects it in.
        let output = attachment(format, vk::SampleCountFlags::TYPE_1)
            .load_op(if multisampled { vk::AttachmentLoadOp::DONT_CARE } else { vk::AttachmentLoadOp::CLEAR })
            .store_op(vk::AttachmentStoreOp::STORE)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
        let depth = attachment(depth_format, samples).final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
        let color_ref = |index| vk::AttachmentReference::default().attachment(index).layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
        let depth_ref = vk::AttachmentReference::default().attachment(1).layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
        // Attachment order: [colour, depth, (resolve)].
        let (mut attachments, color_refs, resolve_refs) = if multisampled {
            let color = attachment(format, samples).final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL);
            (vec![color, depth, output], [color_ref(0)], vec![color_ref(2)])
        } else {
            (vec![output, depth], [color_ref(0)], vec![])
        };
        // The density map is last; the pass only reads it.
        let density_ref = vk::AttachmentReference::default().attachment(attachments.len() as u32).layout(DENSITY_LAYOUT);
        let mut density_info = vk::RenderPassFragmentDensityMapCreateInfoEXT::default().fragment_density_map_attachment(density_ref);
        if density.is_some() {
            attachments.push(
                attachment(vk::Format::R8G8_UNORM, vk::SampleCountFlags::TYPE_1)
                    .load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .initial_layout(DENSITY_LAYOUT)
                    .final_layout(DENSITY_LAYOUT),
            );
        }
        let mut subpass = vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_refs)
            .depth_stencil_attachment(&depth_ref);
        if multisampled {
            subpass = subpass.resolve_attachments(&resolve_refs);
        }
        let stages = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS;
        let dependency = vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(stages)
            .dst_stage_mask(stages)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE);
        let masks = [(1u32 << views) - 1];
        let mut multiview = vk::RenderPassMultiviewCreateInfo::default().view_masks(&masks).correlation_masks(&masks);
        let mut info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(std::slice::from_ref(&subpass))
            .dependencies(std::slice::from_ref(&dependency))
            .push_next(&mut multiview);
        if density.is_some() {
            info = info.push_next(&mut density_info);
        }
        let render_pass = unsafe { gpu.device.create_render_pass(&info, None).expect("render pass") };

        let image = |format: vk::Format, usage: vk::ImageUsageFlags| {
            vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(format)
                .extent(vk::Extent3D { width: size.x, height: size.y, depth: 1 })
                .mip_levels(1)
                .array_layers(views)
                .samples(samples)
                .usage(usage | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT)
        };
        let color = multisampled.then(|| gpu.transient_image(&image(format, vk::ImageUsageFlags::COLOR_ATTACHMENT), vk::ImageAspectFlags::COLOR));
        let depth = gpu.transient_image(&image(depth_format, vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT), vk::ImageAspectFlags::DEPTH);
        let output_info = image(format, vk::ImageUsageFlags::COLOR_ATTACHMENT).samples(vk::SampleCountFlags::TYPE_1);
        let density_info = density.as_ref().map(|density| {
            vk::ImageCreateInfo::default()
                .format(vk::Format::R8G8_UNORM)
                .extent(vk::Extent3D { width: density.size.x, height: density.size.y, depth: 1 })
                .mip_levels(1)
                .array_layers(2)
        });
        let targets = swapchain
            .iter()
            .enumerate()
            .map(|(index, &raw)| unsafe {
                let output = gpu.view(raw, &output_info, vk::ImageViewType::TYPE_2D_ARRAY, vk::ImageAspectFlags::COLOR);
                let mut owned = vec![output];
                if let (Some(density), Some(info)) = (&density, &density_info) {
                    owned.push(gpu.view(density.images[index], info, vk::ImageViewType::TYPE_2D_ARRAY, vk::ImageAspectFlags::COLOR));
                }
                let mut views = match &color {
                    Some(color) => vec![color.view, depth.view, output],
                    None => vec![output, depth.view],
                };
                views.extend(&owned[1..]);
                let info = vk::FramebufferCreateInfo::default()
                    .render_pass(render_pass)
                    .attachments(&views)
                    .width(size.x)
                    .height(size.y)
                    .layers(1);
                (owned, gpu.device.create_framebuffer(&info, None).expect("framebuffer"))
            })
            .collect();
        Self { render_pass, size, views, color, depth, density: density.is_some(), targets }
    }

    /// A framebuffer whose output is `view` (a window's image of this pass's size and format).
    /// The caller destroys it once the GPU is done with it.
    ///
    /// # Safety
    /// `view` is a live image view of this device, of the pass's size and format.
    pub unsafe fn window_framebuffer(&self, gpu: &Gpu, view: vk::ImageView) -> vk::Framebuffer {
        let views = match &self.color {
            Some(color) => vec![color.view, self.depth.view, view],
            None => vec![view, self.depth.view],
        };
        let info = vk::FramebufferCreateInfo::default().render_pass(self.render_pass).attachments(&views).width(self.size.x).height(self.size.y).layers(1);
        unsafe { gpu.device.create_framebuffer(&info, None).expect("framebuffer") }
    }

    pub fn foveated(&self) -> bool {
        self.density
    }

    pub fn framebuffer(&self, swapchain_index: u32) -> vk::Framebuffer {
        self.targets[swapchain_index as usize].1
    }

    /// Clear values in attachment order. `transparent`: nothing behind the scene (the sky is a
    /// compositor layer under this image).
    /// `clear`: the background's colour (linear), unless `transparent`.
    pub fn clear_values(&self, transparent: bool, clear: Vec3) -> Vec<vk::ClearValue> {
        let float32 = if transparent { [0.0; 4] } else { clear.extend(1.0).to_array() };
        let color = vk::ClearValue { color: vk::ClearColorValue { float32 } };
        // Reversed depth: far is 0.
        let depth = vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 0.0, stencil: 0 } };
        let mut values = if self.color.is_some() { vec![color, depth, color] } else { vec![color, depth] };
        if self.density {
            values.push(color);
        }
        values
    }

    pub fn destroy(self, gpu: &mut Gpu) {
        unsafe {
            for (views, framebuffer) in self.targets {
                gpu.device.destroy_framebuffer(framebuffer, None);
                for view in views {
                    gpu.device.destroy_image_view(view, None);
                }
            }
            gpu.device.destroy_render_pass(self.render_pass, None);
        }
        if let Some(color) = self.color {
            gpu.free_image(color);
        }
        gpu.free_image(self.depth);
    }
}
