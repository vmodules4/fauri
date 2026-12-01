//! FBX skinned mesh -> one `.glb` per material slot, each with the mesh's skin: joint indices
//! and weights per vertex (`JOINTS_0` / `WEIGHTS_0`, the 4 strongest influences, normalised),
//! one joint node per skin cluster named after its bone, and the inverse bind matrices.
//!
//! Geometry goes through the same change of basis as `model.rs`: an FBX point `p` (file units)
//! becomes `C p` with `C = scale * diag(-1, 1, -1)`. A bone's own space goes through the same
//! map (Unity imports every node the same way and the scene converter applies the same mirror),
//! so the FBX bind matrix `G` (geometry -> bone, `ufbx` `geometry_to_bone`) becomes
//! `C G C^-1`. Its scale stays: a Blender armature exported in centimetres has bones scaled 100,
//! and Unity keeps that factor in the bind poses (its mesh space is 100 times the rig's) rather
//! than in the bones, which the scene has unscaled. Joints are matched to the scene's bone
//! objects by name (the caller's job).

use std::{fs, path::Path};

use bevy::math::{Mat4, Vec3, Vec4};

use crate::skin_glb::{SkinVertex, SkinnedBuilder};

/// A converted skinned mesh.
pub struct Skinned {
    /// The mesh node's name.
    #[allow(dead_code)]
    pub node: String,
    /// Written files, in material slot order (empty slots skipped).
    pub files: Vec<String>,
    /// Bone names, in joint order.
    pub joints: Vec<String>,
    /// Manifest lines.
    pub lines: String,
}

/// The change of basis for geometry and bone spaces (see the module docs).
pub fn basis(scale: f32) -> Mat4 {
    Mat4::from_scale(Vec3::new(-scale, scale, -scale))
}

/// FBX `geometry_to_bone` (column-major 3x4) as a matrix.
pub fn matrix(m: &ufbx::Matrix) -> Mat4 {
    let column = |x: f64, y: f64, z: f64, w: f32| Vec4::new(x as f32, y as f32, z as f32, w);
    Mat4::from_cols(column(m.m00, m.m10, m.m20, 0.0), column(m.m01, m.m11, m.m21, 0.0), column(m.m02, m.m12, m.m22, 0.0), column(m.m03, m.m13, m.m23, 1.0))
}

/// The inverse bind matrix in converted space.
pub fn inverse_bind(geometry_to_bone: Mat4, scale: f32) -> Mat4 {
    let c = basis(scale);
    c * geometry_to_bone * c.inverse()
}

/// Converts the single skinned mesh of `source` into `out_dir`.
pub fn convert(source: &Path, out_dir: &Path, scale: f32, generator: &str) -> Result<Skinned, String> {
    let scene = ufbx::load_file(source.to_str().unwrap(), ufbx::LoadOpts::default()).map_err(|error| format!("{error:?}"))?;
    let nodes: Vec<_> = scene.nodes.iter().filter(|node| node.mesh.is_some()).collect();
    let [node] = nodes.as_slice() else {
        return Err(format!("{} mesh nodes; a skinned mesh file has one", nodes.len()));
    };
    let mesh = node.mesh.as_ref().unwrap();
    let [skin] = mesh.skin_deformers.as_ref() else {
        return Err(format!("{} skin deformers on {}; one is converted", mesh.skin_deformers.len(), node.element.name));
    };
    let mut joints = Vec::new();
    let mut inverse_binds = Vec::new();
    for cluster in skin.clusters.iter() {
        let bone = cluster.bone_node.as_ref().ok_or_else(|| format!("cluster {} without a bone", cluster.element.name))?;
        inverse_binds.push(inverse_bind(matrix(&cluster.geometry_to_bone), scale));
        joints.push(bone.element.name.to_string());
    }
    fs::create_dir_all(out_dir).map_err(|error| error.to_string())?;
    let node_name = crate::model::sanitize(&node.element.name);
    let (mut files, mut lines) = (Vec::new(), String::new());
    let mut tri = vec![0u32; mesh.max_face_triangles * 3];
    for (slot, part) in mesh.material_parts.iter().enumerate() {
        if part.num_triangles == 0 {
            continue;
        }
        let mut builder = SkinnedBuilder::default();
        for face_index in part.face_indices.iter() {
            let count = mesh.triangulate_face(&mut tri, mesh.faces[*face_index as usize]) as usize;
            for corner in &tri[..count * 3] {
                let i = *corner as usize;
                let p = mesh.vertex_position[i];
                let n = if mesh.vertex_normal.exists { mesh.vertex_normal[i] } else { ufbx::Vec3 { x: 0.0, y: 0.0, z: 1.0 } };
                let uv = if mesh.vertex_uv.exists { mesh.vertex_uv[i] } else { ufbx::Vec2 { x: 0.0, y: 0.0 } };
                let (joints, weights) = influences(skin, mesh.vertex_indices[i] as usize);
                builder.push(SkinVertex {
                    position: [-(p.x as f32) * scale, p.y as f32 * scale, -(p.z as f32) * scale],
                    normal: [-(n.x as f32), n.y as f32, -(n.z as f32)],
                    uv: [uv.x as f32, 1.0 - uv.y as f32],
                    joints,
                    weights,
                });
            }
        }
        let file = format!("{node_name}_{slot}.glb");
        fs::write(out_dir.join(&file), builder.to_glb(&node.element.name, &joints, &inverse_binds, generator)).map_err(|error| error.to_string())?;
        let material = mesh.materials.get(slot).map(|material| material.element.name.to_string()).unwrap_or_default();
        lines.push_str(&format!("{file:<28} material={material:<24} tris={:<6} skinned joints={}\n", builder.triangle_count(), joints.len()));
        files.push(file);
    }
    if files.is_empty() {
        return Err("no triangles".into());
    }
    Ok(Skinned { node: node.element.name.to_string(), files, joints, lines })
}

/// The 4 strongest influences of a vertex, weights summing to 1 (no influence: joint 0).
fn influences(skin: &ufbx::SkinDeformer, vertex: usize) -> ([u16; 4], [f32; 4]) {
    let entry = &skin.vertices[vertex];
    let mut all: Vec<(u16, f32)> = (0..entry.num_weights as usize)
        .map(|k| &skin.weights[entry.weight_begin as usize + k])
        .map(|weight| (weight.cluster_index as u16, weight.weight as f32))
        .collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(4);
    let total: f32 = all.iter().map(|(_, weight)| weight).sum();
    let (mut joints, mut weights) = ([0u16; 4], [0f32; 4]);
    if total <= 0.0 {
        weights[0] = 1.0;
        return (joints, weights);
    }
    for (slot, (joint, weight)) in all.into_iter().enumerate() {
        joints[slot] = joint;
        weights[slot] = weight / total;
    }
    (joints, weights)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unity::convert::{position, rotation};
    use bevy::math::Quat;

    /// A Unity local transform (position, rotation, uniform scale) in Bevy space.
    fn local(p: [f32; 3], q: [f32; 4], s: f32) -> Mat4 {
        Mat4::from_scale_rotation_translation(Vec3::splat(s), rotation(q), position(p))
    }

    fn cols(c: [[f32; 4]; 4]) -> Mat4 {
        Mat4::from_cols(Vec4::from(c[0]), Vec4::from(c[1]), Vec4::from(c[2]), Vec4::from(c[3]))
    }

    fn close(a: Mat4, b: Mat4, eps: f32) -> bool {
        a.to_cols_array().iter().zip(b.to_cols_array()).all(|(x, y)| (x - y).abs() < eps)
    }

    /// The wizard rig (`RM_Wizard_head.fbx`, centimetres, bones scaled 100 in the file; the
    /// bind matrices are `ufbx`'s for the clusters `root`, `body`, `head`) and the avatar
    /// prefab's bones `Rig_Wizard/root/body/head`: at the rest pose every bone times its
    /// converted inverse bind gives one and the same mesh-to-rig map, so the skinned mesh lies
    /// where all its bones say; its scale is 0.01 (Unity's mesh space is 100 times the rig's).
    #[test]
    fn wizard_bones_agree_on_the_mesh() {
        let g_root = cols([[0.01, 0.0, 0.0, 0.0], [0.0, -0.01, 0.0, 0.0], [0.0, 0.0, -0.01, 0.0], [0.0, 2.6452827, 0.0, 1.0]]);
        let g_body = cols([[0.01, 4.339e-9, 3.894e-9, 0.0], [-4.339e-9, 0.01, 0.0, 0.0], [-3.894e-9, 0.0, 0.01, 0.0], [1.1338789e-5, -26.129522, -2.047534e-6, 1.0]]);
        let g_head = cols([[0.010000001, 0.0, 1.3355e-9, 0.0], [0.0, 0.0099992575, -0.0001220861, 0.0], [-1.337e-9, 0.0001220861, 0.0099992575, 0.0], [-1.5625505e-5, -63.872143, 0.77984595, 1.0]]);
        let rig = local([0.0; 3], [-0.7071068, 0.0, 0.0, 0.7071067], 1.0);
        let root = rig * local([0.0, 0.0, 0.02645283], [-0.7071068, 0.0, 0.0, 0.7071067], 1.0);
        let body = root * local([0.0, -0.2348424, -2.0475374e-8], [1.0, -2.1697274e-7, -1.9470718e-7, 0.0], 1.0);
        let head = body * local([0.0, 0.37747368, 0.0], [0.006104417, 1.2656388e-7, -2.1184105e-7, 0.9999814], 1.0);
        let at_rest = |bone: Mat4, g: Mat4| bone * inverse_bind(g, 0.01);
        let reference = at_rest(root, g_root);
        assert!(close(reference, at_rest(body, g_body), 1e-4), "{reference} vs {}", at_rest(body, g_body));
        assert!(close(reference, at_rest(head, g_head), 1e-4), "{reference} vs {}", at_rest(head, g_head));
        assert!((reference.x_axis.truncate().length() - 0.01).abs() < 1e-6);
        // The head bone's origin in the file (y 6387.7) is where the rig has the head bone.
        let head_origin = reference.transform_point3(basis(0.01).transform_point3(Vec3::new(0.0016, 6387.689, 0.0002)));
        assert!(head_origin.distance(head.w_axis.truncate()) < 1e-3, "{head_origin} vs {}", head.w_axis);
    }

    /// The right hand (`Right Hand Mesh.fbx`, cluster `Bone`): the prefab's mesh object and
    /// armature object have the same transform, so at rest the skinned hand is the modelled one.
    #[test]
    fn right_hand_rest_pose_is_the_mesh() {
        let g_bone = cols([[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, -1.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);
        let armature = local([0.0; 3], [-0.7071068, 0.0, 0.0, 0.7071067], 100.0);
        let bone = armature * local([0.0; 3], [0.7071068, 0.0, 0.0, 0.7071067], 1.0);
        assert!(close(bone * inverse_bind(g_bone, 0.01), armature, 1e-3), "{} vs {armature}", bone * inverse_bind(g_bone, 0.01));
        let turn = Quat::from_mat4(&inverse_bind(g_bone, 0.01));
        assert!(turn.angle_between(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)) < 1e-3);
    }
}
