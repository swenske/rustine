//! Smoke from the chimneys: early in the morning, in the evening and at
//! night, from the houses whose fire is lit (most in winter, some in
//! spring and autumn, none in summer), drifting with the ride's wind.
//!
//! A route has hundreds of chimneys (`route::building` puts one on an old
//! house near the road): only the nearest that smoke have a plume, moved
//! from one to the next as the rider goes. Here: which smoke, when, and
//! where the wind takes it; the game shell draws the plumes.

use glam::Vec3;

use crate::life::dice;
use crate::season::Season;

/// How many plumes there are at once, and how far from the rider a
/// chimney gets one, metres.
pub const PLUMES: usize = 10;
pub const PLUMES_WITHIN_M: f32 = 260.0;

/// Whether the house whose chimney is at `top` has its fire lit in this
/// season: by where it is, the same at every ride.
pub fn lit(season: Season, top: Vec3) -> bool {
    let share = match season {
        Season::Winter => 0.8,
        Season::Spring | Season::Autumn => 0.45,
        Season::Summer => 0.0,
    };
    dice(
        (top.x * 3.0) as i32 as u32,
        (top.z * 3.0) as i32 as u32 ^ 0x5e0c,
    ) < share
}

/// Whether fires are lit at this `hour` (0 to 24): from the evening to
/// the morning.
pub fn smoking(hour: f32) -> bool {
    !(9.5..17.0).contains(&hour.rem_euclid(24.0))
}

/// The ride's wind (`seed`, its own dice): which way it blows, level, and
/// how hard, m/s.
pub fn wind(seed: u32) -> Vec3 {
    let towards = dice(seed, 160) * std::f32::consts::TAU;
    let strength = 0.6 + 1.8 * dice(seed, 161);
    Vec3::new(towards.cos(), 0.0, towards.sin()) * strength
}

/// A volcano's fumaroles smoke day and night, seen from further off:
/// so many of them at once, within so far.
pub const VENTS: usize = 4;
pub const VENTS_WITHIN_M: f32 = 1500.0;

/// What smokes nearest to `from`: a volcano's `vents` first ([`VENTS`] at
/// most, within [`VENTS_WITHIN_M`]), then the chimneys of `tops` whose
/// fire is lit, `PLUMES` in all, within `PLUMES_WITHIN_M`.
pub fn plumes(tops: &[Vec3], vents: &[Vec3], from: Vec3, hour: f32, season: Season) -> Vec<Vec3> {
    let mut smoke = crate::night::nearest(vents.iter().copied(), from, VENTS_WITHIN_M, VENTS);
    if smoking(hour) {
        smoke.extend(crate::night::nearest(
            tops.iter().copied().filter(|top| lit(season, *top)),
            from,
            PLUMES_WITHIN_M,
            PLUMES - smoke.len(),
        ));
    }
    smoke
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_are_lit_from_the_evening_to_the_morning_but_in_summer() {
        let tops: Vec<Vec3> = (0..400)
            .map(|k| Vec3::new((k % 20) as f32 * 13.0, 8.0, (k / 20) as f32 * 11.0))
            .collect();
        let near = Vec3::new(120.0, 0.0, 100.0);
        for hour in [6.0, 8.5, 18.0, 23.0, 2.0] {
            assert_eq!(plumes(&tops, &[], near, hour, Season::Winter).len(), PLUMES);
            assert!(plumes(&tops, &[], near, hour, Season::Summer).is_empty());
        }
        for hour in [10.0, 13.0, 16.5] {
            assert!(plumes(&tops, &[], near, hour, Season::Winter).is_empty());
        }
        // More in winter than in autumn, the same houses at every ride.
        let count = |season| tops.iter().filter(|top| lit(season, **top)).count();
        assert!(count(Season::Winter) > count(Season::Autumn));
        assert!(count(Season::Autumn) > 100);
        assert_eq!(
            plumes(&tops, &[], near, 7.0, Season::Autumn),
            plumes(&tops, &[], near, 7.0, Season::Autumn)
        );
    }

    #[test]
    fn the_wind_blows_level() {
        for seed in 0..50 {
            let w = wind(seed);
            assert_eq!(w.y, 0.0);
            assert!((0.5..2.5).contains(&w.length()));
        }
    }

    #[test]
    fn a_volcano_s_vents_smoke_day_and_night_from_further_off() {
        let vents = [Vec3::new(900.0, 40.0, 0.0), Vec3::new(2000.0, 40.0, 0.0)];
        let tops = [Vec3::new(30.0, 8.0, 0.0)];
        let from = Vec3::ZERO;
        for hour in [3.0, 12.0, 21.0] {
            let smoke = plumes(&tops, &vents, from, hour, Season::Summer);
            assert_eq!(smoke, vec![vents[0]]);
        }
        // With a chimney's fire lit, both.
        let lit_top = (0..200)
            .map(|k| Vec3::new(20.0 + k as f32, 8.0, 0.0))
            .find(|top| lit(Season::Winter, *top))
            .unwrap();
        assert_eq!(
            plumes(&[lit_top], &vents, from, 22.0, Season::Winter).len(),
            2
        );
    }
}
