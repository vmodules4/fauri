//! What only Meta's OpenXR runtime (Quest) says of tracked hands.
//!
//! `fauri-input-xr` reads hands through the extensions every runtime may have (`XR_EXT_*`) and
//! knows no vendor. What a vendor's runtime says on top of that is read here, in a crate of
//! its own, so that:
//!
//! * nothing of it is called on a runtime without the extension: every system here asks
//!   `OxrEnabledExtensions` first (the shell asks for the extension; `bevy_mod_openxr` drops
//!   what the runtime lacks), and without it the resources below keep their defaults;
//! * the rest of the engine goes on reading the device-neutral state: this crate writes into
//!   it ([`fauri_input_xr::MenuGesture`]) in [`XrInputSystems::Device`], before the hands and
//!   the buttons are sampled.
//!
//! Now: the aim state of `XR_FB_hand_tracking_aim` for both hands ([`MetaHands`], `aim`).
//! Its flags are what the runtime shows of its own hand UI: the system menu gesture (the left
//! palm turned up, a pinch), a system gesture in progress, the runtime's own pinch strengths.
//! Its `VALID` bit says the aim *pose* can be pointed with - it depends on how the hand is
//! turned - and is not a measure of how well the hand is tracked: nothing here feeds
//! `fauri-input-xr`'s steadying of hands (`steady`), which judges frames by the joints alone.
//!
//! Where more of Meta's hand extensions belong when they are needed: poses as captured, not
//! predicted (`XR_META_hand_tracking_unextrapolated_poses`), the tracking rate hint
//! (`XR_META_hand_tracking_frequency_hint`), hands kept out of the cameras' sight by body
//! tracking (`XR_META_hand_tracking_wide_motion_mode`).

use bevy::prelude::*;
use bevy_mod_openxr::action_set_syncing::OxrActionSetSyncSet;
use fauri_input_core::InteractSet;
use fauri_input_xr::XrInputSystems;

mod aim;

pub use aim::{MetaHandAim, MetaHands};

/// Reads Meta's hand extensions where the runtime has them. Needs `fauri_input_xr::XrInputPlugin`.
pub struct MetaHandsPlugin;

impl Plugin for MetaHandsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MetaHands>().add_systems(
            PreUpdate,
            aim::read_aim.after(OxrActionSetSyncSet).in_set(XrInputSystems::Device).in_set(InteractSet::Input),
        );
    }
}
