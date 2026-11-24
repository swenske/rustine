//! Walls (`Route::walls`): of stone, with a coping, a couple of metres
//! high; a wall that holds the ground up is as high as the step it holds
//! and a little more. Where a wall would stand on the road's pavement, its
//! verge or the strip where cars park, it stands just beyond them, and so
//! beside another way it runs along; it opens where a way goes through
//! it, and stops at a railway, in water, in a house and on a bridge. So
//! do the fences (`Route::fences`, [`fences`]): posts and wire, rails,
//! pickets, railings or panels.

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Climate, Cover, FenceKind, Houses, Line, Route, Way, Ways};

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

/// How far apart a fence's posts are, metres.
const POST_EVERY_M: f32 = 2.5;
/// How near the road a fence has its wires, pickets and bars drawn,
/// metres: further, its posts and rails are what is seen of it.
const FINE_WITHIN_M: f32 = 60.0;

/// The fences: of each kind, along their lines where they may stand (as
/// walls do).
pub fn fences(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    if route.fences.is_empty() {
        return m;
    }
    let (line, ways, houses) = (
        Line::of(route),
        Ways::of(route),
        Houses::of(&route.buildings),
    );
    let g = &route.grid;
    let nearness = crate::route::Nearness::of(route);
    let ground = |p: Vec2| Vec3::new(p.x, g.height(p.x, p.y), p.y);
    let (wood, wire, metal) = (rgb(0x8a6a48), rgb(0x8a8d8f), rgb(0x3a3d40));
    for (n, fence) in route.fences.iter().enumerate() {
        let k = n as u32;
        let spots = spots(route, &line, &ways, &houses, &fence.points);
        // Its posts along each run of spots it stands on.
        let mut posts: Vec<Option<Vec2>> = Vec::new();
        let mut since = f32::MAX;
        let mut last: Option<Vec2> = None;
        for spot in spots {
            match (spot, last) {
                (Some(p), Some(q)) => {
                    since += p.distance(q);
                    if since >= POST_EVERY_M {
                        posts.push(Some(p));
                        since = 0.0;
                    }
                }
                (Some(p), None) => {
                    posts.push(Some(p));
                    since = 0.0;
                }
                (None, Some(_)) => posts.push(None),
                (None, None) => {}
            }
            last = spot;
        }
        let near = fence
            .points
            .iter()
            .any(|p| nearness.within(p[0], p[1], FINE_WITHIN_M));
        let board = pick(&[0x7a5c40, 0x6e5238, 0x86684a], k, 61);
        for pair in posts.windows(2) {
            let (Some(a), Some(b)) = (pair[0], pair[1]) else {
                continue;
            };
            let (from, to) = (ground(a), ground(b));
            let across = (to - from).cross(Vec3::Y).normalize_or(Vec3::X);
            let band = |m: &mut FlatMesh, low: f32, high: f32, color| {
                m.quad_both(
                    from + Vec3::Y * low,
                    to + Vec3::Y * low,
                    to + Vec3::Y * high,
                    from + Vec3::Y * high,
                    across,
                    color,
                );
            };
            let post = |m: &mut FlatMesh, at: Vec3, high: f32, thick: f32, color| {
                m.cuboid(
                    at + Vec3::Y * (high / 2.0 - 0.15),
                    Vec3::new(thick, high / 2.0 + 0.15, thick),
                    Quat::IDENTITY,
                    color,
                );
            };
            match fence.kind {
                FenceKind::Wire => {
                    post(&mut m, from, 1.2, 0.045, wood);
                    if near {
                        for high in [0.35, 0.75, 1.1] {
                            band(&mut m, high - 0.012, high + 0.012, wire);
                        }
                    }
                }
                FenceKind::Rails => crate::life::fence(&mut m, from, to),
                FenceKind::Pickets => {
                    let pale = pick(&[0xd8d0bc, 0xc8b896, 0xe4e0d6], k, 62);
                    band(&mut m, 0.25, 0.32, pale);
                    band(&mut m, 0.78, 0.85, pale);
                    let count = if near {
                        (a.distance(b) / 0.16) as usize
                    } else {
                        0
                    };
                    for s in 0..count {
                        let at = from.lerp(to, (s as f32 + 0.5) / count as f32);
                        let half = (to - from).normalize_or(Vec3::X) * 0.04;
                        m.quad_both(
                            at - half,
                            at + half,
                            at + half + Vec3::Y * 1.0,
                            at - half + Vec3::Y * 0.95,
                            across,
                            pale,
                        );
                    }
                    post(&mut m, from, 1.05, 0.04, pale);
                }
                FenceKind::Railing => {
                    post(&mut m, from, 1.3, 0.035, metal);
                    band(&mut m, 1.22, 1.28, metal);
                    band(&mut m, 0.12, 0.16, metal);
                    let count = if near {
                        (a.distance(b) / 0.14) as usize
                    } else {
                        0
                    };
                    for s in 0..count {
                        let at = from.lerp(to, (s as f32 + 0.5) / count as f32);
                        m.beam(at, at + Vec3::Y * 1.25, 0.02, metal);
                    }
                }
                FenceKind::Panel => {
                    post(&mut m, from, 1.85, 0.06, crate::route::brighten(board, 0.8));
                    band(&mut m, 0.0, 1.8, board);
                }
                FenceKind::Other => {}
            }
        }
        // The last post of each run.
        for pair in posts.windows(2) {
            if let (Some(a), None) = (pair[0], pair[1]) {
                m.cuboid(
                    ground(a) + Vec3::Y * 0.45,
                    Vec3::new(0.045, 0.6, 0.045),
                    Quat::IDENTITY,
                    wood,
                );
            }
        }
    }
    m
}

/// Whether a fence of the route runs within `reach` of a point: where the
/// game would put a paddock's fence of its own, the real one stands.
pub fn fenced(route: &Route, near: &rustine_world::Near<usize>, p: Vec2, reach: f32) -> bool {
    near.around(p.x, p.y).any(|n| {
        route.fences[n]
            .points
            .windows(2)
            .any(|pair| rustine_world::to_segment(p.x, p.y, pair[0], pair[1]).0 < reach)
    })
}

/// The fences of a route filed by where they run.
pub fn fences_near(route: &Route) -> rustine_world::Near<usize> {
    let mut near = rustine_world::Near::new();
    for (n, fence) in route.fences.iter().enumerate() {
        for pair in fence.points.windows(2) {
            near.add_along(pair[0], pair[1], n);
        }
    }
    near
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

    #[test]
    fn the_fences_stand_off_the_road_and_the_games_own_keep_off_them() {
        let route = crate::route::tests::village();
        assert_eq!(route.fences.len(), 4);
        let m = fences(&route);
        assert!(m.triangle_count() > 50, "{}", m.triangle_count());
        // Nothing of them on the road.
        let line = Line::of(&route);
        for p in m.positions() {
            if let Some((d, k, _)) = line.off(p[0], p[2]) {
                assert!(d > route.half_width_at(k), "{p:?}");
            }
        }
        // Along the meadow, the real fence: none of the game's there.
        let near = fences_near(&route);
        assert!(fenced(&route, &near, Vec2::new(-160.0, 21.0), 6.0));
        assert!(!fenced(&route, &near, Vec2::new(-160.0, 40.0), 6.0));
    }
}
