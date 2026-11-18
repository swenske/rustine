//! Shooting stars: on a clear night, now and then one streaks down across
//! the part of the sky the camera looks at, low over the horizon (all of
//! the sky a camera behind a rider shows), and is gone in a second. A game
//! shell draws its streak, head bright and tail fading, where `step` says.

use glam::Vec3;

use crate::life::dice;

/// How long the sky waits between two, seconds: at least, and more by
/// chance.
const WAIT_S: f32 = 7.0;
const MORE_S: f32 = 22.0;
/// How many stars there are at least for one to fall (`Daylight::stars`).
const CLEAR: f32 = 0.5;
/// How much of its way its tail is long.
const TAIL: f32 = 0.35;

/// One falling: from where to where (directions from the camera), and
/// how long it takes, seconds.
#[derive(Debug, Clone, Copy)]
struct Meteor {
    from: Vec3,
    to: Vec3,
    since: f32,
    lasts: f32,
}

/// What a game shell draws of it: its head and the end of its tail, as
/// directions from the camera, and how bright it is, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Streak {
    pub head: Vec3,
    pub tail: Vec3,
    pub bright: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct Meteors {
    count: u32,
    wait: f32,
    falling: Option<Meteor>,
}

impl Meteors {
    pub fn new(seed: u32) -> Self {
        Self {
            count: seed,
            wait: WAIT_S * dice(seed, 1),
            falling: None,
        }
    }

    /// `dt` seconds later, under a sky with `stars` (0 to 1), for a camera
    /// looking `forward` with half a field of view of `half_fov` (radians,
    /// up and down): the streak to draw, if one falls.
    pub fn step(&mut self, dt: f32, stars: f32, forward: Vec3, half_fov: f32) -> Option<Streak> {
        if let Some(meteor) = &mut self.falling {
            meteor.since += dt;
            if meteor.since >= meteor.lasts {
                self.falling = None;
            }
        } else if stars >= CLEAR {
            self.wait -= dt;
            if self.wait <= 0.0 {
                self.count = self.count.wrapping_add(1);
                self.wait = WAIT_S + MORE_S * dice(self.count, 2);
                self.falling = Some(Self::meteor(self.count, forward, half_fov));
            }
        }
        let meteor = self.falling?;
        let t = (meteor.since / meteor.lasts).clamp(0.0, 1.0);
        let along = |s: f32| meteor.from.lerp(meteor.to, s).normalize_or(meteor.to);
        Some(Streak {
            head: along(t),
            tail: along((t - TAIL).max(0.0)),
            // It lights up at once, and fades over the last third.
            bright: (t / 0.12).min(1.0) * ((1.0 - t) / 0.35).min(1.0) * stars.min(1.0),
        })
    }

    /// The `k`th: in the sky in front of the camera, from a little under
    /// the top of the picture, a little sideways and down.
    fn meteor(k: u32, forward: Vec3, half_fov: f32) -> Meteor {
        let pitch = forward.y.clamp(-1.0, 1.0).asin();
        let top = pitch + half_fov;
        let looks = forward.with_y(0.0).normalize_or(Vec3::NEG_Z);
        let heading = looks.z.atan2(looks.x);
        let direction = |azimuth: f32, elevation: f32| {
            Vec3::new(
                elevation.cos() * azimuth.cos(),
                elevation.sin(),
                elevation.cos() * azimuth.sin(),
            )
        };
        let azimuth = heading + (dice(k, 3) - 0.5) * 1.2 * half_fov * 1.6;
        let high = (top * (0.55 + 0.35 * dice(k, 4))).clamp(0.08, 0.7);
        let sweep = (0.1 + 0.12 * dice(k, 5)) * if dice(k, 6) < 0.5 { -1.0 } else { 1.0 };
        let drop = sweep.abs() * (0.3 + 0.5 * dice(k, 7));
        Meteor {
            from: direction(azimuth, high),
            to: direction(azimuth + sweep, (high - drop).max(0.03)),
            since: 0.0,
            lasts: 0.45 + 0.5 * dice(k, 8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORWARD: Vec3 = Vec3::new(0.0, -0.1, -1.0);

    #[test]
    fn on_a_clear_night_a_star_falls_now_and_then_in_front_of_the_camera() {
        let forward = FORWARD.normalize();
        let half_fov = 0.4;
        let mut meteors = Meteors::new(9);
        let (mut falls, mut was) = (0, false);
        for _ in 0..(120.0 / 0.05) as u32 {
            let streak = meteors.step(0.05, 1.0, forward, half_fov);
            if let Some(streak) = streak {
                // In front, above the horizon and under the top of the
                // picture, falling.
                assert!(streak.head.dot(forward.with_y(0.0).normalize()) > 0.5);
                assert!(streak.head.y > 0.0 && streak.head.y.asin() < half_fov);
                assert!(streak.head.y <= streak.tail.y + 1e-4);
                assert!((0.0..=1.0).contains(&streak.bright));
            }
            if streak.is_some() && !was {
                falls += 1;
            }
            was = streak.is_some();
        }
        // Several in two minutes, none for long.
        assert!((3..=18).contains(&falls), "{falls}");
    }

    #[test]
    fn none_by_day_nor_under_clouds() {
        let mut meteors = Meteors::new(9);
        for _ in 0..4000 {
            assert!(meteors.step(0.05, 0.3, FORWARD.normalize(), 0.4).is_none());
        }
    }
}
