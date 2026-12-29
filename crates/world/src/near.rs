//! What is near a point of a route: its road, its other ways.
//!
//! A route holds thousands of segments; what stands or moves on it asks
//! of each of its places what is close by. Everything is filed by the
//! square of ground it is on, and only the squares around a point are
//! looked at.

use std::collections::HashMap;

use crate::{Building, Railway, Route, Way};

/// What is near a point: things filed by the square of ground they are on.
pub struct Near<T> {
    squares: HashMap<(i32, i32), Vec<T>>,
}

impl<T: Copy> Near<T> {
    /// The side of a square, metres: nothing is looked for further than
    /// this from a point.
    pub const SQUARE_M: f32 = 32.0;

    pub fn new() -> Self {
        Self {
            squares: HashMap::new(),
        }
    }

    fn square(x: f32, z: f32) -> (i32, i32) {
        (
            (x / Self::SQUARE_M).floor() as i32,
            (z / Self::SQUARE_M).floor() as i32,
        )
    }

    pub fn add(&mut self, x: f32, z: f32, item: T) {
        self.squares
            .entry(Self::square(x, z))
            .or_default()
            .push(item);
    }

    /// Files something under every square a segment goes through.
    pub fn add_along(&mut self, a: [f32; 2], b: [f32; 2], item: T) {
        let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let pieces = (length / (Self::SQUARE_M / 2.0)).ceil().max(1.0) as usize;
        let mut last = None;
        for piece in 0..=pieces {
            let t = piece as f32 / pieces as f32;
            let (x, z) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
            let square = Self::square(x, z);
            if last != Some(square) {
                self.squares.entry(square).or_default().push(item);
                last = Some(square);
            }
        }
    }

    /// What is filed under the square of a point and the eight around it.
    pub fn around(&self, x: f32, z: f32) -> impl Iterator<Item = T> + '_ {
        let (i, j) = Self::square(x, z);
        (-1..=1)
            .flat_map(move |dj| (-1..=1).map(move |di| (i + di, j + dj)))
            .filter_map(|square| self.squares.get(&square))
            .flatten()
            .copied()
    }
}

/// How far a point is from a segment, and the point of the segment it is
/// measured to.
pub fn to_segment(x: f32, z: f32, a: [f32; 2], b: [f32; 2]) -> (f32, [f32; 2]) {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let t = (((x - a[0]) * dx + (z - a[1]) * dz) / (dx * dx + dz * dz).max(1e-9)).clamp(0.0, 1.0);
    let (px, pz) = (a[0] + dx * t, a[1] + dz * t);
    (((x - px).powi(2) + (z - pz).powi(2)).sqrt(), [px, pz])
}

/// The middle of the road, to measure from: the road on the ground, where
/// everything else is. In a tunnel it is under the hill, and what stands
/// over it, or beyond the tunnel's mouth, is far from any road.
pub struct Line<'a> {
    route: &'a Route,
    points: Near<usize>,
}

impl<'a> Line<'a> {
    pub fn of(route: &'a Route) -> Self {
        let mut points = Near::new();
        for (k, p) in route.line.iter().enumerate() {
            if !route.in_tunnel(k) {
                points.add(p[0], p[1], k);
            }
        }
        Self { route, points }
    }

    /// How far a point is from the middle of the road, the point of the
    /// line that is nearest to it, and the way from the road to it (a unit
    /// vector). None far from any road.
    pub fn off(&self, x: f32, z: f32) -> Option<(f32, usize, [f32; 2])> {
        let line = &self.route.line;
        let nearest = self.points.around(x, z).min_by(|a, b| {
            let d = |k: &usize| (line[*k][0] - x).powi(2) + (line[*k][1] - z).powi(2);
            d(a).total_cmp(&d(b))
        })?;
        let last = line.len() - 1;
        let segments = [
            (nearest.checked_sub(1), Some(nearest)),
            (Some(nearest), (nearest < last).then_some(nearest + 1)),
        ];
        let around: Vec<(usize, usize)> = segments
            .into_iter()
            .filter_map(|pair| match pair {
                (Some(a), Some(b)) => Some((a, b)),
                // A loop's last point is followed by its first.
                (None, Some(b)) if self.route.closed => Some((last, b)),
                (Some(a), None) if self.route.closed => Some((a, 0)),
                _ => None,
            })
            .collect();
        let on_ground: Vec<(usize, usize)> = around
            .iter()
            .copied()
            .filter(|&(a, b)| !self.route.in_tunnel(a) && !self.route.in_tunnel(b))
            .collect();
        // At a tunnel's mouth (its first point), what lies beyond it is
        // over the tunnel.
        if let Some(&(a, b)) = around.iter().find(|pair| !on_ground.contains(pair)) {
            let inner = if a == nearest { b } else { a };
            let (m, q) = (line[nearest], line[inner]);
            if (x - q[0]) * (q[0] - m[0]) + (z - q[1]) * (q[1] - m[1]) > 0.0 {
                return None;
            }
        }
        let (d, foot) = if on_ground.is_empty() {
            let m = line[nearest];
            (
                ((x - m[0]).powi(2) + (z - m[1]).powi(2)).sqrt(),
                [m[0], m[1]],
            )
        } else {
            on_ground
                .into_iter()
                .map(|(a, b)| to_segment(x, z, [line[a][0], line[a][1]], [line[b][0], line[b][1]]))
                .min_by(|a, b| a.0.total_cmp(&b.0))?
        };
        let away = if d > 1e-6 {
            [(x - foot[0]) / d, (z - foot[1]) / d]
        } else {
            [0.0, 0.0]
        };
        Some((d, nearest, away))
    }
}

/// The other ways of a route (roads, tracks, paths, streams), to measure
/// from.
pub struct Ways<'a> {
    route: &'a Route,
    parts: Near<(usize, usize)>,
}

impl<'a> Ways<'a> {
    pub fn of(route: &'a Route) -> Self {
        let mut parts = Near::new();
        for (n, way) in route.ways.iter().enumerate() {
            for (k, pair) in way.points.windows(2).enumerate() {
                parts.add_along(pair[0], pair[1], (n, k));
            }
        }
        Self { route, parts }
    }

    /// Whether a point is within reach of the middle of a way: `reach`
    /// says how far that is for each way, metres, or None for a way that
    /// does not count. No further than a square (`Near::SQUARE_M`).
    pub fn within(&self, x: f32, z: f32, reach: impl Fn(&Way) -> Option<f32>) -> bool {
        self.parts.around(x, z).any(|(n, k)| {
            let way = &self.route.ways[n];
            reach(way)
                .is_some_and(|reach| to_segment(x, z, way.points[k], way.points[k + 1]).0 < reach)
        })
    }

    /// The way whose reach a point is deepest within: how deep, the way out
    /// (a unit vector from the way's middle to the point) and the way the
    /// way runs there (a unit vector). None when the point is within reach
    /// of none.
    #[allow(clippy::type_complexity)]
    pub fn intrusion(
        &self,
        x: f32,
        z: f32,
        reach: impl Fn(&Way) -> Option<f32>,
    ) -> Option<(f32, [f32; 2], [f32; 2])> {
        let mut deepest: Option<(f32, [f32; 2], [f32; 2])> = None;
        for (n, k) in self.parts.around(x, z) {
            let way = &self.route.ways[n];
            let Some(reach) = reach(way) else {
                continue;
            };
            let (a, b) = (way.points[k], way.points[k + 1]);
            let (d, foot) = to_segment(x, z, a, b);
            if d >= reach || deepest.is_some_and(|(depth, _, _)| depth >= reach - d) {
                continue;
            }
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2))
                .sqrt()
                .max(1e-6);
            let runs = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
            let out = if d > 1e-4 {
                [(x - foot[0]) / d, (z - foot[1]) / d]
            } else {
                [-runs[1], runs[0]]
            };
            deepest = Some((reach - d, out, runs));
        }
        deepest
    }
}

/// The railways of a route, to keep off: what stands or grows stays
/// clear of their ballast.
pub struct Rails<'a> {
    route: &'a Route,
    parts: Near<(usize, usize)>,
}

impl<'a> Rails<'a> {
    pub fn of(route: &'a Route) -> Self {
        let mut parts = Near::new();
        for (n, rail) in route.railways.iter().enumerate() {
            for (k, pair) in rail.points.windows(2).enumerate() {
                parts.add_along(pair[0], pair[1], (n, k));
            }
        }
        Self { route, parts }
    }

    /// Whether a point is within `more` metres of the ballast of a railway
    /// on the ground (a bridge's: what stands under it stays).
    pub fn near(&self, x: f32, z: f32, more: f32) -> bool {
        self.parts.around(x, z).any(|(n, k)| {
            let rail: &Railway = &self.route.railways[n];
            rail.heights.is_none()
                && to_segment(x, z, rail.points[k], rail.points[k + 1]).0 < rail.half_width() + more
        })
    }
}

/// The buildings of a route, to keep out of: filed under every square
/// their outline spans, so that a point deep inside a large one finds it.
pub struct Houses<'a> {
    buildings: &'a [Building],
    filed: Near<usize>,
}

impl<'a> Houses<'a> {
    pub fn of(buildings: &'a [Building]) -> Self {
        let mut filed = Near::new();
        let step = Near::<usize>::SQUARE_M / 2.0;
        for (n, building) in buildings.iter().enumerate() {
            let ring = &building.2;
            let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
            for p in ring {
                for axis in 0..2 {
                    low[axis] = low[axis].min(p[axis]);
                    high[axis] = high[axis].max(p[axis]);
                }
            }
            let mut x = low[0];
            while x <= high[0] + step {
                let mut z = low[1];
                while z <= high[1] + step {
                    filed.add(x.min(high[0]), z.min(high[1]), n);
                    z += step;
                }
                x += step;
            }
        }
        Self { buildings, filed }
    }

    /// Whether a point is inside a building, or within `margin` metres of
    /// one of its walls.
    pub fn within(&self, x: f32, z: f32, margin: f32) -> bool {
        let mut seen = Vec::new();
        self.filed.around(x, z).any(|n| {
            if seen.contains(&n) {
                return false;
            }
            seen.push(n);
            let ring = &self.buildings[n].2;
            if ring.len() < 3 {
                return false;
            }
            let walls = || ring.iter().zip(ring.iter().cycle().skip(1));
            let mut inside = false;
            for (a, b) in walls() {
                if (a[1] <= z) != (b[1] <= z)
                    && x < a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
                {
                    inside = !inside;
                }
            }
            inside || walls().any(|(a, b)| to_segment(x, z, *a, *b).0 < margin)
        })
    }
}

impl<T: Copy> Default for Near<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a point is inside an outline, or within `reach` of its edge.
pub(crate) fn within_outline(outline: &[[f32; 2]], p: [f32; 2], reach: f32) -> bool {
    let n = outline.len();
    let mut inside = false;
    for k in 0..n {
        let (a, b) = (outline[k], outline[(k + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        let along = [b[0] - a[0], b[1] - a[1]];
        let t = (((p[0] - a[0]) * along[0] + (p[1] - a[1]) * along[1])
            / (along[0] * along[0] + along[1] * along[1]).max(1e-6))
        .clamp(0.0, 1.0);
        if (p[0] - a[0] - along[0] * t).hypot(p[1] - a[1] - along[1] * t) < reach {
            return true;
        }
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_in_a_house_or_close_to_its_walls() {
        let style = crate::Style::default();
        let buildings = [
            Building(
                0,
                6.0,
                vec![[0.0, 0.0], [10.0, 0.0], [10.0, 6.0], [0.0, 6.0]],
                style,
            ),
            // A long shed, longer than a few squares: its middle too.
            Building(
                1,
                8.0,
                vec![[100.0, 0.0], [220.0, 0.0], [220.0, 30.0], [100.0, 30.0]],
                style,
            ),
        ];
        let houses = Houses::of(&buildings);
        assert!(houses.within(5.0, 3.0, 0.0));
        assert!(houses.within(5.0, 6.4, 0.6), "within a trunk of the wall");
        assert!(!houses.within(5.0, 7.0, 0.6));
        assert!(!houses.within(-3.0, 3.0, 0.6));
        assert!(houses.within(160.0, 15.0, 0.0), "deep in the shed");
        assert!(!houses.within(160.0, 45.0, 0.6));
    }
}
