//! What the viewer's hands hold, for the device backend to show the hand closed around it.
//!
//! The application carries a thing in a hand (`grab`) and says here what that thing is
//! ([`HandGrasp`]: its shape - a simple one, or points of its surface - and where it is
//! against the wrist). A backend that draws the
//! player's own hand from tracking (a headset) then stops copying the real fingers for as long
//! as the grasp lasts: it closes each finger onto the shape and reports the curls it shows
//! ([`ViewerGrasps::curls`]), which is also what the other players should see. A backend whose
//! hands the application animates (a flat screen) ignores it.

use std::sync::Arc;

use bevy::prelude::*;

use crate::Handedness;

/// The shape of a held thing, in its own space.
#[derive(Debug, Clone, PartialEq)]
pub enum GraspShape {
    Ball { radius: f32 },
    /// Round about `axis` (0, 1, 2: its x, y, z), `half` long along it.
    Round { axis: usize, radius: f32, half: f32 },
    Boxed { half: Vec3 },
    /// Points all over its surface (no further apart than a finger is thick), each times
    /// `scale`, with the way the surface faces at each (unit vectors, outward): fingers close
    /// on the thing as it is.
    Cloud { points: Arc<[Vec3]>, normals: Arc<[Vec3]>, scale: Vec3 },
}

impl GraspShape {
    /// How far `point` (in the shape's space) is from the surface; negative inside (for a
    /// cloud: behind the surface at its nearest point).
    pub fn distance(&self, point: Vec3) -> f32 {
        match *self {
            Self::Cloud { ref points, ref normals, scale } => {
                let nearest = points.iter().zip(normals.iter()).map(|(at, normal)| (*at * scale, *normal)).min_by(|a, b| a.0.distance_squared(point).total_cmp(&b.0.distance_squared(point)));
                nearest.map_or(f32::MAX, |(at, normal)| at.distance(point) * if (point - at).dot(normal) < 0.0 { -1.0 } else { 1.0 })
            }
            Self::Ball { radius } => point.length() - radius,
            Self::Round { axis, radius, half } => {
                let along = point[axis].abs() - half;
                let mut across = point;
                across[axis] = 0.0;
                let out = across.length() - radius;
                Vec2::new(along.max(0.0), out.max(0.0)).length() + along.max(out).min(0.0)
            }
            Self::Boxed { half } => {
                let out = point.abs() - half;
                out.max(Vec3::ZERO).length() + out.max_element().min(0.0)
            }
        }
    }

    /// How far it reaches from its centre along `direction` (a unit vector in its space).
    pub fn support(&self, direction: Vec3) -> f32 {
        match *self {
            Self::Cloud { ref points, scale, .. } => points.iter().map(|at| (*at * scale).dot(direction)).fold(0.0, f32::max),
            Self::Ball { radius } => radius,
            Self::Round { axis, radius, half } => half * direction[axis].abs() + radius * (1.0 - direction[axis] * direction[axis]).max(0.0).sqrt(),
            Self::Boxed { half } => direction.abs().dot(half),
        }
    }
}

/// A thing in a hand: its shape (world units) and the pose of the shape's centre in the
/// wrist's frame (-Z along the hand, +Y out of its back; translation in world units).
#[derive(Debug, Clone, PartialEq)]
pub struct HandGrasp {
    pub shape: GraspShape,
    pub position: Vec3,
    pub rotation: Quat,
}

impl HandGrasp {
    /// How far `point` (in the wrist's frame, world units) is from the thing's surface.
    pub fn distance(&self, point: Vec3) -> f32 {
        self.shape.distance(self.rotation.inverse() * (point - self.position))
    }
}

/// What the viewer's hands hold, left and right, written by the application every frame; and
/// the finger curls (thumb to little, 0 straight to 1 curled) the backend shows for it.
#[derive(Resource, Debug, Default, Clone, PartialEq)]
pub struct ViewerGrasps {
    pub sides: [Option<HandGrasp>; 2],
    pub curls: [Option<[f32; 5]>; 2],
    /// Grasps a hand may take later, said once each (when a thing that can be held appears):
    /// a backend that closes hands works them out ahead and takes them from here, so that
    /// taking the thing costs the frame nothing. Only an application whose viewer is such a
    /// backend's should add any: no other empties the list.
    pub ahead: Vec<(Handedness, HandGrasp)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_signed_from_the_surface() {
        let ball = GraspShape::Ball { radius: 0.5 };
        assert!((ball.distance(Vec3::X) - 0.5).abs() < 1e-6 && (ball.distance(Vec3::ZERO) + 0.5).abs() < 1e-6);
        let can = GraspShape::Round { axis: 1, radius: 0.1, half: 0.3 };
        assert!((can.distance(Vec3::new(0.25, 0.0, 0.0)) - 0.15).abs() < 1e-6, "off its side");
        assert!((can.distance(Vec3::new(0.0, 0.5, 0.0)) - 0.2).abs() < 1e-6, "off its end");
        assert!((can.distance(Vec3::new(0.05, 0.0, 0.0)) + 0.05).abs() < 1e-6, "inside");
        assert!((can.distance(Vec3::new(0.4, 0.7, 0.0)) - 0.5).abs() < 1e-6, "off its rim");
        let slab = GraspShape::Boxed { half: Vec3::new(0.2, 0.05, 0.1) };
        assert!((slab.distance(Vec3::new(0.0, 0.15, 0.0)) - 0.1).abs() < 1e-6 && slab.distance(Vec3::ZERO) < 0.0);
        assert_eq!((can.support(Vec3::Y), can.support(Vec3::X), slab.support(Vec3::Z)), (0.3, 0.1, 0.1));
        let faces: Arc<[Vec3]> = [Vec3::X, Vec3::NEG_X, Vec3::Y].into();
        let cloud = GraspShape::Cloud { points: faces.clone(), normals: faces, scale: Vec3::splat(2.0) };
        assert!((cloud.distance(Vec3::new(2.5, 0.0, 0.0)) - 0.5).abs() < 1e-6 && (cloud.distance(Vec3::new(1.5, 0.0, 0.0)) + 0.5).abs() < 1e-6);
        assert_eq!((cloud.support(Vec3::X), cloud.support(Vec3::NEG_Z)), (2.0, 0.0));
    }

    #[test]
    fn a_grasp_measures_in_the_wrists_frame() {
        let grasp = HandGrasp { shape: GraspShape::Round { axis: 1, radius: 0.1, half: 0.3 }, position: Vec3::new(0.0, -0.2, -0.3), rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) };
        // The can lies along the wrist's X: a point beside it along X is off its end.
        assert!((grasp.distance(Vec3::new(0.5, -0.2, -0.3)) - 0.2).abs() < 1e-5);
        assert!((grasp.distance(Vec3::new(0.0, 0.0, -0.3)) - 0.1).abs() < 1e-5);
    }
}
