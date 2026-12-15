//! The eyes of a frame, as OpenXR located them, in the renderer's terms.

use bevy::prelude::*;
use bevy_mod_openxr::resources::OxrViews;
use bevy_mod_xr::session::XrRootTransform;
use fauri_graphics_native::uniforms::{Eye, Fov};

pub fn eyes(views: &OxrViews, root: Option<&XrRootTransform>) -> Option<[Eye; 2]> {
    if views.len() < 2 {
        return None;
    }
    let root = root.map_or(Mat4::IDENTITY, |root| root.0.to_matrix());
    let eye = |view: &openxr::View| Eye {
        world_from_view: root
            * Mat4::from_rotation_translation(
                Quat::from_xyzw(view.pose.orientation.x, view.pose.orientation.y, view.pose.orientation.z, view.pose.orientation.w),
                Vec3::new(view.pose.position.x, view.pose.position.y, view.pose.position.z),
            ),
        fov: Fov { angle_left: view.fov.angle_left, angle_right: view.fov.angle_right, angle_down: view.fov.angle_down, angle_up: view.fov.angle_up },
    };
    Some([eye(&views[0]), eye(&views[1])])
}
