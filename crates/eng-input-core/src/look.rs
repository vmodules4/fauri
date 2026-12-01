//! Look math without systems: a view direction as angles around a forward direction (a seat's),
//! turned by mouse pixels and clamped to limits. Device-neutral: the desktop's seated look turns
//! them with the mouse, presence sends a head's angles relative to its seat whatever drives it.

use bevy::prelude::*;

/// How far the view may turn from its forward direction, each way, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookLimits {
    pub yaw: f32,
    pub pitch: f32,
}

impl LookLimits {
    /// Seated at a table: well over the shoulder, not quite straight up or down.
    pub const SEATED: LookLimits = LookLimits { yaw: 120.0, pitch: 60.0 };
    /// Around a close-up pose.
    pub const FOCUS: LookLimits = LookLimits { yaw: 40.0, pitch: 35.0 };
}

/// A view direction relative to a forward direction, in degrees: `yaw` positive turns right,
/// `pitch` positive looks up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LookAngles {
    pub yaw: f32,
    pub pitch: f32,
}

impl LookAngles {
    pub fn new(yaw: f32, pitch: f32) -> Self {
        Self { yaw, pitch }
    }

    pub fn clamped(self, limits: LookLimits) -> Self {
        Self { yaw: self.yaw.clamp(-limits.yaw, limits.yaw), pitch: self.pitch.clamp(-limits.pitch, limits.pitch) }
    }

    /// Turned by a mouse movement in pixels (screen y grows downwards: moving the mouse down
    /// looks down), then clamped.
    pub fn turned(self, pixels: Vec2, degrees_per_pixel: f32, limits: LookLimits) -> Self {
        Self { yaw: self.yaw + pixels.x * degrees_per_pixel, pitch: self.pitch - pixels.y * degrees_per_pixel }.clamped(limits)
    }

    /// The rotation relative to the forward frame (which looks along its -Z, +Y up): yaw about
    /// the frame's up axis, then pitch about the turned right axis, no roll.
    pub fn rotation(self) -> Quat {
        Quat::from_rotation_y(-self.yaw.to_radians()) * Quat::from_rotation_x(self.pitch.to_radians())
    }

    /// The angles that look along `direction`, given in the forward frame's local space.
    pub fn toward(direction: Vec3) -> Self {
        let flat = Vec2::new(direction.x, direction.z).length();
        Self { yaw: direction.x.atan2(-direction.z).to_degrees(), pitch: direction.y.atan2(flat).to_degrees() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        a.distance(b) < 1e-4
    }

    #[test]
    fn angles_turn_the_forward_direction() {
        assert!(close(LookAngles::default().rotation() * Vec3::NEG_Z, Vec3::NEG_Z));
        assert!(close(LookAngles::new(90.0, 0.0).rotation() * Vec3::NEG_Z, Vec3::X), "yaw + turns right");
        assert!(close(LookAngles::new(0.0, 90.0).rotation() * Vec3::NEG_Z, Vec3::Y), "pitch + looks up");
        // No roll: the right axis stays level whatever the angles.
        let right = LookAngles::new(37.0, -52.0).rotation() * Vec3::X;
        assert!(right.y.abs() < 1e-5);
    }

    #[test]
    fn toward_inverts_rotation() {
        for (yaw, pitch) in [(0.0, 0.0), (30.0, 10.0), (-110.0, -45.0), (170.0, 59.0)] {
            let direction = LookAngles::new(yaw, pitch).rotation() * Vec3::NEG_Z;
            let back = LookAngles::toward(direction * 3.0);
            assert!((back.yaw - yaw).abs() < 1e-3 && (back.pitch - pitch).abs() < 1e-3, "{yaw} {pitch} -> {back:?}");
        }
    }

    #[test]
    fn mouse_pixels_turn_and_clamp() {
        // 0.16 degrees per pixel, as the original seated player.
        let turned = LookAngles::default().turned(Vec2::new(100.0, 50.0), 0.16, LookLimits::SEATED);
        assert!((turned.yaw - 16.0).abs() < 1e-4 && (turned.pitch + 8.0).abs() < 1e-4);
        let far = LookAngles::default().turned(Vec2::new(10_000.0, -10_000.0), 0.16, LookLimits::SEATED);
        assert_eq!(far, LookAngles::new(120.0, 60.0));
        let focus = LookAngles::new(-90.0, -90.0).clamped(LookLimits::FOCUS);
        assert_eq!(focus, LookAngles::new(-40.0, -35.0));
    }
}
