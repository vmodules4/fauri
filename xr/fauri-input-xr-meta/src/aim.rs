//! The aim state of a tracked hand, as Meta's runtime reports it: the
//! `XrHandTrackingAimStateFB` chained to `xrLocateHandJointsEXT` (`XR_FB_hand_tracking_aim`,
//! asked for by the shell). Hands-only apps on Quest get no `menu/click` action for the system
//! menu gesture; `XR_HAND_TRACKING_AIM_MENU_PRESSED_BIT_FB` of the left hand's aim state is
//! where the runtime puts it, and it becomes [`MenuGesture`]. Without the extension (PC
//! runtimes, say) nothing is located here and the gesture stays off: only the action counts.

use bevy::prelude::*;
use bevy_mod_openxr::{
    exts::OxrEnabledExtensions, features::handtracking::OxrHandTracker, resources::OxrFrameState, session::OxrSession,
    spaces::OxrSpaceExt,
};
use bevy_mod_xr::{hands::RightHand, spaces::XrPrimaryReferenceSpace};
use fauri_input_xr::MenuGesture;
use openxr::sys::HandTrackingAimFlagsFB as Flags;

/// One hand's aim state this frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MetaHandAim {
    /// The aim pose can be pointed with (`VALID`): how the hand is turned, not how well it is
    /// tracked.
    pub aim_valid: bool,
    /// The runtime's own gesture is in progress (the palm turned to the face): an application
    /// should take nothing the hand does then for its own.
    pub system_gesture: bool,
    /// The system menu gesture is held (the left hand only).
    pub menu: bool,
    /// The runtime's pinch strengths, index to little finger, 0 to 1.
    pub pinch: [f32; 4],
}

/// Both hands' aim states (left, right); `None`: the hand is not tracked, or the runtime has
/// no `XR_FB_hand_tracking_aim`.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq)]
pub struct MetaHands {
    pub sides: [Option<MetaHandAim>; 2],
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn read_aim(
    exts: Option<Res<OxrEnabledExtensions>>,
    session: Option<Res<OxrSession>>,
    frame: Option<Res<OxrFrameState>>,
    space: Option<Res<XrPrimaryReferenceSpace>>,
    trackers: Query<(&OxrHandTracker, Has<RightHand>)>,
    mut hands: ResMut<MetaHands>,
    gesture: Option<ResMut<MenuGesture>>,
    mut logged: Local<bool>,
) {
    let enabled = exts.is_some_and(|exts| exts.0.raw().fb_hand_tracking_aim);
    if !*logged && session.is_some() {
        *logged = true;
        info!("meta hands: XR_FB_hand_tracking_aim {}", if enabled { "enabled (hand menu gesture)" } else { "not available" });
    }
    let mut sides = [None, None];
    if let (true, Some(session), Some(frame), Some(space)) = (enabled, session, frame, space) {
        for (tracker, right) in &trackers {
            sides[usize::from(right)] = aim(&session, tracker, space.0.0.as_raw_openxr_space(), frame.0.predicted_display_time);
        }
    }
    hands.set_if_neq(MetaHands { sides });
    if let Some(mut gesture) = gesture {
        gesture.set_if_neq(MenuGesture(sides[0].is_some_and(|left| left.menu)));
    }
}

/// Locates the hand only for its aim state; the joints are bevy_mod_openxr's business.
fn aim(session: &OxrSession, tracker: &OxrHandTracker, base: openxr::sys::Space, time: openxr::Time) -> Option<MetaHandAim> {
    let fp = session.instance().exts().ext_hand_tracking.as_ref()?;
    let mut aim = openxr::sys::HandTrackingAimStateFB {
        ty: openxr::sys::HandTrackingAimStateFB::TYPE,
        next: std::ptr::null_mut(),
        status: Flags::EMPTY,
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
    (result.into_raw() >= 0 && locations.is_active.into()).then(|| MetaHandAim {
        aim_valid: aim.status.contains(Flags::VALID),
        system_gesture: aim.status.contains(Flags::SYSTEM_GESTURE),
        menu: aim.status.contains(Flags::MENU_PRESSED),
        pinch: [aim.pinch_strength_index, aim.pinch_strength_middle, aim.pinch_strength_ring, aim.pinch_strength_little],
    })
}
