//! The native renderer's settings from the debug flags.
//!
//! The views are drawn by the native Vulkan renderer (one multiview pass, MSAA in tile memory,
//! fixed foveation); `bevyrender` falls back to Bevy's renderer, `msaa=<1|2|4>` sets the
//! samples, `fov=<0..4>` the foveation (none, low, medium, high, high-top), `nof16` lights in
//! f32 instead of f16, `light=<0..3>` the lighting simplifications (0: Bevy's model), `d32` /
//! `d16` a 32-bit float / 16-bit depth buffer over the app's default.

use bevy::prelude::*;
use bevy_mod_openxr::resources::OxrSessionConfig;
use fauri_graphics_xr::{NativeRenderPlugin, NativeRenderSettings, XrRenderSettings};

use crate::Flags;

fn settings(flags: &Flags, depth32: bool) -> NativeRenderSettings {
    NativeRenderSettings {
        samples: flags.value("msaa").unwrap_or(4),
        half_precision: !flags.has("nof16"),
        lighting: flags.value("light").unwrap_or(3),
        depth16: depth16(flags, depth32),
        log_cpu_time: flags.has("cputime"),
        pipeline_cache: pipeline_cache(),
        ..default()
    }
}

/// 16-bit depth unless the app or `d32` asks for 32; `d16` asks for 16 anyway.
fn depth16(flags: &Flags, depth32: bool) -> bool {
    if flags.has("d32") {
        false
    } else {
        flags.has("d16") || !depth32
    }
}

/// The compiled pipelines between runs: the app's internal storage on the headset; on a PC
/// they are compiled anew each run.
fn pipeline_cache() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "android")]
    {
        bevy::android::ANDROID_APP.get()?.internal_data_path().map(|dir| dir.join("pipelines.bin"))
    }
    #[cfg(not(target_os = "android"))]
    None
}

fn xr_settings(flags: &Flags) -> XrRenderSettings {
    XrRenderSettings {
        // skylayer: the compositor draws the sky, from a cube map handed to it once.
        sky_layer: flags.has("skylayer"),
        // asw: render at half the display rate, the compositor extrapolates.
        space_warp: flags.has("asw"),
        // mvdbg=<bits>: 1 - background vectors left to the compositor, 2 - infinite far plane,
        // 4 - vectors over the whole frame.
        motion_debug: flags.value("mvdbg").unwrap_or(0),
        // mvtest=<x|y|z|xy>: every motion vector gets +0.1 along those axes.
        motion_test: match flags.value::<String>("mvtest").as_deref() {
            Some("x") => Vec3::X * 0.1,
            Some("y") => Vec3::Y * 0.1,
            Some("z") => Vec3::Z * 0.1,
            Some("xy") => Vec3::new(0.1, 0.1, 0.0),
            _ => Vec3::ZERO,
        },
    }
}

/// The native renderer, and the session's foveation (`default_foveation` unless `fov=` is set).
pub(crate) fn add(app: &mut App, flags: &Flags, session: &mut OxrSessionConfig, default_foveation: i32, depth32: bool) {
    app.add_plugins(NativeRenderPlugin { settings: settings(flags, depth32), xr: xr_settings(flags) });
    // It blits the textures' mip chains on upload: none built on the CPU.
    app.insert_resource(fauri_graphics_core::CpuMipChains(false));
    let level = flags.value("fov").unwrap_or(default_foveation);
    session.foveation = (level > 0).then_some(openxr::FoveationLevelFB::from_raw(level));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flags_choose_the_depth_over_the_app() {
        assert_eq!([depth16(&Flags::new(""), false), depth16(&Flags::new(""), true)], [true, false]);
        assert_eq!([depth16(&Flags::new("d32"), false), depth16(&Flags::new("d16"), true)], [false, true]);
    }
}
