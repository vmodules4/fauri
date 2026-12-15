//! The native renderer's XR target: the OpenXR views.
//!
//! The renderer itself is `fauri_graphics_native` (shared with flat screens). This adds what only
//! XR has: both eyes in one multiview pass straight into the OpenXR swapchain, the eyes' poses
//! and fields of view from OpenXR, fixed foveation (the swapchain's fragment density maps), the
//! sky as a compositor layer, passthrough, and Application SpaceWarp (a motion vector pass, so
//! the compositor extrapolates every other frame). Bevy's XR cameras stay (they carry the poses
//! and the sky) but do not render.

mod motion;
mod motion_pipeline;
mod renderer;
mod sky_cube;
mod views;

use bevy::prelude::*;
use bevy::render::{Extract, ExtractSchedule, Render};
use bevy_mod_xr::camera::XrCamera;
use bevy_mod_xr::session::XrRenderSystems;
use fauri_graphics_native::NativeView;

pub use fauri_graphics_native::NativeRenderSettings;

/// Draw the XR views with the native renderer instead of Bevy's.
pub struct NativeRenderPlugin {
    pub settings: NativeRenderSettings,
    pub xr: XrRenderSettings,
}

/// What only the XR target has.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct XrRenderSettings {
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
}

/// Main world: show the room around the player (the headset's cameras) instead of the sky.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub struct Passthrough(pub bool);

impl Plugin for NativeRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Passthrough>().add_systems(Last, (bevy_cameras_off, mark_views));
        let Some(render_app) = fauri_graphics_native::install(app, &self.settings) else {
            warn!("native XR renderer: no render app");
            return;
        };
        for set in IDLE_BEVY_SETS {
            render_app.configure_sets(Render, set.run_if(|| false));
        }
        if self.xr.space_warp {
            render_app.init_resource::<bevy_mod_openxr::space_warp::OxrSpaceWarpRequest>();
        }
        render_app
            .insert_resource(self.xr)
            .add_systems(ExtractSchedule, extract_passthrough)
            .add_systems(Render, renderer::render_frame.after(XrRenderSystems::PreRender).before(XrRenderSystems::PostRender));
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

/// The eyes' cameras are what the native renderer draws from (their sky).
fn mark_views(mut commands: Commands, cameras: Query<Entity, (With<XrCamera>, Without<NativeView>)>) {
    for camera in &cameras {
        commands.entity(camera).insert(NativeView);
    }
}

/// Passthrough: asked of the compositor; the renderer follows once it is shown.
fn extract_passthrough(passthrough: Extract<Option<Res<Passthrough>>>, room: Option<ResMut<bevy_mod_openxr::passthrough::OxrPassthroughLayer>>) {
    let wanted = passthrough.as_ref().is_some_and(|passthrough| passthrough.0);
    if let Some(mut room) = room.filter(|room| room.wanted != wanted) {
        room.wanted = wanted;
    }
}
