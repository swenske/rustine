//! The distribution network near the road (`rustine_world::PowerLine`):
//! a medium voltage line on concrete poles, its three bare wires on
//! insulators along a crossarm; a low voltage line on lower poles, of
//! concrete or wood, one black twisted cable, hooked to the walls of the
//! houses it runs along. A pole never stands on the rider's road or its
//! shoulder (it is moved back from it, as a pylon is), nor in a house (a
//! low line's is a hook on its wall, a medium one's stands beside it); a
//! wire sags between its supports, less where that would bring it too
//! near the ground or a roof it passes over, and runs tight along a wall
//! from hook to hook. No wire goes through a house: where the data's
//! line runs into one lower than it, a low line's cable goes round it
//! along its walls the shorter way, on hooks (`Houses`, the walls as
//! `route::building` draws them). A hook is high on its wall, just under
//! the eaves, over the windows, never across one; where the data say one
//! and no house stands, there is a pole.

use glam::{Vec2, Vec3};
use rustine_world::{Line, Near, PowerKind, PowerLine, Route, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::route::{Corridor, Walls, chance, twice_area, walls_of};

/// How high the poles stand, metres.
pub const MEDIUM_POLE_M: f32 = 11.0;
pub const LOW_POLE_M: f32 = 8.0;
/// How far under a house's eaves a hook on its wall holds the cable: high
/// on it, over its windows, as the network runs along a front; and the
/// lowest one hangs, on a house that is low.
const UNDER_EAVES_M: f32 = 0.3;
const HOOK_LOWEST_M: f32 = 2.2;
/// How far out of the wall a hook's arm reaches, where the cable comes to
/// the house or leaves it.
const ARM_M: f32 = 0.35;
/// The least a wire of each hangs above the ground between two poles.
pub const MEDIUM_CLEARS_M: f32 = 6.0;
pub const LOW_CLEARS_M: f32 = 4.5;
/// How far a medium line's outer wires are from its middle one, metres.
const MEDIUM_SPREAD_M: f32 = 0.85;
/// How far out of its wall a hook holds the cable, metres.
const OUT_OF_WALL_M: f32 = 0.12;
/// How far above a roof a wire that passes over it stays, metres.
const OVER_ROOF_M: f32 = 0.6;
/// How thick a pole is, and a wire, metres.
const POLE_THICK_M: f32 = 0.28;
const WIRE_THICK_M: f32 = 0.05;
const CABLE_THICK_M: f32 = 0.08;

/// The houses near the network, their walls as they are drawn: filed
/// under every square their walls span.
struct Houses {
    walls: Vec<Walls>,
    filed: Near<usize>,
}

impl Houses {
    fn of(route: &Route, power: &[PowerLine]) -> Self {
        let mut lines: Near<()> = Near::new();
        for line in power {
            for pair in line.points.windows(2) {
                let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
                let pieces = (a.distance(b) / 16.0).ceil().max(1.0) as usize;
                for k in 0..=pieces {
                    let p = a.lerp(b, k as f32 / pieces as f32);
                    lines.add(p.x, p.y, ());
                }
            }
        }
        let road = Corridor::of(route);
        let (mut walls, mut filed) = (Vec::new(), Near::new());
        let step = Near::<usize>::SQUARE_M / 2.0;
        for b in &route.buildings {
            let near_a_line =
                b.2.first()
                    .is_some_and(|p| lines.around(p[0], p[1]).next().is_some());
            let Some(w) = near_a_line
                .then(|| walls_of(&route.grid, &road, b))
                .flatten()
            else {
                continue;
            };
            let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
            for p in &w.ring {
                (low, high) = (low.min(*p), high.max(*p));
            }
            let mut x = low.x;
            while x <= high.x + step {
                let mut z = low.y;
                while z <= high.y + step {
                    filed.add(x.min(high.x), z.min(high.y), walls.len());
                    z += step;
                }
                x += step;
            }
            walls.push(w);
        }
        Self { walls, filed }
    }

    /// The houses near a point, each once.
    fn around(&self, p: Vec2) -> Vec<usize> {
        let mut seen: Vec<usize> = self.filed.around(p.x, p.y).collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    }

    /// The houses near a span, each once.
    fn along(&self, a: Vec2, b: Vec2) -> Vec<usize> {
        let pieces = (a.distance(b) / 16.0).ceil().max(1.0) as usize;
        let mut seen: Vec<usize> = (0..=pieces)
            .flat_map(|k| self.around(a.lerp(b, k as f32 / pieces as f32)))
            .collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    }

    /// The house a point is in, or within `margin` of the walls of.
    fn at(&self, p: Vec2, margin: f32) -> Option<usize> {
        self.around(p).into_iter().find(|n| {
            let ring = &self.walls[*n].ring;
            inside(ring, p) || to_ring(ring, p).0 < margin
        })
    }

    /// The highest roof over a point, if it is under one.
    fn roof_over(&self, p: Vec2) -> Option<f32> {
        self.around(p)
            .into_iter()
            .filter(|n| inside(&self.walls[*n].ring, p))
            .map(|n| self.walls[n].top)
            .reduce(f32::max)
    }

    /// The point `OUT_OF_WALL_M` out of the nearest wall of house `n`.
    fn hook_on(&self, n: usize, p: Vec2) -> Vec2 {
        let ring = &self.walls[n].ring;
        let (_, edge, t) = to_ring(ring, p);
        on_wall(ring, edge, t)
    }

    /// The way out of the wall of house `n` nearest to a point.
    fn reach_out(&self, n: usize, p: Vec2) -> Vec2 {
        let ring = &self.walls[n].ring;
        out_of(ring, to_ring(ring, p).1)
    }
}

/// Whether a point is inside a ring.
fn inside(ring: &[Vec2], p: Vec2) -> bool {
    let mut inside = false;
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        if (a.y <= p.y) != (b.y <= p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// How far a point is from a ring's walls, the wall it is nearest to and
/// how far along it (0 at its first corner, 1 at its next).
fn to_ring(ring: &[Vec2], p: Vec2) -> (f32, usize, f32) {
    let mut nearest = (f32::MAX, 0, 0.0);
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let along = b - a;
        let t = ((p - a).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0);
        let d = p.distance(a + along * t);
        if d < nearest.0 {
            nearest = (d, k, t);
        }
    }
    nearest
}

/// Out of wall `k` of a ring, square to it.
fn out_of(ring: &[Vec2], k: usize) -> Vec2 {
    let n = ring.len();
    let along = (ring[(k + 1) % n] - ring[k]).normalize_or(Vec2::X);
    let out = Vec2::new(along.y, -along.x);
    if twice_area(ring) >= 0.0 { out } else { -out }
}

/// A hook `t` along wall `k` of a ring, out of it.
fn on_wall(ring: &[Vec2], k: usize, t: f32) -> Vec2 {
    let n = ring.len();
    ring[k].lerp(ring[(k + 1) % n], t) + out_of(ring, k) * OUT_OF_WALL_M
}

/// A hook at corner `k` of a ring, out of both its walls.
fn at_corner(ring: &[Vec2], k: usize) -> Vec2 {
    let n = ring.len();
    let (before, after) = (out_of(ring, (k + n - 1) % n), out_of(ring, k));
    let out = (before + after).normalize_or(after);
    ring[k] + out * (OUT_OF_WALL_M / out.dot(after).max(0.35))
}

/// A stretch of a span inside a ring: the wall it comes in by and how
/// far along it, the wall it goes out by and how far along, and how far
/// along the span its middle is (0 to 1).
type Inside = ((usize, f32), (usize, f32), f32);

/// Where a span from `a` to `b` runs through a ring: each stretch of it
/// inside ([`Inside`]).
fn through(ring: &[Vec2], a: Vec2, b: Vec2) -> Vec<Inside> {
    let n = ring.len();
    let span = b - a;
    let mut hits: Vec<(f32, usize, f32)> = Vec::new();
    for k in 0..n {
        let (p, q) = (ring[k], ring[(k + 1) % n]);
        let wall = q - p;
        let denominator = span.perp_dot(wall);
        if denominator.abs() < 1e-6 {
            continue;
        }
        let t = (p - a).perp_dot(wall) / denominator;
        let s = (p - a).perp_dot(span) / denominator;
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) {
            hits.push((t, k, s));
        }
    }
    hits.sort_by(|x, y| x.0.total_cmp(&y.0));
    hits.windows(2)
        .filter(|pair| pair[1].0 - pair[0].0 > 1e-4)
        .filter(|pair| inside(ring, a + span * (pair[0].0 + pair[1].0) / 2.0))
        .map(|pair| {
            (
                (pair[0].1, pair[0].2),
                (pair[1].1, pair[1].2),
                (pair[0].0 + pair[1].0) / 2.0,
            )
        })
        .collect()
}

/// The hooks a cable goes round a ring on, from where it comes in (`t0`
/// along wall `k0`) to where it goes out (`t1` along `k1`): along its
/// walls, the shorter way round.
fn round(ring: &[Vec2], (k0, t0): (usize, f32), (k1, t1): (usize, f32)) -> Vec<Vec2> {
    let n = ring.len();
    let (start, end) = (
        ring[k0].lerp(ring[(k0 + 1) % n], t0),
        ring[k1].lerp(ring[(k1 + 1) % n], t1),
    );
    let mut forward = Vec::new();
    if !(k0 == k1 && t1 >= t0) {
        let mut k = (k0 + 1) % n;
        loop {
            forward.push(k);
            if k == k1 || forward.len() > n {
                break;
            }
            k = (k + 1) % n;
        }
    }
    let mut backward = Vec::new();
    if !(k0 == k1 && t1 <= t0) {
        let mut k = k0;
        loop {
            backward.push(k);
            if k == (k1 + 1) % n || backward.len() > n {
                break;
            }
            k = (k + n - 1) % n;
        }
    }
    let length = |corners: &[usize]| {
        let mut points = vec![start];
        points.extend(corners.iter().map(|k| ring[*k]));
        points.push(end);
        points.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>()
    };
    let corners = if length(&forward) <= length(&backward) {
        forward
    } else {
        backward
    };
    let mut hooks = vec![on_wall(ring, k0, t0)];
    hooks.extend(corners.iter().map(|k| at_corner(ring, *k)));
    hooks.push(on_wall(ring, k1, t1));
    hooks
}

/// Where a support of `line` stands on the ground: a pole the data put on
/// the rider's road or its shoulder is moved back from it until it
/// clears them, and one it put on another road, to that road's side; a
/// hook on a wall stays where it is.
fn spot(route: &Route, near: &Line, ways: &Ways, line: &PowerLine, k: usize) -> Vec2 {
    let at = Vec2::from(line.points[k]);
    if line.on_wall(k) {
        return at;
    }
    let on = ways.intrusion(at.x, at.y, |way| {
        (way.kind == Way::ROAD && way.heights.is_none()).then(|| {
            let beside = if crate::route::paved_beside(way) {
                crate::route::WAY_PAVEMENT_M
            } else {
                0.0
            };
            way.width / 2.0 + beside + 0.3
        })
    });
    let at = on.map_or(at, |(depth, out, _)| at + Vec2::from(out) * depth);
    let Some((d, i, away)) = near.off(at.x, at.y) else {
        return at;
    };
    let clear = route.half_width_at(i) + route.shoulder_at(i) + 0.5;
    if d >= clear || route.on_bridge(i) {
        return at;
    }
    let away = if d > 1e-3 { Vec2::from(away) } else { Vec2::X };
    at + away * (clear - d)
}

/// Across the line at its support `k`, level: square to the way it comes
/// and the way it goes on.
fn across(points: &[Vec2], k: usize) -> Vec3 {
    let n = points.len();
    let (a, b) = (points[k.saturating_sub(1)], points[(k + 1).min(n - 1)]);
    let along = (b - a).normalize_or(Vec2::X);
    Vec3::new(-along.y, 0.0, along.x)
}

/// A wire from `from` to `to`, in pieces: it sags (a `sag` share of its
/// span in the middle), less where that would bring it nearer the ground
/// than `clears`.
fn hanging(
    from: Vec3,
    to: Vec3,
    sag: f32,
    clears: f32,
    ground: &dyn Fn(f32, f32) -> f32,
) -> Vec<Vec3> {
    let span = from.with_y(0.0).distance(to.with_y(0.0));
    let pieces = ((span / 8.0).ceil() as usize).clamp(2, 10);
    let at = |t: f32| from.lerp(to, t);
    let mut sag = span * sag;
    for k in 1..pieces {
        let t = k as f32 / pieces as f32;
        let p = at(t);
        let room = p.y - ground(p.x, p.z) - clears;
        sag = sag.min((room / (4.0 * t * (1.0 - t))).max(0.0));
    }
    (0..=pieces)
        .map(|k| {
            let t = k as f32 / pieces as f32;
            at(t) - Vec3::Y * 4.0 * sag * t * (1.0 - t)
        })
        .collect()
}

/// A support of a line, where it stands: a pole, or a hook on a wall (of
/// house `house` of `Houses`, where it is one the game draws; `added`
/// where the cable goes round it).
#[derive(Debug, Clone, Copy)]
struct Spot {
    at: Vec2,
    hook: bool,
    house: Option<usize>,
    added: bool,
}

impl Spot {
    fn pole(at: Vec2) -> Self {
        Self {
            at,
            hook: false,
            house: None,
            added: false,
        }
    }

    fn hook(at: Vec2, house: Option<usize>) -> Self {
        Self {
            at,
            hook: true,
            house,
            added: false,
        }
    }
}

/// Where the supports of `line` stand: off the rider's road, a hook on
/// the wall of a house as it is drawn, a low line's pole that the data
/// put in a house a hook on its wall, a medium one's beside it; and the
/// hooks a low line's cable goes round the houses on, where its span
/// runs into one lower than it.
fn spots_of(
    route: &Route,
    near: &Line,
    ways: &Ways,
    houses: &Houses,
    line: &PowerLine,
) -> Vec<Spot> {
    let medium = line.kind == PowerKind::Medium;
    let spots: Vec<Spot> = (0..line.points.len())
        .map(|k| {
            let at = spot(route, near, ways, line, k);
            if line.on_wall(k) {
                return match houses.at(at, 1.5) {
                    Some(n) => Spot::hook(houses.hook_on(n, at), Some(n)),
                    None => Spot::pole(at),
                };
            }
            match houses.at(at, 0.3) {
                Some(n) if !medium => Spot::hook(houses.hook_on(n, at), Some(n)),
                Some(n) => {
                    let ring = &houses.walls[n].ring;
                    let (_, k, t) = to_ring(ring, at);
                    Spot::pole(on_wall(ring, k, t) + out_of(ring, k) * 0.6)
                }
                None => Spot::pole(at),
            }
        })
        .collect();
    if medium || spots.len() < 2 {
        return spots;
    }
    let mut path = vec![spots[0]];
    for pair in spots.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (ya, yb) = (holds_at(route, houses, a), holds_at(route, houses, b));
        let mut rounds: Vec<(f32, Vec<Vec2>, usize)> = Vec::new();
        for n in houses.along(a.at, b.at) {
            let walls = &houses.walls[n];
            for (came, went, t) in through(&walls.ring, a.at, b.at) {
                // A cable well over its roof goes on over it.
                if ya + (yb - ya) * t > walls.top + OVER_ROOF_M {
                    continue;
                }
                rounds.push((t, round(&walls.ring, came, went), n));
            }
        }
        rounds.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (_, hooks, n) in rounds {
            path.extend(hooks.into_iter().map(|at| Spot {
                added: true,
                ..Spot::hook(at, Some(n))
            }));
        }
        path.push(b);
    }
    // Round a house into the next one's wall: that hook is let go, the
    // cable going on from the front of one to the front of the other.
    path.retain(|spot| {
        !spot.added
            || houses.around(spot.at).into_iter().all(|n| {
                let ring = &houses.walls[n].ring;
                Some(n) == spot.house
                    || !(inside(ring, spot.at) || to_ring(ring, spot.at).0 < OUT_OF_WALL_M * 0.9)
            })
    });
    path.dedup_by(|later, earlier| {
        later.hook && earlier.hook && later.at.distance(earlier.at) < 0.3
    });
    path
}

/// How high a support holds its lowest wire above the sea: a hook on a
/// wall just under its eaves; a pole near its top.
fn holds_at(route: &Route, houses: &Houses, spot: Spot) -> f32 {
    let ground = route.grid.height(spot.at.x, spot.at.y);
    if !spot.hook {
        return ground + LOW_POLE_M - 0.9;
    }
    let eaves = spot
        .house
        .map_or(ground + LOW_POLE_M, |n| houses.walls[n].eaves);
    (eaves - UNDER_EAVES_M).max(ground + HOOK_LOWEST_M)
}

/// What a support holds its wires from: its feet on the ground and where
/// each wire is fixed (three on a medium pole, one on a low one or a hook).
struct Support {
    foot: Vec3,
    holds: Vec<Vec3>,
    on_wall: bool,
    /// Where on its wall the arm of a hook that reaches out starts.
    arm_from: Option<Vec3>,
}

/// A line of the network as it is drawn: its supports, and its wires
/// from one to the next.
struct Drawn {
    medium: bool,
    supports: Vec<Support>,
    spots: Vec<Vec2>,
    wires: Vec<Vec<Vec3>>,
}

/// The network's lines, where their supports stand and how their wires
/// hang.
fn lines(route: &Route) -> Vec<Drawn> {
    lines_of(route, &route.power)
}

/// The same, of some of them.
fn lines_of(route: &Route, power: &[PowerLine]) -> Vec<Drawn> {
    let g = &route.grid;
    let (near, ways) = (Line::of(route), Ways::of(route));
    let houses = Houses::of(route, power);
    power
        .iter()
        .map(|line| {
            let medium = line.kind == PowerKind::Medium;
            let path = spots_of(route, &near, &ways, &houses, line);
            let spots: Vec<Vec2> = path.iter().map(|spot| spot.at).collect();
            let supports: Vec<Support> = path
                .iter()
                .enumerate()
                .map(|(k, spot)| {
                    let at = spot.at;
                    let foot = Vec3::new(at.x, g.height(at.x, at.y), at.y);
                    let side = across(&spots, k);
                    let holds = if spot.hook {
                        vec![foot.with_y(holds_at(route, &houses, *spot))]
                    } else if medium {
                        let top = foot + Vec3::Y * (MEDIUM_POLE_M - 0.25);
                        vec![
                            top - side * MEDIUM_SPREAD_M,
                            top + Vec3::Y * 0.45,
                            top + side * MEDIUM_SPREAD_M,
                        ]
                    } else {
                        vec![foot + Vec3::Y * (LOW_POLE_M - 0.9) + side * 0.25]
                    };
                    // The cable's first hook on a house, and its last,
                    // reach out from the wall.
                    let on_the_same = |k: Option<usize>| {
                        k.and_then(|k| path.get(k))
                            .is_some_and(|other| other.hook && other.house == spot.house)
                    };
                    let reaches =
                        spot.hook && !(on_the_same(k.checked_sub(1)) && on_the_same(Some(k + 1)));
                    let (holds, arm_from) = match spot.house.filter(|_| reaches) {
                        Some(n) => {
                            let out = houses.reach_out(n, spot.at);
                            let out = Vec3::new(out.x, 0.0, out.y);
                            (
                                vec![holds[0] + out * (ARM_M - OUT_OF_WALL_M)],
                                Some(holds[0] - out * OUT_OF_WALL_M),
                            )
                        }
                        None => (holds, None),
                    };
                    Support {
                        foot,
                        holds,
                        on_wall: spot.hook,
                        arm_from,
                    }
                })
                .collect();
            let mut wires = Vec::new();
            for (a, b) in supports.iter().zip(supports.iter().skip(1)) {
                let tight = a.on_wall && b.on_wall;
                let pairs: Vec<(Vec3, Vec3)> = if a.holds.len() == b.holds.len() {
                    a.holds
                        .iter()
                        .copied()
                        .zip(b.holds.iter().copied())
                        .collect()
                } else {
                    // A medium line meets a hook: none does; all to one.
                    a.holds.iter().map(|h| (*h, b.holds[0])).collect()
                };
                let (sag, clears) = if medium {
                    (1.0 / 40.0, MEDIUM_CLEARS_M)
                } else if tight {
                    (1.0 / 200.0, 0.0)
                } else {
                    (1.0 / 30.0, LOW_CLEARS_M)
                };
                // Over a roof, the wire keeps above it.
                let ground = |x: f32, z: f32| {
                    let under = g.height(x, z);
                    houses
                        .roof_over(Vec2::new(x, z))
                        .map_or(under, |top| under.max(top + OVER_ROOF_M - clears))
                };
                for (from, to) in pairs {
                    wires.push(hanging(from, to, sag, clears, &ground));
                }
            }
            Drawn {
                medium,
                supports,
                spots,
                wires,
            }
        })
        .collect()
}

/// The pieces of wire that pass within `reach` metres of `at`: what is to
/// stand there keeps clear of them (`lap_board.rs`).
pub(crate) fn wires_near(route: &Route, at: Vec2, reach: f32) -> Vec<[Vec3; 2]> {
    let near = |a: Vec2, b: Vec2, reach: f32| crate::route::to_segment(at, a, b) < reach;
    let around: Vec<PowerLine> = route
        .power
        .iter()
        .filter(|line| {
            line.points
                .windows(2)
                .any(|pair| near(pair[0].into(), pair[1].into(), reach + 10.0))
        })
        .cloned()
        .collect();
    let flat = |p: Vec3| Vec2::new(p.x, p.z);
    lines_of(route, &around)
        .iter()
        .flat_map(|line| &line.wires)
        .flat_map(|wire| wire.windows(2).map(|pair| [pair[0], pair[1]]))
        .filter(|[a, b]| near(flat(*a), flat(*b), reach))
        .collect()
}

/// The network's lines of a route, ready to draw.
pub fn network(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    if route.power.is_empty() {
        return m;
    }
    let (concrete, wood, steel, glass) =
        (rgb(0xbdb8ad), rgb(0x6b4f35), rgb(0x5b6068), rgb(0x7f9e86));
    let (wire, cable) = (rgb(0x55595e), rgb(0x1c1d1f));
    // A pole two lines share is drawn once.
    let mut drawn: Vec<Vec2> = Vec::new();
    for line in lines(route) {
        let medium = line.medium;
        for (k, support) in line.supports.iter().enumerate() {
            let foot = support.foot;
            let at = Vec2::new(foot.x, foot.z);
            if support.on_wall {
                // A bracket on the wall; where the cable comes to the
                // house, its arm, braced.
                let hold = support.holds[0];
                m.beam(hold - Vec3::Y * 0.12, hold + Vec3::Y * 0.12, 0.06, steel);
                if let Some(wall) = support.arm_from {
                    m.beam(wall, hold, 0.06, steel);
                    m.beam(wall - Vec3::Y * 0.35, hold, 0.04, steel);
                }
                continue;
            }
            if drawn.iter().any(|other| other.distance(at) < 0.8) {
                continue;
            }
            drawn.push(at);
            let side = across(&line.spots, k);
            if medium {
                let top = foot + Vec3::Y * MEDIUM_POLE_M;
                m.beam(foot - Vec3::Y * 0.5, top, POLE_THICK_M, concrete);
                let arm = top - Vec3::Y * 0.25;
                m.beam(
                    arm - side * (MEDIUM_SPREAD_M + 0.15),
                    arm + side * (MEDIUM_SPREAD_M + 0.15),
                    0.1,
                    steel,
                );
                for hold in &support.holds {
                    m.beam(*hold - Vec3::Y * 0.3, *hold, 0.09, glass);
                }
            } else {
                // Of wood one in three, else of concrete.
                let seed = (at.x * 10.0) as i32 as u32;
                let color = if chance(seed, (at.y * 10.0) as i32 as u32) < 0.33 {
                    wood
                } else {
                    concrete
                };
                let top = foot + Vec3::Y * LOW_POLE_M;
                m.beam(foot - Vec3::Y * 0.5, top, POLE_THICK_M * 0.85, color);
                let hold = support.holds[0];
                m.beam(hold - side * 0.25, hold + Vec3::Y * 0.05, 0.05, steel);
            }
        }
        let (thick, color) = if medium {
            (WIRE_THICK_M, wire)
        } else {
            (CABLE_THICK_M, cable)
        };
        for hung in &line.wires {
            for piece in hung.windows(2) {
                m.limb(piece[0], piece[1], thick, thick, 0.0, color);
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The village of the tests, with a medium line across the road and a
    /// low one along its street, hooked to a house.
    fn wired() -> Route {
        let mut route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        route.power = serde_json::from_str(
            r#"[{"kind":"medium","points":[[-300,-120],[-300,0.5],[-300,120]]},
                {"kind":"low","points":[[-160,9],[-120,9],[-60,-8],[-52,-8]],"walls":[2,3]}]"#,
        )
        .unwrap();
        route
    }

    #[test]
    fn no_pole_stands_on_the_road_and_the_wires_clear_the_ground() {
        let route = wired();
        let (near, ways) = (Line::of(&route), Ways::of(&route));
        // The medium line's middle pole, said on the road, is moved off it.
        let line = &route.power[0];
        let at = spot(&route, &near, &ways, line, 1);
        let (d, k, _) = near.off(at.x, at.y).unwrap();
        assert!(
            d >= route.half_width_at(k) + route.shoulder_at(k) + 0.49,
            "{d}"
        );
        // A hook stays on its wall.
        let low = &route.power[1];
        assert_eq!(
            spot(&route, &near, &ways, low, 2),
            Vec2::from(low.points[2])
        );
        // Between two poles a wire keeps its height over the ground.
        let ground = |x: f32, z: f32| route.grid.height(x, z);
        let from = Vec3::new(0.0, ground(0.0, 0.0) + 10.0, 0.0);
        let to = Vec3::new(100.0, ground(100.0, 0.0) + 10.0, 0.0);
        for p in hanging(from, to, 1.0 / 40.0, MEDIUM_CLEARS_M, &ground) {
            assert!(p.y - ground(p.x, p.z) >= MEDIUM_CLEARS_M - 0.01, "{p}");
        }
        // It sags, where there is room.
        let sagging = hanging(from, to, 1.0 / 40.0, 0.0, &ground);
        assert!(sagging[sagging.len() / 2].y < from.y.min(to.y) - 1.0);
    }

    #[test]
    fn a_cable_goes_round_a_house_and_never_through_one() {
        let mut route = wired();
        let road = Corridor::of(&route);
        let walls: Vec<Walls> = route
            .buildings
            .iter()
            .filter_map(|b| walls_of(&route.grid, &road, b))
            .collect();
        // A low line straight through the middle of a house, from a pole
        // well before it to one well after.
        let house = walls
            .iter()
            .find(|w| w.top - w.eaves > 1.0)
            .expect("a house with a roof");
        let middle = house.ring.iter().copied().sum::<Vec2>() / house.ring.len() as f32;
        let (from, to) = (middle - Vec2::new(24.0, 3.0), middle + Vec2::new(24.0, 3.0));
        route.power = vec![PowerLine {
            kind: PowerKind::Low,
            points: vec![from.into(), to.into()],
            walls: vec![],
        }];
        let drawn = lines(&route);
        let line = &drawn[0];
        assert!(
            line.supports.iter().filter(|s| s.on_wall).count() >= 2,
            "it goes round on hooks"
        );
        // Every bit of the cable is outside every house, or over its roof.
        for wire in &line.wires {
            for piece in wire.windows(2) {
                for k in 0..=8 {
                    let p = piece[0].lerp(piece[1], k as f32 / 8.0);
                    let flat = Vec2::new(p.x, p.z);
                    for w in &walls {
                        assert!(
                            !inside(&w.ring, flat) || p.y > w.top,
                            "the cable goes through a house at {p}"
                        );
                    }
                }
            }
        }
        // Its hooks hang under the eaves, out of the wall.
        for (support, spot) in line.supports.iter().zip(&line.spots) {
            if support.on_wall {
                assert!(support.holds[0].y < house.eaves);
                // High on it, over its windows.
                assert!(support.holds[0].y > house.eaves - 0.5);
                assert!(walls.iter().all(|w| !inside(&w.ring, *spot)), "{spot}");
            }
        }
    }

    #[test]
    fn a_pole_the_data_put_in_a_house_is_a_hook_on_its_wall() {
        let mut route = wired();
        let road = Corridor::of(&route);
        let house = route
            .buildings
            .iter()
            .find_map(|b| walls_of(&route.grid, &road, b))
            .unwrap();
        let middle = house.ring.iter().copied().sum::<Vec2>() / house.ring.len() as f32;
        route.power = vec![PowerLine {
            kind: PowerKind::Low,
            points: vec![(middle - Vec2::new(30.0, 0.0)).into(), middle.into()],
            walls: vec![],
        }];
        let line = &lines(&route)[0];
        let last = line.supports.last().unwrap();
        assert!(last.on_wall);
        let spot = *line.spots.last().unwrap();
        assert!(!inside(&house.ring, spot));
        assert!(to_ring(&house.ring, spot).0 < OUT_OF_WALL_M + 0.01);
    }

    #[test]
    fn a_route_without_a_network_draws_none_and_one_with_draws_its_poles() {
        let mut route = wired();
        assert!(network(&route).triangle_count() > 200);
        route.power.clear();
        assert_eq!(network(&route).triangle_count(), 0);
    }
}
