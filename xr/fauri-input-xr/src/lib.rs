//! XR pointer backend. Turns OpenXR input into `fauri_input_core::Pointer`s - the app itself is
//! unchanged, it only ever sees `Interaction3d` messages:
//!
//! * **Controllers**: aim-pose ray, trigger = press.
//! * **Hand tracking, far**: ray from the hand, thumb-index pinch = press.
//! * **Near, hand or controller**: the index fingertip is a *poke* pointer that physically
//!   pushes buttons in and drags objects, and the pinch point (between the thumb and index
//!   tips; a controller's trigger) is a *pinch* pointer that takes hold of the interactable
//!   right next to it - a wire is pinched where it is, no ray needed.
//!
//! Far and near are switched automatically per hand, like the Meta Interaction SDK interactor
//! groups / the XRI `NearFarInteractor`: once the fingertip is within [`NEAR_ENTER`] of
//! anything interactive the ray of that hand goes away and only the fingertip acts; it comes
//! back beyond [`NEAR_EXIT`]. Whichever of the two is in the middle of a press keeps the hand
//! until it lets go. [`XrFarRays`] off: no far rays at all, only touch and pinch.
//!
//! Every length below is a real hand's, in metres; in the world it is that times
//! `fauri_input_core::ViewerScale`, which also scales the tracking root (`seat`): a world scaled
//! up by it is reached as a real one is.
//!
//! Each hand has exactly **one** active source at a time ([`ActiveSource`]): the controller
//! while the runtime reports it active, otherwise the tracked hand. The other source's
//! pointers are off.
//!
//! Hand trackers are created with `XR_EXT_hand_tracking_data_source` (when the runtime has
//! it) asking for both unobstructed and controller data, so a hand pose is reported while the
//! player holds the controllers too - the original's "controller driven hands: Natural".
//!
//! A tracked hand is steadied on the way (`steady`): small shaking is damped, and a hand not
//! seen well for a moment goes on as it went instead of jumping or vanishing.
//!
//! Only extensions any runtime may have (`XR_EXT_*`) are read here. A vendor's own are read
//! by a crate of its own, which writes into this crate's state in [`XrInputSystems::Device`]
//! (`fauri-input-xr-meta`: Meta's hand aim state).
//!
//! Nothing is drawn here. The sampled state is published as [`XrHands`] and the pointers are
//! tagged with [`XrPointer`]; `fauri-graphics-xr-hands` draws the hand, ray and cursor from those.
//!
//! The same state fills the device-neutral viewer layer of `fauri-input-core` (`viewer`: the
//! head, the eye cameras, both hands with their curls, [`ViewerKind::Headset`]) and seats the
//! player at `ViewerSeat` by moving the tracking root (`seat`). A hand the application says
//! holds a thing (`ViewerGrasps`) is drawn closed around it instead of as tracked (`grasp`). Bring-up: [`XrFakeHands`]
//! stands in for the hands. The face buttons are [`XrButtonsPlugin`], added by apps that use them.


use bevy::prelude::*;
use bevy_mod_openxr::{
    action_binding::OxrSendActionBindings, action_set_syncing::OxrActionSetSyncSet, session::OxrSession,
};
use bevy_mod_xr::{
    hands::SpawnHandTrackerCommandExecutor,
    session::{XrSessionCreated, session_available},
    spaces::XrSpaceSyncSet,
};
use bevy_mod_openxr::poll_events::OxrEventHandlerExt;
use fauri_input_core::{InteractSet, ViewerKind, ViewerSeat};

mod actions;
mod buttons;
pub mod curls;
mod fake;
pub mod grasp;
mod hand_state;
mod hand_trackers;
mod pointers;
mod sample;
mod steady;
pub mod seat;
pub mod skeleton;
pub mod viewer;

pub use crate::{
    pointers::XrFarRays,
    buttons::{FaceButton, MenuGesture, XrButtons, XrButtonsPlugin},
    fake::{FakeHand, XrFakeHands},
    hand_state::{ActiveSource, HANDS, HandState, Joint, XrHands, side_index},
    pointers::{Source, XrPointer},
    viewer::{XrViewer, XrViewerHand},
};
use crate::{
    actions::{ActionSetName, PointerActions, attach_and_spawn_spaces, create_actions, suggest_bindings, sync_actions},
    fake::apply_fake_hands,
    hand_trackers::use_data_source_hand_trackers,
    pointers::{spawn_pointers, update_pointers},
    sample::sample_devices,
    viewer::{spawn_viewer, sync_hands, sync_viewer, tag_view_cameras},
};

/// Fingertip sphere radius for poking (metres): `PokeInteractor._radius` of the original rig.
const FINGERTIP_RADIUS: f32 = 0.005;
/// Thumb tip to index tip distance that counts as a pinch / releases it (hysteresis).
const PINCH_ON: f32 = 0.018;
const PINCH_OFF: f32 = 0.032;
/// Trigger value that presses / releases.
const TRIGGER_ON: f32 = 0.6;
const TRIGGER_OFF: f32 = 0.35;
const RAY_LENGTH: f32 = 5.0;
/// How far from the pinch point a pinch takes hold of something.
pub const PINCH_REACH: f32 = 0.03;
/// Fingertip to the nearest interactable: closer than this the hand switches from its ray to
/// direct touch (tuned on the headset; the XRI near caster uses 0.1 m), and back beyond the second value.
pub const NEAR_ENTER: f32 = 0.20;
pub const NEAR_EXIT: f32 = 0.25;
/// Index tip to thumb (its last bone) distance mapped to a 0..1 pinch strength (open ..
/// closed), the stand-in for the runtime pinch strength the original reads.
const PINCH_STRENGTH_OPEN: f32 = 0.07;
const PINCH_STRENGTH_CLOSED: f32 = 0.015;
/// Hand ray: it runs from an estimated shoulder through the pinch point, which is far steadier
/// than anything derived from the wrist alone. Shoulder offset from the head (sideways, up).
const SHOULDER_OFFSET: Vec2 = Vec2::new(0.16, -0.22);

pub struct XrInputPlugin {
    /// Name of the OpenXR action set the controller actions live in (lowercase, unique per
    /// app); runtimes that let the user rebind controllers key the bindings by it.
    pub action_set: &'static str,
}

impl Default for XrInputPlugin {
    fn default() -> Self {
        Self { action_set: "pointers" }
    }
}

/// The two steps of `PreUpdate` input, both inside `InteractSet::Input`. A system placed
/// between them may replace the sampled [`XrHands`] (replays, bring-up poses; [`XrFakeHands`]
/// is applied there). The viewer's hands are filled after `Pointers`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum XrInputSystems {
    /// What one vendor's runtime says through its own extensions is read by a crate of that
    /// vendor's (`fauri-input-xr-meta`) and written into this crate's state ([`MenuGesture`]):
    /// before the buttons are sampled. Nothing of this crate runs in it.
    Device,
    /// Devices are read into [`XrHands`].
    Sample,
    /// [`XrHands`] drives the pointers.
    Pointers,
    /// `PostUpdate`: a hand that holds something gets the joints it is drawn with
    /// ([`HandState::shown`], `grasp`); the hand visuals draw after it.
    Shown,
}

impl Plugin for XrInputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<XrHands>()
            .init_resource::<XrFarRays>()
            .init_resource::<fauri_input_core::ViewerScale>()
            .init_resource::<XrFakeHands>()
            .init_resource::<ViewerSeat>()
            .init_resource::<seat::Reseat>()
            .insert_resource(ViewerKind::Headset)
            .insert_resource(ActionSetName(self.action_set))
            .add_oxr_event_handler(seat::on_event)
            .add_systems(Startup, (create_actions.run_if(session_available), spawn_pointers, spawn_viewer))
            // After bevy_mod_openxr installed its own hand tracker factory.
            .add_systems(
                PostStartup,
                use_data_source_hand_trackers.run_if(resource_exists::<SpawnHandTrackerCommandExecutor>),
            )
            .add_systems(OxrSendActionBindings, suggest_bindings.run_if(resource_exists::<PointerActions>))
            .add_systems(XrSessionCreated, attach_and_spawn_spaces.run_if(resource_exists::<PointerActions>))
            .add_systems(
                PreUpdate,
                (
                    sync_actions
                        .before(OxrActionSetSyncSet)
                        .run_if(resource_exists::<PointerActions>.and_then(resource_exists::<OxrSession>)),
                    (
                        (sample_devices, sync_viewer).chain().in_set(XrInputSystems::Sample),
                        apply_fake_hands,
                        update_pointers.in_set(XrInputSystems::Pointers),
                        sync_hands,
                    )
                        .chain()
                        .in_set(InteractSet::Input)
                        .after(XrSpaceSyncSet),
                    tag_view_cameras,
                ),
            )
            // After the game wrote its seat this frame, before the transforms propagate.
            .add_systems(PostUpdate, (seat::seat.before(TransformSystems::Propagate), grasp::show_grasps.in_set(XrInputSystems::Shown)));
    }
}
