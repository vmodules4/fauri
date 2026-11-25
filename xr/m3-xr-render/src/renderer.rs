//! The render-world side: one frame of the native renderer, recorded into a wgpu command
//! encoder (so wgpu submits it, in order with everything else, on its own queue).

use ash::vk;
use ash::vk::Handle as _;
use bevy::prelude::*;
use bevy_mod_openxr::foveation::OxrFoveationImages;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy_mod_openxr::render::OxrSwapchainIndex;
use bevy_mod_openxr::resources::{OxrCurrentSessionConfig, OxrSwapchainImages, OxrViews};
use bevy_mod_openxr::sky_layer::OxrSkyCube;
use bevy_mod_openxr::space_warp::OxrSpaceWarp;
use bevy_mod_xr::session::XrRootTransform;
use gpu_allocator::MemoryLocation;

use crate::NativeRenderSettings;
use crate::assets::GpuAssets;
use crate::cache::PipelineCache;
use crate::stats::Stats;
use crate::convert::ImageData;
use crate::custom::CustomShaders;
use crate::customs::Customs;
use crate::draw::Context;
use crate::extract::SceneFrame;
use crate::gpu::{Buffer, Gpu, GpuImage, frame_set};
use crate::motion::MotionPass;
use crate::materials::Materials;
use crate::pass::{DensityMaps, Pass};
use crate::pipelines::Pipelines;
use crate::uniforms::{FrameUniforms, eyes};

type Vulkan = wgpu::hal::api::Vulkan;

/// What is built for one swapchain (one session).
struct Target {
    pass: Pass,
    pipelines: Pipelines,
    customs: Customs,
    images: Vec<vk::Image>,
}

pub struct Renderer {
    gpu: Gpu,
    assets: GpuAssets,
    materials: Option<Materials>,
    white: Option<GpuImage>,
    ubo: Buffer,
    frame_set: vk::DescriptorSet,
    target: Option<Target>,
    /// The device has `SHADER_F16`: the lighting math runs in half precision.
    f16: bool,
    lighting: u32,
    depth_format: vk::Format,
    motion: Option<MotionPass>,
    cache: PipelineCache,
    stats: Stats,
}

impl Renderer {
    fn new(device: &RenderDevice, settings: &NativeRenderSettings) -> Self {
        let mut gpu = unsafe { Gpu::new(device) };
        let usage = vk::BufferUsageFlags::UNIFORM_BUFFER | vk::BufferUsageFlags::TRANSFER_DST;
        let ubo = gpu.buffer(size_of::<FrameUniforms>() as u64, usage, MemoryLocation::GpuOnly, "frame");
        // wgpu's `SHADER_F16`, or just f16 arithmetic (the Quest: no 16-bit uniform buffers).
        let f16 = settings.half_precision
            && (device.features().contains(wgpu::Features::SHADER_F16) || bevy_mod_openxr::graphics::vulkan::SHADER_FLOAT16.load(std::sync::atomic::Ordering::Relaxed));
        let cache = PipelineCache::new(&gpu.device);
        Self { gpu, assets: GpuAssets::default(), materials: None, white: None, ubo, frame_set: vk::DescriptorSet::null(), target: None, f16, lighting: settings.lighting, motion: None, depth_format: if settings.depth16 { vk::Format::D16_UNORM } else { vk::Format::D32_SFLOAT }, cache, stats: Stats::default() }
    }

    /// (Re)builds the pass when the session's swapchain changes.
    fn target(&mut self, images: &[vk::Image], density: Option<&OxrFoveationImages>, config: &OxrCurrentSessionConfig, samples: u32) {
        let density_images: Vec<vk::Image> = density.iter().flat_map(|d| d.images.iter().map(|&raw| vk::Image::from_raw(raw))).collect();
        let density = density.filter(|_| density_images.len() == images.len()).map(|d| DensityMaps { images: &density_images, size: d.size });
        if self.target.as_ref().is_some_and(|target| target.images == images && target.pass.foveated() == density.is_some()) {
            return;
        }
        if let Some(target) = self.target.take() {
            target.pass.destroy(&mut self.gpu);
        }
        let format = match config.format {
            wgpu::TextureFormat::Rgba8UnormSrgb => vk::Format::R8G8B8A8_SRGB,
            wgpu::TextureFormat::Bgra8UnormSrgb => vk::Format::B8G8R8A8_SRGB,
            other => panic!("swapchain format {other:?}"),
        };
        let samples = vk::SampleCountFlags::from_raw(samples.max(1));
        let started = std::time::Instant::now();
        let foveated = density.as_ref().map(|d| format!(", fixed foveation (density map {}x{})", d.size.x, d.size.y));
        let pass = unsafe { Pass::new(&mut self.gpu, images, density, format, config.resolution, samples, self.depth_format) };
        let pipelines = unsafe { Pipelines::new(&self.gpu.device, pass.render_pass, samples, self.f16, self.lighting, self.cache.raw) };
        if self.frame_set == vk::DescriptorSet::null() {
            self.frame_set = frame_set(&self.gpu, pipelines.frame_layout, self.ubo.raw);
        }
        let customs = Customs::new(&mut self.gpu, pipelines.frame_layout, pipelines.material_layout);
        info!(
            "native XR renderer: {}x{} per eye, {}x MSAA in tile memory, multiview, {} lighting{}; set up in {:.1} ms",
            config.resolution.x,
            config.resolution.y,
            samples.as_raw(),
            if self.f16 { "f16" } else { "f32" },
            foveated.unwrap_or_default(),
            started.elapsed().as_secs_f64() * 1000.0
        );
        self.target = Some(Target { pass, pipelines, customs, images: images.to_vec() });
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

/// Render world, between OpenXR's "wait image" and "release image".
#[allow(clippy::too_many_arguments)]
pub fn render_frame(
    mut renderer: Local<Option<Renderer>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    settings: Res<NativeRenderSettings>,
    shaders: Res<CustomShaders>,
    mut frame: ResMut<SceneFrame>,
    swapchain: Option<Res<OxrSwapchainImages>>,
    density: Option<Res<OxrFoveationImages>>,
    acquired: Option<Res<OxrSwapchainIndex>>,
    config: Option<Res<OxrCurrentSessionConfig>>,
    views: Option<Res<OxrViews>>,
    root: Option<Res<XrRootTransform>>,
    mut warp: Option<ResMut<OxrSpaceWarp>>,
    mut sky_cube: Option<ResMut<OxrSkyCube>>,
    room: Option<Res<bevy_mod_openxr::passthrough::OxrPassthroughLayer>>,
) {
    let started = std::time::Instant::now();
    let renderer = renderer.get_or_insert_with(|| Renderer::new(&device, &settings));
    let images: Vec<vk::Image> = swapchain
        .iter()
        .flat_map(|images| images.0.iter())
        .filter_map(|texture| unsafe { texture.as_hal::<Vulkan>().map(|hal| hal.raw_handle()) })
        .collect();
    if let Some(config) = &config
        && !images.is_empty()
    {
        renderer.target(&images, density.as_deref(), config, settings.samples);
    }
    // Until the pass exists (no swapchain yet) the captured assets wait in the frame: the game's
    // models load before the OpenXR session is up.
    if renderer.target.is_none() {
        return;
    }
    let index = acquired.and_then(|a| a.0).filter(|&i| (i as usize) < images.len());
    let eyes = views.as_deref().and_then(|views| eyes(views, root.as_deref()));
    // SpaceWarp: the motion vector images of this frame, if OpenXR acquired them.
    let motion_index = warp.as_ref().and_then(|warp| warp.acquired).filter(|_| index.is_some() && eyes.is_some());
    if let (Some(warp), Some(target), Some(_)) = (&warp, &renderer.target, motion_index) {
        MotionPass::ensure(&mut renderer.motion, &renderer.gpu, warp, target.pipelines.frame_layout, renderer.cache.raw);
    }
    let root = root.as_deref().map_or(Mat4::IDENTITY, |root| root.0.to_matrix());
    let mut warp_frame = None;

    // wgpu tracks the swapchain image: it is a colour target from here on (and stays so). An
    // encoder is either wgpu's or raw, so the transition goes in one submitted just before.
    let mut transition = device.wgpu_device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("native xr target") });
    if let (Some(index), Some(swapchain)) = (index, &swapchain) {
        let texture = wgpu::TextureTransition { texture: &swapchain.0[index as usize], selector: None, state: wgpu::TextureUses::COLOR_TARGET };
        transition.transition_resources(std::iter::empty(), std::iter::once(texture));
    }
    let mut encoder = device.wgpu_device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("native xr") });
    let captured = std::mem::take(&mut frame.captured);
    unsafe {
        encoder.as_hal_mut::<Vulkan, _, _>(|hal| {
            let Some(hal) = hal else { return };
            let cb = hal.raw_handle();
            let renderer = &mut *renderer;
            if renderer.materials.is_none()
                && let Some(layout) = renderer.target.as_ref().map(|target| target.pipelines.material_layout)
            {
                let white = renderer.white(cb);
                renderer.materials = Some(Materials::new(&renderer.gpu, layout, white));
            }
            let Some(materials) = renderer.materials.as_mut() else { return };
            renderer.assets.apply(&mut renderer.gpu, cb, captured, materials);
            let cube = sky_cube.as_deref_mut().filter(|_| settings.sky_layer);
            let sky_layer = cube.is_some_and(|cube| crate::sky_cube::update(cube, &renderer.gpu, &renderer.assets, cb, frame.sky, Quat::from_mat4(&root)));
            let (Some(index), Some(eyes), Some(target)) = (index, &eyes, renderer.target.as_mut()) else { return };
            let (prev, step) = renderer.motion.as_mut().map_or((None, 1.0), |motion| motion.configure(settings.motion_debug));
            let mut uniforms = FrameUniforms::new(eyes, settings.near, &frame, target.pass.size, prev, step);
            uniforms.motion_test = settings.motion_test.extend(uniforms.motion_test[3]).to_array();
            let context = Context {
                gpu: &renderer.gpu,
                pass: &target.pass,
                framebuffer: target.pass.framebuffer(index),
                pipelines: &mut target.pipelines,
                customs: &mut target.customs,
                shaders: &shaders,
                materials,
                assets: &renderer.assets,
                ubo: &renderer.ubo,
                frame_set: renderer.frame_set,
                motion: renderer.motion.as_mut().zip(motion_index),
                root,
                // Passthrough: the room is behind the image, as the sky layer would be.
                sky_layer: sky_layer || room.as_ref().is_some_and(|room| room.active),
                views: [eyes[0].world_from_view, eyes[1].world_from_view],
                motion_sky: settings.motion_debug & 1 == 0,
                near: settings.near,
            };
            warp_frame = crate::draw::record(context, cb, &frame, &uniforms);
        });
    }
    queue.submit([transition.finish(), encoder.finish()]);
    if let Some(warp) = &mut warp {
        warp.frame = warp_frame;
    }
    let renderer = &mut *renderer;
    renderer.stats.end_frame(started, settings.log_cpu_time, &renderer.gpu, &device, &mut renderer.cache);
    renderer.assets.end_frame(&mut renderer.gpu);
    if let Some(materials) = &mut renderer.materials {
        materials.end_frame(&renderer.gpu);
    }
    renderer.gpu.end_frame();
}
