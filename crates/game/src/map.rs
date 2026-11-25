//! A route seen from above, north up, for the menus (beside its profile)
//! and the HUD (with the riders on it): its line in pieces of one
//! surface, fitted in a square, the longer of its two sides filling it
//! and the other one centred.

use rustine_world::{Overview, Route, Surface};

/// How many points of a route's line the HUD's map is drawn with.
pub const POINTS: usize = 400;

/// A route's line, in a square box: each point from 0 to 1 across (east)
/// and down (south).
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// The line, in pieces of one surface: paved (true) or not.
    pub pieces: Vec<(Vec<(f32, f32)>, bool)>,
    pub start: (f32, f32),
    /// The end: the start again, on a loop.
    pub finish: (f32, f32),
    pub closed: bool,
    /// What takes a point of the world into the box: its corner, and how
    /// much a metre is.
    corner: [f32; 2],
    scale: f32,
}

impl Plan {
    /// From points of a road seen from above (`x` east, `z` south,
    /// metres) and whether it is paved from each to the next; none for a
    /// road of less than two points.
    pub fn of(points: &[[f32; 2]], paved: &[bool], closed: bool) -> Option<Self> {
        if points.len() < 2 {
            return None;
        }
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in points {
            for axis in 0..2 {
                low[axis] = low[axis].min(p[axis]);
                high[axis] = high[axis].max(p[axis]);
            }
        }
        let size = [high[0] - low[0], high[1] - low[1]];
        let side = size[0].max(size[1]).max(1.0);
        // The shorter side centred.
        let corner = [
            low[0] - (side - size[0]) / 2.0,
            low[1] - (side - size[1]) / 2.0,
        ];
        let mut plan = Self {
            pieces: Vec::new(),
            start: (0.0, 0.0),
            finish: (0.0, 0.0),
            closed,
            corner,
            scale: 1.0 / side,
        };
        let paved_at = |k: usize| paved.get(k).copied().unwrap_or(true);
        let mut from = 0;
        while from + 1 < points.len() {
            let mut to = from + 1;
            while to + 1 < points.len() && paved_at(to) == paved_at(from) {
                to += 1;
            }
            plan.pieces.push((
                points[from..=to].iter().map(|p| plan.at(*p)).collect(),
                paved_at(from),
            ));
            from = to;
        }
        if closed {
            // Round to the start.
            let ends = [points[points.len() - 1], points[0]];
            plan.pieces.push((
                ends.iter().map(|p| plan.at(*p)).collect(),
                paved_at(points.len() - 1),
            ));
        }
        plan.start = plan.at(points[0]);
        plan.finish = if closed {
            plan.start
        } else {
            plan.at(points[points.len() - 1])
        };
        Some(plan)
    }

    /// The plan of a route's overview, for the menus.
    pub fn of_overview(overview: &Overview) -> Option<Self> {
        let paved: Vec<bool> = overview
            .points
            .iter()
            .map(|p| p.2 == Surface::Paved)
            .collect();
        Self::of(&overview.plan, &paved, overview.closed)
    }

    /// The plan of a route, with about [`POINTS`] points, for the HUD.
    pub fn of_route(route: &Route) -> Option<Self> {
        let every = (route.line.len() / POINTS).max(1);
        let taken: Vec<usize> = (0..route.line.len()).step_by(every).collect();
        // A road with two ends ends where it ends.
        let last = route.line.len() - 1;
        let taken: Vec<usize> = if !route.closed && taken.last() != Some(&last) {
            taken.into_iter().chain([last]).collect()
        } else {
            taken
        };
        let points: Vec<[f32; 2]> = taken
            .iter()
            .map(|&k| [route.line[k][0], route.line[k][1]])
            .collect();
        let paved: Vec<bool> = taken
            .iter()
            .map(|&k| route.surfaces.get(k).is_none_or(|s| *s == Surface::Paved))
            .collect();
        Self::of(&points, &paved, route.closed)
    }

    /// How many metres the box's side is.
    pub fn side_m(&self) -> f32 {
        1.0 / self.scale
    }

    /// Where a point of the world (`x` east, `z` south, metres) is in the
    /// box.
    pub fn at(&self, point: [f32; 2]) -> (f32, f32) {
        (
            (point[0] - self.corner[0]) * self.scale,
            (point[1] - self.corner[1]) * self.scale,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_road_fills_the_box_the_long_way_and_is_centred_the_other() {
        // 200 m east, then 100 m south: as wide as the box, half as high.
        let points = [[0.0, 0.0], [100.0, 0.0], [200.0, 0.0], [200.0, 100.0]];
        let plan = Plan::of(&points, &[true, true, false, false], false).unwrap();
        assert_eq!(plan.start, (0.0, 0.25));
        assert_eq!(plan.finish, (1.0, 0.75));
        // Two pieces: the asphalt, then the stones from where they start.
        assert_eq!(plan.pieces.len(), 2);
        assert_eq!(
            plan.pieces[0],
            (vec![(0.0, 0.25), (0.5, 0.25), (1.0, 0.25)], true)
        );
        assert_eq!(plan.pieces[1], (vec![(1.0, 0.25), (1.0, 0.75)], false));
        // A point of the world, where it is in the box.
        assert_eq!(plan.at([100.0, 50.0]), (0.5, 0.5));
    }

    #[test]
    fn a_loop_comes_back_to_its_start() {
        let points = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let plan = Plan::of(&points, &[true; 4], true).unwrap();
        assert_eq!(plan.finish, plan.start);
        let last = plan.pieces.last().unwrap();
        assert_eq!(last.0.last(), Some(&plan.start));
        // A road of one point is no road.
        assert!(Plan::of(&points[..1], &[true], false).is_none());
    }
}
