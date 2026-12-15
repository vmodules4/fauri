//! The per-frame uniforms: both views' matrices (a window draws one, both the same), lights,
//! sky.

use bevy::prelude::*;

use crate::extract::SceneFrame;
use crate::lights::{self, MAX_POINT_LIGHTS, PointLightData};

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
    /// Point lights (`lights`): xyz position, w `1 / range^2`...
    point_position: [[f32; 4]; MAX_POINT_LIGHTS],
    /// ... rgb colour times intensity, w radius.
    point_color: [[f32; 4]; MAX_POINT_LIGHTS],
    /// x: how many.
    point_count: [u32; 4],
    /// Where the eyes look (xyz, unit; between both): translucent draws sort by depth along it,
    /// as Bevy's do.
    forward: [f32; 4],
    /// x: seconds (`SceneFrame::time`); y: the near plane.
    time: [f32; 4],
    /// Each eye's right and up in the world (unit).
    right: [[f32; 4]; 2],
    up: [[f32; 4]; 2],
}

/// A view's field of view: the angles (radians) of its edges from straight ahead; left and down
/// are negative.
#[derive(Clone, Copy, Debug)]
pub struct Fov {
    pub angle_left: f32,
    pub angle_right: f32,
    pub angle_down: f32,
    pub angle_up: f32,
}

impl Fov {
    /// A window's: `vertical` field of view, `aspect` width / height.
    pub fn symmetric(vertical: f32, aspect: f32) -> Self {
        let up = vertical * 0.5;
        let right = (up.tan() * aspect).atan();
        Self { angle_left: -right, angle_right: right, angle_down: -up, angle_up: up }
    }

    /// Reversed-depth projection with the far plane at infinity (as Bevy's): depth 1 at `near`,
    /// 0 at infinity.
    pub fn projection(&self, near: f32) -> Mat4 {
        let (left, right) = (self.angle_left.tan(), self.angle_right.tan());
        let (down, up) = (self.angle_down.tan(), self.angle_up.tan());
        let (width, height) = (right - left, up - down);
        Mat4::from_cols(
            Vec4::new(2.0 / width, 0.0, 0.0, 0.0),
            Vec4::new(0.0, 2.0 / height, 0.0, 0.0),
            Vec4::new((right + left) / width, (up + down) / height, 0.0, -1.0),
            Vec4::new(0.0, 0.0, near, 0.0),
        )
    }
}

/// One view (an eye): where it is in the world and its field of view.
#[derive(Clone, Copy, Debug)]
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
            let projection = eye.fov.projection(near);
            let view_proj = projection * eye.world_from_view.inverse();
            let before = prev.map_or(eye.world_from_view, |prev| step_back(eye.world_from_view, prev[i], step));
            uniforms.prev_view_proj[i] = (projection * before.inverse()).to_cols_array_2d();
            uniforms.view_proj[i] = view_proj.to_cols_array_2d();
            uniforms.inverse_view_proj[i] = view_proj.inverse().to_cols_array_2d();
            uniforms.eye[i] = eye.world_from_view.w_axis.to_array();
            uniforms.right[i] = eye.world_from_view.x_axis.truncate().normalize_or(Vec3::X).extend(0.0).to_array();
            uniforms.up[i] = eye.world_from_view.y_axis.truncate().normalize_or(Vec3::Y).extend(0.0).to_array();
        }
        let forward = -(eyes[0].world_from_view.z_axis + eyes[1].world_from_view.z_axis).truncate();
        uniforms.forward = forward.normalize_or(Vec3::NEG_Z).extend(0.0).to_array();
        // Brightest first: the shader may treat the second as a fill light.
        let mut lights = frame.lights.clone();
        lights.sort_by(|a, b| b.1.length().total_cmp(&a.1.length()));
        for (i, (direction, color)) in lights.iter().take(2).enumerate() {
            uniforms.light_dir[i] = direction.extend(0.0).to_array();
            uniforms.light_color[i] = color.extend(1.0).to_array();
        }
        let points = lights::ordered(&frame.point_lights, uniforms.center());
        for (i, light) in points.iter().enumerate() {
            uniforms.point_position[i] = light.position.extend(light.inverse_range_squared).to_array();
            uniforms.point_color[i] = light.color.extend(light.radius).to_array();
        }
        uniforms.point_count[0] = points.len() as u32;
        let sky_brightness = frame.sky.map_or(0.0, |(_, brightness)| brightness);
        uniforms.ambient = frame.ambient.extend(sky_brightness).to_array();
        uniforms.viewport = [size.x as f32, size.y as f32, 0.0, 0.0];
        uniforms.motion_test = [0.0, 0.0, 0.0, 1.0 / step];
        uniforms.time = [frame.time, near, 0.0, 0.0];
        uniforms
    }

    /// The eyes' view-projections (culling).
    pub fn view_projs(&self) -> [Mat4; 2] {
        self.view_proj.map(|m| Mat4::from_cols_array_2d(&m))
    }

    /// Between the eyes (for sorting by distance).
    pub fn center(&self) -> Vec3 {
        (Vec3::from_slice(&self.eye[0]) + Vec3::from_slice(&self.eye[1])) * 0.5
    }

    /// How far in front of the eyes `point` is, along where they look (Bevy's sort key of
    /// translucent draws: view-space depth, not distance).
    pub fn depth(&self, point: Vec3) -> f32 {
        (point - self.center()).dot(Vec3::from_slice(&self.forward))
    }

    /// The point lights whose highlights an object at `center` (bounding radius `radius`)
    /// shows, as the shader's `Draw::lights` (`lights::pick` over the uploaded lights).
    pub fn pick_lights(&self, center: Vec3, radius: f32) -> [u32; 4] {
        let count = self.point_count[0] as usize;
        let mut lights = [PointLightData::default(); MAX_POINT_LIGHTS];
        for (i, light) in lights.iter_mut().enumerate().take(count) {
            let (position, color) = (Vec4::from_array(self.point_position[i]), Vec4::from_array(self.point_color[i]));
            *light = PointLightData { position: position.truncate(), color: color.truncate(), inverse_range_squared: position.w, radius: color.w };
        }
        lights::pick(&lights[..count], center, radius)
    }
}

/// The pose `step` of the way from `now` to `before`.
fn step_back(now: Mat4, before: Mat4, step: f32) -> Mat4 {
    // A scaled tracking space (a headset's world scale) scales the views too: keep it.
    let (scale, rotation, translation) = now.to_scale_rotation_translation();
    let (scale_before, rotation_before, translation_before) = before.to_scale_rotation_translation();
    Mat4::from_scale_rotation_translation(scale.lerp(scale_before, step), rotation.slerp(rotation_before, step), translation.lerp(translation_before, step))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A window's projection is Bevy's own, so the native image lines up with Bevy's.
    #[test]
    fn symmetric_projection_is_bevys() {
        let ours = Fov::symmetric(1.0, 16.0 / 9.0).projection(0.1);
        let bevy = Mat4::perspective_infinite_reverse_rh(1.0, 16.0 / 9.0, 0.1);
        assert!(ours.abs_diff_eq(bevy, 1e-5), "{ours} vs {bevy}");
    }

    /// `Frame` of the shader API's module is `FrameUniforms`, member by member (the struct is
    /// written out twice, here and in WGSL).
    #[test]
    fn the_shader_api_reads_this_layout() {
        let shader = "#import fauri
@vertex fn vertex(v: fauri::VertexIn) -> fauri::VertexOut { return fauri::standard_vertex(v); }
@fragment fn fragment(in: fauri::VertexOut) -> @location(0) vec4<f32> { return vec4(fauri::time()); }";
        let module = crate::compose_material_shader(shader, "frame", crate::ShaderVariant::default()).expect("composes");
        let (members, span) = module
            .types
            .iter()
            .find_map(|(_, ty)| match &ty.inner {
                naga::TypeInner::Struct { members, span } if ty.name.as_deref().is_some_and(|name| name.starts_with("Frame")) => Some((members, *span)),
                _ => None,
            })
            .expect("the Frame struct");
        assert_eq!(span as usize, size_of::<FrameUniforms>());
        macro_rules! offsets {
            ($($field:ident),*) => { vec![$((stringify!($field), std::mem::offset_of!(FrameUniforms, $field) as u32)),*] };
        }
        let ours = offsets!(view_proj, inverse_view_proj, eye, light_dir, light_color, ambient, viewport, prev_view_proj, motion_test, point_position, point_color, point_count, forward, time, right, up);
        let theirs: Vec<_> = members.iter().map(|member| (member.name.as_deref().unwrap_or(""), member.offset)).collect();
        assert_eq!(theirs, ours);
    }
}
