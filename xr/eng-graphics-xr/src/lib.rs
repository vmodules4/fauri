//! Native Vulkan renderer for the XR shell.
//!
//! Bevy's renderer draws each eye with its own camera, in several render passes, into an
//! intermediate texture that is then copied to the OpenXR swapchain. On the Quest's tiled GPU
//! every pass boundary writes the (multisampled) tiles out to memory and reads them back, and
//! everything is drawn twice. This draws the same scene in one render pass per frame:
//!
//! * both eyes at once (multiview: one draw call per object, into the swapchain's two layers);
//! * MSAA colour and depth that live only in tile memory (lazily allocated, never stored),
//!   resolved straight into the swapchain image at the end of the pass;
//! * no intermediate texture, no copy.
//!
//! It uses the Vulkan device wgpu created (`as_hal`) and records into a wgpu command encoder, so
//! the app, its assets and OpenXR session stay Bevy's. What it draws: every entity with a
//! `Mesh3d` and a `StandardMaterial` (lit like Bevy's PBR with directional lights, ambient
//! light and emission), the camera's `Skybox`, and materials with their own shaders that are
//! registered with a WGSL port by the crate that owns them (`NativeMaterialApp::add_native_material`).

mod assets;
mod cache;
mod convert;
mod custom;
mod customs;
mod draw;
mod extract;
mod gpu;
mod material;
mod materials;
mod mips;
mod motion;
mod motion_pipeline;
mod pass;
mod pipelines;
mod renderer;
mod sky_cube;
mod shaders;
mod spirv;
mod stats;
mod uniforms;

use bevy::prelude::*;
use bevy::render::{ExtractSchedule, Render, RenderApp};
use bevy_mod_xr::camera::XrCamera;
use bevy_mod_xr::session::XrRenderSystems;

pub use custom::{CustomState, NativeMaterialApp, NativeMaterialDesc, std140};
pub use shaders::validate_custom_shader;
pub use material::{Blend, Cull};

use custom::CustomShaders;
pub use extract::{Passthrough, VertexLitMaterials};
use extract::{CapturedQueue, SceneFrame};

/// Draw the XR views with the native renderer instead of Bevy's.
pub struct NativeRenderPlugin {
    pub settings: NativeRenderSettings,
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct NativeRenderSettings {
    /// MSAA samples (1, 2 or 4); they never leave tile memory.
    pub samples: u32,
    /// Near clipping plane (metres).
    pub near: f32,
    /// Lighting math in half precision where the device supports it.
    pub half_precision: bool,
    /// Lighting simplifications, 0 (Bevy's model) to 3 (see `shaders/standard.wgsl`).
    pub lighting: u32,
    /// 16-bit depth instead of 32-bit float: at 4x MSAA the GPU's tiles hold a third more pixels
    /// (48 tiles a frame instead of 63). Precise to 0.1 mm at arm's length, 3 cm at 10 m.
    pub depth16: bool,
    /// The sky as a compositor layer of its own instead of pixels of this renderer's image.
    pub sky_layer: bool,
    /// Application SpaceWarp: draw motion vectors, so that the compositor extrapolates every
    /// other frame and the application renders at half the display rate.
    pub space_warp: bool,
    /// Debugging, bits: 1 - leave the background's motion vectors to the compositor, 2 - report an
    /// infinite far plane, 4 - motion vectors measured over the whole frame.
    pub motion_debug: u32,
    /// Debugging: a motion added to every motion vector (to see which way the compositor
    /// takes each axis).
    pub motion_test: Vec3,
    /// Log the renderer's CPU time per frame every 5 seconds.
    pub log_cpu_time: bool,
}

impl Default for NativeRenderSettings {
    fn default() -> Self {
        Self { samples: 4, near: 0.05, half_precision: true, lighting: 3, depth16: true, sky_layer: false, space_warp: false, motion_debug: 0, motion_test: Vec3::ZERO, log_cpu_time: false }
    }
}

impl Plugin for NativeRenderPlugin {
    fn build(&self, app: &mut App) {
        let queue = CapturedQueue::default();
        app.insert_resource(queue.clone()).init_resource::<VertexLitMaterials>().init_resource::<Passthrough>().add_systems(Last, (extract::capture_assets, bevy_cameras_off));
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            warn!("native XR renderer: no render app");
            return;
        };
        for set in IDLE_BEVY_SETS {
            render_app.configure_sets(Render, set.run_if(|| false));
        }
        if self.settings.space_warp {
            render_app.init_resource::<bevy_mod_openxr::space_warp::OxrSpaceWarpRequest>();
        }
        render_app
            .insert_resource(queue)
            .insert_resource(self.settings)
            .init_resource::<SceneFrame>()
            .init_resource::<CustomShaders>()
            .add_systems(ExtractSchedule, extract::extract_frame)
            .add_systems(
                Render,
                renderer::render_frame.after(XrRenderSystems::PreRender).before(XrRenderSystems::PostRender),
            );
    }
}

/// Bevy's renderer preparing a frame it never draws (its cameras are off, its assets are not in
/// the render world): ~1.5 ms of CPU a frame. The XR systems and this renderer are in their own
/// sets; `Render` (the empty graph) and `Cleanup` still run.
const IDLE_BEVY_SETS: [bevy::render::RenderSystems; 8] = {
    use bevy::render::RenderSystems as S;
    [S::PrepareAssets, S::PrepareMeshes, S::CreateViews, S::Specialize, S::PrepareViews, S::Queue, S::PhaseSort, S::Prepare]
};

/// Bevy's XR cameras stay (they carry the views' poses, projections and the sky), but must not
/// render: OpenXR's frame loop switches them on every frame, this switches them off again.
fn bevy_cameras_off(mut cameras: Query<&mut Camera, With<XrCamera>>) {
    for mut camera in &mut cameras {
        if camera.is_active {
            camera.is_active = false;
        }
    }
}
