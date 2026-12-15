//! The controllers' face buttons, for applications that bind actions to them
//! ([`XrButtonsPlugin`], not part of [`crate::XrInputPlugin`]: an app without it keeps its
//! action bindings as they were). Two per hand: [`FaceButton::Primary`] is A on the right Touch
//! controller and X on the left (A on both Index controllers), [`FaceButton::Secondary`] is B /
//! Y (B). They live in an action set of their own, attached and synced with the pointers' set.
//! Read [`XrButtons`] in `Update`: it is sampled in `PreUpdate`.
//!
//! [`FaceButton::Menu`] is the left hand's menu button: the Menu button of the left Touch
//! controller, `/user/hand/left/input/menu/click` of the Touch and the simple controller
//! profiles (the right hand's is the system button, which apps never see). With tracked hands
//! a runtime may have a menu gesture of its own that reaches no action: a crate that knows
//! that runtime reads it and says so in [`MenuGesture`] (Meta's: the left palm turned up, a
//! pinch - `fauri-input-xr-meta`); a runtime that emulates the simple controller for hands may also deliver it through the
//! action. Either counts. `XR_EXT_hand_interaction`'s profile has no menu input.

use bevy::prelude::*;
use bevy_mod_openxr::{
    action_binding::{OxrSendActionBindings, OxrSuggestActionBinding},
    action_set_attaching::OxrAttachActionSet,
    action_set_syncing::{OxrActionSetSyncSet, OxrSyncActionSet},
    resources::OxrInstance,
    session::OxrSession,
};
use bevy_mod_xr::session::{XrSessionCreated, session_available};
use fauri_input_core::{Handedness, InteractSet};

use crate::{HANDS, XrInputSystems, side_index};

/// The left hand's menu gesture is held, as a runtime's own extension says it: written in
/// [`XrInputSystems::Device`] by the crate that reads that extension, never by this one.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuGesture(pub bool);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceButton {
    /// A / X.
    Primary,
    /// B / Y.
    Secondary,
    /// The menu button (left hand only): see the module documentation.
    Menu,
}

/// Buttons per hand, in [`FaceButton`] order.
const BUTTONS: usize = 3;

/// The face buttons, per hand (left, right) and button (primary, secondary).
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct XrButtons {
    held: [[bool; BUTTONS]; 2],
    pressed: [[bool; BUTTONS]; 2],
}

impl XrButtons {
    pub fn held(&self, hand: Handedness, button: FaceButton) -> bool {
        self.held[side_index(hand)][button as usize]
    }

    /// Went down this frame.
    pub fn just_pressed(&self, hand: Handedness, button: FaceButton) -> bool {
        self.pressed[side_index(hand)][button as usize]
    }

    /// Takes this frame's states (`held[hand][button]`, left first, in [`FaceButton`] order).
    pub fn update(&mut self, held: [[bool; BUTTONS]; 2]) {
        for (side, buttons) in held.iter().enumerate() {
            for (button, down) in buttons.iter().enumerate() {
                self.pressed[side][button] = *down && !self.held[side][button];
            }
        }
        self.held = held;
    }
}

pub struct XrButtonsPlugin {
    /// Name of the action set (lowercase, unique per app, not the pointers' set).
    pub action_set: &'static str,
}

#[derive(Resource)]
struct ButtonActions {
    set: openxr::ActionSet,
    /// Per hand, primary and secondary.
    buttons: [[openxr::Action<bool>; 2]; 2],
    /// The left hand's menu button.
    menu: openxr::Action<bool>,
}

#[derive(Resource)]
struct SetName(&'static str);

impl Plugin for XrButtonsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<XrButtons>()
            .init_resource::<MenuGesture>()
            .insert_resource(SetName(self.action_set))
            .add_systems(Startup, create.run_if(session_available))
            .add_systems(OxrSendActionBindings, bind.run_if(resource_exists::<ButtonActions>))
            .add_systems(XrSessionCreated, attach.run_if(resource_exists::<ButtonActions>))
            .add_systems(
                PreUpdate,
                (
                    sync.before(OxrActionSetSyncSet).run_if(resource_exists::<ButtonActions>.and_then(resource_exists::<OxrSession>)),
                    sample.after(OxrActionSetSyncSet).after(XrInputSystems::Device).in_set(InteractSet::Input),
                ),
            );
    }
}

fn create(instance: Res<OxrInstance>, name: Res<SetName>, mut commands: Commands) {
    let Ok(set) = instance.create_action_set(name.0, "Buttons", 0) else {
        error!("could not create the OpenXR button action set");
        return;
    };
    let action = |name: &str, label: &str| set.create_action::<bool>(name, label, &[]);
    let buttons = (action("primary_left", "Left X"), action("secondary_left", "Left Y"), action("primary_right", "Right A"), action("secondary_right", "Right B"));
    match (buttons, action("menu_left", "Left Menu")) {
        ((Ok(x), Ok(y), Ok(a), Ok(b)), Ok(menu)) => commands.insert_resource(ButtonActions { set, buttons: [[x, y], [a, b]], menu }),
        _ => error!("could not create the OpenXR button actions"),
    }
}

fn bind(actions: Res<ButtonActions>, mut bindings: MessageWriter<OxrSuggestActionBinding>) {
    // (profile, [left primary, left secondary], [right primary, right secondary])
    let profiles = [
        ("/interaction_profiles/oculus/touch_controller", ["x", "y"], ["a", "b"]),
        ("/interaction_profiles/valve/index_controller", ["a", "b"], ["a", "b"]),
    ];
    for (profile, left, right) in profiles {
        for (hand, names) in HANDS.into_iter().zip([left, right]) {
            let path = if hand == Handedness::Left { "/user/hand/left" } else { "/user/hand/right" };
            for (button, name) in names.into_iter().enumerate() {
                bindings.write(OxrSuggestActionBinding {
                    action: actions.buttons[side_index(hand)][button].as_raw(),
                    interaction_profile: profile.into(),
                    bindings: vec![format!("{path}/input/{name}/click").into()],
                });
            }
        }
    }
    // The Index controllers' menu is their system button, reserved by the runtime.
    for profile in ["/interaction_profiles/oculus/touch_controller", "/interaction_profiles/khr/simple_controller"] {
        bindings.write(OxrSuggestActionBinding {
            action: actions.menu.as_raw(),
            interaction_profile: profile.into(),
            bindings: vec!["/user/hand/left/input/menu/click".into()],
        });
    }
    info!("menu button: suggested /user/hand/left/input/menu/click (Touch, simple controller)");
}

fn attach(actions: Res<ButtonActions>, mut attach: MessageWriter<OxrAttachActionSet>) {
    attach.write(OxrAttachActionSet(actions.set.clone()));
}

fn sync(actions: Res<ButtonActions>, mut sync: MessageWriter<OxrSyncActionSet>) {
    sync.write(OxrSyncActionSet(actions.set.clone()));
}

fn sample(
    actions: Option<Res<ButtonActions>>,
    session: Option<Res<OxrSession>>,
    gesture: Res<MenuGesture>,
    mut buttons: ResMut<XrButtons>,
) {
    let down = |action: &openxr::Action<bool>, session: &OxrSession| {
        action.state(session, openxr::Path::NULL).is_ok_and(|state| state.is_active && state.current_state)
    };
    let menu = FaceButton::Menu as usize;
    let mut held = [[false; BUTTONS]; 2];
    if let Some((actions, session)) = actions.as_ref().zip(session.as_ref()) {
        for (side, hand) in actions.buttons.iter().enumerate() {
            for (button, action) in hand.iter().enumerate() {
                held[side][button] = down(action, session);
            }
        }
        held[0][menu] = down(&actions.menu, session);
    }
    if held[0][menu] || gesture.0 {
        if !buttons.held[0][menu] {
            let source = if held[0][menu] { "the menu/click action" } else { "the hand menu gesture" };
            info!("menu button: pressed, from {source}");
        }
        held[0][menu] = true;
    }
    if buttons.held != held || buttons.pressed != [[false; BUTTONS]; 2] {
        buttons.update(held);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_is_reported_once() {
        let mut buttons = XrButtons::default();
        buttons.update([[false, false, false], [true, false, false]]);
        assert!(buttons.just_pressed(Handedness::Right, FaceButton::Primary) && buttons.held(Handedness::Right, FaceButton::Primary));
        buttons.update([[false, false, false], [true, false, false]]);
        assert!(!buttons.just_pressed(Handedness::Right, FaceButton::Primary) && buttons.held(Handedness::Right, FaceButton::Primary));
        buttons.update([[false, true, false], [false, false, false]]);
        assert!(buttons.just_pressed(Handedness::Left, FaceButton::Secondary) && !buttons.held(Handedness::Right, FaceButton::Primary));
    }

    #[test]
    fn the_menu_button_is_the_left_hands() {
        let mut buttons = XrButtons::default();
        buttons.update([[false, false, true], [false; 3]]);
        assert!(buttons.just_pressed(Handedness::Left, FaceButton::Menu) && !buttons.just_pressed(Handedness::Right, FaceButton::Menu));
        buttons.update([[false, false, true], [false; 3]]);
        assert!(!buttons.just_pressed(Handedness::Left, FaceButton::Menu) && buttons.held(Handedness::Left, FaceButton::Menu));
    }
}
