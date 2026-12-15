//! Shell automation for testing: scripted pointer gestures, timed screenshots and exit.

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use fauri_input_core::Pointer;
use fauri_input_desktop::PointerCamera;

#[derive(Resource, Default)]
pub(crate) struct Automation {
    pub(crate) screenshots: Vec<(f32, String)>,
    pub(crate) exit_after: Option<f32>,
    /// Scripted gestures: (start time, from pixel, to pixel).
    pub(crate) gestures: Vec<(f32, Vec2, Vec2)>,
}

/// A pointer driven by `--tap` / `--drag` instead of a device. It goes through exactly the
/// same interaction pipeline as the mouse, which makes UI flows testable from the shell.
#[derive(Component)]
pub(crate) struct ScriptPointer;

const GESTURE_LEAD: f32 = 0.12;
const GESTURE_HOLD: f32 = 0.3;

pub(crate) fn script_pointer(
    time: Res<Time>,
    shell: Res<Automation>,
    camera: Single<(&Camera, &GlobalTransform), With<PointerCamera>>,
    mut pointer: Single<&mut Pointer, With<ScriptPointer>>,
) {
    let now = time.elapsed_secs();
    let (camera, camera_transform) = *camera;
    pointer.ray = None;
    pointer.pressed = false;
    for (start, from, to) in &shell.gestures {
        let t = now - start;
        // Hover, press and move, then hover again at the end point before going away.
        if !(0.0..GESTURE_LEAD * 2.0 + GESTURE_HOLD).contains(&t) {
            continue;
        }
        let progress = ((t - GESTURE_LEAD) / GESTURE_HOLD).clamp(0.0, 1.0);
        let pixel = from.lerp(*to, progress);
        pointer.ray = camera.viewport_to_world(camera_transform, pixel).ok();
        pointer.pressed = (GESTURE_LEAD..GESTURE_LEAD + GESTURE_HOLD).contains(&t);
    }
}

pub(crate) fn shell_automation(
    mut commands: Commands,
    time: Res<Time>,
    mut shell: ResMut<Automation>,
    mut exit: MessageWriter<AppExit>,
) {
    let now = time.elapsed_secs();
    shell.screenshots.retain(|(at, file)| {
        if now < *at {
            return true;
        }
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(file.clone()));
        false
    });
    if shell.exit_after.is_some_and(|limit| now >= limit) {
        exit.write(AppExit::Success);
    }
}
