//! Keyframe tracks, the data of a clip and the pose it evaluates to.

use bevy::prelude::*;
use serde::Deserialize;

/// `(time, (x, y, z))` keys, interpolated smoothly (the clips use smooth tangents).
type Track = Vec<(f32, [f32; 3])>;

/// A clip as written in the clip table.
#[derive(Deserialize)]
pub struct ClipData {
    pub length: f32,
    #[serde(default)]
    scale: Track,
    /// Offset; z is towards the viewer.
    #[serde(default)]
    offset: Track,
    /// Euler degrees (applied Y * X * Z).
    #[serde(default)]
    rotation: Track,
    /// The model is hidden from this time on (the original deactivates the object).
    #[serde(default)]
    pub hide_at: Option<f32>,
    /// The last pose is kept until the animated object is removed or plays another clip.
    #[serde(default)]
    pub hold: bool,
    /// The pivot also circles its rest position; the sign is the side it starts on.
    #[serde(default)]
    orbit: Option<f32>,
}

/// Pose of a pivot: what a clip evaluates to.
#[derive(Debug, Clone, Copy)]
pub struct Pose {
    pub scale: Vec3,
    pub offset: Vec3,
    pub rotation: Quat,
    pub visible: bool,
}

impl Pose {
    pub const REST: Pose = Pose { scale: Vec3::ONE, offset: Vec3::ZERO, rotation: Quat::IDENTITY, visible: true };
}

fn sample(track: &Track, time: f32, rest: Vec3) -> Vec3 {
    let Some(first) = track.first() else {
        return rest;
    };
    if time <= first.0 {
        return Vec3::from(first.1);
    }
    for pair in track.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if time <= b.0 {
            let t = (time - a.0) / (b.0 - a.0).max(1e-5);
            let smooth = t * t * (3.0 - 2.0 * t);
            return Vec3::from(a.1).lerp(Vec3::from(b.1), smooth);
        }
    }
    Vec3::from(track[track.len() - 1].1)
}

impl ClipData {
    pub fn pose(&self, time: f32) -> Pose {
        let euler = sample(&self.rotation, time, Vec3::ZERO);
        let mut pose = Pose {
            scale: sample(&self.scale, time, Vec3::ONE),
            offset: sample(&self.offset, time, Vec3::ZERO),
            rotation: Quat::from_euler(EulerRot::YXZ, euler.y.to_radians(), euler.x.to_radians(), euler.z.to_radians()),
            visible: self.hide_at.is_none_or(|at| time < at),
        };
        if let Some(side) = self.orbit {
            // Swings out to 1.09 units, circles the centre about three times (1015 degrees by
            // 1.667 s, 1200 by 1.917 s) and closes in again.
            let smooth = |t: f32| t.clamp(0.0, 1.0) * t.clamp(0.0, 1.0) * (3.0 - 2.0 * t.clamp(0.0, 1.0));
            let radius = 1.09 * smooth(time / 0.35) * (1.0 - smooth((time - 1.667) / 0.28));
            let angle = (1015.0 * smooth(time / 1.667) + 185.0 * smooth((time - 1.667) / 0.25)).to_radians();
            pose.offset += Vec3::new(angle.cos() * radius * side, 0.0, 0.6 + angle.sin() * radius * side);
        }
        pose
    }
}
