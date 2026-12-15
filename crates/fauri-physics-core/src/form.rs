//! What a body is shaped like for its flight: a ball, a round thing (a bottle, a can: a
//! cylinder) or a box. The shape says how far the body reaches against a surface, how it lies
//! stable on a floor and whether it rolls.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

/// A round thing leaning less than this (radians) from upright stands up; more, and it falls
/// on its side.
const STANDS_WITHIN: f32 = 0.35;
/// A round thing rolls once it lies within this angle (radians) of flat.
const ROLLS_WITHIN: f32 = 0.2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    Ball { radius: f32 },
    /// Round about `axis` (0, 1, 2: x, y, z of the body), `half` long along it.
    Round { axis: usize, radius: f32, half: f32 },
    Boxed { half: Vec3 },
}

/// How a body on a floor moves on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ground {
    /// It falls over about this axis (world) by `lean` (radians) to lie stable.
    pub turn: Vec3,
    pub lean: f32,
    /// The spin of its rolling at its speed (world); zero for what does not roll.
    pub roll: Vec3,
    /// How much of its motion is rolling rather than sliding, 0 to 1.
    pub rolling: f32,
}

impl Form {
    /// A cylinder in a box that is `half` in each direction: round about the axis whose two
    /// other sides are the most alike.
    pub fn round(half: Vec3) -> Self {
        let others = |axis: usize| (half[(axis + 1) % 3], half[(axis + 2) % 3]);
        let uneven = |axis: usize| (others(axis).0 - others(axis).1).abs();
        let axis = (0..3).min_by(|a, b| uneven(*a).total_cmp(&uneven(*b))).unwrap_or(1);
        Self::Round { axis, radius: (others(axis).0 + others(axis).1) * 0.5, half: half[axis] }
    }

    /// How far it reaches from its centre against a surface whose normal, in the body's own
    /// space, is `normal`.
    pub fn support(&self, normal: Vec3) -> f32 {
        match *self {
            Self::Ball { radius } => radius,
            Self::Round { axis, radius, half } => half * normal[axis].abs() + radius * (1.0 - normal[axis] * normal[axis]).max(0.0).sqrt(),
            Self::Boxed { half } => normal.abs().dot(half),
        }
    }

    /// Its thinnest half.
    pub fn thin(&self) -> f32 {
        match *self {
            Self::Ball { radius } => radius,
            Self::Round { radius, half, .. } => radius.min(half),
            Self::Boxed { half } => half.min_element(),
        }
    }

    /// Its furthest reach from its centre.
    pub fn reach(&self) -> f32 {
        match *self {
            Self::Ball { radius } => radius,
            Self::Round { radius, half, .. } => radius.hypot(half),
            Self::Boxed { half } => half.length(),
        }
    }

    /// How it moves on, turned by `rotation` on a floor with the normal `floor`, at `velocity`.
    pub fn ground(&self, rotation: Quat, floor: Vec3, velocity: Vec3) -> Ground {
        // The spin of a wheel of this radius rolling at this speed.
        let wheel = |radius: f32| floor.cross(velocity) / radius.max(1e-3);
        match *self {
            Self::Ball { radius } => Ground { turn: Vec3::ZERO, lean: 0.0, roll: wheel(radius), rolling: 1.0 },
            Self::Round { axis, radius, .. } => {
                let along = rotation * Vec3::AXES[axis];
                let along = if along.dot(floor) < 0.0 { -along } else { along };
                let upright = along.angle_between(floor);
                if upright < STANDS_WITHIN {
                    return Ground { turn: along.cross(floor).normalize_or_zero(), lean: upright, roll: Vec3::ZERO, rolling: 0.0 };
                }
                let (turn, lean) = (floor.cross(along).normalize_or_zero(), FRAC_PI_2 - upright);
                if lean > ROLLS_WITHIN {
                    return Ground { turn, lean, roll: Vec3::ZERO, rolling: 0.0 };
                }
                // Lying: it rolls across its axis and slides along it.
                let rolling = velocity.try_normalize().map_or(0.0, |heading| heading.dot(turn).abs());
                Ground { turn, lean, roll: along * wheel(radius).dot(along), rolling }
            }
            Self::Boxed { .. } => {
                let side = Vec3::AXES
                    .map(|axis| rotation * axis)
                    .map(|axis| if axis.dot(floor) < 0.0 { -axis } else { axis })
                    .into_iter()
                    .max_by(|a, b| a.dot(floor).total_cmp(&b.dot(floor)))
                    .unwrap_or(floor);
                Ground { turn: side.cross(floor).normalize_or_zero(), lean: side.angle_between(floor), roll: Vec3::ZERO, rolling: 0.0 }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTTLE: Vec3 = Vec3::new(0.12, 0.25, 0.12);

    #[test]
    fn a_bottle_is_round_about_its_long_axis_and_reaches_as_a_cylinder_does() {
        let bottle = Form::round(BOTTLE);
        assert_eq!(bottle, Form::Round { axis: 1, radius: 0.12, half: 0.25 });
        assert!((bottle.support(Vec3::Y) - 0.25).abs() < 1e-6 && (bottle.support(Vec3::X) - 0.12).abs() < 1e-6);
        // Along a diagonal across its axis a cylinder is no thicker, a box would be.
        let diagonal = Vec3::new(1.0, 0.0, 1.0).normalize();
        assert!((bottle.support(diagonal) - 0.12).abs() < 1e-6);
        assert!(Form::Boxed { half: BOTTLE }.support(diagonal) > 0.16);
        assert_eq!(Form::Ball { radius: 0.4 }.support(diagonal), 0.4);
        assert_eq!((bottle.thin(), bottle.reach()), (0.12, 0.12f32.hypot(0.25)));
    }

    /// The lean left after the form has turned by its own `turn` and `lean`.
    fn after(form: Form, rotation: Quat) -> f32 {
        let ground = form.ground(rotation, Vec3::Y, Vec3::ZERO);
        form.ground(Quat::from_axis_angle(ground.turn, ground.lean) * rotation, Vec3::Y, Vec3::ZERO).lean
    }

    #[test]
    fn a_bottle_nearly_upright_stands_up_and_a_leaning_one_falls_on_its_side() {
        let bottle = Form::round(BOTTLE);
        let nearly = bottle.ground(Quat::from_rotation_z(0.2), Vec3::Y, Vec3::ZERO);
        assert!((nearly.lean - 0.2).abs() < 1e-4 && nearly.roll == Vec3::ZERO);
        let leaning = bottle.ground(Quat::from_rotation_z(0.6), Vec3::Y, Vec3::ZERO);
        assert!((leaning.lean - (FRAC_PI_2 - 0.6)).abs() < 1e-4, "{leaning:?}");
        for lean in [0.2, 0.6, -0.9, 2.8] {
            assert!(after(bottle, Quat::from_rotation_z(lean) * Quat::from_rotation_x(0.4 * lean)) < 1e-3, "{lean}");
            assert!(after(Form::Boxed { half: BOTTLE }, Quat::from_rotation_z(lean)) < 1e-3, "{lean}");
        }
    }

    #[test]
    fn a_lying_bottle_rolls_across_its_axis_and_slides_along_it() {
        let bottle = Form::round(BOTTLE);
        // Lying along x.
        let lying = Quat::from_rotation_z(FRAC_PI_2);
        let across = bottle.ground(lying, Vec3::Y, Vec3::new(0.0, 0.0, 1.2));
        assert!((across.rolling - 1.0).abs() < 1e-4 && (across.roll - Vec3::new(10.0, 0.0, 0.0)).length() < 1e-3, "{across:?}");
        let along = bottle.ground(lying, Vec3::Y, Vec3::new(1.2, 0.0, 0.0));
        assert!(along.rolling < 1e-4 && along.roll.length() < 1e-4, "{along:?}");
        // A ball rolls any way: forward along z is a spin about x.
        let ball = Form::Ball { radius: 0.4 }.ground(Quat::IDENTITY, Vec3::Y, Vec3::new(0.0, 0.0, 2.0));
        assert!((ball.roll - Vec3::new(5.0, 0.0, 0.0)).length() < 1e-4 && ball.lean == 0.0 && ball.rolling == 1.0);
    }
}
