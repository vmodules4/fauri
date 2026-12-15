//! A mesh's triangles in its own space, sorted into a grid of cells over its bounds: a short
//! ray (a frame of a flight is a few centimetres) is tried against the triangles of the cells
//! its box touches, not against all of them.

use bevy::{
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
    render::render_resource::PrimitiveTopology,
};

/// Cells along each side of a mesh's bounds, for a mesh of so many triangles.
fn cells_for(triangles: usize) -> usize {
    match triangles {
        0..64 => 1,
        64..1024 => 6,
        _ => 12,
    }
}

pub(super) struct Shape {
    triangles: Vec<[Vec3; 3]>,
    min: Vec3,
    max: Vec3,
    /// Cells along each side.
    side: usize,
    /// Per cell (x, then y, then z), the triangles whose boxes touch it.
    cells: Vec<Vec<u32>>,
}

/// Where the segment from `origin` along `travel` crosses the triangle (either side), as a
/// share of it.
fn crosses([a, b, c]: [Vec3; 3], origin: Vec3, travel: Vec3) -> Option<f32> {
    let (ab, ac) = (b - a, c - a);
    let p = travel.cross(ac);
    let det = ab.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let from = origin - a;
    let u = from.dot(p) / det;
    let q = from.cross(ab);
    let v = travel.dot(q) / det;
    let t = ac.dot(q) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&t)).then_some(t)
}

impl Shape {
    /// None for what is not a triangle list or is kept on the graphics card only (text, panels).
    pub fn of(mesh: &Mesh) -> Option<Self> {
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            return None;
        }
        let Ok(VertexAttributeValues::Float32x3(positions)) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION) else { return None };
        let corner = |index: usize| positions.get(index).map(|position| Vec3::from(*position));
        let indices: Vec<usize> = match mesh.try_indices_option().ok()? {
            Some(Indices::U16(indices)) => indices.iter().map(|index| *index as usize).collect(),
            Some(Indices::U32(indices)) => indices.iter().map(|index| *index as usize).collect(),
            None => (0..positions.len()).collect(),
        };
        Self::from_triangles(indices.as_chunks::<3>().0.iter().filter_map(|corners| Some([corner(corners[0])?, corner(corners[1])?, corner(corners[2])?])).collect())
    }

    /// A box around `center`, `half` its size.
    pub fn boxed(center: Vec3, half: Vec3) -> Option<Self> {
        const FACES: [[usize; 4]; 6] = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
        let corner = |index: usize| center + half * Vec3::from_array([1, 2, 4].map(|bit| if index & bit == 0 { -1.0 } else { 1.0 }));
        Self::from_triangles(FACES.iter().flat_map(|[a, b, c, d]| [[corner(*a), corner(*b), corner(*c)], [corner(*a), corner(*c), corner(*d)]]).collect())
    }

    /// None without triangles.
    pub fn from_triangles(triangles: Vec<[Vec3; 3]>) -> Option<Self> {
        let points = || triangles.iter().flatten().copied();
        let (min, max) = (points().reduce(Vec3::min)?, points().reduce(Vec3::max)?);
        let side = cells_for(triangles.len());
        let mut shape = Self { triangles, min, max, side, cells: vec![Vec::new(); side * side * side] };
        for index in 0..shape.triangles.len() {
            let [a, b, c] = shape.triangles[index];
            for cell in shape.touched(a.min(b).min(c), a.max(b).max(c)) {
                shape.cells[cell].push(index as u32);
            }
        }
        Some(shape)
    }

    pub fn triangles(&self) -> usize {
        self.triangles.len()
    }

    /// The cells a box touches.
    fn touched(&self, low: Vec3, high: Vec3) -> impl Iterator<Item = usize> + use<> {
        let size = (self.max - self.min).max(Vec3::splat(1e-6));
        let side = self.side;
        let along = |value: f32, axis: usize| (((value - self.min[axis]) / size[axis] * side as f32).floor().max(0.0) as usize).min(side - 1);
        let (from, to) = ([0, 1, 2].map(|axis| along(low[axis], axis)), [0, 1, 2].map(|axis| along(high[axis], axis)));
        (from[2]..=to[2]).flat_map(move |z| (from[1]..=to[1]).flat_map(move |y| (from[0]..=to[0]).map(move |x| x + side * (y + side * z))))
    }

    /// Calls `each` with the triangles of the cells a box touches (one may come more than once).
    pub fn near(&self, low: Vec3, high: Vec3, mut each: impl FnMut([Vec3; 3])) {
        if low.cmpgt(self.max).any() || high.cmplt(self.min).any() {
            return;
        }
        for cell in self.touched(low, high) {
            for index in &self.cells[cell] {
                each(self.triangles[*index as usize]);
            }
        }
    }

    /// Where the segment from `origin` along `travel` first crosses the mesh, as a share of it,
    /// and the triangle crossed.
    pub fn cross(&self, origin: Vec3, travel: Vec3) -> Option<(f32, [Vec3; 3])> {
        let (low, high) = (origin.min(origin + travel), origin.max(origin + travel));
        if low.cmpgt(self.max).any() || high.cmplt(self.min).any() {
            return None;
        }
        let mut best: Option<(f32, [Vec3; 3])> = None;
        for cell in self.touched(low, high) {
            for index in &self.cells[cell] {
                let triangle = self.triangles[*index as usize];
                if let Some(share) = crosses(triangle, origin, travel)
                    && best.is_none_or(|(nearest, _)| share < nearest)
                {
                    best = Some((share, triangle));
                }
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_ray_finds_the_triangle_in_its_cells() {
        let shape = Shape::of(&Sphere::new(1.0).mesh().uv(32, 18)).expect("a triangle list");
        // Out through the top of the ball, and a long ray right through it.
        let (share, _) = shape.cross(Vec3::new(0.05, 0.9, 0.05), Vec3::Y * 0.2).expect("the shell");
        assert!((0.9 + share * 0.2 - 1.0).abs() < 0.01, "{share}");
        let (through, _) = shape.cross(Vec3::new(-3.0, 0.1, 0.0), Vec3::X * 6.0).expect("the near side");
        assert!((through * 6.0 - 2.0).abs() < 0.02, "{through}");
        assert!(shape.cross(Vec3::new(0.0, 0.5, 0.0), Vec3::X * 0.1).is_none(), "inside, short of the shell");
        assert!(shape.cross(Vec3::new(2.0, 2.0, 2.0), Vec3::X).is_none(), "outside the bounds");
    }

    #[test]
    fn a_box_is_twelve_triangles_and_a_small_box_finds_those_next_to_it() {
        let shape = Shape::boxed(Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 2.0, 3.0)).expect("triangles");
        assert_eq!(shape.triangles(), 12);
        assert_eq!((shape.min, shape.max), (Vec3::new(0.0, -2.0, -3.0), Vec3::new(2.0, 2.0, 3.0)));
        let mut found = 0;
        shape.near(Vec3::splat(-0.1), Vec3::splat(0.1), |_| found += 1);
        assert_eq!(found, 12, "one cell: all of them");
        shape.near(Vec3::splat(5.0), Vec3::splat(6.0), |_| panic!("outside the bounds"));
    }
}
