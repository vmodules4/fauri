//! The per-frame uniforms: both eyes' matrices, lights, sky.

use bevy::prelude::*;
use bevy_mod_openxr::resources::OxrViews;
use bevy_mod_xr::camera::{Fov, calculate_projection};
use bevy_mod_xr::session::XrRootTransform;

use crate::extract::SceneFrame;

/// `Frame` in the shaders (std140).
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FrameUniforms {
    view_proj: [[[f32; 4]; 4]; 2],
    inverse_view_proj: [[[f32; 4]; 4]; 2],
    pub eye: [[f32; 4]; 2],
    light_dir: [[f32; 4]; 2],
    light_color: [[f32; 4]; 2],
    ambient: [f32; 4],
    viewport: [f32; 4],
    /// The eyes' matrices a step back in time (motion vectors).
    prev_view_proj: [[[f32; 4]; 4]; 2],
    /// xyz: added to every motion vector (debugging); w: frames per step.
    pub motion_test: [f32; 4],
}

/// One eye: where it is in the world and its field of view.
pub struct Eye {
    pub world_from_view: Mat4,
    pub fov: Fov,
}

impl FrameUniforms {
    /// `prev`: where the eyes were a frame ago (world from view); `step`: the fraction of a
    /// frame the motion vectors look back.
    pub fn new(eyes: &[Eye; 2], near: f32, frame: &SceneFrame, size: UVec2, prev: Option<[Mat4; 2]>, step: f32) -> Self {
        let mut uniforms = Self::default();
        for (i, eye) in eyes.iter().enumerate() {
            let fov = Fov { angle_left: eye.fov.angle_left, angle_right: eye.fov.angle_right, angle_down: eye.fov.angle_down, angle_up: eye.fov.angle_up };
            let projection = calculate_projection(near, fov);
            let view_proj = projection * eye.world_from_view.inverse();
            let before = prev.map_or(eye.world_from_view, |prev| step_back(eye.world_from_view, prev[i], step));
            uniforms.prev_view_proj[i] = (projection * before.inverse()).to_cols_array_2d();
            uniforms.view_proj[i] = view_proj.to_cols_array_2d();
            uniforms.inverse_view_proj[i] = view_proj.inverse().to_cols_array_2d();
            uniforms.eye[i] = eye.world_from_view.w_axis.to_array();
        }
        // Brightest first: the shader may treat the second as a fill light.
        let mut lights = frame.lights.clone();
        lights.sort_by(|a, b| b.1.length().total_cmp(&a.1.length()));
        for (i, (direction, color)) in lights.iter().take(2).enumerate() {
            uniforms.light_dir[i] = direction.extend(0.0).to_array();
            uniforms.light_color[i] = color.extend(1.0).to_array();
        }
        let sky_brightness = frame.sky.map_or(0.0, |(_, brightness)| brightness);
        uniforms.ambient = frame.ambient.extend(sky_brightness).to_array();
        uniforms.viewport = [size.x as f32, size.y as f32, 0.0, 0.0];
        uniforms.motion_test = [0.0, 0.0, 0.0, 1.0 / step];
        uniforms
    }

    /// Between the eyes (for sorting by distance).
    pub fn center(&self) -> Vec3 {
        (Vec3::from_slice(&self.eye[0]) + Vec3::from_slice(&self.eye[1])) * 0.5
    }
}

/// The pose `step` of the way from `now` to `before`.
fn step_back(now: Mat4, before: Mat4, step: f32) -> Mat4 {
    let (_, rotation, translation) = now.to_scale_rotation_translation();
    let (_, rotation_before, translation_before) = before.to_scale_rotation_translation();
    Mat4::from_rotation_translation(rotation.slerp(rotation_before, step), translation.lerp(translation_before, step))
}

/// The eyes of this frame, as OpenXR located them.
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
