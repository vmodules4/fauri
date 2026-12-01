//! Flat-screen pointer backend: the mouse cursor and touch-screen fingers become camera-ray
//! [`Pointer`]s. This is the whole "2D control scheme" - the app itself stays 3D and only
//! sees `eng-input-core` messages.
//!
//! [`seated`]: the seated look mode (mouse look with a locked cursor, pointing with the centre
//! of the screen, a focus pose held with the right button), added by [`SeatedLookPlugin`].

pub mod seated;

use bevy::{input::touch::Touches, prelude::*, window::PrimaryWindow};
use eng_input_core::{InteractSet, Pointer, PointerDevice};

pub use seated::{FocusPose, LookAngles, LookLimits, SeatedInput, SeatedLook, SeatedLookPlugin};

/// Marks the camera whose viewport the mouse / touches are projected through.
#[derive(Component, Default)]
pub struct PointerCamera;

pub struct DesktopInputPlugin;

impl Plugin for DesktopInputPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_mouse_pointer).add_systems(
            PreUpdate,
            (update_mouse_pointer.in_set(MouseSystems), update_touch_pointers).in_set(InteractSet::Input),
        );
    }
}

/// Where the mouse pointer is updated (the seated mode runs before it).
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MouseSystems;

#[derive(Component)]
struct MousePointer;

#[derive(Component)]
struct TouchPointer {
    id: u64,
    /// Where the finger last was: a tap can end before the pointer has seen it down.
    position: Vec2,
    /// The finger is up and the press has been reported; next frame the pointer goes away.
    done: bool,
}

fn spawn_mouse_pointer(mut commands: Commands) {
    commands.spawn((MousePointer, Pointer::ray(PointerDevice::Mouse)));
}

fn update_mouse_pointer(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform, Has<SeatedLook>), With<PointerCamera>>,
    seated: Option<Res<SeatedInput>>,
    buttons: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    mut pointer: Single<&mut Pointer, With<MousePointer>>,
) {
    let (camera, camera_transform, seated_camera) = *camera;
    // While a finger is on the screen the OS may synthesise mouse events; let touch own input.
    let touching = touches.iter().next().is_some();
    if seated_camera && seated.as_ref().is_some_and(|seated| seated.engaged()) {
        // The seated mode points with the centre of the screen.
        pointer.ray = seated::centre_ray(camera, camera_transform);
        pointer.pressed = buttons.pressed(MouseButton::Left) && window.focused && seated.is_some_and(|seated| seated.mouse);
        return;
    }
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
    mut pointers: Query<(Entity, &mut TouchPointer, &mut Pointer)>,
) {
    let (camera, camera_transform) = *camera;
    let ray_of = |position: Vec2| camera.viewport_to_world(camera_transform, position).ok();

    for touch in touches.iter_just_pressed() {
        let mut pointer = Pointer::ray(PointerDevice::Touch(touch.id()));
        // First frame: hover only, so the interactable gets Enter before Down.
        pointer.ray = ray_of(touch.position());
        commands.spawn((TouchPointer { id: touch.id(), position: touch.position(), done: false }, pointer));
    }

    for (entity, mut touch_pointer, mut pointer) in &mut pointers {
        if let Some(touch) = touches.get_pressed(touch_pointer.id) {
            touch_pointer.position = touch.position();
            pointer.ray = ray_of(touch.position());
            pointer.pressed = true;
        } else if touch_pointer.done {
            commands.entity(entity).despawn();
        } else if pointer.pressed {
            // One frame released (delivers Up / Click), then the pointer goes away.
            pointer.pressed = false;
            touch_pointer.done = true;
        } else {
            // A quick tap: the finger was lifted before the pointer ever reported it down (an
            // `adb shell input tap`, or a real tap at a low frame rate). Report the press now,
            // the release next frame.
            pointer.ray = ray_of(touch_pointer.position);
            pointer.pressed = true;
        }
    }
}
