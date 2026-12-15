//! Bevy's default plugins for a desktop window: the window, the asset folder, one graphics
//! backend, and the editor link.

use bevy::{
    app::PluginGroupBuilder,
    asset::AssetPlugin,
    audio::{AudioPlugin, GlobalVolume, Volume},
    prelude::*,
    render::{
        RenderPlugin,
        settings::{Backends, WgpuFeatures, WgpuSettings},
    },
    window::{PresentMode, WindowLevel, WindowPosition, WindowResolution},
};

/// Where a `--background` window is put: far off every screen.
const OFF_SCREEN: IVec2 = IVec2::new(-20_000, -20_000);

/// `native`: the native renderer draws (Vulkan, with multiview). `background`: the window is
/// off the screen, takes no focus and has no taskbar button (unattended runs). `mute`: the
/// global volume is 0 (Bevy applies it to every sound it starts). `watch`: changed asset files
/// are loaded again (`ShellArgs::watch_assets`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn plugins(title: String, size: (u32, u32), vsync: bool, assets: String, native: bool, background: bool, mute: bool, watch: bool, at: Option<(i32, i32)>) -> PluginGroupBuilder {
    editor_link(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title,
                    resolution: WindowResolution::new(size.0, size.1),
                    present_mode: if vsync { PresentMode::AutoVsync } else { PresentMode::AutoNoVsync },
                    focused: !background,
                    skip_taskbar: background,
                    position: match (background, at) {
                        (true, _) => WindowPosition::At(OFF_SCREEN),
                        (false, Some((x, y))) => WindowPosition::At(IVec2::new(x, y)),
                        (false, None) => WindowPosition::Automatic,
                    },
                    window_level: if background { WindowLevel::AlwaysOnBottom } else { WindowLevel::Normal },
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin { file_path: assets, watch_for_changes_override: Some(watch), ..default() })
            .set(AudioPlugin { global_volume: GlobalVolume::new(if mute { Volume::Linear(0.0) } else { Volume::Linear(1.0) }), ..default() })
            .set(RenderPlugin {
                render_creation: if native {
                    WgpuSettings { backends: Some(Backends::VULKAN), features: WgpuFeatures::MULTIVIEW, ..default() }.into()
                } else {
                    WgpuSettings { backends: Some(graphics_backends()), ..default() }.into()
                },
                ..default()
            }),
    )
}

/// With the `editor` feature the engine plugins go through the Jackdaw runtime, so the editor
/// can run the app windowless inside itself (Play).
fn editor_link(plugins: impl PluginGroup) -> PluginGroupBuilder {
    #[cfg(feature = "editor")]
    return jackdaw_runtime::maybe_windowless(plugins);
    #[cfg(not(feature = "editor"))]
    return plugins.build();
}

/// One graphics backend instead of probing all of them: creating the Vulkan, DX12 and OpenGL
/// instances and enumerating adapters on each costs ~200 ms of start-up on Windows.
/// `WGPU_BACKEND` still overrides the choice.
fn graphics_backends() -> Backends {
    if let Some(backends) = Backends::from_env() {
        return backends;
    }
    if cfg!(windows) {
        // Vulkan when its loader is installed (it comes with every GPU driver), else DX12,
        // which Windows always has.
        let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        if std::path::Path::new(&system).join("System32").join("vulkan-1.dll").exists() {
            Backends::VULKAN
        } else {
            Backends::DX12
        }
    } else {
        Backends::all()
    }
}

/// `assets/` next to the executable when shipped, `dev_assets` during development.
pub fn asset_dir(dev_assets: &str) -> String {
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("assets")))
        .filter(|dir| dir.is_dir());
    match beside_exe {
        Some(dir) => dir.to_string_lossy().into_owned(),
        None => dev_assets.to_owned(),
    }
}
