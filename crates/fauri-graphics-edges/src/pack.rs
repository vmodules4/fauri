//! The edge mesh: every edge becomes a quad of four vertices that the edge shaders extrude in
//! screen space. The vertex layout is the one every renderer reads (position, normal, UV), so
//! the native renderer can draw it too:
//!
//! * position: this vertex's end of the edge (object space);
//! * normal: the other end;
//! * UV: two integers below 2^24 (exact in `f32`): x = the first face's normal (octahedral,
//!   11 + 11 bits) + [`SIDE`] + [`AT_A`]; y = the second face's normal (the first one again
//!   for a boundary) + [`BOUNDARY`] + [`CREASE`];
//! * joints and weights (a skinned source mesh only): the skins of *both* ends, packed into the
//!   standard attributes ([`pack_skins`]): joint `i` is this end's in the low byte and the other
//!   end's in the high byte (joints below 256), weight `i` is this end's and the other end's
//!   quantised to 12 bits each, `own + 4096 * other` (an integer below 2^24, exact in `f32`).
//!   The shaders skin each end with its own skin and the face normals with the mean of the two:
//!   both ends of a quad see the same skinned edge, so they agree whether it is a silhouette and
//!   where its line goes, and consecutive edges meet where the surface has them.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;

use crate::build::{Edge, find_edges};

/// Bits above the 22 bits of a packed normal.
pub const SIDE: u32 = 1 << 22;
pub const AT_A: u32 = 1 << 23;
pub const BOUNDARY: u32 = 1 << 22;
pub const CREASE: u32 = 1 << 23;
const STEPS: f32 = 2047.0;

/// A unit vector in 22 bits: octahedral projection, 11 bits per coordinate.
pub fn pack_normal(n: Vec3) -> u32 {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(f32::MIN_POSITIVE);
    let sign = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
    let (x, y) = if n.z >= 0.0 { (n.x, n.y) } else { ((1.0 - n.y.abs()) * sign(n.x), (1.0 - n.x.abs()) * sign(n.y)) };
    let quantize = |v: f32| ((v * 0.5 + 0.5) * STEPS).round().clamp(0.0, STEPS) as u32;
    quantize(x) | (quantize(y) << 11)
}

/// The inverse of [`pack_normal`] (the shaders' `unpack_normal`).
pub fn unpack_normal(packed: u32) -> Vec3 {
    let x = (packed & 2047) as f32 / STEPS * 2.0 - 1.0;
    let y = ((packed >> 11) & 2047) as f32 / STEPS * 2.0 - 1.0;
    let mut n = Vec3::new(x, y, 1.0 - x.abs() - y.abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize()
}

/// The joints and weights of a skinned mesh's vertices.
pub type Skin<'a> = (&'a [[u16; 4]], &'a [[f32; 4]]);

/// The quads of `edges` as a mesh (see the module docs), with the joints of `skin` (the source
/// mesh's, indexed by the edges' `source`) when it is skinned.
pub fn edge_mesh(edges: &[Edge], skin: Option<Skin>) -> Mesh {
    let mut joints = Vec::new();
    let mut weights = Vec::new();
    let mut positions = Vec::with_capacity(edges.len() * 4);
    let mut others = Vec::with_capacity(edges.len() * 4);
    let mut packed = Vec::with_capacity(edges.len() * 4);
    let mut indices = Vec::with_capacity(edges.len() * 6);
    for edge in edges {
        let first = pack_normal(edge.n1);
        let second = pack_normal(edge.n2.unwrap_or(edge.n1)) | if edge.n2.is_none() { BOUNDARY } else { 0 } | if edge.crease { CREASE } else { 0 };
        let base = positions.len() as u32;
        for (at_a, this, other) in [(true, edge.a, edge.b), (false, edge.b, edge.a)] {
            let (own, other_end) = if at_a { (edge.source[0], edge.source[1]) } else { (edge.source[1], edge.source[0]) };
            let packed_skin = skin.map(|skin| pack_skins(vertex_skin(skin, own), vertex_skin(skin, other_end)));
            for side in [false, true] {
                if let Some((joint, weight)) = packed_skin {
                    joints.push(joint);
                    weights.push(weight);
                }
                positions.push(this.to_array());
                others.push(other.to_array());
                let flags = if side { SIDE } else { 0 } | if at_a { AT_A } else { 0 };
                packed.push([(first | flags) as f32, second as f32]);
            }
        }
        // A0 A1 B0 B1: the quad A0, B0, B1, A1.
        indices.extend([base, base + 2, base + 3, base, base + 3, base + 1]);
    }
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, others)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, packed)
        .with_inserted_indices(Indices::U32(indices));
    if skin.is_none() {
        return mesh;
    }
    mesh.with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(joints)).with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights)
}

/// Steps of a packed weight (12 bits).
const WEIGHT_STEPS: f32 = 4095.0;

/// The joints and weights of source vertex `source` (joint 0 in full when it has none).
fn vertex_skin((indices, amounts): Skin, source: u32) -> ([u16; 4], [f32; 4]) {
    match (indices.get(source as usize), amounts.get(source as usize)) {
        (Some(joints), Some(weights)) => (*joints, *weights),
        _ => ([0; 4], [1.0, 0.0, 0.0, 0.0]),
    }
}

/// This end's skin and the other end's in one joint and one weight attribute (see the module
/// docs). Joints of 256 and above are not representable and become joint 255.
pub fn pack_skins(own: ([u16; 4], [f32; 4]), other: ([u16; 4], [f32; 4])) -> ([u16; 4], [f32; 4]) {
    let quantise = |weight: f32| (weight.clamp(0.0, 1.0) * WEIGHT_STEPS).round() as u32;
    let joints = std::array::from_fn(|i| own.0[i].min(255) | (other.0[i].min(255) << 8));
    let weights = std::array::from_fn(|i| (quantise(own.1[i]) + quantise(other.1[i]) * 4096) as f32);
    (joints, weights)
}

/// The inverse of [`pack_skins`] (the shaders' unpacking): (own, other).
pub fn unpack_skins(joints: [u16; 4], weights: [f32; 4]) -> [([u16; 4], [f32; 4]); 2] {
    let own = (joints.map(|joint| joint & 255), weights.map(|weight| (weight as u32 & 4095) as f32 / WEIGHT_STEPS));
    let other = (joints.map(|joint| joint >> 8), weights.map(|weight| (weight as u32 >> 12) as f32 / WEIGHT_STEPS));
    [own, other]
}

/// A mesh's joints and weights, if it is skinned (16-bit joint indices).
pub fn mesh_skin(mesh: &Mesh) -> Option<Skin<'_>> {
    match (mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX), mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)) {
        (Some(VertexAttributeValues::Uint16x4(joints)), Some(VertexAttributeValues::Float32x4(weights))) => Some((joints, weights)),
        _ => None,
    }
}

/// The edges of a Bevy triangle mesh (`None`: not a triangle list, or no positions).
pub fn mesh_edges(mesh: &Mesh, crease_cos: f32) -> Option<Vec<Edge>> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let Some(VertexAttributeValues::Float32x3(positions)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return None;
    };
    let positions: Vec<Vec3> = positions.iter().map(|p| Vec3::from(*p)).collect();
    let normals: Option<Vec<Vec3>> = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(normals)) => Some(normals.iter().map(|n| Vec3::from(*n)).collect()),
        _ => None,
    };
    let indices: Vec<u32> = match mesh.indices() {
        Some(indices) => indices.iter().map(|i| i as u32).collect(),
        None => (0..positions.len() as u32).collect(),
    };
    let triangles: Vec<[u32; 3]> = indices.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
    Some(find_edges(&positions, normals.as_deref(), &triangles, crease_cos))
}

/// The edge mesh of a Bevy triangle mesh, `None` if it has no edges to draw; skinned like it.
pub fn build_edge_mesh(mesh: &Mesh, crease_cos: f32) -> Option<Mesh> {
    let edges = mesh_edges(mesh, crease_cos)?;
    (!edges.is_empty()).then(|| edge_mesh(&edges, mesh_skin(mesh)))
}
