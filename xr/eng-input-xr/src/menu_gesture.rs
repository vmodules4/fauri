//! The system menu gesture of a tracked left hand, as Meta's runtime reports it:
//! `XR_HAND_TRACKING_AIM_MENU_PRESSED_BIT_FB` in the `XrHandTrackingAimStateFB` chained to
//! `xrLocateHandJointsEXT` (`XR_FB_hand_tracking_aim`, asked for by the shell). Hands-only
//! apps on Quest get no `menu/click` action for it; the aim state is where the runtime puts it.
//! Without the extension (PC runtimes, say) the gesture stays off and only the action counts.

use bevy::prelude::*;
use bevy_mod_openxr::{
    exts::OxrEnabledExtensions, features::handtracking::OxrHandTracker, resources::OxrFrameState, session::OxrSession,
    spaces::OxrSpaceExt,
};
use bevy_mod_xr::{hands::LeftHand, spaces::XrPrimaryReferenceSpace};

/// The left hand's menu gesture is held (read by `buttons`).
#[derive(Resource, Default, PartialEq)]
pub(crate) struct MenuGesture(pub(crate) bool);

#[allow(clippy::too_many_arguments)]
pub(crate) fn read_menu_gesture(
    exts: Option<Res<OxrEnabledExtensions>>,
    session: Option<Res<OxrSession>>,
    frame: Option<Res<OxrFrameState>>,
    space: Option<Res<XrPrimaryReferenceSpace>>,
    trackers: Query<&OxrHandTracker, With<LeftHand>>,
    mut gesture: ResMut<MenuGesture>,
    mut logged: Local<bool>,
) {
    let enabled = exts.is_some_and(|exts| exts.0.raw().fb_hand_tracking_aim);
    if !*logged && session.is_some() {
        *logged = true;
        info!("menu button: XR_FB_hand_tracking_aim {}", if enabled { "enabled (hand menu gesture)" } else { "not available" });
    }
    let pressed = match (enabled, session, frame, space, trackers.single()) {
        (true, Some(session), Some(frame), Some(space), Ok(tracker)) => {
            menu_pressed(&session, tracker, space.0.0.as_raw_openxr_space(), frame.0.predicted_display_time)
        }
        _ => false,
    };
    gesture.set_if_neq(MenuGesture(pressed));
}

/// Locates the hand only for its aim state; the joints are bevy_mod_openxr's business.
fn menu_pressed(session: &OxrSession, tracker: &OxrHandTracker, base: openxr::sys::Space, time: openxr::Time) -> bool {
    let Some(fp) = session.instance().exts().ext_hand_tracking.as_ref() else { return false };
    let mut aim = openxr::sys::HandTrackingAimStateFB {
        ty: openxr::sys::HandTrackingAimStateFB::TYPE,
        next: std::ptr::null_mut(),
        status: openxr::sys::HandTrackingAimFlagsFB::EMPTY,
        aim_pose: openxr::Posef::IDENTITY,
        pinch_strength_index: 0.0,
        pinch_strength_middle: 0.0,
        pinch_strength_ring: 0.0,
        pinch_strength_little: 0.0,
    };
    let mut joints = [openxr::sys::HandJointLocationEXT {
        location_flags: openxr::SpaceLocationFlags::EMPTY,
        pose: openxr::Posef::IDENTITY,
        radius: 0.0,
    }; openxr::HAND_JOINT_COUNT];
    let info = openxr::sys::HandJointsLocateInfoEXT { ty: openxr::sys::HandJointsLocateInfoEXT::TYPE, next: std::ptr::null(), base_space: base, time };
    let mut locations = openxr::sys::HandJointLocationsEXT {
        ty: openxr::sys::HandJointLocationsEXT::TYPE,
        next: (&raw mut aim).cast(),
        is_active: false.into(),
        joint_count: joints.len() as u32,
        joint_locations: joints.as_mut_ptr(),
    };
    // SAFETY: the tracker and the space belong to this session; `aim` and `joints` outlive the
    // call that writes them.
    let result = unsafe { (fp.locate_hand_joints)(tracker.0.as_raw(), &info, &mut locations) };
    result.into_raw() >= 0 && locations.is_active.into() && aim.status.contains(openxr::sys::HandTrackingAimFlagsFB::MENU_PRESSED)
}
