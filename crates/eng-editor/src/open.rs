//! The open file: one [`SceneInstance`] (`eng-scene` spawns it again when the file or one of its
//! prefabs changes), what came of loading it, the studio light for files that bring no light of
//! their own, and the mouse as the pointing hand.

use bevy::asset::RecursiveDependencyLoadState;
use bevy::light::{DirectionalLight, PointLight, SpotLight};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use eng_input_core::{Handedness, ViewerHand};
use eng_scene::{SceneCamera, SceneFile, SceneInstance, SceneSpawned};

use crate::{Act, EditorToggles, Viewpoint, files::{ViewerFiles, step}, ui::OverView};

pub(crate) const STUDIO_LIGHT: &str = "Studio light";

#[derive(Resource)]
pub(crate) struct Opened {
    /// The file asked for.
    pub path: Option<String>,
    /// The file whose instance is spawned now.
    shown: Option<String>,
    pub root: Option<Entity>,
    handle: Option<Handle<SceneFile>>,
    /// How many times it was spawned (1: opened; more: reloaded).
    pub spawns: u32,
    /// Frame the camera on it once it has bounds (opened, not reloaded).
    pub frame_pending: bool,
    pub error: Option<String>,
}

impl Opened {
    pub(crate) fn new(path: Option<String>) -> Self {
        Self { path, shown: None, root: None, handle: None, spawns: 0, frame_pending: false, error: None }
    }
}

/// A studio light and its share of the lighting: the illuminance that lights a white surface
/// facing it to about this times the exposure's white.
#[derive(Component)]
struct Studio(f32);

#[derive(Component)]
struct MouseHand;

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(Startup, spawn_helpers).add_systems(Update, ((choose, show, watch, studio, point).chain(), camera_viewpoints));
}

fn spawn_helpers(mut commands: Commands) {
    // A key light from above and in front, a dimmer fill from the other side.
    for (share, yaw, pitch, shadows) in [(2.5, 0.6, -0.9, true), (0.8, -2.4, -0.5, false)] {
        commands.spawn((Studio(share), DirectionalLight { shadow_maps_enabled: shadows, ..default() }, Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0))));
    }
    commands.spawn((MouseHand, ViewerHand::new(Handedness::Right)));
}

fn choose(mut acts: MessageReader<Act>, files: Res<ViewerFiles>, mut opened: ResMut<Opened>) {
    for act in acts.read() {
        let next = match act {
            Act::Open(path) => Some(path.clone()),
            Act::Step(forward) => step(&files.entries, opened.path.as_deref(), *forward),
            _ => None,
        };
        if next.is_some() && next != opened.path {
            opened.path = next;
        }
    }
}

/// A newly asked-for file replaces the open one.
fn show(mut commands: Commands, server: Res<AssetServer>, mut opened: ResMut<Opened>, mut windows: Query<&mut Window, With<PrimaryWindow>>, mut title: Local<Option<String>>) {
    if opened.path == opened.shown {
        return;
    }
    if let Some(root) = opened.root.take() {
        commands.entity(root).despawn();
    }
    let path = opened.path.clone();
    opened.shown = path.clone();
    opened.handle = path.as_ref().map(|path| server.load(path.clone()));
    opened.root = opened.handle.clone().map(|handle| commands.spawn((Name::new("Editor: open file"), SceneInstance(handle))).id());
    (opened.spawns, opened.error) = (0, None);
    opened.frame_pending = true;
    if let Ok(mut window) = windows.single_mut() {
        let base = title.get_or_insert_with(|| window.title.clone()).clone();
        window.title = path.map_or(base.clone(), |path| format!("{base} - {path}"));
    }
}

type AnyLight = Or<(With<PointLight>, With<SpotLight>, With<DirectionalLight>)>;

/// Counts the spawns, reports a file that did not load, and on the first spawn turns the studio
/// light on for a file without lights of its own.
fn watch(
    server: Res<AssetServer>,
    mut opened: ResMut<Opened>,
    spawned: Query<Ref<SceneSpawned>>,
    descendants: Query<&Children>,
    lights: Query<(), AnyLight>,
    mut toggles: ResMut<EditorToggles>,
) {
    let Some(root) = opened.root else { return };
    if let Some(handle) = &opened.handle
        && let Some(RecursiveDependencyLoadState::Failed(error)) = server.get_recursive_dependency_load_state(handle)
    {
        let error = error.to_string();
        if opened.error.as_ref() != Some(&error) {
            opened.error = Some(error);
        }
    }
    let Ok(spawn) = spawned.get(root) else { return };
    if !spawn.is_added() {
        return;
    }
    opened.spawns += 1;
    if opened.spawns == 1 {
        let own = descendants.iter_descendants(root).any(|entity| lights.contains(entity));
        toggles.set(STUDIO_LIGHT, !own);
    }
    if !spawn.roots.is_empty() {
        opened.error = None;
    }
}

/// The studio light follows its switch and the camera's exposure: lit to about the same
/// brightness whatever exposure the open scene sets.
fn studio(toggles: Res<EditorToggles>, cameras: Query<Option<&bevy::camera::Exposure>, With<Camera3d>>, mut lights: Query<(&mut DirectionalLight, &mut Visibility, &Studio)>) {
    let ev100 = cameras.iter().next().flatten().copied().unwrap_or_default().ev100;
    let on = toggles.is_on(STUDIO_LIGHT);
    for (mut light, mut visibility, Studio(share)) in &mut lights {
        let illuminance = share * 1.2 * 2f32.powf(ev100);
        if light.illuminance != illuminance {
            light.illuminance = illuminance;
        }
        visibility.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// The mouse points with the right hand where the cursor is, over the 3D view and while the
/// camera is not being turned.
fn point(
    windows: Query<&Window, With<PrimaryWindow>>,
    buttons: Res<ButtonInput<MouseButton>>,
    over: Res<OverView>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut hands: Query<&mut ViewerHand, With<MouseHand>>,
) {
    let cursor = windows.single().ok().and_then(Window::cursor_position).filter(|_| over.0);
    let ray = cursor
        .filter(|_| !buttons.pressed(MouseButton::Right))
        .and_then(|cursor| cameras.iter().next().and_then(|(camera, transform)| camera.viewport_to_world(transform, cursor).ok()));
    for mut hand in &mut hands {
        if hand.pointing != ray {
            hand.pointing = ray;
        }
    }
}

/// A camera placement the scene carries is a viewpoint, named after its entity.
fn camera_viewpoints(mut commands: Commands, cameras: Query<(Entity, Option<&Name>), Added<SceneCamera>>) {
    for (entity, name) in &cameras {
        let label = name.map_or_else(|| "Camera".to_owned(), |name| name.as_str().to_owned());
        commands.entity(entity).insert(Viewpoint { label, eye: Transform::IDENTITY });
    }
}
