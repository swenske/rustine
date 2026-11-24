//! Cemeteries: a wall of stone around each, its gate in the middle of the
//! side that runs along the nearest road, a cross in the middle and, near
//! the route, graves in rows (the cypresses along the wall are trees of
//! the file). A way that runs along the wall leaves it whole; one that
//! goes through it opens it.

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Line, Route, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::route::chance;

/// How high a cemetery's wall stands, and how thick it is, metres.
pub const WALL_M: f32 = 1.8;
const WALL_THICK_M: f32 = 0.4;
/// How wide its gate is.
const GATE_M: f32 = 3.2;
/// Graves are put in the cemeteries this close to the road, no further.
const GRAVES_WITHIN_M: f32 = 300.0;

const WALL: u32 = 0xc4baa6;
const COPING: u32 = 0xa9a092;
/// The stones of the graves: limestone, grey and black granite, marble.
const STONES: [u32; 5] = [0xbdb8ae, 0x9d9a94, 0x5f5d5b, 0xdad5ca, 0x8a8478];

/// The cemeteries of a route.
pub fn cemeteries(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    let (line, ways) = (Line::of(route), Ways::of(route));
    for (n, ring) in route.cemeteries.iter().enumerate() {
        let outline: Vec<Vec2> = ring.iter().map(|p| Vec2::from(*p)).collect();
        // The houses that matter are those near by: the rest are not asked.
        let middle = outline.iter().copied().sum::<Vec2>() / outline.len() as f32;
        let reach = outline
            .iter()
            .map(|p| p.distance(middle))
            .fold(0.0, f32::max)
            + 5.0;
        let near_houses: Vec<&[[f32; 2]]> = route
            .buildings
            .iter()
            .filter(|b| {
                b.2.first()
                    .is_some_and(|p| Vec2::from(*p).distance(middle) < reach + 40.0)
            })
            .map(|b| b.2.as_slice())
            .collect();
        // Where nothing of it may stand: in a house (a chapel stands in
        // some), on the road and its sides, on another way.
        let free_here = |p: Vec2| {
            !near_houses
                .iter()
                .any(|outline| crate::life::touches(outline, p, 0.6))
                && {
                    let off_the_road = line.off(p.x, p.y).is_none_or(|(d, k, _)| {
                        d > route.half_width_at(k) + route.shoulder_at(k) + 0.5
                    });
                    let on_a_way = ways.within(p.x, p.y, |way| {
                        (way.kind != Way::STREAM && way.heights.is_none())
                            .then_some(way.width / 2.0 + 0.4)
                    });
                    off_the_road && !on_a_way
                }
        };
        // Where its wall, running `along`, may stand: as the rest, but a
        // way opens it only where it goes through it, not where it runs
        // along it.
        let wall_here = |p: Vec2, along: Vec2| {
            !near_houses
                .iter()
                .any(|outline| crate::life::touches(outline, p, 0.6))
                && line
                    .off(p.x, p.y)
                    .is_none_or(|(d, k, _)| d > route.half_width_at(k) + route.shoulder_at(k) + 0.5)
                && ways
                    .intrusion(p.x, p.y, |way| {
                        (way.kind != Way::STREAM && way.heights.is_none())
                            .then_some(way.width / 2.0 + 0.4)
                    })
                    .is_none_or(|(_, _, runs)| Vec2::from(runs).dot(along).abs() > ALONG_COS)
        };
        // The roads, tracks and paths about it, and the route's road: what
        // its gate opens towards.
        let mut roads: Vec<Vec2> = route.line.iter().map(|p| Vec2::new(p[0], p[1])).collect();
        for way in &route.ways {
            if matches!(way.kind, Way::ROAD | Way::TRACK | Way::PATH) && way.heights.is_none() {
                roads.extend(
                    way.points
                        .iter()
                        .map(|p| Vec2::from(*p))
                        .filter(|p| p.distance(middle) < reach + 150.0),
                );
            }
        }
        wall(&mut m, route, &roads, &outline, &wall_here);
        let close = route
            .line
            .iter()
            .any(|p| Vec2::new(p[0], p[1]).distance(middle) < GRAVES_WITHIN_M);
        if close {
            graves(&mut m, route, &outline, n as u32, &free_here);
        }
        if inside(&outline, middle) && free_here(middle) {
            cross(&mut m, ground(route, middle), 3.6);
        }
    }
    m
}

fn ground(route: &Route, p: Vec2) -> Vec3 {
    Vec3::new(p.x, route.grid.height(p.x, p.y), p.y)
}

/// Whether a point is inside an outline.
pub fn inside(outline: &[Vec2], p: Vec2) -> bool {
    let mut hit = false;
    for (k, a) in outline.iter().enumerate() {
        let b = outline[(k + 1) % outline.len()];
        if (a.y <= p.y) != (b.y <= p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            hit = !hit;
        }
    }
    hit
}

/// How far a point is from an outline's sides.
fn to_outline(outline: &[Vec2], p: Vec2) -> f32 {
    (0..outline.len())
        .map(|k| crate::route::to_segment(p, outline[k], outline[(k + 1) % outline.len()]))
        .fold(f32::MAX, f32::min)
}

/// Within so much of the nearest a side comes to a road, it runs along it,
/// metres.
const ALONG_THE_ROAD_M: f32 = 3.0;
/// A way runs along the wall when it turns from it by less than this
/// angle's cosine (some 35°).
const ALONG_COS: f32 = 0.82;
/// How far behind the wall the ground it holds up is looked at, metres.
const HELD_M: f32 = 1.5;

/// Where the gate is, and how far from a road: on the side of the wall
/// nearest a road, away from its corners, in the middle of the stretch of
/// it that runs along the road (not at the end that happens to come
/// nearest, against a corner).
fn gate_of(roads: &[Vec2], outline: &[Vec2]) -> (f32, Vec2) {
    let n = outline.len();
    // Every point of the sides a gate may be at: its side, where, how far
    // from a road.
    let mut spots: Vec<(usize, Vec2, f32)> = Vec::new();
    for k in 0..n {
        let (a, b) = (outline[k], outline[(k + 1) % n]);
        let pieces = (a.distance(b) / 2.0).ceil().max(1.0) as usize;
        for i in 0..=pieces {
            let p = a.lerp(b, i as f32 / pieces as f32);
            if p.distance(a).min(p.distance(b)) < GATE_M {
                continue;
            }
            let d = roads.iter().map(|q| q.distance(p)).fold(f32::MAX, f32::min);
            spots.push((k, p, d));
        }
    }
    let Some(&(side, _, nearest)) = spots.iter().min_by(|a, b| a.2.total_cmp(&b.2)) else {
        return (f32::MAX, Vec2::ZERO);
    };
    let along: Vec<Vec2> = spots
        .iter()
        .filter(|(k, _, d)| *k == side && *d <= nearest + ALONG_THE_ROAD_M)
        .map(|(_, p, _)| *p)
        .collect();
    let (first, last) = (along[0], along[along.len() - 1]);
    (nearest, (first + last) / 2.0)
}

/// The wall, a couple of metres at a time, each piece level and stepped
/// where the ground slopes, with a coping; open where the gate is, on the
/// side nearest the road, and wherever it would stand on a road or a way.
fn wall(
    m: &mut FlatMesh,
    route: &Route,
    roads: &[Vec2],
    outline: &[Vec2],
    free: &dyn Fn(Vec2, Vec2) -> bool,
) {
    let n = outline.len();
    let gate = gate_of(roads, outline);
    let stone = rgb(WALL);
    let clockwise = crate::route::twice_area(outline) < 0.0;
    for k in 0..n {
        let (a, b) = (outline[k], outline[(k + 1) % n]);
        let length = a.distance(b);
        if length < 0.3 {
            continue;
        }
        let pieces = (length / 2.0).ceil() as usize;
        let along = (b - a) / length;
        // Into the cemetery: where its ground stands higher than the
        // wall's foot (a cemetery up a slope from the road), the wall holds
        // it up and still stands its height above it.
        let into = if clockwise {
            -along.perp()
        } else {
            along.perp()
        };
        for i in 0..pieces {
            let (p, q) = (
                a.lerp(b, i as f32 / pieces as f32),
                a.lerp(b, (i + 1) as f32 / pieces as f32),
            );
            let middle = (p + q) / 2.0;
            let at_the_gate = crate::route::to_segment(gate.1, p, q) < GATE_M / 2.0;
            if at_the_gate || !free(p, along) || !free(middle, along) || !free(q, along) {
                continue;
            }
            let (gp, gq) = (route.grid.height(p.x, p.y), route.grid.height(q.x, q.y));
            let behind = middle + into * HELD_M;
            let gi = route.grid.height(behind.x, behind.y);
            let (low, top) = (gp.min(gq) - 0.4, gp.max(gq).max(gi) + WALL_M);
            let turn = Quat::from_rotation_y((-along.y).atan2(along.x));
            let half = Vec3::new(
                p.distance(q) / 2.0 + 0.02,
                (top - low) / 2.0,
                WALL_THICK_M / 2.0,
            );
            m.cuboid(
                Vec3::new(middle.x, (low + top) / 2.0, middle.y),
                half,
                turn,
                stone,
            );
            m.cuboid(
                Vec3::new(middle.x, top + 0.06, middle.y),
                Vec3::new(half.x, 0.06, WALL_THICK_M / 2.0 + 0.06),
                turn,
                rgb(COPING),
            );
        }
    }
    // Its pillars.
    if gate.0 < f32::MAX {
        let k = (0..n)
            .min_by(|&i, &j| {
                let d =
                    |k: usize| crate::route::to_segment(gate.1, outline[k], outline[(k + 1) % n]);
                d(i).total_cmp(&d(j))
            })
            .unwrap_or(0);
        let along = (outline[(k + 1) % n] - outline[k]).normalize_or(Vec2::X);
        for side in [-1.0, 1.0] {
            let p = gate.1 + along * side * (GATE_M / 2.0 + 0.3);
            if free(p, along) {
                let g = route.grid.height(p.x, p.y);
                m.cuboid(
                    Vec3::new(p.x, g + 1.15, p.y),
                    Vec3::new(0.35, 1.25, 0.35),
                    Quat::from_rotation_y((-along.y).atan2(along.x)),
                    rgb(COPING),
                );
            }
        }
    }
}

/// Graves in rows, along the longest side: a slab on the ground and a
/// headstone, or a cross; here and there a plot left empty, and an aisle
/// down the middle.
fn graves(
    m: &mut FlatMesh,
    route: &Route,
    outline: &[Vec2],
    seed: u32,
    free: &dyn Fn(Vec2) -> bool,
) {
    let n = outline.len();
    let longest = (0..n)
        .max_by(|&i, &j| {
            let len = |k: usize| outline[k].distance(outline[(k + 1) % n]);
            len(i).total_cmp(&len(j))
        })
        .unwrap_or(0);
    let u = (outline[(longest + 1) % n] - outline[longest]).normalize_or(Vec2::X);
    let v = u.perp();
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for p in outline {
        let q = Vec2::new(p.dot(u), p.dot(v));
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let aisle = (lo.x + hi.x) / 2.0;
    let turn = Quat::from_rotation_y((-u.y).atan2(u.x));
    let (rows, columns) = (((hi.y - lo.y) / 3.4) as i32, ((hi.x - lo.x) / 1.5) as i32);
    for row in 0..=rows {
        for column in 0..=columns {
            let (a, b) = (
                lo.x + 1.0 + column as f32 * 1.5,
                lo.y + 1.6 + row as f32 * 3.4,
            );
            if (a - aisle).abs() < 1.4 {
                continue;
            }
            let p = u * a + v * b;
            let roll = chance(seed.wrapping_mul(7919) ^ row as u32, column as u32);
            if roll < 0.12 || !inside(outline, p) || to_outline(outline, p) < 1.4 || !free(p) {
                continue;
            }
            let at = ground(route, p);
            let stone = rgb(STONES[(roll * 97.0) as usize % STONES.len()]);
            // The slab: its top, a hand above the ground.
            let corner = |x: f32, z: f32| at + turn * Vec3::new(x, 0.18, z);
            m.quad_facing(
                corner(-0.42, -0.95),
                corner(0.42, -0.95),
                corner(0.42, 0.95),
                corner(-0.42, 0.95),
                Vec3::Y,
                stone,
            );
            let head = at + turn * Vec3::new(0.0, 0.0, 0.85);
            if roll > 0.9 {
                cross(m, head, 1.1);
            } else {
                let tall = 0.55 + roll * 0.45;
                m.cuboid(
                    head + Vec3::Y * (0.2 + tall / 2.0),
                    Vec3::new(0.36, tall / 2.0, 0.07),
                    turn,
                    stone,
                );
            }
        }
    }
}

/// A cross of stone, `tall` metres high, standing at `foot`.
fn cross(m: &mut FlatMesh, foot: Vec3, tall: f32) {
    let stone = rgb(0x9e978b);
    let width = tall * 0.06;
    m.cuboid(
        foot + Vec3::Y * tall / 2.0,
        Vec3::new(width, tall / 2.0, width),
        Quat::IDENTITY,
        stone,
    );
    m.cuboid(
        foot + Vec3::Y * tall * 0.72,
        Vec3::new(tall * 0.22, width, width),
        Quat::IDENTITY,
        stone,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::{made_up, village};

    #[test]
    fn a_cemetery_has_its_wall_its_gate_and_its_graves() {
        // The village's cemetery, beside the church, fifty metres from the
        // road: walled all round but for its gate, on the side of the road,
        // and full of graves, none in its aisle nor against its wall.
        let route = village();
        let drawn = cemeteries(&route);
        let outline: Vec<Vec2> = route.cemeteries[0].iter().map(|p| Vec2::from(*p)).collect();
        let faces: Vec<_> = drawn.faces().collect();
        let of = |color: u32| faces.iter().filter(move |(_, c)| *c == rgb(color));
        let wall: Vec<Vec3> = of(WALL).flat_map(|(corners, _)| corners.to_vec()).collect();
        assert!(
            wall.iter()
                .any(|p| p.y > route.grid.height(p.x, p.z) + WALL_M - 0.1)
        );
        // The gate: on the side nearest the road (the north side, z = -50),
        // a gap of a piece of wall or two; the other sides are whole.
        let spans: Vec<(Vec3, Vec3)> = of(WALL)
            .map(|(corners, _)| {
                let lo = corners[0].min(corners[1]).min(corners[2]);
                let hi = corners[0].max(corners[1]).max(corners[2]);
                (lo, hi)
            })
            .collect();
        // The longest stretch of a side no wall stands on, a quarter of a
        // metre at a time.
        let widest_gap =
            |on_side: &dyn Fn(&Vec3) -> bool, along: &dyn Fn(&Vec3) -> f32, length: f32| {
                let (mut run, mut widest) = (0.0f32, 0.0f32);
                for step in 2..(length * 4.0) as i32 - 1 {
                    let at = step as f32 * 0.25;
                    let covered = spans.iter().any(|(lo, hi)| {
                        on_side(lo) && on_side(hi) && along(lo) <= at && at <= along(hi)
                    });
                    run = if covered { 0.0 } else { run + 0.25 };
                    widest = widest.max(run);
                }
                widest
            };
        let north = widest_gap(&|p| (p.z + 50.0).abs() < 0.5, &|p| p.x - 20.0, 50.0);
        let south = widest_gap(&|p| (p.z + 80.0).abs() < 0.5, &|p| p.x - 20.0, 50.0);
        let west = widest_gap(&|p| (p.x - 20.0).abs() < 0.5, &|p| p.z + 80.0, 30.0);
        assert!(north > 3.0, "{north}");
        assert!(south < 0.3 && west < 0.3, "{south} {west}");
        let stones: usize = STONES.iter().map(|c| of(*c).count()).sum();
        assert!(stones > 14 * 100, "{stones}");
        for (corners, color) in &faces {
            if !STONES.iter().any(|c| *color == rgb(*c)) {
                continue;
            }
            for p in corners {
                let flat = Vec2::new(p.x, p.z);
                assert!(
                    inside(&outline, flat) && to_outline(&outline, flat) > 0.3,
                    "a grave at {p}"
                );
            }
        }
        // A route without cemeteries has none.
        assert_eq!(cemeteries(&made_up()).triangle_count(), 0);
    }

    /// The pieces of a cemetery's wall: their lowest and highest corners.
    fn wall_spans(m: &FlatMesh) -> Vec<(Vec3, Vec3)> {
        m.faces()
            .filter(|(_, c)| *c == rgb(WALL))
            .map(|(corners, _)| {
                let lo = corners[0].min(corners[1]).min(corners[2]);
                let hi = corners[0].max(corners[1]).max(corners[2]);
                (lo, hi)
            })
            .collect()
    }

    #[test]
    fn a_way_along_the_wall_leaves_it_whole_and_one_through_it_opens_it() {
        let mut route = village();
        let track = |points: Vec<[f32; 2]>| Way {
            kind: Way::TRACK,
            width: 3.0,
            points,
            heights: None,
            lanes: None,
            oneway: 0,
            street: false,
            foot: false,
            surface: None,
            speed: None,
            parking: false,
        };
        // Along the west side, its middle 1.7 m out of it; through the
        // south side.
        route.ways.push(track(vec![[18.3, -88.0], [18.3, -42.0]]));
        route.ways.push(track(vec![[45.0, -95.0], [45.0, -65.0]]));
        let spans = wall_spans(&cemeteries(&route));
        let covered = |on_side: &dyn Fn(&Vec3) -> bool, along: &dyn Fn(&Vec3) -> f32, at: f32| {
            spans
                .iter()
                .any(|(lo, hi)| on_side(lo) && on_side(hi) && along(lo) <= at && at <= along(hi))
        };
        let west = |p: &Vec3| (p.x - 20.0).abs() < 0.5;
        for k in 2..118 {
            let at = k as f32 * 0.25;
            assert!(
                covered(&west, &|p| p.z + 80.0, at),
                "the west side open at {at}"
            );
        }
        let south = |p: &Vec3| (p.z + 80.0).abs() < 0.5;
        assert!(
            !covered(&south, &|p| p.x - 20.0, 25.0),
            "the track goes through"
        );
    }

    #[test]
    fn the_gate_is_in_the_middle_of_the_side_along_the_road() {
        // A square 40 m a side; a road along its north side, 5 m out,
        // coming 2 m nearer at its east end.
        let outline = [
            Vec2::new(0.0, 0.0),
            Vec2::new(40.0, 0.0),
            Vec2::new(40.0, 40.0),
            Vec2::new(0.0, 40.0),
        ];
        let roads: Vec<Vec2> = (0..=50)
            .map(|k| {
                let x = -5.0 + k as f32;
                Vec2::new(x, -5.0 + (x / 40.0).clamp(0.0, 1.0) * 2.0)
            })
            .collect();
        let (_, gate) = gate_of(&roads, &outline);
        assert!(gate.y.abs() < 1e-3, "{gate}");
        assert!((gate.x - 20.0).abs() < 6.0, "{gate}");
    }
}
