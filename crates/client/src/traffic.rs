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
//!   waits behind;
//! - a car in front of a rider who comes faster than it goes speeds up:
//!   a rider never runs into the back of one;
//! - a car does not leave the road across a rider who is close;
//! - on a single lane, where two do not pass each other: a car that
//!   meets the rider pulls over onto the verge, on the side the rider is
//!   not on, and stops until the rider has gone by; one that catches up
//!   stays behind; and two cars that meet slow down, each with two wheels
//!   on its verge.
//!
//! On the other roads, a car drives a one-way road one way, and no car
//! drives a street that is for people on foot.
//!
//! A route is ridden alone for now (`presence.rs`): the day riders share
//! one, these rules are to hold for each of them.
//!
//! A car's place is worked out from where it is on its line; what is
//! drawn glides after it and turns at the pace a car turns, so that a
//! junction is a bend and not a jump.

use std::sync::Arc;

use bevy::prelude::*;
use rustine_world::{Beside, Profile, ROAD_HALF_WIDTH, Route, Surface, Way};

use crate::Screen;
use crate::life::{Models, Path, Roadside, RouteLife, dice, spawn_car};
use crate::ride::RideSession;
use crate::route::Course;
use crate::scene::RiderMaterial;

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

/// The other roads of the route being ridden.
#[derive(Resource)]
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

/// Where a car is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    /// On one of the other roads: so far along it, towards its end
    /// (`way` 1) or its start (-1).
    Aside { road: u32, s: f32, way: f32 },
    /// On the rider's road: so far along it, the way the rider goes
    /// (`way` 1) or the other (-1).
    WithRider { d: f32, way: f32 },
}

#[derive(Component)]
struct Car {
    place: Place,
    /// How far to the right of the middle of the rider's road it is:
    /// only means something there.
    across: f32,
    /// A number of its own, and how many times it drew from it.
    seed: u32,
    rolls: u32,
    /// How fast it likes to go, compared with other cars.
    keenness: f32,
    /// Where what is drawn is: it glides to where the car is.
    shown: Option<Vec3>,
    /// Seconds for which that gliding is slow: just after a turning.
    settling: f32,
}

impl Car {
    fn roll(&mut self) -> f32 {
        self.rolls += 1;
        dice(self.seed, self.rolls)
    }
}

/// The other roads as lines on the ground, cut where they come up to the
/// rider's road.
fn roads(route: &Route, roadside: &Roadside) -> Vec<Road> {
    let mut found = Vec::new();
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
        for (k, pair) in way.points.windows(2).enumerate() {
            let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
            let pieces = (a.distance(b) / 6.0).ceil().max(1.0) as usize;
            // The last point of a piece is the first of the next.
            let last = usize::from(k + 2 == way.points.len());
            for piece in 0..pieces + last {
                let t = piece as f32 / pieces as f32;
                let at = a.lerp(b, t);
                if level && roadside.within(at, KEEP_OFF_M) {
                    stretches.push(std::mem::take(&mut stretch));
                    continue;
                }
                let y = match &way.heights {
                    Some(heights) if heights.len() == way.points.len() => {
                        heights[k] + (heights[k + 1] - heights[k]) * t
                    }
                    _ => route.grid.height(at.x, at.y),
                };
                stretch.push(Vec3::new(at.x, y + 0.1, at.y));
            }
        }
        stretches.push(stretch);
        for stretch in stretches {
            if let Some(path) = Path::new(stretch).filter(|path| path.length() > 30.0) {
                found.push(Road {
                    path,
                    // Slowly between the houses.
                    cruise: if motorway {
                        29.0
                    } else if way.street {
                        8.0
                    } else {
                        14.0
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
    fn of(route: Arc<Route>, roadside: &Roadside) -> Self {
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
                    .map(|(k, _)| k as f32 * step);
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
        // A loop has no end to come to.
        let on_it = self.route.closed || (0.0..=self.route.length).contains(&d);
        on_it && self.route.surface(f64::from(d)) == Surface::Paved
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

/// The rider, as cars see them.
#[derive(Clone, Copy)]
struct Rider {
    /// Metres along the road.
    d: f32,
    /// Metres to the right of its middle.
    across: f32,
    speed: f32,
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

fn enter(
    mut commands: Commands,
    course: Res<Course>,
    models: Res<Models>,
    material: Res<RiderMaterial>,
) {
    let Some(route) = course.route.clone() else {
        return;
    };
    let roadside = Roadside::of(&route);
    let network = Network::of(route.clone(), &roadside);
    let (mut aside, mut with_rider) = (0, 0);
    // On the other roads: more of them, and faster, on a motorway.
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
            spawn(&mut commands, &models, &material.0, place, seed);
            aside += 1;
        }
    }
    // On the rider's road, where it is one for cars: one every kilometre
    // and a half or so, both ways.
    let wanted = ((route.length / 1500.0).ceil() as u32).min(14);
    for k in 0..wanted {
        let seed = k.wrapping_mul(977) ^ 0xca75;
        let d = dice(seed, 74) * route.length;
        // Not on top of a rider who starts.
        if !network.paved(d) || d < 120.0 {
            continue;
        }
        let way = if dice(seed, 75) < 0.6 { -1.0 } else { 1.0 };
        spawn(
            &mut commands,
            &models,
            &material.0,
            Place::WithRider { d, way },
            seed,
        );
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
    commands.insert_resource(network);
}

fn spawn(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    place: Place,
    seed: u32,
) {
    let across = match place {
        Place::WithRider { way, .. } => way * LANE_M,
        Place::Aside { .. } => 0.0,
    };
    let car = Car {
        place,
        across,
        seed,
        rolls: 0,
        keenness: 0.85 + 0.3 * dice(seed, 76),
        shown: None,
        settling: 0.0,
    };
    spawn_car(commands, models, material, (RouteLife, car), seed);
}

fn leave(mut commands: Commands) {
    commands.remove_resource::<Network>();
}

/// A car at the end of its road: what it does there.
fn at_an_end(network: &Network, car: &mut Car, road: u32, end: u8, rider: Option<Rider>) -> Place {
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
            // Gives way: not onto the road while the rider is near.
            let near = rider.is_some_and(|rider| rider.keeps_off(network.ahead(rider.d, d)));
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

fn drive(
    time: Res<Time>,
    screen: Res<State<Screen>>,
    session: Res<RideSession>,
    network: Option<Res<Network>>,
    mut cars: Query<(&mut Car, &mut Transform)>,
) {
    let Some(network) = network else {
        return;
    };
    let dt = time.delta_secs().min(0.1);
    let rider = (*screen.get() == Screen::Ride).then(|| Rider {
        d: session.motion.distance_m as f32,
        across: session.lateral_m - ROAD_HALF_WIDTH,
        speed: session.motion.speed_mps,
    });
    // Whether a car comes the other way just in front of the rider: what
    // one that would overtake looks at.
    let oncoming = rider.is_some_and(|rider| {
        cars.iter().any(|(car, _)| match car.place {
            Place::WithRider { d, way } if way < 0.0 => {
                (0.0..130.0).contains(&network.ahead(rider.d, d))
            }
            _ => false,
        })
    });
    // The cars on the rider's road, for those behind them: where, and
    // which way they go.
    let on_the_road: Vec<(f32, f32)> = cars
        .iter()
        .filter_map(|(car, _)| match car.place {
            Place::WithRider { d, way } => Some((d, way)),
            Place::Aside { .. } => None,
        })
        .collect();
    for (mut car, mut transform) in &mut cars {
        car.settling = (car.settling - dt).max(0.0);
        match car.place {
            Place::Aside { road, s, way } => {
                let line = &network.roads[road as usize];
                let length = line.path.length();
                let through = |end: End| match end {
                    End::Junction(junction) => network.junctions[junction as usize].len() == 2,
                    _ => false,
                };
                let (to_start, to_end) = (s, length - s);
                let speed = (line.cruise * car.keenness)
                    .min(pace_by(line.ends[0], through(line.ends[0]), to_start))
                    .min(pace_by(line.ends[1], through(line.ends[1]), to_end));
                let s = s + way * speed * dt;
                car.place = if s <= 0.0 && way < 0.0 {
                    at_an_end(&network, &mut car, road, 0, rider)
                } else if s >= length && way > 0.0 {
                    at_an_end(&network, &mut car, road, 1, rider)
                } else {
                    Place::Aside {
                        road,
                        s: s.clamp(0.0, length),
                        way,
                    }
                };
            }
            Place::WithRider { d, way } => {
                let cruise = 16.0 * car.keenness;
                let lane = network.lane(d);
                let (mut wanted, mut speed) = match rider {
                    Some(rider) => manners(
                        way,
                        cruise,
                        network.ahead(rider.d, d),
                        rider,
                        oncoming,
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
                            && (0.0..40.0).contains(&(network.ahead(d, *theirs) * way))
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
                    .map(|(theirs, _)| network.ahead(d, *theirs) * way)
                    .filter(|gap| *gap > 0.1)
                    .fold(f32::MAX, f32::min);
                let speed = speed * ((gap - 8.0) / 12.0).clamp(0.0, 1.0);
                let speed = speed.min(6.0 + (2.5 - car.settling) * 6.0);
                // Across the road at the pace a car changes lane.
                car.across += (wanted - car.across).clamp(-1.8 * dt, 1.8 * dt);
                let mut next = d + way * speed * dt;
                let length = network.route.length;
                let mut way = way;
                if network.route.closed {
                    next = next.rem_euclid(length);
                }
                let near = rider.is_some_and(|rider| rider.keeps_off(network.ahead(rider.d, next)));
                // Off the road at a turning, some of the time, and never
                // across a rider who is close.
                let turning = network.turning_between(d, next).filter(|(road, end)| {
                    (d - next).abs() < 50.0 && !near && network.may_enter(*road, *end)
                });
                if let Some((road, end)) = turning.filter(|_| car.roll() < 0.3) {
                    let length = network.roads[road as usize].path.length();
                    car.settling = 2.5;
                    car.place = Place::Aside {
                        road,
                        s: if end == 0 { 0.0 } else { length },
                        way: if end == 0 { 1.0 } else { -1.0 },
                    };
                } else {
                    // The end of the road, or of what is a road for cars:
                    // about turn.
                    if !network.paved(next + way * 25.0) {
                        way = -way;
                        next = d;
                    }
                    car.place = Place::WithRider { d: next, way };
                }
            }
        }
        let (at, forward) = network.pose(car.place, car.across);
        // What is drawn glides to where the car is: quickly, so that it
        // is there; slowly just after a turning, which is a bend.
        let pace = 9.0 - 6.8 * (car.settling / 2.5);
        let shown = match car.shown {
            Some(shown) if shown.distance(at) < 60.0 => shown.lerp(at, 1.0 - (-pace * dt).exp()),
            _ => at,
        };
        car.shown = Some(shown);
        transform.translation = shown;
        let facing = Transform::default().looking_to(forward, Vec3::Y).rotation;
        transform.rotation = transform.rotation.slerp(facing, 1.0 - (-3.5 * dt).exp());
    }
}

pub struct TrafficPlugin;

impl Plugin for TrafficPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Ride), enter.after(crate::route::enter))
            .add_systems(OnExit(Screen::Ride), leave)
            .add_systems(Update, drive.after(crate::ride::advance));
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
    fn a_car_takes_another_road_at_a_junction_and_turns_back_at_a_dead_end() {
        let network = crossroads();
        let mut taken = [0; 3];
        for seed in 0..40 {
            let mut car = car(seed);
            // Where the three roads meet: on to one of the two others,
            // from its start.
            match at_an_end(&network, &mut car, 0, 1, None) {
                Place::Aside { road, s, way } => {
                    taken[road as usize] += 1;
                    assert_eq!((s, way), (0.0, 1.0));
                }
                other => panic!("{other:?}"),
            }
            // Where a road leads nowhere: back the way it came.
            let length = network.roads[1].path.length();
            assert_eq!(
                at_an_end(&network, &mut car, 1, 1, None),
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
            let place = at_an_end(&network, &mut car, 0, 1, None);
            assert_eq!(
                place,
                Place::Aside {
                    road: 1,
                    s: 0.0,
                    way: 1.0
                }
            );
            let Place::Aside { road, .. } = at_an_end(&network, &mut car, 2, 0, None) else {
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
            assert_eq!(at_an_end(&network, &mut car, 0, 0, Some(rider)), waiting);
        }
        // A rider who comes fast is waited for from further away.
        let fast = Rider {
            d: 420.0,
            speed: 16.0,
            ..rider(2.0)
        };
        assert_eq!(at_an_end(&network, &mut car, 0, 0, Some(fast)), waiting);
        // The rider is well past: onto the road, in the lane of the way
        // it takes, and gently.
        let past = Rider {
            d: 700.0,
            ..rider(2.0)
        };
        match at_an_end(&network, &mut car, 0, 0, Some(past)) {
            Place::WithRider { d, way } => {
                assert!((d - 500.0).abs() < 5.0);
                assert_eq!(car.across, way * LANE_M);
                assert!(car.settling > 0.0);
            }
            other => panic!("{other:?}"),
        }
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
