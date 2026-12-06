//! A thing's surface points sorted into a grid, so that a finger asks only the few points next
//! to it whether it touches the thing: closing a hand on thousands of points this way takes a
//! fraction of a millisecond instead of tens of them.

use bevy::prelude::*;

/// At most this many cells; a larger thing gets larger cells.
const MOST_CELLS: usize = 150_000;

/// Surface points with the way the surface faces at each, in cells of a grid.
pub(crate) struct Near {
    low: Vec3,
    cell: f32,
    cells: [usize; 3],
    /// Where each cell's points start in `points` (one more entry than cells).
    starts: Vec<u32>,
    points: Vec<(Vec3, Vec3)>,
}

impl Near {
    /// `points` in cells about `cell` wide.
    pub(crate) fn new(points: Vec<(Vec3, Vec3)>, cell: f32) -> Self {
        let (low, high) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(low, high), (at, _)| (low.min(*at), high.max(*at)));
        let span = (high - low).max(Vec3::ZERO);
        let mut cell = cell.max(1e-5);
        let count = |cell: f32| (span / cell).to_array().map(|side| side as usize + 1);
        while points.is_empty() || count(cell).iter().product::<usize>() > MOST_CELLS {
            if points.is_empty() {
                return Self { low: Vec3::ZERO, cell, cells: [1; 3], starts: vec![0, 0], points };
            }
            cell *= 1.25;
        }
        let cells = count(cell);
        let index = |at: Vec3| {
            let [x, y, z] = ((at - low) / cell).to_array().map(|along| along as usize);
            (x.min(cells[0] - 1) * cells[1] + y.min(cells[1] - 1)) * cells[2] + z.min(cells[2] - 1)
        };
        let mut starts = vec![0u32; cells.iter().product::<usize>() + 1];
        for (at, _) in &points {
            starts[index(*at) + 1] += 1;
        }
        for cell in 1..starts.len() {
            starts[cell] += starts[cell - 1];
        }
        let mut next = starts.clone();
        let mut sorted = vec![(Vec3::ZERO, Vec3::ZERO); points.len()];
        for point in points {
            let cell = index(point.0);
            sorted[next[cell] as usize] = point;
            next[cell] += 1;
        }
        Self { low, cell, cells, starts, points: sorted }
    }

    fn in_cell(&self, x: isize, y: isize, z: isize) -> &[(Vec3, Vec3)] {
        let cell = (x as usize * self.cells[1] + y as usize) * self.cells[2] + z as usize;
        &self.points[self.starts[cell] as usize..self.starts[cell + 1] as usize]
    }

    /// The points in the cells within `reach` of `point`.
    fn about(&self, point: Vec3, reach: f32) -> impl Iterator<Item = &(Vec3, Vec3)> {
        // A side the point is off of gives a range that ends before it starts: no cells.
        let side = |side: usize| {
            let cell = |at: f32| ((at - self.low[side]) / self.cell).floor() as isize;
            cell(point[side] - reach).max(0)..=cell(point[side] + reach).min(self.cells[side] as isize - 1)
        };
        let (xs, ys, zs) = (side(0), side(1), side(2));
        xs.flat_map(move |x| {
            let zs = zs.clone();
            ys.clone().flat_map(move |y| zs.clone().map(move |z| (x, y, z)))
        })
        .flat_map(|(x, y, z)| self.in_cell(x, y, z))
    }

    /// Whether a ball of `radius` at `point` touches a point.
    pub(crate) fn touches(&self, point: Vec3, radius: f32) -> bool {
        self.about(point, radius).any(|(at, _)| at.distance_squared(point) < radius * radius)
    }

    /// How far `point` is from the surface; negative behind it. A point further than `far`
    /// from every point is `far` away, on the side its nearest point of all tells.
    pub(crate) fn gap(&self, point: Vec3, far: f32) -> f32 {
        let nearest = |points: &mut dyn Iterator<Item = &(Vec3, Vec3)>| points.min_by(|a, b| a.0.distance_squared(point).total_cmp(&b.0.distance_squared(point))).copied();
        let signed = |(at, normal): (Vec3, Vec3)| at.distance(point) * if (point - at).dot(normal) < 0.0 { -1.0 } else { 1.0 };
        // Wider and wider, until the nearest found is nearer than the cells not yet looked at.
        let mut reach = self.cell;
        while reach < far {
            if let Some(found) = nearest(&mut self.about(point, reach)).filter(|(at, _)| at.distance(point) <= reach) {
                return signed(found);
            }
            reach *= 2.0;
        }
        match nearest(&mut self.about(point, far)).filter(|(at, _)| at.distance(point) <= far) {
            Some(found) => signed(found),
            None => nearest(&mut self.points.iter()).map_or(far, |found| far.copysign(signed(found))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sphere of `radius` about `middle` as points.
    fn ball(middle: Vec3, radius: f32) -> Vec<(Vec3, Vec3)> {
        (0..2000)
            .map(|index| {
                let (y, turn) = (1.0 - (index as f32 + 0.5) / 1000.0, index as f32 * 2.399963);
                let out = Vec3::new((1.0 - y * y).sqrt() * turn.cos(), y, (1.0 - y * y).sqrt() * turn.sin());
                (middle + out * radius, out)
            })
            .collect()
    }

    #[test]
    fn the_grid_answers_as_asking_every_point_does() {
        let middle = Vec3::new(0.3, -0.2, 0.1);
        let points = ball(middle, 0.1);
        let near = Near::new(points.clone(), 0.013);
        for step in 0..400 {
            let out = Vec3::new((step as f32 * 0.37).sin(), (step as f32 * 0.91).cos(), (step as f32 * 1.7).sin()).normalize();
            let probe = middle + out * (step as f32 * 0.0007);
            let all = points.iter().map(|(at, _)| at.distance(probe)).fold(f32::MAX, f32::min);
            assert_eq!(near.touches(probe, 0.02), all < 0.02, "{probe}");
            let gap = near.gap(probe, 0.08);
            let truly = (probe.distance(middle) - 0.1).clamp(-0.08, 0.08);
            assert!((gap - truly).abs() < 0.012, "{probe}: {gap} for {truly}");
        }
        assert!(Near::new(Vec::new(), 0.01).gap(Vec3::ZERO, 0.05) == 0.05 && !Near::new(Vec::new(), 0.01).touches(Vec3::ZERO, 1.0));
    }
}
