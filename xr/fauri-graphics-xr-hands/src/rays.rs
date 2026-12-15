//! The beam along the ray in use and the dot on what it points at.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use fauri_input_core::{Pointer, PointerState, ViewerScale};
use fauri_input_xr::{ActiveSource, HANDS, Source, XrHands, XrPointer, side_index};

use crate::{HOVER_COLOR, SELECT_COLOR, Visuals, show};

const BEAM_THICKNESS: f32 = 0.001;
/// The beam stops this far from the hand: shorter when the dot shows the target.
const BEAM_LENGTH_ON_TARGET: f32 = 0.5;
const BEAM_LENGTH: f32 = 1.0;
const DOT_SIZE: f32 = 0.012;
/// How much of its size the dot keeps at a full pinch.
const DOT_PINCHED: f32 = 0.6;
const DOT_ABOVE_SURFACE: f32 = 0.002;

pub(super) fn place_rays(
    hands: Res<XrHands>,
    scale: Res<ViewerScale>,
    visuals: Res<Visuals>,
    pointers: Query<(&XrPointer, &Pointer, &PointerState)>,
    targets: Query<&GlobalTransform>,
    mut transforms: Query<(&mut Transform, &mut Visibility)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // A real hand's sizes, in a world scaled by `ViewerScale`.
    let scale = scale.0;
    for hand in HANDS {
        let index = side_index(hand);
        let side = hands.side(hand);
        let wanted = match side.source {
            ActiveSource::Controller => Some(Source::Controller),
            ActiveSource::Hand => Some(Source::HandRay),
            ActiveSource::None => None,
        };
        let active = wanted.and_then(|wanted| {
            pointers
                .iter()
                .find(|(xr, _, _)| xr.hand == hand && xr.source == wanted)
                .and_then(|(_, pointer, state)| pointer.ray.map(|ray| (ray, pointer.pressed, state.hover)))
        });
        let Some((ray, pressed, hover)) = active else {
            show(visuals.ray[index], None, &mut transforms);
            show(visuals.dot[index], None, &mut transforms);
            continue;
        };

        let reach = if hover.is_some() { BEAM_LENGTH_ON_TARGET } else { BEAM_LENGTH } * scale;
        let length = hover.map_or(reach, |hit| reach.min(hit.distance)) * 0.5;
        let beam = Transform::from_translation(ray.origin)
            .looking_to(*ray.direction, beam_up(*ray.direction))
            .with_scale(Vec3::new(BEAM_THICKNESS * scale, BEAM_THICKNESS * scale, length.max(1e-4)));
        show(visuals.ray[index], Some(beam), &mut transforms);

        let color = if pressed { SELECT_COLOR } else { HOVER_COLOR };
        let handle = &visuals.pointer_materials[index];
        if materials.get(handle).is_some_and(|material| material.base_color != color)
            && let Some(mut material) = materials.get_mut(handle)
        {
            material.base_color = color;
        }

        // Only on an interactable, facing out of its surface.
        let dot = hover.map(|hit| {
            let toward_ray = -*ray.direction;
            // The interactable's +Z is its front; fall back to facing the ray.
            let front = targets.get(hit.entity).map_or(toward_ray, |target| *target.back());
            let normal = if front.dot(toward_ray) > 0.2 { front } else { toward_ray };
            let size = DOT_SIZE * scale * (1.0 - (1.0 - DOT_PINCHED) * side.pinch.clamp(0.0, 1.0));
            Transform::from_translation(hit.world + normal * DOT_ABOVE_SURFACE * scale)
                .with_rotation(Quat::from_rotation_arc(Vec3::Z, normal))
                .with_scale(Vec3::splat(size))
        });
        show(visuals.dot[index], dot, &mut transforms);
    }
}

/// Any up vector not parallel to the ray.
fn beam_up(direction: Vec3) -> Vec3 {
    if direction.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y }
}

/// The beam in unit space: a square tube from the origin along -Z to z = -1, transparent at
/// both ends and opaque in the middle (vertex alpha).
pub(super) fn beam_mesh() -> Mesh {
    let rings = [(0.0, 0.0), (-0.5, 1.0), (-1.0, 0.0)];
    let corners = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];
    let (mut positions, mut colors, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for (z, alpha) in rings {
        for (x, y) in corners {
            positions.push([x, y, z]);
            colors.push([1.0, 1.0, 1.0, alpha]);
        }
    }
    for ring in 0..rings.len() as u32 - 1 {
        for side in 0..4u32 {
            let a = ring * 4 + side;
            let b = ring * 4 + (side + 1) % 4;
            let (c, d) = (a + 4, b + 4);
            indices.extend_from_slice(&[a, b, d, a, d, c]);
        }
    }
    let normals = vec![[0.0, 0.0, 1.0]; positions.len()];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
        .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_beam_is_a_closed_tube_of_two_segments() {
        let mesh = beam_mesh();
        assert_eq!(mesh.count_vertices(), 12);
        assert_eq!(mesh.indices().map(|indices| indices.len()), Some(48));
    }

    #[test]
    fn the_up_vector_is_never_along_the_ray() {
        for direction in [Vec3::Y, Vec3::NEG_Y, Vec3::NEG_Z, Vec3::X] {
            assert!(beam_up(direction).cross(direction).length() > 0.1);
        }
    }
}
