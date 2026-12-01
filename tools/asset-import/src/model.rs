//! FBX mesh -> one `.glb` per (mesh node, material slot), geometry only.

use std::{fs, path::Path};

use crate::glb;

/// A written `.glb`: one material slot of one mesh node (in slot order, empty slots skipped).
pub struct Part {
    pub node: String,
    pub file: String,
}

/// Converts `source` into `out_dir`; returns the manifest lines of the written parts.
pub fn convert(source: &Path, out_dir: &Path, scale: f32, generator: &str) -> Result<String, String> {
    convert_parts(source, out_dir, scale, generator).map(|(lines, _)| lines)
}

/// [`convert`], also listing the parts written (parts without triangles are skipped).
pub fn convert_parts(source: &Path, out_dir: &Path, scale: f32, generator: &str) -> Result<(String, Vec<Part>), String> {
    let mut parts = Vec::new();
    let scene = ufbx::load_file(source.to_str().unwrap(), ufbx::LoadOpts::default())
        .map_err(|error| format!("{error:?}"))?;
    fs::create_dir_all(out_dir).map_err(|error| error.to_string())?;
    let mut lines = String::new();
    let mirror = out_dir.to_string_lossy().ends_with("_mirror");
    let flip = if mirror { -1.0 } else { 1.0 };

    for node in &scene.nodes {
        let Some(mesh) = &node.mesh else {
            continue;
        };
        let node_name = sanitize(&node.element.name);
        let mut tri = vec![0u32; mesh.max_face_triangles * 3];

        for (slot, part) in mesh.material_parts.iter().enumerate() {
            if part.num_triangles == 0 {
                continue;
            }
            let mut builder = glb::MeshBuilder::default();
            for face_index in part.face_indices.iter() {
                let face = mesh.faces[*face_index as usize];
                let count = mesh.triangulate_face(&mut tri, face) as usize;
                let corners = &mut tri[..count * 3];
                if mirror {
                    // Mirroring reverses the winding; restore it.
                    for triangle in corners.chunks_mut(3) {
                        triangle.swap(1, 2);
                    }
                }
                for corner in corners.iter() {
                    let i = *corner as usize;
                    let p = mesh.vertex_position[i];
                    let n = if mesh.vertex_normal.exists { mesh.vertex_normal[i] } else { ufbx::Vec3 { x: 0.0, y: 0.0, z: 1.0 } };
                    let uv = if mesh.vertex_uv.exists { mesh.vertex_uv[i] } else { ufbx::Vec2 { x: 0.0, y: 0.0 } };
                    builder.push(glb::Vertex {
                        // 180 degrees about Y (see the crate docs) + Unity's import scale.
                        position: [-(p.x as f32) * scale * flip, p.y as f32 * scale, -(p.z as f32) * scale],
                        normal: [-(n.x as f32) * flip, n.y as f32, -(n.z as f32)],
                        // FBX has V up, glTF has V down.
                        uv: [uv.x as f32, 1.0 - uv.y as f32],
                    });
                }
            }
            let material = mesh
                .materials
                .get(slot)
                .map(|material| material.element.name.to_string())
                .unwrap_or_default();
            let file = format!("{node_name}_{slot}.glb");
            let (min, max) = builder.bounds();
            fs::write(out_dir.join(&file), builder.to_glb(generator)).map_err(|error| error.to_string())?;
            parts.push(Part { node: node.element.name.to_string(), file: file.clone() });
            lines.push_str(&format!(
                "{file:<28} material={material:<24} tris={:<6} min=({:.3},{:.3},{:.3}) max=({:.3},{:.3},{:.3})\n",
                builder.triangle_count(), min[0], min[1], min[2], max[0], max[1], max[2],
            ));
        }
    }
    if lines.is_empty() {
        return Err("no meshes found".into());
    }
    Ok((lines, parts))
}

pub fn sanitize(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect()
}
