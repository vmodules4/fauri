//! The other renderer (F9): the editor starts again with or without `--native`, on the same file
//! and at the same camera, and this one quits. The native renderer is chosen when the window is
//! made, so it cannot change in a running app.

use bevy::prelude::*;

use crate::{Act, EditorArgs, EditorToggles, Native, StartArgs, fly, open::{Opened, STUDIO_LIGHT}};

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Update, restart);
}

#[allow(clippy::too_many_arguments)]
fn restart(
    mut acts: MessageReader<Act>,
    native: Res<Native>,
    start: Res<StartArgs>,
    opened: Res<Opened>,
    toggles: Res<EditorToggles>,
    cameras: Query<&Transform, With<Camera3d>>,
    mut exit: MessageWriter<AppExit>,
) {
    if acts.read().filter(|act| **act == Act::Renderer).count() == 0 {
        return;
    }
    let camera = cameras.iter().next().map(|transform| {
        let (yaw, pitch) = fly::angles(transform);
        (transform.translation, yaw, pitch)
    });
    // The studio light is set again by what the file has.
    let switches = toggles.0.iter().filter(|toggle| toggle.on && toggle.label != STUDIO_LIGHT).map(|toggle| toggle.label.clone()).collect();
    let now = EditorArgs { open: opened.path.clone(), camera: camera.or(start.0.camera), switches, ..default() };
    let args = now.restart_args(std::env::args().skip(1), !native.0);
    let started = std::env::current_exe().and_then(|exe| std::process::Command::new(exe).args(&args).spawn());
    match started {
        Ok(_) => {
            info!("starting again: {}", args.join(" "));
            exit.write(AppExit::Success);
        }
        Err(error) => error!("cannot start the editor again: {error}"),
    }
}
