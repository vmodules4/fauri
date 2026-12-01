//! Unity's built-in meshes (`Library/unity default resources`), generated in Bevy coordinates
//! with Unity's sizes and UV layout:
//!
//! * Cube `10202`: 1 m, 24 vertices, each face's UV 0..1 (right / up as seen from outside);
//! * Capsule `10208`: radius 0.5, height 2 along Y, UV u around (from -Z), v up;
//! * Plane `10209`: 10 x 10 m facing +Y, 11 x 11 vertices, UV (0, 0) at Unity's (+5, 0, +5)
//!   corner (a texture on it reads turned 180 degrees from the Quad's, as in Unity);
//! * Quad `10210`: 1 x 1 m facing Unity's -Z (Bevy's +Z), UV (0, 0) at the bottom left.
//!
//! The face orientation of the cube's UVs and the capsule's tessellation follow the same
//! conventions but are not copies of Unity's vertex data.

use std::f32::consts::{PI, TAU};

use bevy::math::Vec3;

use crate::glb::{MeshBuilder, Vertex};

/// (file id, name) of the built-in meshes the importer can generate.
pub const MESHES: [(i64, &str); 4] = [(10202, "cube"), (10208, "capsule"), (10209, "plane"), (10210, "quad")];

pub fn name(file_id: i64) -> Option<&'static str> {
    MESHES.iter().find(|(id, _)| *id == file_id).map(|(_, name)| *name)
}

pub fn build(name: &str) -> MeshBuilder {
    let mut mesh = MeshBuilder::default();
    match name {
        "cube" => {
            for (normal, right, up) in [
                (Vec3::Z, Vec3::X, Vec3::Y),
                (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
                (Vec3::X, Vec3::NEG_Z, Vec3::Y),
                (Vec3::NEG_X, Vec3::Z, Vec3::Y),
                (Vec3::Y, Vec3::X, Vec3::NEG_Z),
                (Vec3::NEG_Y, Vec3::X, Vec3::Z),
            ] {
                grid(&mut mesh, normal * 0.5, right, up, normal, 1, |u, v| [u, v]);
            }
        }
        "plane" => grid(&mut mesh, Vec3::ZERO, Vec3::X * 10.0, Vec3::NEG_Z * 10.0, Vec3::Y, 10, |u, v| [1.0 - u, 1.0 - v]),
        "quad" => grid(&mut mesh, Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z, 1, |u, v| [u, v]),
        "capsule" => capsule(&mut mesh),
        other => panic!("no built-in mesh {other}"),
    }
    mesh
}

/// A square face centred at `center` spanning `right` x `up` in `cells` x `cells` quads, front
/// side towards `right x up`. `uv(u, v)` maps the face position (0..1 right, 0..1 up) to UV
/// with v up; it is flipped to glTF's v down here.
fn grid(mesh: &mut MeshBuilder, center: Vec3, right: Vec3, up: Vec3, normal: Vec3, cells: u32, uv: impl Fn(f32, f32) -> [f32; 2]) {
    let corner = |i: u32, j: u32| {
        let (u, v) = (i as f32 / cells as f32, j as f32 / cells as f32);
        let p = center + right * (u - 0.5) + up * (v - 0.5);
        let t = uv(u, v);
        Vertex { position: p.to_array(), normal: normal.to_array(), uv: [t[0], 1.0 - t[1]] }
    };
    for j in 0..cells {
        for i in 0..cells {
            let (a, b, c, d) = (corner(i, j), corner(i + 1, j), corner(i + 1, j + 1), corner(i, j + 1));
            for vertex in [a, b, c, a, c, d] {
                mesh.push(vertex);
            }
        }
    }
}

/// Radius 0.5, 2 m tall: a 1 m cylinder between two hemispheres, 24 segments around, 8 rings
/// per hemisphere.
fn capsule(mesh: &mut MeshBuilder) {
    const SEGMENTS: u32 = 24;
    const RINGS: u32 = 8;
    // Rows from the bottom pole to the top pole: (height of the ring centre, polar angle).
    let mut rows: Vec<(f32, f32)> = (0..=RINGS).map(|r| (-0.5, PI - r as f32 / RINGS as f32 * PI / 2.0)).collect();
    rows.extend((0..=RINGS).map(|r| (0.5, PI / 2.0 - r as f32 / RINGS as f32 * PI / 2.0)));
    let vertex = |row: usize, segment: u32| {
        let (center, polar) = rows[row];
        // Around from Unity's -Z (Bevy's +Z), turning towards +X.
        let around = segment as f32 / SEGMENTS as f32 * TAU;
        let normal = Vec3::new(polar.sin() * around.sin(), polar.cos(), polar.sin() * around.cos());
        let position = normal * 0.5 + Vec3::Y * center;
        let v = (position.y + 1.0) / 2.0;
        Vertex { position: position.to_array(), normal: normal.to_array(), uv: [segment as f32 / SEGMENTS as f32, 1.0 - v] }
    };
    for row in 0..rows.len() - 1 {
        for segment in 0..SEGMENTS {
            let (a, b) = (vertex(row, segment), vertex(row, segment + 1));
            let (c, d) = (vertex(row + 1, segment + 1), vertex(row + 1, segment));
            for corner in [a, b, c, a, c, d] {
                mesh.push(corner);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_is_ten_metres_with_eleven_by_eleven_vertices() {
        let plane = build("plane");
        assert_eq!(plane.vertex_count(), 121);
        assert_eq!(plane.triangle_count(), 200);
        let (min, max) = plane.bounds();
        assert_eq!((min, max), ([-5.0, 0.0, -5.0], [5.0, 0.0, 5.0]));
        // UV (0, 0) (glTF: v = 1 at the bottom) sits at Unity's (+5, 0, +5) = Bevy's (5, 0, -5).
        let origin = plane.vertices().iter().find(|v| v.uv == [0.0, 1.0]).unwrap();
        assert_eq!(origin.position, [5.0, 0.0, -5.0]);
    }

    #[test]
    fn faces_wind_counter_clockwise_around_their_normals() {
        for name in ["cube", "plane", "quad", "capsule"] {
            let mesh = build(name);
            let vertices = mesh.vertices();
            for triangle in mesh.indices().chunks(3) {
                let [a, b, c] = [0, 1, 2].map(|i| Vec3::from(vertices[triangle[i] as usize].position));
                let face = (b - a).cross(c - a);
                if face.length() < 1e-6 {
                    continue; // capsule poles
                }
                let normal = Vec3::from(vertices[triangle[0] as usize].normal);
                assert!(face.dot(normal) > 0.0, "{name}: triangle winds against its normal");
            }
        }
        assert_eq!(build("cube").vertex_count(), 24);
        assert_eq!(build("quad").vertex_count(), 4);
        let (min, max) = build("capsule").bounds();
        assert!((max[1] - min[1] - 2.0).abs() < 1e-5 && (max[0] - 0.5).abs() < 1e-5);
    }
}
