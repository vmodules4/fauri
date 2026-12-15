//! The native renderer on a flat screen (`--native`, `fauri_graphics_native`): whether this device
//! can run it and what this platform gives it. Without Vulkan the app keeps Bevy's renderer.

use std::path::PathBuf;

use bevy::prelude::*;
use fauri_graphics_native::{NativeRenderSettings, NativeWindowPlugin};

/// Whether this device has Vulkan (the native renderer's only API).
pub(crate) fn available() -> bool {
    if cfg!(windows) {
        // Its loader comes with every GPU driver.
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        std::path::Path::new(&system).join("System32").join("vulkan-1.dll").exists()
    } else if cfg!(target_os = "android") {
        // Android 7+ ships the loader; devices (and emulators) without a Vulkan driver do not.
        ["/system/lib64/libvulkan.so", "/system/lib/libvulkan.so"].iter().any(|path| std::path::Path::new(path).exists())
    } else {
        // macOS and iOS: Metal only.
        !cfg!(target_vendor = "apple")
    }
}

/// The renderer for this platform; `app_name` names the folder of its pipeline cache.
pub(crate) fn plugin(app_name: &str) -> NativeWindowPlugin {
    NativeWindowPlugin {
        settings: NativeRenderSettings {
            // A flat camera's near plane is closer than a headset's (2 cm here): 16-bit depth
            // would merge a button's caption with the button behind it.
            depth16: false,
            pipeline_cache: pipeline_cache(app_name),
            ..default()
        },
    }
}

/// Where compiled pipelines are kept between runs: the app's internal storage on Android, the
/// user's local app data (Windows) or cache folder elsewhere.
fn pipeline_cache(app_name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        let _ = app_name;
        bevy::android::ANDROID_APP.get()?.internal_data_path().map(|dir| dir.join("pipelines.bin"))
    }
    #[cfg(not(target_os = "android"))]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("XDG_CACHE_HOME"))
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))?;
        let dir = base.join(app_name);
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir.join("pipelines.bin"))
    }
}
