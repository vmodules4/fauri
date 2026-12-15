//! What a thrown body bounces off (`collect`: a scene's colliders as authored or its meshes
//! as drawn), as triangles in a grid of cells per mesh (`shape`). Two questions: what a ray meets
//! first ([`Solids::cast`]) and what a body at a place is pressed into ([`Solids::touch`]).

mod collect;
mod shape;

use std::{collections::HashMap, sync::Arc};

use bevy::{math::Affine3A, prelude::*};

use crate::flight::{Met, Touch};
pub use collect::SolidSources;
use shape::Shape;

type Shapes = HashMap<AssetId<Mesh>, Option<Arc<Shape>>>;

struct Solid {
    entity: Entity,
    world: Affine3A,
    local: Affine3A,
    shape: Arc<Shape>,
}

/// The solid things, as last taken (`collect`).
#[derive(Resource, Default)]
pub struct Solids {
    shapes: Shapes,
    /// The meshes of mesh colliders, by asset path: kept loaded.
    kept: HashMap<String, Handle<Mesh>>,
    solids: Vec<Solid>,
    /// A mesh was not loaded yet at the last collecting.
    pub pending: bool,
}

/// The point of the triangle nearest to `point`.
fn nearest([a, b, c]: [Vec3; 3], point: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, point - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = point - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = point - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let scale = 1.0 / (va + vb + vc);
    a + ab * (vb * scale) + ac * (vc * scale)
}

impl Solids {
    /// How many shapes and triangles there are.
    pub fn size(&self) -> (usize, usize) {
        (self.solids.len(), self.solids.iter().map(|solid| solid.shape.triangles()).sum())
    }

    /// What a ray from `origin` along the unit `direction` meets first within `reach`.
    pub fn cast(&self, origin: Vec3, direction: Vec3, reach: f32) -> Option<Met<Entity>> {
        let mut best: Option<Met<Entity>> = None;
        for solid in &self.solids {
            let from = solid.local.transform_point3(origin);
            let travel = solid.local.transform_vector3(direction * reach);
            let Some((share, [a, b, c])) = solid.shape.cross(from, travel) else { continue };
            if best.is_none_or(|best| share * reach < best.distance) {
                let [a, b, c] = [a, b, c].map(|corner| solid.world.transform_point3(corner));
                best = Some(Met { distance: share * reach, normal: (b - a).cross(c - a).normalize_or_zero(), what: solid.entity });
            }
        }
        best
    }

    /// What a body around `center` is pressed into the deepest. The body reaches `support(n)`
    /// from its centre against a surface whose normal is `n`, and no further than `reach`.
    pub fn touch(&self, center: Vec3, reach: f32, support: impl Fn(Vec3) -> f32) -> Option<Touch<Entity>> {
        let mut best: Option<Touch<Entity>> = None;
        for solid in &self.solids {
            let middle = solid.local.transform_point3(center);
            let matrix = solid.local.matrix3;
            let half = Vec3::from(matrix.x_axis.abs() + matrix.y_axis.abs() + matrix.z_axis.abs()) * reach;
            solid.shape.near(middle - half, middle + half, |triangle| {
                let [a, b, c] = triangle.map(|corner| solid.world.transform_point3(corner));
                let point = nearest([a, b, c], center);
                let off = center - point;
                let distance = off.length();
                if distance > reach {
                    return;
                }
                // A centre right on a surface: the surface's own normal.
                let normal = if distance > 1e-5 { off / distance } else { (b - a).cross(c - a).normalize_or_zero() };
                let depth = support(normal) - distance;
                if depth > 0.0 && best.is_none_or(|best| depth > best.depth) {
                    best = Some(Touch { point, normal, depth, what: solid.entity });
                }
            });
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placed(shape: Shape, world: Transform) -> (Solids, Entity) {
        let (entity, world) = (Entity::from_raw_u32(7).unwrap(), world.compute_affine());
        (Solids { solids: vec![Solid { entity, world, local: world.inverse(), shape: Arc::new(shape) }], ..default() }, entity)
    }

    #[test]
    fn a_ray_meets_the_nearest_triangle_of_a_placed_mesh() {
        let shape = Shape::of(&Mesh::from(Cuboid::new(2.0, 2.0, 2.0))).expect("a triangle list");
        assert_eq!(shape.triangles(), 12);
        let (solids, entity) = placed(shape, Transform::from_xyz(0.0, 0.0, -10.0).with_scale(Vec3::splat(2.0)));
        let met = solids.cast(Vec3::ZERO, Vec3::NEG_Z, 20.0).expect("the front face");
        assert!((met.distance - 8.0).abs() < 1e-4 && met.normal.z.abs() > 0.999 && met.what == entity, "{met:?}");
        assert!(solids.cast(Vec3::ZERO, Vec3::NEG_Z, 7.0).is_none(), "out of reach");
        assert!(solids.cast(Vec3::new(5.0, 0.0, 0.0), Vec3::NEG_Z, 20.0).is_none(), "beside it");
        // From inside, the far wall.
        let inside = solids.cast(Vec3::new(0.0, 0.0, -10.0), Vec3::X, 20.0).expect("the wall");
        assert!((inside.distance - 2.0).abs() < 1e-4);
    }

    #[test]
    fn a_body_touches_the_top_and_the_edge_of_a_scaled_box() {
        // A table top: 4 wide, 0.2 thick, its top at y = 1.
        let (solids, entity) = placed(Shape::boxed(Vec3::ZERO, Vec3::splat(0.5)).unwrap(), Transform::from_xyz(0.0, 0.9, 0.0).with_scale(Vec3::new(4.0, 0.2, 4.0)));
        let ball = |_| 0.1;
        // Moving along the top, a ray ahead would meet nothing.
        let top = solids.touch(Vec3::new(0.3, 1.04, 0.0), 0.1, ball).expect("the top");
        assert!(top.normal.distance(Vec3::Y) < 1e-4 && (top.depth - 0.06).abs() < 1e-4 && top.what == entity, "{top:?}");
        assert!(solids.touch(Vec3::new(0.3, 1.11, 0.0), 0.1, ball).is_none(), "above it");
        // Past the edge, off the corner line.
        let edge = solids.touch(Vec3::new(2.05, 1.05, 0.0), 0.1, ball).expect("the edge");
        assert!((edge.normal - Vec3::new(1.0, 1.0, 0.0).normalize()).length() < 1e-3 && edge.point.distance(Vec3::new(2.0, 1.0, 0.0)) < 1e-4, "{edge:?}");
        // A flat body lying down reaches less upwards than sideways.
        let flat = |normal: Vec3| normal.abs().dot(Vec3::new(0.3, 0.02, 0.3));
        assert!(solids.touch(Vec3::new(0.0, 1.05, 0.0), 0.5, flat).is_none());
        assert!(solids.touch(Vec3::new(0.0, 1.01, 0.0), 0.5, flat).is_some());
    }
}
