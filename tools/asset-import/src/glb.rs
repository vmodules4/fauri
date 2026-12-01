//! Minimal binary glTF 2.0 writer: one mesh, one primitive (positions, normals, UVs, indices).

use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

impl Vertex {
    fn key(&self) -> [u32; 8] {
        let v = [
            self.position[0], self.position[1], self.position[2],
            self.normal[0], self.normal[1], self.normal[2],
            self.uv[0], self.uv[1],
        ];
        v.map(f32::to_bits)
    }
}

#[derive(Default)]
pub struct MeshBuilder {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    lookup: HashMap<[u32; 8], u32>,
}

impl MeshBuilder {
    /// Adds one triangle corner, welding identical vertices.
    pub fn push(&mut self, vertex: Vertex) {
        let next = self.vertices.len() as u32;
        let index = *self.lookup.entry(vertex.key()).or_insert(next);
        if index == next {
            self.vertices.push(vertex);
        }
        self.indices.push(index);
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    #[cfg(test)]
    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    #[cfg(test)]
    pub fn vertices(&self) -> &[Vertex] {
        &self.vertices
    }

    #[cfg(test)]
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        for vertex in &self.vertices {
            for axis in 0..3 {
                min[axis] = min[axis].min(vertex.position[axis]);
                max[axis] = max[axis].max(vertex.position[axis]);
            }
        }
        (min, max)
    }

    /// The mesh as a `.glb` file; `generator` is written as its `asset.generator`.
    pub fn to_glb(&self, generator: &str) -> Vec<u8> {
        let count = self.vertices.len();
        let mut bin: Vec<u8> = Vec::new();
        let mut put = |values: &mut dyn Iterator<Item = f32>| {
            for value in values {
                bin.extend_from_slice(&value.to_le_bytes());
            }
        };
        put(&mut self.vertices.iter().flat_map(|v| v.position));
        put(&mut self.vertices.iter().flat_map(|v| v.normal));
        put(&mut self.vertices.iter().flat_map(|v| v.uv));
        for index in &self.indices {
            bin.extend_from_slice(&index.to_le_bytes());
        }

        let (min, max) = self.bounds();
        let (pos_len, uv_len, idx_len) = (count * 12, count * 8, self.indices.len() * 4);
        let json = format!(
            concat!(
                r#"{{"asset":{{"version":"2.0","generator":"{generator}"}},"#,
                r#""scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"#,
                r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3}}]}}],"#,
                r#""buffers":[{{"byteLength":{total}}}],"#,
                r#""bufferViews":["#,
                r#"{{"buffer":0,"byteOffset":0,"byteLength":{pos_len},"target":34962}},"#,
                r#"{{"buffer":0,"byteOffset":{o1},"byteLength":{pos_len},"target":34962}},"#,
                r#"{{"buffer":0,"byteOffset":{o2},"byteLength":{uv_len},"target":34962}},"#,
                r#"{{"buffer":0,"byteOffset":{o3},"byteLength":{idx_len},"target":34963}}],"#,
                r#""accessors":["#,
                r#"{{"bufferView":0,"componentType":5126,"count":{count},"type":"VEC3","min":[{n0},{n1},{n2}],"max":[{x0},{x1},{x2}]}},"#,
                r#"{{"bufferView":1,"componentType":5126,"count":{count},"type":"VEC3"}},"#,
                r#"{{"bufferView":2,"componentType":5126,"count":{count},"type":"VEC2"}},"#,
                r#"{{"bufferView":3,"componentType":5125,"count":{icount},"type":"SCALAR"}}]}}"#,
            ),
            generator = generator.replace(['\\', '"'], ""),
            total = bin.len(),
            pos_len = pos_len,
            uv_len = uv_len,
            idx_len = idx_len,
            o1 = pos_len,
            o2 = pos_len * 2,
            o3 = pos_len * 2 + uv_len,
            count = count,
            icount = self.indices.len(),
            n0 = min[0], n1 = min[1], n2 = min[2],
            x0 = max[0], x1 = max[1], x2 = max[2],
        );

        container(json.into_bytes(), bin)
    }
}

/// A binary glTF file: the JSON chunk and the binary chunk, each padded to 4 bytes.
pub fn container(mut json: Vec<u8>, mut bin: Vec<u8>) -> Vec<u8> {
    while json.len() % 4 != 0 {
        json.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}
