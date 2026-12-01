//! A disc in world XZ that both materials can clip to: what is drawn is where
//!
//! ```text
//! ratio  = distance(xz, centre) / max(radius, 1e-5)
//! shaped = ratio ^ power
//! value  = [shaped <= 1] * [radius >= 1e-5] * smoothstep(remap_min, remap_max, shaped)
//! drawn  = value >= cutoff
//! ```
//!
//! `smoothstep` is the Hermite curve over `t = saturate((x - min) / (max - min))`, so a
//! `remap_min` above `remap_max` makes it fall from the centre outwards. A radius of zero
//! draws nothing; a disabled mask draws everything.

use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct DiscMask {
    pub enabled: bool,
    /// World X and Z of the centre.
    pub center: Vec2,
    pub radius: f32,
    pub power: f32,
    pub remap_min: f32,
    pub remap_max: f32,
    pub cutoff: f32,
}

impl Default for DiscMask {
    /// Disabled: nothing is clipped.
    fn default() -> Self {
        Self { enabled: false, center: Vec2::ZERO, radius: 0.0, power: 1.0, remap_min: 0.0, remap_max: 1.0, cutoff: 0.5 }
    }
}

/// `smoothstep` as HLSL defines it (any order of the edges).
pub fn smoothstep(min: f32, max: f32, x: f32) -> f32 {
    let t = ((x - min) / (max - min)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl DiscMask {
    /// The mask's value at a world XZ point (see the module docs).
    pub fn value(&self, xz: Vec2) -> f32 {
        let ratio = xz.distance(self.center) / self.radius.max(1e-5);
        let shaped = ratio.powf(self.power);
        let inside = if shaped <= 1.0 && self.radius >= 1e-5 { 1.0 } else { 0.0 };
        inside * smoothstep(self.remap_min, self.remap_max, shaped)
    }

    /// Whether a world XZ point is drawn.
    pub fn draws(&self, xz: Vec2) -> bool {
        !self.enabled || self.value(xz) >= self.cutoff
    }

    /// The shader's two vectors: (centre x, centre z, radius, power) and
    /// (remap min, remap max, cutoff, enabled).
    pub fn uniform(&self) -> [Vec4; 2] {
        [
            Vec4::new(self.center.x, self.center.y, self.radius, self.power),
            Vec4::new(self.remap_min, self.remap_max, self.cutoff, if self.enabled { 1.0 } else { 0.0 }),
        ]
    }
}
