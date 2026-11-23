//! Walls (`Route::walls`): of stone, with a coping, a couple of metres
//! high; a wall that holds the ground up is as high as the step it holds
//! and a little more. Where a wall would stand on the road's pavement, its
//! verge or the strip where cars park, it stands just beyond them, and so
//! beside another way it runs along; it opens where a way goes through
//! it, and stops at a railway, in water, in a house and on a bridge.

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Climate, Cover, Houses, Line, Route, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::life::{dice, pick};

const THICK_M: f32 = 0.45;
/// How far beyond what lies beside the road a wall stands, at least.
const BEYOND_M: f32 = 0.35;
/// Moved further than this from where the data put it, a wall is not drawn
/// there.
const MOVED_M: f32 = 3.0;
/// How long a piece of wall is at most, metres: each piece is level.
const PIECE_M: f32 = 3.0;
/// Walls this close to the road have their coping; further, a plain top.
const COPED_WITHIN_M: f32 = 200.0;

const LIMESTONE: [u32; 4] = [0xd8ccb0, 0xcfc2a5, 0xc9bfa6, 0xbdb39b];
const DRY_STONE: [u32; 3] = [0xb8a07a, 0xa89272, 0xc4ae88];

/// Where each piece of a wall stands, or None where it does not.
fn spots(
    route: &Route,
    line: &Line,
    ways: &Ways,
    houses: &Houses,
    points: &[[f32; 2]],
) -> Vec<Option<Vec2>> {
    let runs = |a: [f32; 2], b: [f32; 2]| (Vec2::from(b) - Vec2::from(a)).normalize_or(Vec2::X);
    let mut out = vec![spot(
        route,
        line,
        ways,
        houses,
        Vec2::from(points[0]),
        runs(points[0], points[1]),
    )];
    for pair in points.windows(2) {
        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
        let steps = a.distance(b).ceil().max(1.0) as usize;
        for s in 1..=steps {
            out.push(spot(
                route,
                line,
                ways,
                houses,
                a.lerp(b, s as f32 / steps as f32),
                runs(pair[0], pair[1]),
            ));
        }
    }
    out
}

fn spot(
    route: &Route,
    line: &Line,
    ways: &Ways,
    houses: &Houses,
    p: Vec2,
    runs: Vec2,
) -> Option<Vec2> {
    let mut p = p;
    if let Some((d, k, away)) = line.off(p.x, p.y) {
        if route.on_bridge(k) || d < route.half_width_at(k) + 0.3 {
            return None;
        }
        let beside = route.beside(k);
        let taken = [
            beside.edge + route.shoulder_at(k),
            beside.walk.1,
            beside.park.map_or(0.0, |park| park.1),
        ]
        .into_iter()
        .fold(0.0, f32::max)
            + BEYOND_M
            + THICK_M / 2.0;
        if d < taken {
            if taken - d > MOVED_M {
                return None;
            }
            p += Vec2::from(away) * (taken - d);
        }
    }
    // Beside a way it runs along, just beyond it; where a way goes through
    // it, open.
    let reach = |way: &Way| {
        (way.kind != Way::STREAM && way.heights.is_none()).then_some(way.width / 2.0 + 0.6)
    };
    if let Some((depth, out, along)) = ways.intrusion(p.x, p.y, reach) {
        if runs.dot(Vec2::from(along)).abs() < 0.7 || depth > MOVED_M {
            return None;
        }
        p += Vec2::from(out) * (depth + 0.05);
    }
    let blocked = ways.within(p.x, p.y, reach)
        || route.by_a_railway(p.x, p.y)
        || route.grid.cover_at(p.x, p.y) == Some(Cover::Water)
        || houses.within(p.x, p.y, 0.0);
    (!blocked).then_some(p)
}

pub fn walls(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    if route.walls.is_empty() {
        return m;
    }
    let (line, ways, houses) = (
        Line::of(route),
        Ways::of(route),
        Houses::of(&route.buildings),
    );
    let g = &route.grid;
    let stones: &[u32] = if route.climate == Climate::Mediterranean {
        &DRY_STONE
    } else {
        &LIMESTONE
    };
    for (n, wall) in route.walls.iter().enumerate() {
        let k = n as u32;
        // A ruin's stones are older, mossy.
        let stone = if wall.ruin {
            crate::geometry::mix(pick(stones, k, 41), rgb(0x6f7a5a), 0.25)
        } else {
            pick(stones, k, 41)
        };
        let coping = crate::geometry::mix(stone, rgb(0x7d776c), 0.3);
        let high = 1.5 + dice(k, 42) * 0.8;
        let spots = spots(route, &line, &ways, &houses, &wall.points);
        let mut i = 0;
        while i + 1 < spots.len() {
            let (Some(p), Some(_)) = (spots[i], spots[i + 1]) else {
                i += 1;
                continue;
            };
            // As far as the wall runs on, up to a piece's length.
            let mut j = i + 1;
            while j + 1 < spots.len()
                && spots[j + 1].is_some()
                && spots[j + 1].is_some_and(|q| q.distance(p) <= PIECE_M)
            {
                j += 1;
            }
            let q = spots[j].unwrap_or(p);
            let piece = i as u32;
            i = j;
            let length = p.distance(q);
            if length < 0.2 {
                continue;
            }
            // A ruin has fallen here and there, and stands as high as
            // what is left.
            if wall.ruin && dice(k.wrapping_mul(97) ^ piece, 43) < 0.25 {
                continue;
            }
            let high = if wall.ruin {
                0.4 + dice(k.wrapping_mul(89) ^ piece, 44) * 2.0
            } else {
                high
            };
            let along = (q - p) / length;
            let side = Vec2::new(-along.y, along.x);
            let middle = (p + q) / 2.0;
            let grounds = [p, q].map(|r| g.height(r.x, r.y));
            let (low, top) = if wall.retaining {
                // The ground on either side: the wall stands as high as the
                // higher, and a little more.
                let sides = [p, q]
                    .into_iter()
                    .flat_map(|r| [r + side * 1.2, r - side * 1.2])
                    .map(|r| g.height(r.x, r.y));
                let (lo, hi) =
                    sides.fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(h), hi.max(h)));
                (
                    lo.min(grounds[0]).min(grounds[1]) - 0.3,
                    hi.max(grounds[0]).max(grounds[1]) + 0.45,
                )
            } else {
                (
                    grounds[0].min(grounds[1]) - 0.4,
                    grounds[0].max(grounds[1]) + high,
                )
            };
            let turn = Quat::from_rotation_y((-along.y).atan2(along.x));
            let half = Vec3::new(length / 2.0 + 0.02, (top - low) / 2.0, THICK_M / 2.0);
            m.cuboid(
                Vec3::new(middle.x, (low + top) / 2.0, middle.y),
                half,
                turn,
                stone,
            );
            let near = !wall.ruin
                && line
                    .off(middle.x, middle.y)
                    .is_some_and(|(d, _, _)| d < COPED_WITHIN_M);
            if near {
                m.cuboid(
                    Vec3::new(middle.x, top + 0.06, middle.y),
                    Vec3::new(half.x, 0.06, THICK_M / 2.0 + 0.05),
                    turn,
                    coping,
                );
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> Route {
        Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap()
    }

    #[test]
    fn nothing_of_a_wall_stands_on_the_road_nor_beside_it() {
        let route = village();
        assert_eq!(route.walls.len(), 5);
        assert_eq!(route.walls.iter().filter(|wall| wall.ruin).count(), 1);
        let m = walls(&route);
        assert!(m.triangle_count() > 0);
        let line = Line::of(&route);
        for corner in m.corners() {
            if let Some((d, k, _)) = line.off(corner.x, corner.z) {
                let beside = route.beside(k);
                assert!(
                    d > beside.walk.1.max(beside.edge + route.shoulder_at(k)) + 0.3,
                    "a wall at {corner}, {d:.2} m from the road's middle"
                );
            }
        }
    }

    #[test]
    fn a_way_goes_through_a_wall() {
        let route = village();
        let m = walls(&route);
        // The side street (x = -40) goes through the wall along the street,
        // the track (x = -250) through the wall that holds up the verge.
        for x in [-40.0f32, -250.0] {
            assert!(
                !m.corners()
                    .any(|c| (c.x - x).abs() < 1.5 && c.z.abs() < 10.0),
                "a wall across the way at x = {x}"
            );
        }
    }
}
