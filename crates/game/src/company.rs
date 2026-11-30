//! Company on a route's road, for the rider alone: pacers and ghosts.
//!
//! A pacer is a rider the game makes up, riding at a steady power a kilo
//! of its weight (one of [`PACERS`], chosen beside the route): those
//! chosen wait on the start line a few metres ahead of the rider, the
//! fastest in front, set off as soon as the rider does and go round the
//! route for as long as the ride lasts (a road with ends from its end
//! back to its start, as the rider does), easing off down the hills as
//! riders do. One that comes up behind a slower one, or the rider on its
//! line, goes by on their left (on their right where the road has no room
//! left); the rider goes round them as round anybody (`crate::passing`).
//!
//! A ghost is a lap of the route's board as it went
//! (`rustine_net::routes::Ghost`, which the server gives): it starts each
//! of the rider's laps with them, on the line, and is where its rider was
//! as many seconds into their lap; its lap done, it is gone until the
//! rider's next. The ghosts chosen are asked for on a thread of their own
//! as the ride starts ([`Company::fetch`]), and ride from when they come.
//!
//! Neither is anybody: nothing of them goes to the server nor to those
//! who ride the route together, and the ride kept is the rider's alone.
//! They show as the others do (`presence.rs`): drawn on the road, in the
//! HUD's list, on its map and its profile, minded by the cars.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use rustine_net::ride::route_room;
use rustine_net::routes::Ghost;
use rustine_sim::{Motion, Rider};
use rustine_world::Route;
use tracing::{info, warn};

use crate::api::{Client, normalize_server};
use crate::config::GhostPick;
use crate::i18n::{number, t};
use crate::passing::{self, Near};
use crate::presence::{Course, Other, Placed, short};
use crate::ride::{self, BIKE_KG, RideSession};
use crate::rider::Colors;
use crate::route;
use crate::tr;

/// The pacers there are, their power a kilo in tenths of a watt.
pub const PACERS: [u8; 6] = [15, 20, 25, 30, 35, 40];
/// What a pacer weighs, kilograms, its bike left out.
const PACER_KG: f32 = 75.0;
/// How far apart the pacers wait on the start line, metres.
const SPACED_M: f64 = 3.5;
/// A pacer's line: left of where the rider starts, metres; and how much
/// further left it goes by a slower one.
const LINE_IN_M: f32 = 0.8;
const PASSING_M: f32 = 0.9;
/// How quickly a pacer moves across the road, metres a second.
const ACROSS_MPS: f32 = 0.6;
/// A pacer goes by a slower one from this far behind it until this far
/// ahead of it, metres.
const PASS_FROM_M: f32 = 6.0;
const PASSED_M: f32 = 2.5;
/// A ghost's line: left of where the rider starts, metres.
const GHOST_IN_M: f32 = 0.45;
/// The legs of the company turn at this cadence, riding.
const CADENCE_RPM: f32 = 86.0;
/// The numbers the company goes by, for what draws it: a pacer's is its
/// tenths of a watt a kilo, a ghost's this and up.
const GHOST_IDS: u64 = 1000;
/// The jerseys of the pacers, from the slowest: green to red.
const JERSEYS: [u32; 6] = [0x3a9d6a, 0x2a9d8f, 0x2f6fb5, 0x7a3fa0, 0xf08a24, 0xd94f3d];

/// A rider the game makes up, at a steady power a kilo.
#[derive(Debug, Clone)]
struct Pacer {
    tenths: u8,
    /// Its distance along the road from its start, metres (laps of a loop
    /// add up), and its speed.
    motion: Motion,
    lateral_m: f32,
    heading: f32,
    lean: f32,
}

impl Pacer {
    /// The power it rides at on `grade`: all of it from 1 % down, a third
    /// on a descent of 8 % or more.
    fn power_w(&self, grade: f32) -> f32 {
        let steady = f32::from(self.tenths) / 10.0 * PACER_KG;
        steady * (1.0 + (grade + 0.01) * 9.5).clamp(0.33, 1.0)
    }
}

/// A ghost that rides: its lap, and its name.
#[derive(Debug, Clone)]
struct Riding {
    ghost: Ghost,
    name: String,
    colors: Colors,
}

/// One of the company, for what draws it.
#[derive(Debug, Clone)]
pub struct Member {
    pub id: u64,
    /// Its name, as shown over it and in the HUD.
    pub name: String,
    pub country: Option<String>,
    pub colors: Colors,
    /// A ghost, drawn as one.
    pub ghost: bool,
}

/// The pacers and ghosts on a route, for this ride.
pub struct Company {
    course: Course,
    pacers: Vec<Pacer>,
    ghosts: Vec<Riding>,
    /// Where the rider was when the ride started: it has set off once it
    /// has gone further.
    from_m: f64,
    off: bool,
    /// The rider's lap: its number (laps of a loop, passes of a road with
    /// ends), when it began on the ride's clock, seconds, and its line,
    /// metres along the road.
    lap: (u32, f64, f64),
    /// Where the end of a road last sent the rider back from.
    pass_from_m: f64,
    /// The ghosts on their way from the server.
    coming: Option<Receiver<Ghost>>,
}

impl Company {
    /// The company of a ride of `route` starting as `session` does: the
    /// pacers of `pacers` (tenths of a watt a kilo, as [`PACERS`]) on the
    /// start line.
    pub fn new(route: &Route, pacers: &[u8], session: &RideSession) -> Self {
        let from_m = session.road_m();
        let mut chosen: Vec<u8> = PACERS
            .iter()
            .copied()
            .filter(|tenths| pacers.contains(tenths))
            .collect();
        chosen.sort_unstable();
        let pacers = chosen
            .iter()
            .enumerate()
            .map(|(k, &tenths)| {
                let d = from_m + SPACED_M * (k + 1) as f64;
                Pacer {
                    tenths,
                    motion: Motion {
                        distance_m: d,
                        ..Motion::default()
                    },
                    lateral_m: line_of(route, d),
                    heading: 0.0,
                    lean: 0.0,
                }
            })
            .collect();
        Self {
            course: Course::of(Some(route)),
            pacers,
            ghosts: Vec::new(),
            from_m,
            off: false,
            lap: (0, 0.0, 0.0),
            pass_from_m: session.pass_from_m,
            coming: None,
        }
    }

    /// Whether there is anybody in it, or on the way.
    pub fn is_empty(&self) -> bool {
        self.pacers.is_empty() && self.ghosts.is_empty() && self.coming.is_none()
    }

    /// Asks `server` for the ghosts `picks` names on `route`, on a thread
    /// of its own: each rides from when it comes.
    pub fn fetch(&mut self, server: &str, token: String, route: &Route, picks: &[GhostPick]) {
        let room = route_room(&route.name, route.length);
        let picks: Vec<GhostPick> = picks
            .iter()
            .filter(|pick| pick.room == room)
            .cloned()
            .collect();
        if picks.is_empty() {
            return;
        }
        let server = normalize_server(server);
        let (sender, coming) = mpsc::channel();
        std::thread::spawn(move || {
            let client = Client::new(&server);
            for pick in picks {
                match client.ghost(&token, &pick.room, &pick.rider, pick.recent) {
                    Ok(ghost) => {
                        if sender.send(ghost).is_err() {
                            return;
                        }
                    }
                    Err(e) => warn!("a ghost not had ({})", e.message()),
                }
            }
        });
        self.coming = Some(coming);
    }

    /// A ghost to ride with.
    pub fn add_ghost(&mut self, ghost: Ghost) {
        if ghost.trace_dm.len() < 2 {
            return;
        }
        info!(
            rider = %ghost.rider.username,
            time_s = ghost.time_s,
            "a ghost rides"
        );
        let name = tr!("company.ghost", name = short(&ghost.rider.display_name));
        let colors = Colors::from(&ghost.appearance);
        self.ghosts.push(Riding {
            ghost,
            name,
            colors,
        });
    }

    /// A frame of `dt` seconds later, the rider where `session` says on
    /// `route`.
    pub fn step(&mut self, session: &RideSession, route: &Route, dt: f32) {
        let mut came = Vec::new();
        if let Some(coming) = &self.coming {
            loop {
                match coming.try_recv() {
                    Ok(ghost) => came.push(ghost),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.coming = None;
                        break;
                    }
                }
            }
        }
        for ghost in came {
            self.add_ghost(ghost);
        }
        // The rider's lap: a ghost starts each with them.
        let length = f64::from(route.length);
        let lap = if route.closed {
            (session.road_m().max(0.0) / length.max(1.0)).floor() as u32
        } else if session.pass_from_m != self.pass_from_m {
            self.pass_from_m = session.pass_from_m;
            self.lap.0 + 1
        } else {
            self.lap.0
        };
        if lap != self.lap.0 {
            let line = if route.closed {
                f64::from(lap) * length
            } else {
                0.0
            };
            self.lap = (lap, session.motion.elapsed_s, line);
        }
        if !self.off {
            self.off = (session.road_m() - self.from_m).abs() > 0.5
                || session.motion.speed_mps > 0.5
                || self.pass_from_m != session.pass_from_m;
        }
        let dt = dt.min(0.25);
        let rider = (
            session.road_m(),
            session.motion.speed_mps,
            session.lateral_m,
        );
        self.ride_pacers(route, Some(rider), dt);
    }

    /// The pacers' step; `rider` where the rider is, how fast it goes and
    /// its line, to be gone by as the others are.
    fn ride_pacers(&mut self, route: &Route, rider: Option<(f64, f32, f32)>, dt: f32) {
        let length = f64::from(route.length);
        // Where each was a moment ago, how fast and on which line: who
        // goes by whom.
        let before: Vec<(f64, f32, f32)> = self
            .pacers
            .iter()
            .map(|p| (p.motion.distance_m, p.motion.speed_mps, p.lateral_m))
            .chain(rider)
            .collect();
        for (k, pacer) in self.pacers.iter_mut().enumerate() {
            let d = pacer.motion.distance_m;
            let here = route.along(d);
            let body = Rider {
                mass_kg: PACER_KG + BIKE_KG,
                crr: route.surface(d).rolling(),
                ..Rider::default()
            };
            let power = if self.off {
                pacer.power_w(here.grade)
            } else {
                0.0
            };
            pacer.motion.step(&body, power, here.grade, dt);
            if !route.closed && pacer.motion.distance_m >= length {
                // Back to its start, as the rider.
                pacer.motion.distance_m -= length;
            }
            // Its line, or the one left of those it goes by, slower and
            // on its line (right of them where the road has no room).
            let (low, high) = route::lines(route, d);
            let line = line_of(route, d);
            let caught = before
                .iter()
                .enumerate()
                .filter(|(j, (theirs, speed, theirs_line))| {
                    let gap = self.course.gap_m(*theirs, d);
                    *j != k
                        && *speed < pacer.motion.speed_mps
                        && (-PASSED_M..PASS_FROM_M).contains(&gap)
                        && (theirs_line - line).abs() < passing::ROOM_M
                })
                .map(|(_, (_, _, theirs_line))| *theirs_line);
            let wanted = match (caught.clone().reduce(f32::min), caught.reduce(f32::max)) {
                (Some(leftmost), Some(rightmost)) => {
                    if leftmost - PASSING_M >= low {
                        leftmost - PASSING_M
                    } else if rightmost + PASSING_M <= high {
                        rightmost + PASSING_M
                    } else {
                        low
                    }
                }
                _ => line,
            };
            let step = (wanted - pacer.lateral_m).clamp(-ACROSS_MPS * dt, ACROSS_MPS * dt);
            pacer.lateral_m += step;
            let speed = pacer.motion.speed_mps.max(1.0);
            pacer.heading = (step / dt.max(1e-3) / speed).clamp(-0.2, 0.2);
            let wanted = ride::lean_into(route, pacer.motion.distance_m, pacer.motion.speed_mps);
            pacer.lean = ride::ease_lean(pacer.lean, wanted, dt);
        }
    }

    /// Where a ghost is now, metres along the road, and its speed: none
    /// once its lap is done.
    fn ghost_at(&self, riding: &Riding, elapsed_s: f64) -> Option<(f64, f32)> {
        let t = (elapsed_s - self.lap.1).max(0.0);
        let (from, done) = trace_at(&riding.ghost.trace_dm, t)?;
        Some((self.lap.2 + from, done))
    }

    /// Who is in it, for what draws it.
    pub fn members(&self) -> Vec<Member> {
        let pacers = self.pacers.iter().map(|pacer| Member {
            id: u64::from(pacer.tenths),
            name: pacer_name(pacer.tenths),
            country: Some(crate::listenbourg::FLAG.to_string()),
            colors: pacer_colors(pacer.tenths),
            ghost: false,
        });
        let ghosts = self.ghosts.iter().enumerate().map(|(k, riding)| Member {
            id: GHOST_IDS + k as u64,
            name: riding.name.clone(),
            country: riding
                .ghost
                .rider
                .country
                .clone()
                .filter(|c| rustine_net::countries::is_country(c)),
            colors: riding.colors.clone(),
            ghost: true,
        });
        pacers.chain(ghosts).collect()
    }

    /// Where each is on `route`'s road; ghosts done with their lap are
    /// not there.
    fn on_road(&self, route: &Route, elapsed_s: f64) -> Vec<Spot> {
        let pacers = self.pacers.iter().map(|p| Spot {
            id: u64::from(p.tenths),
            d: p.motion.distance_m,
            lateral_m: p.lateral_m,
            heading: p.heading,
            lean: p.lean,
            speed_mps: p.motion.speed_mps,
        });
        let ghosts = self.ghosts.iter().enumerate().filter_map(|(k, riding)| {
            let (d, speed_mps) = self.ghost_at(riding, elapsed_s)?;
            Some(Spot {
                id: GHOST_IDS + k as u64,
                d,
                lateral_m: ghost_line(route, d),
                heading: 0.0,
                lean: ride::lean_into(route, d, speed_mps),
                speed_mps,
            })
        });
        pacers.chain(ghosts).collect()
    }

    /// Where each is to be drawn now on `route`, the rider's ride at
    /// `session`.
    pub fn place(&self, session: &RideSession, route: &Route) -> Vec<Placed> {
        self.on_road(route, session.motion.elapsed_s)
            .into_iter()
            .map(|spot| {
                let (position, rotation, _, _) =
                    ride::on_road(route, spot.d, spot.lateral_m, spot.heading);
                Placed {
                    id: spot.id,
                    position,
                    rotation: ride::leaned(rotation, spot.lean),
                    speed_mps: spot.speed_mps,
                    cadence_rpm: if spot.speed_mps > 1.0 {
                        CADENCE_RPM
                    } else {
                        0.0
                    },
                    emote: None,
                }
            })
            .collect()
    }

    /// Who is in it, for the HUD's list: how far ahead of the rider or
    /// behind.
    pub fn others(&self, session: &RideSession, route: &Route) -> Vec<Other> {
        let mine = session.road_m();
        let members = self.members();
        self.on_road(route, session.motion.elapsed_s)
            .into_iter()
            .filter_map(|spot| {
                let member = members.iter().find(|m| m.id == spot.id)?;
                Some(Other {
                    name: member.name.clone(),
                    country: member.country.clone(),
                    gap_m: self.course.gap_m(spot.d, mine),
                    speed_kmh: spot.speed_mps * 3.6,
                    ghost: member.ghost,
                    virtual_rider: false,
                    emote: None,
                })
            })
            .collect()
    }

    /// The pacers as the rider goes round them (`crate::passing`): how
    /// far ahead or behind, their line, their speed. The ghosts are seen
    /// through, and ridden through.
    pub fn near(&self, session: &RideSession) -> Vec<Near> {
        let mine = session.road_m();
        self.pacers
            .iter()
            .map(|p| Near {
                gap_m: self.course.gap_m(p.motion.distance_m, mine),
                lateral_m: p.lateral_m,
                speed_mps: p.motion.speed_mps,
            })
            .collect()
    }

    /// Who is in it, as the cars see them: how far along the road, the
    /// line, the speed.
    pub fn on_the_road(&self, session: &RideSession, route: &Route) -> Vec<(f64, f32, f32)> {
        self.on_road(route, session.motion.elapsed_s)
            .into_iter()
            .map(|spot| (spot.d, spot.lateral_m, spot.speed_mps))
            .collect()
    }
}

/// Where one of the company is on the road: how far along, its line, its
/// heading and lean, its speed.
#[derive(Debug, Clone, Copy)]
struct Spot {
    id: u64,
    d: f64,
    lateral_m: f32,
    heading: f32,
    lean: f32,
    speed_mps: f32,
}

/// A pacer's line `d` metres along the road.
fn line_of(route: &Route, d: f64) -> f32 {
    let (low, high) = route::lines(route, d);
    (high - LINE_IN_M).max(low)
}

/// A ghost's line `d` metres along the road.
fn ghost_line(route: &Route, d: f64) -> f32 {
    let (low, high) = route::lines(route, d);
    (high - GHOST_IN_M).max(low)
}

/// Where a lap's trace (decimetres at each second) is `t` seconds into
/// it, metres, and how fast it goes there: none once it is done.
fn trace_at(trace: &[u32], t: f64) -> Option<(f64, f32)> {
    let k = t.floor() as usize;
    let (a, b) = (*trace.get(k)?, *trace.get(k + 1)?);
    let share = t - k as f64;
    let dm = f64::from(a) + (f64::from(b) - f64::from(a)) * share;
    Some((dm / 10.0, b.saturating_sub(a) as f32 / 10.0))
}

/// The pacers' names, in the order of [`PACERS`]: riders of Listenbourg,
/// named to make a cyclist smile in each language (the slowest rides in
/// the autobus, the fastest has the most watts).
const NAMES: [&str; 6] = [
    "company.names.p15",
    "company.names.p20",
    "company.names.p25",
    "company.names.p30",
    "company.names.p35",
    "company.names.p40",
];

/// A pacer's name, and its power a kilo.
pub fn pacer_name(tenths: u8) -> String {
    let k = PACERS.iter().position(|t| *t == tenths).unwrap_or(0);
    tr!(
        "company.pacer",
        name = t(NAMES[k]),
        wkg = number(f64::from(tenths) / 10.0, 1)
    )
}

/// A pacer's colours: its jersey says how fast it rides.
pub fn pacer_colors(tenths: u8) -> Colors {
    let k = PACERS.iter().position(|t| *t == tenths).unwrap_or(0);
    let jersey = crate::geometry::rgb(JERSEYS[k]);
    Colors {
        jersey,
        sleeves: jersey,
        jersey2: crate::geometry::rgb(0xf4f2ec),
        pattern: rustine_net::appearance::Pattern::Band,
        helmet: jersey,
        ..crate::life::rider_colors(900 + u32::from(tenths))
    }
}

/// The ghost of `trace` at `t` seconds, for tests and `--preview`.
#[cfg(any(test, debug_assertions))]
pub fn made_up_ghost(name: &str, time_s: u32, length_m: f32) -> Ghost {
    use rustine_net::social::Rider as Who;
    let per_s = f64::from(length_m) * 10.0 / f64::from(time_s.max(1));
    Ghost {
        rider: Who {
            username: name.to_lowercase(),
            display_name: name.to_string(),
            country: Some("FR".to_string()),
        },
        appearance: Default::default(),
        time_s,
        at: 0,
        trace_dm: (0..=time_s)
            .map(|k| (f64::from(k) * per_s).round() as u32)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use glam::{Quat, Vec3};

    use super::*;
    use crate::ride::Input;

    /// Which way a placed rider faces.
    fn facing(rotation: Quat) -> Vec3 {
        rotation * Vec3::NEG_Z
    }

    /// A flat loop, a circle `radius` metres across from its middle.
    fn ring(radius: f32) -> Route {
        let length = std::f32::consts::TAU * radius;
        let count = (length / 4.0).round() as usize;
        let line: Vec<String> = (0..count)
            .map(|k| {
                let a = k as f32 / count as f32 * std::f32::consts::TAU;
                format!("[{:.3},{:.3},0]", radius * a.cos(), radius * a.sin())
            })
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Anneau","closed":true,"length":{length},"climb":0,"base":0,
               "line":[{}],
               "grid":{{"x0":-1000,"z0":-1000,"cell":2000,"nx":1,"nz":1,"heights":"AAAAAAAAAAA=","cover":"AA==","detail":"AA=="}}}}"#,
            line.join(",")
        );
        Route::parse(&json).unwrap()
    }

    /// The rider, `seconds` of riding at `power` on `route`, the company
    /// along.
    fn ride(
        company: &mut Company,
        session: &mut RideSession,
        route: &Route,
        power: f32,
        seconds: u32,
    ) {
        let input = Input {
            trainer: Some((power, if power > 0.0 { 90.0 } else { 0.0 })),
            ..Input::default()
        };
        for _ in 0..seconds * 10 {
            session.step(&input, Some(route), true, 0.1);
            company.step(session, route, 0.1);
        }
    }

    #[test]
    fn pacers_wait_on_the_line_then_ride_at_their_power() {
        let route = ring(600.0);
        let mut session = RideSession::start(Rider::default(), Some(70.0), Some(&route), 0.0);
        let mut company = Company::new(&route, &[40, 15, 99], &session);
        assert_eq!(
            company.members().iter().map(|m| m.id).collect::<Vec<_>>(),
            [15, 40],
            "a pacer that does not exist is not there"
        );
        // Waiting, the fastest in front.
        ride(&mut company, &mut session, &route, 0.0, 10);
        let others = company.others(&session, &route);
        assert_eq!(others.len(), 2);
        assert!(others.iter().all(|o| o.speed_kmh == 0.0));
        let gaps: Vec<f32> = others.iter().map(|o| o.gap_m).collect();
        assert!(
            (gaps[0] - 3.5).abs() < 0.01 && (gaps[1] - 7.0).abs() < 0.01,
            "{gaps:?}"
        );
        // Off with the rider: on the flat, each at the speed its power
        // holds, 4 W/kg well ahead of 1.5.
        ride(&mut company, &mut session, &route, 200.0, 300);
        let speed = |tenths: u8| {
            let p = &company.pacers.iter().find(|p| p.tenths == tenths).unwrap();
            let body = Rider {
                mass_kg: PACER_KG + BIKE_KG,
                crr: route.surface(0.0).rolling(),
                ..Rider::default()
            };
            (
                p.motion.speed_mps,
                body.steady_speed_mps(p.power_w(0.0), 0.0, 30.0),
            )
        };
        for tenths in [15, 40] {
            let (riding, steady) = speed(tenths);
            assert!((riding - steady).abs() < 0.2, "{tenths}: {riding} {steady}");
        }
        let fast = &company.pacers[1].motion;
        let slow = &company.pacers[0].motion;
        assert!(fast.distance_m - slow.distance_m > 800.0);
        // Every one of them drawn on the road, facing along it.
        let placed = company.place(&session, &route);
        assert_eq!(placed.len(), 2);
        for (p, pacer) in placed.iter().zip(&company.pacers) {
            assert_eq!(p.id, u64::from(pacer.tenths));
            let (_, _, forward, _) = ride::on_road(&route, pacer.motion.distance_m, 0.0, 0.0);
            assert!(facing(p.rotation).dot(forward) > 0.9);
        }
    }

    #[test]
    fn a_pacer_eases_off_down_a_hill() {
        let route = ring(600.0);
        let session = RideSession::start(Rider::default(), None, Some(&route), 0.0);
        let company = Company::new(&route, &[30], &session);
        let pacer = &company.pacers[0];
        assert_eq!(pacer.power_w(0.05), 225.0);
        assert_eq!(pacer.power_w(-0.01), 225.0);
        assert!((pacer.power_w(-0.04) - 225.0 * 0.715).abs() < 0.5);
        assert!((pacer.power_w(-0.12) - 225.0 * 0.33).abs() < 0.5);
    }

    #[test]
    fn a_faster_pacer_goes_by_a_slower_one_on_its_left() {
        let route = ring(600.0);
        let session = RideSession::start(Rider::default(), None, Some(&route), 0.0);
        let mut company = Company::new(&route, &[15, 40], &session);
        company.off = true;
        // The slower one a little ahead, both riding.
        company.pacers[0].motion.distance_m = 40.0;
        company.pacers[0].motion.speed_mps = 6.0;
        company.pacers[1].motion.distance_m = 20.0;
        company.pacers[1].motion.speed_mps = 11.0;
        let line = company.pacers[1].lateral_m;
        let mut widest = 0.0f32;
        for _ in 0..200 {
            company.ride_pacers(&route, None, 0.05);
            widest = widest.max(line - company.pacers[1].lateral_m);
        }
        assert!(widest > PASSING_M * 0.8, "{widest}");
        // By, and back on its line.
        for _ in 0..200 {
            company.ride_pacers(&route, None, 0.05);
        }
        let (slow, fast) = (&company.pacers[0], &company.pacers[1]);
        assert!(fast.motion.distance_m - slow.motion.distance_m > 10.0);
        assert!((fast.lateral_m - line).abs() < 0.01);
        assert!(
            (slow.lateral_m - line).abs() < 0.01,
            "the slower kept its line"
        );
    }

    #[test]
    fn a_pacer_goes_by_the_rider_on_its_left_and_the_rider_by_a_pacer() {
        let route = ring(600.0);
        let mut session = RideSession::start(Rider::default(), None, Some(&route), 0.0);
        let mut company = Company::new(&route, &[40], &session);
        company.off = true;
        // The rider a little ahead on the pacer's line, slower.
        let line = company.pacers[0].lateral_m;
        company.pacers[0].motion.distance_m = 20.0;
        company.pacers[0].motion.speed_mps = 11.0;
        let rider = |d: f64| Some((d, 6.0, line));
        let mut widest = 0.0f32;
        let mut d = 40.0;
        for _ in 0..200 {
            company.ride_pacers(&route, rider(d), 0.05);
            d += 6.0 * 0.05;
            widest = widest.max(line - company.pacers[0].lateral_m);
        }
        assert!(widest > PASSING_M * 0.8, "{widest}");
        // The rider on its own line, out of the way: left alone.
        let mut company = Company::new(&route, &[40], &session);
        company.off = true;
        company.pacers[0].motion.distance_m = 20.0;
        company.pacers[0].motion.speed_mps = 11.0;
        for _ in 0..100 {
            company.ride_pacers(&route, Some((30.0, 6.0, line + 0.9)), 0.05);
            assert!((company.pacers[0].lateral_m - line).abs() < 1e-4);
        }
        // The rider who catches a slower pacer on its line goes by on its
        // left, nobody steering, and back.
        let mut company = Company::new(&route, &[15], &session);
        company.off = true;
        company.pacers[0].motion.distance_m = 30.0;
        company.pacers[0].motion.speed_mps = 5.0;
        session.motion.speed_mps = 10.0;
        session.lateral_m = company.pacers[0].lateral_m;
        let input = Input {
            trainer: Some((300.0, 90.0)),
            ..Input::default()
        };
        let (start, mut leftmost) = (session.lateral_m, session.lateral_m);
        for _ in 0..30 * 15 {
            let steer = session.make_way(0.0, &company.near(&session), Some(&route));
            session.step(&Input { steer, ..input }, Some(&route), true, 1.0 / 30.0);
            company.step(&session, &route, 1.0 / 30.0);
            leftmost = leftmost.min(session.lateral_m);
        }
        assert!(start - leftmost > 0.75, "{start} {leftmost}");
        assert!(session.road_m() > company.pacers[0].motion.distance_m + 10.0);
        assert!(
            (session.lateral_m - start).abs() < 0.1,
            "{}",
            session.lateral_m
        );
    }

    #[test]
    fn a_ghost_rides_each_lap_with_the_rider_as_it_went() {
        let route = ring(300.0);
        let mut session = RideSession::start(Rider::default(), None, Some(&route), 0.0);
        let mut company = Company::new(&route, &[], &session);
        assert!(company.is_empty());
        // A ghost waits for the rider to set off, as the ride's clock does.
        company.add_ghost(made_up_ghost("Tom", 200, route.length));
        ride(&mut company, &mut session, &route, 0.0, 10);
        assert_eq!(company.on_road(&route, session.motion.elapsed_s)[0].d, 0.0);
        company.ghosts.clear();
        // Set off: its clock runs, whatever the legs do after.
        session.started = true;
        // A lap in 200 s, at a steady speed.
        company.add_ghost(made_up_ghost("Léa", 200, route.length));
        assert_eq!(company.members()[0].name, "Léa · fantôme");
        ride(&mut company, &mut session, &route, 0.0, 50);
        let lap_m = f64::from(route.length);
        let at = |company: &Company, session: &RideSession| {
            company
                .on_road(&route, session.motion.elapsed_s)
                .first()
                .map(|g| g.d)
        };
        let quarter = at(&company, &session).unwrap();
        assert!((quarter - lap_m / 4.0).abs() < 1.0, "{quarter}");
        // Its lap done before the rider's, it is gone...
        ride(&mut company, &mut session, &route, 0.0, 160);
        assert_eq!(at(&company, &session), None);
        assert!(company.others(&session, &route).is_empty());
        // ...until the rider starts another, which it starts with them.
        session.motion.distance_m = lap_m + 0.2;
        ride(&mut company, &mut session, &route, 0.0, 1);
        let started = company.lap.1;
        ride(&mut company, &mut session, &route, 0.0, 20);
        let d = at(&company, &session).unwrap();
        let into = session.motion.elapsed_s - started;
        assert!((d - lap_m - lap_m * into / 200.0).abs() < 1.0, "{d} {into}");
        let others = company.others(&session, &route);
        assert_eq!(others[0].name, "Léa · fantôme");
        assert!((others[0].speed_kmh - (lap_m / 200.0 * 3.6) as f32).abs() < 0.5);
    }

    #[test]
    fn a_ghost_starts_again_from_the_start_of_a_road_with_ends() {
        let route = crate::route::tests::village();
        let mut session = RideSession::start(Rider::default(), None, Some(&route), 0.0);
        session.started = true;
        let mut company = Company::new(&route, &[], &session);
        company.add_ghost(made_up_ghost("Tom", 100, route.length));
        ride(&mut company, &mut session, &route, 0.0, 110);
        assert!(company.on_road(&route, session.motion.elapsed_s).is_empty());
        // The end of the road sent the rider back to its start.
        session.pass_from_m = 1.0;
        ride(&mut company, &mut session, &route, 0.0, 10);
        let d = company.on_road(&route, session.motion.elapsed_s)[0].d;
        let into = session.motion.elapsed_s - company.lap.1;
        let wanted = f64::from(route.length) * into / 100.0;
        assert!((d - wanted).abs() < 0.5, "{d} {wanted}");
    }

    #[test]
    fn a_trace_is_read_between_its_seconds() {
        let trace = [0, 100, 300];
        assert_eq!(trace_at(&trace, 0.5), Some((5.0, 10.0)));
        assert_eq!(trace_at(&trace, 1.5), Some((20.0, 20.0)));
        assert_eq!(trace_at(&trace, 2.0), None);
        assert_eq!(trace_at(&[], 0.0), None);
    }

    #[test]
    fn each_pacer_has_its_name_and_its_jersey() {
        assert_eq!(pacer_name(15), "Otto Bus · 1,5 W/kg");
        assert_eq!(pacer_name(40), "Max Watt · 4,0 W/kg");
        let jerseys: std::collections::HashSet<[u32; 4]> = PACERS
            .iter()
            .map(|t| pacer_colors(*t).jersey.map(f32::to_bits))
            .collect();
        assert_eq!(jerseys.len(), PACERS.len());
    }
}
