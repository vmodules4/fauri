//! Colliders of meshes, no finer than asked: a mesh made to be looked at has thousands of
//! triangles, and a body lying on it would touch hundreds of them at once, each a contact to
//! solve. Avian's own constructors take every triangle and stop the program on a mesh that is
//! kept on the graphics card only (text, panels); these give None for it.

use std::collections::{HashMap, HashSet};

use avian3d::prelude::*;
use bevy::{
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};

/// The grids a mesh with too many triangles is tried on, finest first (cells along its
/// longest side).
const GRIDS: [f32; 9] = [24.0, 20.0, 16.0, 12.0, 10.0, 8.0, 6.0, 4.0, 2.0];

/// The corners of a mesh, and its triangles if it is a list of them.
fn read(mesh: &Mesh) -> Option<(Vec<Vec3>, Vec<[u32; 3]>)> {
    let Ok(VertexAttributeValues::Float32x3(positions)) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION) else { return None };
    let points: Vec<Vec3> = positions.iter().map(|position| Vec3::from(*position)).collect();
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return Some((points, Vec::new()));
    }
    let indices: Vec<u32> = match mesh.try_indices_option().ok()? {
        Some(Indices::U16(indices)) => indices.iter().map(|index| *index as u32).collect(),
        Some(Indices::U32(indices)) => indices.clone(),
        None => (0..points.len() as u32).collect(),
    };
    let known = |triangle: &&[u32; 3]| triangle.iter().all(|index| (*index as usize) < points.len());
    let triangles = indices.as_chunks::<3>().0.iter().filter(known).copied().collect();
    Some((points, triangles))
}

/// The mesh with the corners of each cell of a grid (`cells` along its longest side) drawn
/// together into one: the triangles that still have three corners, each once.
fn clustered(points: &[Vec3], triangles: &[[u32; 3]], cells: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let (low, high) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(low, high), point| (low.min(*point), high.max(*point)));
    let cell = ((high - low).max_element() / cells).max(1e-6);
    let mut of_cell: HashMap<IVec3, u32> = HashMap::new();
    let mut sums: Vec<(Vec3, f32)> = Vec::new();
    let cluster: Vec<u32> = points
        .iter()
        .map(|point| {
            let index = *of_cell.entry(((*point - low) / cell).floor().as_ivec3()).or_insert(sums.len() as u32);
            if index as usize == sums.len() {
                sums.push((Vec3::ZERO, 0.0));
            }
            sums[index as usize].0 += *point;
            sums[index as usize].1 += 1.0;
            index
        })
        .collect();
    let mut seen = HashSet::new();
    let kept = triangles.iter().map(|triangle| triangle.map(|corner| cluster[corner as usize])).filter(|[a, b, c]| a != b && b != c && a != c).filter(|triangle| {
        let mut key = *triangle;
        key.sort_unstable();
        seen.insert(key)
    });
    (sums.iter().map(|(sum, count)| *sum / *count).collect(), kept.collect())
}

/// The mesh itself, hollow, in no more than about `most` triangles (a finer mesh is redrawn
/// on a grid): for what does not move.
pub fn trimesh_of(mesh: &Mesh, most: usize) -> Option<Collider> {
    let (mut points, mut triangles) = read(mesh)?;
    if triangles.len() > most {
        for cells in GRIDS {
            let (fewer_points, fewer) = clustered(&points, &triangles, cells);
            if fewer.len() <= most || cells == GRIDS[GRIDS.len() - 1] {
                (points, triangles) = (fewer_points, fewer);
                break;
            }
        }
    }
    if triangles.is_empty() {
        return None;
    }
    Collider::try_trimesh(points, triangles).ok()
}

/// The convex hull of the mesh's corners that reach the furthest in `most` directions all
/// around: for what moves.
pub fn hull_of(mesh: &Mesh, most: usize) -> Option<Collider> {
    let (points, _) = read(mesh)?;
    if points.len() < 4 {
        return None;
    }
    // Directions spread evenly over a sphere.
    let golden = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
    let furthest: HashSet<usize> = (0..most)
        .filter_map(|index| {
            let y = 1.0 - 2.0 * (index as f32 + 0.5) / most as f32;
            let (sin, cos) = (golden * index as f32).sin_cos();
            let direction = Vec3::new(cos, 0.0, sin) * (1.0 - y * y).max(0.0).sqrt() + Vec3::Y * y;
            (0..points.len()).max_by(|a, b| points[*a].dot(direction).total_cmp(&points[*b].dot(direction)))
        })
        .collect();
    let mut furthest: Vec<usize> = furthest.into_iter().collect();
    furthest.sort_unstable();
    Collider::convex_hull(furthest.into_iter().map(|index| points[index]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangles(collider: &Collider) -> usize {
        collider.shape().as_trimesh().map_or(0, |mesh| mesh.indices().len())
    }

    #[test]
    fn a_fine_mesh_is_redrawn_in_fewer_triangles_of_the_same_size() {
        let ball = Mesh::from(Sphere::new(1.0).mesh().uv(64, 32));
        let whole = trimesh_of(&ball, usize::MAX).unwrap();
        let coarse = trimesh_of(&ball, 400).unwrap();
        assert!(triangles(&whole) > 3000 && triangles(&coarse) <= 400 && triangles(&coarse) > 60, "{} {}", triangles(&whole), triangles(&coarse));
        let reach = coarse.shape().as_trimesh().unwrap().vertices().iter().map(|point| Vec3::new(point.x, point.y, point.z).length()).fold(0.0, f32::max);
        assert!((reach - 1.0).abs() < 0.1, "{reach}");
        // A coarse mesh is taken as it is.
        assert_eq!(triangles(&trimesh_of(&Mesh::from(Cuboid::new(1.0, 2.0, 3.0)), 400).unwrap()), 12);
    }

    #[test]
    fn a_hull_has_no_more_corners_than_asked() {
        let ball = Mesh::from(Sphere::new(1.0).mesh().uv(64, 32));
        let hull = hull_of(&ball, 32).unwrap();
        let corners = hull.shape().as_convex_polyhedron().unwrap().points().len();
        assert!((12..=32).contains(&corners), "{corners}");
        assert_eq!(hull_of(&Mesh::from(Cuboid::new(1.0, 2.0, 3.0)), 32).unwrap().shape().as_convex_polyhedron().unwrap().points().len(), 8);
    }
}
