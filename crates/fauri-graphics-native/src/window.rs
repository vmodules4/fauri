//! The flat-screen target: a desktop or phone window. One view, MSAA colour and depth in one
//! render pass, resolved straight into the window's image.
//!
//! Bevy still owns the window: a camera of its own (that sees nothing) has it acquire the image
//! every frame; this draws into it after Bevy's commands are submitted, and presents it. Which
//! platforms use it, and the device features it needs, are the shell's business (Vulkan only).

use std::collections::VecDeque;

use ash::vk;
use bevy::prelude::*;
use bevy::render::renderer::{RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue};
use bevy::render::view::ExtractedWindows;
use bevy::render::{ExtractSchedule, Render, RenderSystems};

use crate::NativeRenderSettings;
use crate::custom::CustomShaders;
use crate::extract::SceneFrame;
use crate::pass::Pass;
use crate::renderer::{Renderer, Target};
use crate::retained::Retained;
use crate::uniforms::{Eye, FrameUniforms, Fov};

type Vulkan = wgpu::hal::api::Vulkan;

/// Frames a window framebuffer is kept after its frame (then the GPU is surely done with it).
const KEEP_FRAMES: usize = 4;

/// Draws the primary window with the native renderer, from the camera marked
/// [`crate::NativeView`]. Needs a Vulkan device with `wgpu::Features::MULTIVIEW`.
pub struct NativeWindowPlugin {
    pub settings: NativeRenderSettings,
}

/// Bevy's renderer preparing meshes and materials for a camera that sees nothing: off. Its views
/// stay, so that its camera still has the window image acquired.
const IDLE_BEVY_SETS: [RenderSystems; 6] = {
    use RenderSystems as S;
    [S::PrepareAssets, S::PrepareMeshes, S::Specialize, S::Queue, S::PhaseSort, S::Prepare]
};

impl Plugin for NativeWindowPlugin {
    fn build(&self, app: &mut App) {
        // Bevy's views see nothing here, so which entity each of them sees (`ViewVisibility`,
        // frustum culling) is not worked out.
        {
            use bevy::camera::visibility::VisibilitySystems as V;
            app.configure_sets(PostUpdate, (V::CheckVisibility.run_if(|| false), V::MarkNewlyHiddenEntitiesInvisible.run_if(|| false)));
        }
        let Some(render_app) = crate::install(app, &self.settings) else { return };
        for set in IDLE_BEVY_SETS {
            render_app.configure_sets(Render, set.run_if(|| false));
        }
        // Nor does Bevy need the meshes' and materials' per-frame data.
        render_app
            .configure_sets(ExtractSchedule, bevy::pbr::MeshExtractionSystems.run_if(|| false))
            .configure_sets(ExtractSchedule, bevy::pbr::MaterialExtractionSystems.run_if(|| false))
            .add_systems(RenderGraph, render_window.in_set(RenderGraphSystems::Finish));
    }
}

struct WindowTarget {
    target: Target,
    format: vk::Format,
    framebuffers: VecDeque<vk::Framebuffer>,
}

#[derive(Default)]
struct State {
    renderer: Option<Renderer>,
    window: Option<WindowTarget>,
}

fn vk_format(format: wgpu::TextureFormat) -> vk::Format {
    match format {
        wgpu::TextureFormat::Rgba8UnormSrgb => vk::Format::R8G8B8A8_SRGB,
        wgpu::TextureFormat::Bgra8UnormSrgb => vk::Format::B8G8R8A8_SRGB,
        wgpu::TextureFormat::Rgba8Unorm => vk::Format::R8G8B8A8_UNORM,
        wgpu::TextureFormat::Bgra8Unorm => vk::Format::B8G8R8A8_UNORM,
        other => panic!("window format {other:?}"),
    }
}

impl State {
    /// (Re)builds the pass when the window's size or format changes.
    fn ensure(&mut self, format: vk::Format, size: UVec2, samples: u32) {
        let renderer = self.renderer.as_mut().expect("renderer");
        if self.window.as_ref().is_some_and(|w| w.format == format && w.target.pass.size == size) {
            return;
        }
        if let Some(old) = self.window.take() {
            unsafe { renderer.gpu.device.device_wait_idle().ok() };
            for framebuffer in old.framebuffers {
                unsafe { renderer.gpu.device.destroy_framebuffer(framebuffer, None) };
            }
            renderer.drop_target(old.target);
        }
        let samples = vk::SampleCountFlags::from_raw(samples.max(1));
        let pass = unsafe { Pass::new(&mut renderer.gpu, &[], None, format, size, samples, renderer.depth_format, 1) };
        let target = renderer.target(pass, samples);
        info!(
            "native renderer: window {}x{}, {}x MSAA, {} lighting (level {})",
            size.x,
            size.y,
            samples.as_raw(),
            if renderer.f16 { "f16" } else { "f32" },
            renderer.lighting
        );
        self.window = Some(WindowTarget { target, format, framebuffers: VecDeque::new() });
    }
}

/// Render world, after Bevy's commands of the frame are submitted; presents the window.
#[allow(clippy::too_many_arguments)]
fn render_window(
    mut state: Local<State>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    settings: Res<NativeRenderSettings>,
    shaders: Res<CustomShaders>,
    mut windows: ResMut<ExtractedWindows>,
    mut frame: ResMut<SceneFrame>,
    retained: Res<Retained>,
) {
    let started = std::time::Instant::now();
    let Some(primary) = windows.primary else { return };
    let Some(window) = windows.get(&primary) else { return };
    let (Some(view), Some(format)) = (&window.swap_chain_texture_view, window.swap_chain_texture_view_format) else { return };
    if window.swap_chain_texture.is_none() {
        return;
    }
    let Some(raw_view) = (unsafe { view.as_hal::<Vulkan>().map(|hal| hal.raw_handle()) }) else { return };
    let size = UVec2::new(window.physical_width, window.physical_height);
    if state.renderer.is_none() {
        state.renderer = Some(Renderer::new(&device, &settings, false));
    }
    state.ensure(vk_format(format), size, settings.samples);
    let State { renderer: Some(renderer), window: Some(window) } = &mut *state else { return };
    let framebuffer = unsafe { window.target.pass.window_framebuffer(&renderer.gpu, raw_view) };
    window.framebuffers.push_back(framebuffer);
    while window.framebuffers.len() > KEEP_FRAMES {
        let old = window.framebuffers.pop_front().expect("framebuffer");
        unsafe { renderer.gpu.device.destroy_framebuffer(old, None) };
    }

    let (world_from_view, fov, near) = frame.camera.unwrap_or((Mat4::IDENTITY, std::f32::consts::FRAC_PI_4, settings.near));
    let eye = Eye { world_from_view, fov: Fov::symmetric(fov, size.x as f32 / size.y as f32) };
    let uniforms = FrameUniforms::new(&[eye, eye], near, &frame, size, None, 1.0);
    let mut encoder = device.wgpu_device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("native window") });
    let captured = std::mem::take(&mut frame.captured);
    unsafe {
        encoder.as_hal_mut::<Vulkan, _, _>(|hal| {
            let Some(hal) = hal else { return };
            let cb = hal.raw_handle();
            if renderer.upload(cb, &window.target, captured) {
                renderer.draw(cb, &mut window.target, framebuffer, &frame, &retained, &shaders, &uniforms, false);
            }
        });
    }
    queue.submit([encoder.finish()]);
    // Bevy presents a window only after one of its own passes wrote to it; this one drew it.
    if let Some(window) = windows.get_mut(&primary) {
        window.present();
    }
    renderer.end_frame(started, &settings, &device);
}
