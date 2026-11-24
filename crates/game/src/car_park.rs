//! The car parks near the road (`Route::car_parks`): their ground paved
//! with asphalt, laid on it as paint is (`drape.rs`, under the ways that
//! cross them), and near the route the white lines of their bays along
//! their sides, square to them, none on an aisle, a house or the route's
//! road.

use glam::Vec2;
use rustine_world::{Line, Route, Way, Ways};

use crate::drape::{self, Corner};
use crate::geometry::{FlatMesh, rgb};
use crate::route::{ASPHALT, brighten, chance, triangles_of};

/// How far above the ground the asphalt lies, metres: under the paths and
/// the tracks painted on it (`route::lift_of`), over the fringes of their
/// edges.
pub const LIFT_M: f32 = 0.04;
/// How far above the ground the bays' lines lie.
const LINES_LIFT_M: f32 = 0.045;
/// A bay: how wide, how deep, metres; how wide its lines are.
const BAY_WIDE_M: f32 = 2.5;
const BAY_DEEP_M: f32 = 5.0;
const LINE_M: f32 = 0.12;
/// Bays are painted in the car parks this close to the route, no further.
const BAYS_WITHIN_M: f32 = 200.0;

/// Whether a point is inside an outline.
fn inside(outline: &[Vec2], p: Vec2) -> bool {
    crate::cemetery::inside(outline, p)
}

/// The car parks of a route, paved, their bays painted.
pub fn car_parks(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    if route.car_parks.is_empty() {
        return m;
    }
    let g = &route.grid;
    let (line, ways) = (Line::of(route), Ways::of(route));
    let white = rgb(0xe8e6df);
    for (n, ring) in route.car_parks.iter().enumerate() {
        let outline: Vec<Vec2> = ring.iter().map(|p| Vec2::from(*p)).collect();
        let shade = brighten(rgb(ASPHALT), 0.97 + chance(n as u32, 41) * 0.06);
        for triangle in triangles_of(&outline) {
            let corners: [Corner; 3] = triangle.map(|p| (p, shade));
            drape::triangle(&mut m, g, corners, LIFT_M);
        }
        let near = outline.iter().any(|p| {
            line.off(p.x, p.y)
                .is_some_and(|(d, _, _)| d < BAYS_WITHIN_M)
        });
        if !near {
            continue;
        }
        // Where a bay's line may go: in the car park, off its aisles and
        // the other roads, out of the houses, off the route's road.
        let free = |p: Vec2| {
            inside(&outline, p)
                && !ways.within(p.x, p.y, |way| {
                    matches!(way.kind, Way::ROAD | Way::MOTORWAY).then_some(way.width / 2.0 + 0.5)
                })
                && line
                    .off(p.x, p.y)
                    .is_none_or(|(d, k, _)| d > route.half_width_at(k) + route.shoulder_at(k) + 1.0)
                && !route
                    .buildings
                    .iter()
                    .any(|b| crate::life::touches(&b.2, p, 0.3))
        };
        // Along each side long enough, bays square to it, their lines
        // reaching in from it.
        let count = outline.len();
        let clockwise = crate::route::twice_area(&outline) < 0.0;
        for k in 0..count {
            let (a, b) = (outline[k], outline[(k + 1) % count]);
            let length = a.distance(b);
            if length < BAY_WIDE_M * 3.0 {
                continue;
            }
            let along = (b - a) / length;
            // Into the car park from its side.
            let into = if clockwise {
                -along.perp()
            } else {
                along.perp()
            };
            let bays = (length / BAY_WIDE_M).floor() as usize;
            let start = (length - bays as f32 * BAY_WIDE_M) / 2.0;
            for j in 0..=bays {
                let foot = a + along * (start + j as f32 * BAY_WIDE_M) + into * 0.3;
                let tip = foot + into * BAY_DEEP_M;
                if !(free(foot) && free(tip) && free((foot + tip) / 2.0)) {
                    continue;
                }
                let side = along * (LINE_M / 2.0);
                let corners: [Corner; 4] = [
                    (foot - side, white),
                    (foot + side, white),
                    (tip + side, white),
                    (tip - side, white),
                ];
                drape::quad(&mut m, g, corners, LINES_LIFT_M);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The village of the tests with a car park beside its road, 40 m by
    /// 20 m, an aisle through it.
    fn parked() -> Route {
        let mut route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        route.car_parks = vec![vec![
            [120.0, 12.0],
            [160.0, 12.0],
            [160.0, 32.0],
            [120.0, 32.0],
        ]];
        route
    }

    #[test]
    fn a_car_park_is_paved_and_its_bays_painted_and_none_without_one() {
        let route = parked();
        let m = car_parks(&route);
        let asphalt = m
            .faces()
            .filter(|(_, color)| *color != rgb(0xe8e6df))
            .count();
        let lines = m
            .faces()
            .filter(|(_, color)| *color == rgb(0xe8e6df))
            .count();
        assert!(asphalt >= 2, "{asphalt}");
        assert!(lines >= 2 * 10, "{lines}");
        // Everything of it lies on the ground, in the car park.
        for (corners, _) in m.faces() {
            for c in corners {
                assert!(
                    (119.9..160.1).contains(&c.x) && (11.9..32.1).contains(&c.z),
                    "{c}"
                );
                let above = c.y - route.grid.height(c.x, c.z);
                assert!((0.0..0.1).contains(&above), "{above}");
            }
        }
        let mut none = route.clone();
        none.car_parks.clear();
        assert_eq!(car_parks(&none).triangle_count(), 0);
    }
}
