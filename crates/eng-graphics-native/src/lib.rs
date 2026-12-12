//! Native Vulkan renderer, shared by every platform.
//!
//! Bevy's renderer draws in several render passes, through intermediate textures, and redoes
//! its per-object work every frame. On a tiled GPU (phones, the Quest) every pass boundary writes
//! the (multisampled) tiles out to memory and reads them back. This draws the same scene in one
//! render pass per frame:
//!
//! * MSAA colour and depth that live only in tile memory (lazily allocated, never stored),
//!   resolved straight into the target image, no intermediate texture, no copy;
//! * the scene's `StandardMaterial` draws kept between frames ([`retained`]): only what changed
//!   in the app's world is copied, each material and mesh is one instanced draw, culled to the
//!   view and ordered front to back, rebuilt only when it or the camera changed;
//! * multiview, so XR draws both eyes at once.
//!
//! It uses the Vulkan device wgpu created (`as_hal`) and records into a wgpu command encoder, so
//! the app, its assets and its windows stay Bevy's. What it draws: every entity with a `Mesh3d`
//! and a `StandardMaterial` (lit like Bevy's PBR with directional and point lights, ambient light
//! and emission; skinned meshes too, [`skinned`]), the camera's `Skybox` and clear colour, and
//! materials with their own shaders that their crate registers with a WGSL port
//! ([`NativeMaterialApp::add_native_material`]).
//!
//! The targets: [`NativeWindowPlugin`] draws a window (desktop, phones; the shell decides when,
//! see `eng-shell-desktop`); `eng-graphics-xr` draws the OpenXR views. The modules are public for
//! such targets; an application only needs the plugins, settings and material registration.

pub mod assets;
pub mod batch;
pub mod cache;
pub mod convert;
pub mod cull;
pub mod depth_pass;
mod custom;
pub mod customs;
pub mod draw;
pub mod extract;
pub mod gpu;
pub mod lights;
pub mod material;
mod material_shader;
pub mod materials;
mod mips;
pub mod pass;
pub mod pipelines;
pub mod renderer;
pub mod retained;
pub mod shaders;
mod shader_sync;
pub mod skinned;
pub mod spirv;
pub mod stats;
pub mod uniforms;
mod window;

use std::path::PathBuf;

use bevy::prelude::*;
use bevy::render::{ExtractSchedule, RenderApp};

pub use custom::{CustomShader, CustomShaders, CustomState, NO_TEXTURES, NativeMaterialApp, NativeMaterialDesc, NativeShader, TEXTURE_SLOTS, Textures, std140};
pub use extract::{NativeView, VertexLitMaterials};
pub use material::{Blend, Cull};
pub use material_shader::{MATERIAL_BIND_GROUP, compose_material_shader, validate_material_shader};
pub use shaders::validate_custom_shader;
pub use window::NativeWindowPlugin;

#[derive(Resource, Clone, Debug)]
pub struct NativeRenderSettings {
    /// MSAA samples (1, 2 or 4); they never leave tile memory.
    pub samples: u32,
    /// Near clipping plane (metres) of the XR views; a window takes its camera's.
    pub near: f32,
    /// Lighting math in half precision where the device supports it.
    pub half_precision: bool,
    /// Lighting simplifications, 0 (Bevy's model) to 3 (see `shaders/standard.wgsl`).
    pub lighting: u32,
    /// 16-bit depth instead of 32-bit float: at 4x MSAA the GPU's tiles hold a third more pixels
    /// (48 tiles a frame instead of 63 on the Quest). Precise to 0.1 mm at arm's length, 3 cm at
    /// 10 m.
    pub depth16: bool,
    /// Log the renderer's CPU time per frame every 5 seconds.
    pub log_cpu_time: bool,
    /// Where compiled pipelines are kept between runs (the platform's choice; `None`: not kept).
    pub pipeline_cache: Option<PathBuf>,
}

impl Default for NativeRenderSettings {
    fn default() -> Self {
        Self { samples: 4, near: 0.05, half_precision: true, lighting: 3, depth16: true, log_cpu_time: false, pipeline_cache: None }
    }
}

/// What every target sets up: asset capture, the retained draws and the frame's data in the
/// render world, the settings, and the custom materials registered so far. Returns the render
/// app for the target's own systems (`None` without one).
pub fn install<'a>(app: &'a mut App, settings: &NativeRenderSettings) -> Option<&'a mut SubApp> {
    let queue = extract::CapturedQueue::default();
    app.insert_resource(queue.clone()).init_resource::<VertexLitMaterials>().add_systems(Last, extract::capture_assets);
    {
        let render_app = app.get_sub_app_mut(RenderApp)?;
        render_app
            .insert_resource(queue)
            .insert_resource(settings.clone())
            .init_resource::<extract::SceneFrame>()
            .init_resource::<retained::Retained>()
            .init_resource::<CustomShaders>()
            .add_systems(ExtractSchedule, (extract::extract_frame, retained::extract_retained, skinned::extract_skinned.after(extract::extract_frame), shader_sync::sync));
    }
    custom::activate(app);
    app.get_sub_app_mut(RenderApp)
}
