//! The seated look mode of a flat screen: the player sits somewhere and looks around with the
//! mouse, the cursor locked and hidden, and points with the centre of the screen.
//!
//! * A camera with [`SeatedLook`] is placed at its seat every frame and turned by the mouse
//!   within [`LookLimits`] around the seat's forward direction (its -Z).
//! * Holding the right button (or [`SeatedLook::hold`]) moves the camera to the
//!   [`SeatedLook::focus`] pose, if there is one, where it turns within that pose's limits; with
//!   no focus pose it only narrows the field of view to [`SeatedLook::zoom_fov_degrees`], if set.
//!   Letting go returns to the seat, where the view was.
//! * While the mode is engaged the mouse pointer's ray goes through the centre of the screen,
//!   so everything still reaches the application as `fauri-input-core` pointers and
//!   `Interaction3d` messages; the left button presses.
//! * Esc lets the cursor go and takes it again ([`SeatedInput::released`]). The application
//!   turns the mode off where it needs a free cursor ([`SeatedInput::active`]), and runs
//!   scripted sessions without the real mouse ([`SeatedInput::mouse`]).
//!
//! * [`ViewerSeat`](fauri_input_core::ViewerSeat) seats the pointer camera: a new seated look at
//!   the seat, turned toward its `look_at` (`viewer`); the application keeps tuning it (focus
//!   pose, limits, field of view) on the `SeatedLook` itself.
//!
//! Head-mounted displays need none of this: their pointers move by themselves.

mod viewer;

use bevy::{
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};

use fauri_input_core::{LookAngles, LookLimits};

/// A pose to look from while the focus is held, its field of view and how far the view may
/// turn there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FocusPose {
    /// Looks along its -Z.
    pub pose: Transform,
    pub fov_degrees: f32,
    pub limits: LookLimits,
}

/// A camera that sits and looks around (see the module docs). The application sets the seat,
/// the focus pose and may set the angles (to look at something); the system writes the
/// camera's `Transform` and field of view and [`SeatedLook::focused`].
#[derive(Component, Clone, Debug)]
#[require(Transform)]
pub struct SeatedLook {
    /// The eyes: position, and the forward frame the angles are measured in.
    pub seat: Transform,
    pub limits: LookLimits,
    pub degrees_per_pixel: f32,
    pub fov_degrees: f32,
    /// The field of view while the focus is held and there is no focus pose (`None`: holding
    /// does nothing then).
    pub zoom_fov_degrees: Option<f32>,
    pub focus: Option<FocusPose>,
    /// The view at the seat.
    pub angles: LookAngles,
    /// The view at the focus pose (reset to straight ahead each time the focus starts).
    pub focus_angles: LookAngles,
    /// Holds the focus as the right button does (scripts, other bindings).
    pub hold: bool,
    /// Written by the system: the camera is at the focus pose this frame.
    pub focused: bool,
}

impl SeatedLook {
    /// A seat with the usual settings: 0.16 degrees per pixel, 120 / 60 degrees each way,
    /// field of view 70, zoom 35.
    pub fn new(seat: Transform) -> Self {
        Self {
            seat,
            limits: LookLimits::SEATED,
            degrees_per_pixel: 0.16,
            fov_degrees: 70.0,
            zoom_fov_degrees: Some(35.0),
            focus: None,
            angles: LookAngles::default(),
            focus_angles: LookAngles::default(),
            hold: false,
            focused: false,
        }
    }

    /// Turns the seated view toward a world point (within the limits).
    pub fn look_at(&mut self, point: Vec3) {
        let local = self.seat.rotation.inverse() * (point - self.seat.translation);
        self.angles = LookAngles::toward(local).clamped(self.limits);
    }

    /// Turns the focused view toward a world point (within the focus limits).
    pub fn focus_look_at(&mut self, point: Vec3) {
        let Some(focus) = self.focus else { return };
        let local = focus.pose.rotation.inverse() * (point - focus.pose.translation);
        self.focus_angles = LookAngles::toward(local).clamped(focus.limits);
    }

    /// Where the camera is and its field of view, for the current angles and focus state.
    pub fn view(&self) -> (Transform, f32) {
        match (self.focused, self.focus) {
            (true, Some(focus)) => {
                let rotation = focus.pose.rotation * self.focus_angles.rotation();
                (Transform::from_translation(focus.pose.translation).with_rotation(rotation), focus.fov_degrees)
            }
            _ => {
                let rotation = self.seat.rotation * self.angles.rotation();
                (Transform::from_translation(self.seat.translation).with_rotation(rotation), self.fov_degrees)
            }
        }
    }
}

/// Whether the seated mode is engaged.
#[derive(Resource, Clone, Copy, Debug)]
pub struct SeatedInput {
    /// The application wants it (false: a free cursor, as over a result panel).
    pub active: bool,
    /// The player let the cursor go with Esc.
    pub released: bool,
    /// Esc lets the cursor go and takes it back (`released`); off for an application whose Esc
    /// opens a menu of its own (it frees the cursor with `active`).
    pub escape: bool,
    /// Read the real mouse and lock its cursor; off for scripted runs (several windows on one
    /// desktop must not fight over the cursor).
    pub mouse: bool,
}

impl Default for SeatedInput {
    fn default() -> Self {
        Self { active: true, released: false, escape: true, mouse: true }
    }
}

impl SeatedInput {
    pub fn engaged(&self) -> bool {
        self.active && !self.released
    }
}

pub struct SeatedLookPlugin;

impl Plugin for SeatedLookPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SeatedInput>()
            .init_resource::<fauri_input_core::ViewerSeat>()
            .add_systems(Startup, viewer::spawn_hand)
            .add_systems(
                PreUpdate,
                (viewer::seat, toggle_release, look, viewer::point, grab_cursor)
                    .chain()
                    .in_set(fauri_input_core::InteractSet::Input)
                    .before(crate::MouseSystems),
            );
    }
}

fn toggle_release(keys: Res<ButtonInput<KeyCode>>, mut input: ResMut<SeatedInput>, cameras: Query<(), With<SeatedLook>>) {
    if input.escape && input.active && !cameras.is_empty() && keys.just_pressed(KeyCode::Escape) {
        input.released = !input.released;
    }
}

fn look(
    input: Res<SeatedInput>,
    motion: Res<AccumulatedMouseMotion>,
    buttons: Res<ButtonInput<MouseButton>>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    mut cameras: Query<(&mut SeatedLook, &mut Transform, &mut Projection)>,
) {
    let focused_window = window.is_some_and(|window| window.focused);
    let mouse = input.mouse && focused_window;
    let pixels = if input.engaged() && mouse { motion.delta } else { Vec2::ZERO };
    for (mut look, mut transform, mut projection) in &mut cameras {
        let held = input.engaged() && (look.hold || (mouse && buttons.pressed(MouseButton::Right)));
        let focused = held && look.focus.is_some();
        if focused && !look.focused {
            look.focus_angles = LookAngles::default();
        }
        look.focused = focused;
        let (step, limits) = (look.degrees_per_pixel, look.limits);
        if let Some(focus) = look.focus.filter(|_| focused) {
            look.focus_angles = look.focus_angles.turned(pixels, step, focus.limits);
        } else {
            look.angles = look.angles.turned(pixels, step, limits);
        }
        let (pose, mut fov) = look.view();
        if held && !focused && let Some(zoom) = look.zoom_fov_degrees {
            fov = zoom;
        }
        transform.set_if_neq(pose);
        if let Projection::Perspective(perspective) = projection.as_mut()
            && (perspective.fov - fov.to_radians()).abs() > 1e-6
        {
            perspective.fov = fov.to_radians();
        }
    }
}

/// Locks and hides the cursor while the mode is engaged with the real mouse; again after the
/// window comes back into focus (the system lets the grab go on the way out).
fn grab_cursor(
    input: Res<SeatedInput>,
    cameras: Query<(), With<SeatedLook>>,
    window: Option<Single<(&Window, &mut CursorOptions), With<PrimaryWindow>>>,
    mut was_focused: Local<bool>,
) {
    let Some(window) = window else { return };
    let (window, mut cursor) = window.into_inner();
    let grab = input.engaged() && input.mouse && !cameras.is_empty();
    let (mode, visible) = if grab { (CursorGrabMode::Locked, false) } else { (CursorGrabMode::None, true) };
    let regained = window.focused && !*was_focused;
    *was_focused = window.focused;
    if cursor.grab_mode != mode || cursor.visible != visible || (grab && regained) {
        cursor.grab_mode = mode;
        cursor.visible = visible;
    }
}

/// The ray through the centre of the camera's viewport.
pub(crate) fn centre_ray(camera: &Camera, transform: &GlobalTransform) -> Option<Ray3d> {
    let size = camera.logical_viewport_size()?;
    camera.viewport_to_world(transform, size * 0.5).ok()
}
