//! A hand's recent path, and how fast it was going when it let go.

use std::collections::VecDeque;

use bevy::prelude::*;

use super::GrabSettings;

/// Two samples closer in time than this say nothing of a speed.
const MIN_SECONDS: f32 = 1e-3;

/// Where a hand was over the last moments (world positions with their times).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    samples: VecDeque<(f32, Vec3)>,
}

impl Motion {
    /// The hand is at `at` at `now`; what is older than [`GrabSettings::keep_seconds`] goes.
    pub fn push(&mut self, now: f32, at: Vec3, settings: &GrabSettings) {
        self.samples.push_back((now, at));
        while self.samples.front().is_some_and(|(then, _)| now - then > settings.keep_seconds) {
            self.samples.pop_front();
        }
    }

    /// Where the hand was last seen.
    pub fn latest(&self) -> Option<Vec3> {
        self.samples.back().map(|(_, at)| *at)
    }

    /// The velocity of a throw let go at `now`: the fastest the hand went over any
    /// [`GrabSettings::span_seconds`] ending in the last [`GrabSettings::peak_seconds`]. A hand
    /// is seen to open late, when it already slows down, and a single frame's step is noise.
    pub fn velocity(&self, now: f32, settings: &GrabSettings) -> Vec3 {
        let mut best = Vec3::ZERO;
        for (index, (until, to)) in self.samples.iter().enumerate() {
            if now - until > settings.peak_seconds {
                continue;
            }
            let Some((since, from)) = self.samples.iter().take(index).find(|(since, _)| until - since <= settings.span_seconds) else { continue };
            if until - since < MIN_SECONDS {
                continue;
            }
            let velocity = (to - from) / (until - since);
            if velocity.length_squared() > best.length_squared() {
                best = velocity;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(points: &[(f32, f32)]) -> Motion {
        let mut motion = Motion::default();
        for (time, x) in points {
            motion.push(*time, Vec3::X * *x, &GrabSettings::default());
        }
        motion
    }

    /// A swing that peaks and then slows before the fingers are seen to open is thrown at its
    /// peak, measured over several frames.
    #[test]
    fn a_throw_goes_at_the_peak_of_the_swing() {
        let motion = path(&[(0.00, 0.0), (0.02, 0.02), (0.04, 0.10), (0.06, 0.20), (0.08, 0.30), (0.10, 0.33), (0.12, 0.34)]);
        let velocity = motion.velocity(0.12, &GrabSettings::default());
        assert!((velocity.x - 14.0 / 3.0).abs() < 1e-3, "{velocity}");
        assert_eq!(motion.latest(), Some(Vec3::X * 0.34));
    }

    /// A hand that stood still for a while drops what it holds, whatever it did before.
    #[test]
    fn a_still_hand_has_no_speed() {
        let motion = path(&[(0.00, 0.0), (0.02, 0.2), (0.20, 0.2), (0.22, 0.2), (0.24, 0.2)]);
        assert_eq!(motion.velocity(0.24, &GrabSettings::default()), Vec3::ZERO);
        assert_eq!(Motion::default().velocity(1.0, &GrabSettings::default()), Vec3::ZERO);
    }

    #[test]
    fn old_samples_go() {
        let motion = path(&[(0.0, 0.0), (0.1, 1.0), (1.0, 2.0)]);
        assert_eq!(motion.samples.len(), 1);
    }
}
