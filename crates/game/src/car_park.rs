//! The car parks near the road (`Route::car_parks`): their ground paved
//! with asphalt, laid on it as paint is (`drape.rs`, under the ways that
//! cross them), and near the route the white lines of their bays: on
//! both sides of their aisles (`Way::parking`), square to them, where
//! they have some, else along their sides; none on an aisle, a house or
//! the route's road, nor across another.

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
/// A bay where the car park leaves no room for a whole one: as deep as it
/// leaves, this deep at least.
const BAY_SHORTEST_M: f32 = 3.5;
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
        // The houses that may touch it: all of a town's, looked at for
        // every bay, took tens of seconds.
        let (low, high) = outline.iter().fold(
            (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
            |(low, high), p| (low.min(*p), high.max(*p)),
        );
        let (low, high) = (low - Vec2::splat(1.0), high + Vec2::splat(1.0));
        let houses: Vec<&[[f32; 2]]> = route
            .buildings
            .iter()
            .map(|b| b.2.as_slice())
            .filter(|walls| {
                let (from, to) = walls.iter().fold(
                    (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
                    |(from, to), p| (from.min(Vec2::from(*p)), to.max(Vec2::from(*p))),
                );
                from.cmple(high).all() && to.cmpge(low).all()
            })
            .collect();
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
                && !houses
                    .iter()
                    .any(|walls| crate::life::touches(walls, p, 0.3))
        };
        // Its aisles: the ways of the data that run in it.
        let aisles: Vec<(Vec<Vec2>, f32)> = route
            .ways
            .iter()
            .filter(|way| way.parking && runs_in(&outline, way))
            .map(|way| {
                let points = way.points.iter().map(|p| Vec2::from(*p)).collect();
                (points, way.width / 2.0)
            })
            .collect();
        // Each stretch a row of bays is painted along: where it starts,
        // where it ends, and which way into the bays.
        let mut rows: Vec<(Vec2, Vec2, Vec2, f32)> = Vec::new();
        for (points, half) in &aisles {
            // On both sides of each of its stretches, the lines from its
            // edge out.
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let Some(along) = (b - a).try_normalize() else {
                    continue;
                };
                for out in [along.perp(), -along.perp()] {
                    rows.push((a, b, out, half + 0.6));
                }
            }
        }
        if aisles.is_empty() {
            // Along each side, bays square to it, their lines reaching in
            // from it.
            let count = outline.len();
            let clockwise = crate::route::twice_area(&outline) < 0.0;
            for k in 0..count {
                let (a, b) = (outline[k], outline[(k + 1) % count]);
                let Some(along) = (b - a).try_normalize() else {
                    continue;
                };
                // Into the car park from its side.
                let into = if clockwise {
                    -along.perp()
                } else {
                    along.perp()
                };
                rows.push((a, b, into, 0.3));
            }
        }
        // The lines painted so far, none across another.
        let mut painted: Vec<(Vec2, Vec2)> = Vec::new();
        for (a, b, into, from) in rows {
            let length = a.distance(b);
            if length < BAY_WIDE_M * 3.0 {
                continue;
            }
            let along = (b - a) / length;
            let bays = (length / BAY_WIDE_M).floor() as usize;
            let start = (length - bays as f32 * BAY_WIDE_M) / 2.0;
            for j in 0..=bays {
                let foot = a + along * (start + j as f32 * BAY_WIDE_M) + into * from;
                // As deep as there is room for, half a metre at a time.
                let deep = [BAY_DEEP_M, 4.5, 4.0, BAY_SHORTEST_M]
                    .into_iter()
                    .find(|deep| {
                        let tip = foot + into * deep;
                        free(tip) && free((foot + tip) / 2.0)
                    });
                let Some(deep) = deep else {
                    continue;
                };
                let tip = foot + into * deep;
                if !free(foot)
                    || painted
                        .iter()
                        .any(|(c, d)| apart(foot, tip, *c, *d) < BAY_WIDE_M * 0.6)
                {
                    continue;
                }
                painted.push((foot, tip));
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

/// Whether a way runs in an outline: half its length at least, a metre at
/// a time.
fn runs_in(outline: &[Vec2], way: &Way) -> bool {
    let (mut all, mut within) = (0, 0);
    for pair in way.points.windows(2) {
        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
        let pieces = a.distance(b).ceil().max(1.0) as usize;
        for k in 0..pieces {
            all += 1;
            within += usize::from(inside(outline, a.lerp(b, (k as f32 + 0.5) / pieces as f32)));
        }
    }
    all > 0 && within * 2 >= all
}

/// How far apart two lines are: none where they cross.
fn apart(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> f32 {
    let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
    let crossing = side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0;
    if crossing {
        return 0.0;
    }
    use crate::route::to_segment;
    to_segment(a, c, d)
        .min(to_segment(b, c, d))
        .min(to_segment(c, a, b))
        .min(to_segment(d, a, b))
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

    #[test]
    fn its_bays_are_on_both_sides_of_its_aisle() {
        // An aisle 5 m wide along the car park's middle, z = 22.
        let mut route = parked();
        route.ways.push(
            serde_json::from_str(
                r#"{"kind":0,"width":5,"points":[[118,22],[162,22]],"lanes":2,"parking":true}"#,
            )
            .unwrap(),
        );
        let m = car_parks(&route);
        let lines: Vec<[glam::Vec3; 3]> = m
            .faces()
            .filter(|(_, color)| *color == rgb(0xe8e6df))
            .map(|(corners, _)| corners)
            .collect();
        let (north, south) = (
            lines
                .iter()
                .filter(|c| c.iter().all(|p| p.z > 24.5))
                .count(),
            lines
                .iter()
                .filter(|c| c.iter().all(|p| p.z < 19.5))
                .count(),
        );
        // Some fifteen lines a side, two triangles each.
        assert!(north >= 2 * 12 && south >= 2 * 12, "{north} {south}");
        assert_eq!(north + south, lines.len());
        // Square to the aisle: each line 5 m long across it, narrow along it.
        for corners in &lines {
            let span = |f: fn(&glam::Vec3) -> f32| {
                let values = corners.iter().map(f);
                values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
            };
            assert!(span(|p| p.x) <= LINE_M + 1e-3, "{corners:?}");
        }
        // And none along its sides, which it has no need of.
        assert!(
            lines
                .iter()
                .all(|c| c.iter().all(|p| p.z > 13.0 && p.z < 31.0))
        );
        // A narrow one, 14 m across: shorter bays on both sides.
        route.car_parks[0] = vec![[120.0, 15.0], [160.0, 15.0], [160.0, 29.0], [120.0, 29.0]];
        let m = car_parks(&route);
        let lines: Vec<[glam::Vec3; 3]> = m
            .faces()
            .filter(|(_, color)| *color == rgb(0xe8e6df))
            .map(|(corners, _)| corners)
            .collect();
        let north = lines.iter().filter(|c| c.iter().all(|p| p.z > 24.5));
        let south = lines.iter().filter(|c| c.iter().all(|p| p.z < 19.5));
        assert!(north.count() >= 2 * 12 && south.count() >= 2 * 12);
        assert!(
            lines
                .iter()
                .all(|c| c.iter().all(|p| p.z > 15.0 && p.z < 29.0))
        );
    }
}
