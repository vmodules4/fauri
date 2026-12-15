//! Hand trackers that also report the hand holding a controller
//! (`XR_EXT_hand_tracking_data_source`).

use bevy::prelude::*;
use bevy_mod_openxr::{exts::OxrEnabledExtensions, features::handtracking::OxrHandTracker, session::OxrSession};
use bevy_mod_xr::hands::{HandSide, SpawnHandTrackerCommandExecutor};

pub(crate) fn use_data_source_hand_trackers(mut commands: Commands) {
    commands.insert_resource(SpawnHandTrackerCommandExecutor(spawn_hand_tracker));
}

/// Replacement for the bevy_mod_openxr hand tracker factory: the same tracker, but asking for
/// controller-driven hand data as well when `XR_EXT_hand_tracking_data_source` is enabled.
fn spawn_hand_tracker(world: &mut World, tracker: Entity, side: HandSide) {
    let hand = match side {
        HandSide::Left => openxr::HandEXT::LEFT,
        HandSide::Right => openxr::HandEXT::RIGHT,
    };
    let with_sources = world
        .get_resource::<OxrEnabledExtensions>()
        .is_some_and(|exts| exts.0.raw().ext_hand_tracking_data_source);
    let Some(session) = world.get_resource::<OxrSession>() else {
        error!("no OpenXR session while creating a hand tracker");
        return;
    };
    let created =
        if with_sources { create_tracker_with_sources(session, hand) } else { session.create_hand_tracker(hand) };
    match created {
        Ok(created) => {
            if with_sources {
                info!("hand tracker {side:?}: unobstructed + controller data");
            }
            world.entity_mut(tracker).insert(OxrHandTracker(created));
        }
        Err(error) => warn!("could not create the {side:?} hand tracker: {error}"),
    }
}

fn create_tracker_with_sources(session: &OxrSession, hand: openxr::HandEXT) -> openxr::Result<openxr::HandTracker> {
    let Some(fp) = session.instance().exts().ext_hand_tracking.as_ref() else {
        return Err(openxr::sys::Result::ERROR_EXTENSION_NOT_PRESENT);
    };
    let mut sources =
        [openxr::sys::HandTrackingDataSourceEXT::UNOBSTRUCTED, openxr::sys::HandTrackingDataSourceEXT::CONTROLLER];
    let source_info = openxr::sys::HandTrackingDataSourceInfoEXT {
        ty: openxr::sys::HandTrackingDataSourceInfoEXT::TYPE,
        next: std::ptr::null(),
        requested_data_source_count: sources.len() as u32,
        requested_data_sources: sources.as_mut_ptr(),
    };
    let info = openxr::sys::HandTrackerCreateInfoEXT {
        ty: openxr::sys::HandTrackerCreateInfoEXT::TYPE,
        next: (&raw const source_info).cast(),
        hand,
        hand_joint_set: openxr::sys::HandJointSetEXT::DEFAULT,
    };
    let mut handle = <openxr::sys::HandTrackerEXT as openxr::sys::Handle>::NULL;
    // SAFETY: valid session handle; `info` and the struct chained to it outlive the call.
    let result = unsafe { (fp.create_hand_tracker)(session.as_raw(), &info, &mut handle) };
    if result.into_raw() < 0 {
        return Err(result);
    }
    // SAFETY: the handle was just created for this session.
    Ok(unsafe { openxr::HandTracker::from_raw(session, handle) })
}
