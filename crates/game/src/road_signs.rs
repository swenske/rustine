//! The signs of the highway code along the route's road: a crossing for
//! those on foot, a hump, a tight bend ahead, give way or stop where a
//! road comes into it, no entry where one only comes out, a speed limit,
//! a school, traffic lights, and at a junction which way the next town
//! is, and how far. What the ground says places the first ones (what is
//! painted on the road, its bends, the ways that open onto it); the
//! speeds, the stops, the lights and the schools are OpenStreetMap's
//! (`Route::road_signs`). A direction is a true one: the roads are
//! followed from the junction, piece after piece, to the first town they
//! come to ([`Network`]).
//!
//! `poi.rs` finds each its place on the verge, clear of all else; here
//! they are chosen and drawn. A sign's face looks to local +z.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Line, MarkingKind, Mouth, RoadSignKind, Route, Way};

use crate::geometry::{FlatMesh, rgb};
use crate::life::right_of;
use crate::poi::Lettering;
use crate::route::paved_beside;
use crate::tr;

const RED: u32 = 0xc2202b;
const WHITE: u32 = 0xf4f2ec;
const BLUE: u32 = 0x1f56a8;
const DARK: u32 = 0x1d1d1f;
const BACK: u32 = 0x8c9196;

/// A sign: what its face shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Face {
    /// People cross here.
    Crossing,
    /// A hump, or a raised table.
    Hump,
    /// A bend ahead to the right, or to the left; the first of several.
    Bend {
        right: bool,
        several: bool,
    },
    GiveWay,
    Stop,
    NoEntry,
    OneWay,
    Limit(u32),
    School,
    /// Traffic lights, on their post.
    Lights,
    /// Towns by the road to the right, or to the left: each name, and how
    /// far, kilometres.
    Towards {
        right: bool,
        towns: Vec<(String, u32)>,
    },
}

/// A sign and where it goes: by a point of the road's edge, for whoever
/// rides the route (`along`) or comes the other way; or at a spot of its
/// own, its face looking so, a few metres `back` where there is no room.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    Beside { k: usize, along: bool },
    At { at: Vec2, looks: Vec2, back: Vec2 },
}

impl Face {
    /// What it is, for the log.
    pub fn kind(&self) -> &'static str {
        match self {
            Face::Crossing => "crossings",
            Face::Hump => "humps",
            Face::Bend { .. } => "bends",
            Face::GiveWay => "give way",
            Face::Stop => "stop",
            Face::NoEntry => "no entry",
            Face::OneWay => "one way",
            Face::Limit(_) => "limits",
            Face::School => "schools",
            Face::Lights => "traffic lights",
            Face::Towards { .. } => "directions",
        }
    }

    /// Half its width.
    pub fn half(&self) -> f32 {
        match self {
            Face::Towards { towns, .. } => plate_wide(towns) / 2.0,
            Face::Lights => 0.2,
            _ => 0.42,
        }
    }

    /// Draws it, its post's foot at `foot`, turned by `turn`; its words.
    pub fn draw(&self, m: &mut FlatMesh, foot: Vec3, turn: f32) -> Vec<Lettering> {
        let mut board = Board::new(m, foot, turn);
        let up = 2.25;
        match self {
            Face::Crossing => {
                board.post(up);
                board.shape(&square(up, 0.35), BLUE, 0);
                board.shape(&triangle(up - 0.04, 0.6, true), WHITE, 1);
                board.walker(0.02, up - 0.06, 0.3);
            }
            Face::Hump => {
                board.post(up);
                board.shape(&square(up, 0.35), BLUE, 0);
                board.shape(&triangle(up - 0.04, 0.6, true), WHITE, 1);
                let hump: Vec<Vec2> = (0..=6)
                    .map(|n| {
                        let a = std::f32::consts::PI * n as f32 / 6.0;
                        Vec2::new(a.cos() * 0.14, up - 0.17 + a.sin() * 0.09)
                    })
                    .collect();
                board.shape(&hump, DARK, 2);
            }
            Face::Bend { right, several } => {
                board.danger(up);
                let s = if *right { 1.0 } else { -1.0 };
                let way: &[(f32, f32)] = if *several {
                    &[
                        (-0.05, -0.17),
                        (-0.05, -0.08),
                        (0.06, -0.01),
                        (0.06, 0.05),
                        (-0.03, 0.12),
                    ]
                } else {
                    &[(-0.05, -0.17), (-0.05, -0.02), (0.0, 0.04), (0.09, 0.06)]
                };
                let points: Vec<Vec2> = way
                    .iter()
                    .map(|(x, y)| Vec2::new(x * s, up + y - 0.02))
                    .collect();
                for pair in points.windows(2) {
                    board.stroke(pair[0], pair[1], 0.055, DARK, 2);
                }
                if let [.., before, last] = points[..] {
                    let on = (last - before).normalize_or(Vec2::Y);
                    let side = on.perp() * 0.06;
                    board.shape(&[last + side, last - side, last + on * 0.08], DARK, 2);
                }
            }
            Face::School => {
                board.danger(up);
                board.walker(-0.07, up - 0.05, 0.25);
                board.walker(0.08, up - 0.07, 0.21);
            }
            Face::GiveWay => {
                board.post(up);
                board.shape(&triangle(up, 0.85, false), RED, 0);
                board.shape(&triangle(up, 0.58, false), WHITE, 1);
            }
            Face::Stop => {
                board.post(up);
                board.shape(&round(up, 0.42, 8), WHITE, 0);
                board.shape(&round(up, 0.39, 8), RED, 1);
                return vec![board.words("STOP".to_string(), 0.0, up, 0.62, 0.24, WHITE)];
            }
            Face::NoEntry => {
                board.post(up);
                board.shape(&round(up, 0.4, 20), WHITE, 0);
                board.shape(&round(up, 0.375, 20), RED, 1);
                board.stroke(Vec2::new(-0.27, up), Vec2::new(0.27, up), 0.13, WHITE, 2);
            }
            Face::OneWay => {
                board.post(up);
                board.shape(&square(up, 0.33), BLUE, 0);
                board.stroke(
                    Vec2::new(0.0, up - 0.22),
                    Vec2::new(0.0, up + 0.06),
                    0.1,
                    WHITE,
                    1,
                );
                board.shape(
                    &[
                        Vec2::new(-0.15, up + 0.04),
                        Vec2::new(0.15, up + 0.04),
                        Vec2::new(0.0, up + 0.23),
                    ],
                    WHITE,
                    1,
                );
            }
            Face::Limit(speed) => {
                board.post(up);
                board.shape(&round(up, 0.4, 20), RED, 0);
                board.shape(&round(up, 0.31, 20), WHITE, 1);
                return vec![board.words(speed.to_string(), 0.0, up, 0.5, 0.34, DARK)];
            }
            Face::Lights => {
                board.post(3.0);
                board.box_at(Vec3::new(0.0, 2.75, 0.02), Vec3::new(0.15, 0.42, 0.1), DARK);
                for (y, color) in [(3.0, 0x4a1a1c), (2.75, 0x4a3a16), (2.5, 0x33d67a)] {
                    board.shape_at(&round(y, 0.09, 12), color, 0.125);
                }
            }
            Face::Towards { right, towns } => {
                let wide = plate_wide(towns);
                let high = 0.44;
                let top = 1.75 + high * towns.len() as f32;
                for x in [-wide * 0.3, wide * 0.3] {
                    board.box_at(
                        Vec3::new(x, top / 2.0 - 0.15, -0.05),
                        Vec3::new(0.035, top / 2.0 + 0.15, 0.03),
                        BACK,
                    );
                }
                let s = if *right { 1.0 } else { -1.0 };
                let mut words = Vec::new();
                for (n, (name, km)) in towns.iter().enumerate() {
                    let y = top - high * (n as f32 + 0.5);
                    let arrow = |more: f32| {
                        let (w, h) = (wide / 2.0 - more, high / 2.0 - 0.02 - more);
                        [
                            Vec2::new(-w * s, y - h),
                            Vec2::new((w - 0.16) * s, y - h),
                            Vec2::new(w * s, y),
                            Vec2::new((w - 0.16) * s, y + h),
                            Vec2::new(-w * s, y + h),
                        ]
                    };
                    board.shape(&arrow(0.0), DARK, 0);
                    board.shape(&arrow(0.02), WHITE, 1);
                    let text = tr!("shop.towards", town = name.as_str(), km = km);
                    words.push(board.words(text, -0.06 * s, y, wide - 0.4, 0.26, DARK));
                }
                return words;
            }
        }
        Vec::new()
    }
}

/// How wide the plates of a direction are.
fn plate_wide(towns: &[(String, u32)]) -> f32 {
    let longest = towns
        .iter()
        .map(|(name, _)| name.chars().count() + 4)
        .max()
        .unwrap_or(0);
    (longest as f32 * 0.14 + 0.5).clamp(1.2, 3.0)
}

/// A sign being drawn: shapes laid one over the other on its face.
struct Board<'a> {
    m: &'a mut FlatMesh,
    foot: Vec3,
    turn: Quat,
    angle: f32,
}

impl<'a> Board<'a> {
    fn new(m: &'a mut FlatMesh, foot: Vec3, angle: f32) -> Self {
        Self {
            m,
            foot,
            turn: Quat::from_rotation_y(angle),
            angle,
        }
    }

    fn at(&self, p: Vec2, z: f32) -> Vec3 {
        self.foot + self.turn * Vec3::new(p.x, p.y, z)
    }

    fn box_at(&mut self, middle: Vec3, half: Vec3, color: u32) {
        let at = self.foot + self.turn * middle;
        self.m.cuboid(at, half, self.turn, rgb(color));
    }

    /// Its post, up to behind a face whose middle is so high.
    fn post(&mut self, up: f32) {
        self.box_at(
            Vec3::new(0.0, up / 2.0, -0.05),
            Vec3::new(0.03, up / 2.0 + 0.3, 0.03),
            BACK,
        );
    }

    /// A convex shape, the `layer`th on the face; the first has its back.
    fn shape(&mut self, points: &[Vec2], color: u32, layer: u32) {
        if layer == 0 {
            let out = self.turn * Vec3::NEG_Z;
            for k in 1..points.len() - 1 {
                let [a, b, c] = [points[0], points[k], points[k + 1]].map(|p| self.at(p, -0.012));
                self.m.tri_facing(a, b, c, out, rgb(BACK));
            }
        }
        self.shape_at(points, color, 0.012 * layer as f32);
    }

    fn shape_at(&mut self, points: &[Vec2], color: u32, z: f32) {
        let out = self.turn * Vec3::Z;
        for k in 1..points.len() - 1 {
            let [a, b, c] = [points[0], points[k], points[k + 1]].map(|p| self.at(p, z));
            self.m.tri_facing(a, b, c, out, rgb(color));
        }
    }

    fn stroke(&mut self, a: Vec2, b: Vec2, wide: f32, color: u32, layer: u32) {
        let side = (b - a).normalize_or(Vec2::Y).perp() * wide / 2.0;
        self.shape_at(
            &[a - side, a + side, b + side, b - side],
            color,
            0.012 * layer as f32,
        );
    }

    /// The triangle that says danger, on its post.
    fn danger(&mut self, up: f32) {
        self.post(up);
        self.shape(&triangle(up, 0.9, true), RED, 0);
        self.shape(&triangle(up, 0.63, true), WHITE, 1);
    }

    /// Somebody who walks, `high` from foot to head, their middle at
    /// (`x`, `y`).
    fn walker(&mut self, x: f32, y: f32, high: f32) {
        let p = |a: f32, b: f32| Vec2::new(x + a * high, y + b * high);
        self.shape(&round_at(p(0.06, 0.42), high * 0.1, 8), DARK, 2);
        for (a, b, wide) in [
            (p(0.04, 0.3), p(-0.02, -0.05), 0.17),
            (p(-0.02, -0.05), p(0.16, -0.5), 0.1),
            (p(-0.02, -0.05), p(-0.2, -0.48), 0.1),
            (p(0.03, 0.25), p(0.24, 0.02), 0.07),
            (p(0.03, 0.25), p(-0.19, 0.04), 0.07),
        ] {
            self.stroke(a, b, wide * high, DARK, 2);
        }
    }

    fn words(&self, text: String, x: f32, y: f32, wide: f32, high: f32, ink: u32) -> Lettering {
        let chars = text.chars().count().max(1) as f32;
        Lettering {
            at: self.at(Vec2::new(x, y), 0.03),
            turn: self.angle,
            letter_m: high.min(wide / (chars * 0.7)),
            text,
            ink,
            wide_m: wide,
        }
    }
}

fn square(y: f32, half: f32) -> [Vec2; 4] {
    [
        Vec2::new(-half, y - half),
        Vec2::new(half, y - half),
        Vec2::new(half, y + half),
        Vec2::new(-half, y + half),
    ]
}

fn triangle(y: f32, side: f32, up: bool) -> [Vec2; 3] {
    crate::roundabout::triangle(0.0, y, side, up)
}

fn round(y: f32, radius: f32, sides: u32) -> Vec<Vec2> {
    round_at(Vec2::new(0.0, y), radius, sides)
}

/// A polygon of so many sides, one of them level.
fn round_at(middle: Vec2, radius: f32, sides: u32) -> Vec<Vec2> {
    (0..sides)
        .map(|n| {
            let a = (n as f32 + 0.5) / sides as f32 * std::f32::consts::TAU;
            middle + Vec2::from_angle(a) * radius
        })
        .collect()
}

/// How far before a bend, a hump or a school its sign stands, metres.
const BEND_AHEAD_M: f32 = 90.0;
const SCHOOL_AHEAD_M: f32 = 50.0;
/// Bends closer than this to each other are one sign's.
const SEVERAL_M: f32 = 180.0;
/// How near a road's mouth a stop or a give way of the data is its own.
const ITS_OWN_M: f32 = 25.0;
/// How far a town is signed from at most.
const TOWN_FAR_M: f32 = 9000.0;

/// The signs of a route and where each goes, `bends`: the tight bends of
/// its road (from a point to another, and whether it turns right).
pub fn signs(route: &Route, line: &Line, bends: &[(usize, usize, bool)]) -> Vec<(Face, Spot)> {
    let mut out = Vec::new();
    if route.session {
        return out;
    }
    let n = route.line.len();
    let step = route.step().max(0.5);
    let index = |k: isize| {
        if route.closed {
            Some(k.rem_euclid(n as isize) as usize)
        } else {
            (0..n as isize).contains(&k).then_some(k as usize)
        }
    };
    let points = |m: f32| (m / step).round() as isize;
    // None on a track: nobody signs one.
    let paved =
        |k: usize| route.surfaces[k.min(route.surfaces.len() - 1)] == rustine_world::Surface::Paved;
    let mut beside = |face: Face, k: isize, along: bool| {
        if let Some(k) = index(k).filter(|k| paved(*k)) {
            out.push((face, Spot::Beside { k, along }));
        }
    };
    // What is painted on the road, for both ways.
    for marking in &route.markings {
        let k = points(marking.at);
        let (face, before) = match marking.kind {
            MarkingKind::Crossing => (Face::Crossing, points(3.0).max(1)),
            MarkingKind::Table | MarkingKind::Bump => (Face::Hump, points(5.0).max(1)),
            MarkingKind::Other => continue,
        };
        beside(face.clone(), k - before, true);
        beside(face, k + before, false);
    }
    // The bends, out in the country.
    let mut last: Option<usize> = None;
    for (n, &(first, end, right)) in bends.iter().enumerate() {
        let of_the_last =
            last.is_some_and(|end| ((first - end.min(first)) as f32) * step < SEVERAL_M);
        last = Some(end);
        if of_the_last || route.street_at(first) {
            continue;
        }
        let several = bends
            .get(n + 1)
            .is_some_and(|(next, _, _)| (next.saturating_sub(end)) as f32 * step < SEVERAL_M);
        beside(
            Face::Bend { right, several },
            first as isize - points(BEND_AHEAD_M),
            true,
        );
    }
    // What OpenStreetMap says of the road itself.
    for sign in &route.road_signs {
        let Some((d, k, _)) = line.off(sign.x, sign.z) else {
            continue;
        };
        let k = k as isize;
        match sign.kind {
            RoadSignKind::Limit if d < 12.0 => {
                if let Some(speed) = sign.number.filter(|speed| (5..=130).contains(speed)) {
                    beside(Face::Limit(speed), k, true);
                }
            }
            RoadSignKind::School => beside(Face::School, k - points(SCHOOL_AHEAD_M), true),
            RoadSignKind::Lights if d < 12.0 => beside(Face::Lights, k - points(5.0), true),
            _ => {}
        }
    }
    drop(beside);
    // Where other roads open onto it.
    let mut network: Option<Network> = None;
    let mut signed: Vec<(String, usize)> = Vec::new();
    for mouth in &route.mouths {
        let way = &route.ways[mouth.way];
        if way.kind != Way::ROAD
            || way.parking
            || way.foot
            || way.width < 2.9
            || !paved(mouth.index)
            || !crate::route::opens(route, mouth)
            || route
                .roundabouts
                .iter()
                .any(|ring| crate::roundabout::on_a_ring(ring, way))
        {
            continue;
        }
        let (at, away) = (Vec2::from(mouth.at), Vec2::from(mouth.away));
        let flows = flows_out(way, at, away);
        // On the right of who looks along `ahead`, beside the band of the
        // way, where its pavement ends.
        let pavement = if paved_beside(way) {
            crate::route::WAY_PAVEMENT_M
        } else {
            0.0
        };
        let on_its_right = |ahead: Vec2, out: f32| {
            Vec2::from(mouth.throat) + away * out + right_of(ahead) * (mouth.half + pavement + 0.75)
        };
        let said = |kind: RoadSignKind| {
            route.road_signs.iter().any(|sign| {
                sign.kind == kind
                    && Vec2::new(sign.x, sign.z).distance(at) < ITS_OWN_M
                    && (Vec2::new(sign.x, sign.z) - at).dot(away) > 0.0
            })
        };
        if flows != Some(true) {
            let face = if said(RoadSignKind::Stop) {
                Some(Face::Stop)
            } else if said(RoadSignKind::GiveWay)
                || (!route.street_at(mouth.index) && way.width >= 4.0)
            {
                Some(Face::GiveWay)
            } else {
                None
            };
            if let Some(face) = face {
                let at = on_its_right(-away, 1.5);
                out.push((
                    face,
                    Spot::At {
                        at,
                        looks: away,
                        back: away,
                    },
                ));
            }
        }
        match flows {
            Some(false) => out.push((
                Face::NoEntry,
                Spot::At {
                    at: on_its_right(away, 1.0),
                    looks: -away,
                    back: away,
                },
            )),
            Some(true) => out.push((
                Face::OneWay,
                Spot::At {
                    at: on_its_right(away, 1.0),
                    looks: -away,
                    back: away,
                },
            )),
            None => {}
        }
        // Which way the next town is, by a road of two lanes.
        if route.places.is_empty()
            || flows == Some(false)
            || way.width < 4.5
            || way.lanes.is_some_and(|lanes| lanes < 2)
        {
            continue;
        }
        let network = network.get_or_insert_with(|| Network::of(route, line));
        if let Some((town, far)) = network.town_by(route, mouth) {
            let name = &route.places[town].name;
            // Not the same town at one junction after another.
            let near = (1500.0 / step) as usize;
            if signed
                .iter()
                .any(|(other, k)| other == name && mouth.index.abs_diff(*k) < near)
            {
                continue;
            }
            signed.push((name.clone(), mouth.index));
            let km = (far / 1000.0).round().max(1.0) as u32;
            let before = mouth.points.0 as isize - points(6.0).max(1);
            if let Some(k) = index(before).filter(|k| paved(*k)) {
                out.push((
                    Face::Towards {
                        right: mouth.side > 0.0,
                        towns: vec![(name.clone(), km)],
                    },
                    Spot::Beside { k, along: true },
                ));
            }
        }
    }
    out
}

/// Which way cars go on a one-way road where it opens onto the route's at
/// `at`: whether away from it; None both ways.
fn flows_out(way: &Way, at: Vec2, away: Vec2) -> Option<bool> {
    if way.oneway == 0 {
        return None;
    }
    let nearest = way.points.windows(2).min_by(|p, q| {
        let d = |pair: &[[f32; 2]]| {
            crate::route::to_segment(at, Vec2::from(pair[0]), Vec2::from(pair[1]))
        };
        d(p).total_cmp(&d(q))
    })?;
    let runs = (Vec2::from(nearest[1]) - Vec2::from(nearest[0])) * f32::from(way.oneway);
    Some(runs.dot(away) > 0.0)
}

/// By where they end, to the half metre: how long each road that ends there
/// is, and where it ends the other way.
type Ends = HashMap<(i32, i32), Vec<(f32, Vec2)>>;

/// The other roads of a route, joined where their pieces end together.
struct Network {
    ends: Ends,
    /// The ends that are on the route's own road: nothing goes on there.
    on_route: std::collections::HashSet<(i32, i32)>,
}

impl Network {
    fn square(p: Vec2) -> (i32, i32) {
        ((p.x * 2.0).round() as i32, (p.y * 2.0).round() as i32)
    }

    fn of(route: &Route, line: &Line) -> Self {
        let mut ends: Ends = HashMap::new();
        let mut on_route = std::collections::HashSet::new();
        for way in &route.ways {
            let (Some(a), Some(b)) = (way.points.first(), way.points.last()) else {
                continue;
            };
            if way.kind != Way::ROAD || way.foot || way.parking {
                continue;
            }
            let (a, b) = (Vec2::from(*a), Vec2::from(*b));
            let length = way
                .points
                .windows(2)
                .map(|pair| Vec2::from(pair[0]).distance(Vec2::from(pair[1])))
                .sum();
            for (from, to) in [(a, b), (b, a)] {
                ends.entry(Self::square(from))
                    .or_default()
                    .push((length, to));
                if line
                    .off(from.x, from.y)
                    .is_some_and(|(d, k, _)| d < route.half_width_at(k) + 1.0)
                {
                    on_route.insert(Self::square(from));
                }
            }
        }
        Self { ends, on_route }
    }

    /// The first town the road of a mouth comes to, away from the route,
    /// and how far, by the shortest way.
    fn town_by(&self, route: &Route, mouth: &Mouth) -> Option<(usize, f32)> {
        const IN_TOWN_M: f32 = 350.0;
        let way = &route.ways[mouth.way];
        let at = Vec2::from(mouth.at);
        // Its other end, on the side it opens to.
        let (a, b) = (
            Vec2::from(*way.points.first()?),
            Vec2::from(*way.points.last()?),
        );
        let away = Vec2::from(mouth.away);
        let far = if (a - at).dot(away) > (b - at).dot(away) {
            a
        } else {
            b
        };
        let here = Vec2::from([route.line[mouth.index][0], route.line[mouth.index][1]]);
        let towns: Vec<(usize, Vec2)> = route
            .places
            .iter()
            .enumerate()
            .filter(|(_, place)| place.importance <= 2)
            .map(|(n, place)| (n, Vec2::new(place.x, place.z)))
            // Not the one the junction is in.
            .filter(|(_, p)| p.distance(here) > 2.0 * IN_TOWN_M && p.distance(here) < TOWN_FAR_M)
            .collect();
        let mut best: HashMap<(i32, i32), u32> = HashMap::new();
        let mut todo = BinaryHeap::new();
        let mut spots = vec![far];
        todo.push((Reverse(at.distance(far) as u32), 0usize));
        while let Some((Reverse(gone), spot)) = todo.pop() {
            let p = spots[spot];
            let square = Self::square(p);
            if gone as f32 > TOWN_FAR_M || best.get(&square).is_some_and(|least| *least <= gone) {
                continue;
            }
            best.insert(square, gone);
            if let Some((town, _)) = towns.iter().find(|(_, q)| q.distance(p) < IN_TOWN_M) {
                return Some((*town, gone as f32));
            }
            if self.on_route.contains(&square) {
                continue;
            }
            for (length, to) in self.ends.get(&square).into_iter().flatten() {
                spots.push(*to);
                todo.push((Reverse(gone + *length as u32), spots.len() - 1));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::village;
    use rustine_world::Place;

    fn all(route: &Route) -> Vec<(Face, Spot)> {
        signs(route, &Line::of(route), &crate::poi::tight_bends(route))
    }

    #[test]
    fn a_village_has_the_signs_its_road_and_openstreetmap_say() {
        // Its crossing and its raised table, for both ways; the stop where
        // the side street comes in, the school, the limit.
        let route = village();
        let found = all(&route);
        let count = |face: &Face| found.iter().filter(|(f, _)| f == face).count();
        assert_eq!(count(&Face::Crossing), 2);
        assert_eq!(count(&Face::Hump), 2);
        assert_eq!(count(&Face::School), 1);
        assert_eq!(count(&Face::Limit(30)), 1);
        assert_eq!(count(&Face::Stop), 1);
        // The stop speaks to who comes out of the side street: it looks up
        // it, away from the route.
        let line = Line::of(&route);
        let stop = found.iter().find(|(f, _)| *f == Face::Stop).unwrap();
        let Spot::At { at, looks, .. } = stop.1 else {
            panic!("{stop:?}");
        };
        let off = |p: Vec2| line.off(p.x, p.y).map_or(f32::MAX, |(d, ..)| d);
        assert!(off(at + looks * 4.0) > off(at));
        // A road made for a session has none.
        let mut session = route.clone();
        session.session = true;
        assert!(all(&session).is_empty());
    }

    #[test]
    fn a_direction_is_that_of_the_town_its_road_goes_to() {
        // A town 2 km up a road that starts at the end of the side street,
        // and a nearer one no road goes to.
        let mut route = village();
        let mouth = route
            .mouths
            .iter()
            .find(|mouth| paved_beside(&route.ways[mouth.way]))
            .cloned()
            .unwrap();
        let away = Vec2::from(mouth.away);
        let way = &mut route.ways[mouth.way];
        (way.width, way.lanes) = (5.5, Some(2));
        let at = Vec2::from(mouth.at);
        let ends = [way.points[0], way.points[way.points.len() - 1]].map(Vec2::from);
        let far = if (ends[0] - at).dot(away) > (ends[1] - at).dot(away) {
            ends[0]
        } else {
            ends[1]
        };
        let mut on = way.clone();
        let town = far + away * 2000.0;
        on.points = vec![far.into(), town.into()];
        route.ways.push(on);
        let place = |name: &str, p: Vec2| Place {
            name: name.to_string(),
            x: p.x,
            z: p.y,
            importance: 2,
        };
        route.places = vec![
            place("Ailleurs", at + away.perp() * 1500.0),
            place("Bout-de-Route", town),
        ];
        let towards: Vec<String> = all(&route)
            .into_iter()
            .filter_map(|(face, _)| match face {
                Face::Towards { towns, .. } => Some(towns[0].0.clone()),
                _ => None,
            })
            .collect();
        assert!(
            towards.contains(&"Bout-de-Route".to_string()),
            "{towards:?}"
        );
        assert!(!towards.contains(&"Ailleurs".to_string()));
    }

    #[test]
    fn every_sign_has_a_face_and_a_back() {
        for face in [
            Face::Crossing,
            Face::Hump,
            Face::Bend {
                right: true,
                several: false,
            },
            Face::GiveWay,
            Face::Stop,
            Face::NoEntry,
            Face::OneWay,
            Face::Limit(50),
            Face::School,
            Face::Lights,
            Face::Towards {
                right: true,
                towns: vec![("Vigny".to_string(), 3)],
            },
        ] {
            let mut m = FlatMesh::new();
            face.draw(&mut m, Vec3::ZERO, 0.0);
            let normals = m.normals();
            assert!(
                normals.iter().any(|n| n[2] > 0.9),
                "{face:?} from the front"
            );
            assert!(normals.iter().any(|n| n[2] < -0.9), "{face:?} from behind");
            assert!(m.triangle_count() < 260, "{face:?}: {}", m.triangle_count());
        }
    }
}
