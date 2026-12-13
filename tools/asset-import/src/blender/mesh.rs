//! A glTF mesh -> one geometry-only `.glb` per primitive (`models/<mesh>/<mesh>_<i>.glb`, as
//! the FBX models are written), each primitive's material index beside it.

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
        let mut parts = Vec::new();
        for (index, primitive) in mesh.primitives().enumerate() {
            let builder = triangles(&primitive, blob).map_err(|error| format!("mesh {name:?}: {error}"))?;
            let file = format!("models/{name}/{name}_{index}.glb");
            let path = assets.join(&file);
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
            std::fs::write(&path, builder.to_glb(&self.generator)).map_err(|error| format!("{}: {error}", path.display()))?;
            parts.push(Part { path: format!("{file}#Mesh0/Primitive0"), material: primitive.material().index() });
        }
        self.written.insert(mesh.index(), parts.clone());
        Ok(parts)
    }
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
