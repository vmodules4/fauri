//! The OpenXR action set of the controllers: aim pose, select (the trigger) and grip (the
//! squeeze under the middle finger) per hand, their bindings and the aim spaces.

use bevy::prelude::*;
use bevy_mod_openxr::{
    action_binding::OxrSuggestActionBinding, action_set_attaching::OxrAttachActionSet,
    action_set_syncing::OxrSyncActionSet, resources::OxrInstance, session::OxrSession,
};
use bevy_mod_xr::spaces::XrSpace;
use fauri_input_core::Handedness;
use openxr::Posef;

use crate::hand_state::HANDS;

/// [`crate::XrInputPlugin::action_set`].
#[derive(Resource)]
pub(crate) struct ActionSetName(pub(crate) &'static str);

#[derive(Resource)]
pub(crate) struct PointerActions {
    pub(crate) set: openxr::ActionSet,
    pub(crate) aim: [openxr::Action<Posef>; 2],
    pub(crate) select: [openxr::Action<f32>; 2],
    pub(crate) grip: [openxr::Action<f32>; 2],
}

/// Entity tracking a controller's aim pose.
#[derive(Component)]
pub(crate) struct AimSpace(pub(crate) Handedness);

fn hand_path(hand: Handedness) -> &'static str {
    match hand {
        Handedness::Left => "/user/hand/left",
        Handedness::Right => "/user/hand/right",
    }
}

pub(crate) fn create_actions(instance: Res<OxrInstance>, name: Res<ActionSetName>, mut commands: Commands) {
    let Ok(set) = instance.create_action_set(name.0, "Pointing", 0) else {
        error!("could not create the OpenXR action set");
        return;
    };
    let pose = |name: &str, label: &str| set.create_action::<Posef>(name, label, &[]);
    let value = |name: &str, label: &str| set.create_action::<f32>(name, label, &[]);
    let actions = (
        pose("aim_left", "Left Aim"),
        pose("aim_right", "Right Aim"),
        value("select_left", "Left Select"),
        value("select_right", "Right Select"),
        value("grip_left", "Left Grip"),
        value("grip_right", "Right Grip"),
    );
    match actions {
        (Ok(aim_left), Ok(aim_right), Ok(select_left), Ok(select_right), Ok(grip_left), Ok(grip_right)) => {
            commands.insert_resource(PointerActions {
                set,
                aim: [aim_left, aim_right],
                select: [select_left, select_right],
                grip: [grip_left, grip_right],
            });
        }
        _ => error!("could not create OpenXR actions"),
    }
}

pub(crate) fn suggest_bindings(actions: Res<PointerActions>, mut bindings: MessageWriter<OxrSuggestActionBinding>) {
    // (interaction profile, input component that means "select", the one that means "grip")
    let profiles = [
        ("/interaction_profiles/oculus/touch_controller", "input/trigger/value", Some("input/squeeze/value")),
        ("/interaction_profiles/valve/index_controller", "input/trigger/value", Some("input/squeeze/value")),
        ("/interaction_profiles/khr/simple_controller", "input/select/click", None),
    ];
    for (profile, select, grip) in profiles {
        for (index, hand) in HANDS.into_iter().enumerate() {
            bindings.write(OxrSuggestActionBinding {
                action: actions.aim[index].as_raw(),
                interaction_profile: profile.into(),
                bindings: vec![format!("{}/input/aim/pose", hand_path(hand)).into()],
            });
            bindings.write(OxrSuggestActionBinding {
                action: actions.select[index].as_raw(),
                interaction_profile: profile.into(),
                bindings: vec![format!("{}/{select}", hand_path(hand)).into()],
            });
            if let Some(grip) = grip {
                bindings.write(OxrSuggestActionBinding {
                    action: actions.grip[index].as_raw(),
                    interaction_profile: profile.into(),
                    bindings: vec![format!("{}/{grip}", hand_path(hand)).into()],
                });
            }
        }
    }
}

pub(crate) fn attach_and_spawn_spaces(
    mut commands: Commands,
    actions: Res<PointerActions>,
    session: Res<OxrSession>,
    mut attach: MessageWriter<OxrAttachActionSet>,
) {
    attach.write(OxrAttachActionSet(actions.set.clone()));
    for (index, hand) in HANDS.into_iter().enumerate() {
        match session.create_action_space(&actions.aim[index], openxr::Path::NULL, Isometry3d::IDENTITY) {
            Ok(space) => {
                let space: XrSpace = space;
                commands.spawn((space, AimSpace(hand)));
            }
            Err(error) => error!("could not create aim space: {error}"),
        }
    }
}

pub(crate) fn sync_actions(actions: Res<PointerActions>, mut sync: MessageWriter<OxrSyncActionSet>) {
    sync.write(OxrSyncActionSet(actions.set.clone()));
}
