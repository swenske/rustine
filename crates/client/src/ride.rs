//! The ride: power in, speed out, the rider moving round the velodrome.
//!
//! Power comes from the trainer when one is connected. Without one, the
//! arrow keys set it (or it is simulated in demo mode). Outside a ride the
//! rider keeps circling at an easy pace, as a backdrop for the menus.
//! What the trainer's resistance does is `trainer.rs`'s.

use std::f32::consts::TAU;

use bevy::prelude::*;
use rustine_net::ride::RiderState;
use rustine_sim::{Motion, Rider};
use rustine_world::Surface;

use crate::config::Config;
use crate::devices::Devices;
use crate::rider::{self, Rig};
use crate::route::{self, Course};
use crate::velodrome::{self, LAP_M, RIDING_LINE_M};
use crate::{Args, Screen};

/// Largest angle between the bike and the track while changing line,
/// paddle fully pulled.
const MAX_HEADING: f32 = 10.0 * std::f32::consts::PI / 180.0;
/// How quickly the bike turns towards the wanted angle, 1/s.
const HEADING_RATE: f32 = 4.0;
/// Closest to the inner edge (just above the measurement line).
const LATERAL_MIN: f32 = 0.35;
/// Room left below the outer wall.
const LATERAL_MARGIN: f32 = 0.6;

/// Changing line the way a bike does: the input turns the bike a few
/// degrees up or down the track, and that angle, at the current speed,
/// carries it sideways. Returns the new line (metres from the inner edge)
/// and heading (radians, positive up the banking). `steer` is -1 (down)
/// to 1 (up).
fn steer_line(lateral_m: f32, heading: f32, steer: f32, speed_mps: f32, dt: f32) -> (f32, f32) {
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
    Keyboard,
    Simulated,
}

#[derive(Resource)]
pub struct RideSession {
    pub motion: Motion,
    pub rider: Rider,
    pub power_w: f32,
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
    /// What the road is made of under the wheels.
    pub surface: Surface,
    /// Cadence the legs are drawn at: follows the real one smoothly, and
    /// gets the legs going as soon as power arrives.
    leg_cadence_rpm: f32,
    crank_angle: f32,
    wheel_angle: f32,
    /// Distance driving the rider's position (the menu backdrop keeps its
    /// own, so a ride always starts on the line).
    backdrop_m: f64,
    /// On a road that is not a loop, the distance ridden when the rider
    /// last went back to its start (see [`end_of_road`]).
    pass_from_m: f64,
    /// Seconds since the rider went back to the start of the road, while
    /// the picture comes back.
    back_since_s: Option<f32>,
    /// How dark the picture is, from 0 to 1: at the end of a road that is
    /// not a loop, on the way back to its start.
    pub dark: f32,
}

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
            surface: Surface::Paved,
            leg_cadence_rpm: 0.0,
            crank_angle: 0.0,
            wheel_angle: 0.0,
            backdrop_m: f64::from(velodrome::finish_line_m()) - 60.0,
            pass_from_m: 0.0,
            back_since_s: None,
            dark: 0.0,
        }
    }
}

impl RideSession {
    pub fn laps(&self) -> u32 {
        (self.motion.distance_m / f64::from(LAP_M)) as u32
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

    /// What the others on the track are told.
    pub fn state(&self) -> RiderState {
        RiderState {
            distance_m: self.track_m(),
            lateral_m: self.lateral_m,
            heading: self.heading,
            speed_mps: self.motion.speed_mps,
            power_w: self.power_w,
            cadence_rpm: self.cadence_rpm,
        }
    }
}

/// Where a ride starts on the track: a little before the finish line.
fn start_m() -> f64 {
    f64::from(velodrome::finish_line_m()) - 20.0
}

/// The line a ride starts on when `already_there` riders are on the
/// track: side by side rather than in each other. Alone, the usual line.
pub fn start_line(already_there: usize) -> f32 {
    const PLACES: usize = 5;
    const APART_M: f32 = 0.9;
    RIDING_LINE_M + (already_there % PLACES) as f32 * APART_M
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
    let rotation = Transform::IDENTITY.looking_to(facing, normal).rotation;
    (position, rotation, station)
}

/// The screen a ride was started from, and goes back to.
#[derive(Resource, Clone, Copy)]
pub struct RideOrigin(pub Screen);

impl Default for RideOrigin {
    fn default() -> Self {
        Self(Screen::Menu)
    }
}

/// The player's own rider, among those on the track.
#[derive(Component)]
pub struct LocalRider;

/// The bike's share of what the physics moves, kg.
const BIKE_KG: f32 = 8.0;

/// Where the rider is, for the camera.
#[derive(Resource, Default, Clone, Copy)]
pub struct RiderPose {
    pub position: Vec3,
    pub forward: Vec3,
    pub outward: Vec3,
    /// On a road: where a camera that follows the rider stands, over the
    /// road behind, and what it looks at, on the road ahead.
    pub chase: Option<(Vec3, Vec3)>,
}

/// How far behind its rider the camera follows on a road, metres.
const CAMERA_BEHIND_M: f64 = 8.5;
/// How far up the road it looks.
const CAMERA_AHEAD_M: f64 = 7.0;
/// How high it stands over the road.
const CAMERA_UP_M: f32 = 4.4;
/// How far from the middle of the road it may stand: it follows a rider
/// who keeps to the edge without going there itself, where the houses
/// are.
const CAMERA_ACROSS_M: f32 = 1.2;

/// Over how many metres before the end of a road that is not a loop the
/// picture goes dark, and how many seconds it takes to come back at its
/// start.
const DARKENS_OVER_M: f64 = 25.0;
const LIGHTENS_IN_S: f32 = 1.5;

/// The end of a road that is not a loop, `left` metres ahead (none on a
/// loop, or on the track): the picture darkens on the way there, and the
/// rider goes back to the road's start when it is black, the picture
/// coming back there. How dark it is, whether the rider goes back now,
/// and the seconds since the last time.
fn end_of_road(left: Option<f64>, back_since_s: Option<f32>, dt: f32) -> (f32, bool, Option<f32>) {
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
fn road_point(route: &rustine_world::Route, distance: f64, across: f32, up: f32) -> Vec3 {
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

pub struct RidePlugin;

impl Plugin for RidePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RideSession>()
            .init_resource::<RiderPose>()
            .init_resource::<RideOrigin>()
            .add_systems(OnEnter(Screen::Ride), start_ride.after(route::enter))
            .add_systems(Update, (advance, place_rider, rider::animate).chain())
            .add_systems(Update, leave_ride.run_if(in_state(Screen::Ride)));
    }
}

pub fn start_ride(
    mut session: ResMut<RideSession>,
    config: Res<Config>,
    course: Res<Course>,
    args: Res<Args>,
) {
    let mut rider = session.rider;
    if let Some(weight) = config.weight_kg {
        rider.mass_kg = weight + BIKE_KG;
    }
    // A road is rougher than the boards of a velodrome, and one waits at
    // its edge.
    let on_road = course.route.is_some();
    if on_road {
        rider.crr = Rider::default().crr;
    } else {
        rider.crr = RideSession::default().rider.crr;
    }
    *session = RideSession {
        // At the right edge of what the road is there: asphalt, or a path.
        lateral_m: match &course.route {
            Some(route) => route::lines(route, args.at * 1000.0).1,
            None => RIDING_LINE_M,
        },
        rider,
        // A ride starts stopped: a foot on the ground.
        stand: 1.0,
        motion: Motion {
            // On the track, a little before the finish line (see
            // `start_m`); on a road, where the command line says.
            distance_m: if on_road { args.at * 1000.0 } else { 0.0 },
            ..Motion::default()
        },
        ..RideSession::default()
    };
}

pub fn advance(
    time: Res<Time>,
    real: Res<Time<Real>>,
    screen: Res<State<Screen>>,
    args: Res<Args>,
    devices: Res<Devices>,
    keys: Res<ButtonInput<KeyCode>>,
    course: Res<Course>,
    mut session: ResMut<RideSession>,
) {
    let dt = time.delta_secs().min(0.1);
    let now = real.elapsed_secs_f64();
    if *screen.get() != Screen::Ride {
        // Menu backdrop: an easy spin round the track.
        let speed = 8.5;
        session.backdrop_m += f64::from(speed * dt);
        session.cadence_rpm = 82.0;
        session.motion.speed_mps = speed;
    } else {
        let t = session.motion.elapsed_s as f32;
        let trainer_power = devices.power_w(now).filter(|_| !args.simulate_power);
        let simulate = args.demo || args.simulate_power;
        // Up and Down set the power: the keyboard's, or the simulated one's.
        let by = 10.0
            * (f32::from(u8::from(keys.just_pressed(KeyCode::ArrowUp)))
                - f32::from(u8::from(keys.just_pressed(KeyCode::ArrowDown))));
        if by != 0.0 && simulate && trainer_power.is_none() {
            let base = args.demo_power;
            session.demo_shift_w = (session.demo_shift_w + by).clamp(-base.max(0.0), 1500.0 - base);
        } else if by != 0.0 {
            session.keyboard_power_w = (session.keyboard_power_w + by).clamp(0.0, 1500.0);
        }
        let (power, cadence, source) = match (trainer_power, simulate) {
            (Some(p), _) => (
                p,
                devices.cadence_rpm(now).unwrap_or(0.0),
                PowerSource::Trainer,
            ),
            (None, true) => {
                let p = args.demo_power
                    + session.demo_shift_w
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
                let p = session.keyboard_power_w;
                (p, if p > 0.0 { 85.0 } else { 0.0 }, PowerSource::Keyboard)
            }
        };
        session.power_w = power;
        session.cadence_rpm = cadence;
        session.source = source;
        session.heart_rate = devices.heart_rate(now);
        // Paddles: pushed in, they brake (so does Space); pulled out, they
        // move the rider's line: left paddle (or the Left key) down towards
        // the inside, right paddle (or Right) up the banking, faster the
        // further they are pulled.
        let paddles = devices.paddles();
        let mut brake = paddles.push;
        if keys.pressed(KeyCode::Space) {
            brake = 1.0;
        }
        session.brake = brake;
        let mut rider = session.rider;
        // The slope of the road under the wheels, and what the road is
        // made of: stones and earth roll less well than asphalt. A
        // velodrome is level, and its boards roll best.
        let at = session.road_m();
        let (grade, surface) = match &course.route {
            Some(route) => (route.along(at).grade, route.surface(at)),
            None => (0.0, Surface::Paved),
        };
        if course.route.is_some() {
            rider.crr = surface.rolling();
        }
        session.grade = grade;
        session.surface = surface;
        session.motion.step_braking(&rider, power, grade, brake, dt);
        // The end of a road that is not a loop: back to its start, in the
        // dark. What was ridden still counts.
        let left = course
            .route
            .as_ref()
            .filter(|route| !route.closed)
            .map(|route| f64::from(route.length) - session.road_m());
        let back;
        (session.dark, back, session.back_since_s) = end_of_road(left, session.back_since_s, dt);
        if back {
            session.pass_from_m = session.motion.distance_m;
        }

        let mut steer = paddles.right_pull - paddles.left_pull;
        if keys.pressed(KeyCode::ArrowRight) {
            steer += 1.0;
        }
        if keys.pressed(KeyCode::ArrowLeft) {
            steer -= 1.0;
        }
        let speed = session.motion.speed_mps;
        (session.lateral_m, session.heading) =
            steer_line(session.lateral_m, session.heading, steer, speed, dt);
        if let Some(route) = &course.route {
            // A road is narrower than the velodrome, and a path narrower
            // than a road.
            let (low, high) = route::lines(route, session.road_m());
            session.lateral_m = session.lateral_m.clamp(low, high);
        }
    }
    // Legs: the real cadence when there is one; while the trainer has not
    // sent one yet, a plausible one as soon as the rider pushes.
    let wanted = if session.cadence_rpm > 0.0 {
        session.cadence_rpm
    } else if session.power_w > 15.0 {
        80.0
    } else {
        0.0
    };
    let k = 1.0 - (-4.0 * dt).exp();
    session.leg_cadence_rpm += (wanted - session.leg_cadence_rpm) * k;
    let cadence = session.leg_cadence_rpm;
    let speed = session.motion.speed_mps;
    // All but stopped, a foot goes to the ground; never in the menus,
    // where the rider is a backdrop.
    let stopped = *screen.get() == Screen::Ride && speed < rider::STANDS_BELOW_MPS;
    session.stand = rider::ease_stand(session.stand, stopped, dt);
    session.crank_angle = (session.crank_angle + cadence / 60.0 * TAU * dt) % TAU;
    session.wheel_angle = (session.wheel_angle - speed / rider::WHEEL_RADIUS * dt) % TAU;
}

pub(crate) fn place_rider(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    session: Res<RideSession>,
    course: Res<Course>,
    mut pose: ResMut<RiderPose>,
    mut rider: Query<(&mut Transform, &mut Rig), With<LocalRider>>,
) {
    if let Some(route) = course
        .route
        .as_ref()
        .filter(|_| *screen.get() == Screen::Ride)
    {
        // On a road: along its middle line, so far to its right, tilted
        // with its slope.
        let here = route.along(session.road_m());
        let forward = Vec3::new(here.forward[0], 0.0, here.forward[1]);
        let right = Vec3::new(-forward.z, 0.0, forward.x);
        let across = session.lateral_m - rustine_world::ROAD_HALF_WIDTH;
        let position =
            Vec3::new(here.position[0], here.position[1] + 0.06, here.position[2]) + right * across;
        let uphill = Vec3::new(forward.x, here.grade, forward.z).normalize_or(forward);
        let facing = uphill * session.heading.cos() + right * session.heading.sin();
        if let Ok((mut t, mut rig)) = rider.single_mut() {
            t.translation = position;
            let rotation = Transform::IDENTITY.looking_to(facing, Vec3::Y).rotation;
            t.rotation = rider::leaning(rotation, session.stand);
            rig.crank_angle = session.crank_angle;
            rig.wheel_angle = session.wheel_angle;
            rig.stand = session.stand;
            rig.braking = session.brake > 0.05;
        }
        // The camera follows over the road itself and looks up it: it
        // turns as the road does, and never stands in a house.
        let at = session.road_m();
        let eye = road_point(
            route,
            at - CAMERA_BEHIND_M,
            across.clamp(-CAMERA_ACROSS_M, CAMERA_ACROSS_M),
            CAMERA_UP_M,
        );
        let look = road_point(route, at + CAMERA_AHEAD_M, across, 1.6);
        *pose = RiderPose {
            position,
            forward,
            outward: right,
            chase: Some((eye, look)),
        };
        return;
    }
    let (distance, line, heading) = if *screen.get() == Screen::Ride {
        (session.track_m(), session.lateral_m, session.heading)
    } else {
        (session.backdrop_m, RIDING_LINE_M, 0.0)
    };
    // A slight weave, so the rider does not look glued to a rail.
    let weave = 0.08 * (time.elapsed_secs() * 0.7).sin();
    let (position, rotation, station) = on_track(distance, line + weave, heading);
    if let Ok((mut t, mut rig)) = rider.single_mut() {
        t.translation = position;
        t.rotation = rider::leaning(rotation, session.stand);
        rig.crank_angle = session.crank_angle;
        rig.wheel_angle = session.wheel_angle;
        rig.stand = session.stand;
        rig.braking = session.brake > 0.05;
    }
    *pose = RiderPose {
        position,
        forward: station.forward,
        outward: station.outward,
        chase: None,
    };
}

fn leave_ride(
    keys: Res<ButtonInput<KeyCode>>,
    args: Res<Args>,
    origin: Res<RideOrigin>,
    mut next: ResMut<NextState<Screen>>,
    mut exit: MessageWriter<AppExit>,
) {
    if keys.just_pressed(KeyCode::Escape) {
        // A demo that went straight to the ride has nowhere to go back to.
        if args.demo && origin.0 != Screen::Routes {
            exit.write(AppExit::Success);
        } else {
            next.set(origin.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let route = rustine_game::route::tests::made_up();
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
