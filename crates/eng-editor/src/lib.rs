//! The engine's editor: opens a game project ([`project`]: a folder with a `project.ron`), shows
//! its scenes and prefabs as the engine draws them, and shows a file again as soon as it changes
//! on disk. It knows no game: a game that wants its own components and materials applied makes
//! a small package that calls [`run`] with them (named in its `project.ron`); without one the
//! engine's `eng-editor` binary opens the project and the game's components are listed as the
//! files spell them (`eng_scene::UnknownComponents`). The hub (`eng-hub`) lists the projects
//! and starts the right one.
//!
//! The window, Unity-like (`ui`):
//!
//! * the toolbar on top: the open file, its viewpoints (1-9), the switches, the renderer and the
//!   status;
//! * on the left the Hierarchy (the open file's entities by name; a click selects, the marks
//!   fold) over the Project panel (the `.bsn` files of the project's folders, by folder; a click
//!   opens one);
//! * on the right the Inspector: the selected entity's Transform and components with their
//!   fields, read by reflection, and those the editor does not know as the file spells them;
//! * the viewport between: a click selects what is under the cursor, outlined (`select`); the
//!   right mouse button held turns the camera, WASD moves it (`fly`), F frames the selection or
//!   the file.
//!
//! The renderer (F9) starts the editor again with the other one on the same file and camera
//! ([`EditorArgs`]); the native renderer does not draw the panels, the keys still work there.

mod args;
pub mod files;
mod fly;
mod keys;
mod open;
pub mod project;
mod restart;
mod run;
mod select;
mod ui;

use bevy::prelude::*;

pub use args::EditorArgs;
pub use project::Project;
pub use run::run;
pub use select::Selected;

/// The editor's plugins, added by [`run`] after the engine's.
pub(crate) struct EditorPlugin {
    pub project: Project,
    pub asset_dir: std::path::PathBuf,
    pub args: EditorArgs,
    pub native: bool,
}

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<Act>()
            .init_resource::<EditorToggles>()
            .add_editor_toggle(open::STUDIO_LIGHT, KeyCode::KeyL, true)
            .insert_resource(open::Opened::new(self.args.open.clone()))
            .insert_resource(Native(self.native))
            .insert_resource(StartArgs(self.args.clone()));
        files::plugin(app, self.asset_dir.clone(), self.project.folders.clone());
        ui::plugin(app, &self.project.name);
        keys::plugin(app);
        fly::plugin(app);
        open::plugin(app);
        select::plugin(app);
        restart::plugin(app);
    }
}

/// A place to look from that comes with the scene (a player's seat, a camera placement): the
/// entity's world pose times `eye`. A game's editor package puts it on the scene's entities.
#[derive(Component, Debug, Clone)]
pub struct Viewpoint {
    pub label: String,
    pub eye: Transform,
}

/// The editor's switches.
#[derive(Resource, Debug, Default)]
pub struct EditorToggles(pub(crate) Vec<Toggle>);

#[derive(Debug, Clone)]
pub(crate) struct Toggle {
    pub label: String,
    pub key: KeyCode,
    pub on: bool,
}

impl EditorToggles {
    /// Whether the switch with this label is on (`false` for no such switch).
    pub fn is_on(&self, label: &str) -> bool {
        self.0.iter().any(|toggle| toggle.label == label && toggle.on)
    }

    pub fn set(&mut self, label: &str, on: bool) {
        for toggle in self.0.iter_mut().filter(|toggle| toggle.label == label) {
            toggle.on = on;
        }
    }
}

pub trait EditorToggleApp {
    /// A switch in the toolbar, flipped by a click or by `key`.
    fn add_editor_toggle(&mut self, label: &str, key: KeyCode, on: bool) -> &mut Self;
}

impl EditorToggleApp for App {
    fn add_editor_toggle(&mut self, label: &str, key: KeyCode, on: bool) -> &mut Self {
        self.world_mut().get_resource_or_init::<EditorToggles>().0.push(Toggle { label: label.to_owned(), key, on });
        self
    }
}

/// What a click in a panel or a key asks for.
#[derive(Message, Debug, Clone, PartialEq)]
pub(crate) enum Act {
    Fold(String),
    Open(String),
    Step(bool),
    View(usize),
    Frame,
    Toggle(usize),
    Renderer,
    Panels,
    Select(Option<Entity>),
    Expand(Entity),
}

/// The native renderer draws.
#[derive(Resource)]
pub(crate) struct Native(pub bool);

/// The command line the editor was started with.
#[derive(Resource)]
pub(crate) struct StartArgs(pub EditorArgs);
