//! The selection: a click in the 3D view selects the open file's mesh under the cursor (a click
//! on nothing, or Esc, selects nothing), a Hierarchy row selects its entity. The selected entity
//! and everything below it is outlined: its meshes get the engine's edge lines in orange
//! (`eng_graphics_edges::EdgeOutline`, drawn by both renderers).
//!
//! A reloaded file loses its entities: the selection moves to the entity at the same path of
//! names, if there is one.

use bevy::picking::mesh_picking::ray_cast::{MeshRayCast, MeshRayCastSettings};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use eng_graphics_edges::{EdgeLines, EdgeMaterial, EdgeOutline};

use crate::{Act, StartArgs, open::Opened, ui::OverView};

/// Pixels the cursor may move between press and release and still be a click.
const CLICK_SLOP: f32 = 4.0;

/// The selected entity of the open file.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct Selected(pub Option<Entity>);

/// Its names' path below the file's root, to find it again after a reload.
#[derive(Resource, Default)]
struct SelectedPath(Option<Vec<String>>);

/// A mesh the selection outlines (the editor put its `EdgeOutline`).
#[derive(Component)]
pub(crate) struct SelectionOutline;

#[derive(Resource)]
struct OutlineLook(Handle<EdgeMaterial>);

pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Selected>()
        .init_resource::<SelectedPath>()
        .add_systems(Startup, |mut commands: Commands, mut materials: ResMut<Assets<EdgeMaterial>>| {
            let look = EdgeMaterial { color: LinearRgba::rgb(1.0, 0.45, 0.05), width_px: 2.5, min_width_px: 1.5, ..default() };
            commands.insert_resource(OutlineLook(materials.add(look)));
        })
        .add_systems(Update, (click, select, select_from_args, follow_reload, outline).chain());
}

#[allow(clippy::too_many_arguments)]
fn click(
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    over: Res<OverView>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    opened: Res<Opened>,
    parents: Query<&ChildOf>,
    lines: Query<(), With<EdgeLines>>,
    mut ray_cast: MeshRayCast,
    mut pressed_at: Local<Option<Vec2>>,
    mut acts: MessageWriter<Act>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        acts.write(Act::Select(None));
    }
    let cursor = windows.single().ok().and_then(Window::cursor_position);
    if buttons.just_pressed(MouseButton::Left) {
        *pressed_at = cursor.filter(|_| over.0);
    }
    if !buttons.just_released(MouseButton::Left) {
        return;
    }
    let (Some(from), Some(to), Some(root)) = (pressed_at.take(), cursor, opened.root) else { return };
    if from.distance(to) > CLICK_SLOP {
        return;
    }
    let Some(ray) = cameras.iter().next().and_then(|(camera, transform)| camera.viewport_to_world(transform, to).ok()) else { return };
    let in_file = |entity: Entity| !lines.contains(entity) && parents.iter_ancestors(entity).any(|ancestor| ancestor == root);
    let hit = ray_cast.cast_ray(ray, &MeshRayCastSettings::default().with_filter(&in_file)).first().map(|(entity, _)| *entity);
    acts.write(Act::Select(hit));
}

fn select(mut acts: MessageReader<Act>, opened: Res<Opened>, names: Query<&Name>, parents: Query<&ChildOf>, mut selected: ResMut<Selected>, mut path: ResMut<SelectedPath>) {
    for act in acts.read() {
        let Act::Select(entity) = act else { continue };
        selected.set_if_neq(Selected(*entity));
        path.0 = entity.zip(opened.root).map(|(entity, root)| {
            let mut names: Vec<String> = std::iter::once(entity)
                .chain(parents.iter_ancestors(entity).take_while(|ancestor| *ancestor != root))
                .filter_map(|entity| names.get(entity).ok().map(|name| name.as_str().to_owned()))
                .collect();
            names.reverse();
            names
        });
    }
}

/// `--select`: once the first file is spawned, the entity at that path.
fn select_from_args(mut start: ResMut<StartArgs>, mut path: ResMut<SelectedPath>, mut selected: ResMut<Selected>, opened: Res<Opened>) {
    if opened.spawns == 0 || start.0.select.is_none() {
        return;
    }
    let names = start.0.select.take().unwrap_or_default();
    path.0 = Some(names.split('/').map(str::to_owned).collect());
    // A gone entity: `follow_reload` finds the one at the path.
    *selected = Selected(Some(Entity::PLACEHOLDER));
}

/// A selected entity that is gone (the file reloaded or another opened): the one at its path.
fn follow_reload(opened: Res<Opened>, names: Query<&Name>, children: Query<&Children>, alive: Query<()>, mut selected: ResMut<Selected>, mut path: ResMut<SelectedPath>) {
    let Some(entity) = selected.0 else { return };
    if alive.contains(entity) {
        return;
    }
    let found = opened.root.zip(path.0.as_ref()).and_then(|(root, path)| {
        path.iter().try_fold(root, |at, name| children.iter_descendants(at).find(|below| names.get(*below).is_ok_and(|other| other.as_str() == name)))
    });
    if found.is_none() {
        path.0 = None;
    }
    *selected = Selected(found);
}

/// A mesh the selection can outline: not outlined already, not an outline's lines.
type Outlinable = (With<Mesh3d>, Without<EdgeOutline>, Without<EdgeLines>);

fn outline(selected: Res<Selected>, mut commands: Commands, look: Res<OutlineLook>, outlined: Query<Entity, With<SelectionOutline>>, children: Query<&Children>, meshes: Query<(), Outlinable>) {
    if !selected.is_changed() {
        return;
    }
    for entity in &outlined {
        commands.entity(entity).try_remove::<(EdgeOutline, SelectionOutline)>();
    }
    let Some(entity) = selected.0 else { return };
    for mesh in std::iter::once(entity).chain(children.iter_descendants(entity)).filter(|entity| meshes.contains(*entity)) {
        commands.entity(mesh).insert((EdgeOutline(look.0.clone()), SelectionOutline));
    }
}
