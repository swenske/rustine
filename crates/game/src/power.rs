//! The distribution network near the road (`rustine_world::PowerLine`):
//! a medium voltage line on concrete poles, its three bare wires on
//! insulators along a crossarm; a low voltage line on lower poles, of
//! concrete or wood, one black twisted cable, hooked to the walls of the
//! houses it runs along. A pole never stands on the rider's road or its
//! shoulder (it is moved back from it, as a pylon is); a wire sags between
//! its supports, less where that would bring it too near the ground, and
//! runs tight along a wall from hook to hook.

use glam::{Vec2, Vec3};
use rustine_world::{Line, PowerKind, PowerLine, Route};

use crate::geometry::{FlatMesh, rgb};
use crate::route::chance;

/// How high the poles stand, metres.
pub const MEDIUM_POLE_M: f32 = 11.0;
pub const LOW_POLE_M: f32 = 8.0;
/// How high a hook on a wall holds the cable, metres above the ground.
pub const HOOK_M: f32 = 3.6;
/// The least a wire of each hangs above the ground between two poles.
pub const MEDIUM_CLEARS_M: f32 = 6.0;
pub const LOW_CLEARS_M: f32 = 4.5;
/// How far a medium line's outer wires are from its middle one, metres.
const MEDIUM_SPREAD_M: f32 = 0.85;
/// How thick a pole is, and a wire, metres.
const POLE_THICK_M: f32 = 0.28;
const WIRE_THICK_M: f32 = 0.05;
const CABLE_THICK_M: f32 = 0.08;

/// Where a support of `line` stands on the ground: a pole the data put on
/// the rider's road or its shoulder is moved back from it until it
/// clears them; a hook on a wall stays where it is.
fn spot(route: &Route, near: &Line, line: &PowerLine, k: usize) -> Vec2 {
    let at = Vec2::from(line.points[k]);
    if line.on_wall(k) {
        return at;
    }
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

/// What a support holds its wires from: its feet on the ground and where
/// each wire is fixed (three on a medium pole, one on a low one or a hook).
struct Support {
    foot: Vec3,
    holds: Vec<Vec3>,
    on_wall: bool,
}

/// The network's lines of a route, ready to draw.
pub fn network(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    if route.power.is_empty() {
        return m;
    }
    let g = &route.grid;
    let near = Line::of(route);
    let (concrete, wood, steel, glass) =
        (rgb(0xbdb8ad), rgb(0x6b4f35), rgb(0x5b6068), rgb(0x7f9e86));
    let (wire, cable) = (rgb(0x55595e), rgb(0x1c1d1f));
    // A pole two lines share is drawn once.
    let mut drawn: Vec<Vec2> = Vec::new();
    for line in &route.power {
        let medium = line.kind == PowerKind::Medium;
        let spots: Vec<Vec2> = (0..line.points.len())
            .map(|k| spot(route, &near, line, k))
            .collect();
        let supports: Vec<Support> = spots
            .iter()
            .enumerate()
            .map(|(k, at)| {
                let foot = Vec3::new(at.x, g.height(at.x, at.y), at.y);
                let side = across(&spots, k);
                let on_wall = line.on_wall(k);
                let holds = if on_wall {
                    vec![foot + Vec3::Y * HOOK_M]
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
                Support {
                    foot,
                    holds,
                    on_wall,
                }
            })
            .collect();
        for (k, support) in supports.iter().enumerate() {
            let foot = support.foot;
            let at = Vec2::new(foot.x, foot.z);
            if support.on_wall {
                // A bracket out of the wall.
                let hold = support.holds[0];
                m.beam(hold - Vec3::Y * 0.12, hold + Vec3::Y * 0.12, 0.06, steel);
                continue;
            }
            if drawn.iter().any(|other| other.distance(at) < 0.8) {
                continue;
            }
            drawn.push(at);
            let side = across(&spots, k);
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
        // The wires, from support to support.
        let ground = |x: f32, z: f32| g.height(x, z);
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
            for (from, to) in pairs {
                let (sag, clears, thick, color) = if medium {
                    (1.0 / 40.0, MEDIUM_CLEARS_M, WIRE_THICK_M, wire)
                } else if tight {
                    (1.0 / 200.0, 0.0, CABLE_THICK_M, cable)
                } else {
                    (1.0 / 30.0, LOW_CLEARS_M, CABLE_THICK_M, cable)
                };
                for piece in hanging(from, to, sag, clears, &ground).windows(2) {
                    m.limb(piece[0], piece[1], thick, thick, 0.0, color);
                }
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
        let near = Line::of(&route);
        // The medium line's middle pole, said on the road, is moved off it.
        let line = &route.power[0];
        let at = spot(&route, &near, line, 1);
        let (d, k, _) = near.off(at.x, at.y).unwrap();
        assert!(
            d >= route.half_width_at(k) + route.shoulder_at(k) + 0.49,
            "{d}"
        );
        // A hook stays on its wall.
        let low = &route.power[1];
        assert_eq!(spot(&route, &near, low, 2), Vec2::from(low.points[2]));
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
    fn a_route_without_a_network_draws_none_and_one_with_draws_its_poles() {
        let mut route = wired();
        assert!(network(&route).triangle_count() > 200);
        route.power.clear();
        assert_eq!(network(&route).triangle_count(), 0);
    }
}
