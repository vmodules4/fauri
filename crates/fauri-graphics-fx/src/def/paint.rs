//! How a particle or a glow gets its colour.

use serde::Deserialize;

use super::Range;

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub enum Paint {
    /// Red, green, blue; each a value or a range drawn per particle.
    Rgb(Range, Range, Range),
    /// The colour of the code passed as `FxCall::tint` (`FxLook::tint`), mixed towards white by
    /// this much (0 = that colour, 0.5 = half way to white).
    Tint(f32),
    /// The table's `rainbow` steps spread across the burst (first particle = first step); the
    /// number is a random shift per particle, in turns of the whole rainbow (1 = any step).
    Rainbow(f32),
    /// A random point between two colours, per particle.
    Ramp([f32; 3], [f32; 3]),
}

impl Default for Paint {
    fn default() -> Self {
        Self::Rgb(Range::ONE, Range::ONE, Range::ONE)
    }
}

/// A saturated six-step rainbow, used when the table
/// has none of its own.
pub fn default_rainbow() -> Vec<[f32; 3]> {
    vec![[1.0, 0.217, 0.39], [1.0, 0.923, 0.173], [0.251, 1.0, 0.204], [0.167, 0.812, 1.0], [0.4, 0.204, 1.0], [0.994, 0.217, 1.0]]
}

/// Step `t` (in turns) of a stepped rainbow.
pub fn rainbow(steps: &[[f32; 3]], t: f32) -> [f32; 3] {
    if steps.is_empty() {
        return [1.0; 3];
    }
    steps[((t.fract() * steps.len() as f32) as usize).min(steps.len() - 1)]
}
