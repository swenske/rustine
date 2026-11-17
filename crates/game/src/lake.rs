//! Life on and by the water near the road: ducks and swans on a pond or a
//! lake, rowing boats, pedalos and windsurfers on a larger one, a fish
//! that jumps now and then, anglers on the bank; on a beach (sand by the
//! water) people in the sun and swimmers, by day in summer; and at night
//! a fire on the beach, people around it, one with a guitar.
//!
//! Placed from what a route says of its land, with numbers drawn from
//! positions ([`dice`]), so the same at every ride; what moves is drawn
//! and moved by the game shell, what does not comes as one mesh each. The
//! season keeps some of it home ([`Lake::in_season`]); the hour and the
//! weather the shell's to say ([`Lake::shown`]).

use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::fmt;

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Cover, Houses, Line, Route, Way, Ways};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::life::{HAIR, Path, SKIN, cover_at, dice, facing, pen, person, pick};
use crate::season::Season;

/// Up to how far from the road a lake is looked at, and its life placed,
/// metres.
const REACH_M: f32 = 260.0;
const PLACED_M: f32 = 170.0;
/// The smallest water that has life of its own, square metres.
const POND_M2: f32 = 2_000.0;
/// From how large a lake has boats, pedalos, windsurfers.
const BOATS_M2: f32 = 25_000.0;
const PEDALOS_M2: f32 = 40_000.0;
const WINDSURF_M2: f32 = 80_000.0;
/// How many lakes near a route have life, at most.
const LAKES: usize = 8;

/// What floats on the water, going round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Afloat {
    /// A few ducks, one after the other.
    Ducks,
    /// A pair of swans.
    Swans,
    Rowboat,
    Pedalo,
    Windsurf,
}

impl Afloat {
    /// How many go together, one behind the other, and how far apart.
    pub fn company(self, seed: u32) -> (u32, f32) {
        match self {
            Self::Ducks => (3 + (dice(seed, 1) * 3.0) as u32, 0.9),
            Self::Swans => (2, 1.6),
            _ => (1, 0.0),
        }
    }
}

/// A mesh already where it stands: what does not move of a beach, a
/// fire, an angler.
#[derive(Clone, Default)]
pub struct Still(pub FlatMesh);

impl fmt::Debug for Still {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Still({} triangles)", self.0.triangle_count())
    }
}

/// Life on or by a lake.
#[derive(Debug, Clone)]
pub enum Lake {
    /// Going round on the water: `s` metres along its ring to start with,
    /// at `speed` m/s.
    Afloat {
        what: Afloat,
        path: Path,
        s: f32,
        speed: f32,
        seed: u32,
    },
    /// A fish that jumps out of the water now and then, around `at`.
    Fish { at: Vec3, seed: u32 },
    /// Somebody fishing from the bank: the angler, the stool and the rod.
    Angler(Still),
    /// People on a beach: on their towels, under a parasol, standing; and
    /// swimmers (where their head is, which way they swim).
    Beach {
        people: Still,
        swimmers: Vec<(Vec3, f32, u32)>,
    },
    /// A fire on a beach at night, people around it and a guitar: its
    /// logs, stones and people, and where its flames are.
    Fire { around: Still, at: Vec3 },
}

impl Lake {
    /// Whether it is out at all in that season: the beach, the pedalos and
    /// the windsurfers in summer, boats from spring to autumn, the fish
    /// and the fire but in winter; ducks, swans and anglers all year.
    pub fn in_season(&self, season: Season) -> bool {
        match self {
            Self::Afloat {
                what: Afloat::Pedalo | Afloat::Windsurf,
                ..
            }
            | Self::Beach { .. } => season == Season::Summer,
            Self::Afloat {
                what: Afloat::Rowboat,
                ..
            }
            | Self::Fish { .. }
            | Self::Fire { .. } => season != Season::Winter,
            _ => true,
        }
    }

    /// Whether it is out now, from how dark it is (0 day, 1 night) and how
    /// hard it rains (0 to 1): what is a day out by day and dry, the fire
    /// at night and dry, the anglers by day, ducks and swans always.
    pub fn shown(&self, night: f32, rain: f32) -> bool {
        match self {
            Self::Afloat {
                what: Afloat::Ducks | Afloat::Swans,
                ..
            } => true,
            Self::Afloat { .. } => night < 0.4 && rain < 0.3,
            Self::Fish { .. } => night < 0.6,
            Self::Angler(_) => night < 0.5 && rain < 0.5,
            Self::Beach { .. } => night < 0.35 && rain < 0.15,
            Self::Fire { .. } => night > 0.55 && rain < 0.15,
        }
    }
}

/// The grid's cells, as a route's terrain has them.
struct Cells<'a> {
    route: &'a Route,
    nx: usize,
    nz: usize,
}

impl Cells<'_> {
    fn count(&self) -> usize {
        self.nx * self.nz
    }

    fn of(&self, p: Vec2) -> Option<usize> {
        let g = &self.route.grid;
        let (i, j) = ((p.x - g.x0) / g.cell, (p.y - g.z0) / g.cell);
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.nx && (j as usize) < self.nz)
            .then(|| j as usize * self.nx + i as usize)
    }

    fn centre(&self, c: usize) -> Vec2 {
        let g = &self.route.grid;
        Vec2::new(
            g.x0 + ((c % self.nx) as f32 + 0.5) * g.cell,
            g.z0 + ((c / self.nx) as f32 + 0.5) * g.cell,
        )
    }

    fn cover(&self, c: usize) -> (Cover, u8) {
        let (cover, tint, _) = self.route.grid.cover(c % self.nx, c / self.nx);
        (cover, tint)
    }

    fn water(&self, c: usize) -> bool {
        self.cover(c).0 == Cover::Water
    }

    /// The cells beside one, up, down, left and right.
    fn beside(&self, c: usize) -> impl Iterator<Item = usize> + '_ {
        let (i, j) = (c % self.nx, c / self.nx);
        [(0, -1), (0, 1), (-1, 0), (1, 0)]
            .into_iter()
            .filter_map(move |(di, dj): (i32, i32)| {
                let (i, j) = (i as i32 + di, j as i32 + dj);
                (i >= 0 && j >= 0 && (i as usize) < self.nx && (j as usize) < self.nz)
                    .then(|| j as usize * self.nx + i as usize)
            })
    }

    /// How many cells each is from those `from` holds, counted up to
    /// `most` (further: `u16::MAX`), going only where `through` allows.
    fn spread(&self, from: &[usize], most: u16, through: impl Fn(usize) -> bool) -> Vec<u16> {
        let mut far = vec![u16::MAX; self.count()];
        let mut queue = VecDeque::new();
        for &c in from {
            far[c] = 0;
            queue.push_back(c);
        }
        while let Some(c) = queue.pop_front() {
            if far[c] >= most {
                continue;
            }
            for n in self.beside(c) {
                if far[n] == u16::MAX && through(n) {
                    far[n] = far[c] + 1;
                    queue.push_back(n);
                }
            }
        }
        far
    }
}

/// A body of water near the road: its cells, the level of its water, how
/// large it is, and whether it flows (a river, a canal: the tint 1 of its
/// cells, as the importer says it).
struct Water {
    cells: Vec<usize>,
    level: f32,
    area_m2: f32,
    flows: bool,
}

/// Whether a point and the ground `margin` metres around it all lie in
/// water.
fn clear_water(route: &Route, p: Vec2, margin: f32) -> bool {
    let wet = |q: Vec2| cover_at(route, q) == Some(Cover::Water);
    wet(p)
        && (0..8).all(|n| {
            let a = n as f32 / 8.0 * TAU;
            wet(p + Vec2::new(a.cos(), a.sin()) * margin)
        })
}

/// A ring on open water around `centre`, `radius` metres (squashed across
/// by `squash`), turned by `turn`: every point of it at least `margin`
/// metres from the bank. Tried smaller where it would not fit.
fn ring_on_water(
    route: &Route,
    centre: Vec2,
    radius: f32,
    squash: f32,
    turn: f32,
    level: f32,
    margin: f32,
) -> Option<Path> {
    let (sin, cos) = turn.sin_cos();
    let mut radius = radius;
    for _ in 0..4 {
        let points: Vec<Vec2> = (0..=24)
            .map(|n| {
                let a = n as f32 / 24.0 * TAU;
                let local = Vec2::new(a.cos() * radius, a.sin() * radius * squash);
                centre + Vec2::new(local.x * cos - local.y * sin, local.x * sin + local.y * cos)
            })
            .collect();
        if points.iter().all(|p| clear_water(route, *p, margin)) {
            return Path::new(
                points
                    .into_iter()
                    .map(|p| Vec3::new(p.x, level, p.y))
                    .collect(),
            );
        }
        radius *= 0.65;
    }
    None
}

/// What lives on and by the water near the road.
pub fn life(route: &Route) -> Vec<Lake> {
    let g = &route.grid;
    if g.nx == 0 || g.nz == 0 || route.line.is_empty() {
        return Vec::new();
    }
    let cells = Cells {
        route,
        nx: g.nx,
        nz: g.nz,
    };
    let road: Vec<usize> = route
        .line
        .iter()
        .filter_map(|p| cells.of(Vec2::new(p[0], p[1])))
        .collect();
    let reach = (REACH_M / g.cell).ceil() as u16;
    let from_road = cells.spread(&road, reach, |_| true);

    // The bodies of water the road comes near, the nearest first.
    let mut seen = vec![false; cells.count()];
    let mut waters = Vec::new();
    for c in 0..cells.count() {
        if seen[c] || !cells.water(c) {
            continue;
        }
        let mut body = vec![c];
        seen[c] = true;
        let mut k = 0;
        while k < body.len() {
            for n in cells.beside(body[k]) {
                if !seen[n] && cells.water(n) {
                    seen[n] = true;
                    body.push(n);
                }
            }
            k += 1;
        }
        let area_m2 = body.len() as f32 * g.cell * g.cell;
        let nearest = body.iter().map(|c| from_road[*c]).min().unwrap_or(u16::MAX);
        if area_m2 >= POND_M2 && nearest <= reach {
            let p = cells.centre(body[0]);
            let flowing = body.iter().filter(|c| cells.cover(**c).1 == 1).count();
            waters.push((
                nearest,
                Water {
                    level: g.height(p.x, p.y) + 0.02,
                    flows: flowing * 2 > body.len(),
                    cells: body,
                    area_m2,
                },
            ));
        }
    }
    waters.sort_by_key(|(nearest, water)| (*nearest, water.cells[0]));

    let houses = Houses::of(&route.buildings);
    let (line, ways) = (Line::of(route), Ways::of(route));
    let on_a_way = |p: Vec2, margin: f32| {
        ways.within(p.x, p.y, |way| {
            (way.kind != Way::STREAM).then_some(way.width / 2.0 + margin)
        })
    };
    let off_the_road = |p: Vec2, margin: f32| {
        line.off(p.x, p.y).is_none_or(|(d, k, _)| {
            let beside = route.beside(k);
            d > beside
                .park
                .map_or(beside.walk.1, |park| park.1)
                .max(beside.edge + route.shoulder_at(k))
                + margin
        })
    };
    let placed = (PLACED_M / g.cell).ceil() as u16;

    let mut out = Vec::new();
    for (_, water) in waters.into_iter().take(LAKES) {
        let seed = water.cells[0] as u32;
        let level = water.level;
        // How far each of its cells is from its bank, in cells.
        let shore: Vec<usize> = water
            .cells
            .iter()
            .copied()
            .filter(|c| cells.beside(*c).any(|n| !cells.water(n)))
            .collect();
        let from_shore = cells.spread(&shore, 12, |n| cells.water(n));
        // Its cells near enough the road to be seen, shuffled by the dice.
        let mut near: Vec<usize> = water
            .cells
            .iter()
            .copied()
            .filter(|c| from_road[*c] <= placed)
            .collect();
        near.sort_by(|a, b| dice(*a as u32, seed).total_cmp(&dice(*b as u32, seed)));
        let open =
            |c: usize, cells_out: u16| from_shore[c] != u16::MAX && from_shore[c] >= cells_out;
        let big = water.area_m2;

        // What goes round on it.
        let mut afloat =
            |what: Afloat, many: usize, out_cells: u16, radius: (f32, f32), speed: f32| {
                let mut put = 0;
                for (n, c) in near.iter().filter(|c| open(**c, out_cells)).enumerate() {
                    if put >= many || n > 60 {
                        break;
                    }
                    let k = *c as u32 ^ (what as u32) << 24;
                    let r = radius.0 + dice(k, 2) * (radius.1 - radius.0);
                    let margin = if matches!(what, Afloat::Ducks | Afloat::Swans) {
                        2.0
                    } else {
                        4.0
                    };
                    if let Some(path) = ring_on_water(
                        route,
                        cells.centre(*c),
                        r,
                        0.5 + dice(k, 3) * 0.5,
                        dice(k, 4) * TAU,
                        level,
                        margin,
                    ) {
                        let way = if dice(k, 5) < 0.5 { 1.0 } else { -1.0 };
                        out.push(Lake::Afloat {
                            what,
                            s: dice(k, 6) * path.length(),
                            path,
                            speed: speed * (0.8 + 0.4 * dice(k, 7)) * way,
                            seed: k,
                        });
                        put += 1;
                    }
                }
            };
        afloat(
            Afloat::Ducks,
            (1.0 + big / 30_000.0).min(3.0) as usize,
            1,
            (4.0, 9.0),
            0.35,
        );
        if big >= 2.0 * POND_M2 {
            afloat(Afloat::Swans, 1, 1, (7.0, 14.0), 0.3);
        }
        if big >= BOATS_M2 {
            afloat(
                Afloat::Rowboat,
                1 + (dice(seed, 8) * 2.0) as usize,
                2,
                (12.0, 24.0),
                0.9,
            );
        }
        // Pedalos and windsurfers on still water, not on a river.
        if big >= PEDALOS_M2 && !water.flows {
            afloat(
                Afloat::Pedalo,
                1 + (dice(seed, 9) * 3.0) as usize,
                2,
                (10.0, 18.0),
                0.8,
            );
        }
        if big >= WINDSURF_M2 && !water.flows {
            afloat(
                Afloat::Windsurf,
                1 + (dice(seed, 10) * 2.0) as usize,
                3,
                (30.0, 55.0),
                4.5,
            );
        }

        // Fish, here and there away from the bank.
        for c in near.iter().filter(|c| open(**c, 1)).take(3) {
            let p = cells.centre(*c);
            out.push(Lake::Fish {
                at: Vec3::new(p.x, level, p.y),
                seed: *c as u32,
            });
        }

        // Anglers on the bank, where it is grass and nobody passes.
        let mut anglers = 0;
        let most = 1 + (dice(seed, 11) * 3.0) as usize;
        for c in near.iter().filter(|c| from_shore[**c] == 0) {
            if anglers >= most {
                break;
            }
            let Some(land) = cells.beside(*c).find(|n| {
                matches!(
                    cells.cover(*n).0,
                    Cover::Grass | Cover::Meadow | Cover::Fallow
                )
            }) else {
                continue;
            };
            let (wet, dry) = (cells.centre(*c), cells.centre(land));
            let towards = (wet - dry).normalize_or(Vec2::X);
            // The bank: where the water starts, walking from the land.
            let Some(edge) = (0..=20)
                .map(|n| dry + towards * (n as f32 * 0.5))
                .find(|p| cover_at(route, *p) == Some(Cover::Water))
            else {
                continue;
            };
            let at = edge - towards * 1.1;
            if on_a_way(at, 1.5) || !off_the_road(at, 3.0) || houses.within(at.x, at.y, 3.0) {
                continue;
            }
            let k = *c as u32;
            let ground = Vec3::new(at.x, g.height(at.x, at.y).max(level), at.y);
            out.push(Lake::Angler(Still(angler(
                ground,
                facing(towards),
                k,
                level,
            ))));
            anglers += 1;
        }

        // A beach: sand by its water.
        let wet: Vec<usize> = water.cells.clone();
        let by_water = cells.spread(&wet, 4, |n| cells.cover(n) == (Cover::Sand, 0));
        let mut sand: Vec<usize> = (0..cells.count())
            .filter(|c| {
                by_water[*c] != u16::MAX
                    && by_water[*c] > 0
                    && cells.cover(*c) == (Cover::Sand, 0)
                    && from_road[*c] <= placed + 4
            })
            .collect();
        if sand.len() >= 3 {
            sand.sort_by(|a, b| {
                dice(*a as u32, seed ^ 0xbeac).total_cmp(&dice(*b as u32, seed ^ 0xbeac))
            });
            if let Some((people, swimmers, fire)) =
                beach(route, &cells, &sand, &by_water, level, &|p| {
                    !on_a_way(p, 1.0) && off_the_road(p, 2.0) && !houses.within(p.x, p.y, 1.0)
                })
            {
                out.push(Lake::Beach {
                    people: Still(people),
                    swimmers,
                });
                if let Some((around, at)) = fire {
                    out.push(Lake::Fire {
                        around: Still(around),
                        at,
                    });
                }
            }
        }
    }
    out
}

/// A pose on the beach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pose {
    Lying,
    Sitting,
    Standing,
}

/// The people of a beach (on their towels, under parasols, standing), its
/// swimmers, and its fire for the night with the people around it.
#[allow(clippy::type_complexity)]
fn beach(
    route: &Route,
    cells: &Cells,
    sand: &[usize],
    by_water: &[u16],
    level: f32,
    free: &dyn Fn(Vec2) -> bool,
) -> Option<(FlatMesh, Vec<(Vec3, f32, u32)>, Option<(FlatMesh, Vec3)>)> {
    let sandy = |p: Vec2| cover_at(route, p) == Some(Cover::Sand);
    let wet = |p: Vec2| cover_at(route, p) == Some(Cover::Water);
    // Towards the water from a point of the beach: the nearest wet cell.
    let to_water = |p: Vec2| {
        let mut best = (f32::MAX, Vec2::X);
        for n in 0..16 {
            let a = n as f32 / 16.0 * TAU;
            let dir = Vec2::new(a.cos(), a.sin());
            if let Some(d) = (1..=12).map(|k| k as f32 * 2.5).find(|d| wet(p + dir * *d))
                && d < best.0
            {
                best = (d, dir);
            }
        }
        best
    };
    let cell = route.grid.cell;
    let mut people = FlatMesh::new();
    let mut spots: Vec<Vec2> = Vec::new();
    let most = (sand.len() * 2).clamp(6, 26);
    for (n, c) in sand.iter().cycle().take(sand.len() * 3).enumerate() {
        if spots.len() >= most {
            break;
        }
        let k = *c as u32 ^ (n as u32) << 20;
        let p = cells.centre(*c) + Vec2::new(dice(k, 1) - 0.5, dice(k, 2) - 0.5) * cell;
        let (towards, dir) = to_water(p);
        if !sandy(p) || towards < 2.0 || !free(p) || spots.iter().any(|q| q.distance(p) < 2.4) {
            continue;
        }
        let pose = match dice(k, 3) {
            d if d < 0.55 => Pose::Lying,
            d if d < 0.85 => Pose::Sitting,
            _ => Pose::Standing,
        };
        let ground = Vec3::new(p.x, route.grid.height(p.x, p.y), p.y);
        // Lying along the beach, else facing the water.
        let turn = facing(dir)
            + if pose == Pose::Lying {
                dice(k, 4) * PI
            } else {
                0.0
            };
        bather(&mut people, ground, turn, k, pose);
        if pose == Pose::Lying && dice(k, 5) < 0.35 {
            let side = Vec2::new(dir.y, -dir.x);
            let at = p + side * 1.0;
            parasol(
                &mut people,
                Vec3::new(at.x, route.grid.height(at.x, at.y), at.y),
                k,
            );
        }
        spots.push(p);
    }
    if spots.len() < 3 {
        return None;
    }
    // Swimmers in the water off the beach.
    let mut swimmers = Vec::new();
    for (n, spot) in spots.iter().enumerate() {
        let k = n as u32 ^ 0x5a1;
        if swimmers.len() >= 8 || dice(k, 6) < 0.45 {
            continue;
        }
        let (towards, dir) = to_water(*spot);
        if towards > 30.0 {
            continue;
        }
        let at = *spot + dir * (towards + 3.0 + dice(k, 7) * 9.0);
        if clear_water(route, at, 1.5) {
            let across = Vec2::new(dir.y, -dir.x) * if dice(k, 8) < 0.5 { 1.0 } else { -1.0 };
            swimmers.push((Vec3::new(at.x, level, at.y), facing(across + dir * 0.3), k));
        }
    }
    // The fire: at the back of the beach, as far from the water as it goes.
    let back = sand
        .iter()
        .filter(|c| free(cells.centre(**c)))
        .max_by_key(|c| (by_water[**c], **c));
    let fire = back.map(|c| {
        let p = cells.centre(*c);
        let at = Vec3::new(p.x, route.grid.height(p.x, p.y), p.y);
        (campfire(at, *c as u32), at)
    });
    Some((people, swimmers, fire))
}

const TOWELS: [u32; 6] = [0xe63946, 0xf4a261, 0x2a9d8f, 0x457b9d, 0xffd166, 0xf1faee];
const SWIMWEAR: [u32; 6] = [0x1d3557, 0xe63946, 0x2a9d8f, 0x22223b, 0xff006e, 0x3a86ff];

/// Somebody on the beach: lying on a towel, sitting on it, or standing.
fn bather(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32, pose: Pose) {
    let (skin, suit, hair) = (
        pick(&SKIN, k, 21),
        pick(&SWIMWEAR, k, 22),
        pick(&HAIR, k, 23),
    );
    let mut p = pen(m, at, turn);
    if pose != Pose::Standing {
        p.block(
            Vec3::new(0.0, 0.01, 0.0),
            Vec3::new(0.42, 0.012, 0.95),
            pick(&TOWELS, k, 24),
        );
    }
    match pose {
        Pose::Lying => {
            p.block(
                Vec3::new(0.0, 0.12, -0.12),
                Vec3::new(0.17, 0.09, 0.26),
                skin,
            );
            p.block(
                Vec3::new(0.0, 0.125, 0.16),
                Vec3::new(0.175, 0.095, 0.1),
                suit,
            );
            for side in [-0.085, 0.085] {
                p.block(
                    Vec3::new(side, 0.09, 0.6),
                    Vec3::new(0.07, 0.065, 0.36),
                    skin,
                );
            }
            p.ball(Vec3::new(0.0, 0.13, -0.52), 0.11, skin);
            p.block(
                Vec3::new(0.0, 0.2, -0.54),
                Vec3::new(0.09, 0.03, 0.09),
                hair,
            );
        }
        Pose::Sitting => {
            p.block(
                Vec3::new(0.0, 0.2, 0.15),
                Vec3::new(0.175, 0.09, 0.12),
                suit,
            );
            p.block(Vec3::new(0.0, 0.47, 0.17), Vec3::new(0.17, 0.2, 0.1), skin);
            for side in [-0.085, 0.085] {
                p.block(
                    Vec3::new(side, 0.1, -0.25),
                    Vec3::new(0.07, 0.07, 0.32),
                    skin,
                );
                p.tilted(
                    Vec3::new(side * 2.8, 0.36, 0.32),
                    Vec3::new(0.045, 0.24, 0.05),
                    Quat::from_rotation_x(-0.5),
                    skin,
                );
            }
            p.ball(Vec3::new(0.0, 0.8, 0.17), 0.11, skin);
            p.block(
                Vec3::new(0.0, 0.88, 0.18),
                Vec3::new(0.09, 0.035, 0.1),
                hair,
            );
        }
        Pose::Standing => {
            for side in [-0.09, 0.09] {
                p.block(
                    Vec3::new(side, 0.42, 0.0),
                    Vec3::new(0.07, 0.42, 0.08),
                    skin,
                );
                p.block(
                    Vec3::new(side * 2.7, 1.12, 0.0),
                    Vec3::new(0.05, 0.28, 0.06),
                    skin,
                );
            }
            p.block(Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.18, 0.1, 0.11), suit);
            p.block(Vec3::new(0.0, 1.2, 0.0), Vec3::new(0.18, 0.22, 0.1), skin);
            p.ball(Vec3::new(0.0, 1.57, 0.0), 0.115, skin);
            p.block(
                Vec3::new(0.0, 1.655, 0.02),
                Vec3::new(0.1, 0.045, 0.11),
                hair,
            );
        }
    }
}

const CANVAS: [u32; 5] = [0xe63946, 0xf4f1de, 0x3d85c6, 0xf2cc8f, 0x81b29a];

/// A beach parasol, open.
fn parasol(m: &mut FlatMesh, at: Vec3, k: u32) {
    m.beam(at, at + Vec3::Y * 2.0, 0.04, rgb(0xd8d5cf));
    m.cone(
        at + Vec3::Y * 1.75,
        1.05,
        0.4,
        8,
        dice(k, 31),
        pick(&CANVAS, k, 32),
    );
}

/// A fire for the night: its stones, its logs, and people sitting around
/// it on logs, one of them with a guitar. Its flames are drawn apart
/// ([`flame`]).
fn campfire(at: Vec3, k: u32) -> FlatMesh {
    let mut m = FlatMesh::new();
    let wood = rgb(0x5b3a24);
    for n in 0..9 {
        let a = n as f32 / 9.0 * TAU;
        let p = at + Vec3::new(a.cos() * 0.55, 0.06, a.sin() * 0.55);
        m.icosahedron(p, Vec3::splat(0.1 / 1.9), rgb(0x77736c), rgb(0x8f8a82));
    }
    for n in 0..5 {
        let a = n as f32 / 5.0 * TAU;
        m.beam(
            at + Vec3::new(a.cos() * 0.38, 0.02, a.sin() * 0.38),
            at + Vec3::Y * 0.42,
            0.07,
            wood,
        );
    }
    let around = 4 + (dice(k, 41) * 2.0) as u32;
    for n in 0..around {
        let a = (n as f32 + dice(k, 42) * 0.3) / around as f32 * TAU;
        let seat = at + Vec3::new(a.cos() * 1.75, 0.0, a.sin() * 1.75);
        let turn = facing(Vec2::new(-a.cos(), -a.sin()));
        // The log each sits on, across the way they look.
        let mut p = pen(&mut m, seat, turn);
        p.block(Vec3::new(0.0, 0.2, 0.08), Vec3::new(0.4, 0.2, 0.16), wood);
        person(&mut m, seat + Vec3::Y * 0.02, turn, k ^ (n << 8), true);
        if n == 0 {
            // The guitar, on the knees, its neck to the left.
            let mut p = pen(&mut m, seat, turn);
            p.ball(Vec3::new(0.05, 0.62, -0.26), 0.17, rgb(0xa86b32));
            p.block(
                Vec3::new(0.05, 0.62, -0.3),
                Vec3::new(0.05, 0.05, 0.015),
                rgb(0x2b1d12),
            );
            p.tilted(
                Vec3::new(-0.3, 0.72, -0.27),
                Vec3::new(0.3, 0.025, 0.02),
                Quat::from_rotation_z(-0.25),
                rgb(0x3b2616),
            );
        }
    }
    m
}

/// The flames of a fire, around their foot: what glows.
pub fn flame() -> FlatMesh {
    let mut m = FlatMesh::new();
    m.cone(Vec3::ZERO, 0.32, 0.85, 6, 0.0, rgb(0xff7a1a));
    m.cone(Vec3::new(0.06, 0.0, 0.04), 0.2, 1.1, 5, 0.6, rgb(0xffc94a));
    m
}

/// Somebody fishing from the bank, at `at` facing the water: on a stool,
/// the rod out over the water and its line down to it.
fn angler(at: Vec3, turn: f32, k: u32, level: f32) -> FlatMesh {
    let mut m = FlatMesh::new();
    let mut p = pen(&mut m, at, turn);
    p.block(
        Vec3::new(0.0, 0.2, 0.05),
        Vec3::new(0.18, 0.2, 0.18),
        rgb(0x3f4a3c),
    );
    p.block(
        Vec3::new(0.45, 0.15, 0.1),
        Vec3::new(0.14, 0.15, 0.14),
        rgb(0x6b7d5c),
    );
    person(&mut m, at + Vec3::Y * 0.04, turn, k, true);
    let to = |local: Vec3| at + Quat::from_rotation_y(turn) * local;
    let tip = to(Vec3::new(0.25, 2.4, -3.3));
    m.beam(to(Vec3::new(0.12, 0.75, -0.3)), tip, 0.035, rgb(0x2b2b2e));
    let float = to(Vec3::new(0.3, 0.0, -4.4));
    m.beam(
        tip,
        Vec3::new(float.x, level + 0.03, float.z),
        0.008,
        rgb(0xd8d8d8),
    );
    m.icosahedron(
        Vec3::new(float.x, level + 0.04, float.z),
        Vec3::splat(0.04 / 1.9),
        rgb(0xe63946),
        rgb(0xffffff),
    );
    m
}

const HULLS: [u32; 4] = [0xf2efe6, 0x2f6d8f, 0x9c3d2e, 0x3f6b3a];
const PEDALOS: [u32; 3] = [0xffd166, 0xf4f1de, 0x4cc9f0];
const SAILS: [u32; 5] = [0xff006e, 0xffbe0b, 0x3a86ff, 0x8338ec, 0xfb5607];

/// The models of what floats, around where it floats (on the water at 0),
/// facing -z, in `looks` of each.
pub const LOOKS: u32 = 3;

pub fn afloat_model(what: Afloat, k: u32) -> FlatMesh {
    let mut m = FlatMesh::new();
    match what {
        Afloat::Ducks => duck(&mut m, k),
        Afloat::Swans => swan(&mut m),
        Afloat::Rowboat => rowboat(&mut m, k),
        Afloat::Pedalo => pedalo(&mut m, k),
        Afloat::Windsurf => windsurf(&mut m, k),
    }
    m
}

fn duck(m: &mut FlatMesh, k: u32) {
    let drake = k.is_multiple_of(2);
    let body = if drake { rgb(0x8a7a66) } else { rgb(0x7a5c3e) };
    let head = if drake { rgb(0x1f5c3a) } else { rgb(0x6b4c30) };
    m.icosahedron(
        Vec3::new(0.0, 0.07, 0.0),
        Vec3::new(0.12, 0.08, 0.2) / 1.9,
        body,
        mix(body, [1.0; 4], 0.1),
    );
    m.icosahedron(
        Vec3::new(0.0, 0.2, -0.16),
        Vec3::splat(0.065 / 1.9),
        head,
        head,
    );
    m.cuboid(
        Vec3::new(0.0, 0.19, -0.24),
        Vec3::new(0.025, 0.012, 0.035),
        Quat::IDENTITY,
        rgb(0xe9b03a),
    );
}

fn swan(m: &mut FlatMesh) {
    let white = rgb(0xf6f4ee);
    m.icosahedron(
        Vec3::new(0.0, 0.14, 0.05),
        Vec3::new(0.24, 0.16, 0.4) / 1.9,
        white,
        white,
    );
    m.limb(
        Vec3::new(0.0, 0.2, -0.25),
        Vec3::new(0.0, 0.72, -0.34),
        0.09,
        0.06,
        0.0,
        white,
    );
    m.icosahedron(
        Vec3::new(0.0, 0.74, -0.4),
        Vec3::splat(0.065 / 1.9),
        white,
        white,
    );
    m.cuboid(
        Vec3::new(0.0, 0.72, -0.5),
        Vec3::new(0.022, 0.018, 0.05),
        Quat::IDENTITY,
        rgb(0xe8762a),
    );
}

fn rowboat(m: &mut FlatMesh, k: u32) {
    let hull = rgb(HULLS[k as usize % HULLS.len()]);
    let inside = rgb(0x8b6a48);
    let mut p = pen(m, Vec3::ZERO, 0.0);
    p.block(Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.5, 0.1, 1.3), hull);
    for side in [-1.0, 1.0] {
        p.block(
            Vec3::new(side * 0.55, 0.28, 0.0),
            Vec3::new(0.05, 0.16, 1.3),
            hull,
        );
    }
    p.block(Vec3::new(0.0, 0.28, 1.3), Vec3::new(0.55, 0.16, 0.05), hull);
    p.tilted(
        Vec3::new(0.0, 0.3, -1.45),
        Vec3::new(0.4, 0.15, 0.25),
        Quat::from_rotation_x(0.5),
        hull,
    );
    p.block(
        Vec3::new(0.0, 0.19, 0.0),
        Vec3::new(0.45, 0.01, 1.2),
        inside,
    );
    p.block(
        Vec3::new(0.0, 0.38, 0.15),
        Vec3::new(0.5, 0.03, 0.14),
        inside,
    );
    // The rower faces the stern; the oars out on both sides.
    person(m, Vec3::new(0.0, 0.06, 0.15), PI, k, true);
    for side in [-1.0, 1.0] {
        m.beam(
            Vec3::new(side * 0.25, 0.72, -0.05),
            Vec3::new(side * 2.1, -0.02, 0.25),
            0.05,
            rgb(0xc9a46b),
        );
    }
}

fn pedalo(m: &mut FlatMesh, k: u32) {
    let hull = rgb(PEDALOS[k as usize % PEDALOS.len()]);
    let mut p = pen(m, Vec3::ZERO, 0.0);
    for side in [-1.0, 1.0] {
        p.block(
            Vec3::new(side * 0.62, 0.15, 0.0),
            Vec3::new(0.24, 0.17, 1.3),
            hull,
        );
        p.tilted(
            Vec3::new(side * 0.62, 0.2, -1.35),
            Vec3::new(0.22, 0.12, 0.2),
            Quat::from_rotation_x(0.6),
            hull,
        );
    }
    p.block(
        Vec3::new(0.0, 0.36, 0.1),
        Vec3::new(0.86, 0.05, 0.85),
        rgb(0xf4f1de),
    );
    p.block(Vec3::new(0.0, 0.62, 0.5), Vec3::new(0.7, 0.24, 0.05), hull);
    for (n, side) in [-0.32f32, 0.32].into_iter().enumerate() {
        person(
            m,
            Vec3::new(side, 0.12, 0.25),
            0.0,
            k ^ (n as u32 + 1) << 4,
            true,
        );
    }
}

fn windsurf(m: &mut FlatMesh, k: u32) {
    let sail = rgb(SAILS[k as usize % SAILS.len()]);
    m.cuboid(
        Vec3::new(0.0, 0.05, 0.0),
        Vec3::new(0.3, 0.05, 1.25),
        Quat::IDENTITY,
        rgb(0xf6f4ee),
    );
    let (foot, top, clew) = (
        Vec3::new(0.0, 0.1, -0.3),
        Vec3::new(-0.35, 4.5, 0.0),
        Vec3::new(-0.15, 1.3, 1.7),
    );
    m.beam(foot, top, 0.05, rgb(0x2b2b2e));
    m.quad_both(foot, top, clew, clew, Vec3::X, sail);
    m.beam(
        Vec3::new(-0.05, 1.35, -0.2),
        Vec3::new(-0.1, 1.25, 1.5),
        0.04,
        rgb(0x2b2b2e),
    );
    // The surfer stands across the board, leaning back from the boom.
    let mut body = FlatMesh::new();
    person(&mut body, Vec3::ZERO, -PI / 2.0, k, false);
    let lean = Quat::from_rotation_z(-0.25);
    for (corners, color) in body.faces() {
        let [a, b, c] = corners.map(|v| lean * v + Vec3::new(0.55, 0.1, 0.5));
        m.tri(a, b, c, color);
    }
}

/// A fish, its nose to -z: what jumps.
pub fn fish() -> FlatMesh {
    let mut m = FlatMesh::new();
    let silver = rgb(0xaeb6bd);
    m.icosahedron(
        Vec3::ZERO,
        Vec3::new(0.05, 0.08, 0.2) / 1.9,
        silver,
        rgb(0xdfe5ea),
    );
    m.quad_both(
        Vec3::new(0.0, 0.0, 0.17),
        Vec3::new(0.0, 0.09, 0.3),
        Vec3::new(0.0, -0.09, 0.3),
        Vec3::new(0.0, 0.0, 0.17),
        Vec3::X,
        silver,
    );
    m
}

/// A swimmer's head and shoulders, at the water's level, facing -z; and
/// an arm, from the shoulder, that swings round as they swim.
pub fn swimmer(k: u32) -> (FlatMesh, FlatMesh) {
    let (skin, hair) = (pick(&SKIN, k, 21), pick(&HAIR, k, 23));
    let mut head = FlatMesh::new();
    let mut p = pen(&mut head, Vec3::ZERO, 0.0);
    p.block(
        Vec3::new(0.0, -0.03, 0.12),
        Vec3::new(0.2, 0.06, 0.12),
        skin,
    );
    p.ball(Vec3::new(0.0, 0.08, -0.05), 0.11, skin);
    p.block(
        Vec3::new(0.0, 0.15, -0.03),
        Vec3::new(0.095, 0.04, 0.1),
        hair,
    );
    let mut arm = FlatMesh::new();
    arm.cuboid(
        Vec3::new(0.0, 0.0, -0.3),
        Vec3::new(0.045, 0.045, 0.3),
        Quat::IDENTITY,
        skin,
    );
    (head, arm)
}

/// Where a fish is `t` seconds into the ride, around where it jumps, and
/// how it is turned (which way it goes, how far its nose is up): none
/// while it is under the water. It jumps every eight to twenty seconds, a
/// short arc of most of a second.
pub fn fish_jump(seed: u32, t: f32) -> Option<(Vec3, f32, f32)> {
    let every = 8.0 + 12.0 * dice(seed, 51);
    let into = (t + dice(seed, 52) * every).rem_euclid(every);
    const JUMP_S: f32 = 0.8;
    if into > JUMP_S {
        return None;
    }
    let round = ((t + dice(seed, 52) * every) / every).floor() as u32;
    let a = dice(seed ^ round, 53) * TAU;
    let from = Vec3::new(a.cos(), 0.0, a.sin()) * (dice(seed ^ round, 54) * 8.0);
    let dir = Vec3::new(-a.sin(), 0.0, a.cos());
    let u = into / JUMP_S;
    let at = from + dir * (u * 1.1) + Vec3::Y * (4.0 * u * (1.0 - u) * 0.55 - 0.05);
    // Nose up, then down.
    Some((at, facing(Vec2::new(dir.x, dir.z)), (0.5 - u) * 1.8))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> Route {
        Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap()
    }

    #[test]
    fn the_pond_has_its_ducks_its_anglers_and_its_beach() {
        let route = village();
        let life = life(&route);
        let count = |f: &dyn Fn(&Lake) -> bool| life.iter().filter(|l| f(l)).count();
        assert!(
            count(&|l| matches!(
                l,
                Lake::Afloat {
                    what: Afloat::Ducks,
                    ..
                }
            )) >= 1
        );
        assert!(count(&|l| matches!(l, Lake::Beach { .. })) == 1, "{life:?}");
        // Too small for boats.
        assert_eq!(
            count(&|l| matches!(
                l,
                Lake::Afloat {
                    what: Afloat::Rowboat,
                    ..
                }
            )),
            0
        );
        // What goes round stays on the water.
        for lake in &life {
            if let Lake::Afloat { path, .. } = lake {
                for n in 0..40 {
                    let (p, _) = path.sample(path.length() * n as f32 / 40.0);
                    assert_eq!(cover_at(&route, Vec2::new(p.x, p.z)), Some(Cover::Water));
                }
            }
        }
    }

    #[test]
    fn the_season_and_the_hour_say_who_is_out() {
        let beach = Lake::Beach {
            people: Still::default(),
            swimmers: Vec::new(),
        };
        let fire = Lake::Fire {
            around: Still::default(),
            at: Vec3::ZERO,
        };
        assert!(beach.in_season(Season::Summer) && !beach.in_season(Season::Autumn));
        assert!(fire.in_season(Season::Autumn) && !fire.in_season(Season::Winter));
        assert!(beach.shown(0.0, 0.0) && !beach.shown(0.9, 0.0) && !beach.shown(0.0, 0.5));
        assert!(fire.shown(0.9, 0.0) && !fire.shown(0.0, 0.0));
    }

    #[test]
    fn a_fish_is_mostly_under_the_water() {
        let out = (0..2000)
            .filter(|n| fish_jump(7, *n as f32 * 0.05).is_some())
            .count();
        assert!((10..300).contains(&out), "{out}");
    }
}
