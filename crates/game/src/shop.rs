//! The shops, the cafés and the restaurants of a street, behind their
//! windows: each has its front in the wall of the house it is in, as wide
//! as that leaves room for: a frame of painted wood (pilasters, a panel
//! under each window, its name on the fascia under a cornice, else what
//! it is), panes between slim bars and a glazed door, an awning over
//! some. The wall is open behind the panes (`route::building` leaves the
//! hole), onto a room as deep as the house and the ground allow, laid out
//! for its trade: a baker's counter under shelves of loaves, tables and a
//! bar, a butcher's white tiles, rails of clothes, shelves of books. The
//! room is lit from the evening, as the churches' glass is ([`Shops`]).
//! On the pavement, where there is room, what each puts out: crates of
//! fruit, buckets of flowers, a slate, a terrace (`poi.rs`).
//!
//! Placed the same at every ride, with numbers drawn from positions.

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Building, Line, Poi, PoiKind, Route, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::i18n::t;
use crate::life::{dice, facing, pen, person, pick};
use crate::poi::{CREAM, Lettering};
use crate::route::{Corridor, GLASS, Walls, brighten, to_segment, twice_area, walls_of};

/// Up to how far from the road's middle a front is looked for, and how
/// far from a point of interest its house may be, metres.
const FRONT_M: f32 = 45.0;
const HOUSE_M: f32 = 12.0;
/// How wide a front is, at least and at most, and how much wall is left
/// at each end of it.
const WIDE_M: (f32, f32) = (2.4, 5.0);
const PIER_M: f32 = 0.35;
/// How high its panes go over its floor, and its fascia over them.
const HEAD_M: f32 = 2.5;
const LOWEST_HEAD_M: f32 = 1.95;
const FASCIA_M: f32 = 0.5;
/// How deep a room is, at least and at most.
const DEEP_M: (f32, f32) = (0.6, 3.6);
/// How high the panel under a window is, how wide a door.
const PANEL_M: f32 = 0.5;
const DOOR_M: f32 = 0.95;
/// How far out of the wall its woodwork stands, and how far into it its
/// panes are.
const PROUD_M: f32 = 0.09;
const PANES_IN_M: f32 = 0.08;
/// How wide a letter of a name is, for each metre it is high.
const LETTER_WIDE: f32 = 0.7;

/// A hole a front leaves in the wall of a house: from `a` to `b` along
/// it, from `bottom` to `top` above the sea (`open`: onto a room; else the
/// wall is whole behind its panes); up to `sign`, nothing else is on the
/// wall there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hole {
    pub a: Vec2,
    pub b: Vec2,
    pub bottom: f32,
    pub top: f32,
    pub sign: f32,
    pub open: bool,
}

/// A front in its place.
#[derive(Debug, Clone)]
pub(crate) struct Front {
    /// Which point of interest of the route, and which building.
    pub poi: usize,
    pub house: usize,
    /// The middle of its foot on the wall, at its floor's height, the way
    /// along the wall and out of it, and half its width.
    pub foot: Vec3,
    pub along: Vec2,
    pub out: Vec2,
    pub half: f32,
    /// How high its panes go, whether its fascia has room over them, and
    /// how deep its room is (0: none).
    pub head: f32,
    pub fascia: bool,
    pub deep: f32,
    /// How far its floor is up from the pavement, and from the lowest of
    /// it, where that slopes: the steps to its door.
    pub up: f32,
    pub drop: f32,
    /// How far its wall is from the asphalt before it, and from what
    /// people walk on beside that.
    pub asphalt: f32,
    pub pavement: f32,
}

/// What a wall looks onto: how far the asphalt is and how far what people
/// walk on beside it, whether it is the route's own road.
struct Before {
    asphalt: f32,
    pavement: f32,
    route: bool,
}

/// What a point of a wall that looks out along `out` faces: the route's
/// road, else another street near it.
fn before(route: &Route, line: &Line, ways: &Ways, p: Vec2, out: Vec2) -> Option<Before> {
    let faces = |toward: Vec2| out.dot(toward) >= 0.6;
    if let Some((d, k, away)) = line.off(p.x, p.y) {
        let toward = -Vec2::from(away);
        if d <= FRONT_M && faces(toward) {
            let beside = route.beside(k);
            let taken = [
                beside.edge + route.shoulder_at(k),
                beside.walk.1,
                beside.park.map_or(0.0, |park| park.1),
            ]
            .into_iter()
            .fold(0.0, f32::max);
            return Some(Before {
                asphalt: d - route.half_width_at(k),
                pavement: d - taken,
                route: true,
            });
        }
    }
    // Another street, out in front of it.
    const REACH_M: f32 = 15.0;
    let ahead = p + out * 3.0;
    let (depth, away, _) = ways.intrusion(ahead.x, ahead.y, |way| {
        (way.kind == Way::ROAD && way.heights.is_none() && !way.parking)
            .then_some(way.width / 2.0 + REACH_M)
    })?;
    let toward = -Vec2::from(away);
    let asphalt = REACH_M - depth + 3.0 * out.dot(toward);
    // Nor one that runs under the wall, or behind it.
    (faces(toward) && asphalt > 0.4).then_some(Before {
        asphalt,
        pavement: (asphalt - crate::route::WAY_PAVEMENT_M).max(0.0),
        route: false,
    })
}

impl Front {
    pub fn hole(&self) -> Hole {
        let flat = Vec2::new(self.foot.x, self.foot.z);
        Hole {
            a: flat - self.along * self.half,
            b: flat + self.along * self.half,
            bottom: self.foot.y,
            top: self.foot.y + self.head,
            sign: self.foot.y + self.head + if self.fascia { FASCIA_M + 0.15 } else { 0.0 },
            open: self.deep > 0.0,
        }
    }

    /// A point `s` along its wall from its middle, `out` of it, `up` over
    /// its floor.
    pub fn at(&self, s: f32, out: f32, up: f32) -> Vec3 {
        let p = self.along * s + self.out * out;
        self.foot + Vec3::new(p.x, up, p.y)
    }

    /// Its number, for what is drawn of it.
    fn seed(poi: &Poi) -> u32 {
        (poi.x.to_bits() ^ poi.z.to_bits().rotate_left(7)) >> 3
    }
}

fn inside(ring: &[Vec2], p: Vec2) -> bool {
    let mut hit = false;
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        if (a.y <= p.y) != (b.y <= p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            hit = !hit;
        }
    }
    hit
}

/// The fronts of a route's shops: each on the wall, facing the road, of
/// the house its point of interest is in or next to, clear of those
/// already on it.
pub(crate) fn fronts(route: &Route) -> Vec<Front> {
    let mut found: Vec<Front> = Vec::new();
    if !route.pois.iter().any(Poi::indoors) {
        return found;
    }
    let (line, road, ways) = (Line::of(route), Corridor::of(route), Ways::of(route));
    let mut houses: std::collections::HashMap<usize, Option<Walls>> = Default::default();
    for (n, poi) in route.pois.iter().enumerate() {
        if !poi.indoors() {
            continue;
        }
        let p = Vec2::new(poi.x, poi.z);
        // The house it is in, else the nearest.
        let house = route
            .buildings
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.2.len() >= 3
                    && !matches!(
                        b.0,
                        Building::CHURCH
                            | Building::CHAPEL
                            | Building::GREENHOUSE
                            | Building::SILO
                            | Building::BUNKER
                    )
                    && Vec2::from(b.2[0]).distance_squared(p) < 200.0 * 200.0
            })
            .map(|(k, b)| {
                let ring: Vec<Vec2> = b.2.iter().map(|c| Vec2::from(*c)).collect();
                let off = if inside(&ring, p) {
                    0.0
                } else {
                    crate::route::to_outline(&ring, p)
                };
                (off, k)
            })
            .filter(|(off, _)| *off <= HOUSE_M)
            .min_by(|x, y| x.0.total_cmp(&y.0));
        let Some((_, house)) = house else {
            continue;
        };
        let walls = houses
            .entry(house)
            .or_insert_with(|| walls_of(&route.grid, &road, &route.buildings[house]));
        if let Some(front) = walls
            .as_ref()
            .and_then(|walls| on_a_wall(route, &line, &ways, n, house, walls, &found))
        {
            found.push(front);
        }
    }
    found
}

/// The best place for the front of point of interest `n` on the walls of
/// its house.
fn on_a_wall(
    route: &Route,
    line: &Line,
    ways: &Ways,
    n: usize,
    house: usize,
    walls: &Walls,
    taken: &[Front],
) -> Option<Front> {
    let poi = &route.pois[n];
    let p = Vec2::new(poi.x, poi.z);
    let ring = &walls.ring;
    let turns = if twice_area(ring) >= 0.0 { 1.0 } else { -1.0 };
    let mut best: Option<(f32, Front)> = None;
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let length = a.distance(b);
        if length < WIDE_M.0 + 2.0 * PIER_M {
            continue;
        }
        let along = (b - a) / length;
        let out = Vec2::new(along.y, -along.x) * turns;
        let middle = (a + b) / 2.0;
        let Some(faces) = before(route, line, ways, middle, out) else {
            continue;
        };
        // Where along it: before the point, else as near as others leave
        // room, a narrower front if it takes one.
        let wanted = (p - a).dot(along);
        let others: Vec<(f32, f32)> = taken
            .iter()
            .filter(|other| other.house == house && other.along.dot(along).abs() > 0.999)
            .filter_map(|other| {
                let foot = Vec2::new(other.foot.x, other.foot.z);
                let s = (foot - a).dot(along);
                (to_segment(foot, a, b) < 0.1).then_some((s, other.half))
            })
            .collect();
        let room = length - 2.0 * PIER_M;
        let place = [room.min(WIDE_M.1), room.min(3.4), WIDE_M.0]
            .into_iter()
            .find_map(|wide| {
                let half = wide / 2.0;
                let (from, to) = (PIER_M + half, length - PIER_M - half);
                let first = wanted.clamp(from, to.max(from));
                (0..60)
                    .flat_map(|step| [first + step as f32 * 0.25, first - step as f32 * 0.25])
                    .find(|s| {
                        (from - 0.01..=to + 0.01).contains(s)
                            && others
                                .iter()
                                .all(|(other, reach)| (other - s).abs() > reach + half + 0.4)
                    })
                    .map(|s| (s, half))
            });
        let Some((s, half)) = place else {
            continue;
        };
        let foot = a + along * s;
        // The nearest to its street and to the point; the route's own road
        // before another as near.
        let score = faces.asphalt + 0.7 * foot.distance(p) + if faces.route { 0.0 } else { 3.0 };
        if best.as_ref().is_some_and(|(least, _)| *least <= score) {
            continue;
        }
        // Its floor over the pavement in front of it.
        let g = &route.grid;
        let (lowest, highest) = [-1.0f32, -0.5, 0.0, 0.5, 1.0]
            .into_iter()
            .map(|t| foot + along * (t * half) + out * 0.3)
            .map(|q| g.height(q.x, q.y))
            .fold((f32::MAX, f32::MIN), |(low, high), y| {
                (low.min(y), high.max(y))
            });
        let floor = highest + 0.05;
        // As deep as the house is, and as its floor is over the ground:
        // up a step or three where the ground rises behind the wall.
        let clear = |floor: f32, deep: f32| {
            [-1.0f32, 0.0, 1.0].into_iter().all(|t| {
                let q = foot + along * (t * half) - out * (deep + 0.25);
                inside(ring, q) && g.height(q.x, q.y) < floor - 0.02
            })
        };
        let deep_at = |floor: f32| {
            let steps = (1..=9).take_while(|step| clear(floor, *step as f32 * 0.4));
            steps.count() as f32 * 0.4
        };
        let up = [0.0f32, 0.17, 0.34, 0.51]
            .into_iter()
            .take_while(|up| *up == 0.0 || walls.eaves - floor - up > LOWEST_HEAD_M + 0.3)
            .max_by(|x, y| {
                // The first that is deep enough, else the deepest.
                let key = |up: f32| deep_at(floor + up).min(2.4) - 0.01 * up;
                key(*x).total_cmp(&key(*y))
            })
            .unwrap_or(0.0);
        let floor = floor + up;
        let deep = deep_at(floor);
        let deep = if deep < DEEP_M.0 {
            0.0
        } else {
            deep.min(DEEP_M.1)
        };
        let over = walls.eaves - floor;
        let fascia = over >= LOWEST_HEAD_M + FASCIA_M + 0.25;
        let head = HEAD_M.min(over - if fascia { FASCIA_M + 0.25 } else { 0.12 });
        if head < LOWEST_HEAD_M {
            continue;
        }
        best = Some((
            score,
            Front {
                poi: n,
                house,
                foot: Vec3::new(foot.x, floor, foot.y),
                along,
                out,
                half,
                head,
                fascia,
                deep,
                up,
                drop: floor - lowest,
                asphalt: faces.asphalt,
                pavement: faces.pavement,
            },
        ));
    }
    best.map(|(_, front)| front)
}

/// What the shops of a route are made of.
#[derive(Default)]
pub struct Shops {
    /// Their fronts, and what they put out on the pavement.
    pub still: FlatMesh,
    /// Their rooms, by day; and lit, from the evening, drawn instead.
    pub rooms: FlatMesh,
    pub rooms_lit: FlatMesh,
    /// Their panes: what shows the room behind, and a little of the sky.
    pub panes: FlatMesh,
    /// Where the light of each falls on the pavement at night.
    pub lights: Vec<Vec3>,
}

/// The rooms of a route's shops, their panes and their light (their
/// fronts are with the points of interest, `poi::place`).
pub fn rooms(route: &Route) -> Shops {
    let mut shops = Shops::default();
    for front in fronts(route) {
        if front.deep <= 0.0 {
            continue;
        }
        let poi = &route.pois[front.poi];
        room(&mut shops.rooms, &front, poi);
        let head = front.head;
        for (from, to, bottom) in panes_of(&front, Front::seed(poi)).glass {
            shops.panes.quad_facing(
                front.at(from, -PANES_IN_M, bottom),
                front.at(to, -PANES_IN_M, bottom),
                front.at(to, -PANES_IN_M, head),
                front.at(from, -PANES_IN_M, head),
                Vec3::new(front.out.x, 0.0, front.out.y),
                rgb(0xcfe0e6),
            );
        }
        shops.lights.push(front.at(0.0, 1.0, 1.9));
    }
    shops.rooms_lit = shops.rooms.repainted(lamplit);
    shops
}

/// A room's colour under its lamps, at night: warm; a little of it, as it
/// is drawn brighter than its colours (what is lit from behind is).
fn lamplit([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    [r * 0.62, g * 0.5, b * 0.34, a]
}

/// A front's parts along it: its panes (from, to, and from how high up:
/// the windows over their panel, the door's near the ground), where its
/// door is, and its windows.
struct Panes {
    glass: Vec<(f32, f32, f32)>,
    door: (f32, f32),
    windows: Vec<(f32, f32)>,
}

fn panes_of(front: &Front, seed: u32) -> Panes {
    /// How wide the pilasters at its ends are.
    const PILASTER_M: f32 = 0.2;
    let (left, right) = (-front.half + PILASTER_M, front.half - PILASTER_M);
    // The door at one end, or in the middle of a wide front.
    let where_ = dice(seed, 21);
    let door = if front.half > 2.1 && where_ < 0.4 {
        -DOOR_M / 2.0
    } else if where_ < 0.7 {
        left
    } else {
        right - DOOR_M
    };
    let door = (door, door + DOOR_M);
    let windows: Vec<(f32, f32)> = [(left, door.0 - 0.1), (door.1 + 0.1, right)]
        .into_iter()
        .filter(|(from, to)| to - from > 0.35)
        .collect();
    let mut glass: Vec<(f32, f32, f32)> = windows
        .iter()
        .map(|(from, to)| (*from, *to, PANEL_M))
        .collect();
    glass.push((door.0 + 0.1, door.1 - 0.1, 0.35));
    Panes {
        glass,
        door,
        windows,
    }
}

/// The colours a trade paints its front in: dark ones, its name on them
/// in cream.
fn paint_of(poi: &Poi, seed: u32) -> [f32; 4] {
    let colors: &[u32] = match (poi.kind, poi.trade.as_deref()) {
        (PoiKind::Bakery, _) => &[0x6b3f2a, 0x7a4e2d, 0x5a3324],
        (PoiKind::Cafe | PoiKind::Bar, _) => &[0x6e1f2b, 0x1f3b2d, 0x24344e, 0x3a2a22],
        (PoiKind::Restaurant, _) => &[0x5a1f28, 0x2b3a32, 0x30343c, 0x24406e],
        (_, Some("grocery")) => &[0x2f6b4f, 0x3f5e2f],
        (_, Some("butcher")) => &[0x8c1f26, 0x6e1a20],
        (_, Some("flowers")) => &[0x3f6450, 0x4d6b57],
        (_, Some("books")) => &[0x24406e, 0x3a4a3a],
        (_, Some("fashion")) => &[0x26262b, 0x4a3f4c],
        (_, Some("beauty")) => &[0x2b2d42, 0x57404a],
        (_, Some("post")) => &[POST],
        (_, Some("pharmacy")) => &[0x2c6e49],
        (_, Some("bank")) => &[0x23395d, 0x3b3f45],
        _ => &[0x22303f, 0x3a2a22, 0x1f3b2d, 0x4a1f28],
    };
    pick(colors, seed, 2)
}

/// The yellow of the post, and the blue of its name.
const POST: u32 = 0xf0c000;
const POST_INK: u32 = 0x1d3c7c;

/// What a front with no name says it is.
fn trade_said(poi: &Poi) -> Option<String> {
    Some(match (poi.kind, poi.trade.as_deref()) {
        (PoiKind::Bakery, _) => t("shop.bakery").to_string(),
        (PoiKind::Cafe, _) => t("shop.cafe").to_string(),
        (PoiKind::Bar, _) => t("shop.bar").to_string(),
        (PoiKind::Restaurant, _) => t("shop.restaurant").to_string(),
        (_, Some("grocery")) => t("shop.grocery").to_string(),
        (_, Some("butcher")) => t("shop.butcher").to_string(),
        (_, Some("flowers")) => t("shop.flowers").to_string(),
        (_, Some("books")) => t("shop.books").to_string(),
        (_, Some("fashion")) => t("shop.fashion").to_string(),
        (_, Some("beauty")) => t("shop.beauty").to_string(),
        (_, Some("post")) => t("shop.post").to_string(),
        (_, Some("pharmacy")) => t("shop.pharmacy").to_string(),
        (_, Some("bank")) => t("shop.bank").to_string(),
        _ => return None,
    })
}

const AWNINGS: [u32; 6] = [0xb23a3a, 0x2f6b4f, 0x24406e, 0x7a2e3b, 0xc98a2e, 0x3f4a59];

/// Draws in the frame of a front: boxes and flat cards, `s` along its
/// wall, `out` of it, `up` over its floor.
struct Bench<'a> {
    m: &'a mut FlatMesh,
    front: &'a Front,
    turn: Quat,
}

impl<'a> Bench<'a> {
    fn of(m: &'a mut FlatMesh, front: &'a Front) -> Self {
        Self {
            m,
            front,
            turn: Quat::from_rotation_y(facing(-front.out)),
        }
    }

    /// A box, by its middle and its halves (along, up, out).
    fn block(&mut self, s: f32, out: f32, up: f32, half: [f32; 3], color: u32) {
        self.painted(s, out, up, half, rgb(color));
    }

    fn painted(&mut self, s: f32, out: f32, up: f32, half: [f32; 3], color: [f32; 4]) {
        let at = self.front.at(s, out, up);
        self.m.cuboid(at, Vec3::from_array(half), self.turn, color);
    }

    /// An upright card facing the street, by its middle and its halves.
    fn card(&mut self, s: f32, out: f32, up: f32, wide: f32, high: f32, color: [f32; 4]) {
        let f = self.front;
        self.m.quad_facing(
            f.at(s - wide, out, up - high),
            f.at(s + wide, out, up - high),
            f.at(s + wide, out, up + high),
            f.at(s - wide, out, up + high),
            Vec3::new(f.out.x, 0.0, f.out.y),
            color,
        );
    }

    /// Goods in a row on a shelf, from `from` to `to`, each `each` metres,
    /// as high as `high` at most, in colours of `colors`.
    fn row(
        &mut self,
        (from, to): (f32, f32),
        out: f32,
        up: f32,
        (each, high): (f32, f32),
        colors: &[u32],
        seed: u32,
    ) {
        let count = ((to - from) / each) as u32;
        for n in 0..count {
            let s = from + (n as f32 + 0.5) * (to - from) / count as f32;
            let tall = high * (0.65 + 0.35 * dice(seed ^ n, 41));
            self.card(
                s,
                out,
                up + tall / 2.0,
                each * 0.42,
                tall / 2.0,
                pick(colors, seed ^ n, 42),
            );
        }
    }

    /// Shelves along the back wall, goods on them.
    #[allow(clippy::too_many_arguments)]
    fn shelves(
        &mut self,
        (from, to): (f32, f32),
        back: f32,
        ups: &[f32],
        goods: (f32, f32),
        colors: &[u32],
        wood: u32,
        seed: u32,
    ) {
        let (middle, half) = ((from + to) / 2.0, (to - from) / 2.0);
        for (k, up) in ups.iter().enumerate() {
            self.block(middle, back + 0.15, *up, [half, 0.02, 0.14], wood);
            self.row(
                (from, to),
                back + 0.26,
                *up + 0.02,
                goods,
                colors,
                seed ^ (k as u32 * 57),
            );
        }
    }

    /// A table laid for two, its chairs along the wall's way.
    fn table(&mut self, s: f32, out: f32, cloth: u32, seed: u32) {
        self.block(s, out, 0.73, [0.33, 0.02, 0.33], cloth);
        self.block(s, out, 0.36, [0.03, 0.36, 0.03], 0x3b3f45);
        for side in [-1.0f32, 1.0] {
            self.block(s + side * 0.56, out, 0.44, [0.19, 0.02, 0.19], 0x6e4a2e);
            self.block(s + side * 0.74, out, 0.66, [0.02, 0.24, 0.19], 0x6e4a2e);
            if dice(seed, 43 + side.max(0.0) as u32) < 0.4 {
                let turn = facing(self.front.along)
                    + if side > 0.0 {
                        std::f32::consts::PI
                    } else {
                        0.0
                    };
                let at = self.front.at(s + side * 0.52, out, 0.08);
                person(self.m, at, turn, seed ^ (side.max(0.0) as u32 + 9), true);
            }
        }
        self.block(s, out, 0.82, [0.04, 0.07, 0.04], 0xd9cdb8);
    }

    /// Whoever serves, behind a counter, facing the street.
    fn keeper(&mut self, s: f32, out: f32, seed: u32) {
        let at = self.front.at(s, out, 0.0);
        person(self.m, at, facing(self.front.out), seed, false);
    }
}

/// The room behind a front: its floor, its ceiling and its walls, and
/// what its trade has in it.
fn room(m: &mut FlatMesh, front: &Front, poi: &Poi) {
    let seed = Front::seed(poi);
    let (half, back) = (front.half - 0.05, -front.deep);
    let trade = poi.trade.as_deref();
    let (walls, floor) = match (poi.kind, trade) {
        (PoiKind::Bakery, _) => (0xe9d9b4, 0xb59a78),
        (PoiKind::Cafe | PoiKind::Bar, _) => (0xc9a77a, 0x7c5a3e),
        (PoiKind::Restaurant, _) => (0xd8c6a6, 0x8a6a4c),
        (_, Some("butcher" | "pharmacy")) => (0xf0efe9, 0xc9c4ba),
        (_, Some("post")) => (0xe9e6da, 0x8f8b84),
        (_, Some("beauty")) => (0xe6dcd8, 0xb8b2ac),
        (_, Some("fashion")) => (0xe9e4da, 0xa88c6c),
        (_, Some("books")) => (0xcdb994, 0x7f6146),
        _ => (0xe2dccd, 0xa39782),
    };
    let ceiling = front.head + 0.1;
    let inside = front.at(0.0, back / 2.0, ceiling / 2.0);
    let corners = [(-half, 0.0), (half, 0.0), (half, back), (-half, back)];
    let at = |(s, out): (f32, f32), up: f32| front.at(s, out, up);
    for (up, color) in [(0.0, brighten(rgb(floor), 0.9)), (ceiling, rgb(0xf0ece2))] {
        let [a, b, c, d] = corners.map(|corner| at(corner, up));
        m.quad_facing(a, b, c, d, inside - (a + c) / 2.0, color);
    }
    for (k, shade) in [(1usize, 0.8f32), (2, 0.92), (3, 0.72)] {
        let (a, b) = (corners[k], corners[(k + 1) % 4]);
        let (low, high) = ([at(a, 0.0), at(b, 0.0)], [at(a, ceiling), at(b, ceiling)]);
        let toward = inside - (low[0] + high[1]) / 2.0;
        m.quad_facing(
            low[0],
            low[1],
            high[1],
            high[0],
            toward,
            brighten(rgb(walls), shade),
        );
    }
    let deep = front.deep;
    let mut b = Bench::of(m, front);
    // Its lamps, hung from the ceiling.
    let lamps = (front.half * 2.0 / 1.7).round().max(1.0) as u32;
    for n in 0..lamps {
        let s = ((n as f32 + 0.5) / lamps as f32 * 2.0 - 1.0) * half;
        let out = back * 0.55;
        b.block(s, out, ceiling - 0.2, [0.012, 0.2, 0.012], 0x2b2b2b);
        b.painted(
            s,
            out,
            ceiling - 0.45,
            [0.1, 0.07, 0.1],
            [1.0, 0.93, 0.74, 1.0],
        );
    }
    let panes = panes_of(front, seed);
    let window = panes
        .windows
        .iter()
        .copied()
        .max_by(|x, y| (x.1 - x.0).total_cmp(&(y.1 - y.0)))
        .unwrap_or((-half, half));
    let all = (-half + 0.1, half - 0.1);
    // Too shallow for a room: what it sells, behind the panes.
    if deep < 1.6 && poi.serves() {
        // Or a bench along the wall, under its pictures, and what is laid
        // before it.
        b.block(0.0, back + 0.2, 0.45, [half * 0.92, 0.04, 0.18], 0x6e2f35);
        b.block(0.0, back + 0.05, 0.75, [half * 0.92, 0.28, 0.05], 0x6e2f35);
        for n in 0..3u32 {
            let s = (n as f32 - 1.0) * half * 0.62;
            let view = pick(&[0x6f93a8, 0x7f9a5a, 0xc98f5a, 0x9a5a4a], seed ^ n, 44);
            b.block(s, back + 0.02, 1.6, [0.3, 0.24, 0.015], 0x5a4632);
            b.card(s, back + 0.04, 1.6, 0.26, 0.2, view);
            if deep > 0.7 {
                b.block(s, back + 0.6, 0.73, [0.3, 0.02, 0.2], 0xe8d9b5);
                b.block(s, back + 0.6, 0.36, [0.03, 0.36, 0.03], 0x3b3f45);
            }
        }
        return;
    }
    if deep < 1.6 {
        let colors = goods_of(poi);
        b.shelves(
            all,
            back,
            &[0.6, 1.15, 1.7],
            (0.24, 0.34),
            colors,
            0x8a6a48,
            seed,
        );
        return;
    }
    let counter = (deep - 1.2).max(0.8);
    match (poi.kind, trade) {
        (PoiKind::Bakery, _) => {
            b.shelves(
                all,
                back,
                &[1.05, 1.5, 1.95],
                (0.2, 0.24),
                LOAVES,
                0x8a6a48,
                seed,
            );
            // Baguettes upright in their baskets.
            b.row(
                (all.0, all.0 + 0.9),
                back + 0.3,
                0.35,
                (0.09, 0.75),
                LOAVES,
                seed ^ 5,
            );
            b.block(0.15, -counter, 0.45, [half * 0.72, 0.45, 0.28], 0x9a7148);
            b.block(0.15, -counter, 0.95, [half * 0.74, 0.03, 0.32], 0xe8dcc0);
            b.row(
                (-half * 0.5, half * 0.78),
                -counter + 0.3,
                1.0,
                (0.17, 0.13),
                &[0xf2d7a0, 0xd9a25a, 0xc75146, 0x6e3b24, 0xf4efe6],
                seed ^ 11,
            );
            b.keeper(half * 0.3, -counter - 0.55, seed);
            window_shelf(&mut b, window, LOAVES, (0.26, 0.15), seed);
        }
        (PoiKind::Cafe | PoiKind::Bar, _) => {
            b.shelves(
                all,
                back,
                &[1.25, 1.65, 2.05],
                (0.11, 0.3),
                &[0x3f6b3a, 0x8a4a1c, 0xd9b24a, 0x9fb7bf, 0x5a1f28],
                0x4a3426,
                seed,
            );
            b.block(0.0, -deep + 0.85, 0.52, [half * 0.8, 0.52, 0.22], 0x5a3a26);
            b.block(0.0, -deep + 0.85, 1.07, [half * 0.84, 0.03, 0.28], 0xb98a56);
            b.keeper(-half * 0.25, -deep + 0.42, seed);
            tables(&mut b, half, deep - 1.3, 0xb98a56, seed);
        }
        (PoiKind::Restaurant, _) => {
            // Pictures on the wall, and as many tables as fit.
            for n in 0..3u32 {
                let s = (n as f32 - 1.0) * half * 0.62;
                b.block(s, back + 0.02, 1.6, [0.3, 0.24, 0.02], 0x5a4632);
                let view = pick(&[0x6f93a8, 0x7f9a5a, 0xc98f5a, 0x9a5a4a], seed ^ n, 44);
                b.card(s, back + 0.05, 1.6, 0.26, 0.2, view);
            }
            let cloth = [0xf2efe6, 0xe8d9b5, 0xb23a3a][(dice(seed, 45) * 3.0) as usize % 3];
            tables(&mut b, half, deep - 0.3, cloth, seed);
        }
        (_, Some("grocery")) => {
            let colors = goods_of(poi);
            b.shelves(
                all,
                back,
                &[0.25, 0.75, 1.25, 1.75],
                (0.16, 0.34),
                colors,
                0xcfc8ba,
                seed,
            );
            // A gondola across the room, and fruit under the window.
            b.block(
                half * 0.2,
                -deep * 0.5,
                0.55,
                [half * 0.5, 0.55, 0.16],
                0xcfc8ba,
            );
            for up in [0.15, 0.65] {
                b.row(
                    (-half * 0.3, half * 0.7),
                    -deep * 0.5 + 0.18,
                    up,
                    (0.17, 0.36),
                    colors,
                    seed ^ 7,
                );
            }
            window_shelf(&mut b, window, FRUIT, (0.3, 0.14), seed);
        }
        (_, Some("butcher")) => {
            b.block(0.0, -counter, 0.5, [half * 0.85, 0.5, 0.35], 0xe9e7e0);
            b.block(
                0.0,
                -counter + 0.05,
                1.02,
                [half * 0.86, 0.02, 0.38],
                0xf6f4ee,
            );
            b.row(
                (-half * 0.8, half * 0.8),
                -counter + 0.36,
                1.03,
                (0.24, 0.13),
                &[0xa4161a, 0xc75146, 0xe5989b, 0x7f1d1d],
                seed,
            );
            // Hams and sausages hung from their rail.
            b.block(0.0, back + 0.3, 2.0, [half * 0.8, 0.015, 0.015], 0x9aa0a4);
            for n in 0..(half * 3.0) as u32 {
                let s = -half * 0.75 + n as f32 * 0.5;
                let meat = pick(&[0x9c4a3a, 0xc98a72, 0x7a2f28], seed ^ n, 46);
                b.painted(s, back + 0.3, 1.72, [0.09, 0.24, 0.08], meat);
            }
            b.keeper(half * 0.35, -counter - 0.6, seed);
        }
        (_, Some("flowers")) => {
            // Pots on three steps, up to the back.
            for (step, (out, up)) in [(-0.6, 0.35), (-1.15, 0.7), (back + 0.35, 1.1)]
                .into_iter()
                .enumerate()
            {
                b.block(0.0, out, up / 2.0, [half * 0.85, up / 2.0, 0.22], 0x8a6a48);
                b.row(
                    (-half * 0.8, half * 0.8),
                    out + 0.1,
                    up,
                    (0.26, 0.2),
                    &[0x4f7a4c, 0x3f6b3a, 0x6a8f4a],
                    seed ^ step as u32,
                );
                b.row(
                    (-half * 0.8, half * 0.8),
                    out + 0.12,
                    up + 0.16,
                    (0.26, 0.2),
                    BLOOMS,
                    seed ^ (step as u32 + 20),
                );
            }
        }
        (_, Some("fashion")) => {
            // A rail of clothes along the back, two figures in the window.
            b.block(0.0, back + 0.35, 1.65, [half * 0.8, 0.02, 0.02], 0x8c8c8c);
            b.row(
                (-half * 0.78, half * 0.78),
                back + 0.4,
                0.75,
                (0.12, 0.88),
                CLOTHES,
                seed,
            );
            let wide = window.1 - window.0;
            let figures = (wide / 0.95).floor().clamp(1.0, 3.0) as u32;
            for n in 0..figures {
                let s = window.0 + (n as f32 + 0.5) * wide / figures as f32;
                let dress = pick(CLOTHES, seed ^ n, 27);
                b.painted(s, -0.5, 1.22, [0.17, 0.3, 0.1], dress);
                b.painted(s, -0.5, 0.75, [0.2, 0.2, 0.13], brighten(dress, 0.85));
                b.block(s, -0.5, 1.64, [0.075, 0.1, 0.08], 0xe8e2d6);
                b.block(s, -0.5, 0.3, [0.03, 0.26, 0.03], 0x9a9a9a);
            }
            b.block(half * 0.6, -counter, 0.5, [0.4, 0.5, 0.25], 0xd8d2c6);
        }
        (_, Some("books")) => {
            let spines = &[
                0x264653, 0x2a9d8f, 0xe9c46a, 0xf4a261, 0xe76f51, 0x6d597a, 0x8c1f26,
            ];
            b.shelves(
                all,
                back,
                &[0.2, 0.6, 1.0, 1.4, 1.8],
                (0.07, 0.29),
                spines,
                0x6e4a2e,
                seed,
            );
            b.block(0.0, -deep * 0.5, 0.4, [half * 0.5, 0.4, 0.35], 0x7d5636);
            b.row(
                (-half * 0.45, half * 0.45),
                -deep * 0.5 + 0.2,
                0.8,
                (0.19, 0.2),
                spines,
                seed ^ 3,
            );
            window_shelf(&mut b, window, spines, (0.22, 0.27), seed);
        }
        (_, Some("post" | "bank")) => {
            // Its counter under a band of its colour, posters behind, and
            // a machine by the door: stamps, or banknotes.
            let color = if trade == Some("post") {
                POST
            } else {
                0x23395d
            };
            b.block(0.0, -counter, 0.55, [half * 0.75, 0.55, 0.28], 0xd8d2c6);
            b.block(0.0, -counter + 0.05, 0.95, [half * 0.76, 0.08, 0.29], color);
            b.keeper(half * 0.3, -counter - 0.6, seed);
            for n in 0..3u32 {
                let s = (n as f32 - 1.0) * half * 0.6;
                let poster = pick(&[POST, 0x3f6f9f, 0xe4e0d4, 0xb5534a], seed ^ n, 47);
                b.card(s, back + 0.03, 1.65, 0.32, 0.42, poster);
            }
            b.block(-half * 0.8, -0.7, 0.75, [0.24, 0.75, 0.22], color);
            b.card(-half * 0.8, -0.47, 1.15, 0.16, 0.14, rgb(0xbfd4dc));
        }
        (_, Some("pharmacy")) => {
            let boxes = &[0xf4f4f0, 0x2c8a5a, 0x5fa8d3, 0xf2b5a7, 0xd9e8dc];
            b.shelves(
                all,
                back,
                &[0.35, 0.8, 1.25, 1.7, 2.1],
                (0.13, 0.25),
                boxes,
                0xe4e6e2,
                seed,
            );
            b.block(0.0, -counter, 0.5, [half * 0.7, 0.5, 0.26], 0xf0f2ee);
            b.block(0.0, -counter, 1.02, [half * 0.72, 0.02, 0.3], 0x2c8a5a);
            b.keeper(half * 0.25, -counter - 0.55, seed);
            window_shelf(&mut b, window, boxes, (0.18, 0.2), seed);
        }
        (_, Some("beauty")) => {
            // Mirrors on the back wall, a chair before each.
            let chairs = (half * 2.0 / 1.3).floor().clamp(1.0, 3.0) as u32;
            for n in 0..chairs {
                let s = ((n as f32 + 0.5) / chairs as f32 * 2.0 - 1.0) * half;
                b.block(s, back + 0.03, 1.45, [0.34, 0.47, 0.02], 0xb9a27a);
                b.card(s, back + 0.06, 1.45, 0.3, 0.43, rgb(0xc7d3d9));
                b.block(s, back + 0.18, 0.85, [0.4, 0.02, 0.15], 0xe8e2d6);
                b.block(s, back + 0.95, 0.48, [0.24, 0.06, 0.24], 0x2b2d42);
                b.block(s, back + 1.17, 0.78, [0.24, 0.26, 0.04], 0x2b2d42);
                b.block(s, back + 0.95, 0.2, [0.05, 0.2, 0.05], 0x9aa0a4);
            }
        }
        _ => {
            let colors = goods_of(poi);
            b.shelves(
                all,
                back,
                &[0.45, 0.95, 1.45, 1.95],
                (0.34, 0.3),
                colors,
                0x9a7a58,
                seed,
            );
            b.block(
                half * 0.35,
                -counter,
                0.5,
                [half * 0.45, 0.5, 0.25],
                0x8a6a48,
            );
            b.block(
                half * 0.35,
                -counter,
                1.02,
                [half * 0.48, 0.02, 0.29],
                0xd8cdb8,
            );
        }
    }
}

const LOAVES: &[u32] = &[0xc98a3a, 0xb06f2a, 0xd9a25a, 0xe0b26a];
const FRUIT: &[u32] = &[0xd62828, 0xf77f00, 0x80b918, 0xfcbf49, 0x6a994e, 0x9d0208];
const BLOOMS: &[u32] = &[0xe63973, 0xf4d35e, 0xf6f1e7, 0xd62828, 0x9b5de5, 0xf4a261];
const CLOTHES: &[u32] = &[
    0x22223b, 0x9a031e, 0xe9c46a, 0x2a9d8f, 0xf2efe6, 0x5f7f95, 0xc08a6a,
];

/// What a shop's shelves hold, for the colours of it.
fn goods_of(poi: &Poi) -> &'static [u32] {
    match (poi.kind, poi.trade.as_deref()) {
        (PoiKind::Bakery, _) => LOAVES,
        (_, Some("grocery")) => &[0xe63946, 0xf4a261, 0x2a9d8f, 0xe9c46a, 0x457b9d, 0xf1faee],
        (_, Some("flowers")) => BLOOMS,
        (_, Some("fashion")) => CLOTHES,
        _ => &[0x8d99ae, 0xedf2f4, 0xb5534a, 0x4a5568, 0xc9a86a, 0x6b8f8a],
    }
}

/// A low shelf behind the widest window, what is sold on it.
fn window_shelf(
    b: &mut Bench,
    (from, to): (f32, f32),
    colors: &[u32],
    goods: (f32, f32),
    seed: u32,
) {
    let (middle, half) = ((from + to) / 2.0, (to - from) / 2.0 - 0.05);
    for (out, up) in [(-0.28, 0.62), (-0.55, 0.92)] {
        b.block(middle, out, up, [half, 0.02, 0.14], 0xb08a5e);
        b.row(
            (from, to),
            out + 0.05,
            up + 0.02,
            goods,
            colors,
            seed ^ up.to_bits(),
        );
    }
}

/// Tables in rows, over a room `half` wide each way, from its panes to
/// `deep` into it.
fn tables(b: &mut Bench, half: f32, deep: f32, cloth: u32, seed: u32) {
    let (across, rows) = (
        (half * 2.0 / 1.85).floor().max(1.0) as u32,
        (deep / 1.15).floor().clamp(1.0, 3.0) as u32,
    );
    for row in 0..rows {
        for n in 0..across {
            let s = ((n as f32 + 0.5) / across as f32 * 2.0 - 1.0) * half;
            b.table(
                s,
                -0.6 - row as f32 * 1.15,
                cloth,
                seed ^ (row * 8 + n) << 4,
            );
        }
    }
}

/// Draws a front on its wall: its woodwork, its name, its awning.
/// `reach`: how far out an awning may go, short of the road.
pub(crate) fn draw(
    m: &mut FlatMesh,
    letterings: &mut Vec<Lettering>,
    front: &Front,
    poi: &Poi,
    reach: f32,
) {
    let seed = Front::seed(poi);
    let paint = paint_of(poi, seed);
    let (light, dark) = (brighten(paint, 1.25), brighten(paint, 0.8));
    let (half, head) = (front.half, front.head);
    let panes = panes_of(front, seed);
    let mut b = Bench::of(m, front);
    // Where the wall is whole behind it, its panes are dark.
    if front.deep <= 0.0 {
        for (from, to, bottom) in &panes.glass {
            let (middle, wide) = ((from + to) / 2.0, (to - from) / 2.0);
            let high = (head - bottom) / 2.0;
            b.card(middle, 0.02, bottom + high, wide, high, rgb(GLASS));
        }
    }
    // Its two pilasters, on their feet.
    for side in [-1.0f32, 1.0] {
        let s = side * (half - 0.08);
        b.painted(s, 0.0, head / 2.0, [0.12, head / 2.0, PROUD_M], paint);
        b.painted(s, 0.0, 0.12, [0.15, 0.12, PROUD_M + 0.03], dark);
    }
    // Under each window, its panel; over it, a transom; a slim bar every
    // metre or so.
    let inner = PROUD_M - 0.03;
    for (from, to) in &panes.windows {
        let (middle, wide) = ((from + to) / 2.0, (to - from) / 2.0);
        b.painted(
            middle,
            -0.02,
            PANEL_M / 2.0,
            [wide, PANEL_M / 2.0, inner],
            paint,
        );
        b.painted(
            middle,
            0.02,
            PANEL_M / 2.0,
            [wide - 0.1, PANEL_M / 2.0 - 0.09, inner - 0.02],
            light,
        );
        b.painted(
            middle,
            0.02,
            PANEL_M + 0.02,
            [wide, 0.03, inner + 0.03],
            dark,
        );
        b.painted(middle, -0.03, head - 0.42, [wide, 0.025, 0.04], paint);
        let bars = ((to - from) / 1.05).round().max(1.0) as u32;
        for n in 0..=bars {
            let s = from + (to - from) * n as f32 / bars as f32;
            b.painted(
                s,
                -0.03,
                (PANEL_M + head) / 2.0,
                [0.03, (head - PANEL_M) / 2.0, 0.045],
                paint,
            );
        }
    }
    // Its door: a frame round its pane, a rail at its foot, its handle,
    // and a step to it.
    let (from, to) = panes.door;
    let middle = (from + to) / 2.0;
    for s in [from + 0.05, to - 0.05] {
        b.painted(s, -0.03, head / 2.0, [0.055, head / 2.0, 0.05], paint);
    }
    b.painted(middle, -0.03, 0.18, [DOOR_M / 2.0, 0.18, 0.045], paint);
    b.painted(
        middle,
        -0.03,
        head - 0.42,
        [DOOR_M / 2.0, 0.03, 0.045],
        paint,
    );
    b.block(to - 0.16, 0.05, 1.05, [0.015, 0.16, 0.03], 0xc9b25a);
    let steps = ((front.drop - 0.05) / 0.17).round().clamp(0.0, 4.0) as u32;
    for n in 0..=steps {
        // Each a little lower and further out than the one before, down
        // to the ground.
        let (out, top) = (0.2 + 0.26 * n as f32, 0.02 - 0.17 * n as f32);
        let half = (top + front.drop + 0.1).max(0.06) / 2.0;
        b.block(
            middle,
            out / 2.0 + 0.08,
            top - half,
            [DOOR_M / 2.0 + 0.1, half, out / 2.0 + 0.08],
            0xb3aa9a,
        );
    }
    // Its lintel; its fascia, under a cornice.
    b.painted(0.0, 0.0, head - 0.03, [half + 0.03, 0.05, PROUD_M], paint);
    if front.fascia {
        let up = head + FASCIA_M / 2.0;
        b.painted(
            0.0,
            0.0,
            up,
            [half + 0.04, FASCIA_M / 2.0, PROUD_M + 0.02],
            paint,
        );
        b.painted(
            0.0,
            0.03,
            head + FASCIA_M + 0.04,
            [half + 0.1, 0.05, PROUD_M + 0.07],
            light,
        );
        let name = poi.name.clone().filter(|name| !name.is_empty());
        if let Some(text) = name.or_else(|| trade_said(poi)) {
            let chars = text.chars().count() as f32;
            let letter_m = (0.3f32)
                .min((2.0 * half - 0.4) / (chars * LETTER_WIDE))
                .max(0.12);
            letterings.push(Lettering {
                at: front.at(0.0, PROUD_M + 0.035, up),
                turn: facing(-front.out),
                letter_m,
                text,
                ink: if poi.trade.as_deref() == Some("post") {
                    POST_INK
                } else {
                    CREAM
                },
                wide_m: 2.0 * half - 0.3,
            });
        }
    }
    // A pharmacy's green cross, out from the wall at one end.
    if poi.trade.as_deref() == Some("pharmacy") {
        let (s, up) = (half - 0.15, head + 0.2);
        b.block(s, 0.3, up, [0.02, 0.02, 0.3], 0x5c6266);
        for (high, out) in [(0.36, 0.12), (0.12, 0.36)] {
            b.block(s, 0.66, up, [0.05, high, out], 0x1fae5a);
        }
    }
    // An awning, in stripes, for one in two, more often where bread, fruit
    // or coffee is sold: over the pavement, never over the road.
    let share = match (poi.kind, poi.trade.as_deref()) {
        (PoiKind::Bakery | PoiKind::Cafe, _) => 0.7,
        (_, Some("grocery" | "flowers" | "butcher")) => 0.7,
        (_, Some("post" | "pharmacy" | "bank")) => 0.0,
        (_, Some("books" | "beauty" | "fashion")) => 0.2,
        _ => 0.4,
    };
    if reach < 0.6 || dice(seed, 31) >= share {
        return;
    }
    let (cloth, white) = (pick(&AWNINGS, seed, 1), rgb(0xf2efe6));
    let stripes = (half * 2.0 / 0.4).round().max(2.0) as usize;
    let (high, low) = (head + 0.05, head - 0.28);
    for n in 0..stripes {
        let edge = |n: usize| -half + 2.0 * half * n as f32 / stripes as f32;
        let (s0, s1) = (edge(n), edge(n + 1));
        let paint = if n % 2 == 0 { cloth } else { white };
        let toward = Vec3::new(front.out.x, 0.6, front.out.y);
        m.quad_both(
            front.at(s0, PROUD_M, high),
            front.at(s1, PROUD_M, high),
            front.at(s1, reach, low),
            front.at(s0, reach, low),
            toward,
            paint,
        );
        m.quad_both(
            front.at(s0, reach, low),
            front.at(s1, reach, low),
            front.at(s1, reach, low - 0.18),
            front.at(s0, reach, low - 0.18),
            toward.with_y(0.0),
            paint,
        );
    }
}

/// Paves the ground between a front and the pavement, or the asphalt,
/// before it, the route's or another street's: nobody walks to a shop
/// over the grass. A few steps of it where there is none near.
pub(crate) fn forecourt(m: &mut FlatMesh, route: &Route, line: &Line, ways: &Ways, front: &Front) {
    const FURTHEST_M: f32 = 9.0;
    const ALONE_M: f32 = 2.0;
    const STEP_M: f32 = 1.2;
    let half = front.half + 0.35;
    let flat = |s: f32, out: f32| {
        let p = front.at(s, out, 0.0);
        Vec2::new(p.x, p.z)
    };
    let on_a_road = |p: Vec2| {
        line.off(p.x, p.y)
            .is_some_and(|(d, k, _)| d < route.half_width_at(k) + route.shoulder_at(k) - 0.1)
            || ways.within(p.x, p.y, |way| {
                let beside = if crate::route::paved_beside(way) {
                    crate::route::WAY_PAVEMENT_M
                } else {
                    0.0
                };
                (way.kind == Way::ROAD && way.heights.is_none())
                    .then_some(way.width / 2.0 + beside - 0.1)
            })
    };
    let across = (2.0 * half / STEP_M).ceil() as usize;
    // How far out it goes, at each end of its columns.
    let columns: Vec<(f32, Option<f32>)> = (0..=across)
        .map(|i| {
            let s = -half + 2.0 * half * i as f32 / across as f32;
            let reach = (0..=(FURTHEST_M / 0.15) as usize)
                .map(|n| n as f32 * 0.15)
                .find(|out| on_a_road(flat(s, *out)));
            (s, reach)
        })
        .collect();
    let near = columns.iter().any(|(_, reach)| reach.is_some());
    for (i, pair) in columns.windows(2).enumerate() {
        let reach = |(_, reach): (f32, Option<f32>), other: Option<f32>| {
            reach
                .or(other)
                .unwrap_or(if near { FURTHEST_M / 2.0 } else { ALONE_M })
        };
        let (from, to) = (reach(pair[0], pair[1].1), reach(pair[1], pair[0].1));
        if from.max(to) < 0.05 {
            continue;
        }
        let rows = (from.max(to) / STEP_M).ceil() as usize;
        for j in 0..rows {
            let (t0, t1) = (j as f32 / rows as f32, (j + 1) as f32 / rows as f32);
            let corners = [
                flat(pair[0].0, from * t0),
                flat(pair[1].0, to * t0),
                flat(pair[1].0, to * t1),
                flat(pair[0].0, from * t1),
            ];
            let shade = 0.94 + 0.08 * dice((i * 7 + j) as u32, 51);
            let color = brighten(crate::route::paving(crate::route::PAVEMENT), shade);
            let [a, b, c, d] = corners.map(|p| (p, color));
            for triangle in [[a, b, c], [a, c, d]] {
                crate::drape::triangle(m, &route.grid, triangle, 0.05);
            }
        }
    }
}

/// What a shop puts out before its windows, where `pavement` metres lie
/// between its wall and what people walk on: a grocer's crates, a
/// florist's buckets, the slate of whoever serves.
pub(crate) fn put_out(m: &mut FlatMesh, front: &Front, poi: &Poi, pavement: f32) {
    let seed = Front::seed(poi);
    let panes = panes_of(front, seed);
    let turn = facing(-front.out);
    if poi.serves() {
        let (from, to) = panes.door;
        let beside = if from > 0.0 { from - 0.6 } else { to + 0.6 };
        let at = front.at(beside, (pavement - 0.4).clamp(0.4, 0.9), -front.up);
        crate::poi::slate(m, at, facing(front.along));
        return;
    }
    let (each, out, crates) = match poi.trade.as_deref() {
        Some("grocery") if pavement > 1.2 => (0.55, 0.5, true),
        Some("flowers") if pavement > 1.0 => (0.45, 0.42, false),
        _ => return,
    };
    for (from, to) in &panes.windows {
        for n in 0..((to - from) / each) as u32 {
            let at = front.at(from + (n as f32 + 0.5) * each, out, -front.up);
            let mut p = pen(m, at, turn);
            let of = seed ^ n ^ from.to_bits();
            if crates {
                p.block(
                    Vec3::new(0.0, 0.3, 0.0),
                    Vec3::new(0.24, 0.3, 0.18),
                    rgb(0x6e4e32),
                );
                p.block(
                    Vec3::new(0.0, 0.62, 0.0),
                    Vec3::new(0.25, 0.04, 0.19),
                    rgb(0xb98a56),
                );
                let fruit = pick(FRUIT, of, 25);
                p.block(Vec3::new(0.0, 0.7, 0.0), Vec3::new(0.21, 0.05, 0.15), fruit);
            } else {
                p.block(
                    Vec3::new(0.0, 0.2, 0.0),
                    Vec3::new(0.15, 0.2, 0.15),
                    rgb(0x2f4f3a),
                );
                p.block(
                    Vec3::new(0.0, 0.48, 0.0),
                    Vec3::new(0.12, 0.1, 0.12),
                    rgb(0x4f7a4c),
                );
                let bloom = pick(BLOOMS, of, 26);
                p.block(
                    Vec3::new(0.0, 0.62, 0.0),
                    Vec3::new(0.14, 0.07, 0.14),
                    bloom,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::village;

    #[test]
    fn a_shop_s_wall_is_open_onto_its_room_and_nothing_else_is_on_its_front() {
        let route = village();
        let found = fronts(&route);
        assert_eq!(found.len(), 5);
        let houses = crate::route::buildings(&route);
        for front in &found {
            assert!(front.deep >= DEEP_M.0, "{front:?}");
            // From the street into the room, a pane apart, nothing of the
            // house in the way: neither its wall nor a window of its own.
            let hole = front.hole();
            let toward = Vec3::new(front.out.x, 0.0, front.out.y);
            for (corners, _) in houses.faces() {
                let middle = corners.iter().copied().sum::<Vec3>() / 3.0;
                let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
                if normal.normalize_or_zero().dot(toward).abs() < 0.99 {
                    continue;
                }
                let d = middle - front.foot;
                let (s, out) = (
                    d.dot(Vec3::new(front.along.x, 0.0, front.along.y)),
                    d.dot(toward),
                );
                let on_it = s.abs() < front.half - 0.05
                    && out.abs() < 0.2
                    && (hole.bottom + 0.05..hole.top - 0.05).contains(&middle.y);
                assert!(!on_it, "a face of the house at {middle}, over {front:?}");
            }
        }
        // Its room is within the house: behind its wall, on its floor.
        let front = &found[0];
        let mut m = FlatMesh::new();
        room(&mut m, front, &route.pois[front.poi]);
        for p in m.corners() {
            let d = p - front.foot;
            let out = d.dot(Vec3::new(front.out.x, 0.0, front.out.y));
            assert!((-front.deep - 0.1..=0.05).contains(&out), "{out}");
            assert!((-0.05..=front.head + 0.15).contains(&d.y), "{}", d.y);
        }
    }

    #[test]
    fn two_shops_of_one_house_stand_side_by_side() {
        let mut route = village();
        let first = route.pois.iter().position(Poi::indoors).unwrap();
        let mut twin = route.pois[first].clone();
        twin.x += 0.5;
        route.pois.push(twin);
        let found = fronts(&route);
        for (n, a) in found.iter().enumerate() {
            for b in &found[n + 1..] {
                if a.house == b.house && a.along.dot(b.along).abs() > 0.99 {
                    assert!(a.foot.distance(b.foot) > a.half + b.half, "{a:?} {b:?}");
                }
            }
        }
    }
}
