//! A hand's recent path, and how fast it was going when it let go.

use std::collections::VecDeque;

use bevy::prelude::*;

use super::GrabSettings;

/// Two samples closer in time than this say nothing of a speed.
const MIN_SECONDS: f32 = 1e-3;
/// What the hand did at this share of its fastest or faster has a say in where a throw goes.
const FAST_SHARE: f32 = 0.6;
/// How much going the way the player looks counts for, against agreeing with the rest.
const TOWARD_WEIGHT: f32 = 0.25;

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

    /// The velocity of a throw let go at `now`. A hand is seen to open late, when it already
    /// slows down, and a single frame's step is noise, so the hand's velocities over every
    /// [`GrabSettings::span_seconds`] ending in the last [`GrabSettings::peak_seconds`] are
    /// taken. The fastest of them is the noisiest: it throws harder than was meant and not
    /// quite where. The throw is the one among the fast ones ([`FAST_SHARE`] of the fastest
    /// or faster) that the others agree with most, as fast as it went.
    pub fn velocity(&self, now: f32, settings: &GrabSettings) -> Vec3 {
        self.thrown(now, settings, None)
    }

    /// [`Self::velocity`], with the way the player looks (`toward`) helping to choose among
    /// the fast ones: a throw is mostly meant to go where one looks.
    pub fn thrown(&self, now: f32, settings: &GrabSettings, toward: Option<Vec3>) -> Vec3 {
        let mut spans = Vec::new();
        for (index, (until, to)) in self.samples.iter().enumerate() {
            if now - until > settings.peak_seconds {
                continue;
            }
            let Some((since, from)) = self.samples.iter().take(index).find(|(since, _)| until - since <= settings.span_seconds) else { continue };
            if until - since >= MIN_SECONDS {
                spans.push((to - from) / (until - since));
            }
        }
        let fastest = spans.iter().map(|velocity| velocity.length()).fold(0.0, f32::max);
        if fastest <= 0.0 {
            return Vec3::ZERO;
        }
        spans.retain(|velocity| velocity.length() >= fastest * FAST_SHARE);
        let toward = toward.and_then(Vec3::try_normalize);
        let cost = |velocity: &Vec3| {
            let apart = spans.iter().map(|other| other.distance_squared(*velocity)).sum::<f32>() / (spans.len() as f32 * fastest * fastest);
            apart - toward.map_or(0.0, |toward| TOWARD_WEIGHT * velocity.normalize_or_zero().dot(toward))
        };
        spans.iter().min_by(|a, b| cost(a).total_cmp(&cost(b))).copied().unwrap_or(Vec3::ZERO)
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

    /// A swing that peaks and then slows before the fingers are seen to open is thrown as it
    /// went about its peak, measured over several frames: not at its one fastest moment.
    #[test]
    fn a_throw_goes_as_the_swing_went_about_its_peak() {
        let motion = path(&[(0.00, 0.0), (0.02, 0.02), (0.04, 0.10), (0.06, 0.20), (0.08, 0.30), (0.10, 0.33), (0.12, 0.34)]);
        let velocity = motion.velocity(0.12, &GrabSettings::default());
        assert!(velocity.x > 3.2 && velocity.x < 4.0 && velocity.yz() == Vec2::ZERO, "{velocity}");
        assert_eq!(motion.latest(), Some(Vec3::X * 0.34));
    }

    /// A frame of noise at the end of a swing does not turn the throw: it goes the way most of
    /// the swing went, and of two ways as likely, the one the player looks.
    #[test]
    fn a_throw_goes_the_way_the_swing_agrees_on() {
        let mut motion = Motion::default();
        let settings = GrabSettings::default();
        for step in 0..7 {
            let noise = if step == 6 { Vec3::Y * 0.05 } else { Vec3::ZERO };
            motion.push(step as f32 * 0.014, Vec3::X * step as f32 * 0.06 + noise, &settings);
        }
        let velocity = motion.velocity(0.084, &settings);
        assert!(velocity.normalize().x > 0.999 && velocity.length() > 4.2, "{velocity}");
        let mut split = Motion::default();
        for (time, at) in [(0.0, Vec3::ZERO), (0.05, Vec3::X * 0.2), (0.1, Vec3::new(0.2, 0.0, 0.2))] {
            split.push(time, at, &settings);
        }
        assert!(split.thrown(0.1, &settings, Some(Vec3::Z)).z > 3.9 && split.thrown(0.1, &settings, Some(Vec3::X)).x > 3.9);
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
