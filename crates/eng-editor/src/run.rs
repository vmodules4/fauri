//! Starting the editor on a project: the command line, the project file, the desktop shell
//! (window, camera, renderer) with the project's assets folder watched, then the game's
//! additions and the editor.

use std::path::PathBuf;

use bevy::prelude::*;
use eng_input_desktop::DesktopInputPlugin;
use eng_shell_desktop::{DesktopShell, ShellArgs};

use crate::{EditorArgs, EditorPlugin, Project};

/// The editor has one screen (the shell's `--perf` measures by screen).
#[derive(States, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct EditorScreen;

/// Runs the editor on the project of `--project` (else the current folder). `extend` adds what
/// the game's scenes need besides the engine (its components, materials, switches, viewpoints)
/// before the editor's own plugins; the engine's editor binary passes nothing.
pub fn run(extend: impl FnOnce(&mut App)) -> AppExit {
    eng_shell_desktop::mark_start();
    let (mut shell_args, rest) = ShellArgs::parse(std::env::args().skip(1));
    let args = match EditorArgs::parse(rest) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}");
            return AppExit::error();
        }
    };
    let here = std::env::current_dir().unwrap_or_default();
    let dir: PathBuf = here.join(args.project.clone().unwrap_or_default());
    let project = match Project::load(&dir) {
        Ok(project) => project,
        Err(error) => {
            eprintln!("{error}\nOpen a project from the hub (eng-hub) or with --project <folder>.");
            return AppExit::error();
        }
    };
    let asset_dir = project.asset_dir(&dir);
    shell_args.watch_assets = true;
    shell_args.asset_dir = Some(asset_dir.to_string_lossy().into_owned());
    let native = shell_args.native;
    let shell = DesktopShell {
        title: format!("{} - Editor", project.name),
        size: (1600, 900),
        camera: Transform::from_xyz(3.0, 2.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y),
        fov_degrees: 60.0,
        dev_assets: "",
        no_vsync_env: "ENG_EDITOR_NO_VSYNC",
    };
    shell.run::<EditorScreen>(shell_args, |_| {}, move |app| {
        extend(app);
        // What the game's additions did not bring already.
        if !app.is_plugin_added::<eng_scene::ScenePlugin>() {
            app.add_plugins(eng_scene::ScenePlugin);
        }
        if !app.is_plugin_added::<eng_graphics_core::MipmapPlugin>() {
            app.add_plugins(eng_graphics_core::MipmapPlugin);
        }
        if !app.is_plugin_added::<eng_graphics_edges::EdgesPlugin>() {
            app.add_plugins(eng_graphics_edges::EdgesPlugin);
        }
        app.init_state::<EditorScreen>().add_plugins((DesktopInputPlugin, EditorPlugin { project, asset_dir, args, native }));
    })
}
