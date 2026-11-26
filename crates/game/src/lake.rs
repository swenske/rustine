//! Life on and by the water near the road: ducks and swans on a pond or a
//! lake, rowing boats, pedalos and windsurfers on a larger one, a fish
//! that jumps now and then, anglers on the bank; on a beach (sand by the
//! water) people in the sun and swimmers, by day in summer; and at night
//! a fire on the beach, people around it, one with a guitar. On a wide
//! river, barges go up and down keeping to their right (turning about in
//! a wide arc, and between the piers of its bridges), others are moored
//! at the bank, and in summer motorboats and jet skis go by. At sea (water
//! at the sea's level, and wide), no ducks nor swans: sailing yachts out
//! from the shore, a motor yacht in summer, a fishing boat, and boats at
//! anchor in a cove, all turned the same way.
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
use rustine_world::{Cover, Houses, Line, Near, Route, WaterworkKind, Way, Ways, to_segment};

use crate::bridge::{Pier, piers_of};
use crate::geometry::{FlatMesh, mix, rgb};
use crate::life::{HAIR, Path, Pen, SKIN, cover_at, dice, facing, pen, person, pick, right_of};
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
    /// A barge going up or down a river.
    Barge,
    Motorboat,
    JetSki,
    /// A sailing yacht under sail, at sea.
    Sailboat,
    /// A motor yacht, at sea in summer.
    Yacht,
    /// A small fishing boat, a llaüt.
    Fishing,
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

/// Life at sea (`water`, whose cells on its shore are `shore`, each cell
/// so many cells from the road as `seen` says): sailing yachts going round
/// out from the shore, a motor yacht, a fishing boat, and boats at anchor
/// in a cove near the road, all turned the same way, as the wind has
/// them.
fn at_sea(
    route: &Route,
    cells: &Cells,
    water: &Water,
    shore: &[usize],
    seen: &[u16],
    seed: u32,
    out: &mut Vec<Lake>,
) {
    let g = &route.grid;
    let level = water.level;
    let out_cells = (SEA_OUT_M / g.cell) as u16;
    let from_shore = cells.spread(shore, out_cells * 8, |n| cells.water(n));
    let mut far_out: Vec<usize> = water
        .cells
        .iter()
        .copied()
        .filter(|c| seen[*c] != u16::MAX && from_shore[*c] != u16::MAX)
        .filter(|c| from_shore[*c] >= out_cells)
        .collect();
    far_out.sort_by(|a, b| dice(*a as u32, seed ^ 0x5ea).total_cmp(&dice(*b as u32, seed ^ 0x5ea)));
    let mut going = |what: Afloat, many: usize, radius: (f32, f32), speed: f32| {
        let mut put = 0;
        for (n, c) in far_out.iter().enumerate() {
            if put >= many || n > 80 {
                break;
            }
            let k = *c as u32 ^ (what as u32) << 24;
            let r = radius.0 + dice(k, 2) * (radius.1 - radius.0);
            let Some(path) = ring_on_water(
                route,
                cells.centre(*c),
                r,
                0.4 + dice(k, 3) * 0.5,
                dice(k, 4) * TAU,
                level,
                12.0,
            ) else {
                continue;
            };
            let way = if dice(k, 5) < 0.5 { 1.0 } else { -1.0 };
            out.push(Lake::Afloat {
                what,
                s: dice(k, 6) * path.length(),
                path,
                speed: speed * (0.8 + 0.4 * dice(k, 7)) * way,
                right: 0.0,
                seed: k,
            });
            put += 1;
        }
    };
    let wide = water.area_m2;
    going(
        Afloat::Sailboat,
        (2.0 + wide / 1.5e6).min(6.0) as usize,
        (90.0, 260.0),
        3.0,
    );
    going(
        Afloat::Yacht,
        1 + (dice(seed, 33) * 2.0) as usize,
        (120.0, 280.0),
        6.0,
    );
    going(Afloat::Fishing, 1, (50.0, 110.0), 1.8);

    // At anchor in a cove: a few cells out from the shore, near the road.
    let mut cove: Vec<usize> = water
        .cells
        .iter()
        .copied()
        .filter(|c| seen[*c] != u16::MAX && seen[*c] as f32 * g.cell <= 600.0)
        .filter(|c| (2..=6).contains(&from_shore[*c]))
        .collect();
    cove.sort_by(|a, b| dice(*a as u32, seed ^ 0xa4c).total_cmp(&dice(*b as u32, seed ^ 0xa4c)));
    let Some(&first) = cove.first() else {
        return;
    };
    let anchor = cells.centre(first);
    let wind = dice(seed, 30) * TAU;
    let most = 3 + (dice(seed, 32) * 6.0) as usize;
    let mut placed: Vec<Vec2> = Vec::new();
    for c in &cove {
        let k = *c as u32;
        let p = cells.centre(*c) + Vec2::new(dice(k, 34) - 0.5, dice(k, 35) - 0.5) * (g.cell * 0.8);
        if p.distance(anchor) > 180.0
            || placed.iter().any(|q| q.distance(p) < 26.0)
            || !clear_water(route, p, 9.0)
        {
            continue;
        }
        let mut m = FlatMesh::new();
        let turn = wind + (dice(k, 31) - 0.5) * 0.35;
        at_anchor(&mut m, Vec3::new(p.x, level, p.y), turn, k);
        out.push(Lake::Anchored(Still(m)));
        placed.push(p);
        if placed.len() >= most {
            break;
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
    /// Going round on the water (a ring), or up and down a river (a line,
    /// keeping `right` metres to its right of it): `s` metres along to
    /// start with, at `speed` m/s.
    Afloat {
        what: Afloat,
        path: Path,
        s: f32,
        speed: f32,
        right: f32,
        seed: u32,
    },
    /// A barge moored at a river's bank, where it lies.
    Moored(Still),
    /// A boat at anchor in a cove, from spring to autumn.
    Anchored(Still),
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
                what:
                    Afloat::Pedalo
                    | Afloat::Windsurf
                    | Afloat::Motorboat
                    | Afloat::JetSki
                    | Afloat::Yacht,
                ..
            }
            | Self::Beach { .. } => season == Season::Summer,
            Self::Afloat {
                what: Afloat::Rowboat | Afloat::Sailboat,
                ..
            }
            | Self::Anchored(_)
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
            }
            | Self::Moored(_)
            | Self::Anchored(_) => true,
            // Barges go by day and in the evening.
            Self::Afloat {
                what: Afloat::Barge,
                ..
            } => night < 0.6,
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
    /// The sea: wide, at the sea's level.
    sea: bool,
}

/// From how large a body of water at the sea's level is the sea, square
/// metres, and up to how high its level is, metres above the sea's.
const SEA_M2: f32 = 300_000.0;
const SEA_LEVEL_M: f32 = 1.5;
/// Up to how far from the road boats go at sea, and how far out from the
/// shore one starts looking for them, metres.
const SEA_SEEN_M: f32 = 900.0;
const SEA_OUT_M: f32 = 80.0;

/// Whether a point and the ground `margin` metres around it all lie in
/// water, clear of what is built there.
fn clear_water(route: &Route, p: Vec2, margin: f32) -> bool {
    // Water, and no pontoon nor jetty there.
    let wet = |q: Vec2| cover_at(route, q) == Some(Cover::Water) && !route.by_the_works(q.x, q.y);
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
            let level = g.height(p.x, p.y) + 0.02;
            waters.push((
                nearest,
                Water {
                    level,
                    flows: flowing * 2 > body.len(),
                    sea: area_m2 >= SEA_M2 && level + route.base <= SEA_LEVEL_M,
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
    let mut far_from_road: Option<Vec<u16>> = None;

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
                            right: 0.0,
                            seed: k,
                        });
                        put += 1;
                    }
                }
            };
        // Ducks and swans, but not at sea.
        if !water.sea {
            afloat(
                Afloat::Ducks,
                (1.0 + big / 30_000.0).min(3.0) as usize,
                1,
                (4.0, 9.0),
                0.35,
            );
        }
        if big >= 2.0 * POND_M2 && !water.sea {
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

        if water.sea {
            let seen = far_from_road.get_or_insert_with(|| {
                cells.spread(&road, (SEA_SEEN_M / g.cell).ceil() as u16, |_| true)
            });
            at_sea(route, &cells, &water, &shore, seen, seed, &mut out);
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
    let piers = piers_of(route);
    rivers(route, &cells, &from_road, placed, &ways, &piers, &mut out);
    out.extend(moored_at_the_works(route));
    out
}

/// How near the road boats are moored at the pontoons and the quays,
/// metres.
const MOORED_NEAR_M: f32 = 400.0;

/// The boats moored along the pontoons and the quays near the road: here
/// and there along what of them is over the water, on either side of a
/// pontoon and on the water's side of a quay, along it; a rowing boat, a
/// small motorboat or, at a pontoon long enough, a sailing yacht, its
/// sails furled, nobody aboard. Each lies all on the water, clear of the
/// other works and of the other boats.
fn moored_at_the_works(route: &Route) -> Vec<Lake> {
    let near = crate::route::Nearness::of(route);
    let wet = |p: Vec2| cover_at(route, p) == Some(Cover::Water);
    let mut works: Near<usize> = Near::new();
    for (n, work) in route.waterworks.iter().enumerate() {
        for pair in work.points.windows(2) {
            works.add_along(pair[0], pair[1], n);
        }
    }
    // Within `reach` of a work but the one it is moored at.
    let crowded = |p: Vec2, reach: f32, own: usize| {
        works.around(p.x, p.y).any(|n| {
            n != own && {
                let work = &route.waterworks[n];
                work.points.windows(2).any(|pair| {
                    to_segment(p.x, p.y, pair[0], pair[1]).0 < reach + work.kind.width() / 2.0
                })
            }
        })
    };
    let mut boats: Vec<(Vec2, f32)> = Vec::new();
    let mut out = Vec::new();
    for (n, work) in route.waterworks.iter().enumerate() {
        let (every, kind) = match work.kind {
            WaterworkKind::Pontoon => (6.0, work.kind),
            WaterworkKind::Quay => (9.0, work.kind),
            _ => continue,
        };
        if !work
            .points
            .iter()
            .any(|p| near.within(p[0], p[1], MOORED_NEAR_M))
        {
            continue;
        }
        let over: f32 = work
            .points
            .windows(2)
            .map(|pair| Vec2::from(pair[0]).distance(Vec2::from(pair[1])))
            .sum();
        let mut m = FlatMesh::new();
        let mut walked = 0.0;
        for pair in work.points.windows(2) {
            let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
            let length = a.distance(b);
            if length < 1.0 {
                continue;
            }
            let along = (b - a) / length;
            let mut t = every / 2.0;
            while t < length {
                let at = a + along * t;
                let k = n as u32 * 977 + (walked + t) as u32;
                t += every;
                if dice(k, 82) > 0.55 {
                    continue;
                }
                // What lies there: a yacht only at a long pontoon.
                let pick_of = dice(k, 83);
                let (half, beam, model) =
                    if kind == WaterworkKind::Pontoon && over > 14.0 && pick_of < 0.3 {
                        let length = 9.0 + (k % LOOKS) as f32 * 1.5;
                        (length / 2.0, 1.4 + length * 0.07, 2)
                    } else if pick_of < 0.65 {
                        (3.6, 1.0, 1)
                    } else {
                        (1.75, 0.6, 0)
                    };
                let sides: &[f32] = match kind {
                    WaterworkKind::Pontoon if dice(k, 84) < 0.5 => &[1.0, -1.0],
                    _ => &[-1.0, 1.0],
                };
                for &side in sides {
                    let out_by = Vec2::new(-along.y, along.x) * side;
                    let centre = at + out_by * (work.kind.width() / 2.0 + beam + 0.35);
                    let footprint = [-1.0f32, -0.5, 0.0, 0.5, 1.0].into_iter().flat_map(|f| {
                        [beam + 0.2, -(beam + 0.2)]
                            .map(|w| centre + along * (half * f) + out_by * w)
                    });
                    let fits = footprint.clone().all(wet)
                        && !footprint.clone().any(|p| crowded(p, 0.4, n))
                        && boats.iter().all(|(q, r)| q.distance(centre) > r + half);
                    if !fits {
                        continue;
                    }
                    boats.push((centre, half));
                    let level = route.grid.height(centre.x, centre.y) + 0.02;
                    let turn = facing(along * if dice(k, 85) < 0.5 { 1.0 } else { -1.0 });
                    let mut boat = FlatMesh::new();
                    match model {
                        2 => {
                            let mut p = pen(&mut boat, Vec3::ZERO, 0.0);
                            sailing_yacht(&mut p, k, false);
                        }
                        1 => motorboat_hull(&mut boat, k),
                        _ => rowboat_hull(&mut boat, k),
                    }
                    let set = placed(&boat, Vec3::new(centre.x, level, centre.y), turn);
                    for (corners, color) in set.faces() {
                        m.tri(corners[0], corners[1], corners[2], color);
                    }
                    // One boat a place: the other side waits for the next.
                    break;
                }
            }
            walked += length;
        }
        if m.triangle_count() > 0 {
            out.push(Lake::Moored(Still(m)));
        }
    }
    out
}

/// Lines put end to end where one ends within a few metres of where
/// another starts or ends; where several go on, the straightest.
fn end_to_end(mut pieces: Vec<Vec<Vec2>>) -> Vec<Vec<Vec2>> {
    const MEET_M: f32 = 3.0;
    let mut out = Vec::new();
    while let Some(mut line) = pieces.pop() {
        for _ in 0..2 {
            loop {
                let end = line[line.len() - 1];
                let ahead = (end - line[line.len() - 2]).normalize_or_zero();
                let next = pieces
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| {
                        let (first, last) = (p[0], p[p.len() - 1]);
                        if first.distance(end) < MEET_M {
                            Some((i, false, (p[1] - first).normalize_or_zero().dot(ahead)))
                        } else if last.distance(end) < MEET_M {
                            Some((
                                i,
                                true,
                                (p[p.len() - 2] - last).normalize_or_zero().dot(ahead),
                            ))
                        } else {
                            None
                        }
                    })
                    .max_by(|a, b| a.2.total_cmp(&b.2));
                match next {
                    Some((i, backwards, straight)) if straight > 0.3 => {
                        let mut piece = pieces.swap_remove(i);
                        if backwards {
                            piece.reverse();
                        }
                        line.extend(piece.into_iter().skip(1));
                    }
                    _ => break,
                }
            }
            // And from its other end.
            line.reverse();
        }
        out.push(line);
    }
    out
}

/// How wide a river is to have barges, and boats, metres; how far apart a
/// river's line is looked at.
const BARGES_WIDE_M: f32 = 40.0;
const BOATS_WIDE_M: f32 = 25.0;
const RIVER_STEP_M: f32 = 8.0;
/// How long a stretch of river is at least, to go up and down, metres;
/// to have boats, and barges: a river that only widens for a while (a
/// small one through a pool) has none.
const STRETCH_M: f32 = 400.0;
const BOATS_STRETCH_M: f32 = 1000.0;
const BARGES_STRETCH_M: f32 = 2000.0;
/// How far a boat keeps from a bridge's pier, beyond its own width.
const PIER_CLEAR_M: f32 = 2.5;
/// How tight a boat turns about at the end of its stretch at the
/// tightest, metres.
const TURN_M: f32 = 6.0;

/// The way round a stretch of river for a boat `half` wide (with how far
/// it weaves): up the river's `line` `right` metres to the right of it,
/// about in an arc a little before its end, down it as far to the right
/// of the other way, and about again near its start; on the water (at
/// each point of the line, `banks` says how far it goes to the right and
/// to the left of it: a boat keeps a metre off), and clear of the `piers`
/// (where one stands in the way, the boat moves over gently to pass
/// between them). A ring, so that nothing turns back on the spot; none
/// where no way clear is found.
fn river_round(
    line: &[Vec3],
    banks: &[(f32, f32)],
    right: f32,
    half: f32,
    piers: &[Pier],
) -> Option<Path> {
    // The line every two metres, with the way to its right, and from how
    // far to the left to how far to the right of it a boat's middle may go.
    let keep = |(r, l): (f32, f32)| (half + 1.0 - l, r - half - 1.0);
    let mut dense: Vec<(Vec3, Vec2)> = Vec::new();
    let mut water: Vec<(f32, f32)> = Vec::new();
    for (k, pair) in line.windows(2).enumerate() {
        let ahead = Vec2::new(pair[1].x - pair[0].x, pair[1].z - pair[0].z).normalize_or(Vec2::X);
        let pieces = (pair[0].distance(pair[1]) / 2.0).ceil().max(1.0) as usize;
        let (a, b) = (*banks.get(k)?, *banks.get(k + 1)?);
        for piece in 0..pieces {
            let t = piece as f32 / pieces as f32;
            dense.push((pair[0].lerp(pair[1], t), right_of(ahead)));
            water.push(keep((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)));
        }
    }
    let end_right = dense.last()?.1;
    dense.push((*line.last()?, end_right));
    water.push(keep(*banks.last()?));
    let n = dense.len();
    if n < 40 {
        return None;
    }
    // The way to the right, smoothed round the bends; the water, the
    // narrowest a little before and after: no lane squeezes into a notch
    // of the bank.
    let sides: Vec<Vec2> = (0..n)
        .map(|i| {
            (i.saturating_sub(3)..(i + 4).min(n))
                .map(|j| dense[j].1)
                .sum::<Vec2>()
                .normalize_or(dense[i].1)
        })
        .collect();
    let room: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            (i.saturating_sub(4)..(i + 5).min(n))
                .map(|j| water[j])
                .fold((f32::MIN, f32::MAX), |a, b| (a.0.max(b.0), a.1.min(b.1)))
        })
        .collect();
    if room.iter().any(|(low, high)| low > high) {
        return None;
    }
    let ground = |i: usize| Vec2::new(dense[i].0.x, dense[i].0.z);
    let at = |i: usize, off: f32| ground(i) + sides[i] * off;
    let clear = |p: Vec2| {
        piers
            .iter()
            .all(|pier| pier.distance(p) > half + PIER_CLEAR_M)
    };
    let afloat = |i: usize, off: f32| (room[i].0..=room[i].1).contains(&off) && clear(at(i, off));
    let radius = right.abs().max(TURN_M);
    let side = if right < 0.0 { -1.0 } else { 1.0 };
    // A lane at `base` to the right of the line, as far over as the water
    // lets it, moved over where a pier stands in it: under each bridge,
    // an offset clear all along it (where it would be anyway when that is
    // clear); from one bridge to the next when they are close, else back
    // over 80 m each side.
    const RAMP: usize = 40;
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let lane = |base: f32| -> Option<Vec<f32>> {
        let want: Vec<f32> = (0..n).map(|i| base.clamp(room[i].0, room[i].1)).collect();
        let near = |p: Vec2| {
            piers
                .iter()
                .any(|pier| pier.distance(p) < half + PIER_CLEAR_M + 4.0)
        };
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for i in (0..n).filter(|&i| near(at(i, want[i]))) {
            match runs.last_mut() {
                Some(run) if i <= run.1 + 3 => run.1 = i,
                _ => runs.push((i, i)),
            }
        }
        let passes: Vec<(usize, usize, f32)> = runs
            .iter()
            .map(|&(first, last)| {
                let (a, b) = (first.saturating_sub(5), (last + 5).min(n - 1));
                let wanted = want[(a + b) / 2];
                std::iter::once(wanted)
                    .chain(
                        (1..=400).flat_map(|k| [wanted + k as f32 * 0.5, wanted - k as f32 * 0.5]),
                    )
                    .find(|o| (a..=b).all(|i| afloat(i, *o)))
                    .map(|moved| (a, b, moved))
            })
            .collect::<Option<_>>()?;
        let mut off = want.clone();
        for (j, &(a, b, moved)) in passes.iter().enumerate() {
            off[a..=b].fill(moved);
            let (from, before) = match j.checked_sub(1).map(|p| passes[p]) {
                Some((_, end, before)) if a.saturating_sub(end) <= 2 * RAMP => (end, Some(before)),
                _ => (a.saturating_sub(RAMP), None),
            };
            for (i, off) in off.iter_mut().enumerate().take(a).skip(from + 1) {
                let t = smooth((i - from) as f32 / (a - from) as f32);
                let start = before.unwrap_or(want[i]);
                *off = start + (moved - start) * t;
            }
            let far = passes
                .get(j + 1)
                .is_none_or(|next| next.0.saturating_sub(b) > 2 * RAMP);
            if far {
                let to = (b + RAMP).min(n - 1);
                for (i, off) in off.iter_mut().enumerate().take(to + 1).skip(b + 1) {
                    let t = smooth((i - b) as f32 / (to - b) as f32);
                    *off = moved + (want[i] - moved) * t;
                }
            }
        }
        (0..n).all(|i| afloat(i, off[i])).then_some(off)
    };
    let (up, down) = (lane(side * radius)?, lane(-side * radius)?);
    // About in an arc at `i`, from `a` to `b` to the right of the line,
    // bulging the way `ahead` goes.
    let arc = |i: usize, a: f32, b: f32, ahead: f32| -> Vec<Vec3> {
        let along = Vec2::new(sides[i].y, -sides[i].x) * ahead;
        (1..12)
            .map(|u| {
                let t = PI * u as f32 / 12.0;
                let off = (a + b) / 2.0 + (a - b) / 2.0 * t.cos();
                let p = at(i, off) + along * ((a - b).abs() / 2.0) * t.sin();
                Vec3::new(p.x, dense[i].0.y, p.y)
            })
            .collect()
    };
    let arc_clear = |points: &[Vec3]| points.iter().all(|p| clear(Vec2::new(p.x, p.z)));
    // Where it turns about: a little before each end, further in where a
    // pier stands in the way of the arc.
    let reach = (radius / 2.0).ceil() as usize + 1;
    let mut from = reach;
    while from + 40 < n && !arc_clear(&arc(from, down[from], up[from], -1.0)) {
        from += 5;
    }
    let mut to = n.saturating_sub(1 + reach);
    while to > from + 40 && !arc_clear(&arc(to, up[to], down[to], 1.0)) {
        to -= 5;
    }
    if to <= from + 40 {
        return None;
    }
    let lift = |i: usize, off: f32| {
        let p = at(i, off);
        Vec3::new(p.x, dense[i].0.y, p.y)
    };
    let mut points: Vec<Vec3> = (from..=to).map(|i| lift(i, up[i])).collect();
    points.extend(arc(to, up[to], down[to], 1.0));
    points.extend((from..=to).rev().map(|i| lift(i, down[i])));
    points.extend(arc(from, down[from], up[from], -1.0));
    points.push(points[0]);
    Path::new(points)
}

/// The boats of the wide rivers near the road: barges up and down the
/// line the data give of a river (keeping to their right), barges moored
/// at its bank, and in summer motorboats and jet skis.
fn rivers(
    route: &Route,
    cells: &Cells,
    from_road: &[u16],
    placed_cells: u16,
    ways: &Ways,
    piers: &[Pier],
    out: &mut Vec<Lake>,
) {
    let wet = |p: Vec2| cover_at(route, p) == Some(Cover::Water);
    let flowing = |p: Vec2| {
        cells
            .of(p)
            .is_some_and(|c| cells.cover(c) == (Cover::Water, 1))
    };
    // How far the water goes on the right of a way, and on its left.
    let banks = |p: Vec2, ahead: Vec2| {
        let right = right_of(ahead);
        let reach = |side: f32| {
            (1..=100)
                .map(|n| n as f32 * 2.0)
                .find(|d| !wet(p + right * side * *d))
                .unwrap_or(200.0)
        };
        (reach(1.0), reach(-1.0))
    };
    let near_road = |p: Vec2| cells.of(p).is_some_and(|c| from_road[c] <= placed_cells);
    let (mut moored_count, mut moored_at): (usize, Vec<Vec2>) = (0, Vec::new());
    let mut stretches = 0;
    // The data cut a river's line at each bridge and each confluence: its
    // pieces in water that flows, end to end again.
    let pieces = route
        .ways
        .iter()
        .filter(|way| way.kind == Way::STREAM && way.points.len() >= 2)
        .filter(|way| {
            way.points
                .iter()
                .filter(|p| flowing(Vec2::from(**p)))
                .count()
                * 2
                > way.points.len()
        })
        .map(|way| way.points.iter().map(|p| Vec2::from(*p)).collect())
        .collect();
    for line in end_to_end(pieces) {
        // Along its line, a point every few metres: which way it goes, and
        // how far the water goes each side.
        let mut along: Vec<(Vec2, Vec2, f32, f32)> = Vec::new();
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let ahead = (b - a).normalize_or(Vec2::X);
            let pieces = (a.distance(b) / RIVER_STEP_M).ceil().max(1.0) as usize;
            for n in 0..pieces {
                let p = a.lerp(b, n as f32 / pieces as f32);
                let (r, l) = banks(p, ahead);
                along.push((p, ahead, r, l));
            }
        }
        // Water that flows, wide enough, and its line well inside it.
        let wide = |s: &(Vec2, Vec2, f32, f32)| {
            flowing(s.0) && s.2 + s.3 >= BOATS_WIDE_M && s.2.min(s.3) >= 6.0
        };
        for stretch in along.split(|s| !wide(s)) {
            let long = stretch.len() as f32 * RIVER_STEP_M;
            if stretches >= 6 || long < STRETCH_M || !stretch.iter().any(|s| near_road(s.0)) {
                continue;
            }
            stretches += 1;
            tracing::debug!(
                "a river: {long:.0} m from ({:.0}, {:.0}) to ({:.0}, {:.0})",
                stretch[0].0.x,
                stretch[0].0.y,
                stretch[stretch.len() - 1].0.x,
                stretch[stretch.len() - 1].0.y
            );
            let seed = (stretch[0].0.x.to_bits() ^ stretch[0].0.y.to_bits()) >> 5;
            let mut widths: Vec<f32> = stretch.iter().map(|s| s.2 + s.3).collect();
            widths.sort_by(f32::total_cmp);
            let width = widths[widths.len() / 2];
            // The narrower side, along all of it: how far right one may keep.
            let room = stretch
                .iter()
                .map(|s| s.2.min(s.3))
                .fold(f32::MAX, f32::min);
            let points: Vec<Vec3> = stretch
                .iter()
                .map(|s| Vec3::new(s.0.x, route.grid.height(s.0.x, s.0.y) + 0.02, s.0.y))
                .collect();
            // The piers that stand in it, or near.
            let near: Vec<Pier> = piers
                .iter()
                .filter(|pier| {
                    stretch
                        .iter()
                        .step_by(4)
                        .any(|s| s.0.distance(pier.at) < 2.0 * width + 40.0)
                })
                .copied()
                .collect();
            // Each goes round its own ring, up one side and down the other.
            let banks: Vec<(f32, f32)> = stretch.iter().map(|s| (s.2, s.3)).collect();
            let mut go = |what: Afloat, k: u32, speed: f32, right: f32, half: f32| {
                let Some(path) = river_round(&points, &banks, right, half, &near) else {
                    return;
                };
                out.push(Lake::Afloat {
                    what,
                    s: dice(k, 72) * path.length(),
                    path,
                    speed: speed * (0.85 + 0.3 * dice(k, 73)),
                    right: 0.0,
                    seed: k,
                });
            };
            // So many as the river is long: a barge every kilometre or so,
            // fewer boats.
            let every = |m: f32, most: u32| ((long / m).round() as u32).clamp(1, most);
            let barges = width >= BARGES_WIDE_M && long >= BARGES_STRETCH_M;
            if long < BOATS_STRETCH_M {
                continue;
            }
            if barges {
                // A quarter of the way across; nearer the line where the
                // river narrows (`river_round`).
                let keep = width / 4.0;
                for n in 0..every(800.0, 30) {
                    let k = seed ^ n << 8;
                    go(Afloat::Barge, k, 3.0, keep, barge_half_width(k));
                }
            }
            let free = (room - 4.0).max(0.0);
            for n in 0..every(2500.0, 6) {
                go(
                    Afloat::Motorboat,
                    seed ^ 0x51 ^ n << 6,
                    7.0,
                    (dice(seed ^ n, 76) - 0.5) * free,
                    1.3,
                );
            }
            for n in 0..every(2500.0, 6) {
                // It weaves six metres about its way.
                go(
                    Afloat::JetSki,
                    seed ^ 0x77 ^ n << 4,
                    11.0,
                    (dice(seed ^ n, 78) - 0.5) * free * 0.6,
                    6.8,
                );
            }
            // Barges moored at the bank, near the road, clear of bridges.
            if !barges {
                continue;
            }
            for s in stretch.iter().step_by(5) {
                if moored_count >= 6 || !near_road(s.0) {
                    continue;
                }
                let k = (s.0.x.to_bits() ^ s.0.y.to_bits().rotate_left(9)) >> 4;
                if dice(k, 79) > 0.35 || moored_at.iter().any(|q| q.distance(s.0) < 250.0) {
                    continue;
                }
                let side = if dice(k, 80) < 0.5 { 1.0 } else { -1.0 };
                let bank = if side > 0.0 { s.2 } else { s.3 };
                if bank < 12.0 {
                    continue;
                }
                let across = right_of(s.1) * side;
                let (half, wide) = (barge_length(k) / 2.0, barge_half_width(k));
                let centre = s.0 + across * (bank - wide - 1.8);
                let afloat = (-((half / 4.0) as i32)..=(half / 4.0) as i32).all(|n| {
                    let p = centre + s.1 * (n as f32 * 4.0);
                    wet(p + across * (wide + 0.3)) && wet(p - across * (wide + 0.3))
                });
                let bridge = ways.within(centre.x, centre.y, |way| {
                    way.heights.is_some().then_some(half + 15.0)
                }) || piers.iter().any(|pier| pier.distance(centre) < half + 6.0);
                if !afloat || bridge {
                    continue;
                }
                let level = route.grid.height(centre.x, centre.y) + 0.02;
                let turn = facing(s.1 * if dice(k, 81) < 0.5 { 1.0 } else { -1.0 });
                out.push(Lake::Moored(Still(placed(
                    &moored(k),
                    Vec3::new(centre.x, level, centre.y),
                    turn,
                ))));
                moored_at.push(s.0);
                moored_count += 1;
            }
        }
    }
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
        if !sandy(p)
            || towards < 2.0
            || !free(p)
            || route.by_the_works(p.x, p.y)
            || spots.iter().any(|q| q.distance(p) < 2.4)
        {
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
        Afloat::Barge => barge(&mut m, k),
        Afloat::Motorboat => motorboat(&mut m, k),
        Afloat::JetSki => jet_ski(&mut m, k),
        Afloat::Sailboat => {
            let mut p = crate::life::turned(&mut m, Vec3::ZERO, Quat::from_rotation_z(-0.13));
            sailing_yacht(&mut p, k, true);
        }
        Afloat::Yacht => motor_yacht(&mut m, k),
        Afloat::Fishing => fishing_boat(&mut m, k),
    }
    m
}

const SAIL: u32 = 0xf4f2ec;
const MAST: u32 = 0xc9ccd1;
const WINDOWS: u32 = 0x33414f;

/// A sailing yacht along -Z, 9 to 12 m long by its look: under sail (its
/// mainsail and its jib out to its right), or at anchor (its sails furled
/// on the boom, under their cover).
fn sailing_yacht(p: &mut Pen, k: u32, sailing: bool) {
    let length = 9.0 + (k % LOOKS) as f32 * 1.5;
    let half = length / 2.0;
    let beam = 1.4 + length * 0.07;
    let hull = rgb(if k.is_multiple_of(4) {
        0x1f3a5f
    } else {
        0xf6f4ee
    });
    let stripe = pick(&[0x24406e, 0xb23a3a, 0x2f6b4f, 0x23262b], k, 64);
    p.block(
        Vec3::new(0.0, 0.35, half * 0.1),
        Vec3::new(beam, 0.45, half * 0.8),
        hull,
    );
    p.tilted(
        Vec3::new(0.0, 0.5, -half * 0.78),
        Vec3::new(beam * 0.6, 0.35, half * 0.22),
        Quat::from_rotation_x(0.4),
        hull,
    );
    p.block(
        Vec3::new(0.0, 0.7, half * 0.1),
        Vec3::new(beam + 0.01, 0.05, half * 0.8 + 0.01),
        stripe,
    );
    p.block(
        Vec3::new(0.0, 0.82, half * 0.1),
        Vec3::new(beam - 0.05, 0.03, half * 0.78),
        rgb(0xd8ccb0),
    );
    p.block(
        Vec3::new(0.0, 1.05, half * 0.15),
        Vec3::new(beam * 0.6, 0.22, half * 0.3),
        rgb(0xf6f4ee),
    );
    p.block(
        Vec3::new(0.0, 1.1, half * 0.15),
        Vec3::new(beam * 0.61, 0.06, half * 0.26),
        rgb(WINDOWS),
    );
    let mast = -half * 0.15;
    let top = 0.85 + length * 1.3;
    p.beam(
        Vec3::new(0.0, 0.85, mast),
        Vec3::new(0.0, top, mast),
        0.14,
        rgb(MAST),
    );
    let out = if sailing { 0.7 } else { 0.0 };
    let boom_end = Vec3::new(out, 2.1, mast + half * 0.95);
    p.beam(Vec3::new(0.0, 2.1, mast), boom_end, 0.12, rgb(MAST));
    if sailing {
        let white = rgb(SAIL);
        p.sheet(
            Vec3::new(0.0, 2.2, mast),
            Vec3::new(0.0, top - 0.3, mast),
            boom_end + Vec3::Y * 0.1,
            white,
        );
        p.sheet(
            Vec3::new(0.0, 0.85 + (top - 0.85) * 0.82, mast),
            Vec3::new(0.0, 1.0, -half * 0.98),
            Vec3::new(1.0, 1.4, mast + half * 0.2),
            white,
        );
    } else {
        p.beam(
            Vec3::new(0.0, 2.3, mast + 0.3),
            boom_end + Vec3::Y * 0.2,
            0.36,
            stripe,
        );
    }
}

/// A motor yacht along -Z, 14 to 17 m long: white, its windows dark, a
/// flybridge.
fn motor_yacht(m: &mut FlatMesh, k: u32) {
    let length = 14.0 + (k % LOOKS) as f32 * 1.5;
    let half = length / 2.0;
    let white = rgb(0xf6f4ee);
    let mut p = pen(m, Vec3::ZERO, 0.0);
    p.block(
        Vec3::new(0.0, 0.55, half * 0.08),
        Vec3::new(2.1, 0.75, half * 0.84),
        white,
    );
    p.tilted(
        Vec3::new(0.0, 0.8, -half * 0.8),
        Vec3::new(1.5, 0.55, half * 0.2),
        Quat::from_rotation_x(0.45),
        white,
    );
    p.block(
        Vec3::new(0.0, 0.12, half * 0.08),
        Vec3::new(2.12, 0.12, half * 0.85),
        rgb(0x1f2a36),
    );
    p.block(
        Vec3::new(0.0, 1.65, half * 0.2),
        Vec3::new(1.75, 0.4, half * 0.5),
        white,
    );
    p.block(
        Vec3::new(0.0, 1.7, half * 0.18),
        Vec3::new(1.77, 0.15, half * 0.46),
        rgb(WINDOWS),
    );
    p.block(
        Vec3::new(0.0, 2.3, half * 0.32),
        Vec3::new(1.4, 0.25, half * 0.3),
        white,
    );
    p.tilted(
        Vec3::new(0.0, 2.55, half * 0.05),
        Vec3::new(1.3, 0.2, 0.05),
        Quat::from_rotation_x(-0.6),
        rgb(WINDOWS),
    );
    p.beam(
        Vec3::new(-1.1, 2.55, half * 0.55),
        Vec3::new(0.0, 3.6, half * 0.55),
        0.12,
        white,
    );
    p.beam(
        Vec3::new(1.1, 2.55, half * 0.55),
        Vec3::new(0.0, 3.6, half * 0.55),
        0.12,
        white,
    );
}

/// A llaüt along -Z: a small fishing boat of the coast, its hull painted,
/// a wheelhouse, a short mast with its lamp, and its fisherman.
fn fishing_boat(m: &mut FlatMesh, k: u32) {
    let length = 7.0 + (k % LOOKS) as f32;
    let half = length / 2.0;
    let hull = pick(&[0x2f6fb5, 0x2f6b4f, 0xb23a3a, 0xf6f4ee], k, 65);
    let mut p = pen(m, Vec3::ZERO, 0.0);
    p.block(
        Vec3::new(0.0, 0.35, 0.0),
        Vec3::new(1.2, 0.45, half * 0.85),
        hull,
    );
    p.tilted(
        Vec3::new(0.0, 0.55, -half * 0.85),
        Vec3::new(0.8, 0.35, half * 0.2),
        Quat::from_rotation_x(0.5),
        hull,
    );
    p.block(
        Vec3::new(0.0, 0.8, 0.0),
        Vec3::new(1.22, 0.05, half * 0.85),
        rgb(0xf6f4ee),
    );
    p.block(
        Vec3::new(0.0, 1.3, half * 0.15),
        Vec3::new(0.6, 0.5, 0.6),
        rgb(0xe6dcc8),
    );
    p.block(
        Vec3::new(0.0, 1.45, half * 0.15 - 0.61),
        Vec3::new(0.45, 0.15, 0.01),
        rgb(WINDOWS),
    );
    p.beam(
        Vec3::new(0.0, 1.8, half * 0.15),
        Vec3::new(0.0, 3.8, half * 0.15),
        0.08,
        rgb(MAST),
    );
    p.ball(Vec3::new(0.0, 3.85, half * 0.15), 0.08, rgb(0xf2ede0));
    person(m, Vec3::new(0.35, 0.82, half * 0.55), 0.0, k, false);
}

/// A boat at anchor at `at` (on the water), turned `turn`: a sailing
/// yacht, its sails furled, or a llaüt.
fn at_anchor(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    if dice(k, 36) < 0.65 {
        let mut p = crate::life::turned(m, at, Quat::from_rotation_y(turn));
        sailing_yacht(&mut p, k, false);
    } else {
        let mut boat = FlatMesh::new();
        fishing_boat(&mut boat, k);
        let place = Quat::from_rotation_y(turn);
        for ([a, b, c], color) in boat.faces() {
            m.tri(at + place * a, at + place * b, at + place * c, color);
        }
    }
}

/// How long a barge of that look is, metres: a Freycinet barge, or a
/// large one of the Seine; and half as wide.
pub fn barge_length(k: u32) -> f32 {
    if k % LOOKS == 1 { 80.0 } else { 38.5 }
}

pub fn barge_half_width(k: u32) -> f32 {
    if k % LOOKS == 1 { 4.6 } else { 2.55 }
}

fn barge(m: &mut FlatMesh, k: u32) {
    let long = barge_length(k);
    let (half_l, half_w) = (long / 2.0, barge_half_width(k));
    let hull = rgb([0x1f2328, 0x23395b, 0x7a2e2e][(k % LOOKS) as usize]);
    let (white, glass, cover) = (rgb(0xf2efe6), rgb(0x33414f), rgb(0x4a4f57));
    let mut p = pen(m, Vec3::ZERO, 0.0);
    // The hull, its bow, its rim; the hold's covers; at the stern the
    // living quarters and the wheelhouse.
    p.block(
        Vec3::new(0.0, 0.4, 0.0),
        Vec3::new(half_w, 0.9, half_l),
        hull,
    );
    p.tilted(
        Vec3::new(0.0, 0.75, -half_l - 0.7),
        Vec3::new(half_w * 0.85, 0.55, 1.1),
        Quat::from_rotation_x(0.4),
        hull,
    );
    p.block(
        Vec3::new(0.0, 1.32, 0.0),
        Vec3::new(half_w + 0.02, 0.05, half_l),
        white,
    );
    p.block(
        Vec3::new(0.0, 1.55, -half_l * 0.12),
        Vec3::new(half_w - 0.45, 0.25, half_l * 0.7),
        cover,
    );
    p.block(
        Vec3::new(0.0, 1.85, half_l - 2.4),
        Vec3::new(half_w - 0.3, 0.55, 2.0),
        white,
    );
    p.block(
        Vec3::new(0.0, 3.0, half_l - 4.6),
        Vec3::new(half_w * 0.55, 0.65, 1.6),
        white,
    );
    p.block(
        Vec3::new(0.0, 3.2, half_l - 4.6),
        Vec3::new(half_w * 0.57, 0.28, 1.62),
        glass,
    );
    p.block(
        Vec3::new(0.0, 3.7, half_l - 4.6),
        Vec3::new(half_w * 0.68, 0.06, 1.9),
        rgb(0x2b2d33),
    );
    m.beam(
        Vec3::new(0.0, 1.3, half_l - 0.3),
        Vec3::new(0.0, 4.4, half_l - 0.3),
        0.06,
        rgb(0xd8d5cf),
    );
    if k % LOOKS == 2 {
        // The family car, on the roof of the quarters.
        crate::life::car(m, Vec3::new(0.0, 2.4, half_l - 2.2), PI / 2.0, k, false);
    }
}

/// A barge moored for good: a home, with pots of flowers on its covers.
fn moored(k: u32) -> FlatMesh {
    let mut m = FlatMesh::new();
    barge(&mut m, k);
    let half_l = barge_length(k) / 2.0;
    let mut z = -half_l * 0.75;
    let mut n = 0;
    while z < half_l * 0.5 {
        let green = rgb([0x3f7d3a, 0x2f6b4f, 0x5a8f3c][n % 3]);
        let bloom = pick(&[0xe63946, 0xffd166, 0xf4a3c0, 0xf2efe6], k ^ n as u32, 61);
        let at = Vec3::new(if n % 2 == 0 { -0.9 } else { 0.9 }, 1.95, z);
        m.cuboid(
            at,
            Vec3::new(0.22, 0.15, 0.22),
            Quat::IDENTITY,
            rgb(0x9c5a3c),
        );
        m.icosahedron(at + Vec3::Y * 0.35, Vec3::splat(0.32 / 1.9), green, bloom);
        z += 3.2;
        n += 1;
    }
    m
}

fn motorboat(m: &mut FlatMesh, k: u32) {
    motorboat_hull(m, k);
    person(m, Vec3::new(0.35, 0.15, 0.1), 0.0, k, true);
    if k.is_multiple_of(2) {
        person(m, Vec3::new(-0.35, 0.15, 0.9), 0.0, k ^ 0x55, true);
    }
}

/// A small motorboat along -Z, nobody aboard.
fn motorboat_hull(m: &mut FlatMesh, k: u32) {
    let trim = pick(&[0x24406e, 0xb23a3a, 0x2f6b4f], k, 62);
    let mut p = pen(m, Vec3::ZERO, 0.0);
    p.block(
        Vec3::new(0.0, 0.25, 0.0),
        Vec3::new(0.95, 0.35, 2.7),
        rgb(0xf6f4ee),
    );
    p.tilted(
        Vec3::new(0.0, 0.35, -2.95),
        Vec3::new(0.8, 0.25, 0.6),
        Quat::from_rotation_x(0.45),
        rgb(0xf6f4ee),
    );
    p.block(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.97, 0.06, 2.72), trim);
    p.tilted(
        Vec3::new(0.0, 0.85, -0.7),
        Vec3::new(0.85, 0.25, 0.03),
        Quat::from_rotation_x(-0.5),
        rgb(0x33414f),
    );
    p.block(
        Vec3::new(0.0, 0.45, 2.85),
        Vec3::new(0.18, 0.4, 0.18),
        rgb(0x2b2d33),
    );
}

fn jet_ski(m: &mut FlatMesh, k: u32) {
    let hull = pick(&[0xffd166, 0xe63946, 0x3a86ff], k, 63);
    let mut p = pen(m, Vec3::ZERO, 0.0);
    p.block(Vec3::new(0.0, 0.25, 0.0), Vec3::new(0.48, 0.25, 1.4), hull);
    p.tilted(
        Vec3::new(0.0, 0.32, -1.5),
        Vec3::new(0.4, 0.18, 0.35),
        Quat::from_rotation_x(0.5),
        hull,
    );
    p.block(
        Vec3::new(0.0, 0.58, 0.35),
        Vec3::new(0.24, 0.1, 0.6),
        rgb(0x1f2328),
    );
    p.block(
        Vec3::new(0.0, 0.85, -0.45),
        Vec3::new(0.35, 0.03, 0.03),
        rgb(0x1f2328),
    );
    person(m, Vec3::new(0.0, 0.3, 0.25), 0.0, k, true);
}

/// A model set where it stands, turned (its front, -z, the way of `turn`).
fn placed(model: &FlatMesh, at: Vec3, turn: f32) -> FlatMesh {
    let mut m = FlatMesh::new();
    let rotation = Quat::from_rotation_y(turn);
    for (corners, color) in model.faces() {
        let [a, b, c] = corners.map(|v| at + rotation * v);
        m.tri(a, b, c, color);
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
    rowboat_hull(m, k);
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

/// A rowing boat along -Z, nobody in it, its oars aboard.
fn rowboat_hull(m: &mut FlatMesh, k: u32) {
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

    /// A road along a river a hundred metres wide (water that flows),
    /// 120 m from it, the river's line down its middle, 2.6 km of it.
    fn by_a_river() -> Route {
        by_a_river_wide_for(260)
    }

    /// The same, the river that wide for so many cells of 10 m only, a
    /// stream of 6 m beyond.
    fn by_a_river_wide_for(cells: usize) -> Route {
        use base64::Engine;
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let (nx, nz) = (260usize, 50usize);
        let heights = vec![0u8; (nx + 1) * (nz + 1) * 2];
        let mut cover = vec![2u8; nx * nz];
        let mut detail = vec![0u8; nx * nz];
        let from = (nx - cells) / 2;
        for i in 0..nx {
            let rows = if (from..from + cells).contains(&i) {
                20..30
            } else {
                25..26
            };
            for j in rows {
                cover[j * nx + i] = 4;
                detail[j * nx + i] = 1;
            }
        }
        let line: Vec<String> = (0..150)
            .map(|k| format!("[{},120,0]", -300.0 + k as f32 * 4.0))
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Au fil de l'eau","closed":false,"length":596,"climb":0,"base":20,
               "line":[{}],
               "grid":{{"x0":-1300,"z0":-250,"cell":10,"nx":{nx},"nz":{nz},"heights":"{}","cover":"{}","detail":"{}"}},
               "buildings":[],"trees":[],
               "roads":[{{"kind":4,"width":2.2,"points":[[-1300,0],[0,1],[1300,0]]}}]}}"#,
            line.join(","),
            encode(&heights),
            encode(&cover),
            encode(&detail),
        );
        Route::parse(&json).unwrap()
    }

    #[test]
    fn a_small_river_that_widens_for_a_while_has_no_barge_nor_boat() {
        let life = life(&by_a_river_wide_for(40));
        let river_boats = life.iter().filter(|l| {
            matches!(
                l,
                Lake::Afloat {
                    what: Afloat::Barge | Afloat::Motorboat | Afloat::JetSki,
                    ..
                } | Lake::Moored(_)
            )
        });
        assert_eq!(river_boats.count(), 0);
    }

    #[test]
    fn a_wide_river_has_its_barges_its_boats_and_barges_at_its_bank() {
        let route = by_a_river();
        let life = life(&route);
        let what = |w: Afloat| {
            life.iter()
                .filter(|l| matches!(l, Lake::Afloat { what, .. } if *what == w))
                .count()
        };
        assert!(
            what(Afloat::Barge) >= 1 && what(Afloat::JetSki) >= 1,
            "{life:?}"
        );
        // No pedalo on a river.
        assert_eq!(what(Afloat::Pedalo), 0);
        for lake in &life {
            match lake {
                // Round the river: up on one side and down on the other,
                // turning in an arc, all of it on the water.
                Lake::Afloat {
                    what: Afloat::Barge,
                    path,
                    right,
                    ..
                } => {
                    assert!(path.closed() && *right == 0.0);
                    let zs: Vec<f32> = (0..400)
                        .map(|k| path.sample(k as f32 / 400.0 * path.length()).0.z)
                        .collect();
                    assert!(zs.iter().all(|z| z.abs() < 45.0), "{zs:?}");
                    assert!(zs.iter().any(|z| *z > 5.0) && zs.iter().any(|z| *z < -5.0));
                }
                // Moored: all of it on the water, along the bank.
                Lake::Moored(still) => {
                    assert!(still.0.corners().all(|c| c.z > -50.0 && c.z < 50.0));
                    assert!(still.0.corners().any(|c| c.z.abs() > 40.0));
                }
                _ => {}
            }
        }
        assert!(life.iter().any(|l| matches!(l, Lake::Moored(_))));
        // In summer, by day: the jet skis; the barges in the evening too.
        let jet = life.iter().find(|l| {
            matches!(
                l,
                Lake::Afloat {
                    what: Afloat::JetSki,
                    ..
                }
            )
        });
        let jet = jet.unwrap();
        assert!(jet.in_season(Season::Summer) && !jet.in_season(Season::Autumn));
        assert!(jet.shown(0.0, 0.0) && !jet.shown(0.5, 0.0));
    }

    #[test]
    fn a_boat_goes_round_between_the_piers_of_a_bridge() {
        // A river 100 m wide along x, and a bridge across it at x = 0 on
        // piers every 24 m.
        let line: Vec<Vec3> = (0..=100)
            .map(|k| Vec3::new(-400.0 + k as f32 * 8.0, 0.0, 0.0))
            .collect();
        let banks = vec![(50.0, 50.0); line.len()];
        let piers: Vec<Pier> = (-2..=2)
            .map(|n| Pier {
                at: Vec2::new(0.0, n as f32 * 24.0),
                along: Vec2::Y,
                thick: 0.6,
                wide: 3.0,
                foot: -2.0,
                top: 6.0,
            })
            .collect();
        for right in [12.0, -12.0, 25.0, 3.0] {
            let half = 5.5;
            let path = river_round(&line, &banks, right, half, &piers).expect("a way round");
            assert!(path.closed());
            for k in 0..4000 {
                let (at, _) = path.sample(k as f32 / 4000.0 * path.length());
                let at = Vec2::new(at.x, at.z);
                assert!(at.y.abs() <= 50.0 - half - 1.0 + 0.01, "{at}");
                for pier in &piers {
                    assert!(
                        pier.distance(at) > half + PIER_CLEAR_M - 0.05,
                        "{at} {pier:?}"
                    );
                }
            }
        }
        // Two bridges close together, a railway's beside a road's, their
        // piers not in line: from the gap of one to the gap of the other.
        let side_by_side: Vec<Pier> = piers
            .iter()
            .copied()
            .chain([-36.0, -12.0, 12.0, 36.0].map(|z| Pier {
                at: Vec2::new(60.0, z),
                ..piers[0]
            }))
            .collect();
        let half = 5.5;
        let path = river_round(&line, &banks, 12.0, half, &side_by_side).expect("a way round");
        for k in 0..4000 {
            let (at, _) = path.sample(k as f32 / 4000.0 * path.length());
            let at = Vec2::new(at.x, at.z);
            for pier in &side_by_side {
                assert!(
                    pier.distance(at) > half + PIER_CLEAR_M - 0.05,
                    "{at} {pier:?}"
                );
            }
        }
        // A bridge with no room between its piers: no boat goes there.
        let wall: Vec<Pier> = (-10..=10)
            .map(|n| Pier {
                at: Vec2::new(0.0, n as f32 * 5.0),
                along: Vec2::Y,
                thick: 0.6,
                wide: 3.0,
                foot: -2.0,
                top: 6.0,
            })
            .collect();
        assert!(river_round(&line, &banks, 12.0, 5.5, &wall).is_none());
    }

    #[test]
    fn a_river_cut_in_pieces_is_one_line_again() {
        let v = |x: f32, z: f32| Vec2::new(x, z);
        let lines = end_to_end(vec![
            vec![v(0.0, 0.0), v(100.0, 0.0)],
            vec![v(200.0, 0.0), v(100.5, 0.5)],
            // A side arm, leaving square: not the river's way on.
            vec![v(100.0, 0.0), v(100.0, 80.0)],
            vec![v(200.0, 0.0), v(300.0, 10.0)],
        ]);
        let longest = lines.iter().max_by_key(|l| l.len()).unwrap();
        assert_eq!(longest.len(), 4, "{lines:?}");
        assert_eq!(lines.len(), 2);
    }

    /// A coast: land at 50 m along the road, and from 250 m east of it
    /// the sea, which goes on beyond the edge of the world.
    fn coast() -> Route {
        let (nx, nz) = (100, 50);
        let cover: Vec<u8> = (0..nx * nz)
            .map(|k| if k % nx >= 25 { 4 } else { 0 })
            .collect();
        crate::route::tests::made_up_sized(
            "",
            (nx, nz),
            &cover,
            &vec![0u8; nx * nz],
            10,
            &|i, _| if i >= 25 { -495 } else { 0 },
        )
    }

    #[test]
    fn at_sea_sails_and_boats_at_anchor_but_no_duck() {
        let route = coast();
        let life = life(&route);
        let afloat = |kind: Afloat| {
            life.iter()
                .filter(|l| matches!(l, Lake::Afloat { what, .. } if *what == kind))
                .count()
        };
        assert!(afloat(Afloat::Sailboat) >= 2, "{life:?}");
        assert_eq!(afloat(Afloat::Ducks) + afloat(Afloat::Swans), 0);
        let anchored: Vec<&Still> = life
            .iter()
            .filter_map(|l| match l {
                Lake::Anchored(still) => Some(still),
                _ => None,
            })
            .collect();
        assert!(anchored.len() >= 3, "{} at anchor", anchored.len());
        // All at sea, clear of the shore.
        for still in &anchored {
            for corner in still.0.corners() {
                assert!(corner.x > 252.0, "a boat at anchor on the shore: {corner}");
            }
        }
        // A sail is out from spring to autumn, at anchor too; a motor yacht
        // in summer only.
        let anchor = Lake::Anchored(Still::default());
        assert!(anchor.in_season(Season::Autumn) && !anchor.in_season(Season::Winter));
        assert!(anchor.shown(1.0, 1.0));
        // And the sea goes on to the horizon, east, as level as it is.
        let beyond = crate::route::sea_beyond(&route, crate::season::Look::default());
        assert!(beyond.triangle_count() > 0);
        assert!(
            beyond
                .corners()
                .all(|c| c.x >= 999.0 || c.z <= 0.1 || c.z >= 499.9)
        );
        assert!(beyond.corners().any(|c| c.x > 5_000.0));
        // Not beyond a pond.
        let pond = crate::route::tests::made_up();
        assert_eq!(
            crate::route::sea_beyond(&pond, crate::season::Look::default()).triangle_count(),
            0
        );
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

    #[test]
    fn boats_are_moored_along_a_pontoon_on_the_water() {
        // A pontoon out across the village's pond.
        let mut route = crate::route::tests::village();
        route.waterworks = vec![rustine_world::Waterwork {
            kind: WaterworkKind::Pontoon,
            points: vec![[-279.0, 85.0], [-326.0, 85.0]],
        }];
        let moored = moored_at_the_works(&route);
        let [Lake::Moored(Still(m))] = &moored[..] else {
            panic!("{moored:?}");
        };
        assert!(m.triangle_count() > 20, "{}", m.triangle_count());
        // All of them on the water, beside the deck, not under it.
        for p in m.positions() {
            let at = Vec2::new(p[0], p[2]);
            assert_eq!(cover_at(&route, at), Some(Cover::Water), "{p:?}");
            assert!((p[2] - 85.0).abs() > 1.0, "{p:?}");
        }
        // Nobody aboard, and none far from the road.
        route.waterworks[0].points = vec![[-279.0, 2000.0], [-326.0, 2000.0]];
        assert!(moored_at_the_works(&route).is_empty());
    }
}
