//! The hands: a sphere on every joint the runtime tracks.

use bevy::prelude::*;
use bevy_mod_xr::hands::HandBone;
use fauri_input_core::ViewerScale;
use fauri_input_xr::{HANDS, XrHands, side_index};

use crate::{Visuals, show};

/// For a joint the runtime gives no size.
const JOINT_RADIUS: f32 = 0.008;

pub(super) fn place_hands(
    hands: Res<XrHands>,
    scale: Res<ViewerScale>,
    visuals: Res<Visuals>,
    mut transforms: Query<(&mut Transform, &mut Visibility)>,
) {
    for hand in HANDS {
        let index = side_index(hand);
        // The closed hand of a grasp, if any, instead of the tracked one.
        let drawn = hands.side(hand).drawn();
        for (bone, entity) in visuals.joints[index].iter().enumerate() {
            // The palm joint sits inside the hand, between the wrist and the knuckles.
            let placed = drawn.filter(|_| bone != HandBone::Palm as usize).map(|joints| {
                let joint = joints[bone];
                let radius = if joint.radius > 0.0 { joint.radius } else { JOINT_RADIUS };
                // The joints are in a world scaled by `ViewerScale`: their size too.
                Transform::from_translation(joint.position).with_scale(Vec3::splat(radius * scale.0))
            });
            show(*entity, placed, &mut transforms);
        }
    }
}
