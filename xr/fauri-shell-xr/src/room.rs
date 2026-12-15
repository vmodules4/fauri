//! Passthrough: the player's room instead of the sky. The application has the switch
//! (`fauri_graphics_core::RoomView`, in a menu, say); this hands it to the renderer and keeps the
//! choice between runs (`room.txt` in the app's files directory).

use std::path::PathBuf;

use bevy::prelude::*;
use bevy_mod_openxr::exts::OxrEnabledExtensions;
use fauri_graphics_core::RoomView;
use fauri_graphics_xr::Passthrough;

pub struct RoomPlugin {
    /// The `passthrough` debug flag: on from the start, whatever was saved.
    pub forced: bool,
}

impl Plugin for RoomPlugin {
    fn build(&self, app: &mut App) {
        let on = self.forced || file().and_then(|path| std::fs::read_to_string(path).ok()).is_some_and(|saved| saved.trim() == "on");
        app.insert_resource(RoomView { available: false, on }).add_systems(Startup, find_support).add_systems(Update, apply);
    }
}

fn file() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        bevy::android::ANDROID_APP.get()?.external_data_path().map(|dir| dir.join("room.txt"))
    }
    #[cfg(not(target_os = "android"))]
    None
}

/// The switch is offered where the runtime has passthrough.
fn find_support(mut room: ResMut<RoomView>, exts: Option<Res<OxrEnabledExtensions>>) {
    room.available = exts.is_some_and(|exts| exts.fb_passthrough);
}

fn apply(room: Res<RoomView>, mut passthrough: ResMut<Passthrough>, mut saved: Local<Option<bool>>) {
    let on = room.available && room.on;
    if passthrough.0 != on {
        passthrough.0 = on;
    }
    // Not at start-up (nothing to save), nor a choice forced by a flag before it is changed.
    if saved.replace(room.on).is_some_and(|before| before != room.on)
        && let Some(path) = file()
        && let Err(error) = std::fs::write(&path, if room.on { "on" } else { "off" })
    {
        warn!("passthrough: the choice was not saved: {error}");
    }
}
