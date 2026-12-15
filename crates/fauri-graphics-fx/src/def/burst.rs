//! A burst: a number of particles born at once, each drawing its own values from the ranges.

use serde::Deserialize;

use super::{Paint, Range};

/// Per particle: a direction is drawn from `shape`; the particle is born `start` along it and
/// flies off along it at `speed`. Everything else is added on top.
#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct BurstDef {
    pub count: u32,
    /// Name from the table's `textures`: a flat sprite facing the viewer (+z).
    pub texture: String,
    /// Name from the table's `meshes`: a solid fragment instead of a sprite, drawn with the
    /// fragment material of the `FxCall::tint` code (`FxLook::shard`; `color`, `alpha`, `blend` do not apply).
    pub mesh: String,
    /// Alpha-blended instead of additive.
    pub blend: bool,
    pub color: Paint,
    pub alpha: f32,
    pub shape: Shape,
    /// Distance from the centre at birth, along the direction.
    pub start: Range,
    /// Spread `start` evenly over the area between its bounds rather than evenly by distance.
    pub fill: bool,
    /// Per-axis multiplier of the birth offset (an oval instead of a circle).
    pub squash: [f32; 3],
    /// Birth offset against the direction of travel of the flight that sheds this burst.
    pub back: f32,
    pub speed: Range,
    /// A second, independent factor of `speed`.
    pub speed_mul: Range,
    /// Velocity against the direction of travel of the flight that sheds this burst.
    pub back_speed: f32,
    /// Extra velocity along x, y, z.
    pub push: [Range; 3],
    /// Constant acceleration.
    pub gravity: [f32; 3],
    /// Fraction of velocity lost per second.
    pub drag: f32,
    /// Seconds before the particle appears.
    pub delay: Range,
    /// Added to `delay`, taken in turn by the particles (two values: every other particle).
    pub delay_cycle: Vec<f32>,
    pub life: Range,
    /// Size factor at birth and at death.
    pub over_life: (f32, f32),
    pub size: Range,
    /// Width and height instead of `size`, when not zero.
    pub size_xy: [f32; 2],
    /// Roll about the view axis, radians per second.
    pub roll: Range,
    /// Tumbling, radians per second, drawn for each axis.
    pub tumble: Range,
    /// Orientation at birth, radians, drawn for each axis.
    pub facing: Range,
    /// The long side follows the velocity.
    pub stretched: bool,
    /// What is multiplied by `FxCall::scale`.
    pub scaled: Vec<Scaled>,
}

impl Default for BurstDef {
    fn default() -> Self {
        Self {
            count: 1,
            texture: String::new(),
            mesh: String::new(),
            blend: false,
            color: Paint::default(),
            alpha: 1.0,
            shape: Shape::Ring,
            start: Range::ZERO,
            fill: false,
            squash: [1.0; 3],
            back: 0.0,
            speed: Range::ZERO,
            speed_mul: Range::ONE,
            back_speed: 0.0,
            push: [Range::ZERO; 3],
            gravity: [0.0; 3],
            drag: 0.0,
            delay: Range::ZERO,
            delay_cycle: Vec::new(),
            life: Range::ONE,
            over_life: (1.0, 0.0),
            size: Range::ONE,
            size_xy: [0.0; 2],
            roll: Range::ZERO,
            tumble: Range::ZERO,
            facing: Range::ZERO,
            stretched: false,
            scaled: Vec::new(),
        }
    }
}

/// Where the directions of a burst point.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Default)]
pub enum Shape {
    /// Any direction in the x / y plane.
    #[default]
    Ring,
    /// Any direction in space, its z multiplied by this (below 1: flattened towards the x / y plane).
    Sphere(f32),
    /// A direction in the x / y plane lifted towards the viewer by this much (a cone).
    Lifted(f32),
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scaled {
    Start,
    Speed,
    Size,
}
