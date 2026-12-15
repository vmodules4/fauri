//! One fingertip's swipe over a surface, as positions along its axis over time: when it swipes,
//! and while it counts as swiping (its taps do not count).

use super::SwipeSettings;

/// One fingertip's swipe over a [`Swipeable`](super::Swipeable) surface.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Track {
    /// Where (along the axis) and when it started.
    start: Option<(f32, f32)>,
    /// It swiped: nothing more until the finger leaves.
    spent: bool,
    /// When the fingertip was last on the surface.
    seen: f32,
    /// Until when it counts as swiping (it moved across the surface): no tap.
    swiping_until: f32,
}

impl Track {
    /// Follows the fingertip at `along` (its position along the surface's axis, world units) at
    /// `now`, or `None` when it is not on the surface. Lengths are `settings`' times `scale`.
    /// Returns a swipe's sign: `true` along the axis, `false` against it.
    pub fn step(&mut self, along: Option<f32>, now: f32, settings: &SwipeSettings, scale: f32) -> Option<bool> {
        // Off the surface for longer than a gap: the next touch starts anew.
        if now - self.seen > settings.gap_seconds {
            (self.start, self.spent) = (None, false);
        }
        let along = along?;
        self.seen = now;
        if self.start.is_some_and(|(from, _)| (along - from).abs() >= settings.tap_slop * scale) {
            self.swiping_until = now + settings.tap_after_swipe_seconds;
        }
        if self.spent {
            return None;
        }
        let (from, since) = *self.start.get_or_insert((along, now));
        if now - since > settings.seconds {
            self.start = Some((along, now));
            return None;
        }
        let moved = along - from;
        if moved.abs() < settings.distance * scale {
            return None;
        }
        self.spent = true;
        self.swiping_until = now + settings.tap_after_swipe_seconds;
        Some(moved > 0.0)
    }

    /// Whether the fingertip is (or just was) swiping: its taps do not count.
    pub fn swiping(&self, now: f32) -> bool {
        now < self.swiping_until
    }

    /// Until when it counts as swiping.
    pub fn swiping_until(&self) -> f32 {
        self.swiping_until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> SwipeSettings {
        SwipeSettings { distance: 0.1, tap_slop: 0.02, ..SwipeSettings::default() }
    }

    /// Against the axis, then along it, once per swipe (a brief lift does not end it), and a
    /// fingertip that moved taps nothing for a while; slow drifts do not swipe.
    #[test]
    fn a_fingertip_across_the_surface_swipes_once() {
        let s = settings();
        let mut track = Track::default();
        assert_eq!(track.step(Some(0.3), 0.0, &s, 1.0), None);
        assert!(!track.swiping(0.0), "touched, not moved: may be a tap");
        assert_eq!(track.step(Some(0.25), 0.1, &s, 1.0), None);
        assert!(track.swiping(0.1), "moved: no tap");
        assert_eq!(track.step(Some(0.19), 0.2, &s, 1.0), Some(false));
        assert_eq!(track.step(Some(0.0), 0.3, &s, 1.0), None, "one swipe per touch");
        assert_eq!(track.step(None, 0.4, &s, 1.0), None);
        assert_eq!(track.step(Some(-0.1), 0.5, &s, 1.0), None, "briefly off: the same swipe");
        assert!(track.swiping(0.8), "no tap just after a swipe");
        assert_eq!(track.step(None, 0.6, &s, 1.0), None);
        assert_eq!(track.step(Some(0.0), 1.0, &s, 1.0), None);
        assert!(!track.swiping(1.2));
        assert_eq!(track.step(Some(0.11), 1.1, &s, 1.0), Some(true));

        let mut slow = Track::default();
        for (i, along) in [0.0, 0.04, 0.08, 0.12].into_iter().enumerate() {
            assert_eq!(slow.step(Some(along), i as f32 * 0.4, &s, 1.0), None, "a drift");
        }
    }

    /// Lengths are a real hand's: in a world three times the player, three times as far.
    #[test]
    fn lengths_scale_with_the_viewer() {
        let s = settings();
        let mut track = Track::default();
        track.step(Some(0.0), 0.0, &s, 3.0);
        assert_eq!(track.step(Some(0.25), 0.1, &s, 3.0), None);
        assert_eq!(track.step(Some(0.31), 0.2, &s, 3.0), Some(true));
    }
}
