//! Binary glTF 2.0 writer for a skinned mesh: one primitive (positions, normals, UVs, 4 joints
//! and weights per vertex, indices), node 0 the mesh with skin 0, nodes 1.. the joints (named
//! after the bones, no hierarchy: a scene that places the mesh binds its own bone objects), and
//! the skin's inverse bind matrices.

use std::collections::HashMap;

use bevy::math::Mat4;

#[derive(Clone, Copy)]
pub struct SkinVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}

impl SkinVertex {
    fn key(&self) -> Vec<u32> {
        let floats = self.position.iter().chain(&self.normal).chain(&self.uv).chain(&self.weights).map(|v| v.to_bits());
        floats.chain(self.joints.iter().map(|j| *j as u32)).collect()
    }
}

#[derive(Default)]
pub struct SkinnedBuilder {
    pub vertices: Vec<SkinVertex>,
    pub indices: Vec<u32>,
    lookup: HashMap<Vec<u32>, u32>,
}

impl SkinnedBuilder {
    /// Adds one triangle corner, welding identical vertices.
    pub fn push(&mut self, vertex: SkinVertex) {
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

    /// The `.glb`: `mesh` names node 0, `joints` the joint nodes, `inverse_binds` per joint.
    pub fn to_glb(&self, mesh: &str, joints: &[String], inverse_binds: &[Mat4], generator: &str) -> Vec<u8> {
        let mut bin: Vec<u8> = Vec::new();
        let mut views = Vec::new();
        let mut view = |bin: &mut Vec<u8>, bytes: &[u8], target: Option<u32>| {
            let offset = bin.len();
            bin.extend_from_slice(bytes);
            while bin.len() % 4 != 0 {
                bin.push(0);
            }
            let target = target.map(|t| format!(r#","target":{t}"#)).unwrap_or_default();
            views.push(format!(r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{}{target}}}"#, bytes.len()));
            views.len() - 1
        };
        let floats = |values: &mut dyn Iterator<Item = f32>| values.flat_map(f32::to_le_bytes).collect::<Vec<u8>>();
        let v = &self.vertices;
        let positions = view(&mut bin, &floats(&mut v.iter().flat_map(|v| v.position)), Some(34962));
        let normals = view(&mut bin, &floats(&mut v.iter().flat_map(|v| v.normal)), Some(34962));
        let uvs = view(&mut bin, &floats(&mut v.iter().flat_map(|v| v.uv)), Some(34962));
        let joint_bytes: Vec<u8> = v.iter().flat_map(|v| v.joints).flat_map(u16::to_le_bytes).collect();
        let joint_view = view(&mut bin, &joint_bytes, Some(34962));
        let weights = view(&mut bin, &floats(&mut v.iter().flat_map(|v| v.weights)), Some(34962));
        let indices = view(&mut bin, &self.indices.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>(), Some(34963));
        let binds = view(&mut bin, &floats(&mut inverse_binds.iter().flat_map(|m| m.to_cols_array())), None);

        let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
        for vertex in v {
            for axis in 0..3 {
                min[axis] = min[axis].min(vertex.position[axis]);
                max[axis] = max[axis].max(vertex.position[axis]);
            }
        }
        let count = v.len();
        let accessors = [
            format!(r#"{{"bufferView":{positions},"componentType":5126,"count":{count},"type":"VEC3","min":{min:?},"max":{max:?}}}"#),
            format!(r#"{{"bufferView":{normals},"componentType":5126,"count":{count},"type":"VEC3"}}"#),
            format!(r#"{{"bufferView":{uvs},"componentType":5126,"count":{count},"type":"VEC2"}}"#),
            format!(r#"{{"bufferView":{joint_view},"componentType":5123,"count":{count},"type":"VEC4"}}"#),
            format!(r#"{{"bufferView":{weights},"componentType":5126,"count":{count},"type":"VEC4"}}"#),
            format!(r#"{{"bufferView":{indices},"componentType":5125,"count":{},"type":"SCALAR"}}"#, self.indices.len()),
            format!(r#"{{"bufferView":{binds},"componentType":5126,"count":{},"type":"MAT4"}}"#, inverse_binds.len()),
        ];
        let mut nodes = vec![format!(r#"{{"name":"{}","mesh":0,"skin":0}}"#, escape(mesh))];
        nodes.extend(joints.iter().map(|joint| format!(r#"{{"name":"{}"}}"#, escape(joint))));
        let joint_ids: Vec<usize> = (1..=joints.len()).collect();
        let roots: Vec<usize> = (0..=joints.len()).collect();
        let json = format!(
            concat!(
                r#"{{"asset":{{"version":"2.0","generator":"{generator}"}},"scene":0,"scenes":[{{"nodes":{roots:?}}}],"nodes":[{nodes}],"#,
                r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2,"JOINTS_0":3,"WEIGHTS_0":4}},"indices":5}}]}}],"#,
                r#""skins":[{{"inverseBindMatrices":6,"joints":{joint_ids:?}}}],"#,
                r#""buffers":[{{"byteLength":{total}}}],"bufferViews":[{views}],"accessors":[{accessors}]}}"#,
            ),
            generator = escape(generator),
            roots = roots,
            nodes = nodes.join(","),
            joint_ids = joint_ids,
            total = bin.len(),
            views = views.join(","),
            accessors = accessors.join(","),
        );
        crate::glb::container(json.into_bytes(), bin)
    }
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}
