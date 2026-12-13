//! A glTF mesh -> one geometry-only `.glb` per primitive, each primitive's material index beside
//! it. A mesh moved from the engine's files names them in its extras (`bsn_mesh`, `;`-separated,
//! one per primitive) and is written back there; a new mesh goes to
//! `models/<mesh>/<mesh>_<i>.glb`, as the FBX models are written. A file whose geometry is the
//! same (within float noise) is not written again.

use std::collections::HashMap;
use std::path::Path;

use crate::glb::{MeshBuilder, Vertex};
use crate::model::sanitize;

/// A primitive written to disk: the path a `Mesh3d` names, and its glTF material.
#[derive(Clone)]
pub struct Part {
    pub path: String,
    pub material: Option<usize>,
}

pub struct Meshes {
    generator: String,
    written: HashMap<usize, Vec<Part>>,
}

impl Meshes {
    pub fn new(generator: &str) -> Self {
        Self { generator: generator.to_owned(), written: HashMap::new() }
    }

    /// The parts of `mesh`, written on first use (a mesh shared by several objects once).
    pub fn parts(&mut self, mesh: &gltf::Mesh, blob: &[u8], assets: &Path) -> Result<Vec<Part>, String> {
        if let Some(parts) = self.written.get(&mesh.index()) {
            return Ok(parts.clone());
        }
        let name = sanitize(mesh.name().unwrap_or("mesh"));
        let extras: Option<serde_json::Value> = mesh.extras().as_ref().and_then(|raw| serde_json::from_str(raw.get()).ok());
        let own: Vec<String> = extras.as_ref().and_then(|e| e.get("bsn_mesh")).and_then(|v| v.as_str()).map(|s| s.split(';').map(|p| p.split('#').next().unwrap_or(p).to_owned()).collect()).unwrap_or_default();
        let mut parts = Vec::new();
        for (index, primitive) in mesh.primitives().enumerate() {
            let builder = triangles(&primitive, blob).map_err(|error| format!("mesh {name:?}: {error}"))?;
            let file = own.get(index).cloned().unwrap_or_else(|| format!("models/{name}/{name}_{index}.glb"));
            let path = assets.join(&file);
            if !same(&path, &builder) {
                std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::write(&path, builder.to_glb(&self.generator)).map_err(|error| format!("{}: {error}", path.display()))?;
            }
            parts.push(Part { path: format!("{file}#Mesh0/Primitive0"), material: primitive.material().index() });
        }
        self.written.insert(mesh.index(), parts.clone());
        Ok(parts)
    }
}

/// The file at `path` holds this geometry already: same vertices in the same order (within
/// float noise: Blender's round trip moves normals by up to ~1e-3) and the same triangles.
fn same(path: &Path, builder: &MeshBuilder) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    let Ok(gltf) = gltf::Gltf::from_slice(&bytes) else { return false };
    let blob = gltf.blob.clone().unwrap_or_default();
    let Some(primitive) = gltf.meshes().next().and_then(|mesh| mesh.primitives().next()) else { return false };
    let Ok(old) = triangles(&primitive, &blob) else { return false };
    let close = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 2e-3);
    old.indices() == builder.indices()
        && old.vertices().len() == builder.vertices().len()
        && old.vertices().iter().zip(builder.vertices()).all(|(a, b)| close(&a.position, &b.position) && close(&a.normal, &b.normal) && close(&a.uv, &b.uv))
}

fn triangles(primitive: &gltf::Primitive, blob: &[u8]) -> Result<MeshBuilder, String> {
    if primitive.mode() != gltf::mesh::Mode::Triangles {
        return Err(format!("{:?} primitives are not converted", primitive.mode()));
    }
    let reader = primitive.reader(|buffer| matches!(buffer.source(), gltf::buffer::Source::Bin).then_some(blob));
    let positions: Vec<[f32; 3]> = reader.read_positions().ok_or("no positions")?.collect();
    let normals: Vec<[f32; 3]> = reader.read_normals().ok_or("no normals (export with normals)")?.collect();
    let uvs: Vec<[f32; 2]> = reader.read_tex_coords(0).map(|uv| uv.into_f32().collect()).unwrap_or_else(|| vec![[0.0; 2]; positions.len()]);
    let indices: Vec<u32> = match reader.read_indices() {
        Some(indices) => indices.into_u32().collect(),
        None => (0..positions.len() as u32).collect(),
    };
    let mut builder = MeshBuilder::default();
    for index in indices {
        let i = index as usize;
        builder.push(Vertex { position: positions[i], normal: normals[i], uv: uvs[i] });
    }
    Ok(builder)
}
