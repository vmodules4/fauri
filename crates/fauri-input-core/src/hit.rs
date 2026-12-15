//! Hit geometry: where a ray or a fingertip meets the box of an interactable.

use bevy::prelude::*;

use crate::{Interactable, PointerHit, PointerMode};

/// Poke: start hovering when the fingertip is this close to the front face (real metres: the
/// world's are these times `ViewerScale`, as for every length below meant for a hand).
pub(super) const POKE_HOVER_RANGE: f32 = 0.06;
/// Poke: fingertip may sink this deep behind the front face and still count.
pub(super) const POKE_MAX_DEPTH: f32 = 0.08;
/// Pinch: two targets this close to the pinch point (world units) are as near as each other.
const PINCH_TIE: f32 = 1e-4;

pub(super) struct Candidate {
    pub(super) hit: PointerHit,
    /// Poke only: signed distance of the sphere surface to the front face (<= 0 = touching).
    pub(super) gap: f32,
    /// Poke only: the travel of the surface in metres, its front normal, metres per local Z.
    pub(super) travel: f32,
    pub(super) normal: Vec3,
    pub(super) z_scale: f32,
    /// Pinch only: the volume of the box in the world, to prefer the smallest of a tie.
    pub(super) volume: f32,
}

impl Candidate {
    /// Whether this is a better hit than `other`: nearer, or for a pinch as near and smaller.
    pub(super) fn beats(&self, other: &Candidate, mode: PointerMode) -> bool {
        match mode {
            PointerMode::Pinch { .. } if (self.hit.distance - other.hit.distance).abs() <= PINCH_TIE => self.volume < other.volume,
            _ => self.hit.distance < other.hit.distance,
        }
    }
}

pub(super) fn ray_hit(
    entity: Entity,
    shape: &Interactable,
    transform: &GlobalTransform,
    ray: Ray3d,
    max_distance: f32,
) -> Option<Candidate> {
    // Work in the interactable's local space. The direction is deliberately not re-normalised,
    // so the ray parameter `t` stays a world-space distance.
    let inverse = transform.affine().inverse();
    let origin = inverse.transform_point3(ray.origin);
    let direction = inverse.transform_vector3(*ray.direction);

    let min = shape.center - shape.half_extents;
    let max = shape.center + shape.half_extents;
    let (mut t_near, mut t_far) = (0.0_f32, max_distance);
    for axis in 0..3 {
        let (o, d) = (origin[axis], direction[axis]);
        if d.abs() < 1e-9 {
            if o < min[axis] || o > max[axis] {
                return None;
            }
        } else {
            let (a, b) = ((min[axis] - o) / d, (max[axis] - o) / d);
            t_near = t_near.max(a.min(b));
            t_far = t_far.min(a.max(b));
            if t_near > t_far {
                return None;
            }
        }
    }
    Some(Candidate {
        hit: PointerHit {
            entity,
            world: ray.origin + *ray.direction * t_near,
            local: origin + direction * t_near,
            distance: t_near,
        },
        gap: 0.0,
        travel: 0.0,
        normal: Vec3::Z,
        z_scale: 1.0,
        volume: 0.0,
    })
}

pub(super) fn poke_hit(
    entity: Entity,
    shape: &Interactable,
    transform: &GlobalTransform,
    tip: Vec3,
    radius: f32,
    edge_margin: f32,
    scale: f32,
) -> Option<Candidate> {
    let affine = transform.affine();
    let local = affine.inverse().transform_point3(tip);
    let outside = (local - shape.center).abs() - shape.half_extents;
    let (x_scale, y_scale) = (affine.matrix3.x_axis.length(), affine.matrix3.y_axis.length());
    if outside.x * x_scale > edge_margin || outside.y * y_scale > edge_margin {
        return None;
    }
    // Height of the fingertip centre above the front face, in world units.
    let z_scale = affine.matrix3.z_axis.length();
    let height = (local.z - shape.front_z()) * z_scale;
    if !(-POKE_MAX_DEPTH * scale..=POKE_HOVER_RANGE * scale).contains(&height) {
        return None;
    }
    let surface = Vec3::new(local.x, local.y, shape.front_z());
    Some(Candidate {
        hit: PointerHit {
            entity,
            world: affine.transform_point3(surface),
            local: surface,
            distance: height.abs(),
        },
        gap: height - radius,
        travel: shape.poke_travel * z_scale,
        normal: Vec3::from(affine.matrix3.z_axis).normalize_or_zero(),
        z_scale: z_scale.max(1e-6),
        volume: 0.0,
    })
}

/// A pinch at `point` takes hold of the box when it is within `reach` of it.
pub(super) fn pinch_hit(entity: Entity, shape: &Interactable, transform: &GlobalTransform, point: Vec3, reach: f32) -> Option<Candidate> {
    let distance = distance_to(shape, transform, point);
    if distance > reach {
        return None;
    }
    let affine = transform.affine();
    let local = affine.inverse().transform_point3(point);
    let nearest = local.clamp(shape.center - shape.half_extents, shape.center + shape.half_extents);
    let size = shape.half_extents * 2.0 * Vec3::new(affine.matrix3.x_axis.length(), affine.matrix3.y_axis.length(), affine.matrix3.z_axis.length());
    Some(Candidate {
        hit: PointerHit { entity, world: affine.transform_point3(nearest), local: nearest, distance },
        gap: 0.0,
        travel: 0.0,
        normal: Vec3::from(affine.matrix3.z_axis).normalize_or_zero(),
        z_scale: 1.0,
        volume: size.x * size.y * size.z,
    })
}

/// World-space distance from a point to the box of an interactable (0 inside it).
pub(super) fn distance_to(shape: &Interactable, transform: &GlobalTransform, point: Vec3) -> f32 {
    let affine = transform.affine();
    let local = affine.inverse().transform_point3(point);
    let nearest = local.clamp(shape.center - shape.half_extents, shape.center + shape.half_extents);
    affine.transform_vector3(local - nearest).length()
}

/// Where the pointer is on the target's unbounded front plane (used for drags).
pub(super) fn project_on_front(
    shape: &Interactable,
    transform: &GlobalTransform,
    ray: Ray3d,
    mode: PointerMode,
) -> Option<(Vec3, Vec3)> {
    let affine = transform.affine();
    let inverse = affine.inverse();
    let origin = inverse.transform_point3(ray.origin);
    let local = match mode {
        PointerMode::Poke { .. } | PointerMode::Pinch { .. } => Vec3::new(origin.x, origin.y, shape.front_z()),
        PointerMode::Ray { .. } => {
            let direction = inverse.transform_vector3(*ray.direction);
            if direction.z.abs() < 1e-9 {
                return None;
            }
            let t = (shape.front_z() - origin.z) / direction.z;
            if t < 0.0 {
                return None;
            }
            origin + direction * t
        }
    };
    Some((affine.transform_point3(local), local))
}
