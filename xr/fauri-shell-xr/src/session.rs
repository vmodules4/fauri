//! The OpenXR session: extensions, Bevy's plugins with the XR ones, the reference space and the
//! eye-level tracking origin, the render resolution.

use bevy::{asset::AssetPlugin, prelude::*, render::pipelined_rendering::PipelinedRenderingPlugin};
use bevy_mod_openxr::{
    add_xr_plugins, exts::OxrExtensions, init::OxrInitPlugin, reference_space::OxrReferenceSpacePlugin,
    resources::OxrSessionConfig, types::AppInfo,
};

use crate::Flags;

/// Tracking origin, as "Eye Level" vs "Floor Level" in Unity's Meta XR rig. A headset is
/// anchored to the player's head: wherever and however tall they are - standing, sitting,
/// lying on a sofa - the scene is in front of their eyes, and the system recentre gesture
/// puts it back there. Room-scale PC VR keeps the floor-level stage.
const REFERENCE_SPACE: openxr::ReferenceSpaceType = if cfg!(target_os = "android") {
    openxr::ReferenceSpaceType::LOCAL
} else {
    openxr::ReferenceSpaceType::STAGE
};

/// The extensions asked for (each is dropped by bevy_mod_openxr if the runtime lacks it).
fn extensions(flags: &Flags) -> OxrExtensions {
    let mut exts = OxrExtensions::default();
    exts.enable_hand_tracking();
    // Hand poses while holding the controllers.
    exts.raw_mut().ext_hand_tracking_data_source = true;
    // Meta's hand aim state: the system menu gesture of a tracked hand (`fauri-input-xr-meta`).
    exts.raw_mut().fb_hand_tracking_aim = true;
    // Fixed foveated rendering (used by the native renderer).
    exts.raw_mut().fb_foveation = true;
    exts.raw_mut().fb_foveation_configuration = true;
    exts.raw_mut().fb_foveation_vulkan = true;
    exts.raw_mut().fb_swapchain_update_state = true;
    // The room instead of the sky (nothing runs until it is switched on).
    // `noroom`: without it, and without the application's switch.
    exts.raw_mut().fb_passthrough = !flags.has("noroom");
    // Only when asked for: with the extension on, the runtime sets its side up at once.
    // Application SpaceWarp (`asw`).
    exts.raw_mut().fb_space_warp = flags.has("asw");
    // The sky as a compositor layer (`skylayer`).
    exts.raw_mut().khr_composition_layer_cube = flags.has("skylayer");
    exts.raw_mut().khr_composition_layer_color_scale_bias = flags.has("skylayer");
    exts
}

/// Bevy's default plugins inside an OpenXR session.
pub(crate) fn add_plugins(app: &mut App, flags: &Flags, app_name: &'static str, asset_dir: String) {
    // `devassets`: a pushed folder before the application's assets, watched.
    let dev_assets = crate::dev_assets::folder(flags);
    if let Some(dir) = dev_assets.clone() {
        crate::dev_assets::register(app, dir, asset_dir.clone());
    }
    app.add_plugins(
        add_xr_plugins(
            DefaultPlugins
                .set(AssetPlugin { file_path: asset_dir, watch_for_changes_override: dev_assets.map(|_| true), ..default() })
                .build()
                // Lower input latency: poses are sampled right before rendering.
                .disable::<PipelinedRenderingPlugin>(),
        )
        .set(OxrInitPlugin {
            app_info: AppInfo { name: app_name.into(), ..default() },
            exts: extensions(flags),
            ..default()
        })
        .set(OxrReferenceSpacePlugin { default_primary_ref_space: REFERENCE_SPACE }),
    );
}

/// `res=<scale>`: render at that fraction of the recommended per-eye resolution.
pub(crate) fn resolution(flags: &Flags, recommended: UVec2, session: &mut OxrSessionConfig) {
    if let Some(scale) = flags.value::<f32>("res") {
        let size = (recommended.as_vec2() * scale).round().as_uvec2();
        info!("render resolution {size} per eye");
        session.resolutions = Some(vec![size]);
    }
}

/// Eye level: the world keeps its floor-based layout; the rig is lifted so that the tracking
/// origin (the head at start / recentre) lands at `eyes`, scaled by the app's `ViewerScale`.
pub(crate) fn place_tracking_root(app: &mut App, eyes: Vec3) {
    if REFERENCE_SPACE == openxr::ReferenceSpaceType::LOCAL {
        app.add_systems(Startup, move |scale: Res<fauri_input_core::ViewerScale>, mut root: Query<&mut Transform, With<bevy_mod_xr::session::XrTrackingRoot>>| {
            for mut root in &mut root {
                root.translation = eyes;
                root.scale = Vec3::splat(scale.0);
            }
        });
    }
}
