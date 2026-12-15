//! Where flat panels (a menu canvas, a HUD, a result panel) go: fitted to a flat screen's view,
//! or standing in the world for a headset, where a panel stuck to the head is uncomfortable and
//! "the screen" does not exist.

use bevy::prelude::*;

/// How a panel is placed; the application puts it on the panel's root and asks [`Self::place`]
/// every frame.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub enum PanelPlacement {
    /// Fills the height of the view: `distance` ahead of the eyes, facing them, scaled with the
    /// field of view so it keeps its size on screen.
    ScreenFit { distance: f32 },
    /// Stands in the world at `pose` (its +Z toward the player), `height` metres tall.
    World { pose: Transform, height: f32 },
}

impl PanelPlacement {
    /// The transform of a panel `units` tall in its own units (canvas pixels, HUD units). For
    /// [`Self::ScreenFit`] relative to the frame of `eye` (the eyes' pose in the panel's parent
    /// space, looking along -Z) with the vertical field of view `fov_y` (radians); for
    /// [`Self::World`] in world space, ignoring both.
    pub fn place(&self, eye: &Transform, fov_y: f32, units: f32) -> Transform {
        match *self {
            PanelPlacement::ScreenFit { distance } => Transform {
                translation: eye.translation + eye.rotation * (Vec3::NEG_Z * distance),
                rotation: eye.rotation,
                scale: Vec3::splat(2.0 * distance * (fov_y * 0.5).tan() / units),
            },
            PanelPlacement::World { pose, height } => Transform { scale: Vec3::splat(height / units), ..pose },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fitted_panel_fills_the_view_height() {
        let eye = Transform::from_xyz(0.0, 100.0, 0.0);
        let fov = 45f32.to_radians();
        let placed = PanelPlacement::ScreenFit { distance: 1.0 }.place(&eye, fov, 720.0);
        assert_eq!(placed.translation, Vec3::new(0.0, 100.0, -1.0));
        // 720 units at 1 m span the view: the top edge is on the frustum's edge.
        let top = placed.translation.y - eye.translation.y + 360.0 * placed.scale.y;
        assert!((top - (fov * 0.5).tan()).abs() < 1e-6);
        // Turned eyes: the panel is ahead of them and faces them.
        let turned = Transform::from_xyz(1.0, 2.0, 3.0).with_rotation(Quat::from_rotation_y(0.8));
        let placed = PanelPlacement::ScreenFit { distance: 0.5 }.place(&turned, fov, 2.0);
        assert!((placed.translation - (turned.translation + turned.forward() * 0.5)).length() < 1e-6);
        assert_eq!(placed.rotation, turned.rotation);
    }

    #[test]
    fn a_world_panel_keeps_its_pose_and_height() {
        let pose = Transform::from_xyz(0.0, 1.4, -1.2).with_rotation(Quat::from_rotation_y(0.3));
        let placed = PanelPlacement::World { pose, height: 0.6 }.place(&Transform::from_xyz(5.0, 5.0, 5.0), 1.0, 720.0);
        assert_eq!((placed.translation, placed.rotation), (pose.translation, pose.rotation));
        assert!((placed.scale - Vec3::splat(0.6 / 720.0)).length() < 1e-9);
    }
}
