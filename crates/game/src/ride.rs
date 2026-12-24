//! The ride: power in, speed out, the rider moving round the velodrome.
//!
//! Power comes from the trainer when one is connected. Without one, the
//! arrow keys set it (or it is simulated in demo mode). Outside a ride the
//! rider keeps circling at an easy pace, as a backdrop for the menus.
//! What the trainer's resistance does is `trainer.rs`'s.
//!
//! Here: the session, its step from what the shell reads (`Input`), and
//! where the rider and the camera are; the shell reads the keys and the
//! devices and puts the rider in its world.

use std::f32::consts::TAU;

use glam::{Mat3, Quat, Vec3};
use rustine_net::ride::RiderState;
use rustine_sim::{Motion, Rider};
use rustine_world::{Route, Surface};

use crate::passing::{Near, Passing, Side};
use crate::rider;
use crate::route;
use crate::velodrome::{self, LAP_M, RIDING_LINE_M};

/// Largest angle between the bike and the track while changing line,
/// paddle fully pulled.
const MAX_HEADING: f32 = 10.0 * std::f32::consts::PI / 180.0;
/// How quickly the bike turns towards the wanted angle, 1/s.
const HEADING_RATE: f32 = 4.0;
/// Closest to the inner edge (just above the measurement line).
const LATERAL_MIN: f32 = 0.35;
/// Room left below the outer wall.
const LATERAL_MARGIN: f32 = 0.6;

/// The steer that brings a bike from `lateral_m` to the line `to` at
/// `speed_mps` (-1 to 1, as [`steer_line`] takes it): no further than it
/// is, without going past it.
pub fn steer_to(to: f32, lateral_m: f32, speed_mps: f32) -> f32 {
    // Turned in proportion to how far it is, the bike comes onto it
    // without swinging past: as fast as it turns, a heading of its own.
    ((to - lateral_m) / (speed_mps.max(2.0) * MAX_HEADING)).clamp(-1.0, 1.0)
}

/// Changing line the way a bike does: the input turns the bike a few
/// degrees up or down the track, and that angle, at the current speed,
/// carries it sideways. Returns the new line (metres from the inner edge)
/// and heading (radians, positive up the banking). `steer` is -1 (down)
/// to 1 (up).
pub fn steer_line(lateral_m: f32, heading: f32, steer: f32, speed_mps: f32, dt: f32) -> (f32, f32) {
    let (min, max) = (LATERAL_MIN, velodrome::WIDTH_M - LATERAL_MARGIN);
    let mut target = steer.clamp(-1.0, 1.0) * MAX_HEADING;
    // At the edge, straighten up rather than ride into it.
    if (lateral_m <= min + 0.01 && target < 0.0) || (lateral_m >= max - 0.01 && target > 0.0) {
        target = 0.0;
    }
    let k = 1.0 - (-HEADING_RATE * dt).exp();
    let heading = heading + (target - heading) * k;
    let lateral = (lateral_m + speed_mps * heading.sin() * dt).clamp(min, max);
    (lateral, heading)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Trainer,
    /// A trainer that measures no power: estimated from its cadence
    /// (`devices::estimated_power_w`).
    Estimated,
    Keyboard,
    Simulated,
}

pub struct RideSession {
    pub motion: Motion,
    pub rider: Rider,
    pub power_w: f32,
    /// The power of the last seconds (a mean that forgets as it goes,
    /// [`SMOOTH_S`]): what its zone is of, which a pedal stroke does not
    /// change.
    pub power_smooth_w: f32,
    pub cadence_rpm: f32,
    pub heart_rate: Option<u16>,
    pub source: PowerSource,
    pub keyboard_power_w: f32,
    /// What the Up and Down keys added to a simulated power, watts.
    pub demo_shift_w: f32,
    /// Distance from the inner edge of the track, metres: the rider's line.
    pub lateral_m: f32,
    /// Angle of the bike to the track, radians, positive up the banking.
    pub heading: f32,
    /// Brakes applied, 0 to 1.
    pub brake: f32,
    /// The slope under the wheels: 0.05 climbs five metres in a hundred.
    pub grade: f32,
    /// From 0, riding, to 1, stopped with a foot on the ground.
    pub stand: f32,
    /// How far the bike leans into a bend of the road, radians, positive
    /// to the right ([`lean_into`]).
    pub lean: f32,
    /// What the road is made of under the wheels.
    pub surface: Surface,
    /// Cadence the legs are drawn at: follows the real one smoothly, and
    /// gets the legs going as soon as power arrives.
    pub leg_cadence_rpm: f32,
    pub crank_angle: f32,
    pub wheel_angle: f32,
    /// Distance driving the rider's position (the menu backdrop keeps its
    /// own, so a ride always starts on the line).
    pub backdrop_m: f64,
    /// On a road that is not a loop, the distance ridden when the rider
    /// last went back to its start (see [`end_of_road`]).
    pub pass_from_m: f64,
    /// How many times the end of a road that is not a loop sent the rider
    /// back to its start: the times it was ridden whole.
    pub passes: u32,
    /// Where along the road the ride's clock began, metres from its line:
    /// none (0) for a ride from the line; a ride begun elsewhere (beside
    /// another rider, `crate::join`) counts its laps from the line all
    /// the same, the stretch before it left out.
    pub began_m: f64,
    /// Seconds since the rider went back to the start of the road, while
    /// the picture comes back.
    pub back_since_s: Option<f32>,
    /// How dark the picture is, from 0 to 1: at the end of a road that is
    /// not a loop, on the way back to its start.
    pub dark: f32,
    /// How far through a drink from the bottle the rider is (0 none, see
    /// [`RideSession::drink_on`]), the work done since the last one,
    /// joules, and how many there were.
    pub drink: f32,
    pub worked_j: f32,
    pub drinks: u32,
    /// Whether the rider has set off: the ride's clock stands still until
    /// the first pedal stroke (or the bike rolls, from a warm-up's laps).
    pub started: bool,
    /// What the others of a ride with friends who stay together add to
    /// the speed, or take off it, m/s ([`Input::drawn_mps`]): laid over
    /// what the legs make, and taken off again before the physics goes
    /// on.
    pub drawn_mps: f32,
    /// On the track, how high the wheels were on its boards at the last
    /// step, and where along it: the banking's slope under them is what
    /// they climbed since ([`track_grade`]).
    pub track_was: Option<(f64, f32)>,
    /// The game taking the rider round someone they came up behind, and
    /// back ([`RideSession::make_way`]).
    pub passing: Passing,
    /// Out of the saddle ("en danseuse"): from 0, seated, to 1, standing
    /// on the pedals, on the way from one to the other; whether the rider
    /// is to stand, and for how long the effort has been hard, or eased
    /// off ([`RideSession::dance_on`]).
    pub dance: f32,
    pub dancing: bool,
    pub hard_for_s: f32,
    pub eased_for_s: f32,
    /// On the track, its laps, timed on the ride's clock: what the
    /// velodrome's big screen says.
    pub laps: crate::big_screen::Laps,
}

/// Riding out of the saddle: as hard as this share of the FTP, at a
/// cadence no higher than [`DANCE_CADENCE_RPM`] and slower than
/// [`DANCE_BELOW_MPS`] (up a climb, setting off); or a sprint, this share
/// of it, at any speed. The FTP, where none is known: so many watts a
/// kilo.
const DANCE_FTP: f32 = 1.2;
const SPRINT_FTP: f32 = 1.9;
const DANCE_CADENCE_RPM: f32 = 88.0;
const DANCE_BELOW_MPS: f32 = 8.5;
const FTP_W_PER_KG: f32 = 3.0;
/// How long the effort is to be hard before the rider stands up, and eased
/// off before they sit down again, seconds; how fast they go from one to
/// the other (a share a second).
const DANCE_AFTER_S: f32 = 1.0;
const DANCE_SITS_S: f32 = 2.0;
const DANCE_RATE: f32 = 2.5;

/// Over how many seconds the slope of the track under the wheels is
/// smoothed: a step's climb is a few millimetres.
const TRACK_GRADE_S: f32 = 0.5;
/// The steepest slope the track can be climbed or come down at: straight
/// up its bend, 42°, is no way to ride.
const TRACK_GRADE_MAX: f32 = 0.2;

/// The slope under the wheels on the track, `grade` a step before: how
/// much the rider climbed (up the banking, or as a bend raises the line
/// ridden) over how far they went, from `was` (where along the track, and
/// how high) to `now`, smoothed over [`TRACK_GRADE_S`] (`dt`). Level as
/// the line is, more as the rider goes up the banking, downhill coming
/// down it.
pub fn track_grade(grade: f32, was: (f64, f32), now: (f64, f32), dt: f32) -> f32 {
    let run = (now.0 - was.0) as f32;
    if run.abs() < 1e-3 || dt <= 0.0 {
        return grade;
    }
    let climbed = ((now.1 - was.1) / run).clamp(-TRACK_GRADE_MAX, TRACK_GRADE_MAX);
    grade + (climbed - grade) * (1.0 - (-dt / TRACK_GRADE_S).exp())
}

/// A rider drinks every so much work, joules: about every four kilometres
/// at 200 W, more often as the effort is harder.
pub const DRINK_EVERY_J: f32 = 100_000.0;

impl Default for RideSession {
    fn default() -> Self {
        Self {
            motion: Motion::default(),
            rider: Rider {
                // Velodrome boards roll better than asphalt.
                crr: 0.0025,
                ..Rider::default()
            },
            power_w: 0.0,
            power_smooth_w: 0.0,
            cadence_rpm: 0.0,
            heart_rate: None,
            source: PowerSource::Keyboard,
            keyboard_power_w: 0.0,
            demo_shift_w: 0.0,
            lateral_m: RIDING_LINE_M,
            heading: 0.0,
            brake: 0.0,
            grade: 0.0,
            stand: 0.0,
            lean: 0.0,
            surface: Surface::Paved,
            leg_cadence_rpm: 0.0,
            crank_angle: 0.0,
            wheel_angle: 0.0,
            backdrop_m: f64::from(velodrome::finish_line_m()) - 60.0,
            pass_from_m: 0.0,
            passes: 0,
            began_m: 0.0,
            back_since_s: None,
            dark: 0.0,
            drink: 0.0,
            worked_j: 0.0,
            drinks: 0,
            started: false,
            drawn_mps: 0.0,
            track_was: None,
            passing: Passing::default(),
            dance: 0.0,
            dancing: false,
            hard_for_s: 0.0,
            eased_for_s: 0.0,
            laps: crate::big_screen::Laps::default(),
        }
    }
}

impl RideSession {
    pub fn laps(&self) -> u32 {
        (self.motion.distance_m / f64::from(LAP_M)) as u32
    }

    /// The laps ridden, as the boards count them: of the track (no
    /// route) from its finish line, of a loop from its start; of a road
    /// with ends, the times it was ridden to its end. A ride that began
    /// along the road ([`RideSession::began_m`]) has not ridden a lap
    /// the first time it comes to the line.
    pub fn laps_ridden(&self, route: Option<&Route>) -> u32 {
        let before_the_line = u32::from(self.began_m > 0.5);
        match route {
            None => crate::lap_board::laps_done(
                self.track_m() - f64::from(velodrome::finish_line_m()),
                LAP_M,
            ),
            Some(route) if route.closed => crate::lap_board::laps_done(self.road_m(), route.length)
                .saturating_sub(before_the_line),
            Some(_) => self.passes.saturating_sub(before_the_line),
        }
    }

    /// The ride's clock starts again from here, the rider going on as
    /// they are (the end of the help a ride begun beside another rider
    /// has, `crate::join`): what was ridden until now is not the ride's,
    /// and its laps are counted from the next time it comes to the line.
    pub fn begin_again(&mut self, route: Option<&Route>) {
        self.motion.elapsed_s = 0.0;
        self.started = true;
        self.began_m = match route {
            Some(route) if route.closed && route.length > 0.0 => {
                self.road_m().rem_euclid(f64::from(route.length))
            }
            Some(_) => self.road_m().max(0.0),
            // The track counts from its finish line by itself.
            None => 0.0,
        };
        self.laps = crate::big_screen::Laps::default();
        // A loop's laps are counted from where the ride is now.
        if route.is_some_and(|route| route.closed && route.length > 0.0) {
            self.pass_from_m += self.road_m() - self.began_m;
        }
    }

    /// Where the rider is on a route's road, metres from its start: the
    /// distance ridden, but for the times the end of a road that is not a
    /// loop sent the rider back to its start.
    pub fn road_m(&self) -> f64 {
        self.motion.distance_m - self.pass_from_m
    }

    /// Where the rider is along the track's measurement line, metres;
    /// laps add up.
    pub fn track_m(&self) -> f64 {
        self.motion.distance_m + start_m()
    }

    /// The steer for this step: the player's (`steer`), or, where the
    /// rider would ride into someone they come up behind (`near`) and the
    /// player does not steer round them, the game's, which takes the
    /// rider round and back to their line once by (`passing`): up the
    /// banking on the track, on the left of a road.
    pub fn make_way(&mut self, steer: f32, near: &[Near], route: Option<&Route>) -> f32 {
        let (room, side) = match route {
            Some(route) => (route::lines(route, self.road_m()), Side::Left),
            None => ((LATERAL_MIN, velodrome::WIDTH_M - LATERAL_MARGIN), Side::Up),
        };
        let speed = self.motion.speed_mps;
        match self
            .passing
            .line(steer, self.lateral_m, speed, near, room, side)
        {
            Some(line) => steer_to(line, self.lateral_m, speed),
            None => steer,
        }
    }

    /// What the others on the track are told.
    pub fn state(&self) -> RiderState {
        RiderState {
            distance_m: self.track_m(),
            lateral_m: self.lateral_m,
            heading: self.heading,
            speed_mps: self.motion.speed_mps,
            power_w: self.power_w,
            cadence_rpm: self.cadence_rpm,
            at_s: None,
        }
    }
}

/// How long the power's zone takes to follow it, seconds: about a mean of
/// three, as cycling computers show.
pub const SMOOTH_S: f32 = 1.5;

/// What a frame of a ride takes in, as the game shell reads it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Input {
    /// The trainer's power and cadence, when it sends them and the power
    /// is not simulated.
    pub trainer: Option<(f32, f32)>,
    /// The trainer's power is estimated from its cadence: it measures
    /// none.
    pub estimated: bool,
    pub heart_rate: Option<u16>,
    /// The power is simulated: a demo, or `--simulate-power`.
    pub simulate: bool,
    /// What a simulated power goes around (`--demo-power`), watts.
    pub demo_power: f32,
    /// Up (+10) or Down (-10) pressed this frame: watts added to the
    /// simulated power, or to the keyboard's.
    pub up_down: f32,
    /// Brakes, 0 to 1: paddles pushed in, or Space.
    pub brake: f32,
    /// -1 (down, towards the inside) to 1 (up the banking): paddles
    /// pulled out, or Left and Right.
    pub steer: f32,
    /// The rider's FTP, watts, where it is known: how hard is hard enough
    /// to ride out of the saddle ([`RideSession::dance_on`]).
    pub ftp_w: Option<f32>,
    /// Held at the line until a ride with friends sets off
    /// (`crate::meetup`): the legs turn and say their watts, the bike
    /// stays, and the ride's clock has not started.
    pub held: bool,
    /// How fast the others of a ride with friends who stay together draw
    /// the rider along, m/s, on (positive) or back
    /// (`crate::meetup::pull_mps`): on top of what the legs make, never
    /// backwards.
    pub drawn_mps: f32,
}

impl RideSession {
    /// A ride that starts: stopped, a foot on the ground; on the track a
    /// little before the finish line, on a road `at_km` along it at the
    /// right edge of what the road is there. The rider weighs what the
    /// player said, and a road rolls less well than the boards.
    pub fn start(
        previous: Rider,
        weight_kg: Option<f32>,
        route: Option<&Route>,
        at_km: f64,
    ) -> Self {
        let mut rider = previous;
        if let Some(weight) = weight_kg {
            rider.mass_kg = weight + BIKE_KG;
        }
        let on_road = route.is_some();
        if on_road {
            rider.crr = Rider::default().crr;
        } else {
            rider.crr = RideSession::default().rider.crr;
        }
        RideSession {
            lateral_m: match route {
                Some(route) => route::lines(route, at_km * 1000.0).1,
                None => RIDING_LINE_M,
            },
            rider,
            stand: 1.0,
            motion: Motion {
                distance_m: if on_road { at_km * 1000.0 } else { 0.0 },
                ..Motion::default()
            },
            // A ride that starts along the road has not ridden what is
            // before it.
            began_m: if on_road {
                (at_km * 1000.0).max(0.0)
            } else {
                0.0
            },
            ..RideSession::default()
        }
    }

    /// The same rider, from the track onto a road `at_km` along it (the
    /// end of a warm-up): what the legs, the keys and the bike were doing
    /// goes on, the distance and the time start again.
    pub fn onto(previous: &RideSession, weight_kg: Option<f32>, route: &Route, at_km: f64) -> Self {
        let mut session = Self::start(previous.rider, weight_kg, Some(route), at_km);
        session.motion.speed_mps = previous.motion.speed_mps;
        session.power_w = previous.power_w;
        session.power_smooth_w = previous.power_smooth_w;
        session.cadence_rpm = previous.cadence_rpm;
        session.heart_rate = previous.heart_rate;
        session.source = previous.source;
        session.keyboard_power_w = previous.keyboard_power_w;
        session.demo_shift_w = previous.demo_shift_w;
        session.stand = previous.stand;
        session.leg_cadence_rpm = previous.leg_cadence_rpm;
        session.crank_angle = previous.crank_angle;
        session.wheel_angle = previous.wheel_angle;
        session
    }

    /// One frame of `dt` seconds: of a ride, or (not `riding`) of the
    /// menus' backdrop, an easy spin round the track.
    pub fn step(&mut self, input: &Input, route: Option<&Route>, riding: bool, dt: f32) {
        if !riding {
            let speed = 8.5;
            self.backdrop_m += f64::from(speed * dt);
            self.cadence_rpm = 82.0;
            self.motion.speed_mps = speed;
        } else {
            let t = self.motion.elapsed_s as f32;
            let by = input.up_down;
            if by != 0.0 && input.simulate && input.trainer.is_none() {
                let base = input.demo_power;
                self.demo_shift_w = (self.demo_shift_w + by).clamp(-base.max(0.0), 1500.0 - base);
            } else if by != 0.0 {
                self.keyboard_power_w = (self.keyboard_power_w + by).clamp(0.0, 1500.0);
            }
            let (power, cadence, source) = match (input.trainer, input.simulate) {
                (Some((p, cadence)), _) if input.estimated => (p, cadence, PowerSource::Estimated),
                (Some((p, cadence)), _) => (p, cadence, PowerSource::Trainer),
                (None, true) => {
                    let p = input.demo_power
                        + self.demo_shift_w
                        + 30.0 * (t / 9.0).sin()
                        + 12.0 * (t / 2.3).sin();
                    let cadence = if p > 0.0 {
                        88.0 + 4.0 * (t / 5.0).sin()
                    } else {
                        0.0
                    };
                    (p.max(0.0), cadence, PowerSource::Simulated)
                }
                (None, false) => {
                    let p = self.keyboard_power_w;
                    (p, if p > 0.0 { 85.0 } else { 0.0 }, PowerSource::Keyboard)
                }
            };
            self.power_w = power;
            self.power_smooth_w += (power - self.power_smooth_w) * (dt / SMOOTH_S).min(1.0);
            self.cadence_rpm = cadence;
            self.source = source;
            self.heart_rate = input.heart_rate;
            self.brake = input.brake;
            let mut rider = self.rider;
            // The slope of the road under the wheels, and what the road is
            // made of: stones and earth roll less well than asphalt. On the
            // velodrome, what the wheels climbed up its banking, and its
            // boards roll best.
            let at = self.road_m();
            let (grade, surface) = match route {
                Some(route) => (route.along(at).grade, route.surface(at)),
                None => (self.grade, Surface::Paved),
            };
            if route.is_some() {
                rider.crr = surface.rolling();
            }
            self.grade = grade;
            self.surface = surface;
            if input.held {
                self.motion.speed_mps = 0.0;
                self.drawn_mps = 0.0;
            } else {
                self.started |= power > 0.0 || cadence > 0.0 || self.motion.speed_mps > 0.1;
                // The physics goes on from what the legs made; what the
                // others of a group add or take is laid over it, so that
                // the speed shown and kept is the road's.
                self.motion.speed_mps = (self.motion.speed_mps - self.drawn_mps).max(0.0);
                self.motion
                    .step_braking(&rider, power, grade, input.brake, dt);
                self.drawn_mps = input.drawn_mps.max(-self.motion.speed_mps);
                self.motion.distance_m += f64::from(self.drawn_mps * dt.max(0.0));
                self.motion.speed_mps += self.drawn_mps;
                // Waiting on the line is not riding: the clock starts with
                // the first pedal stroke.
                if !self.started && dt > 0.0 {
                    self.motion.elapsed_s -= f64::from(dt);
                }
            }
            // The end of a road that is not a loop: back to its start, in
            // the dark. What was ridden still counts.
            let left = route
                .filter(|route| !route.closed)
                .map(|route| f64::from(route.length) - self.road_m());
            let back;
            (self.dark, back, self.back_since_s) = end_of_road(left, self.back_since_s, dt);
            if back {
                self.pass_from_m = self.motion.distance_m;
                self.passes += 1;
            }
            let speed = self.motion.speed_mps;
            (self.lateral_m, self.heading) =
                steer_line(self.lateral_m, self.heading, input.steer, speed, dt);
            if let Some(route) = route {
                // A road is narrower than the velodrome, and a path
                // narrower than a road.
                let (low, high) = route::lines(route, self.road_m());
                self.lateral_m = self.lateral_m.clamp(low, high);
                self.track_was = None;
            } else {
                // How high the wheels are on the boards now: the slope for
                // the next step, and the trainer's.
                let s = self.track_m();
                let high =
                    velodrome::surface(s.rem_euclid(f64::from(LAP_M)) as f32, self.lateral_m)
                        .0
                        .y;
                if let Some(was) = self.track_was {
                    self.grade = track_grade(self.grade, was, (s, high), dt);
                }
                self.track_was = Some((s, high));
                self.laps.step(
                    s - f64::from(velodrome::finish_line_m()),
                    self.motion.elapsed_s,
                );
            }
        }
        self.lean_on(route.filter(|_| riding), dt);
        self.animate(riding, dt);
        if riding {
            self.drink_on(dt);
            self.dance_on(input.ftp_w, dt);
        } else {
            self.dance = 0.0;
            self.dancing = false;
        }
    }

    /// Out of the saddle or on it, `dt` seconds later, for a rider whose
    /// FTP is `ftp_w`: up off the saddle once the effort has been hard for
    /// a second (well over the FTP at a low cadence and a low speed, up a
    /// climb or setting off; or a sprint), back on it once eased off for
    /// two, or as soon as the legs stop, the brakes go on or the bottle
    /// comes out; from one to the other smoothly (`dance`).
    pub fn dance_on(&mut self, ftp_w: Option<f32>, dt: f32) {
        let weight = (self.rider.mass_kg - BIKE_KG).max(30.0);
        let ftp = ftp_w.filter(|w| *w > 50.0).unwrap_or(FTP_W_PER_KG * weight);
        let pedalling =
            self.cadence_rpm >= 40.0 && self.brake < 0.05 && self.stand < 0.05 && self.drink == 0.0;
        let climbing = self.power_smooth_w >= DANCE_FTP * ftp
            && self.cadence_rpm <= DANCE_CADENCE_RPM
            && self.motion.speed_mps < DANCE_BELOW_MPS;
        let sprinting = self.power_smooth_w.max(self.power_w) >= SPRINT_FTP * ftp;
        if pedalling && (climbing || sprinting) {
            self.hard_for_s += dt;
            self.eased_for_s = 0.0;
        } else {
            self.eased_for_s += dt;
            self.hard_for_s = 0.0;
        }
        if !self.dancing && self.hard_for_s >= DANCE_AFTER_S {
            self.dancing = true;
        }
        if self.dancing && (!pedalling || self.eased_for_s >= DANCE_SITS_S) {
            self.dancing = false;
        }
        let wanted = if self.dancing { 1.0 } else { 0.0 };
        let step = DANCE_RATE * dt;
        self.dance += (wanted - self.dance).clamp(-step, step);
    }

    /// The rider drinks now and then, `dt` seconds later: once so much work
    /// is done (`DRINK_EVERY_J`, give or take a fifth), as soon as the
    /// riding is easy enough to let go of the bars with a hand (on the
    /// saddle, neither too slow nor too fast, not braking, not hard up a
    /// climb nor in a sharp bend), it bends down to the bottle in its
    /// cage on the down tube, drinks and puts it back (`rider::DRINK_S`).
    pub fn drink_on(&mut self, dt: f32) {
        self.worked_j += self.power_w.max(0.0) * dt;
        if self.drink > 0.0 {
            self.drink += dt / rider::DRINK_S;
            if self.drink >= 1.0 {
                self.drink = 0.0;
            }
            return;
        }
        let due = DRINK_EVERY_J * (0.8 + 0.4 * crate::life::dice(self.drinks, 77));
        let speed = self.motion.speed_mps;
        let easy = (3.5..15.0).contains(&speed)
            && self.brake < 0.05
            && self.stand < 0.05
            && self.grade.abs() < 0.07
            && self.lean.abs() < 0.12
            && self.power_smooth_w < 400.0;
        if self.worked_j >= due && easy {
            self.worked_j = 0.0;
            self.drinks += 1;
            self.drink = 1e-3;
        }
    }

    /// The bike leans into the bends of `route`'s road (none on the
    /// track, whose banking does it), a frame of `dt` seconds later.
    fn lean_on(&mut self, route: Option<&Route>, dt: f32) {
        let wanted = route.map_or(0.0, |route| {
            lean_into(route, self.road_m(), self.motion.speed_mps)
        });
        self.lean = ease_lean(self.lean, wanted, dt);
    }

    /// Carried beside another rider for a moment (`crate::join`): moved
    /// `by_m` along the road to be level with them, onto the line
    /// `lateral_m` (within what the road is there), at their speed
    /// whatever the legs do. The ride stays its own: its clock, what it
    /// rode.
    pub fn carried(&mut self, route: Option<&Route>, by_m: f64, lateral_m: f32, speed_mps: f32) {
        self.motion.distance_m = (self.motion.distance_m + by_m).max(self.pass_from_m);
        self.motion.speed_mps = speed_mps.max(0.0);
        self.started = true;
        self.heading = 0.0;
        self.lateral_m = match route {
            Some(route) => {
                let (low, high) = route::lines(route, self.road_m());
                lateral_m.clamp(low, high)
            }
            None => lateral_m.clamp(0.3, crate::velodrome::WIDTH_M - 0.5),
        };
    }

    /// Looking a route or the track over (`crate::inspect`): the rider
    /// set `at` metres along it, going at `speed_mps` (pedalling as if it
    /// were ridden there), with no power, no physics and no dark.
    pub fn place(&mut self, route: Option<&Route>, at: f64, speed_mps: f32, dt: f32) {
        self.pass_from_m = 0.0;
        self.passes = 0;
        self.back_since_s = None;
        self.dark = 0.0;
        self.motion.distance_m = at;
        self.motion.speed_mps = speed_mps;
        self.power_w = 0.0;
        self.brake = 0.0;
        self.cadence_rpm = if speed_mps > 0.5 { 85.0 } else { 0.0 };
        if let Some(route) = route {
            self.grade = route.along(at).grade;
            self.surface = route.surface(at);
            let (low, high) = route::lines(route, at);
            self.lateral_m = self.lateral_m.clamp(low, high);
        } else {
            // The track: level along, its boards.
            self.grade = 0.0;
            self.surface = Surface::Paved;
        }
        self.lean_on(route, dt);
        self.animate(true, dt);
    }

    /// The legs, the cranks, the wheels and the foot down, `dt` later.
    fn animate(&mut self, riding: bool, dt: f32) {
        // Legs: the real cadence when there is one; while the trainer has
        // not sent one yet, a plausible one as soon as the rider pushes.
        let wanted = if self.cadence_rpm > 0.0 {
            self.cadence_rpm
        } else if self.power_w > 15.0 {
            80.0
        } else {
            0.0
        };
        let k = 1.0 - (-4.0 * dt).exp();
        self.leg_cadence_rpm += (wanted - self.leg_cadence_rpm) * k;
        let cadence = self.leg_cadence_rpm;
        let speed = self.motion.speed_mps;
        // All but stopped, a foot goes to the ground; never in the menus,
        // where the rider is a backdrop.
        let stopped = riding && speed < rider::STANDS_BELOW_MPS;
        self.stand = rider::ease_stand(self.stand, stopped, dt);
        self.crank_angle = (self.crank_angle + cadence / 60.0 * TAU * dt) % TAU;
        self.wheel_angle = (self.wheel_angle - speed / rider::WHEEL_RADIUS * dt) % TAU;
    }

    /// Where the rider is and how the bike is turned (leaning on a foot
    /// when stopped), and what the camera goes by. On a road: along its
    /// middle line, so far to its right, tilted with its slope, the camera
    /// over the road behind; on the track (or in the menus), with a slight
    /// weave `seconds` into the ride, so the rider does not look glued to
    /// a rail.
    pub fn pose(
        &self,
        route: Option<&Route>,
        riding: bool,
        seconds: f32,
    ) -> (Vec3, Quat, RiderPose) {
        self.pose_ahead(route, riding, seconds, 0.0)
    }

    /// The same `metres` further on, on the same line: where a camera
    /// will have to stand a moment later (`camera::Keeper`).
    pub fn pose_ahead(
        &self,
        route: Option<&Route>,
        riding: bool,
        seconds: f32,
        metres: f64,
    ) -> (Vec3, Quat, RiderPose) {
        if let Some(route) = route.filter(|_| riding) {
            let at = self.road_m() + metres;
            let (position, rotation, forward, right) =
                on_road(route, at, self.lateral_m, self.heading);
            let across = self.lateral_m - rustine_world::ROAD_HALF_WIDTH;
            let rotation = rider::leaning(leaned(rotation, self.lean), self.stand);
            // The camera follows over the road itself and looks up it: it
            // turns as the road does, and never stands in a house.
            let eye = road_point(
                route,
                at - CAMERA_BEHIND_M,
                across.clamp(-CAMERA_ACROSS_M, CAMERA_ACROSS_M),
                CAMERA_UP_M,
            );
            let look = road_point(route, at + CAMERA_AHEAD_M, across, 1.6);
            let pose = RiderPose {
                position,
                forward,
                outward: right,
                chase: Some((eye, look)),
            };
            return (position, rotation, pose);
        }
        let (distance, line, heading) = if riding {
            (self.track_m() + metres, self.lateral_m, self.heading)
        } else {
            (self.backdrop_m, RIDING_LINE_M, 0.0)
        };
        let weave = 0.08 * (seconds * 0.7).sin();
        let (position, rotation, station) = on_track(distance, line + weave, heading);
        let pose = RiderPose {
            position,
            forward: station.forward,
            outward: station.outward,
            chase: None,
        };
        (position, rider::leaning(rotation, self.stand), pose)
    }
}

/// The seconds of a ride's own clock from when the rider first moved: a
/// journal writes a line for each (`recorder.rs`), a session is judged on
/// them (`session.rs`), each counting its own from the same frames, so
/// that the game and the server judge the same seconds.
#[derive(Debug, Clone, Default)]
pub struct Seconds {
    /// Where the rider was, and what the ride's clock said, as they first
    /// moved.
    from: Option<(f64, f64)>,
    counted: usize,
    /// Where the rider was at the last second counted, metres.
    at_m: f64,
}

impl Seconds {
    /// Where and when the rider first moved, once they have.
    pub fn from(&self) -> Option<(f64, f64)> {
        self.from
    }

    /// How many seconds have gone by.
    pub fn counted(&self) -> usize {
        self.counted
    }

    /// Where the rider was at the second [`Seconds::tick`] counted last,
    /// metres (as `Motion::distance_m`): at that second itself, rather
    /// than at the frame after it, up to a frame further on, which a lap
    /// timed from the seconds to the hundredth would feel. Never less
    /// than at the second before.
    pub fn at_m(&self) -> f64 {
        self.at_m
    }

    /// The second that has just gone by at this frame, if one has (one a
    /// frame at most: a slow frame's are caught up on the next ones), its
    /// number from 0; none before the rider first moves.
    pub fn tick(&mut self, session: &RideSession) -> Option<usize> {
        let (at_m, at_s) = (session.motion.distance_m, session.motion.elapsed_s);
        let (from_m, from_s) = match self.from {
            Some(from) => from,
            None => {
                if session.motion.speed_mps < 0.5 && session.power_w <= 0.0 {
                    return None;
                }
                self.from = Some((at_m, at_s));
                self.at_m = at_m;
                (at_m, at_s)
            }
        };
        if (at_s - from_s).floor() < self.counted as f64 {
            return None;
        }
        // The frame came this long after the second: back by what was
        // ridden meanwhile.
        let late_s = (at_s - from_s - self.counted as f64).clamp(0.0, 1.0);
        let back_m = f64::from(session.motion.speed_mps) * late_s;
        self.at_m = (at_m - back_m).max(self.at_m).max(from_m);
        self.counted += 1;
        Some(self.counted - 1)
    }
}

/// A second's power and cadence, as a journal keeps them.
pub fn second_of(session: &RideSession) -> rustine_workout::Tick {
    rustine_workout::Tick {
        power_w: session.power_w.clamp(0.0, 3000.0).round() as u16,
        cadence_rpm: session.cadence_rpm.clamp(0.0, 250.0).round() as u8,
    }
}

/// The rotation that turns -Z (forward) towards `direction` with +Y as
/// near `up` as can be: what an engine's "look to" does.
pub fn looking_to(direction: Vec3, up: Vec3) -> Quat {
    let back = -direction.try_normalize().unwrap_or(Vec3::NEG_Z);
    let up = up.try_normalize().unwrap_or(Vec3::Y);
    let right = up
        .cross(back)
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector());
    let up = back.cross(right);
    Quat::from_mat3(&Mat3::from_cols(right, up, back))
}

/// Where a ride starts on the track: a little before the finish line.
pub fn start_m() -> f64 {
    f64::from(velodrome::finish_line_m()) - 20.0
}

/// The line a ride starts on when `already_there` riders are on the
/// track: side by side rather than in each other. Alone, the usual line.
pub fn start_line(already_there: usize) -> f32 {
    const PLACES: usize = 5;
    const APART_M: f32 = 0.9;
    RIDING_LINE_M + (already_there % PLACES) as f32 * APART_M
}

/// The line a ride starts on, on a route's road `at` metres along it,
/// when `already_there` riders ride it: at the right edge of what the road
/// is there, the others to its left, but never off it.
pub fn start_beside(route: &Route, at: f64, already_there: usize) -> f32 {
    const PLACES: usize = 4;
    const APART_M: f32 = 0.9;
    let (low, high) = route::lines(route, at);
    (high - (already_there % PLACES) as f32 * APART_M).max(low)
}

/// Where a bike stands on the track, and how it is turned: `distance_m`
/// along the measurement line (laps add up), `lateral_m` from the inner
/// edge, `heading` to the track, within its surface.
pub fn on_track(distance_m: f64, lateral_m: f32, heading: f32) -> (Vec3, Quat, velodrome::Station) {
    let s = distance_m.rem_euclid(f64::from(LAP_M)) as f32;
    let station = velodrome::station(s);
    let (position, normal) = velodrome::surface(s, lateral_m);
    let (sin_b, cos_b) = station.bank.sin_cos();
    let up_the_track = station.outward * cos_b + Vec3::Y * sin_b;
    let facing = station.forward * heading.cos() + up_the_track * heading.sin();
    let rotation = looking_to(facing, normal);
    (position, rotation, station)
}

/// Where a bike stands on a route's road, and how it is turned:
/// `distance_m` along it from its start (laps of a loop add up),
/// `lateral_m` from the left edge of a road of the usual width, `heading`
/// to the road (positive to the right), tilted with its slope. Also the
/// road's way forward and its right, level.
pub fn on_road(
    route: &Route,
    distance_m: f64,
    lateral_m: f32,
    heading: f32,
) -> (Vec3, Quat, Vec3, Vec3) {
    let here = route.along(distance_m);
    let forward = Vec3::new(here.forward[0], 0.0, here.forward[1]);
    let right = Vec3::new(-forward.z, 0.0, forward.x);
    let across = lateral_m - rustine_world::ROAD_HALF_WIDTH;
    let position =
        Vec3::new(here.position[0], here.position[1] + 0.06, here.position[2]) + right * across;
    // The bike follows the road's direction smoothed: its line's points
    // would turn it by jerks.
    let smooth = smooth_forward(route, distance_m);
    let side = Vec3::new(-smooth.z, 0.0, smooth.x);
    let uphill = Vec3::new(smooth.x, here.grade, smooth.z).normalize_or(smooth);
    let facing = uphill * heading.cos() + side * heading.sin();
    (position, looking_to(facing, Vec3::Y), forward, right)
}

/// How the road's direction is smoothed around a point: where along it
/// it is taken, metres either way, and how much each counts; and over how
/// many metres either way its bend is reckoned.
const SMOOTH_OVER_M: [(f64, f32); 7] = [
    (-9.0, 1.0),
    (-6.0, 2.0),
    (-3.0, 3.0),
    (0.0, 4.0),
    (3.0, 3.0),
    (6.0, 2.0),
    (9.0, 1.0),
];
const BEND_OVER_M: f64 = 6.0;
/// What a rider dares lean into a bend, radians.
pub const MAX_LEAN: f32 = 0.5;
/// How quickly a lean follows the bend, 1/s.
const LEAN_RATE: f32 = 4.0;
/// Gravity, m/s².
const G: f32 = 9.81;

/// The road's direction `distance_m` along it, level, smoothed over a few
/// metres either way: what a bike's frame follows.
pub fn smooth_forward(route: &Route, distance_m: f64) -> Vec3 {
    let mut sum = Vec3::ZERO;
    for (offset, weight) in SMOOTH_OVER_M {
        let f = route.along(distance_m + offset).forward;
        sum += Vec3::new(f[0], 0.0, f[1]) * weight;
    }
    let here = route.along(distance_m).forward;
    sum.try_normalize()
        .unwrap_or(Vec3::new(here[0], 0.0, here[1]))
}

/// How much the road turns `distance_m` along it, radians a metre,
/// positive to the right.
pub fn bend(route: &Route, distance_m: f64) -> f32 {
    let (a, b) = (
        smooth_forward(route, distance_m - BEND_OVER_M),
        smooth_forward(route, distance_m + BEND_OVER_M),
    );
    // b towards a's right, (-a.z, a.x).
    let turn = (a.x * b.z - a.z * b.x).clamp(-1.0, 1.0).asin();
    turn / (2.0 * BEND_OVER_M) as f32
}

/// How far a bike at `speed_mps` leans into the bend of the road
/// `distance_m` along it, radians, positive to the right: as far as
/// balances its weight and the turn, within what a rider dares.
pub fn lean_into(route: &Route, distance_m: f64, speed_mps: f32) -> f32 {
    let bend = bend(route, distance_m);
    (speed_mps * speed_mps * bend / G)
        .atan()
        .clamp(-MAX_LEAN, MAX_LEAN)
}

/// A lean a frame of `dt` seconds later, on its way to `wanted`.
pub fn ease_lean(lean: f32, wanted: f32, dt: f32) -> f32 {
    lean + (wanted - lean) * (1.0 - (-LEAN_RATE * dt).exp())
}

/// A bike's `rotation` leaned `lean` radians to the right, about the line
/// its wheels touch the ground along.
pub fn leaned(rotation: Quat, lean: f32) -> Quat {
    rotation * Quat::from_rotation_z(-lean)
}

/// The bike's share of what the physics moves, kg.
pub const BIKE_KG: f32 = 8.0;

/// Where the rider is, for the camera.
#[derive(Default, Clone, Copy)]
pub struct RiderPose {
    pub position: Vec3,
    pub forward: Vec3,
    pub outward: Vec3,
    /// On a road: where a camera that follows the rider stands, over the
    /// road behind, and what it looks at, on the road ahead.
    pub chase: Option<(Vec3, Vec3)>,
}

/// How far behind its rider the camera follows on a road, metres.
pub const CAMERA_BEHIND_M: f64 = 8.5;
/// How far up the road it looks.
pub const CAMERA_AHEAD_M: f64 = 7.0;
/// How high it stands over the road.
pub const CAMERA_UP_M: f32 = 4.4;
/// How far from the middle of the road it may stand: it follows a rider
/// who keeps to the edge without going there itself, where the houses
/// are.
pub const CAMERA_ACROSS_M: f32 = 1.2;

/// Over how many metres before the end of a road that is not a loop the
/// picture goes dark, and how many seconds it takes to come back at its
/// start.
pub const DARKENS_OVER_M: f64 = 25.0;
pub const LIGHTENS_IN_S: f32 = 1.5;

/// The end of a road that is not a loop, `left` metres ahead (none on a
/// loop, or on the track): the picture darkens on the way there, and the
/// rider goes back to the road's start when it is black, the picture
/// coming back there. How dark it is, whether the rider goes back now,
/// and the seconds since the last time.
pub fn end_of_road(
    left: Option<f64>,
    back_since_s: Option<f32>,
    dt: f32,
) -> (f32, bool, Option<f32>) {
    let back_since_s = back_since_s.map(|s| s + dt).filter(|s| *s < LIGHTENS_IN_S);
    let lightening = back_since_s.map_or(0.0, |s| 1.0 - s / LIGHTENS_IN_S);
    let Some(left) = left else {
        return (lightening, false, back_since_s);
    };
    if left <= 0.0 {
        return (1.0, true, Some(0.0));
    }
    let darkening = (1.0 - left / DARKENS_OVER_M).clamp(0.0, 1.0) as f32;
    (darkening.max(lightening), false, back_since_s)
}

/// The point of a route's road `distance` metres from its start, `across`
/// metres to the right of its middle and `up` above it. Before the start
/// and past the end of a road that is not a loop: straight on.
pub fn road_point(route: &rustine_world::Route, distance: f64, across: f32, up: f32) -> Vec3 {
    let there = route.along(distance);
    let forward = Vec3::new(there.forward[0], 0.0, there.forward[1]);
    let beyond = if route.closed {
        0.0
    } else {
        (distance - distance.clamp(0.0, f64::from(route.length))) as f32
    };
    Vec3::new(there.position[0], there.position[1] + up, there.position[2])
        + forward * beyond
        + Vec3::new(-forward.z, 0.0, forward.x) * across
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rider_drinks_now_and_then_as_hard_as_it_rides() {
        let drinks = |power: f32, brake: f32| {
            let mut ride = RideSession {
                power_w: power,
                power_smooth_w: power,
                brake,
                ..RideSession::default()
            };
            ride.motion.speed_mps = 8.0;
            let (mut started, mut was) = (0, 0.0);
            for _ in 0..(3600 * 10) {
                ride.drink_on(0.1);
                if ride.drink > 0.0 && was == 0.0 {
                    started += 1;
                }
                was = ride.drink;
            }
            started
        };
        // An hour at 200 W: every eight minutes or so; harder, more often;
        // never while braking.
        let easy = drinks(200.0, 0.0);
        assert!((5..=9).contains(&easy), "{easy}");
        assert!(drinks(300.0, 0.0) > easy);
        assert_eq!(drinks(200.0, 1.0), 0);
    }

    #[test]
    fn the_end_of_a_road_leads_back_to_its_start_in_the_dark() {
        let dt = 0.1;
        // Far from the end, or on a loop: nothing.
        assert_eq!(end_of_road(Some(500.0), None, dt), (0.0, false, None));
        assert_eq!(end_of_road(None, None, dt), (0.0, false, None));
        // Darker and darker on the way.
        let (half, back, _) = end_of_road(Some(DARKENS_OVER_M / 2.0), None, dt);
        assert!((half - 0.5).abs() < 1e-6 && !back);
        // At the end, black, and back to the start.
        assert_eq!(end_of_road(Some(-0.3), None, dt), (1.0, true, Some(0.0)));
        // Where the picture comes back, as the seconds go.
        let mut since = Some(0.0);
        let mut darks = Vec::new();
        for _ in 0..20 {
            let (dark, back, s) = end_of_road(Some(20_000.0), since, dt);
            assert!(!back);
            darks.push(dark);
            since = s;
        }
        assert!(darks.windows(2).all(|w| w[1] <= w[0]), "{darks:?}");
        assert_eq!((darks[19], since), (0.0, None));
    }

    /// A loop that is a circle `radius` metres across from its middle,
    /// turning right (or left) as it goes.
    fn ring(radius: f32, right: bool) -> Route {
        let length = std::f32::consts::TAU * radius;
        let count = (length / 4.0).round() as usize;
        let way = if right { 1.0 } else { -1.0 };
        let line: Vec<String> = (0..count)
            .map(|k| {
                let a = k as f32 / count as f32 * std::f32::consts::TAU * way;
                format!("[{:.3},{:.3},0]", radius * a.cos(), radius * a.sin())
            })
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Anneau","closed":true,"length":{length},"climb":0,"base":0,
               "line":[{}],
               "grid":{{"x0":-200,"z0":-200,"cell":400,"nx":1,"nz":1,"heights":"AAAAAAAAAAA=","cover":"AA==","detail":"AA=="}}}}"#,
            line.join(",")
        );
        Route::parse(&json).unwrap()
    }

    #[test]
    fn a_second_is_where_the_rider_was_at_it_whatever_the_frames() {
        // 12.5 m/s from 40 m along: second k at 40 + 12.5 k, not at the
        // frame after it.
        for dt in [1.0 / 120.0, 1.0 / 60.0, 1.0 / 7.0, 0.35] {
            let mut session = RideSession::default();
            session.motion.speed_mps = 12.5;
            session.motion.distance_m = 40.0;
            let mut seconds = Seconds::default();
            let mut at = Vec::new();
            for n in 0..(30.0 / dt) as usize {
                session.motion.elapsed_s = n as f64 * dt;
                session.motion.distance_m = 40.0 + 12.5 * n as f64 * dt;
                if seconds.tick(&session).is_some() {
                    at.push(seconds.at_m());
                }
            }
            assert!(at.len() >= 29, "{dt}");
            for (k, m) in at.iter().enumerate() {
                assert!((m - (40.0 + 12.5 * k as f64)).abs() < 1e-6, "{dt}: {k} {m}");
            }
        }
        // Slowing down hard, never back behind the second before.
        let mut session = RideSession::default();
        session.motion.speed_mps = 5.0;
        let mut seconds = Seconds::default();
        seconds.tick(&session);
        session.motion.elapsed_s = 1.9;
        session.motion.distance_m = 0.5;
        session.motion.speed_mps = 30.0;
        seconds.tick(&session);
        assert_eq!(seconds.at_m(), 0.0);
    }

    #[test]
    fn the_clock_starts_with_the_first_pedal_stroke() {
        let route = crate::route::tests::village();
        let mut session = RideSession::start(Rider::default(), None, Some(&route), 0.0);
        let still = Input::default();
        for _ in 0..100 {
            session.step(&still, Some(&route), true, 0.1);
        }
        assert_eq!(session.motion.elapsed_s, 0.0, "waiting on the line");
        assert!(!session.started);
        let pedalling = Input {
            trainer: Some((200.0, 90.0)),
            ..Input::default()
        };
        for _ in 0..20 {
            session.step(&pedalling, Some(&route), true, 0.1);
        }
        assert!(session.started);
        assert!((session.motion.elapsed_s - 2.0).abs() < 1e-6);
        // Stopped later, the clock goes on: the ride is under way.
        for _ in 0..10 {
            session.step(&still, Some(&route), true, 0.1);
        }
        assert!((session.motion.elapsed_s - 3.0).abs() < 1e-6);
    }

    #[test]
    fn a_ride_with_friends_holds_its_riders_at_the_line_then_draws_them() {
        let route = crate::route::tests::village();
        let pedalling = Input {
            trainer: Some((200.0, 90.0)),
            ..Input::default()
        };
        // Held until its hour: the legs turn and are read, the bike stays
        // and the ride's clock has not started.
        let held = || {
            let mut session = RideSession::start(Rider::default(), None, Some(&route), 0.0);
            let held = Input {
                held: true,
                ..pedalling
            };
            for _ in 0..100 {
                session.step(&held, Some(&route), true, 0.1);
            }
            session
        };
        let session = held();
        assert_eq!(session.power_w, 200.0);
        assert_eq!(session.motion.distance_m, 0.0);
        assert_eq!(session.motion.speed_mps, 0.0);
        assert_eq!(session.motion.elapsed_s, 0.0);
        assert!(!session.started);
        // Let go, it is a ride as any other.
        let mut alone = held();
        for _ in 0..300 {
            alone.step(&pedalling, Some(&route), true, 0.1);
        }
        assert!(alone.started);
        assert!((alone.motion.elapsed_s - 30.0).abs() < 1e-6);
        // Drawn on by the others at 2 m/s: that much faster on the road,
        // as its speed says.
        let drawn = Input {
            drawn_mps: 2.0,
            ..pedalling
        };
        let mut on = held();
        for _ in 0..300 {
            on.step(&drawn, Some(&route), true, 0.1);
        }
        let gained = on.motion.distance_m - alone.motion.distance_m;
        assert!(gained > 40.0 && gained < 75.0, "{gained} m gained");
        // Let go of, the speed is the legs' own again at the next step:
        // what was added is no momentum.
        let with = on.motion.speed_mps;
        on.step(&pedalling, Some(&route), true, 0.1);
        assert!(
            (with - on.motion.speed_mps - 2.0).abs() < 0.2,
            "from {with} to {} m/s",
            on.motion.speed_mps
        );
        // Drawn back, never backwards: who stands still stays.
        let back = Input {
            drawn_mps: -3.0,
            ..Input::default()
        };
        let mut still = RideSession::start(Rider::default(), None, Some(&route), 0.0);
        for _ in 0..50 {
            still.step(&back, Some(&route), true, 0.1);
        }
        assert_eq!(still.motion.distance_m, 0.0);
        assert_eq!(still.motion.speed_mps, 0.0);
    }

    #[test]
    fn hard_up_a_climb_or_in_a_sprint_the_rider_stands_on_the_pedals() {
        let ride = |power: f32, cadence: f32, speed: f32, seconds: f32| {
            let mut ride = RideSession::start(Rider::default(), Some(70.0), None, 0.0);
            ride.power_w = power;
            ride.power_smooth_w = power;
            ride.cadence_rpm = cadence;
            ride.stand = 0.0;
            ride.motion.speed_mps = speed;
            let mut most = 0.0f32;
            for _ in 0..(seconds * 10.0) as usize {
                ride.dance_on(Some(250.0), 0.1);
                most = most.max(ride.dance);
            }
            (ride, most)
        };
        // Steady at the FTP: seated.
        assert_eq!(ride(250.0, 85.0, 7.0, 10.0).1, 0.0);
        // Hard up a climb, at a low cadence: up within two seconds.
        let (climb, _) = ride(330.0, 70.0, 4.0, 2.0);
        assert!(climb.dancing && climb.dance > 0.9, "{}", climb.dance);
        // A moment over it is no reason to stand.
        assert_eq!(ride(330.0, 70.0, 4.0, 0.5).1, 0.0);
        // The same at speed, spinning: seated; a sprint: up.
        assert_eq!(ride(330.0, 100.0, 12.0, 5.0).1, 0.0);
        assert!(ride(520.0, 110.0, 13.0, 3.0).0.dancing);
        // Eased off, seated again two seconds later, smoothly.
        let (mut eased, _) = ride(330.0, 70.0, 4.0, 3.0);
        eased.power_smooth_w = 200.0;
        eased.power_w = 200.0;
        let mut steps = 0;
        while eased.dancing && steps < 40 {
            eased.dance_on(Some(250.0), 0.1);
            steps += 1;
        }
        assert!((19..=21).contains(&steps), "{steps}");
        assert!(eased.dance < 1.0 && eased.dance > 0.0, "{}", eased.dance);
        for _ in 0..5 {
            eased.dance_on(Some(250.0), 0.1);
        }
        assert_eq!(eased.dance, 0.0);
        // The legs stopped: down at once.
        let (mut stopped, _) = ride(330.0, 70.0, 4.0, 3.0);
        stopped.cadence_rpm = 0.0;
        stopped.dance_on(Some(250.0), 0.1);
        assert!(!stopped.dancing);
    }

    #[test]
    fn on_the_track_the_rider_is_taken_round_a_slower_one_and_back() {
        // Nobody steering: the rider who catches one riding slower on its
        // line goes up the banking by them, and back down once by, never
        // with a wheel in theirs or beside them on their line.
        let mut ride = RideSession::start(Rider::default(), Some(70.0), None, 0.0);
        let input = Input {
            simulate: true,
            demo_power: 300.0,
            ..Input::default()
        };
        let dt = 1.0 / 30.0;
        for _ in 0..30 * 20 {
            let steer = ride.make_way(0.0, &[], None);
            ride.step(&Input { steer, ..input }, None, true, dt);
        }
        assert!(ride.motion.speed_mps > 9.5, "{}", ride.motion.speed_mps);
        let mut theirs = ride.track_m() + 15.0;
        let mut highest = ride.lateral_m;
        for _ in 0..30 * 30 {
            let gap = (theirs - ride.track_m()) as f32;
            if (-1.0..1.9).contains(&gap) {
                assert!(
                    ride.lateral_m - RIDING_LINE_M > 0.75,
                    "{gap} {}",
                    ride.lateral_m
                );
            }
            let near = [Near {
                gap_m: gap,
                lateral_m: RIDING_LINE_M,
                speed_mps: 7.0,
            }];
            let steer = ride.make_way(0.0, &near, None);
            ride.step(&Input { steer, ..input }, None, true, dt);
            theirs += 7.0 * f64::from(dt);
            highest = highest.max(ride.lateral_m);
        }
        assert!(theirs < ride.track_m() - 20.0);
        assert!(highest < RIDING_LINE_M + 1.0, "{highest}");
        assert!(
            (ride.lateral_m - RIDING_LINE_M).abs() < 0.1,
            "{}",
            ride.lateral_m
        );
        assert!(!ride.passing.aside());
        // A player who steers keeps the line they steer to.
        let near = [Near {
            gap_m: 5.0,
            lateral_m: RIDING_LINE_M,
            speed_mps: 7.0,
        }];
        assert_eq!(ride.make_way(-0.5, &near, None), -0.5);
    }

    #[test]
    fn the_banking_is_climbed_and_come_down() {
        // A lap at a steady power, high on the track: the wheels climb as
        // a bend raises the line, and come down after it; the line along
        // the bottom is nearly level.
        let lap = |line: f32, steer: f32| {
            let mut ride = RideSession::start(Rider::default(), Some(70.0), None, 0.0);
            ride.lateral_m = line;
            let input = Input {
                simulate: true,
                demo_power: 250.0,
                steer,
                ..Input::default()
            };
            let (mut low, mut high, mut sum, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let dt = 1.0 / 30.0;
            for _ in 0..(30 * 60) {
                ride.step(&input, None, true, dt);
                if ride.motion.distance_m > 20.0 {
                    low = low.min(ride.grade);
                    high = high.max(ride.grade);
                    sum += ride.grade;
                    n += 1.0;
                }
            }
            (low, high, sum / n.max(1.0), ride)
        };
        let (low, high, mean, _) = lap(4.0, 0.0);
        assert!(high > 0.03 && low < -0.03, "{low} {high}");
        assert!(mean.abs() < 0.01, "{mean}");
        let (low, high, _, _) = lap(RIDING_LINE_M, 0.0);
        assert!(high < 0.03 && low > -0.03, "{low} {high}");
        // Steered up the banking, it is a climb; the trainer is told so
        // as the physics is (the ride's `grade`).
        let mut ride = RideSession::start(Rider::default(), Some(70.0), None, 0.0);
        let up = Input {
            simulate: true,
            demo_power: 250.0,
            steer: 1.0,
            ..Input::default()
        };
        let mut climbed = 0.0f32;
        for _ in 0..(30 * 20) {
            ride.step(&up, None, true, 1.0 / 30.0);
            climbed = climbed.max(ride.grade);
        }
        assert!(climbed > 0.04, "{climbed}");
        assert!(ride.grade.abs() <= TRACK_GRADE_MAX);
    }

    #[test]
    fn the_laps_are_counted_as_the_boards_count_them() {
        // The track: from its finish line, which a ride starts before.
        let mut session = RideSession::start(Rider::default(), None, None, 0.0);
        let to_line = f64::from(velodrome::finish_line_m()) - start_m();
        let to_line = to_line.rem_euclid(f64::from(LAP_M));
        session.motion.distance_m = to_line + 3.0 * f64::from(LAP_M) - 1.0;
        assert_eq!(session.laps_ridden(None), 2);
        session.motion.distance_m += 2.0;
        assert_eq!(session.laps_ridden(None), 3);
        // A loop, from its start.
        let ring = ring(50.0, true);
        session.motion.distance_m = 2.5 * f64::from(ring.length);
        assert_eq!(session.laps_ridden(Some(&ring)), 2);
        // A road with ends: the times its end sent the rider back.
        let road = road_of(&[(0.0, 0.0), (0.0, 4.0), (0.0, 8.0)]);
        assert_eq!(session.laps_ridden(Some(&road)), 0);
        session.passes = 3;
        assert_eq!(session.laps_ridden(Some(&road)), 3);
    }

    #[test]
    fn a_ride_whose_clock_starts_along_the_road_counts_its_laps_from_the_line() {
        // A loop, the rider carried somewhere along it (a ride begun
        // beside another rider): the clock starts there.
        let ring = ring(50.0, true);
        let length = f64::from(ring.length);
        let mut session = RideSession::start(Rider::default(), None, Some(&ring), 0.0);
        session.motion.distance_m = 1.4 * length;
        session.motion.elapsed_s = 17.0;
        session.begin_again(Some(&ring));
        assert_eq!(session.motion.elapsed_s, 0.0);
        assert!((session.began_m - 0.4 * length).abs() < 1e-6);
        // Where it is on the road has not moved.
        assert!((session.road_m() - 0.4 * length).abs() < 1e-6);
        // To the line: no lap yet; round again: one.
        session.motion.distance_m += 0.7 * length;
        assert_eq!(session.laps_ridden(Some(&ring)), 0);
        session.motion.distance_m += length;
        assert_eq!(session.laps_ridden(Some(&ring)), 1);
        // A road with ends: the first time its end sends the rider back
        // is no ride of it whole.
        let road = road_of(&[(0.0, 0.0), (0.0, 4.0), (0.0, 8.0)]);
        let mut session = RideSession::start(Rider::default(), None, Some(&road), 0.0);
        session.motion.distance_m = 3.0;
        session.begin_again(Some(&road));
        assert!((session.began_m - 3.0).abs() < 1e-6);
        session.passes = 1;
        assert_eq!(session.laps_ridden(Some(&road)), 0);
        session.passes = 2;
        assert_eq!(session.laps_ridden(Some(&road)), 1);
        // A ride from the line counts as ever, and the track by itself.
        let mut session = RideSession::start(Rider::default(), None, Some(&ring), 0.0);
        assert_eq!(session.began_m, 0.0);
        session.motion.distance_m = 1.2 * length;
        assert_eq!(session.laps_ridden(Some(&ring)), 1);
        session.begin_again(None);
        assert_eq!(session.began_m, 0.0);
    }

    #[test]
    fn a_bike_leans_into_a_bend_as_far_as_its_speed_asks() {
        // 50 m round at 10 m/s: atan(v² / g r), 11.5°, to the right.
        let right = ring(50.0, true);
        assert!((bend(&right, 100.0) - 1.0 / 50.0).abs() < 0.002);
        let lean = lean_into(&right, 100.0, 10.0);
        assert!(
            (lean - (100.0f32 / (G * 50.0)).atan()).abs() < 0.02,
            "{lean}"
        );
        // The other way, the other side; slowly, hardly; never too far.
        let left = ring(50.0, false);
        assert!((lean_into(&left, 100.0, 10.0) + lean).abs() < 0.02);
        assert!(lean_into(&right, 100.0, 2.0).abs() < 0.02);
        assert_eq!(lean_into(&ring(10.0, true), 20.0, 15.0), MAX_LEAN);
        // A straight road: upright.
        let village = crate::route::tests::village();
        assert!(lean_into(&village, 200.0, 12.0).abs() < 0.01);

        // Riding the bend, the bike comes to lean into it, and is drawn so.
        let mut session = RideSession::start(Rider::default(), None, Some(&right), 0.0);
        session.motion.speed_mps = 10.0;
        let input = Input {
            trainer: Some((250.0, 90.0)),
            ..Input::default()
        };
        for _ in 0..120 {
            session.step(&input, Some(&right), true, 1.0 / 60.0);
        }
        let wanted = lean_into(&right, session.road_m(), session.motion.speed_mps);
        assert!(
            wanted > 0.15 && (session.lean - wanted).abs() < 0.03,
            "{}",
            session.lean
        );
        let (position, rotation, pose) = session.pose(Some(&right), true, 2.0);
        // Its top towards the middle of the bend, its right.
        let up = rotation * Vec3::Y;
        assert!(up.dot(pose.outward) > 0.15, "{up}");
        assert!(position.length() < 60.0);
    }

    /// A road of these points, 4 m apart.
    fn road_of(points: &[(f32, f32)]) -> Route {
        let line: Vec<String> = points
            .iter()
            .map(|(x, z)| format!("[{x:.3},{z:.3},0]"))
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Essai","closed":false,"length":{},"climb":0,"base":0,
               "line":[{}],
               "grid":{{"x0":-300,"z0":-300,"cell":600,"nx":1,"nz":1,"heights":"AAAAAAAAAAA=","cover":"AA==","detail":"AA=="}}}}"#,
            4 * (points.len() - 1),
            line.join(",")
        );
        Route::parse(&json).unwrap()
    }

    /// Which way a bike on `road` faces, metre after metre, radians.
    fn yaws(road: &Route, from: f64, to: f64) -> Vec<f32> {
        let mut yaws = Vec::new();
        let mut d = from;
        while d <= to {
            let (_, rotation, ..) = on_road(road, d, 2.0, 0.0);
            let facing = rotation * Vec3::NEG_Z;
            yaws.push(facing.z.atan2(facing.x));
            d += 1.0;
        }
        yaws
    }

    #[test]
    fn the_bike_turns_smoothly_whatever_the_points_of_the_road() {
        // A road whose points stray a little either side of a straight
        // line: the bike goes straight on, upright.
        let wavy: Vec<(f32, f32)> = (0..60)
            .map(|k| (k as f32 * 4.0, 0.5 * (k as f32 * 1.7).sin()))
            .collect();
        let road = road_of(&wavy);
        let straight = yaws(&road, 30.0, 200.0);
        let worst = straight.iter().fold(0.0f32, |w, y| w.max(y.abs()));
        let leans = (30..200).map(|d| lean_into(&road, f64::from(d), 12.0).abs());
        let leaning = leans.fold(0.0f32, f32::max);
        // The line's own direction swings 7° and would lean it 14°.
        assert!(worst < 0.02 && leaning < 0.03, "{worst} {leaning}");
        // A square corner: the bike turns gradually, never by a jerk.
        let mut corner: Vec<(f32, f32)> = (0..26).map(|k| (k as f32 * 4.0, 0.0)).collect();
        corner.extend((1..26).map(|k| (100.0, k as f32 * 4.0)));
        let road = road_of(&corner);
        let turning = yaws(&road, 60.0, 140.0);
        let rates: Vec<f32> = turning.windows(2).map(|w| w[1] - w[0]).collect();
        let fastest = rates.iter().fold(0.0f32, |w, r| w.max(r.abs()));
        let jolt = rates
            .windows(2)
            .fold(0.0f32, |w, r| w.max((r[1] - r[0]).abs()));
        // Its own points turn it 90° in 8 m, from one metre to the next.
        let turned = turning.last().unwrap() - turning[0];
        assert!(
            (turned - std::f32::consts::FRAC_PI_2).abs() < 0.01,
            "{turned}"
        );
        assert!(fastest < 0.15 && jolt < 0.06, "{fastest} {jolt}");
    }

    #[test]
    fn the_track_is_looked_over_as_a_road_is() {
        // Set along the track, pedalling at the pace asked, level, with no
        // power, and it is there that the rider stands.
        let mut ride = RideSession::start(Rider::default(), Some(70.0), None, 0.0);
        ride.power_w = 220.0;
        ride.place(None, 120.0, 6.0, 1.0 / 60.0);
        assert_eq!(ride.motion.distance_m, 120.0);
        assert_eq!(ride.motion.speed_mps, 6.0);
        assert_eq!(ride.power_w, 0.0);
        assert_eq!(ride.grade, 0.0);
        assert!(ride.cadence_rpm > 0.0);
        let (at, _, _) = ride.pose(None, true, 0.0);
        let (there, _, _) = on_track(ride.track_m(), ride.lateral_m, ride.heading);
        assert!(at.distance(there) < 0.5, "{at} {there}");
        // Paused, the legs stop.
        ride.place(None, 120.0, 0.0, 1.0 / 60.0);
        assert_eq!(ride.cadence_rpm, 0.0);
    }

    #[test]
    fn from_the_track_onto_the_road_the_legs_go_on() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let mut track = RideSession::start(Rider::default(), Some(70.0), None, 0.0);
        track.motion.speed_mps = 9.0;
        track.motion.distance_m = 1020.0;
        track.motion.elapsed_s = 140.0;
        track.keyboard_power_w = 180.0;
        track.cadence_rpm = 88.0;
        track.stand = 0.0;
        let road = RideSession::onto(&track, Some(70.0), &route, 0.0);
        assert_eq!(road.motion.speed_mps, 9.0);
        assert_eq!(road.keyboard_power_w, 180.0);
        assert_eq!(road.cadence_rpm, 88.0);
        assert_eq!(road.stand, 0.0);
        // The ride on the road starts there: its distance, its time, the
        // road's rolling.
        assert_eq!(road.motion.distance_m, 0.0);
        assert_eq!(road.motion.elapsed_s, 0.0);
        assert_eq!(road.rider.crr, Rider::default().crr);
        assert_eq!(road.rider.mass_kg, 70.0 + BIKE_KG);
    }

    #[test]
    fn riders_who_start_a_route_together_start_side_by_side() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let (low, high) = route::lines(&route, 100.0);
        let lines: Vec<f32> = (0..6).map(|n| start_beside(&route, 100.0, n)).collect();
        // Alone, where a ride starts: at the right edge.
        assert_eq!(lines[0], high);
        assert_eq!(
            RideSession::start(Rider::default(), None, Some(&route), 0.1).lateral_m,
            high
        );
        // The others to the left, never off the road, and round again.
        assert!(lines[1] < lines[0] && lines[2] < lines[1]);
        assert!(lines.iter().all(|l| (low..=high).contains(l)));
        assert_eq!(lines[4], lines[0]);
    }

    fn hold(steer: f32, speed: f32, seconds: f32, from: (f32, f32)) -> (f32, f32) {
        let dt = 1.0 / 60.0;
        let mut state = from;
        for _ in 0..(seconds / dt) as u32 {
            state = steer_line(state.0, state.1, steer, speed, dt);
        }
        state
    }

    #[test]
    fn pulling_turns_then_moves() {
        // Full pull for a second at 36 km/h: a smooth turn, then about a
        // metre and a half up the track.
        let (line, heading) = hold(1.0, 10.0, 1.0, (RIDING_LINE_M, 0.0));
        assert!(heading > 0.9 * MAX_HEADING && heading <= MAX_HEADING);
        assert!((1.0..2.5).contains(&(line - RIDING_LINE_M)), "{line}");
        // Released, the bike straightens within a second.
        let (_, heading) = hold(0.0, 10.0, 1.0, (line, heading));
        assert!(heading.abs() < 0.03 * MAX_HEADING);
    }

    #[test]
    fn riders_start_side_by_side() {
        assert_eq!(start_line(0), RIDING_LINE_M);
        let lines: Vec<f32> = (0..5).map(start_line).collect();
        for pair in lines.windows(2) {
            assert!(pair[1] - pair[0] > 0.8, "{lines:?}");
        }
        let top = velodrome::WIDTH_M - LATERAL_MARGIN;
        assert!(lines.iter().all(|line| (LATERAL_MIN..=top).contains(line)));
        // Where a line leads on the track is where the rider is put.
        let (low, _, _) = on_track(0.0, lines[0], 0.0);
        let (high, _, _) = on_track(0.0, lines[1], 0.0);
        assert!((low.distance(high) - 0.9).abs() < 0.05);
    }

    #[test]
    fn the_camera_stays_over_the_road() {
        // The made-up road runs east along z = 40, from x = 10 to x = 106,
        // climbing 12 %; it is not a loop.
        let route = crate::route::tests::made_up();
        let point = road_point(&route, 50.0, 1.0, 2.0);
        assert!((point.x - 60.0).abs() < 1e-3 && (point.z - 41.0).abs() < 1e-3);
        assert!((point.y - (60.0 * 0.12 + 2.0)).abs() < 1e-3, "{point}");
        // Behind a rider who has just started, and past the end.
        assert!((road_point(&route, -5.0, 0.0, 0.0).x - 5.0).abs() < 1e-3);
        assert!((road_point(&route, 100.0, 0.0, 0.0).x - 110.0).abs() < 1e-3);
        // A rider at the edge of the road is followed from nearer its middle.
        let edge = route::START_LINE_M - rustine_world::ROAD_HALF_WIDTH;
        assert!(edge > CAMERA_ACROSS_M && CAMERA_ACROSS_M < rustine_world::ROAD_HALF_WIDTH);
    }

    #[test]
    fn no_speed_no_sideways() {
        let (line, _) = hold(1.0, 0.0, 2.0, (RIDING_LINE_M, 0.0));
        assert_eq!(line, RIDING_LINE_M);
    }

    #[test]
    fn edges_hold_and_straighten() {
        let (line, heading) = hold(-1.0, 12.0, 5.0, (RIDING_LINE_M, 0.0));
        assert_eq!(line, LATERAL_MIN);
        assert!(heading.abs() < 0.05 * MAX_HEADING, "{heading}");
        let top = velodrome::WIDTH_M - LATERAL_MARGIN;
        let (line, _) = hold(1.0, 12.0, 10.0, (RIDING_LINE_M, 0.0));
        assert_eq!(line, top);
    }
}
