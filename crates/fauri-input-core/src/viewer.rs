//! The viewer: the local player's head, hands and seat, whatever device drives them.
//!
//! Applications read these instead of a device's own components; each backend fills them:
//!
//! | | flat screen (`fauri-input-desktop`) | headset (`fauri-input-xr`) |
//! |---|---|---|
//! | [`ViewerKind`] | `FlatScreen` (the default) | `Headset` |
//! | [`Viewer`] | the pointer camera | the middle of the eyes |
//! | [`ViewCamera`] | the pointer camera | both eye cameras |
//! | [`ViewerHand`] | one right hand pointing with the centre of the view while focused | both hands, tracked |
//! | [`ViewerSeat`] | the seated look's seat | the tracking root moved so the head is at the seat |
//!
//! [`Viewer::focused`] is a flat-screen feature (a close look held with a button); a headset
//! never sets it - the player leans in instead.

use bevy::prelude::*;

use crate::{Handedness, LookAngles};

/// What shows the player the world, set by the device backend (a headset's inserts
/// [`ViewerKind::Headset`]; without one it is a flat screen). Applications ask it only for what
/// has no device-neutral form: where panels stand ([`PanelPlacement`](crate::PanelPlacement)),
/// the words of their instructions.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewerKind {
    #[default]
    FlatScreen,
    Headset,
}

/// World units per real metre of the local player's body, set by the application: a headset
/// maps the head, the eyes and the hands into the world multiplied by it (the world looks that
/// many times smaller and is that many times nearer to reach), and every length meant for a
/// real hand (a fingertip, the reach of a pinch, poke ranges) is measured in the world
/// multiplied by it. 1 by default; a flat screen ignores it.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ViewerScale(pub f32);

impl Default for ViewerScale {
    fn default() -> Self {
        Self(1.0)
    }
}

/// The local player's head. Its `GlobalTransform` follows the head (sound listeners and panels
/// fixed to the head can sit on this entity); [`Viewer::pose`] is the same pose a frame earlier
/// in the frame: written in [`InteractSet::Input`](crate::InteractSet::Input), before transform
/// propagation, so systems in `Update` see this frame's head.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
#[require(Transform)]
pub struct Viewer {
    /// World pose of the head, looking along its -Z.
    pub pose: Transform,
    /// The flat screen's close look is held (never on a headset).
    pub focused: bool,
}

impl Viewer {
    /// The ray straight ahead from the eyes.
    pub fn gaze(&self) -> Ray3d {
        Ray3d::new(self.pose.translation, self.pose.forward())
    }
}

/// A camera that renders what the local player sees: one on a flat screen, one per eye in a
/// headset. What changes the player's whole view (clear colour, sky) changes all of them.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ViewCamera;

/// One of the local player's hands.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ViewerHand {
    pub hand: Handedness,
    /// World pose of the wrist; `None` when the hand is not tracked (a flat screen's hands are
    /// animated by the application).
    pub pose: Option<Transform>,
    /// Where the hand points now, if it does.
    pub pointing: Option<Ray3d>,
    /// World position of the middle of the palm (between the wrist and the middle finger's
    /// knuckle; for a held controller, the controller), when the hand is tracked.
    pub palm: Option<Vec3>,
    /// The hand is not seen well right now: the device carries it on from where it last was.
    /// It still has a pose to draw and to carry things with, but its fingers and its motion
    /// say nothing: decide nothing from them (letting go, how fast it goes).
    pub coasting: bool,
    /// How far the thumb and index finger are pinched, 0 open to 1 closed.
    pub pinch: f32,
    /// How far a held controller's grip (the button under the middle finger) is squeezed, 0 to
    /// 1; `None` for a bare hand, which closes by its curls.
    pub grip: Option<f32>,
    /// Finger curls, thumb to little finger, 0 straight to 1 curled, when the fingers are tracked.
    pub curls: Option<[f32; 5]>,
}

impl ViewerHand {
    pub fn new(hand: Handedness) -> Self {
        Self { hand, pose: None, pointing: None, palm: None, coasting: false, pinch: 0.0, grip: None, curls: None }
    }

    /// The ray of the hand that points, the right one first.
    pub fn pointing_ray<'a>(hands: impl IntoIterator<Item = &'a ViewerHand>) -> Option<Ray3d> {
        let mut found = None;
        for hand in hands {
            match (hand.pointing, hand.hand) {
                (Some(ray), Handedness::Right) => return Some(ray),
                (Some(ray), Handedness::Left) => found = found.or(Some(ray)),
                (None, _) => {}
            }
        }
        found
    }
}

/// "Put the player's eyes here": world pose of the eyes (forward along its -Z) and where to look
/// on arrival.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeatAt {
    pub eye: Transform,
    pub look_at: Option<Vec3>,
}

impl SeatAt {
    /// The angles from the seat's forward toward `look_at` (none: straight ahead), unclamped.
    pub fn first_look(&self) -> LookAngles {
        let Some(point) = self.look_at else { return LookAngles::default() };
        LookAngles::toward(self.eye.rotation.inverse() * (point - self.eye.translation))
    }
}

/// Where the player sits: the application sets it, the device backend moves the eyes there.
/// Setting it seats the player anew even with the same value (the view turns to
/// [`SeatAt::look_at`] again); `None` lets the player go.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewerSeat(pub Option<SeatAt>);

#[cfg(test)]
mod tests {
    use super::*;

    fn pointing(hand: Handedness, dir: Vec3) -> ViewerHand {
        ViewerHand { pointing: Some(Ray3d::new(Vec3::ZERO, Dir3::new(dir).unwrap())), ..ViewerHand::new(hand) }
    }

    #[test]
    fn the_right_hand_points_first() {
        let (left, right, idle) = (pointing(Handedness::Left, Vec3::X), pointing(Handedness::Right, Vec3::Y), ViewerHand::new(Handedness::Right));
        assert_eq!(ViewerHand::pointing_ray([&left, &right]).map(|ray| *ray.direction), Some(Vec3::Y));
        assert_eq!(ViewerHand::pointing_ray([&idle, &left]).map(|ray| *ray.direction), Some(Vec3::X));
        assert!(ViewerHand::pointing_ray([&idle]).is_none());
    }

    #[test]
    fn the_first_look_is_relative_to_the_seat() {
        let eye = Transform::from_xyz(1.0, 1.0, 1.0).with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
        // A point ahead of the seat, as far to its right and below it.
        let seat = SeatAt { eye, look_at: Some(eye.translation + eye.rotation * Vec3::new(1.0, -1.0, -1.0)) };
        let angles = seat.first_look();
        assert!((angles.yaw - 45.0).abs() < 1e-3 && (angles.pitch + 35.264).abs() < 1e-2, "{angles:?}");
        assert_eq!(SeatAt { eye, look_at: None }.first_look(), LookAngles::default());
    }

    #[test]
    fn the_gaze_is_the_head_forward() {
        let viewer = Viewer { pose: Transform::from_xyz(0.0, 2.0, 0.0).looking_to(Vec3::X, Vec3::Y), focused: false };
        let gaze = viewer.gaze();
        assert!(gaze.origin == Vec3::new(0.0, 2.0, 0.0) && gaze.direction.distance(Vec3::X) < 1e-6);
    }
}
