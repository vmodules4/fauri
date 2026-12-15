//! Up to two discs in world XZ that both materials can clip to: what is drawn is where
//!
//! ```text
//! ratio  = distance(xz, centre) / max(radius, 1e-5)
//! shaped = ratio ^ power
//! disc   = [shaped <= 1] * [radius >= 1e-5] * smoothstep(remap_min, remap_max, shaped)
//! value  = max(disc of the first, disc of the second)
//! drawn  = value >= cutoff
//! ```
//!
//! Both discs share the shape (power, remap, cutoff); the second is off with radius 0.
//!
//! With a [`Sphere`] the two are balls instead, around `(centre.x, height, centre.y)`, and fade
//! rather than cut: full inside `inner * radius` of the centre, nothing beyond `radius`, a
//! smoothstep between ([`DiscMask::fade`]). Lines are dimmed by the fade (on the Blind's black
//! the fade is a glow coming up as the hand comes close); a fill is drawn wherever it is above
//! zero, its cut line along the balls' surface. The shape fields are not used then.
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
    /// The second disc (radius 0: none).
    pub second_center: Vec2,
    pub second_radius: f32,
    pub power: f32,
    pub remap_min: f32,
    pub remap_max: f32,
    pub cutoff: f32,
    /// Balls that fade instead of discs that cut.
    pub sphere: Option<Sphere>,
}

/// The balls of a [`DiscMask`]: the height of each centre and where the fade starts.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Sphere {
    pub height: f32,
    pub second_height: f32,
    /// The fraction of the radius drawn in full.
    pub inner: f32,
}

/// Below this a faded point is not drawn.
pub const FADE_MIN: f32 = 1.0 / 255.0;

impl Default for DiscMask {
    /// Disabled: nothing is clipped.
    fn default() -> Self {
        Self { enabled: false, center: Vec2::ZERO, radius: 0.0, second_center: Vec2::ZERO, second_radius: 0.0, power: 1.0, remap_min: 0.0, remap_max: 1.0, cutoff: 0.5, sphere: None }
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
        self.disc(xz, self.center, self.radius).max(self.disc(xz, self.second_center, self.second_radius))
    }

    fn disc(&self, xz: Vec2, center: Vec2, radius: f32) -> f32 {
        let ratio = xz.distance(center) / radius.max(1e-5);
        let shaped = ratio.powf(self.power);
        let inside = if shaped <= 1.0 && radius >= 1e-5 { 1.0 } else { 0.0 };
        inside * smoothstep(self.remap_min, self.remap_max, shaped)
    }

    /// Whether a world XZ point is drawn (discs).
    pub fn draws(&self, xz: Vec2) -> bool {
        !self.enabled || self.value(xz) >= self.cutoff
    }

    /// How strongly a world point is drawn, 0 to 1: 1 everywhere when disabled; the discs' cut
    /// as 0 or 1; the balls' fade.
    pub fn fade(&self, world: Vec3) -> f32 {
        if !self.enabled {
            return 1.0;
        }
        let Some(sphere) = self.sphere else { return if self.draws(world.xz()) { 1.0 } else { 0.0 } };
        let ball = |center: Vec2, height: f32, radius: f32| {
            if radius < 1e-5 {
                return 0.0;
            }
            let distance = world.distance(Vec3::new(center.x, height, center.y));
            1.0 - smoothstep(sphere.inner * radius, radius, distance)
        };
        ball(self.center, sphere.height, self.radius).max(ball(self.second_center, sphere.second_height, self.second_radius))
    }

    /// The shader's four vectors: (centre x, centre z, radius, power),
    /// (remap min, remap max, cutoff, enabled), the second disc (centre x, centre z, radius, 0)
    /// and the balls (height, second height, 1 for balls, inner).
    pub fn uniform(&self) -> [Vec4; 4] {
        let sphere = self.sphere.map_or(Vec4::ZERO, |sphere| Vec4::new(sphere.height, sphere.second_height, 1.0, sphere.inner));
        [
            Vec4::new(self.center.x, self.center.y, self.radius, self.power),
            Vec4::new(self.remap_min, self.remap_max, self.cutoff, if self.enabled { 1.0 } else { 0.0 }),
            Vec4::new(self.second_center.x, self.second_center.y, self.second_radius, 0.0),
            sphere,
        ]
    }
}
