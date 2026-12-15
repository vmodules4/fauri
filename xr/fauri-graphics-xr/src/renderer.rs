//! The render-world side: one XR frame, both eyes into the acquired OpenXR swapchain image,
//! recorded into a wgpu command encoder (so wgpu submits it, in order with everything else, on
//! its own queue); then, with SpaceWarp, the motion vectors.

use ash::vk;
use ash::vk::Handle as _;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy_mod_openxr::foveation::OxrFoveationImages;
use bevy_mod_openxr::passthrough::OxrPassthroughLayer;
use bevy_mod_openxr::render::OxrSwapchainIndex;
use bevy_mod_openxr::resources::{OxrCurrentSessionConfig, OxrSwapchainImages, OxrViews};
use bevy_mod_openxr::sky_layer::OxrSkyCube;
use bevy_mod_openxr::space_warp::OxrSpaceWarp;
use bevy_mod_xr::session::XrRootTransform;
use fauri_graphics_native::extract::SceneFrame;
use fauri_graphics_native::pass::{DensityMaps, Pass};
use fauri_graphics_native::renderer::{Renderer, Target};
use fauri_graphics_native::retained::Retained;
use fauri_graphics_native::uniforms::FrameUniforms;
use fauri_graphics_native::{CustomShaders, NativeRenderSettings};

use crate::XrRenderSettings;
use crate::motion::MotionPass;
use crate::views::eyes;

type Vulkan = wgpu::hal::api::Vulkan;

/// What is built for one swapchain (one session).
struct Swapchain {
    target: Target,
    images: Vec<vk::Image>,
}

pub(crate) struct XrRenderer {
    core: Renderer,
    swapchain: Option<Swapchain>,
    motion: Option<MotionPass>,
}

impl XrRenderer {
    fn new(device: &RenderDevice, settings: &NativeRenderSettings) -> Self {
        // The Quest computes in f16 though wgpu does not report `SHADER_F16` (no 16-bit uniform
        // buffers); the OpenXR backend enables just `shaderFloat16`.
        let f16 = bevy_mod_openxr::graphics::vulkan::SHADER_FLOAT16.load(std::sync::atomic::Ordering::Relaxed);
        Self { core: Renderer::new(device, settings, f16), swapchain: None, motion: None }
    }

    /// (Re)builds the pass when the session's swapchain changes.
    fn swapchain(&mut self, images: &[vk::Image], density: Option<&OxrFoveationImages>, config: &OxrCurrentSessionConfig, samples: u32) {
        let density_images: Vec<vk::Image> = density.iter().flat_map(|d| d.images.iter().map(|&raw| vk::Image::from_raw(raw))).collect();
        let density = density.filter(|_| density_images.len() == images.len()).map(|d| DensityMaps { images: &density_images, size: d.size });
        if self.swapchain.as_ref().is_some_and(|s| s.images == images && s.target.pass.foveated() == density.is_some()) {
            return;
        }
        if let Some(old) = self.swapchain.take() {
            self.core.drop_target(old.target);
        }
        let format = match config.format {
            wgpu::TextureFormat::Rgba8UnormSrgb => vk::Format::R8G8B8A8_SRGB,
            wgpu::TextureFormat::Bgra8UnormSrgb => vk::Format::B8G8R8A8_SRGB,
            other => panic!("swapchain format {other:?}"),
        };
        let samples = vk::SampleCountFlags::from_raw(samples.max(1));
        let started = std::time::Instant::now();
        let foveated = density.as_ref().map(|d| format!(", fixed foveation (density map {}x{})", d.size.x, d.size.y));
        let pass = unsafe { Pass::new(&mut self.core.gpu, images, density, format, config.resolution, samples, self.core.depth_format, 2) };
        let target = self.core.target(pass, samples);
        info!(
            "native XR renderer: {}x{} per eye, {}x MSAA in tile memory, multiview, {} lighting{}; set up in {:.1} ms",
            config.resolution.x,
            config.resolution.y,
            samples.as_raw(),
            if self.core.f16 { "f16" } else { "f32" },
            foveated.unwrap_or_default(),
            started.elapsed().as_secs_f64() * 1000.0
        );
        self.swapchain = Some(Swapchain { target, images: images.to_vec() });
    }
}

/// What the OpenXR session has for this frame (each missing until the session is up).
#[derive(SystemParam)]
pub(crate) struct Session<'w> {
    swapchain: Option<Res<'w, OxrSwapchainImages>>,
    density: Option<Res<'w, OxrFoveationImages>>,
    acquired: Option<Res<'w, OxrSwapchainIndex>>,
    config: Option<Res<'w, OxrCurrentSessionConfig>>,
    views: Option<Res<'w, OxrViews>>,
    root: Option<Res<'w, XrRootTransform>>,
    warp: Option<ResMut<'w, OxrSpaceWarp>>,
    sky_cube: Option<ResMut<'w, OxrSkyCube>>,
    room: Option<Res<'w, OxrPassthroughLayer>>,
}

/// Render world, between OpenXR's "wait image" and "release image".
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_frame(
    mut renderer: Local<Option<XrRenderer>>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    (settings, xr): (Res<NativeRenderSettings>, Res<XrRenderSettings>),
    shaders: Res<CustomShaders>,
    mut frame: ResMut<SceneFrame>,
    retained: Res<Retained>,
    session: Session,
) {
    let started = std::time::Instant::now();
    let Session { swapchain, density, acquired, config, views, root, mut warp, mut sky_cube, room } = session;
    let renderer = renderer.get_or_insert_with(|| XrRenderer::new(&device, &settings));
    let images: Vec<vk::Image> = swapchain
        .iter()
        .flat_map(|images| images.0.iter())
        .filter_map(|texture| unsafe { texture.as_hal::<Vulkan>().map(|hal| hal.raw_handle()) })
        .collect();
    if let Some(config) = &config
        && !images.is_empty()
    {
        renderer.swapchain(&images, density.as_deref(), config, settings.samples);
    }
    // Until the pass exists (no swapchain yet) the captured assets wait in the frame: the app's
    // models load before the OpenXR session is up.
    if renderer.swapchain.is_none() {
        return;
    }
    let index = acquired.and_then(|a| a.0).filter(|&i| (i as usize) < images.len());
    let eyes = views.as_deref().and_then(|views| eyes(views, root.as_deref()));
    // SpaceWarp: the motion vector images of this frame, if OpenXR acquired them.
    let motion_index = warp.as_ref().and_then(|warp| warp.acquired).filter(|_| index.is_some() && eyes.is_some());
    if let (Some(warp), Some(swapchain), Some(_)) = (&warp, &renderer.swapchain, motion_index) {
        MotionPass::ensure(&mut renderer.motion, &renderer.core.gpu, warp, swapchain.target.pipelines.frame_layout, renderer.core.cache.raw);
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
            let XrRenderer { core, swapchain, motion } = &mut *renderer;
            let Some(swapchain) = swapchain.as_mut() else { return };
            if !core.upload(cb, &swapchain.target, captured) {
                return;
            }
            let cube = sky_cube.as_deref_mut().filter(|_| xr.sky_layer);
            let sky_layer = cube.is_some_and(|cube| crate::sky_cube::update(cube, &core.gpu, &core.assets, cb, frame.sky, Quat::from_mat4(&root)));
            let (Some(index), Some(eyes)) = (index, &eyes) else { return };
            let (prev, step) = motion.as_mut().map_or((None, 1.0), |motion| motion.configure(xr.motion_debug));
            let mut uniforms = FrameUniforms::new(eyes, settings.near, &frame, swapchain.target.pass.size, prev, step);
            uniforms.motion_test = xr.motion_test.extend(uniforms.motion_test[3]).to_array();
            let framebuffer = swapchain.target.pass.framebuffer(index);
            // Passthrough: the room is behind the image, as the sky layer would be.
            let behind = sky_layer || room.as_ref().is_some_and(|room| room.active);
            let Some(drawn) = core.draw(cb, &mut swapchain.target, framebuffer, &frame, &retained, &shaders, &uniforms, behind) else { return };
            // SpaceWarp: the same surfaces again, small, as motion vectors and depth; then the sky.
            if let (Some(motion), Some(motion_index), Some(materials)) = (motion.as_mut(), motion_index, core.materials.as_ref()) {
                let device = &core.gpu.device;
                motion.begin(&core.gpu, cb, motion_index, core.frame_set());
                for (entity, model, mesh) in drawn.surfaces(&retained, &core.groups, materials) {
                    motion.draw(device, cb, entity, model, mesh);
                }
                if xr.motion_debug & 1 == 0 {
                    motion.sky(device, cb);
                }
                warp_frame = Some(motion.end(device, cb, [eyes[0].world_from_view, eyes[1].world_from_view], root, settings.near));
            }
        });
    }
    queue.submit([transition.finish(), encoder.finish()]);
    if let Some(warp) = &mut warp {
        warp.frame = warp_frame;
    }
    renderer.core.end_frame(started, &settings, &device);
}
