//! What every target shares: the GPU resources, the uploads, recording a frame's pass and the
//! end-of-frame bookkeeping. A target (a window, the XR swapchain) owns a [`Renderer`] and builds
//! a [`Target`] for its images, then each frame calls [`Renderer::upload`], [`Renderer::draw`]
//! and [`Renderer::end_frame`] around its own steps.

use ash::vk;
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use gpu_allocator::MemoryLocation;

use crate::NativeRenderSettings;
use crate::assets::GpuAssets;
use crate::batch::Instances;
use crate::cache::PipelineCache;
use crate::convert::ImageData;
use crate::cull::Cache;
use crate::custom::CustomShaders;
use crate::customs::Customs;
use crate::depth_pass::DepthPass;
use crate::draw::{Context, Drawn};
use crate::extract::{Captured, SceneFrame};
use crate::gpu::{Buffer, Gpu, GpuImage, frame_set};
use crate::materials::Materials;
use crate::pass::Pass;
use crate::pipelines::Pipelines;
use crate::retained::Retained;
use crate::stats::Stats;
use crate::uniforms::FrameUniforms;

/// The pass of a target's images, and the pipelines made for it.
pub struct Target {
    pub pass: Pass,
    pub pipelines: Pipelines,
    pub customs: Customs,
    /// The scene's depth pass, made when a frame first wants it.
    pub depth: Option<DepthPass>,
}

pub struct Renderer {
    pub gpu: Gpu,
    pub assets: GpuAssets,
    pub materials: Option<Materials>,
    white: Option<GpuImage>,
    ubo: Buffer,
    frame_set: vk::DescriptorSet,
    /// The lighting math runs in half precision.
    pub f16: bool,
    pub lighting: u32,
    pub depth_format: vk::Format,
    pub cache: PipelineCache,
    stats: Stats,
    /// The translucent draws' model matrices, per frame.
    instances: Instances,
    /// The retained groups' visible instances.
    pub groups: Cache,
}

impl Renderer {
    /// `f16_arithmetic`: the platform knows the device computes in f16 even without wgpu's
    /// `SHADER_F16` (the Quest: no 16-bit uniform buffers).
    pub fn new(device: &RenderDevice, settings: &NativeRenderSettings, f16_arithmetic: bool) -> Self {
        let mut gpu = unsafe { Gpu::new(device) };
        let usage = vk::BufferUsageFlags::UNIFORM_BUFFER | vk::BufferUsageFlags::TRANSFER_DST;
        let ubo = gpu.buffer(size_of::<FrameUniforms>() as u64, usage, MemoryLocation::GpuOnly, "frame");
        let f16 = settings.half_precision && (device.features().contains(wgpu::Features::SHADER_F16) || f16_arithmetic);
        let cache = PipelineCache::new(&gpu.device, settings.pipeline_cache.clone());
        Self {
            gpu,
            assets: GpuAssets::default(),
            materials: None,
            white: None,
            ubo,
            frame_set: vk::DescriptorSet::null(),
            f16,
            lighting: settings.lighting,
            depth_format: if settings.depth16 { vk::Format::D16_UNORM } else { vk::Format::D32_SFLOAT },
            cache,
            stats: Stats::default(),
            instances: Instances::default(),
            groups: Cache::default(),
        }
    }

    /// The pipelines for `pass` (made by the target for its images).
    pub fn target(&mut self, pass: Pass, samples: vk::SampleCountFlags) -> Target {
        let pipelines = unsafe { Pipelines::new(&self.gpu.device, pass.render_pass, samples, self.f16, self.lighting, self.cache.raw, self.depth_format == vk::Format::D32_SFLOAT) };
        if self.frame_set == vk::DescriptorSet::null() {
            self.frame_set = frame_set(&self.gpu, pipelines.frame_layout, self.ubo.raw);
        }
        let customs = Customs::new(&mut self.gpu, pipelines.frame_layout, pipelines.material_layout, pipelines.textures_layout);
        Target { pass, pipelines, customs, depth: None }
    }

    /// Frees a target's images and pass (once the GPU is done with them).
    pub fn drop_target(&mut self, target: Target) {
        target.pass.destroy(&mut self.gpu);
        if let Some(depth) = target.depth {
            depth.destroy(&mut self.gpu);
        }
    }

    /// Records the uploads of what was captured (before the pass). False until the materials
    /// exist (the first target).
    pub fn upload(&mut self, cb: vk::CommandBuffer, target: &Target, captured: Captured) -> bool {
        if self.materials.is_none() {
            let white = self.white(cb);
            self.materials = Some(Materials::new(&self.gpu, target.pipelines.material_layout, target.pipelines.textures_layout, white));
        }
        let Some(materials) = self.materials.as_mut() else { return false };
        self.assets.apply(&mut self.gpu, cb, captured, materials);
        true
    }

    /// Culls and orders the retained draws for `uniforms`' views and records the pass into
    /// `framebuffer`. `sky_layer`: something else shows behind the image (left transparent).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, cb: vk::CommandBuffer, target: &mut Target, framebuffer: vk::Framebuffer, frame: &SceneFrame, retained: &Retained, shaders: &CustomShaders, uniforms: &FrameUniforms, sky_layer: bool) -> Option<Drawn> {
        if frame.scene_depth && target.depth.is_none() {
            let depth = unsafe { DepthPass::new(&mut self.gpu, target.pass.size, target.pass.views, self.depth_format) };
            target.customs.bind_scene_depth(&self.gpu, depth.image.view);
            target.depth = Some(depth);
        }
        target.customs.set_scene_depth(frame.scene_depth);
        let materials = self.materials.as_mut()?;
        let shown = self.groups.prepare(&mut self.gpu, retained, &self.assets, materials, uniforms);
        let instances = self.instances.begin(&mut self.gpu, shown.translucent.len());
        let context = Context {
            gpu: &self.gpu,
            pass: &target.pass,
            framebuffer,
            pipelines: &mut target.pipelines,
            customs: &mut target.customs,
            depth: target.depth.as_mut().filter(|_| frame.scene_depth),
            shaders,
            materials,
            assets: &self.assets,
            ubo: &self.ubo,
            frame_set: self.frame_set,
            sky_layer,
            instances,
            retained,
            cache: &self.groups,
            shown,
        };
        Some(crate::draw::record(context, cb, frame, uniforms))
    }

    /// The frame's descriptor set (uniforms), for a target's own passes.
    pub fn frame_set(&self) -> vk::DescriptorSet {
        self.frame_set
    }

    /// After the frame's commands are submitted: frees what the GPU is done with, logs.
    pub fn end_frame(&mut self, started: std::time::Instant, settings: &NativeRenderSettings, device: &RenderDevice) {
        self.stats.end_frame(started, settings.log_cpu_time, &self.gpu, device, &mut self.cache);
        self.assets.end_frame(&mut self.gpu);
        if let Some(materials) = &mut self.materials {
            materials.end_frame(&self.gpu);
        }
        self.gpu.end_frame();
    }

    /// The 1x1 white texture shown in place of missing ones (uploaded with `cb`).
    fn white(&mut self, cb: vk::CommandBuffer) -> vk::ImageView {
        let data = ImageData { size: UVec2::ONE, layers: 1, cube: false, format: vk::Format::R8G8B8A8_UNORM, data: vec![255; 4] };
        let white = self.assets.upload_standalone(&mut self.gpu, cb, &data);
        let view = white.view;
        self.white = Some(white);
        view
    }
}
