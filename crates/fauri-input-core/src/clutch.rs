//! When a tracked hand takes hold and when it lets go, from how far it pinches, how its
//! fingers are curled, and how far it squeezes a controller's grip ([`ViewerHand`](crate::ViewerHand)
//! has all three). An application keeps a [`Clutch`] per hand, feeds it every frame and asks
//! it; what the hand takes, and what happens to it then, is the application's.
//!
//! * **Taking** is a deliberate close: a pinch (or a controller's trigger) pressed nearly
//!   shut, a controller's grip squeezed, or all four fingers curled into a fist (a hand that
//!   points has its index finger out: no fist). A hand that
//!   has closed takes nothing more until it has opened again ([`Clutch::closing`] is the
//!   moment it closes).
//! * **Holding** forgives: hand tracking is noisy in a swing (fingers hide behind the hand),
//!   so what is measured is smoothed over [`SMOOTH_SECONDS`]; a finger holds until it has
//!   opened to [`FIST_KEEPS`] of the tightest it was, a fist while [`FIST_FINGERS`] of its
//!   four fingers do (a pinch: until it has opened to [`HOLD_PINCH`]), and the hand has let go
//!   only once it has not held for [`LOOSE_SECONDS`] on end - a few bad frames open nothing.
//!   That is late for a throw, which is why a throw goes as the hand went before
//!   ([`Motion`](crate::Motion)). The other way of holding does not count: fingers that stay
//!   bent while a pinch opens, as they do, hold nothing.
//! * A hand that is not seen (or not seen well) changes nothing: it is still closed, or still
//!   open; nor does the first frame it is seen again count toward letting go.
//! * **Fingers that cannot have moved so** say nothing either. A headset reports a finger it
//!   has lost sight of as confidently as one it sees, but such a finger jumps: a frame in
//!   which a finger's curl changes faster than [`FINGER_RATE`] ([`Clutch::jumped`]) neither
//!   closes a fist nor counts toward opening one. A real hand opens slower than that.

/// A pinch (0 open to 1 closed) this far closed takes, and holds until it opens to the other.
const TAKE_PINCH: f32 = 0.85;
const HOLD_PINCH: f32 = 0.55;
/// A fist takes when the least curled of the four fingers is curled this far.
const TAKE_FIST: f32 = 0.55;
/// A finger of a fist holds while its curl is this share of the most it was, and no less than
/// [`HOLD_FIST`]; a fist, while this many of its four fingers do.
const FIST_KEEPS: f32 = 0.7;
const HOLD_FIST: f32 = 0.25;
const FIST_FINGERS: usize = 2;
/// A hand has let go once it has not held for this long on end (seconds).
const LOOSE_SECONDS: f32 = 0.04;
/// A controller's grip squeezed this far takes, and holds until it is let out to the other.
const TAKE_GRIP: f32 = 0.6;
const HOLD_GRIP: f32 = 0.3;
/// A hand is open again, ready to take, below these.
const OPEN_PINCH: f32 = 0.5;
const OPEN_FIST: f32 = 0.35;
const OPEN_GRIP: f32 = 0.25;
/// No finger curls or opens faster than this (its whole range, times a second): a fist opens
/// in about 0.08 s at the fastest, and tracking that lost a finger moves it at once.
const FINGER_RATE: f32 = 25.0;
/// What is measured is smoothed over about this long (seconds).
const SMOOTH_SECONDS: f32 = 0.02;

/// How a hand holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    Pinch,
    Fist,
    /// A controller's grip button.
    Grip,
}

/// One hand's closing, frame by frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Clutch {
    /// Smoothed: the pinch, and the curls of the four fingers (index to little).
    pinch: f32,
    fingers: [f32; 4],
    /// A controller's grip, as it is: a button is not noisy.
    grip: f32,
    /// The most each finger was curled since the hand closed.
    most: [f32; 4],
    /// The hand has closed and not opened since; `closing`: it closed this frame.
    closed: bool,
    closing: Option<Hold>,
    /// For how long on end the pinch and the fist have not held (seconds).
    loose: [f32; 2],
    /// The hand was seen a frame ago, with these curls; `jumped`: no finger can have got
    /// from them to this frame's.
    seen: bool,
    last: [f32; 4],
    jumped: bool,
}

impl Clutch {
    /// The next frame, `delta` seconds on: the hand pinches this far, squeezes a controller's
    /// grip this far and has these curls (thumb to little); `None` curls: the fingers are not
    /// seen.
    pub fn next(mut self, pinch: f32, grip: f32, curls: Option<[f32; 5]>, seen: bool, delta: f32) -> Self {
        self.closing = None;
        if !seen {
            self.seen = false;
            return self;
        }
        let back = !std::mem::replace(&mut self.seen, true);
        let fingers = curls.map_or([0.0; 4], |curls| [curls[1], curls[2], curls[3], curls[4]]);
        self.jumped = !back && curls.is_some() && fingers.iter().zip(self.last).any(|(now, was)| (now - was).abs() > FINGER_RATE * delta);
        self.last = fingers;
        let least = if self.jumped { 0.0 } else { fingers.into_iter().fold(1.0, f32::min) };
        let share = 1.0 - (-delta / SMOOTH_SECONDS).exp();
        self.pinch += (pinch - self.pinch) * share;
        if !self.jumped {
            for (smooth, finger) in self.fingers.iter_mut().zip(fingers) {
                *smooth += (finger - *smooth) * share;
            }
        }
        self.grip = grip;
        if self.closed {
            for (most, finger) in self.most.iter_mut().zip(self.fingers) {
                *most = most.max(finger);
            }
            self.closed = self.pinch >= OPEN_PINCH || self.fingers.iter().sum::<f32>() / 4.0 >= OPEN_FIST || grip >= OPEN_GRIP;
        } else if grip >= TAKE_GRIP || least >= TAKE_FIST || pinch >= TAKE_PINCH {
            // A squeezed controller curls the fingers the headset shows for it: it is the grip
            // first. A fist closes the thumb on the index finger too: it is a fist before a pinch.
            self.closing = Some(if grip >= TAKE_GRIP {
                Hold::Grip
            } else if least >= TAKE_FIST {
                Hold::Fist
            } else {
                Hold::Pinch
            });
            // It holds as it is now, whatever the smoothing still has of the open hand.
            match self.closing {
                Some(Hold::Fist) => self.fingers = fingers,
                Some(Hold::Pinch) => self.pinch = pinch,
                _ => {}
            }
            (self.closed, self.most, self.loose) = (true, if self.jumped { self.fingers } else { fingers }, [0.0; 2]);
        }
        let keeping = (0..4).filter(|finger| self.fingers[*finger] >= (self.most[*finger] * FIST_KEEPS).max(HOLD_FIST)).count();
        // The frame a hand is seen again says nothing yet of its letting go; nor do fingers
        // that jumped, of a fist's.
        let waits = [back, back || self.jumped];
        for ((loose, held), waits) in self.loose.iter_mut().zip([self.pinch >= HOLD_PINCH, keeping >= FIST_FINGERS]).zip(waits) {
            *loose = if held { 0.0 } else if waits { *loose } else { *loose + delta };
        }
        self
    }

    /// This frame's fingers cannot be where the hand's are: they were not counted.
    pub fn jumped(&self) -> bool {
        self.jumped
    }

    /// The way the hand closed this frame, if it did.
    pub fn closing(&self) -> Option<Hold> {
        self.closing
    }

    /// Whether a hand that took hold by `hold` still holds.
    pub fn holds(&self, hold: Hold) -> bool {
        match hold {
            Hold::Pinch => self.loose[0] < LOOSE_SECONDS,
            Hold::Fist => self.loose[1] < LOOSE_SECONDS,
            Hold::Grip => self.grip >= HOLD_GRIP,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 72.0;
    const FIST: Option<[f32; 5]> = Some([0.3, 0.9, 0.9, 0.9, 0.8]);
    /// The fingers as they are in a pinch, and as they point.
    const BENT: Option<[f32; 5]> = Some([0.3, 0.4, 0.5, 0.5, 0.5]);
    const POINTING: Option<[f32; 5]> = Some([0.4, 0.0, 0.9, 0.9, 0.9]);

    fn after(mut clutch: Clutch, pinch: f32, curls: Option<[f32; 5]>, frames: usize) -> Clutch {
        for _ in 0..frames {
            clutch = clutch.next(pinch, 0.0, curls, true, FRAME);
        }
        clutch
    }

    #[test]
    fn a_hand_takes_by_a_fist_or_a_pinch_once_until_it_opens() {
        let open = Clutch::default();
        assert_eq!(open.next(0.0, 0.0, FIST, true, FRAME).closing(), Some(Hold::Fist));
        assert_eq!(open.next(1.0, 0.0, BENT, true, FRAME).closing(), Some(Hold::Pinch));
        assert_eq!(open.next(1.0, 0.0, FIST, true, FRAME).closing(), Some(Hold::Fist));
        assert_eq!(open.next(0.7, 0.0, POINTING, true, FRAME).closing(), None, "pointing is no fist, a loose pinch no pinch");
        assert_eq!(open.next(1.0, 0.0, FIST, false, FRAME), open, "a hand not seen changes nothing");
        // Closed, it takes nothing more; opened and closed again, it does.
        let closed = after(open, 0.0, FIST, 5);
        assert_eq!(closed.closing(), None);
        let open = after(closed, 0.0, Some([0.0; 5]), 20);
        // Fingers that are a fist from one frame to the next were not seen to close: no fist.
        let at_once = open.next(0.0, 0.0, FIST, true, FRAME);
        assert!(at_once.jumped() && at_once.closing().is_none());
        let closing = after(after(open, 0.0, Some([0.1, 0.3, 0.3, 0.3, 0.3]), 1), 0.0, Some([0.2, 0.6, 0.6, 0.6, 0.6]), 1);
        assert_eq!(closing.closing(), Some(Hold::Fist));
    }

    #[test]
    fn a_fist_holds_through_noise_and_lets_go_half_open() {
        let held = after(Clutch::default(), 0.0, FIST, 10);
        assert!(held.holds(Hold::Fist));
        // A few bad frames of tracking and the fist again, then a loosened fist: still held.
        assert!(after(held, 0.0, Some([0.0; 5]), 2).holds(Hold::Fist) && after(after(held, 0.0, Some([0.0; 5]), 2), 0.0, FIST, 20).holds(Hold::Fist));
        assert!(after(held, 0.0, Some([0.3, 0.7, 0.7, 0.7, 0.6]), 20).holds(Hold::Fist));
        // Two fingers still on it hold it, whatever the other two are seen to do.
        assert!(after(held, 0.0, Some([0.3, 0.0, 0.9, 0.0, 0.8]), 20).holds(Hold::Fist));
        // Opened to under half of its tightest: let go, within a few frames.
        let open = Some([0.2, 0.3, 0.3, 0.3, 0.3]);
        assert!(after(held, 0.0, open, 2).holds(Hold::Fist) && !after(held, 0.0, open, 5).holds(Hold::Fist));
        assert!(held.next(1.0, 0.0, FIST, false, FRAME).holds(Hold::Fist));
        // Not seen while it opens: the frame it is seen again does not count.
        let unseen = after(held, 0.0, open, 2).next(0.0, 0.0, open, false, FRAME);
        assert!(unseen.next(0.0, 0.0, open, true, FRAME).holds(Hold::Fist) && !after(unseen, 0.0, open, 3).holds(Hold::Fist));
    }

    #[test]
    fn a_hand_that_closes_fast_holds_at_once() {
        let taken = Clutch::default().next(0.0, 0.0, FIST, true, FRAME);
        assert!(taken.closing() == Some(Hold::Fist) && after(taken, 0.0, FIST, 12).holds(Hold::Fist));
        let pinched = Clutch::default().next(1.0, 0.0, BENT, true, FRAME);
        assert!(pinched.closing() == Some(Hold::Pinch) && after(pinched, 1.0, BENT, 12).holds(Hold::Pinch));
    }

    #[test]
    fn a_pinch_lets_go_when_it_opens_though_the_fingers_stay_bent() {
        let held = after(Clutch::default(), 1.0, BENT, 10);
        assert!(held.holds(Hold::Pinch) && after(held, 0.7, BENT, 20).holds(Hold::Pinch));
        assert!(!after(held, 0.3, BENT, 8).holds(Hold::Pinch));
    }

    #[test]
    fn a_controllers_grip_takes_and_holds_until_it_is_let_out() {
        let open = Clutch::default();
        // Squeezed, with the fingers the headset shows for a held controller curled too.
        let held = open.next(0.0, 0.9, FIST, true, FRAME);
        assert_eq!(held.closing(), Some(Hold::Grip));
        assert_eq!(open.next(0.0, 0.9, None, true, FRAME).closing(), Some(Hold::Grip), "a controller without fingers");
        assert_eq!(open.next(0.0, 0.4, None, true, FRAME).closing(), None, "half squeezed");
        // Held while squeezed, whatever the fingers do; let go when let out; then it takes again.
        assert!(held.next(0.0, 0.5, Some([0.0; 5]), true, FRAME).holds(Hold::Grip));
        let out = held.next(0.0, 0.1, None, true, FRAME);
        assert!(!out.holds(Hold::Grip) && out.closing().is_none());
        assert_eq!(out.next(0.0, 0.9, None, true, FRAME).closing(), Some(Hold::Grip));
    }
}
