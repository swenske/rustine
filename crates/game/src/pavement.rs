//! What a street's pavements and asphalt have besides: a dropped kerb on
//! each side of a crossing, where the pavement comes down to the road,
//! with a strip a blind walker feels and a bollard at its ends; the round
//! covers of the sewers in the asphalt, and the grates the rain goes down
//! along the kerbs. The crossings are where the route says
//! (`Route::markings`); nobody maps covers nor grates: they are placed by
//! numbers drawn from where they are (`dice`), the same at every ride.

use glam::{Vec2, Vec3};
use rustine_world::{KERB_M, MarkingKind, PAVEMENT_UP_M, Route, Surface};

use crate::geometry::{FlatMesh, rgb, shining};
use crate::life::dice;
use crate::route::{KERB, PAINT_SHINES, PAVEMENT, brighten, paving};

/// A dropped kerb: half as long as it is low, and as far as it comes down
/// from the pavement on either side, metres.
const LOW_M: f32 = 1.45;
const FLARE_M: f32 = 0.7;
/// The same where a side road opens close by.
const SHORT_FLARE_M: f32 = 0.25;
/// How far up from the road the dropped kerb stands.
const LOW_UP_M: f32 = 0.055;
/// How deep into the pavement it goes at most, and the least a pavement
/// has to be to have one.
const DEEP_M: f32 = 1.15;
const NARROWEST_M: f32 = 1.0;
/// What is drawn goes on under what it is cut from by so much.
const UNDER_M: f32 = 0.12;
/// How high above the road covers and grates lie: under its paint.
const COVER_LIFT_M: f32 = 0.045;
/// How far from a crossing none lies.
const OFF_CROSSINGS_M: f32 = 3.5;

/// A dropped kerb on one side of the route's street.
pub struct Dropped {
    /// The middle of the road there, and how far along the route.
    middle: Vec2,
    at: f32,
    forward: Vec2,
    /// Out of the road, on its side.
    out: Vec2,
    /// From the middle of the road to the kerb, and how deep it goes.
    edge: f32,
    deep: f32,
    /// How far the pavement comes down on either side of the crossing:
    /// before it, and after it.
    flares: [f32; 2],
}

impl Dropped {
    /// How far a point is from it, along it or across: less than nothing
    /// in it.
    pub fn clear(&self, p: Vec2) -> f32 {
        let from = p - self.middle;
        let s = from.dot(self.forward);
        let along = (s - LOW_M - self.flares[1]).max(-s - LOW_M - self.flares[0]);
        let across = from.dot(self.out) - self.edge;
        along.max(-across - 0.3).max(across - self.deep)
    }

    /// The corners of all it takes, and the point of the line nearest to
    /// each.
    pub fn around<'a>(&'a self, route: &'a Route) -> impl Iterator<Item = (usize, Vec3)> + 'a {
        let [before, after] = self.flares.map(|flare| LOW_M + flare + UNDER_M);
        [-before, 0.0, after].into_iter().flat_map(move |s| {
            [self.edge, self.edge + self.deep + UNDER_M].map(|t| {
                let p = self.middle + self.forward * s + self.out * t;
                let y = route.along(f64::from(self.at + s)).position[1];
                (nearest(route, self.at + s), Vec3::new(p.x, y, p.y))
            })
        })
    }

    /// The pavement comes down, its strip to feel, its bollards.
    pub fn draw(&self, m: &mut FlatMesh, route: &Route) {
        let at = |s: f32, t: f32, up: f32| {
            let p = self.middle + self.forward * s + self.out * t;
            let y = route.along(f64::from(self.at + s)).position[1];
            Vec3::new(p.x, y + up, p.y)
        };
        let [before, after] = self.flares.map(|flare| LOW_M + flare);
        // Along it, and how low it is there (1: all the way down).
        let along = [
            (-before - UNDER_M, 0.0),
            (-before, 0.0),
            (-LOW_M, 1.0),
            (0.0, 1.0),
            (LOW_M, 1.0),
            (after, 0.0),
            (after + UNDER_M, 0.0),
        ];
        let kerb_to = self.edge + KERB_M;
        let back = self.edge + self.deep;
        let up_at = |low: f32| PAVEMENT_UP_M + (LOW_UP_M - PAVEMENT_UP_M) * low;
        // A little under the pavement it goes on into.
        let sunk = |s: f32| {
            if s < -before - 0.01 || s > after + 0.01 {
                0.0012
            } else {
                0.0
            }
        };
        let (kerb, pavement) = (paving(KERB), paving(PAVEMENT));
        for pair in along.windows(2) {
            let ((s, low), (r, next)) = (pair[0], pair[1]);
            let row = |s: f32, low: f32| {
                [
                    at(s, self.edge, 0.04 - sunk(s)),
                    at(s, kerb_to, up_at(low) - sunk(s)),
                    at(s, back, PAVEMENT_UP_M - sunk(s)),
                    at(s, back + UNDER_M, PAVEMENT_UP_M - 0.0012),
                ]
            };
            let (a, b) = (row(s, low), row(r, next));
            for (j, color) in [kerb, pavement, pavement].into_iter().enumerate() {
                m.quad_facing(a[j], b[j], b[j + 1], a[j + 1], Vec3::Y, color);
            }
        }
        // The strip to feel, pale, with rows of studs' shade across it.
        let ramp = |s: f32, t: f32, over: f32| {
            let share = ((t - kerb_to) / (back - kerb_to)).clamp(0.0, 1.0);
            at(s, t, LOW_UP_M + (PAVEMENT_UP_M - LOW_UP_M) * share + over)
        };
        let from = kerb_to + (back - kerb_to) * 0.35;
        let to = (from + 0.42).min(back - 0.02);
        let mut strip = |s: [f32; 2], t: [f32; 2], over: f32, color: [f32; 4]| {
            m.quad_facing(
                ramp(s[0], t[0], over),
                ramp(s[1], t[0], over),
                ramp(s[1], t[1], over),
                ramp(s[0], t[1], over),
                Vec3::Y,
                color,
            );
        };
        let pale = shining(rgb(0xf3f0e6), PAINT_SHINES);
        for half in [[-LOW_M + 0.05, 0.0], [0.0, LOW_M - 0.05]] {
            strip(half, [from, to], 0.008, pale);
            for row in 0..3 {
                let t = from + (to - from) * (row as f32 + 0.5) / 3.0;
                strip(half, [t - 0.025, t + 0.025], 0.014, brighten(pale, 0.78));
            }
        }
        // A bollard at each end, at most of them.
        let seed = (self.at * 3.0) as u32 ^ 0xb011;
        if dice(seed, 1) < 0.65 {
            // None by a side road, where cars turn.
            let ends = [
                (-before - 0.35, self.flares[0]),
                (after + 0.35, self.flares[1]),
            ];
            for (s, _) in ends.into_iter().filter(|(_, flare)| *flare >= FLARE_M) {
                let foot = at(s, kerb_to + 0.25, PAVEMENT_UP_M);
                let top = foot + Vec3::Y * 0.95;
                m.beam(foot, top, 0.1, rgb(0x2a2d31));
                m.beam(
                    top - Vec3::Y * 0.2,
                    top - Vec3::Y * 0.1,
                    0.112,
                    rgb(0xe8e6df),
                );
            }
        }
    }
}

/// Whether the route is a street of asphalt at a point of its line and on
/// either side of it, on the ground.
fn on_a_street(route: &Route, k: usize) -> bool {
    let last = route.line.len() - 1;
    (k.saturating_sub(1)..=(k + 1).min(last)).all(|j| {
        route.street_at(j)
            && !route.on_bridge(j)
            && !route.in_tunnel(j)
            && route.surfaces[j.min(route.surfaces.len() - 1)] == Surface::Paved
    })
}

/// The point of the line nearest to so far along it.
fn nearest(route: &Route, at: f32) -> usize {
    ((at / route.step()).round() as usize).min(route.line.len() - 1)
}

/// The dropped kerbs of the route's crossings, on `side`, where there is a
/// pavement to come down from: `stands` says of a point by the road (the
/// nearest of its line, and where) whether there is some there. Near a
/// side road it comes down steeper on that side; where the crossing
/// itself opens onto one, there is nothing to come down from.
pub fn dropped(route: &Route, side: f32, stands: impl Fn(usize, Vec3) -> bool) -> Vec<Dropped> {
    route
        .markings
        .iter()
        .filter(|marking| marking.kind == MarkingKind::Crossing)
        .filter_map(|marking| {
            let k = nearest(route, marking.at);
            let deep = (route.shoulder_at(k) - UNDER_M - 0.03).min(DEEP_M);
            if !on_a_street(route, k) || deep < NARROWEST_M {
                return None;
            }
            let here = route.along(f64::from(marking.at));
            let forward = Vec2::from(here.forward);
            let long = [FLARE_M, SHORT_FLARE_M];
            let flares = [[0, 0], [1, 0], [0, 1], [1, 1]].map(|pick| pick.map(|n: usize| long[n]));
            flares
                .into_iter()
                .map(|flares| Dropped {
                    middle: Vec2::new(here.position[0], here.position[2]),
                    at: marking.at,
                    forward,
                    out: Vec2::new(-forward.y, forward.x) * side,
                    edge: route.half_width(f64::from(marking.at)),
                    deep,
                    flares,
                })
                .find(|dropped| dropped.around(route).all(|(k, p)| stands(k, p)))
        })
        .collect()
}

/// Whether a point of the route is by one of its crossings.
pub fn by_a_crossing(route: &Route, at: f32, within: f32) -> bool {
    route
        .markings
        .iter()
        .any(|marking| marking.kind == MarkingKind::Crossing && (marking.at - at).abs() < within)
}

/// The covers of the sewers in the route's streets, and the grates along
/// their kerbs.
pub fn covers(m: &mut FlatMesh, route: &Route) {
    let step = route.step();
    // One place looked at every so far, one thing or none there.
    let every = (13.0 / step).round().max(1.0) as usize;
    let (iron, rim, dark) = (
        shining(rgb(0x55565a), PAINT_SHINES),
        shining(rgb(0x77787a), PAINT_SHINES),
        shining(rgb(0x2c2e31), PAINT_SHINES),
    );
    for k in (0..route.line.len()).step_by(every) {
        let seed = k as u32 ^ 0x5e3e;
        let at = k as f32 * step;
        if !on_a_street(route, k) || by_a_crossing(route, at, OFF_CROSSINGS_M) {
            continue;
        }
        let here = route.along(f64::from(at));
        let forward = Vec3::new(here.forward[0], 0.0, here.forward[1]);
        let right = Vec3::new(-forward.z, 0.0, forward.x);
        let slope = Vec3::Y * here.grade;
        let half = route.half_width_at(k);
        let side = if dice(seed, 1) < 0.5 { 1.0 } else { -1.0 };
        let spot = |s: f32, t: f32, up: f32| {
            Vec3::from(here.position)
                + (forward + slope) * s
                + right * t
                + Vec3::Y * (COVER_LIFT_M + up)
        };
        let mut plate = |s: [f32; 2], t: [f32; 2], up: f32, color: [f32; 4]| {
            m.quad_facing(
                spot(s[0], t[0], up),
                spot(s[1], t[0], up),
                spot(s[1], t[1], up),
                spot(s[0], t[1], up),
                Vec3::Y,
                color,
            );
        };
        let pick = dice(seed, 2);
        if pick < 0.34 {
            // A grate against the kerb, its bars across.
            if route.in_mouth(k, side) || route.in_mouth(k.saturating_sub(1), side) {
                continue;
            }
            let (near, far) = (side * (half - 0.05), side * (half - 0.43));
            plate([-0.3, 0.3], [near, far], 0.0, iron);
            for bar in 0..5 {
                let s = -0.24 + bar as f32 * 0.12;
                plate(
                    [s - 0.032, s + 0.032],
                    [near - side * 0.05, far + side * 0.05],
                    0.003,
                    dark,
                );
            }
        } else if pick < 0.72 {
            // A round cover, in the middle of a lane or a little off it.
            const SIDES: usize = 12;
            let middle = side * half * (0.42 + 0.2 * dice(seed, 3));
            for (radius, up, color) in [(0.35, 0.0, rim), (0.3, 0.003, iron)] {
                let point = |j: usize| {
                    let (sin, cos) = (j as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
                    spot(cos * radius, middle + sin * radius, up)
                };
                for j in 0..SIDES {
                    m.tri_facing(
                        spot(0.0, middle, up),
                        point(j),
                        point(j + 1),
                        Vec3::Y,
                        color,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::road;

    /// The village of the tests, a crossing on its street.
    fn crossed() -> (Route, f32) {
        let mut route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let k = (5..route.line.len() - 5)
            .find(|k| {
                (k - 3..=k + 3).all(|j| {
                    on_a_street(&route, j) && !route.in_mouth(j, 1.0) && !route.in_mouth(j, -1.0)
                }) && route.shoulder_at(*k) > NARROWEST_M + UNDER_M + 0.03
            })
            .expect("a street in the village");
        let at = k as f32 * route.step();
        route.markings = vec![rustine_world::Marking {
            kind: MarkingKind::Crossing,
            at,
        }];
        (route, at)
    }

    #[test]
    fn the_pavement_comes_down_to_a_crossing_on_both_sides() {
        let (route, at) = crossed();
        let drawn = road(&route);
        let here = route.along(f64::from(at));
        let (middle, forward) = (
            Vec2::new(here.position[0], here.position[2]),
            Vec2::from(here.forward),
        );
        for side in [-1.0f32, 1.0] {
            let one = &dropped(&route, side, |_, _| true)[..];
            assert_eq!(one.len(), 1, "side {side}");
            // How high the ground is drawn above the road at a point.
            let up = |s: f32, t: f32| {
                let p = middle + forward * s + Vec2::new(-forward.y, forward.x) * side * t;
                let level = route.along(f64::from(at + s)).position[1];
                let highest = drawn
                    .faces()
                    .filter_map(|([a, b, c], _)| {
                        let flat = |v: Vec3| Vec2::new(v.x, v.z);
                        let area = (flat(b) - flat(a)).perp_dot(flat(c) - flat(a));
                        if area.abs() < 1e-7 {
                            return None;
                        }
                        let v = (p - flat(a)).perp_dot(flat(c) - flat(a)) / area;
                        let w = (flat(b) - flat(a)).perp_dot(p - flat(a)) / area;
                        (v >= -1e-4 && w >= -1e-4 && v + w <= 1.0 + 1e-4)
                            .then_some(a.y + (b.y - a.y) * v + (c.y - a.y) * w - level)
                    })
                    .fold(f32::MIN, f32::max);
                assert!(highest > -1.0, "a hole at {s}, {t} on side {side}");
                highest
            };
            let kerb = one[0].edge + KERB_M + 0.02;
            // Low at the crossing, up at its back and beyond its ends.
            assert!(up(0.0, kerb) < 0.08, "{}", up(0.0, kerb));
            assert!((up(0.0, one[0].edge + one[0].deep) - PAVEMENT_UP_M).abs() < 0.02);
            for s in [-3.0, 3.0] {
                assert!(
                    (up(s, kerb + 0.1) - PAVEMENT_UP_M).abs() < 0.03,
                    "{}",
                    up(s, kerb)
                );
            }
            // And whole: no hole anywhere around it.
            for i in -30..=30 {
                for j in 0..12 {
                    let t = one[0].edge + 0.03 + j as f32 * 0.1;
                    let high = up(i as f32 * 0.1 + 0.013, t);
                    assert!((0.0..0.2).contains(&high) || high > 0.5, "{high}");
                }
            }
        }
    }

    #[test]
    fn near_a_side_road_the_pavement_comes_down_steeper_on_that_side() {
        let (route, at) = crossed();
        let here = route.along(f64::from(at));
        let ahead = |p: Vec3| {
            (Vec2::new(p.x, p.z) - Vec2::new(here.position[0], here.position[2]))
                .dot(Vec2::from(here.forward))
        };
        // Nothing to come down from beyond two metres after it.
        let one = dropped(&route, 1.0, |_, p| ahead(p) < 2.0);
        assert_eq!(one[0].flares, [FLARE_M, SHORT_FLARE_M]);
        // Nor on the crossing itself.
        assert!(dropped(&route, 1.0, |_, p| ahead(p) < 0.5).is_empty());
    }

    #[test]
    fn covers_lie_in_the_street_and_off_its_crossings() {
        let (route, at) = crossed();
        let mut m = FlatMesh::new();
        covers(&mut m, &route);
        assert!(m.triangle_count() > 0);
        let here = route.along(f64::from(at)).position;
        for p in m.corners() {
            assert!(Vec2::new(p.x - here[0], p.z - here[2]).length() > OFF_CROSSINGS_M - 0.6);
            let (d, k) = route
                .line
                .iter()
                .enumerate()
                .map(|(k, q)| (Vec2::new(p.x - q[0], p.z - q[1]).length(), k))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            assert!(d < route.half_width_at(k) + 0.6, "{p}");
            assert!(route.street_at(k));
        }
        // Not on a road that is no street.
        let mut country = route.clone();
        country.profiles = vec![rustine_world::Profile::Lined; country.profiles.len()];
        let mut none = FlatMesh::new();
        covers(&mut none, &country);
        assert_eq!(none.triangle_count(), 0);
    }
}
