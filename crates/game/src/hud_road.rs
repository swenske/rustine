//! What the HUD says of the road, besides where the rider is on it: how
//! steep each stretch is (`Steep`, the profile's colours), the grade of
//! the kilometre ahead and of the next ones, the next three kilometres'
//! heights, the hairpins (numbered from the road's start), how far the
//! top of the climb the rider is on is, or the end, and how much is left
//! to climb; the drinking water and the cafés by the road, for the map.
//! Worked out once for a route (`Notes::of`), then read every frame.

use rustine_world::{PoiKind, Route};

use crate::poi;

/// How steep a stretch is, in the profile's colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Steep {
    /// Going down.
    Down,
    /// Under 3 %.
    Flat,
    /// Under 6 %.
    Climb,
    /// Under 9 %.
    Steep,
    /// 9 % and more.
    Wall,
}

impl Steep {
    pub fn of(grade: f32) -> Self {
        match grade {
            g if g < -0.01 => Steep::Down,
            g if g < 0.03 => Steep::Flat,
            g if g < 0.06 => Steep::Climb,
            g if g < 0.09 => Steep::Steep,
            _ => Steep::Wall,
        }
    }
}

/// A bend that turns the road back on itself: its heading turns this
/// much (degrees) within [`HAIRPIN_WITHIN_M`].
const HAIRPIN_DEG: f32 = 150.0;
const HAIRPIN_WITHIN_M: f64 = 120.0;

/// How many bars the whole route's profile is drawn in.
pub const BARS: usize = 100;

/// What is worked out once for a route.
#[derive(Debug, Clone, PartialEq)]
pub struct Notes {
    /// The whole route's profile in bars: height from 0 to 1 (its lowest
    /// a little above the bottom), how steep.
    pub bars: Vec<(f32, Steep)>,
    /// Where each hairpin is along the road, metres.
    pub hairpins: Vec<f64>,
    /// Drinking water and cafés: where (x, z), and whether it is water.
    pub stops: Vec<([f32; 2], bool)>,
    /// The climbs, from their foot to their top, metres along the road.
    climbs: Vec<(f64, f64)>,
    /// The metres still to climb from each point of the line to the end.
    climb_from: Vec<f32>,
    step_m: f64,
    length_m: f64,
    closed: bool,
}

/// What the HUD says of the road ahead of the rider.
#[derive(Debug, Clone, PartialEq)]
pub struct Ahead {
    /// The grade of the next kilometre.
    pub next_km: f32,
    /// The kilometre the rider is in (counted from 1) and the next two,
    /// each with its grade and how much of it is ridden (0 to 1).
    pub kms: Vec<(u32, f32, f32)>,
    /// The next three kilometres: heights from 0 to 1 and how steep, a
    /// point every 50 m; where each kilometre starts in it (0 to 1) and
    /// its number; their mean grade.
    pub next3: Vec<(f32, Steep)>,
    pub next3_kms: Vec<(f32, u32)>,
    pub next3_grade: f32,
    /// The top of the climb the rider is on: how far, metres.
    pub top_m: Option<f64>,
    /// How far the end of the road is (of the lap, on a loop), metres.
    pub end_m: f64,
    /// The metres left to climb to it.
    pub climb_left_m: f32,
    /// The next hairpin: its number from the road's start, how far it is;
    /// and how many are left.
    pub hairpin: Option<(u32, f64)>,
    pub hairpins_left: u32,
}

impl Notes {
    pub fn of(route: &Route) -> Self {
        let n = route.line.len();
        let step_m = f64::from(route.step().max(0.5));
        // Hairpins: where the heading turns back within a short stretch.
        let heading = |d: f64| {
            let f = route.along(d).forward;
            f[1].atan2(f[0])
        };
        let mut hairpins = Vec::new();
        let length = f64::from(route.length);
        let mut d = 0.0;
        while d + HAIRPIN_WITHIN_M < length {
            let mut turned = 0.0f32;
            let mut before = heading(d);
            let mut at = d;
            while at < d + HAIRPIN_WITHIN_M {
                at += 10.0;
                let now = heading(at);
                let mut delta = now - before;
                while delta > std::f32::consts::PI {
                    delta -= std::f32::consts::TAU;
                }
                while delta < -std::f32::consts::PI {
                    delta += std::f32::consts::TAU;
                }
                turned += delta;
                before = now;
            }
            if turned.abs().to_degrees() >= HAIRPIN_DEG {
                let middle = d + HAIRPIN_WITHIN_M / 2.0;
                if hairpins
                    .last()
                    .is_none_or(|last: &f64| middle - last > HAIRPIN_WITHIN_M)
                {
                    hairpins.push(middle);
                }
                d += HAIRPIN_WITHIN_M;
            } else {
                d += 20.0;
            }
        }
        let stops = route
            .pois
            .iter()
            .filter(|poi| matches!(poi.kind, PoiKind::Water | PoiKind::Cafe))
            .map(|poi| ([poi.x, poi.z], poi.kind == PoiKind::Water))
            .collect();
        let climbs = poi::climbs(route)
            .into_iter()
            .map(|(low, top)| (low as f64 * step_m, top as f64 * step_m))
            .collect();
        let mut climb_from = vec![0.0; n];
        for k in (0..n.saturating_sub(1)).rev() {
            climb_from[k] = climb_from[k + 1] + (route.line[k + 1][2] - route.line[k][2]).max(0.0);
        }
        let heights: Vec<f32> = (0..BARS)
            .map(|k| route.altitude(length * (k as f64 + 0.5) / BARS as f64))
            .collect();
        let (low, high) = heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(*h), hi.max(*h)));
        let span = (high - low).max(20.0);
        let bars = heights
            .iter()
            .zip(steeps(route, BARS))
            .map(|(h, steep)| (0.12 + 0.88 * (h - low) / span, steep))
            .collect();
        Self {
            bars,
            hairpins,
            stops,
            climbs,
            climb_from,
            step_m,
            length_m: length,
            closed: route.closed,
        }
    }

    /// What lies ahead of a rider `road_m` along `route`.
    pub fn ahead(&self, route: &Route, road_m: f64) -> Ahead {
        let here = if self.closed {
            road_m.rem_euclid(self.length_m)
        } else {
            road_m.clamp(0.0, self.length_m)
        };
        let height = |d: f64| -> f32 {
            let d = if self.closed {
                d.rem_euclid(self.length_m)
            } else {
                d.clamp(0.0, self.length_m)
            };
            route.altitude(d)
        };
        let grade = |from: f64, to: f64| (height(to) - height(from)) / (to - from) as f32;
        let km = (here / 1000.0).floor();
        let kms = (0..3)
            .map(|k| {
                let start = (km + f64::from(k)) * 1000.0;
                let done = if k == 0 {
                    ((here - start) / 1000.0) as f32
                } else {
                    0.0
                };
                ((km as u32) + k + 1, grade(start, start + 1000.0), done)
            })
            .collect();
        let samples: Vec<f32> = (0..=60)
            .map(|k| height(here + f64::from(k) * 50.0))
            .collect();
        let (low, high) = samples
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), h| (lo.min(*h), hi.max(*h)));
        let span = (high - low).max(15.0);
        let next3 = samples
            .windows(2)
            .map(|pair| {
                (
                    (pair[1] - low) / span,
                    Steep::of((pair[1] - pair[0]) / 50.0),
                )
            })
            .collect();
        let next3_kms = (1..=3)
            .map(|k| ((km + f64::from(k)) * 1000.0, (km as u32) + k + 1))
            .filter(|(at, _)| *at < here + 3000.0)
            .map(|(at, n)| (((at - here) / 3000.0) as f32, n))
            .collect();
        let top_m = self
            .climbs
            .iter()
            .find(|(foot, top)| here >= *foot && here < *top)
            .map(|(_, top)| top - here);
        let end_m = self.length_m - here;
        let index = ((here / self.step_m) as usize).min(self.climb_from.len().saturating_sub(1));
        let climb_left_m = self.climb_from.get(index).copied().unwrap_or(0.0);
        let next = self.hairpins.iter().position(|at| *at > here);
        Ahead {
            next_km: grade(here, here + 1000.0),
            kms,
            next3,
            next3_kms,
            next3_grade: grade(here, here + 3000.0),
            top_m,
            end_m,
            climb_left_m,
            hairpin: next.map(|k| (k as u32 + 1, self.hairpins[k] - here)),
            hairpins_left: next.map_or(0, |k| (self.hairpins.len() - k) as u32),
        }
    }
}

/// How steep each point of a route's profile is, as `hud::Profile`'s
/// points are taken (`count` points along the road).
pub fn steeps(route: &Route, count: usize) -> Vec<Steep> {
    let length = f64::from(route.length);
    (0..count)
        .map(|k| {
            let at = length * k as f64 / count.max(1) as f64;
            let next = (at + length / count.max(1) as f64).min(length);
            if next <= at {
                return Steep::Flat;
            }
            Steep::of((route.altitude(next) - route.altitude(at)) / (next - at) as f32)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_col_has_its_hairpins_its_top_and_its_grades() {
        let route = Route::parse(&rustine_world::listenbourg::col_du_lurenberg()).unwrap();
        let notes = Notes::of(&route);
        assert!(notes.hairpins.len() >= 4, "{:?}", notes.hairpins);
        let ahead = notes.ahead(&route, 4200.0);
        // A steady 5 %.
        assert!((0.03..0.07).contains(&ahead.next_km), "{}", ahead.next_km);
        assert_eq!(ahead.kms.len(), 3);
        assert_eq!(ahead.kms[0].0, 5);
        assert!((ahead.kms[0].2 - 0.2).abs() < 1e-3);
        assert_eq!(ahead.next3.len(), 60);
        assert!(ahead.next3.iter().all(|(h, _)| (0.0..=1.0).contains(h)));
        assert_eq!(
            ahead.next3_kms.iter().map(|(_, n)| *n).collect::<Vec<_>>(),
            [6, 7, 8]
        );
        // On the climb: its top ahead, and climbing left.
        let top = ahead.top_m.expect("on the climb");
        assert!(top > 15_000.0 && top <= ahead.end_m + 1.0, "{top}");
        assert!(ahead.climb_left_m > 700.0);
        let (n, far) = ahead.hairpin.expect("a hairpin ahead");
        assert!(n >= 1 && far > 0.0);
        assert_eq!(
            ahead.hairpins_left as usize,
            notes.hairpins.len() + 1 - n as usize
        );
    }

    #[test]
    fn a_village_s_road_has_its_stops() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let notes = Notes::of(&route);
        let water = route
            .pois
            .iter()
            .filter(|p| matches!(p.kind, PoiKind::Water | PoiKind::Cafe))
            .count();
        assert_eq!(notes.stops.len(), water);
        let ahead = notes.ahead(&route, 0.0);
        assert!((ahead.end_m - f64::from(route.length)).abs() < 1.0);
        assert_eq!(steeps(&route, 50).len(), 50);
        assert_eq!(Steep::of(0.05), Steep::Climb);
        assert_eq!(Steep::of(-0.04), Steep::Down);
    }
}
