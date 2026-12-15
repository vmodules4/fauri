//! The `fauri_input_core::Pointer`s of this backend, driven from [`XrHands`].

use bevy::prelude::*;
use bevy_mod_xr::hands::HandBone;
use fauri_input_core::{Handedness, Pointer, PointerDevice, PointerMode, PointerState, ViewerScale};

use crate::{
    FINGERTIP_RADIUS, NEAR_ENTER, NEAR_EXIT, PINCH_OFF, PINCH_ON, PINCH_REACH, RAY_LENGTH, TRIGGER_OFF, TRIGGER_ON,
    hand_state::{ActiveSource, HANDS, HandState, XrHands, side_index},
};

/// Marks the `fauri_input_core::Pointer` entities this backend drives.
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
    /// The pinch point of a hand near something: its pinch, or the controller's trigger.
    Pinch,
}

/// Whether hands and controllers point from afar (on by default); off, they only touch and
/// pinch what is within reach.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct XrFarRays(pub bool);

impl Default for XrFarRays {
    fn default() -> Self {
        Self(true)
    }
}

pub(crate) fn spawn_pointers(mut commands: Commands) {
    for hand in HANDS {
        let ray = |device| Pointer { mode: PointerMode::Ray { max_distance: RAY_LENGTH }, ..Pointer::ray(device) };
        commands.spawn((XrPointer { hand, source: Source::Controller }, ray(PointerDevice::XrController(hand))));
        commands.spawn((XrPointer { hand, source: Source::HandRay }, ray(PointerDevice::XrHandRay(hand))));
        commands.spawn((XrPointer { hand, source: Source::Poke }, Pointer::poke(PointerDevice::XrHandPoke(hand), FINGERTIP_RADIUS)));
        commands.spawn((XrPointer { hand, source: Source::Pinch }, Pointer::pinch(PointerDevice::XrHandPinch(hand), PINCH_REACH)));
    }
}

/// The pinch point of a side and whether it presses (`held`: it pressed last frame): between
/// the thumb and index tips, closed by the pinch; a controller's trigger closes it instead, at
/// the fingertips of the hand holding it or else at its aim pose.
pub fn pinch_point(side: &HandState, held: bool, scale: f32) -> Option<(Ray3d, bool)> {
    let tips = side.joint(HandBone::ThumbTip).zip(side.joint(HandBone::IndexTip));
    let at = tips.map(|(thumb, index)| Ray3d::new((thumb.position + index.position) * 0.5, index.rotation * Dir3::NEG_Z));
    match side.source {
        ActiveSource::Controller => {
            let (pose, value) = side.controller?;
            let ray = at.unwrap_or(Ray3d::new(pose.translation, pose.forward()));
            Some((ray, value > if held { TRIGGER_OFF } else { TRIGGER_ON }))
        }
        ActiveSource::Hand => {
            let (thumb, index) = tips?;
            let threshold = if held { PINCH_OFF } else { PINCH_ON } * scale;
            Some((at?, thumb.position.distance(index.position) < threshold))
        }
        ActiveSource::None => None,
    }
}

pub(crate) fn update_pointers(
    mut hands: ResMut<XrHands>,
    scale: Res<ViewerScale>,
    far_rays: Res<XrFarRays>,
    mut pointers: Query<(&XrPointer, &mut Pointer, &PointerState)>,
) {
    let scale = scale.0;
    for hand in HANDS {
        // What the interaction layer made of this hand's pointers last frame.
        let (mut ray_held, mut touching, mut proximity) = (false, false, None);
        for (xr, _, state) in &pointers {
            if xr.hand != hand {
                continue;
            }
            match xr.source {
                Source::Poke => {
                    touching |= state.contact.is_some() || state.captured.is_some();
                    proximity = state.proximity;
                }
                Source::Pinch => touching |= state.captured.is_some(),
                Source::Controller | Source::HandRay => ray_held |= state.captured.is_some(),
            }
        }
        let side = &mut hands.sides[side_index(hand)];
        // Near / far with hysteresis; a press in progress keeps its mode.
        let range = if side.near { NEAR_EXIT } else { NEAR_ENTER } * scale;
        side.near = side.source != ActiveSource::None
            && !ray_held
            && (touching || proximity.is_some_and(|distance| distance < range));
        let side = &*side;
        let far = far_rays.0 && !side.near;

        for (xr, mut pointer, _) in &mut pointers {
            if xr.hand != hand {
                continue;
            }
            let (ray, pressed) = match (xr.source, side.source) {
                (Source::Controller, ActiveSource::Controller) if far => match side.controller {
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
                (Source::Pinch, _) if side.near => match pinch_point(side, pointer.pressed, scale) {
                    Some((ray, pressed)) => (Some(ray), pressed),
                    None => (None, false),
                },
                (Source::HandRay, ActiveSource::Hand) if far => {
                    let tips = side.joint(HandBone::IndexTip).zip(side.joint(HandBone::ThumbTip));
                    match side.hand_ray.zip(tips) {
                        Some((ray, (index, thumb))) => {
                            let threshold = if pointer.pressed { PINCH_OFF } else { PINCH_ON } * scale;
                            (Some(ray), index.position.distance(thumb.position) < threshold)
                        }
                        None => (None, false),
                    }
                }
                _ => (None, false),
            };
            pointer.ray = ray;
            pointer.pressed = pressed;
            // Hand-sized shapes grow with the world scale.
            match &mut pointer.mode {
                PointerMode::Ray { max_distance } => *max_distance = RAY_LENGTH * scale,
                PointerMode::Poke { radius } => *radius = FINGERTIP_RADIUS * scale,
                PointerMode::Pinch { radius } => *radius = PINCH_REACH * scale,
            }
        }
    }
}

#[cfg(test)]
#[path = "pointers_tests.rs"]
mod tests;
