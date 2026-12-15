//! XR application shell: an app inside an OpenXR session instead of a window, with XR pointers
//! (controllers, hand rays, fingertip poke) instead of the mouse.
//!
//! [`XrShell`] holds what differs between applications (names, where the player's eyes are,
//! render resolution); [`XrShell::run`] sets up the session, the renderer, input, hand visuals,
//! passthrough, quitting and the debug flags, and calls the game's hooks:
//!
//! ```ignore
//! XrShell { app_name: "My Game", flags_property: "debug.mygame.flags", visuals: None, .. }.run(
//!     |app, flags| { /* before the engine plugins: asset sources */ },
//!     |app, flags| { app.add_plugins(MyGamePlugin); },
//! )
//! ```
//!
//! * Android (Meta Quest): the game's `cdylib` with the `android_main` of `#[bevy_main]`.
//! * PC VR: a plain binary (needs CMake for the static OpenXR loader).
//!
//! Debug flags ([`Flags`], comma separated, from a system property on Android and an
//! environment variable elsewhere) switch renderer settings and bring-up aids; `nogame` shows a
//! lit cube instead of calling the game hook.

mod bench;
mod crash;
mod debug;
mod dev_assets;
mod exit;
mod flags;
mod paths;
mod profile;
mod render;
mod room;
mod session;
mod wifi;

use bevy::prelude::*;
use bevy_mod_openxr::resources::OxrSessionConfig;
use fauri_graphics_xr_hands::XrVisualsPlugin;
use fauri_input_core::InteractPlugin;
use fauri_input_xr::XrInputPlugin;

pub use flags::Flags;
pub use paths::data_dir;
pub use wifi::hold_multicast_lock;

/// What the shell needs to know about the application.
#[derive(Clone, Debug)]
pub struct XrShell {
    /// The application's name, as reported to the OpenXR runtime.
    pub app_name: &'static str,
    /// Android system property with the debug flags (`adb shell setprop <name> a,b=1`).
    pub flags_property: &'static str,
    /// Environment variable with the debug flags on other platforms.
    pub flags_env: &'static str,
    /// The assets folder when there is no `assets` next to the executable (development on a PC;
    /// Android reads the assets straight from the APK).
    pub dev_assets: &'static str,
    /// Where the player's eyes are in the world: the eye-level tracking origin is placed here
    /// (and the `benchpose` view).
    pub eyes: Vec3,
    /// Name of the OpenXR action set for the controller actions (lowercase, unique per app).
    pub action_set: &'static str,
    /// The per-eye render resolution the runtime recommends; `res=<scale>` renders at a
    /// fraction of it.
    pub eye_resolution: UVec2,
    /// Default fixed foveation level (`XrFoveationLevelFB`, 0 = off); `fov=<0..4>` overrides it.
    pub foveation_level: i32,
    /// Draw with Bevy's renderer on PC VR unless the `nativerender` flag asks for the native
    /// one: for a game that needs what the native renderer lacks (shadows, spot lights, more
    /// than 8 point lights) or wants Bevy's image on the PC. Android always starts native;
    /// `bevyrender` switches anywhere.
    pub bevy_renderer_on_pc: bool,
    /// The native renderer's depth buffer: 32-bit float instead of 16-bit (`d16` / `d32`
    /// override). 16 bits are enough for a scene at metres and save tile memory; panels whose
    /// layers are fractions of a millimetre apart at arm's length need 32.
    pub depth32: bool,
    /// Draws the player's hands, rays and cursors instead of the engine's plain ones
    /// (`fauri_graphics_xr_hands::XrVisualsPlugin`): adds the application's own plugin for them.
    /// Called where the engine's would be added, with input already set up; not called with the
    /// `novisuals` flag.
    pub visuals: Option<fn(&mut App, &Flags)>,
}

impl XrShell {
    /// Builds and runs the app. `before_plugins` runs before the engine's plugins (asset
    /// sources must exist by then), `game` after the shell's own plugins, unless the `nogame`
    /// flag is set.
    pub fn run(self, before_plugins: impl FnOnce(&mut App, &Flags), game: impl FnOnce(&mut App, &Flags)) -> AppExit {
        crash::install();
        let flags = Flags::read(self.flags_property, self.flags_env);
        let native = native_renderer(&flags, self.bevy_renderer_on_pc && !cfg!(target_os = "android"));
        info!("renderer: {}", if native { "native" } else { "Bevy" });
        let mut app = App::new();
        before_plugins(&mut app, &flags);
        session::add_plugins(&mut app, &flags, self.app_name, paths::asset_dir(self.dev_assets));
        let mut session = OxrSessionConfig::default();
        if native {
            render::add(&mut app, &flags, &mut session, self.foveation_level, self.depth32);
        }
        session::resolution(&flags, self.eye_resolution, &mut session);
        app.insert_resource(session);
        // Meta's own hand extensions: read only where the runtime has them.
        app.add_plugins((InteractPlugin, XrInputPlugin { action_set: self.action_set }, fauri_input_xr_meta::MetaHandsPlugin));
        if !flags.has("novisuals") {
            match self.visuals {
                Some(add) => add(&mut app, &flags),
                None => drop(app.add_plugins(XrVisualsPlugin)),
            }
        }
        session::place_tracking_root(&mut app, self.eyes);
        if !flags.has("nogame") {
            game(&mut app, &flags);
        }
        app.add_plugins(exit::QuitPlugin);
        if native {
            // The passthrough switch (`fauri_graphics_core::RoomView`); `passthrough`: on from the start.
            app.add_plugins(room::RoomPlugin { forced: flags.has("passthrough") });
        }
        debug::add(&mut app, &flags, self.eyes);
        app.run()
    }
}

/// Whether the native renderer draws: `bevyrender` and `nativerender` choose, else the app's
/// default (`bevy_by_default`).
fn native_renderer(flags: &Flags, bevy_by_default: bool) -> bool {
    if flags.has("bevyrender") {
        false
    } else {
        flags.has("nativerender") || !bevy_by_default
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flags_choose_the_renderer_over_the_app() {
        assert!(native_renderer(&Flags::new(""), false));
        assert!(!native_renderer(&Flags::new("diag"), true));
        assert!(native_renderer(&Flags::new("nativerender"), true));
        assert!(!native_renderer(&Flags::new("bevyrender,nativerender"), false));
    }
}
