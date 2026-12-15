//! Device-agnostic 3D interaction.
//!
//! Everything interactive in an app (menu buttons, a game board, in-world controls) is a 3D
//! [`Interactable`]. Input devices never talk to gameplay directly: each device backend only
//! spawns and updates [`Pointer`] entities:
//!
//! * desktop mouse / touch screen -> a camera ray pointer (`fauri-input-desktop`)
//! * XR controller                -> an aim-pose ray pointer, trigger = press (`fauri-input-xr`)
//! * XR hand, far                 -> an aim ray pointer, pinch = press (`fauri-input-xr`)
//! * XR hand / controller, near   -> an index-fingertip *poke* pointer (`fauri-input-xr`)
//!
//! A poke pointer works the way the Meta Interaction SDK `PokeInteractor` does: it hovers a
//! surface it is in front of, touches it when the fingertip reaches the front face, pushes it
//! in up to the interactable's [`Interactable::poke_travel`] (buttons visibly sink under the
//! finger) and selects at the bottom of that travel. It also reports how close it is to
//! anything interactive ([`PointerState::proximity`]), so that a backend can switch between
//! far (ray) and near (poke) input by itself.
//!
//! This crate turns pointers + interactables into [`Interaction3d`] messages (enter / leave /
//! down / drag / up / click). Gameplay and UI only ever read those messages, so adding a new
//! platform means writing a new pointer backend and nothing else. On a [`Swipeable`] surface
//! fingertips also swipe ([`Swipe3d`]) and tap ([`Tap3d`], told apart from swipes): `swipe`.
//! A [`Grabbable`] one is taken, carried and thrown ([`Grab3d`], [`Release3d`]): `grab`.
//! When a tracked hand closes on a thing and when it opens again is [`Clutch`]'s to say: `clutch`.
//! What a hand holds is shown closed around it by the backend ([`ViewerGrasps`]): `grasp`.
//!
//! The same backends fill the [`Viewer`] layer (`viewer`): the local player's head, view cameras,
//! hands and seat, so that applications never read a device directly; [`PanelPlacement`] says
//! whether panels fit a flat screen or stand in the world.

mod clutch;
mod grab;
mod grasp;
mod hit;
mod interactable;
mod look;
mod message;
mod placement;
mod pointer;
mod process;
mod swipe;
mod viewer;

use bevy::prelude::*;

pub use clutch::{Clutch, Hold};
pub use grab::{Grab3d, GrabSettings, Grabbable, Grabs, Motion, Release3d};
pub use grasp::{GraspShape, HandGrasp, ViewerGrasps};
pub use interactable::{InteractState, Interactable};
pub use look::{LookAngles, LookLimits};
pub use message::{Interaction3d, Phase};
pub use placement::PanelPlacement;
pub use pointer::{Handedness, Pointer, PointerDevice, PointerHit, PointerMode, PointerState, PokeContact};
pub use swipe::{Swipe3d, SwipeSettings, Swipeable, Swipes, Tap3d, Track};
pub use viewer::{SeatAt, ViewCamera, Viewer, ViewerHand, ViewerKind, ViewerScale, ViewerSeat};

/// System ordering for a frame of interaction, all in `PreUpdate`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InteractSet {
    /// Device backends write [`Pointer::ray`] / [`Pointer::pressed`] here.
    Input,
    /// This crate resolves hits and writes [`Interaction3d`] messages.
    Process,
    /// This crate reads those into gestures: [`Swipe3d`], [`Tap3d`], [`Grab3d`], [`Release3d`].
    Gestures,
}

pub struct InteractPlugin;

impl Plugin for InteractPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<Interactable>()
            .register_type::<Grabbable>()
            .init_resource::<GrabSettings>()
            .init_resource::<Grabs>()
            .init_resource::<ViewerGrasps>()
            .add_message::<Grab3d>()
            .add_message::<Release3d>()
            .init_resource::<ViewerScale>()
            .init_resource::<SwipeSettings>()
            .init_resource::<Swipes>()
            .add_message::<Interaction3d>()
            .add_message::<Swipe3d>()
            .add_message::<Tap3d>()
            .configure_sets(PreUpdate, (InteractSet::Input, InteractSet::Process, InteractSet::Gestures).chain())
            .add_systems(PreUpdate, (process::process_pointers.in_set(InteractSet::Process), (swipe::swipes, grab::grabs).in_set(InteractSet::Gestures)));
    }
}
