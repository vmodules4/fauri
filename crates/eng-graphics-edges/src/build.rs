//! Finding the edges of a triangle mesh on its geometry.
//!
//! Vertices are welded by position first: meshes split vertices where normals or UVs are
//! discontinuous, and those seams must not become boundaries. Each welded edge keeps its two
//! ends (in the winding of its first face), its first face's normal and, unless it is a
//! boundary, its second face's normal. Whether it is a crease is decided here, from the mesh's
//! own vertex normals (so a smooth-shaded cylinder has no creases along its sides, as a
//! normal-buffer edge detector would not see any).

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

/// One edge of the mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// The ends, in the winding order of the first face (its interior is on the side of
    /// `n1.cross(b - a)`).
    pub a: Vec3,
    pub b: Vec3,
    /// The first face's normal (from its winding).
    pub n1: Vec3,
    /// The second face's normal; `None` for a boundary (or non-manifold) edge.
    pub n2: Option<Vec3>,
    /// The shading normals jump across it by more than the crease angle.
    pub crease: bool,
    /// A source vertex at `a` and at `b` (the first of those welded there): for what else the
    /// mesh has per vertex, such as its joints.
    pub source: [u32; 2],
}

/// One face's use of a welded edge.
struct Use {
    face_normal: Vec3,
    /// The face walks the edge from its lower welded index to the higher one.
    forward: bool,
    /// The face's shading normals at the lower and the higher end.
    shading: [Vec3; 2],
}

/// Two faces whose normals are this close are coplanar: their shared edge can never be a
/// silhouette, so it is left out unless it is a crease.
const COPLANAR: f32 = 0.99999;

/// The edges of a triangle mesh. `normals` are the per-vertex shading normals (the face
/// normals stand in without them); an edge is a crease when the shading normals of its two
/// faces, averaged along it, differ by more than `acos(crease_cos)`. Interior edges between
/// coplanar faces that are not creases are dropped.
pub fn find_edges(positions: &[Vec3], normals: Option<&[Vec3]>, triangles: &[[u32; 3]], crease_cos: f32) -> Vec<Edge> {
    let (welded, points) = weld(positions);
    let mut sources = vec![u32::MAX; points.len()];
    for (index, id) in welded.iter().enumerate().rev() {
        sources[*id as usize] = index as u32;
    }
    let mut uses: HashMap<(u32, u32), Vec<Use>> = HashMap::default();
    let mut order: Vec<(u32, u32)> = Vec::new();
    for triangle in triangles {
        let corners = triangle.map(|index| index as usize);
        if corners.iter().any(|&index| index >= positions.len()) {
            continue;
        }
        let ids = corners.map(|index| welded[index]);
        let [p0, p1, p2] = ids.map(|id| points[id as usize]);
        let face_normal = (p1 - p0).cross(p2 - p0);
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[2] == ids[0] || face_normal.length_squared() == 0.0 {
            continue;
        }
        let face_normal = face_normal.normalize();
        let shade = |index: usize| normals.and_then(|normals| normals.get(index)).copied().unwrap_or(face_normal);
        for (from, to) in [(0, 1), (1, 2), (2, 0)] {
            let (i, j) = (corners[from], corners[to]);
            let (wi, wj) = (ids[from], ids[to]);
            let (key, forward, shading) = if wi < wj { ((wi, wj), true, [shade(i), shade(j)]) } else { ((wj, wi), false, [shade(j), shade(i)]) };
            let list = uses.entry(key).or_default();
            if list.is_empty() {
                order.push(key);
            }
            list.push(Use { face_normal, forward, shading });
        }
    }
    let mut edges = Vec::with_capacity(order.len());
    for key in order {
        let list = &uses[&key];
        let first = &list[0];
        let (low, high) = (points[key.0 as usize], points[key.1 as usize]);
        let (a, b) = if first.forward { (low, high) } else { (high, low) };
        let (low_source, high_source) = (sources[key.0 as usize], sources[key.1 as usize]);
        let source = if first.forward { [low_source, high_source] } else { [high_source, low_source] };
        let edge = match list.as_slice() {
            [_, second] => {
                let side = |used: &Use| (used.shading[0] + used.shading[1]).normalize_or_zero();
                let crease = side(first).dot(side(second)) < crease_cos;
                if !crease && first.face_normal.dot(second.face_normal) > COPLANAR {
                    continue;
                }
                Edge { a, b, n1: first.face_normal, n2: Some(second.face_normal), crease, source }
            }
            // One face: a boundary. More than two: not a surface there; drawn like a boundary.
            _ => Edge { a, b, n1: first.face_normal, n2: None, crease: false, source },
        };
        edges.push(edge);
    }
    edges
}

/// The welded index of every vertex and the position of every welded vertex: vertices at the
/// same position (within a millionth of the mesh's size) share one.
pub fn weld(positions: &[Vec3]) -> (Vec<u32>, Vec<Vec3>) {
    let (min, max) = positions.iter().fold((Vec3::MAX, Vec3::MIN), |(min, max), p| (min.min(*p), max.max(*p)));
    let extent = if positions.is_empty() { 1.0 } else { (max - min).max_element() };
    let step = (extent * 1e-6).max(1e-9);
    let mut ids: HashMap<[i64; 3], u32> = HashMap::default();
    let mut points = Vec::new();
    let welded = positions
        .iter()
        .map(|p| {
            let key = (*p / step).round().as_i64vec3().to_array();
            *ids.entry(key).or_insert_with(|| {
                points.push(*p);
                points.len() as u32 - 1
            })
        })
        .collect();
    (welded, points)
}
