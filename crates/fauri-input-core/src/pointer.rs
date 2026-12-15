//! Pointers: the device-agnostic description of an input device and its resolved state.

use bevy::prelude::*;

/// Which physical device drives a pointer. Purely informational for gameplay (e.g. to pick
/// haptics or a cursor visual); the interaction logic only looks at [`PointerMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerDevice {
    Mouse,
    Touch(u64),
    XrController(Handedness),
    XrHandRay(Handedness),
    XrHandPoke(Handedness),
    /// The pinch point of a hand (or the hand holding a controller) next to something.
    XrHandPinch(Handedness),
    /// Scripted input (tests, autoplay, replays).
    Virtual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handedness {
    Left,
    Right,
}

/// How a pointer selects things.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerMode {
    /// Points along a ray; a button / trigger / pinch ([`Pointer::pressed`]) presses.
    Ray { max_distance: f32 },
    /// Physically touches surfaces with a small sphere (fingertip). Pushing through the front
    /// face of an interactable presses it; [`Pointer::pressed`] is ignored.
    Poke { radius: f32 },
    /// Takes hold of what is next to the ray's origin (a pinch point): the nearest enabled
    /// interactable within `radius` of it, the smallest of those it is inside; a pinch, a
    /// trigger or a grip ([`Pointer::pressed`]) presses, as on a ray. The ray's direction is
    /// not used.
    Pinch { radius: f32 },
}

/// A pointing device in world space. Backends update `ray` and `pressed` every frame in
/// [`InteractSet::Input`](crate::InteractSet::Input).
#[derive(Component, Debug, Clone)]
#[require(PointerState)]
pub struct Pointer {
    pub device: PointerDevice,
    pub mode: PointerMode,
    /// World-space ray (for poke pointers: fingertip position + finger direction).
    /// `None` while the device is not tracked / the cursor is outside the window.
    pub ray: Option<Ray3d>,
    pub pressed: bool,
}

impl Pointer {
    pub fn ray(device: PointerDevice) -> Self {
        Self {
            device,
            mode: PointerMode::Ray { max_distance: 100.0 },
            ray: None,
            pressed: false,
        }
    }

    pub fn pinch(device: PointerDevice, radius: f32) -> Self {
        Self { device, mode: PointerMode::Pinch { radius }, ray: None, pressed: false }
    }

    pub fn poke(device: PointerDevice, radius: f32) -> Self {
        Self {
            device,
            mode: PointerMode::Poke { radius },
            ray: None,
            pressed: false,
        }
    }
}

/// Resolved per-frame pointer state; useful for drawing cursors / laser beams.
#[derive(Component, Debug, Clone, Default)]
pub struct PointerState {
    pub hover: Option<PointerHit>,
    /// The interactable that received `Down` and owns the pointer until `Up`.
    pub captured: Option<Entity>,
    /// Poke only: distance (metres) from the fingertip to the nearest enabled interactable,
    /// wherever it is. `None` for ray pointers and untracked fingertips.
    pub proximity: Option<f32>,
    /// Poke only: the fingertip is on (or pushed into) the hovered surface.
    pub contact: Option<PokeContact>,
    pub(crate) down: bool,
    /// Poke only: the surface the fingertip approached from the front (so a press can only
    /// start by pushing in from the front, never by coming through from behind or by sliding
    /// over from a neighbouring surface while pushed in).
    pub(crate) armed: Option<Entity>,
}

/// A fingertip touching a surface.
#[derive(Debug, Clone, Copy)]
pub struct PokeContact {
    pub entity: Entity,
    /// World-space direction out of the front face.
    pub normal: Vec3,
    /// How far the fingertip has gone past the resting front face (metres, >= 0).
    pub depth: f32,
    /// How far the surface gives way (metres): [`Interactable::poke_travel`](crate::Interactable::poke_travel) in world units.
    pub travel: f32,
}

impl PokeContact {
    /// How far the finger is past the bottom of the travel - a hand visual shifted back by
    /// this much along [`Self::normal`] rests on the surface instead of going through it.
    pub fn overshoot(&self) -> f32 {
        (self.depth - self.travel).max(0.0)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PointerHit {
    pub entity: Entity,
    pub world: Vec3,
    /// Hit point in the interactable's local space.
    pub local: Vec3,
    pub distance: f32,
}
