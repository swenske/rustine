//! What a ride adds up to as it goes, for the HUD: the metres climbed
//! since its start, the seconds spent in each zone of power (with an FTP
//! known), the mean power, heart, cadence and speed, and the power and
//! the heart second by second over the last minutes (the histogram's).
//! Counted only while the ride
//! goes on: a route looked over, the world stopped or a ride not yet
//! started add nothing.

use std::collections::VecDeque;

use rustine_world::Route;

use crate::ride::RideSession;
use crate::zones::Zones;

/// Seconds kept for the histogram: its longest choice.
pub const KEPT_S: usize = 300;
/// A step along the road longer than this is a jump (back to a road's
/// start, onto the route after a warm-up), not ridden: no climb.
const JUMP_M: f64 = 30.0;

/// The power and the heart of one second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Second {
    pub power_w: f32,
    pub heart: Option<u16>,
}

#[derive(Debug, Clone, Default)]
pub struct Tally {
    climbed_m: f64,
    /// Where on the road and how high the rider last was.
    last: Option<(f64, f32)>,
    /// Seconds in each zone of power, 1 to 7.
    zone_s: [f32; 7],
    ridden_s: f64,
    joules: f64,
    /// The heart's beats a minute times the seconds it said them, and
    /// those seconds.
    beats: (f64, f64),
    /// The legs' turns a minute times the seconds they turned, and those
    /// seconds: freewheeling is no cadence.
    turns: (f64, f64),
    metres: f64,
    seconds: VecDeque<Second>,
    /// The second going on: its power added up, its frames, its time.
    going: (f32, u32, f32),
}

impl Tally {
    /// A new ride.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// A frame of `dt` seconds of the ride `session` on `route` (none on
    /// the track), the zones as the account says them.
    pub fn step(&mut self, session: &RideSession, route: Option<&Route>, zones: Zones, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        if let Some(route) = route {
            let road_m = session.road_m();
            let altitude = route.altitude(road_m);
            if let Some((was_m, was)) = self.last
                && (road_m - was_m).abs() < JUMP_M
                && altitude > was
            {
                self.climbed_m += f64::from(altitude - was);
            }
            self.last = Some((road_m, altitude));
        }
        if let Some(zone) = zones.power(session.power_smooth_w) {
            self.zone_s[usize::from(zone.clamp(1, 7) - 1)] += dt;
        }
        self.ridden_s += f64::from(dt);
        self.joules += f64::from(session.power_w.max(0.0) * dt);
        if let Some(bpm) = session.heart_rate.filter(|bpm| *bpm > 0) {
            self.beats.0 += f64::from(bpm) * f64::from(dt);
            self.beats.1 += f64::from(dt);
        }
        if session.cadence_rpm > 0.5 {
            self.turns.0 += f64::from(session.cadence_rpm * dt);
            self.turns.1 += f64::from(dt);
        }
        self.metres += f64::from(session.motion.speed_kmh() / 3.6 * dt);
        let (power, frames, time) = &mut self.going;
        *power += session.power_w.max(0.0);
        *frames += 1;
        *time += dt;
        if *time >= 1.0 {
            self.seconds.push_back(Second {
                power_w: *power / *frames as f32,
                heart: session.heart_rate,
            });
            if self.seconds.len() > KEPT_S {
                self.seconds.pop_front();
            }
            self.going = (0.0, 0, self.going.2 - 1.0);
        }
    }

    /// Metres climbed since the start.
    pub fn climbed_m(&self) -> f64 {
        self.climbed_m
    }

    /// Seconds spent in each zone of power, 1 to 7.
    pub fn zone_s(&self) -> [f32; 7] {
        self.zone_s
    }

    /// The mean power since the start, watts.
    pub fn mean_w(&self) -> f32 {
        if self.ridden_s > 0.0 {
            (self.joules / self.ridden_s) as f32
        } else {
            0.0
        }
    }

    /// The mean heart rate since the start, over the seconds a monitor
    /// said one; none before.
    pub fn mean_heart_bpm(&self) -> Option<f32> {
        (self.beats.1 > 0.0).then_some((self.beats.0 / self.beats.1) as f32)
    }

    /// The mean cadence since the start, over the seconds the legs
    /// turned; none before.
    pub fn mean_cadence_rpm(&self) -> Option<f32> {
        (self.turns.1 > 0.0).then_some((self.turns.0 / self.turns.1) as f32)
    }

    /// The mean speed since the start, km/h: as the power's mean, over
    /// the whole time ridden.
    pub fn mean_speed_kmh(&self) -> f32 {
        if self.ridden_s > 0.0 {
            (self.metres / self.ridden_s * 3.6) as f32
        } else {
            0.0
        }
    }

    /// The last `n` seconds, the oldest first.
    pub fn last(&self, n: usize) -> impl Iterator<Item = &Second> {
        self.seconds
            .iter()
            .skip(self.seconds.len().saturating_sub(n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn climb() -> Route {
        Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap()
    }

    #[test]
    fn it_adds_up_the_climb_the_zones_and_the_seconds() {
        let route = climb();
        let zones = Zones {
            ftp_w: Some(250),
            max_heart_bpm: Some(190),
        };
        let mut tally = Tally::default();
        let mut session = RideSession {
            power_w: 240.0,
            power_smooth_w: 240.0,
            heart_rate: Some(150),
            ..RideSession::default()
        };
        // Along the whole road, a metre a frame of a tenth of a second.
        let mut rises = 0.0;
        let mut before = route.altitude(0.0);
        for k in 0..=(route.length as usize) {
            session.motion.distance_m = k as f64;
            tally.step(&session, Some(&route), zones, 0.1);
            let now = route.altitude(k as f64);
            rises += f64::from((now - before).max(0.0));
            before = now;
        }
        assert!(
            (tally.climbed_m() - rises).abs() < 0.5,
            "{}",
            tally.climbed_m()
        );
        // 240 W at an FTP of 250: the fourth zone, all along.
        let ridden = route.length.floor() * 0.1 + 0.1;
        assert!(
            (tally.zone_s()[3] - ridden).abs() < 0.01,
            "{:?}",
            tally.zone_s()
        );
        assert!((tally.mean_w() - 240.0).abs() < 0.01, "{}", tally.mean_w());
        assert_eq!(tally.mean_heart_bpm(), Some(150.0));
        // The legs never turned: no cadence yet.
        assert_eq!(tally.mean_cadence_rpm(), None);
        let seconds: Vec<&Second> = tally.last(KEPT_S).collect();
        let whole = (ridden as usize).min(KEPT_S);
        assert!(
            seconds.len() + 1 >= whole && seconds.len() <= whole,
            "{}",
            seconds.len()
        );
        assert_eq!(seconds[0].heart, Some(150));
        assert_eq!(tally.last(2).count(), 2);
    }

    #[test]
    fn a_jump_along_the_road_climbs_nothing_and_without_an_ftp_no_zone_counts() {
        let route = climb();
        let mut tally = Tally::default();
        let mut session = RideSession::default();
        let (low, high) = (0..route.length as usize)
            .map(|k| (k as f64, route.altitude(k as f64)))
            .fold(((0.0, f32::MAX), (0.0, f32::MIN)), |(lo, hi), (d, a)| {
                (
                    if a < lo.1 { (d, a) } else { lo },
                    if a > hi.1 { (d, a) } else { hi },
                )
            });
        assert!(high.1 > low.1);
        session.motion.distance_m = low.0;
        tally.step(&session, Some(&route), Zones::default(), 0.1);
        session.motion.distance_m = high.0;
        tally.step(&session, Some(&route), Zones::default(), 0.1);
        if (high.0 - low.0).abs() >= JUMP_M {
            assert_eq!(tally.climbed_m(), 0.0);
        }
        assert_eq!(tally.zone_s(), [0.0; 7]);
        // The world stopped: nothing counts.
        tally.step(&session, Some(&route), Zones::default(), 0.0);
        tally.forget();
        assert_eq!(tally.mean_w(), 0.0);
        assert_eq!(tally.mean_heart_bpm(), None);
    }

    #[test]
    fn the_means_leave_out_what_was_not_said() {
        let mut tally = Tally::default();
        let mut session = RideSession {
            cadence_rpm: 90.0,
            heart_rate: Some(140),
            ..RideSession::default()
        };
        session.motion.speed_mps = 10.0;
        for _ in 0..10 {
            tally.step(&session, None, Zones::default(), 1.0);
        }
        // Freewheeling, the strap gone, stopped: ten seconds more.
        session.cadence_rpm = 0.0;
        session.heart_rate = None;
        session.motion.speed_mps = 0.0;
        for _ in 0..10 {
            tally.step(&session, None, Zones::default(), 1.0);
        }
        assert_eq!(tally.mean_cadence_rpm(), Some(90.0));
        assert_eq!(tally.mean_heart_bpm(), Some(140.0));
        // The speed's mean counts the time stopped, as the power's does.
        assert!((tally.mean_speed_kmh() - 18.0).abs() < 0.01);
    }
}
