//! Keyframe animation clips, read from a content table.
//!
//! A clip animates one transform - a *pivot* between an object's place and its model - with
//! offset, rotation and scale tracks, so motion that moves the object around and expressive
//! motion (squash, wind-up, spin) never fight over one transform.
//!
//! Conventions: times in seconds; rotations are Euler degrees (applied Y * X * Z); keys are
//! interpolated smoothly.

mod clip;
mod track;

pub use self::{
    clip::{ClipId, Clips, ClipsPlugin, refresh_clips},
    track::{ClipData, Pose},
};
