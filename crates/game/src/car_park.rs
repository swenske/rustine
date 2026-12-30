//! The car parks near the road (`Route::car_parks`): their ground paved
//! with asphalt up to the pavements and the aisles beside them, laid on it
//! as paint is (`drape.rs`), or an even slab where
//! the ground could be levelled (`Route::level_of`), and near the route the bays: in rows of three
//! at least, square to the aisles that go through it (`Way::parking`, or a
//! track) or backed against its sides, each with room before it to drive
//! in and out, which no other bay takes; none on an aisle, a house or the
//! route's road. The trees that stand in one (the LiDAR saw them) grow in
//! planted islands, a kerb around each; and a car park of some size has its
//! bay for the disabled, by the house nearest to it, blue under its sign, a
//! hatched way beside it. Cars stand in some of the others, as many as
//! each car park's number says, the same at every ride.

use glam::{Vec2, Vec3};
use rustine_world::fine::Level;
use rustine_world::{Grid, Line, Route, Tree, Way, Ways};

use crate::drape::{self, Corner};
use crate::geometry::{FlatMesh, rgb};
use crate::route::{KERB, asphalt, brighten, chance, grass_of, paving, triangles_of};
use crate::vehicles::{self, Vehicle};

/// How far above the ground the asphalt lies, metres: under the paths and
/// the tracks painted on it (`route::lift_of`), over the fringes of their
/// edges.
pub const LIFT_M: f32 = 0.04;
/// How far above the ground the bays' lines lie.
const LINES_LIFT_M: f32 = 0.045;
/// And the sign of the bay for the disabled.
const SIGN_LIFT_M: f32 = 0.05;
/// A bay: how wide, how deep, metres; how wide its lines are.
const BAY_WIDE_M: f32 = 2.5;
const BAY_DEEP_M: f32 = 5.0;
/// A bay where the car park leaves no room for a whole one: as deep as it
/// leaves, this deep at least.
const BAY_SHORTEST_M: f32 = 3.5;
const LINE_M: f32 = 0.12;
/// How long a piece of a slab is at most where it bends to meet the road.
const PIECE_M: f32 = 2.0;
/// The bays of a row: this many side by side at least; and the room each
/// has before it to drive in and out.
const ROW_LEAST: usize = 3;
const ROOM_M: f32 = 4.8;
/// A car park whose edge is this close to a pavement or an aisle goes up
/// to it.
const UP_TO_M: f32 = 3.4;

/// The cars in the bays are whole this close to the route's road; further,
/// their shape alone.
const WHOLE_CARS_M: f32 = 60.0;

/// Bays are painted in the car parks this close to the route, no further.
const BAYS_WITHIN_M: f32 = 200.0;

/// The bay for the disabled: how many bays a car park has for one, the
/// blue under its sign and how large that is.
const BAYS_FOR_ONE: usize = 8;
const BLUE: u32 = 0x2f6fc4;
const SIGN: u32 = 0xf6f5f0;
const SIGN_M: f32 = 0.85;
/// A planted island around a tree: half as wide as this, its kerb this
/// wide and this high, its corners cut by so much; around a tree with
/// less room, a small one.
const ISLAND_M: f32 = 1.2;
const PIT_M: f32 = 0.65;
const EDGE_M: f32 = 0.15;
const EDGE_UP_M: f32 = 0.13;
const CORNER_M: f32 = 0.35;

/// A planted island, square to the car park: its middle, the way it is
/// turned, and half its sizes along it and across.
#[derive(Debug, Clone, Copy)]
struct Island {
    middle: Vec2,
    along: Vec2,
    half: Vec2,
}

impl Island {
    fn corners(&self, inset: f32) -> [Vec2; 8] {
        let half = self.half - Vec2::splat(inset);
        let cut = (CORNER_M - inset * 0.6).min(half.min_element() * 0.6);
        [
            (half.x - cut, -half.y),
            (half.x, -half.y + cut),
            (half.x, half.y - cut),
            (half.x - cut, half.y),
            (-half.x + cut, half.y),
            (-half.x, half.y - cut),
            (-half.x, -half.y + cut),
            (-half.x + cut, -half.y),
        ]
        .map(|(x, y)| self.middle + self.along * x + self.along.perp() * y)
    }

    fn holds(&self, p: Vec2, margin: f32) -> bool {
        let from = p - self.middle;
        from.dot(self.along).abs() < self.half.x + margin
            && from.dot(self.along.perp()).abs() < self.half.y + margin
    }

    /// The island that holds both, turned as the first.
    fn with(&self, other: &Island) -> Island {
        let across = self.along.perp();
        let from = other.middle - self.middle;
        let (x, y) = (from.dot(self.along), from.dot(across));
        let low = Vec2::new(x, y) - other.half;
        let high = Vec2::new(x, y) + other.half;
        let (low, high) = (low.min(-self.half), high.max(self.half));
        let middle = (low + high) / 2.0;
        Island {
            middle: self.middle + self.along * middle.x + across * middle.y,
            along: self.along,
            half: (high - low) / 2.0,
        }
    }

    fn touches(&self, other: &Island) -> bool {
        let from = other.middle - self.middle;
        let room = self.half + other.half + Vec2::splat(0.5);
        from.dot(self.along).abs() < room.x && from.dot(self.along.perp()).abs() < room.y
    }

    /// Whether `free` says so of all its edge and its middle.
    fn stands(&self, free: &dyn Fn(Vec2) -> bool) -> bool {
        let corners = self.corners(0.0);
        free(self.middle)
            && (0..8).all(|k| {
                let (a, b) = (corners[k], corners[(k + 1) % 8]);
                let pieces = (a.distance(b) / 1.0).ceil().max(1.0) as usize;
                (0..pieces).all(|j| free(a.lerp(b, j as f32 / pieces as f32)))
            })
    }

    /// Its kerb, and what grows in it.
    fn draw(&self, m: &mut FlatMesh, lay: Lay, grass: [f32; 4]) {
        let at = |p: Vec2, up: f32| Vec3::new(p.x, lay.height(p) + up, p.y);
        let kerb = paving(KERB);
        let (outer, inner) = (self.corners(0.0), self.corners(EDGE_M));
        for k in 0..8 {
            let l = (k + 1) % 8;
            // A long side in pieces, as the ground goes under it.
            let pieces = (outer[k].distance(outer[l]) / 2.0).ceil().max(1.0) as usize;
            for j in 0..pieces {
                let (s, t) = (j as f32 / pieces as f32, (j + 1) as f32 / pieces as f32);
                let (a, b) = (outer[k].lerp(outer[l], s), outer[k].lerp(outer[l], t));
                let (c, d) = (inner[k].lerp(inner[l], s), inner[k].lerp(inner[l], t));
                let out = (a + b) / 2.0 - self.middle;
                m.quad_facing(
                    at(a, -0.05),
                    at(b, -0.05),
                    at(b, EDGE_UP_M),
                    at(a, EDGE_UP_M),
                    Vec3::new(out.x, 0.0, out.y),
                    brighten(kerb, 0.9),
                );
                m.quad_facing(
                    at(a, EDGE_UP_M),
                    at(b, EDGE_UP_M),
                    at(d, EDGE_UP_M),
                    at(c, EDGE_UP_M),
                    Vec3::Y,
                    kerb,
                );
            }
        }
        for k in 1..7 {
            lay.triangle(
                m,
                [inner[0], inner[k], inner[k + 1]].map(|p| (p, grass)),
                EDGE_UP_M - 0.02,
            );
        }
    }
}

/// The planted islands of a car park: one around each tree that stands in
/// it where there is room, those that touch made one; turned `along`.
fn islands(trees: &[Vec2], along: Vec2, free: &dyn Fn(Vec2) -> bool) -> Vec<Island> {
    let mut all: Vec<Island> = Vec::new();
    for tree in trees {
        let around = |half: f32| Island {
            middle: *tree,
            along,
            half: Vec2::splat(half),
        };
        let Some(mut one) = [ISLAND_M, PIT_M]
            .map(around)
            .into_iter()
            .find(|island| island.stands(free))
        else {
            continue;
        };
        if all.iter().any(|island| island.holds(*tree, -EDGE_M)) {
            continue;
        }
        // One with those it touches, where nothing is in the way.
        let mut alone = true;
        while let Some(k) = all.iter().position(|island| island.touches(&one)) {
            let both = all[k].with(&one);
            if !both.stands(free) {
                alone = false;
                break;
            }
            all.swap_remove(k);
            one = both;
        }
        if alone {
            all.push(one);
        } else {
            // No room for both: a small one, if it touches none.
            let small = around(PIT_M);
            if !all.iter().any(|island| island.touches(&small)) {
                all.push(small);
            }
        }
    }
    all
}

/// The sign of the disabled, painted flat: what it is drawn of, strokes
/// from a point to another and a head, in the sign's square (from -1 to
/// 1, up away from who parks).
const STROKES: [([f32; 2], [f32; 2]); 6] = [
    ([-0.16, 0.42], [-0.1, -0.05]),
    ([-0.13, 0.2], [0.24, 0.2]),
    ([-0.1, -0.05], [0.28, -0.05]),
    ([0.28, -0.05], [0.46, -0.52]),
    ([0.46, -0.52], [0.66, -0.44]),
    ([-0.2, 0.4], [-0.12, 0.4]),
];

/// A bay for the disabled; the bay after it, along the row, hatched.
fn for_the_disabled(m: &mut FlatMesh, lay: Lay, bay: &Bay) {
    let Bay {
        mouth: foot,
        along,
        into,
        deep,
    } = *bay;
    let quad = |m: &mut FlatMesh, corners: [Vec2; 4], lift: f32, color: [f32; 4]| {
        lay.quad(m, corners.map(|p| (p, color)), lift);
    };
    let (blue, white) = (rgb(BLUE), rgb(SIGN));
    let middle = foot + along * (BAY_WIDE_M / 2.0) + into * (deep * 0.45);
    let spot = |x: f32, y: f32| middle + (along * x + into * y) * SIGN_M;
    quad(
        m,
        [
            spot(-1.0, -1.0),
            spot(1.0, -1.0),
            spot(1.0, 1.0),
            spot(-1.0, 1.0),
        ],
        SIGN_LIFT_M,
        blue,
    );
    // Seen from the aisle, `along` may run to the left: the sign is turned
    // over so that it reads.
    let hand = if along.perp_dot(into) < 0.0 {
        1.0
    } else {
        -1.0
    };
    let stroke = |m: &mut FlatMesh, a: [f32; 2], b: [f32; 2], wide: f32| {
        let (a, b) = (spot(a[0] * hand, a[1]), spot(b[0] * hand, b[1]));
        let side = (b - a).normalize_or(Vec2::X).perp() * wide * SIGN_M / 2.0;
        quad(
            m,
            [a - side, b - side, b + side, a + side],
            SIGN_LIFT_M + 0.008,
            white,
        );
    };
    for (a, b) in STROKES {
        stroke(m, a, b, 0.13);
    }
    let round = |k: usize, of: usize, from: f32, to: f32, radius: f32, at: [f32; 2]| {
        let angle = from + (to - from) * k as f32 / of as f32;
        [at[0] + angle.cos() * radius, at[1] + angle.sin() * radius]
    };
    // The wheel, open where the legs are; the head.
    for k in 0..9 {
        let point = |k| round(k, 9, 1.9, 6.0, 0.42, [-0.02, -0.28]);
        stroke(m, point(k), point(k + 1), 0.11);
    }
    let head = std::array::from_fn::<_, 8, _>(|k| {
        let [x, y] = round(k, 8, 0.0, std::f32::consts::TAU, 0.13, [-0.17, 0.66]);
        spot(x * hand, y)
    });
    for k in 1..7 {
        lay.triangle(
            m,
            [head[0], head[k], head[k + 1]].map(|p| (p, white)),
            SIGN_LIFT_M + 0.008,
        );
    }
    // The way beside it, hatched aslant.
    let from = foot + along * BAY_WIDE_M;
    let stripes = ((deep - 1.0) / 0.9).floor() as usize;
    for k in 0..stripes {
        let y = 0.2 + k as f32 * 0.9;
        let at = |x: f32, y: f32| from + along * x + into * y;
        let (near, far) = (0.15, 1.25);
        quad(
            m,
            [
                at(near, y),
                at(far, y + 0.75),
                at(far, y + 0.9),
                at(near, y + 0.15),
            ],
            LINES_LIFT_M,
            white,
        );
    }
}

/// The ground of a car park: an even slab where the route has one
/// (`Route::level_of`), else the ground as it is.
#[derive(Clone, Copy)]
struct Lay<'a> {
    g: &'a Grid,
    level: Option<&'a Level>,
}

impl Lay<'_> {
    fn height(&self, p: Vec2) -> f32 {
        self.level
            .map_or_else(|| self.g.height(p.x, p.y), |level| level.at(p.x, p.y))
    }

    fn triangle(&self, m: &mut FlatMesh, corners: [Corner; 3], lift: f32) {
        if self.level.is_none() {
            return drape::triangle(m, self.g, corners, lift);
        }
        let at = |p: Vec2| Vec3::new(p.x, self.height(p) + lift, p.y);
        // In pieces where it comes to the road's height, whole elsewhere.
        let mut todo = vec![corners.map(|(p, _)| p)];
        while let Some([a, b, c]) = todo.pop() {
            let sides = [a.distance(b), b.distance(c), c.distance(a)];
            let longest = (0..3)
                .max_by(|j, k| sides[*j].total_cmp(&sides[*k]))
                .unwrap_or(0);
            if sides[longest] > PIECE_M && self.bends(&[a, b, c]) {
                let [a, b, c] = [[a, b, c], [b, c, a], [c, a, b]][longest];
                let middle = (a + b) / 2.0;
                todo.push([a, middle, c]);
                todo.push([middle, b, c]);
                continue;
            }
            m.tri_facing(at(a), at(b), at(c), Vec3::Y, corners[0].1);
        }
    }

    fn quad(&self, m: &mut FlatMesh, corners: [Corner; 4], lift: f32) {
        if self.level.is_none() {
            return drape::quad(m, self.g, corners, lift);
        }
        let [a, b, c, d] = corners;
        self.triangle(m, [a, b, c], lift);
        self.triangle(m, [a, c, d], lift);
    }

    /// Whether the slab bends towards the road anywhere in a triangle.
    fn bends(&self, corners: &[Vec2; 3]) -> bool {
        self.level.is_some_and(|level| {
            let [a, b, c] = *corners;
            let pieces = 4 + (a.distance(b).max(b.distance(c)).max(c.distance(a)) / 4.0) as usize;
            (0..=pieces).any(|i| {
                (0..=pieces - i).any(|j| {
                    let (u, v) = (i as f32 / pieces as f32, j as f32 / pieces as f32);
                    let p = a + (b - a) * u + (c - a) * v;
                    level.bends_at(p.x, p.y)
                })
            })
        })
    }

    /// The side of the slab, down to the ground around it where that is
    /// lower.
    fn side(&self, m: &mut FlatMesh, outline: &[Vec2], color: [f32; 4]) {
        if self.level.is_none() {
            return;
        }
        let clockwise = crate::route::twice_area(outline) < 0.0;
        let count = outline.len();
        for k in 0..count {
            let (a, b) = (outline[k], outline[(k + 1) % count]);
            let along = (b - a).normalize_or_zero();
            let out = if clockwise {
                along.perp()
            } else {
                -along.perp()
            };
            let top = |p: Vec2| Vec3::new(p.x, self.height(p) + LIFT_M, p.y);
            let foot = |p: Vec2| {
                let by = p + out * 0.05;
                let ground = self.g.height(by.x, by.y).min(self.height(p));
                Vec3::new(p.x, ground - 0.1, p.y)
            };
            m.quad_facing(
                top(a),
                top(b),
                foot(b),
                foot(a),
                Vec3::new(out.x, 0.0, out.y),
                color,
            );
        }
    }
}

/// Whether a point is inside an outline.
fn inside(outline: &[Vec2], p: Vec2) -> bool {
    crate::cemetery::inside(outline, p)
}

/// A bay: a corner of its mouth, along its row, into it, how deep it is.
#[derive(Debug, Clone, Copy)]
struct Bay {
    mouth: Vec2,
    along: Vec2,
    into: Vec2,
    deep: f32,
}

impl Bay {
    fn at(&self, x: f32, y: f32) -> Vec2 {
        self.mouth + self.along * x + self.into * y
    }

    /// Points all over it, or over the room before it (`out`).
    fn points(&self, out: bool) -> impl Iterator<Item = Vec2> + '_ {
        let (from, to) = if out {
            (-ROOM_M, -0.3)
        } else {
            (0.15, self.deep + 0.05)
        };
        (0..=4).flat_map(move |j| {
            [0.15, BAY_WIDE_M / 2.0, BAY_WIDE_M - 0.15]
                .map(|x| self.at(x, from + (to - from) * j as f32 / 4.0))
        })
    }

    fn holds(&self, p: Vec2) -> bool {
        let from = p - self.mouth;
        (0.05..BAY_WIDE_M - 0.05).contains(&from.dot(self.along))
            && (0.05..self.deep - 0.05).contains(&from.dot(self.into))
    }

    /// Whether another is in it, or in the room before it.
    fn in_the_way_of(&self, other: &Bay) -> bool {
        other
            .points(false)
            .chain(other.points(true))
            .any(|p| self.holds(p))
    }
}

/// The sides of an outline, those that go on nearly straight made one:
/// from where, to where, and into the outline.
fn sides(outline: &[Vec2]) -> Vec<(Vec2, Vec2, Vec2)> {
    let count = outline.len();
    let way = |k: usize| (outline[(k + 1) % count] - outline[k % count]).normalize_or_zero();
    let turns = |k: usize| way(k + count - 1).dot(way(k)) < 0.97;
    let start = (0..count).find(|k| turns(*k)).unwrap_or(0);
    let clockwise = crate::route::twice_area(outline) < 0.0;
    let mut all = Vec::new();
    let mut from = start;
    for k in start + 1..=start + count {
        if k < start + count && !turns(k % count) {
            continue;
        }
        let (a, b) = (outline[from % count], outline[k % count]);
        let along = (b - a).normalize_or_zero();
        let into = if clockwise {
            -along.perp()
        } else {
            along.perp()
        };
        if along != Vec2::ZERO {
            all.push((a, b, into));
        }
        from = k;
    }
    all
}

/// The bays side by side from `a` to `b`, their mouths on that line, into
/// `into`: those `fits` lets stand, in runs of `ROW_LEAST` at least, as
/// many as can be wherever the first starts.
fn row(a: Vec2, b: Vec2, into: Vec2, fits: &dyn Fn(&Bay) -> bool) -> Vec<Vec<Bay>> {
    let length = a.distance(b);
    if length < BAY_WIDE_M * ROW_LEAST as f32 {
        return Vec::new();
    }
    let along = (b - a) / length;
    let bays = (length / BAY_WIDE_M).floor() as usize;
    let spare = length - bays as f32 * BAY_WIDE_M;
    let runs_from = |start: f32| {
        let mut runs: Vec<Vec<Bay>> = vec![Vec::new()];
        for j in 0..bays {
            // As deep as there is room for, half a metre at a time.
            let bay = [BAY_DEEP_M, 4.5, 4.0, BAY_SHORTEST_M]
                .map(|deep| Bay {
                    mouth: a + along * (start + j as f32 * BAY_WIDE_M),
                    along,
                    into,
                    deep,
                })
                .into_iter()
                .find(|bay| fits(bay));
            match (bay, runs.last_mut()) {
                (Some(bay), Some(run)) => run.push(bay),
                _ => runs.push(Vec::new()),
            }
        }
        runs.retain(|run| run.len() >= ROW_LEAST);
        runs
    };
    // The middle one of those with the most: the last is kept.
    [0.0, spare, spare / 2.0]
        .map(runs_from)
        .into_iter()
        .max_by_key(|runs| runs.iter().map(Vec::len).sum::<usize>())
        .unwrap_or_default()
}

/// An outline drawn out to the pavements and the aisles it nearly touches:
/// `taken` says of a point whether one of them is there.
fn up_to(outline: &[Vec2], taken: &dyn Fn(Vec2) -> bool) -> Vec<Vec2> {
    let clockwise = crate::route::twice_area(outline) < 0.0;
    let count = outline.len();
    let mut out: Vec<Vec2> = Vec::new();
    for k in 0..count {
        let (a, b) = (outline[k], outline[(k + 1) % count]);
        let along = (b - a).normalize_or_zero();
        let outward = if clockwise {
            along.perp()
        } else {
            -along.perp()
        };
        let pieces = (a.distance(b) / 1.5).ceil().max(1.0) as usize;
        for j in 0..=pieces {
            let p = a.lerp(b, j as f32 / pieces as f32);
            let reach = (0..=(UP_TO_M / 0.2) as usize)
                .map(|n| n as f32 * 0.2)
                .find(|away| taken(p + outward * *away))
                .unwrap_or(0.0);
            let p = p + outward * reach;
            if out.last().is_none_or(|last| last.distance(p) > 0.05) {
                out.push(p);
            }
        }
    }
    out
}

/// The ground the car parks pave: nothing else is painted there.
pub struct Paved(Vec<(Vec2, Vec2, Vec<Vec2>)>);

impl Paved {
    pub fn of(route: &Route) -> Self {
        Self(
            route
                .car_parks
                .iter()
                .map(|ring| {
                    let outline: Vec<Vec2> = ring.iter().map(|p| Vec2::from(*p)).collect();
                    let (low, high) = outline.iter().fold(
                        (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
                        |(low, high), p| (low.min(*p), high.max(*p)),
                    );
                    (low, high, outline)
                })
                .collect(),
        )
    }

    pub fn hold(&self, p: Vec2) -> bool {
        self.0.iter().any(|(low, high, outline)| {
            p.cmpge(*low).all() && p.cmple(*high).all() && inside(outline, p)
        })
    }
}

/// The car parks of a route, paved, their bays painted.
pub fn car_parks(route: &Route) -> FlatMesh {
    let (mut m, cars) = laid_out(route);
    m.append(cars);
    m
}

/// The car parks as they are laid out, and the cars in their bays.
fn laid_out(route: &Route) -> (FlatMesh, FlatMesh) {
    let (mut m, mut cars) = (FlatMesh::new(), FlatMesh::new());
    if route.car_parks.is_empty() {
        return (m, cars);
    }
    let g = &route.grid;
    let (line, ways) = (Line::of(route), Ways::of(route));
    let white = rgb(0xe8e6df);
    let grass = rgb(grass_of(route.climate));
    for (n, ring) in route.car_parks.iter().enumerate() {
        let outline: Vec<Vec2> = ring.iter().map(|p| Vec2::from(*p)).collect();
        let shade = brighten(asphalt(), 0.97 + chance(n as u32, 41) * 0.06);
        let lay = Lay {
            g,
            level: route.level_of(n),
        };
        let (low, high) = outline.iter().fold(
            (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
            |(low, high), p| (low.min(*p), high.max(*p)),
        );
        // A way none of whose box is near its own runs neither in it nor
        // along it: all of a town's, walked metre by metre for each car
        // park, took seconds.
        let by = |way: &Way| {
            let more = Vec2::splat(way.width / 2.0 + 2.0);
            let (from, to) = way.points.iter().fold(
                (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
                |(from, to), p| (from.min(Vec2::from(*p)), to.max(Vec2::from(*p))),
            );
            from.cmple(high + more).all() && to.cmpge(low - more).all()
        };
        // Its aisles: the ways of the data that run in it or along it, and
        // a track that goes through it, drawn only outside (`Paved`).
        let aisles: Vec<(Vec<Vec2>, f32)> = route
            .ways
            .iter()
            .filter(|way| (way.parking || way.kind == Way::TRACK) && by(way))
            .filter(|way| {
                (way.parking && way.runs_by(ring))
                    || (way.kind == Way::TRACK && runs_in(&outline, way))
            })
            .map(|way| {
                let points = way.points.iter().map(|p| Vec2::from(*p)).collect();
                (points, way.width / 2.0)
            })
            .collect();
        let near = outline.iter().any(|p| {
            line.off(p.x, p.y)
                .is_some_and(|(d, _, _)| d < BAYS_WITHIN_M)
        });
        // Up to the pavements and the aisles beside it.
        let beside = |p: Vec2| {
            line.off(p.x, p.y)
                .is_some_and(|(d, k, _)| d < route.half_width_at(k) + route.shoulder_at(k) - 0.15)
                || ways.within(p.x, p.y, |way| {
                    matches!(way.kind, Way::ROAD | Way::MOTORWAY).then_some(
                        way.width / 2.0
                            + if crate::route::paved_beside(way) && !way.parking {
                                crate::route::WAY_PAVEMENT_M - 0.15
                            } else {
                                -0.1
                            },
                    )
                })
        };
        let paved = if near {
            up_to(&outline, &beside)
        } else {
            outline.clone()
        };
        for triangle in triangles_of(&paved) {
            let corners: [Corner; 3] = triangle.map(|p| (p, shade));
            lay.triangle(&mut m, corners, LIFT_M);
        }
        lay.side(&mut m, &paved, brighten(shade, 0.85));
        if !near {
            continue;
        }
        // The houses that may touch it: all of a town's, looked at for
        // every bay, took tens of seconds.
        let (low, high) = (low - Vec2::splat(1.0), high + Vec2::splat(1.0));
        let houses: Vec<&[[f32; 2]]> = route
            .buildings
            .iter()
            .map(|b| b.2.as_slice())
            .filter(|walls| {
                let (from, to) = walls.iter().fold(
                    (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
                    |(from, to), p| (from.min(Vec2::from(*p)), to.max(Vec2::from(*p))),
                );
                from.cmple(high).all() && to.cmpge(low).all()
            })
            .collect();
        let on_an_aisle = |p: Vec2, more: f32| {
            aisles.iter().any(|(points, half)| {
                points
                    .windows(2)
                    .any(|pair| crate::route::to_segment(p, pair[0], pair[1]) < half + more)
            })
        };
        // Where a bay may be: in the car park, off its aisles and the other
        // roads, out of the houses, off the route's road.
        let free = |p: Vec2| {
            inside(&outline, p)
                && !on_an_aisle(p, 0.2)
                && !ways.within(p.x, p.y, |way| {
                    (matches!(way.kind, Way::ROAD | Way::MOTORWAY) && !way.parking)
                        .then_some(way.width / 2.0 + 0.5)
                })
                && line
                    .off(p.x, p.y)
                    .is_none_or(|(d, k, _)| d > route.half_width_at(k) + route.shoulder_at(k))
                && !houses
                    .iter()
                    .any(|walls| crate::life::touches(walls, p, 0.3))
        };
        let edges = sides(&outline);
        // The trees that stand in it, their islands turned as its longest
        // side.
        let trees: Vec<Vec2> = route
            .trees
            .iter()
            .filter(|tree| {
                (low.x..high.x).contains(&tree.0)
                    && (low.y..high.y).contains(&tree.1)
                    && tree.3 != Tree::HEDGE
            })
            .map(|tree| Vec2::new(tree.0, tree.1))
            .filter(|p| inside(&outline, *p))
            .collect();
        let longest = edges
            .iter()
            .max_by(|a, b| a.0.distance(a.1).total_cmp(&b.0.distance(b.1)))
            .map_or(Vec2::X, |(a, b, _)| (*b - *a).normalize_or(Vec2::X));
        let islands = islands(&trees, longest, &free);
        for island in &islands {
            island.draw(&mut m, lay, grass);
        }
        let planted = |p: Vec2| islands.iter().any(|island| island.holds(p, 0.1));
        // A bay stands on free ground, with room before it to drive.
        let stands = |bay: &Bay| {
            bay.points(false).all(|p| free(p) && !planted(p))
                && bay
                    .points(true)
                    .all(|p| (inside(&outline, p) || on_an_aisle(p, 0.7)) && !planted(p))
        };
        let mut bays: Vec<Vec<Bay>> = Vec::new();
        let settle = |found: Vec<Vec<Bay>>, bays: &mut Vec<Vec<Bay>>| {
            for run in found {
                // What stands already keeps its place and its room.
                let mut kept: Vec<Bay> = Vec::new();
                for bay in run {
                    let clear = bays
                        .iter()
                        .flatten()
                        .all(|other| !bay.in_the_way_of(other) && !other.in_the_way_of(&bay));
                    if clear {
                        kept.push(bay);
                    } else if kept.len() >= ROW_LEAST {
                        bays.push(std::mem::take(&mut kept));
                    } else {
                        kept.clear();
                    }
                }
                if kept.len() >= ROW_LEAST {
                    bays.push(kept);
                }
            }
        };
        // On both sides of the aisles that go through it.
        for (points, half) in &aisles {
            for pair in points.windows(2) {
                let Some(along) = (pair[1] - pair[0]).try_normalize() else {
                    continue;
                };
                for out in [along.perp(), -along.perp()] {
                    // An aisle along its side serves the row at the back,
                    // where there is room for one: the car park is wide.
                    let middle = pair[0].lerp(pair[1], 0.5);
                    if !inside(&outline, middle)
                        && inside(&outline, middle + out * (half + BAY_DEEP_M * 2.0 + 0.8))
                    {
                        continue;
                    }
                    let foot = out * (half + 0.6);
                    settle(row(pair[0] + foot, pair[1] + foot, out, &stands), &mut bays);
                }
            }
        }
        // Backed against its sides, the row with the most bays first; not
        // against the side its aisle runs along.
        let mut backed: Vec<Vec<Vec<Bay>>> = edges
            .iter()
            .filter(|(a, b, into)| !on_an_aisle(a.lerp(*b, 0.5) - *into * 1.0, 1.5))
            .map(|(a, b, into)| {
                // The closest to the side of those with the most: the
                // last of them is kept.
                [1.6f32, 1.0, 0.5, 0.1]
                    .into_iter()
                    .map(|back| {
                        let mouth = *into * (BAY_DEEP_M + back);
                        row(*b + mouth, *a + mouth, -*into, &stands)
                    })
                    .max_by_key(|runs| runs.iter().map(Vec::len).sum::<usize>())
                    .unwrap_or_default()
            })
            .collect();
        backed.sort_by_key(|runs| std::cmp::Reverse(runs.iter().map(Vec::len).sum::<usize>()));
        for runs in backed {
            settle(runs, &mut bays);
        }
        for run in &bays {
            for (j, bay) in run.iter().enumerate() {
                let side = bay.along * (LINE_M / 2.0);
                // Between two, as long as the deeper.
                let mut line = |foot: Vec2, deep: f32| {
                    let tip = foot + bay.into * deep;
                    lay.quad(
                        &mut m,
                        [foot - side, foot + side, tip + side, tip - side].map(|p| (p, white)),
                        LINES_LIFT_M,
                    );
                };
                let before = if j > 0 { run[j - 1].deep } else { 0.0 };
                line(bay.mouth, bay.deep.max(before));
                if j + 1 == run.len() {
                    line(bay.mouth + bay.along * BAY_WIDE_M, bay.deep);
                }
            }
        }
        let mut kept_free: Option<Vec2> = None;
        // The bay for the disabled: a whole one with another after it, the
        // nearest to a house.
        if bays.iter().map(Vec::len).sum::<usize>() >= BAYS_FOR_ONE {
            let away = |p: Vec2| {
                houses
                    .iter()
                    .flat_map(|walls| walls.iter())
                    .map(|q| p.distance(Vec2::from(*q)))
                    .fold(f32::MAX, f32::min)
            };
            let best = bays
                .iter()
                .flat_map(|run| run.windows(2))
                .filter(|pair| pair.iter().all(|bay| bay.deep >= BAY_DEEP_M - 0.01))
                .map(|pair| pair[0])
                .min_by(|a, b| away(a.mouth).total_cmp(&away(b.mouth)));
            if let Some(bay) = best {
                for_the_disabled(&mut m, lay, &bay);
                kept_free = Some(bay.mouth);
            }
        }
        // Cars in some of the bays: how many, this car park says.
        let full = 0.3 + 0.45 * chance(n as u32, 45);
        for (r, run) in bays.iter().enumerate() {
            for (j, bay) in run.iter().enumerate() {
                let seed = (n as u32) << 12 ^ (r as u32) << 6 ^ j as u32;
                // The disabled's most often empty, and the way beside it.
                let reserved = kept_free.is_some_and(|free| {
                    free.distance(bay.mouth) < 0.1
                        || free.distance(bay.mouth - bay.along * BAY_WIDE_M) < 0.1
                });
                if !reserved && chance(seed, 46) < full {
                    let middle = bay.at(BAY_WIDE_M / 2.0, bay.deep / 2.0);
                    let near = line
                        .off(middle.x, middle.y)
                        .is_some_and(|(d, _, _)| d < WHOLE_CARS_M);
                    park(&mut cars, lay, bay, seed, near);
                }
            }
        }
    }
    (m, cars)
}

/// Parks a car in a bay, nose in more often than not, not quite in its
/// middle nor quite straight: one that leaves the lines clear, none where
/// the bay is too short for any. `near` the route's road, the whole car;
/// further, its shape alone.
fn park(m: &mut FlatMesh, lay: Lay, bay: &Bay, seed: u32, near: bool) {
    let fits = |vehicle: &Vehicle| vehicle.half().y * 2.0 < bay.deep + 0.1;
    let Some(vehicle) = (0..4)
        .map(|again| Vehicle::car_of(seed ^ again << 20))
        .find(fits)
    else {
        return;
    };
    let half = vehicle.half();
    let aside = (chance(seed, 47) - 0.5) * 0.3;
    // Its front a little short of the end of the bay.
    let deep = (bay.deep - half.y - 0.15 - 0.25 * chance(seed, 48)).max(half.y);
    let at = bay.at(BAY_WIDE_M / 2.0 + aside, deep);
    let nose = if chance(seed, 49) < 0.72 {
        bay.into
    } else {
        -bay.into
    };
    let nose = Vec2::from_angle((chance(seed, 50) - 0.5) * 0.06).rotate(nose);
    // On the asphalt, as it slopes.
    let right = crate::life::right_of(nose);
    let slope = |way: Vec2, reach: f32| {
        (lay.height(at + way * reach) - lay.height(at - way * reach)) / (2.0 * reach)
    };
    let (rise, lean) = (slope(nose, half.y), slope(right, half.x));
    if rise.abs() > 0.2 || lean.abs() > 0.2 {
        return;
    }
    let foot = Vec3::new(at.x, lay.height(at) + LIFT_M, at.y);
    let turn = crate::life::sitting(nose, rise, lean);
    if near {
        vehicles::draw(m, foot, turn, vehicle, seed, true, false);
    } else {
        vehicles::far(m, foot, turn, vehicle, seed);
    }
}

/// Whether a way runs in an outline: half its length at least, a metre at
/// a time.
fn runs_in(outline: &[Vec2], way: &Way) -> bool {
    let (mut all, mut within) = (0, 0);
    for pair in way.points.windows(2) {
        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
        let pieces = a.distance(b).ceil().max(1.0) as usize;
        for k in 0..pieces {
            all += 1;
            within += usize::from(inside(outline, a.lerp(b, (k as f32 + 0.5) / pieces as f32)));
        }
    }
    all > 0 && within * 2 >= all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The village of the tests with a car park beside its road, 40 m by
    /// 20 m, an aisle through it.
    fn parked() -> Route {
        let mut route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        route.car_parks = vec![vec![
            [120.0, 12.0],
            [160.0, 12.0],
            [160.0, 32.0],
            [120.0, 32.0],
        ]];
        route.level_car_parks();
        route
    }

    #[test]
    fn cars_stand_in_the_bays_and_out_of_the_way() {
        let route = parked();
        let m = laid_out(&route).1;
        // Tyres, on the car park only.
        let ring: Vec<Vec2> = route.car_parks[0].iter().map(|p| Vec2::from(*p)).collect();
        let tyres: Vec<Vec3> = m
            .faces()
            .filter(|(_, c)| *c == rgb(crate::life::TYRE))
            .flat_map(|(corners, _)| corners)
            .collect();
        assert!(!tyres.is_empty(), "no car in any bay");
        assert!(tyres.iter().all(|p| inside(&ring, Vec2::new(p.x, p.z))));
    }

    #[test]
    fn a_car_park_is_paved_and_its_bays_painted_and_none_without_one() {
        let route = parked();
        let m = laid_out(&route).0;
        let asphalt = m
            .faces()
            .filter(|(_, color)| *color != rgb(0xe8e6df))
            .count();
        let lines = m
            .faces()
            .filter(|(_, color)| *color == rgb(0xe8e6df))
            .count();
        assert!(asphalt >= 2, "{asphalt}");
        assert!(lines >= 2 * 10, "{lines}");
        // Everything of it lies on the ground, in the car park.
        for (corners, _) in m.faces() {
            for c in corners {
                assert!(
                    (119.9..160.1).contains(&c.x) && (11.9..32.1).contains(&c.z),
                    "{c}"
                );
                let above = c.y - route.grid.height(c.x, c.z);
                assert!(above < 0.13, "{above}");
            }
            // All of it that faces up is one even slab.
            let up = (corners[1] - corners[0])
                .cross(corners[2] - corners[0])
                .normalize_or_zero();
            if up.y.abs() > 0.5 {
                let level = route.level_of(0).unwrap();
                for c in corners {
                    let over = c.y - level.at(c.x, c.z);
                    assert!((0.03..0.07).contains(&over), "{over}");
                }
            }
        }
        let mut none = route.clone();
        none.car_parks.clear();
        assert_eq!(car_parks(&none).triangle_count(), 0);
    }

    #[test]
    fn a_car_park_has_one_bay_for_the_disabled() {
        let route = parked();
        let blue = |route: &Route| -> f32 {
            car_parks(route)
                .faces()
                .filter(|(_, color)| *color == rgb(BLUE))
                .map(|([a, b, c], _)| (b - a).cross(c - a).length() / 2.0)
                .sum()
        };
        let one = (2.0 * SIGN_M).powi(2);
        assert!((blue(&route) - one).abs() < 0.1, "{}", blue(&route));
        // A small one has none.
        let mut small = route.clone();
        small.car_parks[0] = vec![[120.0, 12.0], [132.0, 12.0], [132.0, 20.0], [120.0, 20.0]];
        small.level_car_parks();
        assert_eq!(blue(&small), 0.0);
    }

    #[test]
    fn the_trees_of_a_car_park_grow_in_islands_its_lines_keep_off() {
        let mut route = parked();
        // Two that touch, one alone, one outside, a hedge.
        route.trees = vec![
            Tree(130.0, 14.5, 9.0, Tree::BROADLEAF),
            Tree(132.0, 14.6, 8.0, Tree::BROADLEAF),
            Tree(150.0, 22.0, 9.0, Tree::BROADLEAF),
            Tree(180.0, 22.0, 9.0, Tree::BROADLEAF),
            Tree(140.0, 22.0, 3.0, Tree::HEDGE),
        ];
        route.species.clear();
        let grass = rgb(grass_of(route.climate));
        let m = laid_out(&route).0;
        let green: Vec<[Vec3; 3]> = m
            .faces()
            .filter(|(_, color)| *color == grass)
            .map(|(corners, _)| corners)
            .collect();
        let area = |from: f32, to: f32| -> f32 {
            green
                .iter()
                .filter(|c| c.iter().all(|p| p.x > from && p.x < to))
                .map(|[a, b, c]| (*b - *a).cross(*c - *a).length() / 2.0)
                .sum()
        };
        assert!(
            (6.0..10.0).contains(&area(128.0, 134.0)),
            "{}",
            area(128.0, 134.0)
        );
        assert!(
            (3.0..4.5).contains(&area(148.0, 152.0)),
            "{}",
            area(148.0, 152.0)
        );
        assert!((area(0.0, 500.0) - area(128.0, 134.0) - area(148.0, 152.0)).abs() < 0.01);
        // No line of a bay in one.
        for (corners, color) in m.faces() {
            if color == rgb(0xe8e6df) {
                for p in corners {
                    assert!(
                        !((128.9..133.1).contains(&p.x) && (13.4..15.7).contains(&p.z)),
                        "{p}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_short_lane_along_a_car_park_is_its_aisle() {
        // Twelve metres wide, a one-way street 2.6 m from its south edge.
        let mut said: serde_json::Value =
            serde_json::from_str(include_str!("../../../scripts/tests/village.route.json"))
                .unwrap();
        said["car_parks"] =
            serde_json::json!([[[120.0, 12.0], [160.0, 12.0], [160.0, 24.0], [120.0, 24.0]]]);
        said["roads"].as_array_mut().unwrap().push(serde_json::json!(
            {"kind":0,"width":5,"points":[[118,26.6],[162,26.6]],"lanes":2,"oneway":1,"street":true}
        ));
        let route = Route::parse(&said.to_string()).unwrap();
        let lane = route
            .ways
            .iter()
            .find(|way| way.points[0] == [118.0, 26.6])
            .unwrap();
        assert!(lane.parking);
        let m = laid_out(&route).0;
        let lines: Vec<[Vec3; 3]> = m
            .faces()
            .filter(|(_, color)| *color == rgb(0xe8e6df))
            .map(|(corners, _)| corners)
            .collect();
        // One row, backed against the far side: the lane serves it.
        assert!(lines.len() >= 2 * 12, "{}", lines.len());
        assert!(lines.iter().flatten().all(|p| p.z < 18.5));
        // Its asphalt goes up to the lane's.
        let far = m.corners().map(|p| p.z).fold(f32::MIN, f32::max);
        assert!(far > 24.0 && far < 26.6, "{far}");
        // A street that is no lane of it stays one.
        said["roads"].as_array_mut().unwrap().last_mut().unwrap()["oneway"] = 0.into();
        let route = Route::parse(&said.to_string()).unwrap();
        assert!(
            route
                .ways
                .iter()
                .all(|way| way.points[0] != [118.0, 26.6] || !way.parking)
        );
    }

    #[test]
    fn a_bay_has_room_before_it_that_no_other_takes() {
        // Too narrow for two rows and a way between: one.
        let mut route = parked();
        route.car_parks[0] = vec![[120.0, 12.0], [160.0, 12.0], [160.0, 25.0], [120.0, 25.0]];
        route.level_car_parks();
        let rows = |route: &Route| {
            let m = car_parks(route);
            let lines: Vec<f32> = m
                .faces()
                .filter(|(_, color)| *color == rgb(0xe8e6df))
                .map(|([a, b, c], _)| (a.z + b.z + c.z) / 3.0)
                .collect();
            let middle = 18.5;
            (
                lines.iter().any(|z| *z < middle),
                lines.iter().any(|z| *z > middle),
            )
        };
        let (north, south) = rows(&route);
        assert!(north != south, "{north} {south}");
        // Wide enough: two.
        route.car_parks[0] = vec![[120.0, 12.0], [160.0, 12.0], [160.0, 28.0], [120.0, 28.0]];
        route.level_car_parks();
        assert_eq!(rows(&route), (true, true));
        // No room at all: none.
        route.car_parks[0] = vec![[120.0, 12.0], [160.0, 12.0], [160.0, 18.0], [120.0, 18.0]];
        route.level_car_parks();
        assert_eq!(rows(&route), (false, false));
    }

    #[test]
    fn its_bays_are_on_both_sides_of_its_aisle() {
        // An aisle 5 m wide along the car park's middle, z = 22.
        let mut route = parked();
        route.ways.push(
            serde_json::from_str(
                r#"{"kind":0,"width":5,"points":[[118,22],[162,22]],"lanes":2,"parking":true}"#,
            )
            .unwrap(),
        );
        let m = laid_out(&route).0;
        let lines: Vec<[glam::Vec3; 3]> = m
            .faces()
            .filter(|(_, color)| *color == rgb(0xe8e6df))
            .map(|(corners, _)| corners)
            .collect();
        let (north, south) = (
            lines
                .iter()
                .filter(|c| c.iter().all(|p| p.z > 24.5))
                .count(),
            lines
                .iter()
                .filter(|c| c.iter().all(|p| p.z < 19.5))
                .count(),
        );
        // Some fifteen lines a side, two triangles each.
        assert!(north >= 2 * 12 && south >= 2 * 12, "{north} {south}");
        assert_eq!(north + south, lines.len());
        // Square to the aisle: each line 5 m long across it, narrow along it.
        for corners in &lines {
            let span = |f: fn(&glam::Vec3) -> f32| {
                let values = corners.iter().map(f);
                values.clone().fold(f32::MIN, f32::max) - values.fold(f32::MAX, f32::min)
            };
            assert!(span(|p| p.x) <= LINE_M + 1e-3, "{corners:?}");
        }
        // And none along its sides, which it has no need of.
        assert!(
            lines
                .iter()
                .all(|c| c.iter().all(|p| p.z > 13.0 && p.z < 31.0))
        );
        // A narrow one, 14 m across: shorter bays on both sides.
        route.car_parks[0] = vec![[120.0, 15.0], [160.0, 15.0], [160.0, 29.0], [120.0, 29.0]];
        route.level_car_parks();
        let m = laid_out(&route).0;
        let lines: Vec<[glam::Vec3; 3]> = m
            .faces()
            .filter(|(_, color)| *color == rgb(0xe8e6df))
            .map(|(corners, _)| corners)
            .collect();
        let north = lines.iter().filter(|c| c.iter().all(|p| p.z > 24.5));
        let south = lines.iter().filter(|c| c.iter().all(|p| p.z < 19.5));
        assert!(north.count() >= 2 * 12 && south.count() >= 2 * 12);
        assert!(
            lines
                .iter()
                .all(|c| c.iter().all(|p| p.z > 15.0 && p.z < 29.0))
        );
    }
}
