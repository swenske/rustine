//! Bridges: what holds up the road where a route says it is on one, and
//! the other roads that have heights of their own.
//!
//! The road itself, its kerbs and its footways are `route::road`'s; here
//! is the rest of the deck, as thick as its span asks (the importer
//! clears what it crosses by that much), its parapets, its piers down to
//! the ground or the water, never on a path nor in the middle of a
//! stream, and at each end an abutment down to the bank. Where the road
//! still stands high above the ground beyond an end (the importer brings
//! it up to the deck), the parapets go on along it on a wall down to the
//! ground, until the road is back near the ground.

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Line, PARAPET_M, PAVEMENT_UP_M, Route, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::route::heading;

/// How high a parapet stands above the footway, metres.
pub const PARAPET_UP_M: f32 = 0.95;
/// How far apart the piers of a bridge are, at most.
pub const PIERS_M: f32 = 30.0;
/// A deck no further above what is under it than this needs no pier.
const LOW_M: f32 = 1.0;
/// How high above the ground the edge of the road beyond a bridge stands,
/// at least, for its parapet to go on along it on a wall; and how far that
/// goes at most.
const APPROACH_UP_M: f32 = 0.5;
const APPROACH_M: f32 = 60.0;

/// The stone and the concrete of a bridge: its sides, its parapets, its
/// underside in its own shade, its piers and abutments.
const SIDE: u32 = 0xb5aea0;
const PARAPET: u32 = 0xc9c2b2;
const UNDER: u32 = 0x8a857c;
const PIER: u32 = 0xa49d90;

/// How thick a deck is, metres, by how long it is: as the importer has it.
pub fn thickness(span: f32) -> f32 {
    (0.8 + span / 150.0).clamp(0.8, 2.2)
}

/// The bridges of a route's road.
pub fn bridges(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    let ways = Ways::of(route);
    let count = route.line.len();
    for bridge in &route.bridges {
        let at: Vec<usize> = bridge.points(count).collect();
        if at.len() < 2 {
            continue;
        }
        let points: Vec<Vec3> = at
            .iter()
            .map(|&k| {
                let p = route.line[k];
                Vec3::new(p[0], p[2], p[1])
            })
            .collect();
        let across: Vec<Vec3> = at
            .iter()
            .map(|&k| {
                let h = heading(route, k);
                Vec3::new(-h.y, 0.0, h.x)
            })
            .collect();
        let inner: Vec<f32> = at.iter().map(|&k| route.deck_half_width_at(k)).collect();
        let span = route.step() * (at.len() - 1) as f32;
        deck(&mut m, &points, &across, &inner, thickness(span), PARAPET_M);
        for pier in piers(route, &ways, &points, &across, &inner, thickness(span)) {
            pier.draw(&mut m);
        }
    }
    for approach in approaches(route) {
        approach_wall(&mut m, route, &approach);
    }
    m
}

/// Where the road stands well above the ground beyond an end of one of
/// its bridges, on one side: that side (1 to the right of the way the
/// road goes, -1 to the left), and the points of the line from the end of
/// the deck outwards, the deck's own first.
#[derive(Debug, Clone, PartialEq)]
pub struct Approach {
    pub side: f32,
    pub points: Vec<usize>,
}

/// How high the edge of the road stands above the ground at a point, on a
/// side.
fn edge_above(route: &Route, k: usize, side: f32) -> f32 {
    let p = route.line[k];
    let h = heading(route, k);
    let out = route.half_width_at(k) + route.shoulder_at(k) + PARAPET_M;
    let at = Vec2::new(p[0], p[1]) + Vec2::new(-h.y, h.x) * side * out;
    p[2] - route.grid.height(at.x, at.y)
}

/// The approaches of a route's bridges where the road stands high above
/// the ground ([`Approach`]).
pub fn approaches(route: &Route) -> Vec<Approach> {
    let count = route.line.len();
    let reach = (APPROACH_M / route.step().max(0.5)) as usize;
    let mut out = Vec::new();
    for bridge in &route.bridges {
        let at: Vec<usize> = bridge.points(count).collect();
        let (Some(&first), Some(&last)) = (at.first(), at.last()) else {
            continue;
        };
        for (end, way) in [(first, -1isize), (last, 1)] {
            for side in [-1.0f32, 1.0] {
                let mut points = vec![end];
                for n in 1..=reach as isize {
                    let k = end as isize + way * n;
                    let k = if route.closed {
                        k.rem_euclid(count as isize) as usize
                    } else if (0..count as isize).contains(&k) {
                        k as usize
                    } else {
                        break;
                    };
                    if route.on_bridge(k) || edge_above(route, k, side) < APPROACH_UP_M {
                        break;
                    }
                    points.push(k);
                }
                if points.len() >= 2 {
                    out.push(Approach { side, points });
                }
            }
        }
    }
    out
}

/// The parapet going on beyond a bridge's end, on a wall down to the
/// ground: from the deck's parapet, drawn in to the edge of the road, as
/// high, and closed at its far end.
fn approach_wall(m: &mut FlatMesh, route: &Route, approach: &Approach) {
    let (wall, side_color) = (rgb(PARAPET), rgb(SIDE));
    let s = approach.side;
    let n = approach.points.len();
    let top = PAVEMENT_UP_M + PARAPET_UP_M;
    let spots: Vec<(Vec3, Vec3, f32)> = approach
        .points
        .iter()
        .enumerate()
        .map(|(j, &k)| {
            let p = route.line[k];
            let h = heading(route, k);
            let deck = route.deck_half_width_at(k);
            let road = route.half_width_at(k) + route.shoulder_at(k);
            // From the deck's parapet to the road's edge, over two points.
            let inner = if j == 0 {
                deck
            } else {
                road + (deck - road) * (1.0 - j as f32 / 2.0).max(0.0)
            };
            (
                Vec3::new(p[0], p[2], p[1]),
                Vec3::new(-h.y, 0.0, h.x) * s,
                inner,
            )
        })
        .collect();
    let ground = |p: Vec3| route.grid.height(p.x, p.z) - 0.3;
    for j in 0..n - 1 {
        let (a, b) = (spots[j], spots[j + 1]);
        let at = |spot: (Vec3, Vec3, f32), out: f32, up: f32| spot.0 + spot.1 * out + Vec3::Y * up;
        let (ai, bi) = (a.2, b.2);
        let (ao, bo) = (a.2 + PARAPET_M, b.2 + PARAPET_M);
        // Its face to the road, its top, and its outer face down to the
        // ground.
        m.quad_facing(
            at(a, ai, -0.1),
            at(b, bi, -0.1),
            at(b, bi, top),
            at(a, ai, top),
            -a.1,
            wall,
        );
        m.quad_facing(
            at(a, ai, top),
            at(b, bi, top),
            at(b, bo, top),
            at(a, ao, top),
            Vec3::Y,
            wall,
        );
        let (fa, fb) = (at(a, ao, 0.0), at(b, bo, 0.0));
        m.quad_facing(
            at(a, ao, top),
            at(b, bo, top),
            fb.with_y(ground(fb)),
            fa.with_y(ground(fa)),
            a.1,
            side_color,
        );
    }
    // Its far end, closed.
    let end = spots[n - 1];
    let away = (spots[n - 1].0 - spots[n - 2].0)
        .with_y(0.0)
        .normalize_or(Vec3::X);
    let (i, o) = (end.0 + end.1 * end.2, end.0 + end.1 * (end.2 + PARAPET_M));
    m.quad_facing(
        i + Vec3::Y * top,
        o + Vec3::Y * top,
        o.with_y(ground(o)),
        i.with_y(ground(i)),
        away,
        side_color,
    );
}

/// A pier of a bridge: where it stands, which way the bridge goes there
/// (a unit vector on the ground), half its thickness along the bridge and
/// half its width across it, and from how deep to how high it goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pier {
    pub at: Vec2,
    pub along: Vec2,
    pub thick: f32,
    pub wide: f32,
    pub foot: f32,
    pub top: f32,
}

impl Pier {
    fn draw(&self, m: &mut FlatMesh) {
        let turn = Quat::from_rotation_y((-self.along.y).atan2(self.along.x));
        m.cuboid(
            Vec3::new(self.at.x, (self.foot + self.top) / 2.0, self.at.y),
            Vec3::new(self.thick, (self.top - self.foot) / 2.0, self.wide),
            turn,
            rgb(PIER),
        );
    }

    /// How far `p` is from its sides (0 inside it).
    pub fn distance(&self, p: Vec2) -> f32 {
        let d = p - self.at;
        let across = Vec2::new(-self.along.y, self.along.x);
        let (x, z) = (d.dot(self.along).abs(), d.dot(across).abs());
        Vec2::new((x - self.thick).max(0.0), (z - self.wide).max(0.0)).length()
    }
}

/// Every pier of a route: its road's bridges', and those of the other
/// roads that have heights of their own. What goes on the water keeps
/// clear of them.
pub fn piers_of(route: &Route) -> Vec<Pier> {
    let ways = Ways::of(route);
    let line = Line::of(route);
    let count = route.line.len();
    let mut out = Vec::new();
    for bridge in &route.bridges {
        let at: Vec<usize> = bridge.points(count).collect();
        if at.len() < 2 {
            continue;
        }
        let points: Vec<Vec3> = at
            .iter()
            .map(|&k| {
                let p = route.line[k];
                Vec3::new(p[0], p[2], p[1])
            })
            .collect();
        let across: Vec<Vec3> = at
            .iter()
            .map(|&k| {
                let h = heading(route, k);
                Vec3::new(-h.y, 0.0, h.x)
            })
            .collect();
        let inner: Vec<f32> = at.iter().map(|&k| route.deck_half_width_at(k)).collect();
        let span = route.step() * (at.len() - 1) as f32;
        out.extend(piers(
            route,
            &ways,
            &points,
            &across,
            &inner,
            thickness(span),
        ));
    }
    for way in route.ways.iter().filter(|way| way.heights.is_some()) {
        let points = crate::route::way_line(route, way);
        let lift = crate::route::lift_of(way.kind);
        out.extend(side_piers(route, &line, &points, way.width / 2.0, lift));
    }
    out
}

/// A deck along `points`: on each side a parapet from `inner[k]` to
/// `inner[k] + parapet` metres across, standing on a footway as high as a
/// pavement; the side of it down to `thick` under the road, the
/// underside, and at each end an abutment down to the ground and the
/// parapets' ends.
pub fn deck(
    m: &mut FlatMesh,
    points: &[Vec3],
    across: &[Vec3],
    inner: &[f32],
    thick: f32,
    parapet: f32,
) {
    let n = points.len();
    let (side, wall, under) = (rgb(SIDE), rgb(PARAPET), rgb(UNDER));
    let (foot, top) = (PAVEMENT_UP_M, PAVEMENT_UP_M + PARAPET_UP_M);
    let at = |k: usize, out: f32, up: f32| points[k] + across[k] * out + Vec3::Y * up;
    for k in 0..n - 1 {
        for s in [-1.0f32, 1.0] {
            let (a, b) = (s * inner[k], s * inner[k + 1]);
            let (oa, ob) = (s * (inner[k] + parapet), s * (inner[k + 1] + parapet));
            let toward = across[k] * s;
            // The parapet's face to the road, its top, and the bridge's
            // side from the top of the parapet down to its underside.
            m.quad_facing(
                at(k, a, foot),
                at(k + 1, b, foot),
                at(k + 1, b, top),
                at(k, a, top),
                -toward,
                wall,
            );
            m.quad_facing(
                at(k, a, top),
                at(k + 1, b, top),
                at(k + 1, ob, top),
                at(k, oa, top),
                Vec3::Y,
                wall,
            );
            m.quad_facing(
                at(k, oa, top),
                at(k + 1, ob, top),
                at(k + 1, ob, -thick),
                at(k, oa, -thick),
                toward,
                side,
            );
        }
        let (wa, wb) = (inner[k] + parapet, inner[k + 1] + parapet);
        m.quad_facing(
            at(k, -wa, -thick),
            at(k + 1, -wb, -thick),
            at(k + 1, wb, -thick),
            at(k, wa, -thick),
            -Vec3::Y,
            under,
        );
    }
    // At each end the parapets stop, and an abutment holds the deck up from
    // the bank, its face to the span.
    for (k, out) in [
        (0, points[0] - points[1]),
        (n - 1, points[n - 1] - points[n - 2]),
    ] {
        let out = out.with_y(0.0).normalize_or(Vec3::X);
        let w = inner[k] + parapet;
        for s in [-1.0f32, 1.0] {
            let (a, b) = (s * inner[k], s * w);
            m.quad_facing(
                at(k, a, foot),
                at(k, b, foot),
                at(k, b, top),
                at(k, a, top),
                out,
                wall,
            );
        }
        m.quad_facing(
            at(k, -w, -thick),
            at(k, w, -thick),
            at(k, w, -thick - 6.0),
            at(k, -w, -thick - 6.0),
            -out,
            rgb(PIER),
        );
    }
}

/// The piers of a bridge: as many as keep them no further apart than
/// `PIERS_M`, from its underside down into the ground, where the deck is
/// high enough to need one; moved a little along it rather than stand on
/// a way or in the middle of a stream, and left out where it cannot be.
fn piers(
    route: &Route,
    ways: &Ways,
    points: &[Vec3],
    across: &[Vec3],
    inner: &[f32],
    thick: f32,
) -> Vec<Pier> {
    let mut out = Vec::new();
    let n = points.len();
    let span = route.step() * (n - 1) as f32;
    let count = (span / PIERS_M).ceil() as usize;
    if count < 2 {
        return out;
    }
    let in_the_way = |p: Vec2| {
        ways.within(p.x, p.y, |way| match way.kind {
            Way::STREAM => Some(way.width / 2.0 + 1.0),
            _ if way.heights.is_none() => Some(way.width / 2.0 + 0.8),
            _ => None,
        })
    };
    for i in 1..count {
        let wanted = (i * (n - 1)) as f32 / count as f32;
        let tries = [0.0f32, 1.0, -1.0, 2.0, -2.0];
        let Some(k) = tries
            .iter()
            .map(|shift| (wanted + shift).round() as isize)
            .filter(|k| (1..n as isize - 1).contains(k))
            .map(|k| k as usize)
            .find(|&k| {
                let half = inner[k] * 0.7;
                [-half, 0.0, half].iter().all(|out| {
                    let p = points[k] + across[k] * *out;
                    !in_the_way(Vec2::new(p.x, p.z))
                })
            })
        else {
            continue;
        };
        let (c, half) = (points[k], inner[k] * 0.7);
        let ground = [-half, 0.0, half]
            .iter()
            .map(|out| {
                let p = c + across[k] * *out;
                route.grid.height(p.x, p.z)
            })
            .fold(f32::MAX, f32::min);
        let underside = c.y - thick;
        if underside - ground < LOW_M {
            continue;
        }
        out.push(Pier {
            at: Vec2::new(c.x, c.z),
            along: Vec2::new(across[k].z, -across[k].x),
            thick: 0.6,
            wide: half,
            foot: ground - 0.5,
            top: underside,
        });
    }
    out
}

/// Another road's bridge: its parapets on each side of its band (`half`
/// its width, drawn `lift` above `points`), and where it stands well above
/// the ground, its sides, its underside and its piers, lighter than the
/// route's own; never a pier on the route's road (a motorway's deck over
/// the cutting the route goes through under it).
pub fn side_deck(
    m: &mut FlatMesh,
    route: &Route,
    line: &Line,
    points: &[Vec3],
    half: f32,
    lift: f32,
) {
    let n = points.len();
    if n < 2 {
        return;
    }
    let raised: Vec<Vec3> = points
        .iter()
        .map(|p| *p + Vec3::Y * (lift - PAVEMENT_UP_M))
        .collect();
    let across: Vec<Vec3> = (0..n)
        .map(|k| {
            let along = (points[(k + 1).min(n - 1)] - points[k.saturating_sub(1)])
                .with_y(0.0)
                .normalize_or(Vec3::X);
            Vec3::new(-along.z, 0.0, along.x)
        })
        .collect();
    let inner = vec![half; n];
    // Only where it stands above the ground: elsewhere the ground hides it.
    let above = |k: usize| points[k].y - route.grid.height(points[k].x, points[k].z) > 0.8;
    let mut k = 0;
    while k < n {
        if !above(k) {
            k += 1;
            continue;
        }
        let from = k.saturating_sub(1);
        while k < n && above(k) {
            k += 1;
        }
        let to = k.min(n - 1);
        if to > from {
            deck(
                m,
                &raised[from..=to],
                &across[from..=to],
                &inner[from..=to],
                0.6,
                0.2,
            );
        }
    }
    for pier in side_piers(route, line, points, half, lift) {
        pier.draw(m);
    }
}

/// The piers of another road's bridge (`side_deck`): every 25 m where it
/// stands well above the ground, never on the route's road.
fn side_piers(route: &Route, line: &Line, points: &[Vec3], half: f32, lift: f32) -> Vec<Pier> {
    let mut out = Vec::new();
    let n = points.len();
    if n < 2 {
        return out;
    }
    let raised: Vec<Vec3> = points
        .iter()
        .map(|p| *p + Vec3::Y * (lift - PAVEMENT_UP_M))
        .collect();
    let across: Vec<Vec3> = (0..n)
        .map(|k| {
            let along = (points[(k + 1).min(n - 1)] - points[k.saturating_sub(1)])
                .with_y(0.0)
                .normalize_or(Vec3::X);
            Vec3::new(-along.z, 0.0, along.x)
        })
        .collect();
    let above = |k: usize| points[k].y - route.grid.height(points[k].x, points[k].z) > 0.8;
    let mut k = 0;
    while k < n {
        if !above(k) {
            k += 1;
            continue;
        }
        let from = k.saturating_sub(1);
        while k < n && above(k) {
            k += 1;
        }
        let to = k.min(n - 1);
        if to > from {
            let mut s = 0.0;
            for j in from + 1..to {
                s += points[j].distance(points[j - 1]);
                if s < 25.0 {
                    continue;
                }
                s = 0.0;
                let c = raised[j];
                let ground = route.grid.height(c.x, c.z);
                if c.y - 0.6 - ground < 2.0 {
                    continue;
                }
                let on_the_road = line.off(c.x, c.z).is_some_and(|(d, k, _)| {
                    d < route.half_width_at(k) + route.shoulder_at(k) + half * 0.6 + 1.0
                });
                if on_the_road {
                    // The next point may stand clear of it.
                    s = 25.0;
                    continue;
                }
                out.push(Pier {
                    at: Vec2::new(c.x, c.z),
                    along: Vec2::new(across[j].z, -across[j].x),
                    thick: 0.4,
                    wide: half * 0.6,
                    foot: ground - 0.5,
                    top: c.y - 0.6,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::life::{Built, by_the_road};
    use crate::route::tests::{made_up, village};
    use crate::route::{road, ways};
    use rustine_world::Line;

    fn same(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4)
    }

    /// The points of the village's road that are on its bridge.
    fn on_the_bridge(route: &Route) -> Vec<usize> {
        route.bridges[0].points(route.line.len()).collect()
    }

    #[test]
    fn a_road_without_bridges_has_none() {
        let route = made_up();
        assert_eq!(bridges(&route).triangle_count(), 0);
        let road = road(&route);
        assert!(!road.faces().any(|(_, color)| same(color, rgb(PARAPET))));
    }

    #[test]
    fn a_bridge_has_its_deck_parapets_piers_and_abutments() {
        // The village's road crosses its ravine on a bridge of some fifty
        // metres, nine above the river.
        let route = village();
        let drawn = bridges(&route);
        let at = on_the_bridge(&route);
        let (first, last) = (route.line[at[0]], route.line[at[at.len() - 1]]);
        let span = route.step() * (at.len() - 1) as f32;
        let faces: Vec<_> = drawn.faces().collect();
        let of = |color: u32| faces.iter().filter(move |(_, c)| same(*c, rgb(color)));
        // Parapets on both sides, all along (where the road bends, a
        // parapet's corners are a little ahead or behind the line's), a
        // metre above the footway.
        for s in [-1.0f32, 1.0] {
            let along: Vec<f32> = of(PARAPET)
                .flat_map(|(corners, _)| corners.iter())
                .filter(|p| p.z * s > 2.0)
                .map(|p| p.x)
                .collect();
            let (west, east) = along
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
            assert!(
                west <= first[0] + 0.3 && east >= last[0] - 0.3,
                "{west}..{east}"
            );
        }
        let top = of(PARAPET)
            .flat_map(|(corners, _)| corners.iter())
            .map(|p| p.y - route.line[at[0]][2])
            .fold(f32::MIN, f32::max);
        assert!(top > 0.9, "{top}");
        // An underside, as deep under the road as the span asks.
        let deepest = of(UNDER)
            .flat_map(|(corners, _)| corners.iter())
            .map(|p| {
                let (_, k, _) = Line::of(&route).off(p.x, p.z).unwrap();
                route.line[k][2] - p.y
            })
            .fold(f32::MIN, f32::max);
        assert!((deepest - thickness(span)).abs() < 0.05, "{deepest}");
        // Piers: one at least, each from the ground or the river up to the
        // deck, none in the middle of the river.
        let mut piers = Vec::new();
        for (corners, _) in of(PIER) {
            for p in corners {
                if (p.x - first[0]).abs() > 1.0 && (p.x - last[0]).abs() > 1.0 {
                    piers.push(*p);
                }
            }
        }
        assert!(!piers.is_empty());
        for p in &piers {
            assert!((p.x - RIVER_X).abs() > 1.5, "a pier in the river at {p}");
        }
        let lowest = piers
            .iter()
            .map(|p| p.y - route.grid.height(p.x, p.z))
            .fold(f32::MAX, f32::min);
        assert!(lowest < -0.2, "{lowest}");
        // An abutment at each end, down into the bank.
        for end in [first, last] {
            let reaches = of(PIER).any(|(corners, _)| {
                corners
                    .iter()
                    .any(|p| (p.x - end[0]).abs() < 0.5 && p.y < route.grid.height(p.x, p.z))
            });
            assert!(reaches, "no abutment at x = {}", end[0]);
        }
    }

    #[test]
    fn a_deck_over_the_road_stands_on_no_pier_on_it() {
        // A motorway across the made-up road (along x, at z = 40), high
        // over it, its points five metres apart: a pier every 25 m would
        // stand on the road.
        let route = made_up();
        let line = Line::of(&route);
        let points: Vec<Vec3> = (0..=16)
            .map(|k| Vec3::new(60.0, 30.0, 15.0 + 5.0 * k as f32))
            .collect();
        let mut m = FlatMesh::new();
        side_deck(&mut m, &route, &line, &points, 5.0, 0.0);
        let piers: Vec<Vec3> = m
            .faces()
            .filter(|(_, color)| same(*color, rgb(PIER)))
            .flat_map(|(corners, _)| corners)
            .collect();
        assert!(!piers.is_empty(), "no pier at all");
        for p in &piers {
            let (d, k, _) = line.off(p.x, p.z).unwrap();
            assert!(
                d > route.half_width_at(k) + route.shoulder_at(k),
                "a pier on the road at {p}"
            );
        }
    }

    /// Where the village's river runs, from south to north.
    const RIVER_X: f32 = -200.0;

    #[test]
    fn the_river_and_the_footbridge_are_drawn_by_the_bridge() {
        // The river is seen under the bridge, not cut where the road
        // passes over it; the footbridge over the ravine has its parapets.
        let route = village();
        let drawn = ways(&route);
        let (first, last) = {
            let at = on_the_bridge(&route);
            (route.line[at[0]], route.line[at[at.len() - 1]])
        };
        let water = rgb(0x5b90b4);
        let under = drawn.faces().any(|(corners, color)| {
            same(color, water)
                && corners
                    .iter()
                    .all(|p| (p.x - RIVER_X).abs() < 3.0 && p.z.abs() < 2.0)
        });
        assert!(under, "no river under the bridge");
        let footbridge = drawn.faces().filter(|(corners, color)| {
            same(*color, rgb(PARAPET)) && corners.iter().all(|p| (p.z - 60.0).abs() < 2.0)
        });
        assert!(footbridge.count() > 20);
        assert!(first[0] < RIVER_X && RIVER_X < last[0]);
    }

    #[test]
    fn nothing_stands_by_the_road_on_a_bridge() {
        // No post, no fence, no parked car: nowhere to stand but the
        // footway, which is the walkers'.
        let route = village();
        let (line, ways) = (Line::of(&route), Ways::of(&route));
        let built = Built::of(&route);
        for k in on_the_bridge(&route) {
            assert!(route.beside(k).park.is_none());
            let p = route.line[k];
            let h = heading(&route, k);
            for side in [-1.0f32, 1.0] {
                let at = Vec2::new(p[0], p[1]) + Vec2::new(-h.y, h.x) * side * 6.0;
                assert!(!by_the_road(&route, &line, &ways, &built, k, side, at));
            }
        }
    }
}
