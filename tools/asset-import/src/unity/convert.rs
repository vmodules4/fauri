//! Unity (left-handed, +Z forward) to Bevy (right-handed, -Z forward) coordinates.
//!
//! The change of basis is the mirror `F = diag(1, 1, -1)`: a point `(x, y, z)` becomes
//! `(x, y, -z)` and a transform `T` becomes `F T F` - rotation `(x, y, z, w)` becomes
//! `(-x, -y, z, w)`, scale is unchanged. Mesh data goes through the same `F`: Unity imports FBX
//! geometry with X negated, so FBX `(x, y, z)` ends up at `(-x, y, -z)` - the 180 degree turn
//! about Y the FBX converter (`model.rs`) applies, with the winding kept. Cameras and lights
//! need nothing extra: Unity's forward `+Z` maps to Bevy's forward `-Z`.

use bevy::math::{EulerRot, Quat, Vec3};
use bevy::transform::components::Transform;

use super::yaml::Value;

pub fn position(v: [f32; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], -v[2])
}

pub fn rotation(q: [f32; 4]) -> Quat {
    let q = Quat::from_xyzw(-q[0], -q[1], q[2], q[3]);
    if q.length_squared() < 1e-12 { Quat::IDENTITY } else { q.normalize() }
}

/// A Transform document's local transform.
pub fn transform(body: &Value) -> Transform {
    Transform {
        translation: position(body.get("m_LocalPosition").map(Value::vec3).unwrap_or_default()),
        rotation: rotation(body.get("m_LocalRotation").map(Value::quat).unwrap_or([0.0, 0.0, 0.0, 1.0])),
        scale: body.get("m_LocalScale").map(Value::vec3).map(Vec3::from).unwrap_or(Vec3::ONE),
    }
}

/// Unity's `Quaternion.Euler(x, y, z)` (degrees; Z first, then X, then Y), in Unity space.
pub fn unity_euler(degrees: [f32; 3]) -> [f32; 4] {
    let [x, y, z] = degrees.map(f32::to_radians);
    let q = Quat::from_euler(EulerRot::YXZ, y, x, z);
    [q.x, q.y, q.z, q.w]
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Mat4;

    fn unity_matrix(p: [f32; 3], q: [f32; 4], s: [f32; 3]) -> Mat4 {
        Mat4::from_scale_rotation_translation(Vec3::from(s), Quat::from_array(q).normalize(), Vec3::from(p))
    }

    /// `Table.001` of the minivan scene (a Blender prop: +90 degrees about X, scale ~0.01).
    /// Geometry from the FBX converter (`(-x, y, -z)` of the file) placed by the converted
    /// transform lands where Unity puts the same FBX vertex, mirrored by `F`.
    #[test]
    fn fbx_geometry_and_converted_transforms_agree() {
        let (p, q, s) = ([3.788, 0.6308, -0.4198], [0.7071, 0.0, 0.0, 0.7071], [0.01073, 0.01313, 0.01]);
        let unity = unity_matrix(p, q, s);
        let bevy = Transform { translation: position(p), rotation: rotation(q), scale: Vec3::from(s) }.to_matrix();
        for fbx in [Vec3::new(12.0, -40.0, 75.0), Vec3::new(-3.0, 0.5, 0.0), Vec3::new(0.0, 0.0, -100.0)] {
            let unity_mesh = Vec3::new(-fbx.x, fbx.y, fbx.z); // Unity's FBX import
            let glb = Vec3::new(-fbx.x, fbx.y, -fbx.z); // model.rs
            let expected = position(unity.transform_point3(unity_mesh).to_array());
            let got = bevy.transform_point3(glb);
            assert!(expected.abs_diff_eq(got, 1e-4), "{expected} != {got}");
        }
    }

    /// Converting a parent and a child separately equals converting their composition.
    #[test]
    fn conversion_commutes_with_parenting() {
        let parent = ([1.0, 2.0, 3.0], [0.5485, 0.4462, -0.4462, 0.5485], [0.0109, 0.0109, 0.01138]);
        let child = ([17.3, 0.2, -19.5], [-0.08987, -0.09035, 0.7032, 0.6995], [9.0, 6.0, 5.7]);
        let world = unity_matrix(parent.0, parent.1, parent.2) * unity_matrix(child.0, child.1, child.2);
        let convert = |(p, q, s): ([f32; 3], [f32; 4], [f32; 3])| Transform { translation: position(p), rotation: rotation(q), scale: Vec3::from(s) }.to_matrix();
        let ours = convert(parent) * convert(child);
        let point = Vec3::new(0.3, -0.2, 0.7);
        let expected = position(world.transform_point3(Vec3::new(point.x, point.y, -point.z)).to_array());
        assert!(expected.abs_diff_eq(ours.transform_point3(point), 1e-4));
    }

    #[test]
    fn unity_euler_order_is_z_x_y() {
        // Yaw 90 turns Unity's forward (+Z) to +X.
        let q = Quat::from_array(unity_euler([0.0, 90.0, 0.0]));
        assert!(q.mul_vec3(Vec3::Z).abs_diff_eq(Vec3::X, 1e-5));
        // Z is applied first: (90 about Z, then 90 about X) takes +X to +Z.
        let q = Quat::from_array(unity_euler([90.0, 0.0, 90.0]));
        assert!(q.mul_vec3(Vec3::X).abs_diff_eq(Vec3::Z, 1e-5));
    }
}
