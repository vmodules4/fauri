//! The `eng_input_core::Pointer`s of this backend, driven from [`XrHands`].

use bevy::prelude::*;
use bevy_mod_xr::hands::HandBone;
use eng_input_core::{Handedness, Pointer, PointerDevice, PointerMode, PointerState};

use crate::{
    FINGERTIP_RADIUS, NEAR_ENTER, NEAR_EXIT, PINCH_OFF, PINCH_ON, RAY_LENGTH, TRIGGER_OFF, TRIGGER_ON,
    hand_state::{ActiveSource, HANDS, XrHands, side_index},
};

/// Marks the `eng_input_core::Pointer` entities this backend drives.
#[derive(Component)]
pub struct XrPointer {
    pub hand: Handedness,
    pub source: Source,
}

/// What a pointer is driven by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Controller,
    HandRay,
    /// The index fingertip, of the tracked hand or of the hand holding a controller.
    Poke,
}

pub(crate) fn spawn_pointers(mut commands: Commands) {
    for hand in HANDS {
        let ray = |device| Pointer { mode: PointerMode::Ray { max_distance: RAY_LENGTH }, ..Pointer::ray(device) };
        commands.spawn((XrPointer { hand, source: Source::Controller }, ray(PointerDevice::XrController(hand))));
        commands.spawn((XrPointer { hand, source: Source::HandRay }, ray(PointerDevice::XrHandRay(hand))));
        commands.spawn((
            XrPointer { hand, source: Source::Poke },
            Pointer::poke(PointerDevice::XrHandPoke(hand), FINGERTIP_RADIUS),
        ));
    }
}

pub(crate) fn update_pointers(mut hands: ResMut<XrHands>, mut pointers: Query<(&XrPointer, &mut Pointer, &PointerState)>) {
    for hand in HANDS {
        // What the interaction layer made of this hand's pointers last frame.
        let (mut ray_held, mut touching, mut proximity) = (false, false, None);
        for (xr, _, state) in &pointers {
            if xr.hand != hand {
                continue;
            }
            match xr.source {
                Source::Poke => {
                    touching = state.contact.is_some() || state.captured.is_some();
                    proximity = state.proximity;
                }
                Source::Controller | Source::HandRay => ray_held |= state.captured.is_some(),
            }
        }
        let side = &mut hands.sides[side_index(hand)];
        // Near / far with hysteresis; a press in progress keeps its mode.
        let range = if side.near { NEAR_EXIT } else { NEAR_ENTER };
        side.near = side.source != ActiveSource::None
            && !ray_held
            && (touching || proximity.is_some_and(|distance| distance < range));
        let side = &*side;

        for (xr, mut pointer, _) in &mut pointers {
            if xr.hand != hand {
                continue;
            }
            let (ray, pressed) = match (xr.source, side.source) {
                (Source::Controller, ActiveSource::Controller) if !side.near => match side.controller {
                    Some((pose, value)) => {
                        let threshold = if pointer.pressed { TRIGGER_OFF } else { TRIGGER_ON };
                        (Some(Ray3d::new(pose.translation, pose.forward())), value > threshold)
                    }
                    None => (None, false),
                },
                // Always tracked (it is what measures the distance to things), except while
                // the ray is dragging something.
                (Source::Poke, ActiveSource::Hand | ActiveSource::Controller) if !ray_held => {
                    let tip = side.joint(HandBone::IndexTip).map(|joint| joint.position);
                    let distal = side.joint(HandBone::IndexDistal).map(|joint| joint.position);
                    match tip.zip(distal) {
                        Some((tip, distal)) => {
                            (Some(Ray3d::new(tip, Dir3::new(tip - distal).unwrap_or(Dir3::NEG_Z))), false)
                        }
                        None => (None, false),
                    }
                }
                (Source::HandRay, ActiveSource::Hand) if !side.near => {
                    let tips = side.joint(HandBone::IndexTip).zip(side.joint(HandBone::ThumbTip));
                    match side.hand_ray.zip(tips) {
                        Some((ray, (index, thumb))) => {
                            let threshold = if pointer.pressed { PINCH_OFF } else { PINCH_ON };
                            (Some(ray), index.position.distance(thumb.position) < threshold)
                        }
                        None => (None, false),
                    }
                }
                _ => (None, false),
            };
            pointer.ray = ray;
            pointer.pressed = pressed;
        }
    }
}
