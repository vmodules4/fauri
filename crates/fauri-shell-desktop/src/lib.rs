//! Desktop application shell: one window, one camera with the mouse / touch pointer backend,
//! and the command-line tools for testing and measuring. Everything else is the game, added
//! through a hook:
//!
//! ```text
//! #[global_allocator]
//! static ALLOCATOR: CountingAllocator = CountingAllocator; // for --perf
//!
//! fn main() -> AppExit {
//!     fauri_shell_desktop::mark_start();
//!     let (shell_args, rest) = ShellArgs::parse(std::env::args().skip(1));
//!     let options = my_game_options(rest); // the arguments the shell did not take
//!     DesktopShell { title: "My Game".into(), .. }.run::<MyScreen>(
//!         shell_args,
//!         |app| { /* before the engine plugins: asset sources */ },
//!         |app| { app.add_plugins(MyGamePlugin { options }); },
//!     )
//! }
//! ```
//!
//! The shell's own arguments (see [`ShellArgs`]):
//!   --windowed <w>x<h>                         window size
//!   --window-at <x>,<y>                        the window's top left corner on the screen
//!   --background                               window off the screen, no focus, no taskbar
//!                                              button: an unattended run does not get in the way
//!   --mute                                     every sound at volume 0 (unattended runs)
//!   --perf                                     measurements in the log (see `perf`)
//!   --no-vsync                                 frames as fast as they go (as `no_vsync_env`)
//!   --native                                   the native Vulkan renderer (`fauri_graphics_native`)
//!                                              instead of Bevy's, where the device has Vulkan
//!   --screenshot <seconds>:<file.png>          save a screenshot at that time (repeatable)
//!   --exit-after <seconds>
//!   --tap <seconds>:<x>,<y>                    scripted click at a window pixel
//!   --drag <seconds>:<x1>,<y1>:<x2>,<y2>       scripted press-drag-release

mod alloc;
mod automation;
mod cli;
mod native;
mod perf;
mod window;

use bevy::prelude::*;
use fauri_app_screens::ScreenState;
use fauri_input_core::{InteractSet, Pointer, PointerDevice};
use fauri_input_desktop::PointerCamera;

pub use alloc::{CountingAllocator, mark_start};
pub use cli::ShellArgs;
pub use perf::PerfPlugin;
pub use window::asset_dir;

use automation::{ScriptPointer, script_pointer, shell_automation};

/// What the shell needs to know about the application.
#[derive(Clone, Debug)]
pub struct DesktopShell {
    pub title: String,
    /// Window size unless `--windowed` says otherwise.
    pub size: (u32, u32),
    /// The camera: where it is and its vertical field of view.
    pub camera: Transform,
    pub fov_degrees: f32,
    /// The assets folder when there is no `assets` next to the executable (development).
    pub dev_assets: &'static str,
    /// Environment variable that, when set, turns vsync off (frames as fast as they can go:
    /// benchmarks measure the frame cost, not the display rate).
    pub no_vsync_env: &'static str,
}

impl DesktopShell {
    /// Builds and runs the app. `before_plugins` runs before the engine's plugins (asset
    /// sources must exist by then), `game` after them. `S` is the app's screen state, for
    /// `--perf`.
    pub fn run<S: ScreenState>(self, args: ShellArgs, before_plugins: impl FnOnce(&mut App), game: impl FnOnce(&mut App)) -> AppExit {
        let mut app = App::new();
        before_plugins(&mut app);
        let size = args.size.unwrap_or(self.size);
        let vsync = !args.no_vsync && std::env::var_os(self.no_vsync_env).is_none();
        let native = args.native && native::available();
        if args.native && !native {
            warn!("--native: no Vulkan on this device, Bevy's renderer draws");
        }
        app.add_plugins(window::plugins(self.title.clone(), size, vsync, args.asset_dir.clone().unwrap_or_else(|| window::asset_dir(self.dev_assets)), native, args.background, args.mute, args.watch_assets, args.position));
        if native {
            // It blits the textures' mip chains on upload: none built on the CPU.
            app.add_plugins(native::plugin(&self.title)).insert_resource(fauri_graphics_core::CpuMipChains(false));
        }
        if args.perf {
            info!("startup: engine plugins built at {:.0} ms", alloc::since_start_ms());
        }
        game(&mut app);
        if args.perf {
            info!("startup: game plugins built at {:.0} ms", alloc::since_start_ms());
            app.add_plugins(PerfPlugin::<S>::default());
        }
        let (camera, fov) = (self.camera, self.fov_degrees);
        app.insert_resource(args.automation)
            .add_systems(Startup, move |commands: Commands| spawn_camera(commands, camera, fov, native))
            .add_systems(Update, shell_automation)
            .add_systems(PreUpdate, script_pointer.in_set(InteractSet::Input));
        app.run()
    }
}

fn spawn_camera(mut commands: Commands, transform: Transform, fov_degrees: f32, native: bool) {
    let mut camera = commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: fov_degrees.to_radians(),
            near: 0.02,
            far: 200.0,
            ..default()
        }),
        Msaa::Sample4,
        // Set here, not a frame later by the game: the default tonemapper needs LUT textures
        // this build does not carry.
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        transform,
        PointerCamera,
    ));
    if native {
        // The native renderer draws from this camera; Bevy's only has the window image acquired,
        // so it sees nothing (a render layer no entity is on) and needs no samples.
        camera.insert((fauri_graphics_native::NativeView, Msaa::Off, bevy::camera::visibility::RenderLayers::layer(31)));
    }
    commands.spawn((ScriptPointer, Pointer::ray(PointerDevice::Virtual)));
}
