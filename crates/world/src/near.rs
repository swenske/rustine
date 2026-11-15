//! What is near a point of a route: its road, its other ways.
//!
//! A route holds thousands of segments; what stands or moves on it asks
//! of each of its places what is close by. Everything is filed by the
//! square of ground it is on, and only the squares around a point are
//! looked at.

use std::collections::HashMap;

use crate::{Railway, Route, Way};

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

/// The middle of the road, to measure from.
pub struct Line<'a> {
    route: &'a Route,
    points: Near<usize>,
}

impl<'a> Line<'a> {
    pub fn of(route: &'a Route) -> Self {
        let mut points = Near::new();
        for (k, p) in route.line.iter().enumerate() {
            points.add(p[0], p[1], k);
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
        let around = segments.into_iter().filter_map(|pair| match pair {
            (Some(a), Some(b)) => Some((a, b)),
            // A loop's last point is followed by its first.
            (None, Some(b)) if self.route.closed => Some((last, b)),
            (Some(a), None) if self.route.closed => Some((a, 0)),
            _ => None,
        });
        let (d, foot) = around
            .map(|(a, b)| to_segment(x, z, [line[a][0], line[a][1]], [line[b][0], line[b][1]]))
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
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

impl<T: Copy> Default for Near<T> {
    fn default() -> Self {
        Self::new()
    }
}
