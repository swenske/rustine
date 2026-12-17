//! Cars: on the other roads of a route and, with care, on the rider's own.
//!
//! The other roads make a network: each is a line from one end to the
//! other, ends that meet are a junction, and an end that comes up to the
//! rider's road is a turning onto it. A car follows its road to its end
//! and takes another road there, or turns onto the rider's road; a car on
//! the rider's road may leave it at a turning.
//!
//! A rider may ride anywhere across the road, so a car on it never takes
//! its lane for granted:
//!
//! - a car gives way at a turning: it waits there while the rider is near
//!   or a few seconds away;
//! - a car that meets the rider, or catches up from behind, keeps to the
//!   half of the road the rider is not on, and slows down to go by;
//! - a car does not overtake while another one comes the other way: it
//!   waits behind; one that goes by indicates: its left as it pulls out,
//!   its right as it comes back to its lane;
//! - a car in front of a rider who comes faster than it goes speeds up:
//!   a rider never runs into the back of one;
//! - a car does not leave the road across a rider who is close;
//! - a car comes onto the rider's road only where it is a road for cars
//!   long enough to drive and turn about on (`DRIVEN_M`): never onto a
//!   few metres of asphalt between two paths;
//! - on a single lane, where two do not pass each other: a car that
//!   meets the rider pulls over onto the verge, on the side the rider is
//!   not on, and stops until the rider has gone by; one that catches up
//!   stays behind; and two cars that meet slow down, each with two wheels
//!   on its verge.
//!
//! On the other roads, a car drives a one-way road one way, and no car
//! drives a street that is for people on foot.
//!
//! Riders who ride a route together (`presence.rs`) are each a rider to
//! the cars: a car on the road minds the one nearest to it, by these
//! rules, and gives way, or keeps from turning off, while any of them is
//! near.
//!
//! A car's place is worked out from where it is on its line; what is
//! drawn glides after it and turns at the pace a car turns, so that a
//! junction is a bend and not a jump.
//!
//! Here: the network, the rules and the cars' moves; what draws the game
//! spawns the cars and puts them where [`Network::step`] says.

use std::sync::Arc;

use glam::{Vec2, Vec3};
use rustine_world::{Beside, Profile, ROAD_HALF_WIDTH, Route, Surface, Way};
use tracing::info;

use crate::life::{Path, Roadside, dice};
use crate::vehicles::Vehicle;

/// How close to the middle of the rider's road another road is followed:
/// nearer than this it is the rider's road, or the way onto it.
const KEEP_OFF_M: f32 = 9.0;
/// Ends of roads that are this close to each other are one junction.
const JUNCTION_M: f32 = 9.0;
/// How near the rider is "near": a car then gives way, keeps aside, and
/// stays on its road.
const NEAR_M: f32 = 45.0;
/// Where a car keeps on the rider's road, from its middle: its lane, and
/// further out when it makes room.
const LANE_M: f32 = ROAD_HALF_WIDTH / 2.0;
const ASIDE_M: f32 = 1.6;
/// How long a stretch of the rider's road a car drives onto, at least,
/// metres: room to go along and turn about.
const DRIVEN_M: f32 = 120.0;
/// The speed a car goes by a rider at, m/s.
const PASSING_MPS: f32 = 9.0;
/// Half the width of a car, with its wheels.
const CAR_HALF_M: f32 = 0.94;
/// Where a car keeps on a single lane, from its middle; and where it goes
/// to pass another one, at what speed.
const SINGLE_LANE_M: f32 = 0.4;
const MEETING_M: f32 = 1.15;
const MEETING_MPS: f32 = 6.0;
// Two cars that meet on the narrowest single lane (three metres) do not
// touch, and neither goes further onto the verge than the strip that is
// kept clear for it.
const _: () = assert!(MEETING_M > CAR_HALF_M && MEETING_M + CAR_HALF_M <= 1.5 + Beside::PASS_M);

/// The road a car is on, where it is: half its width, and whether it is
/// a single lane.
#[derive(Clone, Copy)]
struct Lane {
    half: f32,
    single: bool,
}

impl Lane {
    /// Two lanes of the full width: what every road was before a route
    /// could say otherwise.
    #[cfg(test)]
    fn lined() -> Self {
        Self {
            half: ROAD_HALF_WIDTH,
            single: false,
        }
    }

    /// Where a car makes room for the rider on a single lane: across the
    /// edge, two wheels on the verge, no further than the strip that is
    /// kept clear for it.
    fn pulled_over(self) -> f32 {
        (self.half + 0.3).clamp(ASIDE_M, self.half + Beside::PASS_M - CAR_HALF_M)
    }
}

/// What an end of a road leads to.
#[derive(Debug, Clone, Copy, PartialEq)]
enum End {
    /// Nothing: the edge of the country, or a dead end.
    Dead,
    /// The other roads of a junction.
    Junction(u32),
    /// The rider's road, so many metres from its start.
    Turning(f32),
}

/// One of the other roads, from an end to the other.
struct Road {
    path: Path,
    /// What a car does on it when nothing is in the way, m/s.
    cruise: f32,
    /// How far to the right of its middle a car keeps.
    lane: f32,
    /// Which way it is driven: 1 from its start to its end, -1 the other
    /// way, 0 both.
    oneway: i8,
    ends: [End; 2],
}

/// How fast a car cruises where cars go `kmh` on average, m/s.
fn cruise_of(kmh: f32) -> f32 {
    (kmh / 3.6).clamp(5.0, 36.0)
}

/// The other roads of the route being ridden.
pub struct Network {
    route: Arc<Route>,
    roads: Vec<Road>,
    /// For each junction: the roads that meet there, each by the end it
    /// arrives with.
    junctions: Vec<Vec<(u32, u8)>>,
    /// The turnings onto the rider's road, in the order they come along
    /// it: where, and which road by which end.
    turnings: Vec<(f32, u32, u8)>,
}

/// A side of a car, its own: the one its indicators flash on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    Left,
    Right,
}

/// How far from where it wants to be across the road a car indicates,
/// metres; and how long it goes on once it is there, seconds.
const INDICATES_M: f32 = 0.25;
const INDICATES_S: f32 = 0.9;

/// What a car that goes the riders' way indicates as it changes its
/// place across their road: its left as it pulls out to go by a rider,
/// its right as it comes back (or the other way round, by a rider who
/// keeps to the left). One that comes the other way only makes room: it
/// indicates nothing.
fn indicated(way: f32, across: f32, wanted: f32) -> Option<Turn> {
    let to_the_right = wanted - across;
    if way <= 0.0 || to_the_right.abs() < INDICATES_M {
        None
    } else if to_the_right < 0.0 {
        Some(Turn::Left)
    } else {
        Some(Turn::Right)
    }
}

/// Where a car is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// On one of the other roads: so far along it, towards its end
    /// (`way` 1) or its start (-1).
    Aside { road: u32, s: f32, way: f32 },
    /// On the rider's road: so far along it, the way the rider goes
    /// (`way` 1) or the other (-1).
    WithRider { d: f32, way: f32 },
}

pub struct Car {
    pub place: Place,
    /// How far to the right of the middle of the rider's road it is:
    /// only means something there.
    pub across: f32,
    /// A number of its own, and how many times it drew from it.
    pub seed: u32,
    pub rolls: u32,
    /// How fast it likes to go, compared with other cars.
    pub keenness: f32,
    /// Where what is drawn is: it glides to where the car is.
    pub shown: Option<Vec3>,
    /// Seconds for which that gliding is slow: just after a turning.
    pub settling: f32,
    /// Which way it goes, where it is.
    pub forward: Vec3,
    /// What it is: a car of some kind, a motorbike, a scooter.
    pub vehicle: Vehicle,
    /// The side it indicates, and for how long still once it is where it
    /// wanted to be.
    indicating: Option<(Turn, f32)>,
}

impl Car {
    fn roll(&mut self) -> f32 {
        self.rolls += 1;
        dice(self.seed, self.rolls)
    }

    /// The side its indicators flash on, while it changes its place
    /// across the rider's road.
    pub fn indicates(&self) -> Option<Turn> {
        self.indicating.map(|(turn, _)| turn)
    }

    /// `dt` seconds later, changing its place as `now` says: an
    /// indicator stays on a moment after the car is where it wanted.
    fn indicate(&mut self, now: Option<Turn>, dt: f32) {
        self.indicating = match (now, self.indicating) {
            (Some(turn), _) => Some((turn, INDICATES_S)),
            (None, Some((turn, left))) if left > dt => Some((turn, left - dt)),
            _ => None,
        };
    }
}

/// Whether the rider's road is one for cars `d` metres along.
fn paved(route: &Route, d: f32) -> bool {
    // A loop has no end to come to.
    let d = if route.closed {
        d.rem_euclid(route.length)
    } else {
        d
    };
    (0.0..=route.length).contains(&d)
        && route.surface(f64::from(d)) == Surface::Paved
        && !route.greenway(f64::from(d))
}

/// How long the stretch of the rider's road for cars is around `d`, up to
/// twice `DRIVEN_M`.
fn paved_run(route: &Route, d: f32) -> f32 {
    if !paved(route, d) {
        return 0.0;
    }
    let reach = |way: f32| {
        (1..=(DRIVEN_M / 5.0) as u32)
            .map(|n| n as f32 * 5.0)
            .take_while(|x| paved(route, d + way * x))
            .last()
            .unwrap_or(0.0)
    };
    reach(1.0) + reach(-1.0)
}

/// The other roads as lines on the ground, cut where they come up to the
/// rider's road.
fn roads(route: &Route, roadside: &Roadside) -> Vec<Road> {
    let mut found = Vec::new();
    let mut ends = None;
    for way in &route.ways {
        // Roads, but for those that are for people on foot.
        if (way.kind != Way::ROAD && way.kind != Way::MOTORWAY) || way.foot {
            continue;
        }
        let motorway = way.kind == Way::MOTORWAY;
        // A bridge goes over the rider's road, or under it: it does not
        // come up to it.
        let level = way.heights.is_none();
        let mut stretch: Vec<Vec3> = Vec::new();
        let mut stretches = Vec::new();
        // On the road as it is drawn: its own profile, every few metres.
        for point in crate::route::way_line_in(route, way, &mut ends) {
            let at = Vec2::new(point.x, point.z);
            if level && roadside.within(at, KEEP_OFF_M) {
                stretches.push(std::mem::take(&mut stretch));
                continue;
            }
            stretch.push(point + Vec3::Y * 0.1);
        }
        stretches.push(stretch);
        for stretch in stretches {
            if let Some(path) = Path::new(stretch).filter(|path| path.length() > 30.0) {
                found.push(Road {
                    path,
                    // As fast as cars go there on average, where the file
                    // says; else slowly between the houses.
                    cruise: match way.speed {
                        Some(speed) => cruise_of(speed),
                        None if motorway => 29.0,
                        None if way.street => 8.0,
                        None => 14.0,
                    },
                    lane: (way.width / 4.0).clamp(1.0, 2.6),
                    oneway: way.oneway.signum(),
                    ends: [End::Dead; 2],
                });
            }
        }
    }
    found
}

impl Network {
    pub fn of(route: Arc<Route>, roadside: &Roadside) -> Self {
        let mut roads = roads(&route, roadside);
        let step = route.step();
        let mut junctions: Vec<(Vec2, Vec<(u32, u8)>)> = Vec::new();
        let mut turnings = Vec::new();
        for (n, road) in roads.iter_mut().enumerate() {
            for end in 0..2u8 {
                let s = if end == 0 { 0.0 } else { road.path.length() };
                let (at, _) = road.path.sample(s);
                let at = Vec2::new(at.x, at.z);
                // An end by the rider's road is a way onto it, where it is
                // a road for cars.
                let by_road = roadside
                    .nearest(at)
                    .filter(|(k, away)| {
                        *away < KEEP_OFF_M + 11.0 && route.surfaces.get(*k) == Some(&Surface::Paved)
                    })
                    .map(|(k, _)| k as f32 * step)
                    .filter(|d| paved_run(&route, *d) >= DRIVEN_M);
                if let Some(d) = by_road {
                    road.ends[end as usize] = End::Turning(d);
                    turnings.push((d, n as u32, end));
                    continue;
                }
                let known = junctions
                    .iter()
                    .position(|(place, _)| place.distance(at) < JUNCTION_M);
                let junction = known.unwrap_or_else(|| {
                    junctions.push((at, Vec::new()));
                    junctions.len() - 1
                });
                junctions[junction].1.push((n as u32, end));
                road.ends[end as usize] = End::Junction(junction as u32);
            }
        }
        turnings.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            route,
            roads,
            junctions: junctions.into_iter().map(|(_, roads)| roads).collect(),
            turnings,
        }
    }

    /// Whether the rider's road is one for cars `d` metres along.
    fn paved(&self, d: f32) -> bool {
        paved(&self.route, d)
    }

    /// What the rider's road is `d` metres along, for a car on it.
    fn lane(&self, d: f32) -> Lane {
        Lane {
            half: self.route.half_width(f64::from(d)),
            single: self.route.profile(f64::from(d)) == Profile::Single,
        }
    }

    /// Whether a car may drive a road away from one of its ends.
    fn may_enter(&self, road: u32, end: u8) -> bool {
        let oneway = self.roads[road as usize].oneway;
        oneway == 0 || (oneway > 0) == (end == 0)
    }

    /// How far ahead of `from` along the rider's road `to` is, going the
    /// way the rider goes: around the loop on one, negative behind.
    fn ahead(&self, from: f32, to: f32) -> f32 {
        let gap = to - from;
        if self.route.closed {
            let length = self.route.length;
            (gap + length / 2.0).rem_euclid(length) - length / 2.0
        } else {
            gap
        }
    }

    /// A turning passed between `from` and `to` on the rider's road.
    fn turning_between(&self, from: f32, to: f32) -> Option<(u32, u8)> {
        let (low, high) = (from.min(to), from.max(to));
        let first = self.turnings.partition_point(|(d, ..)| *d < low);
        self.turnings[first..]
            .iter()
            .find(|(d, ..)| *d <= high)
            .map(|(_, road, end)| (*road, *end))
    }

    /// Where a car at a place is in the world, and which way it faces.
    fn pose(&self, place: Place, across: f32) -> (Vec3, Vec3) {
        match place {
            Place::Aside { road, s, way } => {
                let road = &self.roads[road as usize];
                let (at, along) = road.path.sample(s);
                let forward = along * way;
                let right = Vec3::new(-forward.z, 0.0, forward.x).normalize_or(Vec3::X);
                (at + right * road.lane, forward)
            }
            Place::WithRider { d, way } => {
                let here = self.route.along(f64::from(d));
                let forward = Vec3::new(here.forward[0], here.grade, here.forward[1]).normalize();
                let right = Vec3::new(-here.forward[1], 0.0, here.forward[0]);
                let at = Vec3::new(here.position[0], here.position[1] + 0.06, here.position[2]);
                (at + right * across, forward * way)
            }
        }
    }
}

/// A rider, as cars see them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rider {
    /// Metres along the road.
    pub d: f32,
    /// Metres to the right of its middle.
    pub across: f32,
    pub speed: f32,
}

impl Rider {
    /// Whether a car keeps off a place of the road, so far in front of
    /// the rider (negative behind): the rider is near it, or will be
    /// there in a few seconds.
    fn keeps_off(self, ahead: f32) -> bool {
        ahead.abs() < NEAR_M || (ahead > 0.0 && ahead < self.speed * 6.0)
    }
}

/// How fast a car goes on one of the other roads, so far from an end of
/// it: slowly at a junction, and slower still where it comes to the
/// rider's road. A road that only goes on (`through`) is no junction.
fn pace_by(end: End, through: bool, away: f32) -> f32 {
    match end {
        End::Junction(_) if through => f32::MAX,
        End::Turning(_) => 2.0 + away * 0.35,
        End::Junction(_) | End::Dead => 5.0 + away * 0.35,
    }
}

/// What a car on the rider's road does about the rider: where across the
/// road it wants to be, and how fast it may go. `ahead` is how far in
/// front of the rider it is (negative behind), `oncoming` whether another
/// car comes the other way just in front of the rider.
fn manners(
    way: f32,
    cruise: f32,
    ahead: f32,
    rider: Rider,
    oncoming: bool,
    road: Lane,
) -> (f32, f32) {
    // Its lane, no closer to the edge than a car is wide; on a single
    // lane, the middle of the road, or nearly.
    let lane = way
        * if road.single {
            SINGLE_LANE_M
        } else {
            LANE_M.min(road.half - 1.0)
        };
    // The half of the road the rider is not on; on a single lane, the
    // verge of that half.
    let room = if road.single {
        road.pulled_over()
    } else {
        ASIDE_M
    };
    let aside = if rider.across >= 0.0 { -room } else { room };
    let coming = way < 0.0 && ahead > -10.0 && ahead < NEAR_M;
    let catching_up = way > 0.0 && ahead < 12.0 && ahead > -NEAR_M;
    if road.single {
        if coming {
            // Onto the verge, slowly, and there it waits: from twenty
            // metres in front of the rider until the rider has gone by.
            let speed = if ahead < 20.0 { 0.0 } else { 4.0 };
            return (aside, cruise.min(speed));
        }
        if catching_up && ahead < -6.0 {
            // No room to go by: behind the rider, at the rider's pace.
            let hold = if ahead > -14.0 {
                rider.speed * 0.8
            } else {
                rider.speed
            };
            return (lane, cruise.min(hold));
        }
        if way > 0.0 && ahead > -6.0 && ahead < 60.0 {
            // Level with the rider or in front: away, never slower than
            // a rider who comes up behind.
            return (lane, cruise.max(rider.speed + 2.0));
        }
        return (lane, cruise);
    }
    if coming {
        return (aside, cruise.min(PASSING_MPS));
    }
    if way > 0.0 && (12.0..60.0).contains(&ahead) {
        // In front of the rider, in its lane: never slower than a rider
        // who comes up behind.
        return (lane, cruise.max(rider.speed + 2.0));
    }
    if catching_up {
        // Nobody overtakes into a car that comes the other way: behind
        // the rider, at the rider's pace, until the road is clear.
        if oncoming && ahead < -6.0 {
            let hold = if ahead > -14.0 {
                rider.speed * 0.8
            } else {
                rider.speed
            };
            return (lane, cruise.min(hold));
        }
        return (aside, cruise.min((rider.speed + 5.0).max(PASSING_MPS)));
    }
    (lane, cruise)
}

/// The cars of a route when a ride starts: on the other roads, more of
/// them and faster on a motorway; on the rider's road, where it is one
/// for cars, one every kilometre and a half or so, both ways.
pub fn cars(network: &Network) -> Vec<Car> {
    let route = &network.route;
    let mut cars = Vec::new();
    let (mut aside, mut with_rider) = (0, 0);
    for (n, road) in network.roads.iter().enumerate() {
        let motorway = road.cruise > 20.0;
        let apart = if motorway { 260.0 } else { 650.0 };
        for k in 0..((road.path.length() / apart).ceil() as u32).min(8) {
            let seed = (n as u32).wrapping_mul(131).wrapping_add(k);
            if aside >= 70 || (!motorway && dice(seed, 71) > 0.6) {
                continue;
            }
            let place = Place::Aside {
                road: n as u32,
                s: dice(seed, 72) * road.path.length(),
                way: match road.oneway {
                    0 if dice(seed, 73) < 0.5 => 1.0,
                    0 => -1.0,
                    oneway => f32::from(oneway),
                },
            };
            cars.push(Car::new(place, seed));
            aside += 1;
        }
    }
    let wanted = ((route.length / 1500.0).ceil() as u32).min(14);
    for k in 0..wanted {
        let seed = k.wrapping_mul(977) ^ 0xca75;
        let d = dice(seed, 74) * route.length;
        // Not on top of a rider who starts, nor where there is not room
        // to drive.
        if paved_run(route, d) < DRIVEN_M || d < 120.0 {
            continue;
        }
        let way = if dice(seed, 75) < 0.6 { -1.0 } else { 1.0 };
        cars.push(Car::new(Place::WithRider { d, way }, seed));
        with_rider += 1;
    }
    info!(
        "traffic on {}: {} other roads, {} junctions, {} turnings onto the road, {aside} cars on \
         them and {with_rider} on the road",
        route.name,
        network.roads.len(),
        network.junctions.len(),
        network.turnings.len()
    );
    cars
}

impl Car {
    /// A car at its place, from a number of its own.
    pub fn new(place: Place, seed: u32) -> Self {
        let across = match place {
            Place::WithRider { way, .. } => way * LANE_M,
            Place::Aside { .. } => 0.0,
        };
        Self {
            place,
            across,
            seed,
            rolls: 0,
            keenness: 0.85 + 0.3 * dice(seed, 76),
            shown: None,
            settling: 0.0,
            forward: Vec3::NEG_Z,
            vehicle: Vehicle::of(seed),
            indicating: None,
        }
    }
}

/// A car at the end of its road: what it does there.
fn at_an_end(network: &Network, car: &mut Car, road: u32, end: u8, riders: &[Rider]) -> Place {
    let back = Place::Aside {
        road,
        s: if end == 0 {
            0.0
        } else {
            network.roads[road as usize].path.length()
        },
        way: if end == 0 { 1.0 } else { -1.0 },
    };
    match network.roads[road as usize].ends[end as usize] {
        End::Dead => back,
        End::Junction(junction) => {
            // The other roads that meet here, but for those that are
            // driven the other way.
            let others: Vec<(u32, u8)> = network.junctions[junction as usize]
                .iter()
                .copied()
                .filter(|other| *other != (road, end) && network.may_enter(other.0, other.1))
                .collect();
            if others.is_empty() {
                return back;
            }
            let (next, from) = others[(car.roll() * others.len() as f32) as usize % others.len()];
            let length = network.roads[next as usize].path.length();
            Place::Aside {
                road: next,
                s: if from == 0 { 0.0 } else { length },
                way: if from == 0 { 1.0 } else { -1.0 },
            }
        }
        End::Turning(d) => {
            // Gives way: not onto the road while a rider is near.
            let near = riders
                .iter()
                .any(|rider| rider.keeps_off(network.ahead(rider.d, d)));
            if near || !network.paved(d) {
                // Still at the end, and facing it: it waits.
                return Place::Aside {
                    road,
                    s: if end == 0 {
                        0.0
                    } else {
                        network.roads[road as usize].path.length()
                    },
                    way: if end == 0 { -1.0 } else { 1.0 },
                };
            }
            let way = if car.roll() < 0.5 { 1.0 } else { -1.0 };
            car.across = way * LANE_M;
            car.settling = 2.5;
            Place::WithRider { d, way }
        }
    }
}

impl Network {
    /// The rider a car `d` metres along the road minds: the nearest.
    fn nearest(&self, riders: &[Rider], d: f32) -> Option<Rider> {
        riders.iter().copied().min_by(|a, b| {
            let (a, b) = (self.ahead(a.d, d).abs(), self.ahead(b.d, d).abs());
            a.total_cmp(&b)
        })
    }

    /// Moves every car on by `dt` seconds, by the rules at the top, with
    /// the riders where they are (none outside a ride): where each is drawn
    /// (`Car::shown`, gliding after its place) and which way it goes.
    pub fn step(&self, cars: &mut [&mut Car], riders: &[Rider], dt: f32) {
        // The cars on the rider's road, for those behind them: where, and
        // which way they go.
        let on_the_road: Vec<(f32, f32)> = cars
            .iter()
            .filter_map(|car| match car.place {
                Place::WithRider { d, way } => Some((d, way)),
                Place::Aside { .. } => None,
            })
            .collect();
        // Whether a car comes the other way just in front of a rider: what
        // one that would overtake them looks at.
        let oncoming = |rider: Rider| {
            on_the_road
                .iter()
                .any(|(d, way)| *way < 0.0 && (0.0..130.0).contains(&self.ahead(rider.d, *d)))
        };
        for car in cars.iter_mut() {
            car.settling = (car.settling - dt).max(0.0);
            match car.place {
                Place::Aside { road, s, way } => {
                    let line = &self.roads[road as usize];
                    let length = line.path.length();
                    let through = |end: End| match end {
                        End::Junction(junction) => self.junctions[junction as usize].len() == 2,
                        _ => false,
                    };
                    let (to_start, to_end) = (s, length - s);
                    let speed = (line.cruise * car.keenness)
                        .min(pace_by(line.ends[0], through(line.ends[0]), to_start))
                        .min(pace_by(line.ends[1], through(line.ends[1]), to_end));
                    let s = s + way * speed * dt;
                    car.indicate(None, dt);
                    car.place = if s <= 0.0 && way < 0.0 {
                        at_an_end(self, car, road, 0, riders)
                    } else if s >= length && way > 0.0 {
                        at_an_end(self, car, road, 1, riders)
                    } else {
                        Place::Aside {
                            road,
                            s: s.clamp(0.0, length),
                            way,
                        }
                    };
                }
                Place::WithRider { d, way } => {
                    let cruise =
                        self.route.speed_at(f64::from(d)).map_or(16.0, cruise_of) * car.keenness;
                    let lane = self.lane(d);
                    let (mut wanted, mut speed) = match self.nearest(riders, d) {
                        Some(rider) => manners(
                            way,
                            cruise,
                            self.ahead(rider.d, d),
                            rider,
                            oncoming(rider),
                            lane,
                        ),
                        None if lane.single => (way * SINGLE_LANE_M, cruise),
                        None => (way * LANE_M.min(lane.half - 1.0), cruise),
                    };
                    // On a single lane, another car that comes: each to its
                    // side, two wheels on the verge, slowly. Unless it has
                    // pulled over for the rider already.
                    let meeting = lane.single
                        && on_the_road.iter().any(|(theirs, their_way)| {
                            *their_way != way
                                && (0.0..40.0).contains(&(self.ahead(d, *theirs) * way))
                        });
                    if meeting && wanted.abs() < MEETING_M {
                        (wanted, speed) = (way * MEETING_M, speed.min(MEETING_MPS));
                    }
                    // Behind another car that goes the same way: no closer
                    // than a couple of lengths. And gently away from a
                    // turning it has just come out of.
                    let gap = on_the_road
                        .iter()
                        .filter(|(_, theirs)| *theirs == way)
                        .map(|(theirs, _)| self.ahead(d, *theirs) * way)
                        .filter(|gap| *gap > 0.1)
                        .fold(f32::MAX, f32::min);
                    let speed = speed * ((gap - 8.0) / 12.0).clamp(0.0, 1.0);
                    let speed = speed.min(6.0 + (2.5 - car.settling) * 6.0);
                    // Across the road at the pace a car changes lane,
                    // indicating as it goes by a rider.
                    car.indicate(indicated(way, car.across, wanted), dt);
                    car.across += (wanted - car.across).clamp(-1.8 * dt, 1.8 * dt);
                    let mut next = d + way * speed * dt;
                    let length = self.route.length;
                    let mut way = way;
                    if self.route.closed {
                        next = next.rem_euclid(length);
                    }
                    let near = riders
                        .iter()
                        .any(|rider| rider.keeps_off(self.ahead(rider.d, next)));
                    // Off the road at a turning, some of the time, and never
                    // across a rider who is close.
                    let turning = self.turning_between(d, next).filter(|(road, end)| {
                        (d - next).abs() < 50.0 && !near && self.may_enter(*road, *end)
                    });
                    if let Some((road, end)) = turning.filter(|_| car.roll() < 0.3) {
                        let length = self.roads[road as usize].path.length();
                        car.settling = 2.5;
                        car.place = Place::Aside {
                            road,
                            s: if end == 0 { 0.0 } else { length },
                            way: if end == 0 { 1.0 } else { -1.0 },
                        };
                    } else {
                        // The end of the road, or of what is a road for cars:
                        // about turn; unless there is no more room behind,
                        // when it stays where it is rather than turn about
                        // again and again.
                        if !self.paved(next + way * 25.0) {
                            if self.paved(d - way * 25.0) {
                                way = -way;
                            }
                            next = d;
                        }
                        car.place = Place::WithRider { d: next, way };
                    }
                }
            }
            let (at, forward) = self.pose(car.place, car.across);
            // What is drawn glides to where the car is: quickly, so that it
            // is there; slowly just after a turning, which is a bend.
            let pace = 9.0 - 6.8 * (car.settling / 2.5);
            let shown = match car.shown {
                Some(shown) if shown.distance(at) < 60.0 => {
                    shown.lerp(at, 1.0 - (-pace * dt).exp())
                }
                _ => at,
            };
            car.shown = Some(shown);
            car.forward = forward;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules on two lanes of the full width, which is what every
    /// road was when the tests of them were written: they hold as they
    /// were.
    fn manners(way: f32, cruise: f32, ahead: f32, rider: Rider, oncoming: bool) -> (f32, f32) {
        super::manners(way, cruise, ahead, rider, oncoming, Lane::lined())
    }

    fn rider(across: f32) -> Rider {
        Rider {
            d: 1000.0,
            across,
            speed: 8.0,
        }
    }

    fn car(seed: u32) -> Car {
        Car {
            place: Place::Aside {
                road: 0,
                s: 0.0,
                way: 1.0,
            },
            across: 0.0,
            seed,
            rolls: 0,
            keenness: 1.0,
            shown: None,
            settling: 0.0,
            forward: Vec3::NEG_Z,
            vehicle: Vehicle::of(seed),
            indicating: None,
        }
    }

    /// The rider's road, a kilometre straight towards the east on flat
    /// ground, and three other roads: one leaves it half-way, towards a
    /// junction 300 m away where two more start, each to a dead end.
    fn crossroads() -> Network {
        crossroads_with("", "")
    }

    /// The same, with something more said of the road that goes east
    /// from the junction and of the one that goes west.
    fn crossroads_with(east: &str, west: &str) -> Network {
        let line: Vec<String> = (0..=250).map(|k| format!("[{},0,0]", k * 4)).collect();
        let json = format!(
            r#"{{"format":1,"name":"Croisée","closed":false,"length":1000,"climb":0,"base":0,
               "line":[{}],
               "grid":{{"x0":-100,"z0":-400,"cell":600,"nx":2,"nz":2,"heights":"{}","cover":"AAAAAA==","detail":"AAAAAA=="}},
               "buildings":[],"trees":[],"landmarks":[],"wires":[],"signs":[],
               "roads":[{{"kind":0,"width":5,"points":[[500,0],[500,300]]}},
                        {{"kind":0,"width":5,"points":[[500,300],[800,300]]{east}}},
                        {{"kind":0,"width":5,"points":[[500,300],[200,300]]{west}}}]}}"#,
            line.join(","),
            "A".repeat(24),
        );
        let route = Arc::new(Route::parse(&json).unwrap());
        let roadside = Roadside::of(&route);
        Network::of(route, &roadside)
    }

    #[test]
    fn roads_that_meet_are_a_junction_and_one_that_comes_to_the_riders_a_turning() {
        let network = crossroads();
        assert_eq!(network.roads.len(), 3);
        // The first road stops short of the rider's: its start is the
        // way onto it, half-way along.
        let [(d, road, end)] = network.turnings[..] else {
            panic!("{:?}", network.turnings);
        };
        assert!((d - 500.0).abs() < 5.0 && (road, end) == (0, 0), "{d}");
        assert_eq!(network.roads[0].ends[0], End::Turning(d));
        let (at, _) = network.roads[0].path.sample(0.0);
        assert!(at.z >= KEEP_OFF_M && at.z < KEEP_OFF_M + 7.0, "{at}");
        // Its other end is where the three meet.
        let End::Junction(junction) = network.roads[0].ends[1] else {
            panic!("{:?}", network.roads[0].ends);
        };
        assert_eq!(
            network.junctions[junction as usize],
            vec![(0, 1), (1, 0), (2, 0)]
        );
        assert_eq!(network.turning_between(480.0, 510.0), Some((0, 0)));
        assert_eq!(network.turning_between(510.0, 480.0), Some((0, 0)));
        assert_eq!(network.turning_between(100.0, 480.0), None);
    }

    #[test]
    fn cars_go_as_fast_as_the_file_says() {
        // The village: 72 km/h in the country, 38 through the village, its
        // side street 22; what says nothing as ever.
        let route = Arc::new(crate::route::tests::village());
        let network = Network::of(route.clone(), &Roadside::of(&route));
        assert!(
            network
                .roads
                .iter()
                .any(|road| (road.cruise - 22.0 / 3.6).abs() < 1e-3)
        );
        assert!(network.roads.iter().any(|road| road.cruise == 14.0));
        assert_eq!(route.speed_at(100.0), Some(72.0));
        assert_eq!(route.speed_at(450.0), Some(38.0));
        assert_eq!(cruise_of(130.0), 36.0);
    }

    #[test]
    fn a_car_takes_another_road_at_a_junction_and_turns_back_at_a_dead_end() {
        let network = crossroads();
        let mut taken = [0; 3];
        for seed in 0..40 {
            let mut car = car(seed);
            // Where the three roads meet: on to one of the two others,
            // from its start.
            match at_an_end(&network, &mut car, 0, 1, &[]) {
                Place::Aside { road, s, way } => {
                    taken[road as usize] += 1;
                    assert_eq!((s, way), (0.0, 1.0));
                }
                other => panic!("{other:?}"),
            }
            // Where a road leads nowhere: back the way it came.
            let length = network.roads[1].path.length();
            assert_eq!(
                at_an_end(&network, &mut car, 1, 1, &[]),
                Place::Aside {
                    road: 1,
                    s: length,
                    way: -1.0
                }
            );
        }
        // Never back onto the road it came by, and both others get cars.
        assert!(taken[0] == 0 && taken[1] > 5 && taken[2] > 5, "{taken:?}");
    }

    #[test]
    fn no_car_comes_onto_a_few_metres_of_asphalt_between_two_paths() {
        // The rider's road is a path but for 40 m where the side road
        // meets it.
        let line: Vec<String> = (0..=250).map(|k| format!("[{},0,0]", k * 4)).collect();
        let json = format!(
            r#"{{"format":1,"name":"Sentier","closed":false,"length":1000,"climb":0,"base":0,
               "line":[{}],"surfaces":[[0,3],[120,0],[130,3]],
               "grid":{{"x0":-100,"z0":-400,"cell":600,"nx":2,"nz":2,"heights":"{}","cover":"AAAAAA==","detail":"AAAAAA=="}},
               "buildings":[],"trees":[],"landmarks":[],"wires":[],"signs":[],
               "roads":[{{"kind":0,"width":5,"points":[[500,0],[500,300]]}}]}}"#,
            line.join(","),
            "A".repeat(24),
        );
        let route = Arc::new(Route::parse(&json).unwrap());
        assert!(paved(&route, 500.0) && !paved(&route, 400.0));
        assert!(paved_run(&route, 500.0) < DRIVEN_M);
        let network = Network::of(route.clone(), &Roadside::of(&route));
        // No turning onto it: the road ends there as any road that meets
        // nothing, and no car starts on the rider's road.
        assert!(network.turnings.is_empty(), "{:?}", network.turnings);
        assert!(!matches!(network.roads[0].ends[0], End::Turning(_)));
        assert!(
            cars(&network)
                .iter()
                .all(|car| matches!(car.place, Place::Aside { .. }))
        );
        // A car that is there all the same stays put rather than turn
        // about on the spot, again and again.
        let mut car = car(3);
        car.place = Place::WithRider { d: 500.0, way: 1.0 };
        let mut ways = Vec::new();
        for _ in 0..20 {
            network.step(&mut [&mut car], &[], 0.1);
            if let Place::WithRider { way, .. } = car.place {
                ways.push(way);
            }
        }
        assert!(ways.windows(2).all(|w| w[0] == w[1]), "{ways:?}");
    }

    #[test]
    fn on_a_single_lane_a_car_that_meets_the_rider_pulls_onto_the_verge_and_stops() {
        // Three metres of asphalt, or three and a half: a car and a rider
        // do not pass each other on it.
        for half in [1.5, 1.75] {
            let lane = Lane { half, single: true };
            let does = |ahead: f32, rider_across: f32| {
                super::manners(-1.0, 16.0, ahead, rider(rider_across), false, lane)
            };
            // Far away, it drives the middle of the road, at its pace.
            assert_eq!(does(300.0, 0.5), (-SINGLE_LANE_M, 16.0));
            // Wherever the rider is across the road: the car takes the
            // verge of the other half, slowly, all of it clear of the
            // middle of the road and no further out than the strip that
            // is kept for it. And there it stands, from twenty metres
            // in front of the rider until the rider has gone by.
            for (rider_across, side) in [(0.9, -1.0), (0.0, -1.0), (-0.9, 1.0)] {
                let (across, speed) = does(40.0, rider_across);
                assert_eq!(across.signum(), side);
                assert!(speed <= 4.0 && speed > 0.0);
                assert!(across.abs() - CAR_HALF_M > 0.5, "{across}");
                assert!((across - rider_across).abs() >= ASIDE_M);
                assert!(across.abs() + CAR_HALF_M <= half + Beside::PASS_M + 1e-5);
                for ahead in [19.0, 5.0, 0.0, -5.0, -9.0] {
                    assert_eq!(does(ahead, rider_across), (across, 0.0), "{ahead}");
                }
            }
            // Then back to the road, and on its way.
            assert_eq!(does(-11.0, 0.9), (-SINGLE_LANE_M, 16.0));
        }
    }

    #[test]
    fn on_a_single_lane_a_car_behind_does_not_overtake() {
        let lane = Lane {
            half: 1.75,
            single: true,
        };
        let does =
            |ahead: f32, cruise: f32| super::manners(1.0, cruise, ahead, rider(1.0), false, lane);
        // It catches up: in the middle of the road all the way, and no
        // faster than the rider, slower as it comes close. Nothing comes
        // the other way, and still it does not go by.
        for ahead in [-44.0, -30.0, -15.0, -7.0] {
            let (across, speed) = does(ahead, 16.0);
            assert_eq!(across, SINGLE_LANE_M, "{ahead}");
            assert!(speed <= 8.0, "{ahead}: {speed}");
        }
        assert!(does(-10.0, 16.0).1 < does(-30.0, 16.0).1);
        // In front of the rider, it is never the slower of the two.
        for ahead in [3.0, 20.0, 55.0] {
            let (across, speed) = does(ahead, 4.0);
            assert!(across == SINGLE_LANE_M && speed >= 10.0, "{ahead}");
        }
    }

    #[test]
    fn two_cars_pass_each_other_on_a_single_lane() {
        // Each to its side: on the narrowest single lane their flanks do
        // not meet in the middle, and neither leaves the strip of verge
        // that is kept clear for cars (where nobody walks nor parks).
        let (one, other) = (MEETING_M, -MEETING_M);
        assert!(one - CAR_HALF_M > other + CAR_HALF_M);
        let route = Arc::new(crate::route::tests::village());
        let network = Network::of(route.clone(), &Roadside::of(&route));
        // The village's road ends in a single lane, 3.5 m wide.
        let lane = network.lane(600.0);
        assert!(lane.single && (lane.half - 1.75).abs() < 1e-3);
        assert!(!network.lane(100.0).single && !network.lane(350.0).single);
        let k = (600.0 / route.step()) as usize;
        assert!(MEETING_M + CAR_HALF_M <= route.beside(k).pass);
        assert!(lane.pulled_over() + CAR_HALF_M <= route.beside(k).pass + 1e-5);
        // And it is a road for cars like the rest of it.
        assert!(network.paved(600.0) && network.paved(100.0));
        assert!(!network.paved(-5.0) && !network.paved(route.length + 5.0));
    }

    #[test]
    fn no_car_drives_the_route_s_greenway() {
        let mut route = crate::route::tests::village();
        let k = (600.0 / route.step()) as usize;
        route.greenways = vec![rustine_world::Greenway {
            from: k - 30,
            to: k + 10,
        }];
        let route = Arc::new(route);
        assert!(!paved(&route, 600.0) && paved(&route, 100.0));
        let network = Network::of(route.clone(), &Roadside::of(&route));
        for car in cars(&network) {
            if let Place::WithRider { d, .. } = car.place {
                assert!(!route.greenway(f64::from(d)), "a car at {d} m");
            }
        }
    }

    #[test]
    fn a_one_way_road_is_driven_one_way() {
        // Of the two roads that leave the junction, the one that goes east
        // is driven away from it only, the one that goes west towards it
        // only; and a street for people on foot is no road for cars.
        let network = crossroads_with(r#","oneway":1"#, r#","oneway":-1"#);
        assert!(network.may_enter(1, 0) && !network.may_enter(1, 1));
        assert!(!network.may_enter(2, 0) && network.may_enter(2, 1));
        assert!(network.may_enter(0, 0) && network.may_enter(0, 1));
        // A car that comes to the junction from the rider's road takes
        // the road east, every time; one that comes up the road west has
        // the choice of the two others.
        for seed in 0..40 {
            let mut car = car(seed);
            let place = at_an_end(&network, &mut car, 0, 1, &[]);
            assert_eq!(
                place,
                Place::Aside {
                    road: 1,
                    s: 0.0,
                    way: 1.0
                }
            );
            let Place::Aside { road, .. } = at_an_end(&network, &mut car, 2, 0, &[]) else {
                panic!("off the roads");
            };
            assert!(road == 0 || road == 1);
        }
        let on_foot = crossroads_with(r#","foot":true"#, "");
        assert_eq!(on_foot.roads.len(), 2);
    }

    #[test]
    fn a_car_gives_way_to_the_rider_at_a_turning() {
        let network = crossroads();
        let mut car = car(3);
        let waiting = Place::Aside {
            road: 0,
            s: 0.0,
            way: -1.0,
        };
        // The rider is 30 m before the turning, or just past it: the car
        // stays where it is, facing the road.
        for d in [470.0, 510.0] {
            let rider = Rider { d, ..rider(2.0) };
            assert_eq!(at_an_end(&network, &mut car, 0, 0, &[rider]), waiting);
        }
        // A rider who comes fast is waited for from further away.
        let fast = Rider {
            d: 420.0,
            speed: 16.0,
            ..rider(2.0)
        };
        assert_eq!(at_an_end(&network, &mut car, 0, 0, &[fast]), waiting);
        // The rider is well past: onto the road, in the lane of the way
        // it takes, and gently.
        let past = Rider {
            d: 700.0,
            ..rider(2.0)
        };
        match at_an_end(&network, &mut car, 0, 0, &[past]) {
            Place::WithRider { d, way } => {
                assert!((d - 500.0).abs() < 5.0);
                assert_eq!(car.across, way * LANE_M);
                assert!(car.settling > 0.0);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn riders_together_are_each_given_way_and_the_nearest_minded() {
        let network = crossroads();
        let mut car = car(3);
        let waiting = Place::Aside {
            road: 0,
            s: 0.0,
            way: -1.0,
        };
        // One well past the turning, another coming up to it: it waits
        // for the second.
        let past = Rider {
            d: 700.0,
            ..rider(2.0)
        };
        let coming = Rider {
            d: 480.0,
            ..rider(-2.0)
        };
        assert_eq!(
            at_an_end(&network, &mut car, 0, 0, &[past, coming]),
            waiting
        );
        // A car on the road minds the rider nearest to it, whichever
        // way.
        assert_eq!(network.nearest(&[past, coming], 520.0), Some(coming));
        assert_eq!(network.nearest(&[past, coming], 690.0), Some(past));
        assert_eq!(network.nearest(&[], 690.0), None);
    }

    #[test]
    fn a_car_slows_down_for_a_junction() {
        let turning = End::Turning(500.0);
        let junction = End::Junction(0);
        // At a walking pace where it comes to the rider's road, a little
        // faster where roads meet, and not at all where its road goes on.
        assert!(pace_by(turning, false, 0.0) <= 2.0);
        assert!(pace_by(junction, false, 0.0) <= 5.0);
        assert!(pace_by(junction, true, 0.0) > 100.0);
        // Far from any end, it is not what holds a car back.
        assert!(pace_by(turning, false, 200.0) > 30.0);
    }

    #[test]
    fn a_car_far_from_the_rider_keeps_its_lane_and_its_pace() {
        // Each way on its own right.
        assert_eq!(
            manners(-1.0, 16.0, 300.0, rider(2.0), false),
            (-LANE_M, 16.0)
        );
        assert_eq!(manners(1.0, 16.0, 300.0, rider(2.0), false), (LANE_M, 16.0));
        // One that is past the rider and going away is done with them.
        assert_eq!(
            manners(-1.0, 16.0, -30.0, rider(2.0), false),
            (-LANE_M, 16.0)
        );
        assert_eq!(manners(1.0, 16.0, 40.0, rider(2.0), false), (LANE_M, 16.0));
    }

    #[test]
    fn a_car_that_meets_the_rider_keeps_to_the_other_half_of_the_road() {
        // The rider on the right, where riders are: the car on its own
        // side, further out, and slowly.
        let (across, speed) = manners(-1.0, 16.0, 30.0, rider(2.0), false);
        assert_eq!(across, -ASIDE_M);
        assert!(speed <= PASSING_MPS);
        // The rider on the left of the road: the car goes by on the right.
        let (across, _) = manners(-1.0, 16.0, 30.0, rider(-1.5), false);
        assert_eq!(across, ASIDE_M);
        // Wherever the rider is, there is room for a rider between them.
        for rider_across in [-2.25f32, -1.0, 0.0, 1.0, 2.25] {
            let (across, _) = manners(-1.0, 16.0, 5.0, rider(rider_across), false);
            assert!((across - rider_across).abs() >= ASIDE_M, "{rider_across}");
        }
    }

    #[test]
    fn a_car_that_catches_up_overtakes_wide_or_waits() {
        // Road clear: around the rider, on the other half, not much
        // faster than them.
        let (across, speed) = manners(1.0, 16.0, -20.0, rider(2.0), false);
        assert_eq!(across, -ASIDE_M);
        assert!(speed <= 13.0 && speed > 8.0);
        // A car comes the other way: it stays behind, in its lane, no
        // faster than the rider, and slower when it is close.
        let (across, speed) = manners(1.0, 16.0, -30.0, rider(2.0), true);
        assert_eq!((across, speed), (LANE_M, 8.0));
        let (_, close) = manners(1.0, 16.0, -10.0, rider(2.0), true);
        assert!(close < 8.0);
        // Once beside the rider there is no going back: it goes on, wide.
        let (across, _) = manners(1.0, 16.0, -3.0, rider(2.0), true);
        assert_eq!(across, -ASIDE_M);
    }

    #[test]
    fn a_car_that_goes_by_indicates_its_way_out_and_its_way_back() {
        // In its lane, where it wants to be: nothing.
        assert_eq!(indicated(1.0, LANE_M, LANE_M), None);
        // Pulling out to the other half of the road: its left; coming
        // back: its right.
        assert_eq!(indicated(1.0, LANE_M, -ASIDE_M), Some(Turn::Left));
        assert_eq!(indicated(1.0, -ASIDE_M, LANE_M), Some(Turn::Right));
        // One that comes the other way only makes room.
        assert_eq!(indicated(-1.0, -LANE_M, -ASIDE_M), None);
        // On the road: a car catching up with a rider on the right half
        // indicates left while it pulls out, goes on a moment once in the
        // other half, and stops.
        let network = crossroads();
        let mut behind = car(3);
        behind.place = Place::WithRider { d: 480.0, way: 1.0 };
        behind.across = LANE_M;
        let rider = Rider {
            d: 500.0,
            across: 1.0,
            speed: 0.0,
        };
        let mut seen = Vec::new();
        for _ in 0..80 {
            network.step(&mut [&mut behind], &[rider], 0.05);
            seen.push(behind.indicates());
        }
        assert_eq!(seen[0], Some(Turn::Left));
        assert!(seen.contains(&Some(Turn::Left)));
        // Once well past the rider, back to its lane: its right.
        for _ in 0..400 {
            network.step(&mut [&mut behind], &[rider], 0.05);
            seen.push(behind.indicates());
        }
        let first_right = seen.iter().position(|turn| *turn == Some(Turn::Right));
        let last_left = seen.iter().rposition(|turn| *turn == Some(Turn::Left));
        assert!(first_right > last_left, "{first_right:?} {last_left:?}");
        assert_eq!(seen.last(), Some(&None));
        // A car on another road indicates nothing.
        let mut aside = car(4);
        network.step(&mut [&mut aside], &[rider], 0.05);
        assert_eq!(aside.indicates(), None);
    }

    #[test]
    fn a_rider_never_runs_into_the_back_of_a_car() {
        // A rider who comes down a hill faster than the car in front of
        // them goes: the car goes faster still, in its lane.
        let fast = Rider {
            speed: 20.0,
            ..rider(2.0)
        };
        for ahead in [12.0, 30.0, 59.0] {
            let (across, speed) = manners(1.0, 16.0, ahead, fast, false);
            assert!(across == LANE_M && speed > fast.speed, "{ahead}");
        }
        // A slower rider changes nothing to it.
        assert_eq!(manners(1.0, 16.0, 30.0, rider(2.0), false), (LANE_M, 16.0));
    }
}
