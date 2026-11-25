//! Flat-screen pointer backend: the mouse cursor and touch-screen fingers become camera-ray
//! [`Pointer`]s. This is the whole "2D control scheme" - the game itself stays 3D and only
//! sees `eng-input-core` messages.

use bevy::{input::touch::Touches, prelude::*, window::PrimaryWindow};
use eng_input_core::{InteractSet, Pointer, PointerDevice};

/// Marks the camera whose viewport the mouse / touches are projected through.
#[derive(Component, Default)]
pub struct PointerCamera;

pub struct DesktopInputPlugin;

impl Plugin for DesktopInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_mouse_pointer).add_systems(
            PreUpdate,
            (update_mouse_pointer, update_touch_pointers).in_set(InteractSet::Input),
        );
    }
}

#[derive(Component)]
struct MousePointer;

#[derive(Component)]
struct TouchPointer(u64);

fn spawn_mouse_pointer(mut commands: Commands) {
    commands.spawn((MousePointer, Pointer::ray(PointerDevice::Mouse)));
}

fn update_mouse_pointer(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<PointerCamera>>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut pointer: Single<&mut Pointer, With<MousePointer>>,
) {
    let (camera, camera_transform) = *camera;
    // While a finger is on the screen the OS may synthesise mouse events; let touch own input.
    let touching = touches.iter().next().is_some();
    pointer.ray = window
        .cursor_position()
        .filter(|_| !touching)
        .and_then(|cursor| camera.viewport_to_world(camera_transform, cursor).ok());
    pointer.pressed = buttons.pressed(MouseButton::Left) && !touching;
}

fn update_touch_pointers(
    mut commands: Commands,
    camera: Single<(&Camera, &GlobalTransform), With<PointerCamera>>,
    touches: Res<Touches>,
    mut pointers: Query<(Entity, &TouchPointer, &mut Pointer)>,
) {
    let (camera, camera_transform) = *camera;
    let ray_of = |position: Vec2| camera.viewport_to_world(camera_transform, position).ok();

    for touch in touches.iter_just_pressed() {
        let mut pointer = Pointer::ray(PointerDevice::Touch(touch.id()));
        // First frame: hover only, so the interactable gets Enter before Down.
        pointer.ray = ray_of(touch.position());
        commands.spawn((TouchPointer(touch.id()), pointer));
    }

    for (entity, touch_pointer, mut pointer) in &mut pointers {
        match touches.get_pressed(touch_pointer.0) {
            Some(touch) => {
                pointer.ray = ray_of(touch.position());
                pointer.pressed = true;
            }
            None if pointer.pressed => {
                // One frame released (delivers Up / Click), then the pointer goes away.
                pointer.pressed = false;
            }
            None => commands.entity(entity).despawn(),
        }
    }
}
