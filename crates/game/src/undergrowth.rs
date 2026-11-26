//! What lies and grows on the ground by the road, as the season has it:
//! boulders, alone or a few together, where the ground is rock, where it
//! is steep and in the scrub, now and then in the woods (mossy there) and
//! the fields' grass, flowers at their feet; flowers in the meadows and
//! along the verges; ferns in the woods, which turn the colour of rust in
//! autumn; mushrooms in autumn; trunks fallen in the woods, and stumps.
//!
//! Placed from what a route says of its land, with numbers drawn from
//! positions (`dice`), so the same at every ride and on every machine: a
//! square of ground a few metres across holds one thing at most. Nothing
//! lies on a road or a way, on what lies beside the road, in a house, the
//! water, a pool, a pitch, a cemetery, a car park or a roundabout's
//! island, by a railway, against a wall or a tree's trunk.

use std::f32::consts::TAU;

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Climate, Cover, Grid, Houses, Line, Near, Route, Tree, Ways};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::life::{dice, touches};
use crate::route::{Within, brighten};
use crate::season::{Look, Season};

/// How far from the road the small things grow (flowers, ferns,
/// mushrooms), metres: as far as a rider sees them.
pub const SMALL_M: f32 = 30.0;
/// How far from the road the large things lie (boulders, fallen trunks,
/// stumps), metres.
pub const LARGE_M: f32 = 90.0;
/// The side of the squares of ground that hold one thing at most, metres.
const SPOT_M: f32 = 3.0;
/// How much a flower's head or a fern's tip nods in the wind, of what
/// the top of the tallest tree sways (`geometry::FlatMesh::sways_by`).
const NODS: f32 = 0.042;

/// What lies and grows by the road: the large things (boulders, fallen
/// trunks, stumps), and the small ones (flowers, ferns, mushrooms).
pub struct Undergrowth {
    pub large: FlatMesh,
    pub small: FlatMesh,
    /// How many boulders, trunks and stumps, flowers, ferns and
    /// mushrooms, for the log.
    pub counts: [usize; 6],
}

/// What a square of ground holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Boulders,
    Trunk,
    Stump,
    Flowers,
    Fern,
    Mushrooms,
}

/// What lies and grows by the road of `route`, as `look` has it.
pub fn undergrowth(route: &Route, look: Look) -> Undergrowth {
    let g = &route.grid;
    let room = Room::of(route);
    let mut found = Undergrowth {
        large: FlatMesh::new(),
        small: FlatMesh::new(),
        counts: [0; 6],
    };
    // Where each thing would be.
    let mut spots: Vec<(Kind, Vec2, u32, Cover, bool)> = Vec::new();
    let side = Within::SQUARE_M;
    for (i, j) in Within::of(route, LARGE_M).squares() {
        let (x0, z0) = (i as f32 * side, j as f32 * side);
        let first = |at: f32| (at / SPOT_M).ceil() as i32;
        for gj in first(z0)..first(z0 + side) {
            for gi in first(x0)..first(x0 + side) {
                let seed =
                    (gi as u32).wrapping_mul(0x9e37_79b1) ^ (gj as u32).wrapping_mul(0x85eb_ca6b);
                let p = Vec2::new(
                    (gi as f32 + dice(seed, 1)) * SPOT_M,
                    (gj as f32 + dice(seed, 2)) * SPOT_M,
                );
                let Some(cover) = g.cover_at(p.x, p.y) else {
                    continue;
                };
                // How far from the road: None beyond some fifty metres.
                let off = room.line.off(p.x, p.y).map(|(d, ..)| d);
                let Some(kind) = kind_of(route, look, cover, p, off, seed) else {
                    continue;
                };
                if room.free(p, room_of(kind), trunk_room(kind)) {
                    let near = off.is_some_and(|d| d < SMALL_M);
                    spots.push((kind, p, seed, cover, near));
                }
            }
        }
    }
    // A country of rock and scrub would be covered: no more of each kind
    // than so many, those far from the road let go first, those kept
    // drawn evenly from the rest.
    let kinds = [
        Kind::Boulders,
        Kind::Trunk,
        Kind::Stump,
        Kind::Flowers,
        Kind::Fern,
        Kind::Mushrooms,
    ];
    let shares = kinds.map(|kind| {
        let count = |near: bool| {
            spots
                .iter()
                .filter(|spot| spot.0 == kind && spot.4 == near)
                .count()
                .max(1) as f32
        };
        let most = most_of(kind) as f32;
        let near = (most / count(true)).min(1.0);
        let far = ((most - count(true)).max(0.0) / count(false)).min(1.0);
        (kind, [near, far])
    });
    for (kind, p, seed, cover, near) in spots {
        let kept = shares
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(1.0, |(_, [n, f])| if near { *n } else { *f });
        if dice(seed, 97) < kept {
            place(&mut found, route, look, cover, kind, p, seed, near, &room);
        }
    }
    found
}

/// How many of a kind a route has at most: clusters of boulders, trunks,
/// stumps, clumps of flowers, ferns, rings of mushrooms.
fn most_of(kind: Kind) -> usize {
    match kind {
        Kind::Boulders => 2_500,
        Kind::Trunk | Kind::Stump => 1_200,
        Kind::Flowers => 6_000,
        Kind::Fern => 5_000,
        Kind::Mushrooms => 1_500,
    }
}

/// What, if anything, grows or lies at `p` (a square's point), whose
/// ground is `cover`, `off` metres from the road when that is near.
fn kind_of(
    route: &Route,
    look: Look,
    cover: Cover,
    p: Vec2,
    off: Option<f32>,
    seed: u32,
) -> Option<Kind> {
    let south = route.climate.south();
    let near = off.is_some_and(|d| d < SMALL_M);
    let steep = slope_at(&route.grid, p) > 0.75;
    let roll = dice(seed, 3);
    let mut chances: Vec<(Kind, f32)> = Vec::new();
    // Boulders: where the ground is rock or steep, in the scrub, now and
    // then elsewhere; fewer where a rider hardly sees them.
    let far = if near { 1.0 } else { 0.35 };
    let boulders = far
        * match cover {
            Cover::Rock => 0.09,
            Cover::Water | Cover::Crop | Cover::Vineyard | Cover::Sand | Cover::Cemetery => 0.0,
            Cover::Sport | Cover::Garden => 0.0,
            _ if steep => 0.04,
            Cover::Scrub => 0.012,
            Cover::Grass | Cover::Fallow | Cover::Olives if south => 0.008,
            Cover::Forest => 0.003,
            Cover::Meadow | Cover::Grass | Cover::Fallow => 0.0012,
            _ => 0.0,
        };
    chances.push((Kind::Boulders, boulders));
    if cover == Cover::Forest {
        chances.push((Kind::Trunk, if south { 0.002 } else { 0.005 }));
        chances.push((Kind::Stump, if south { 0.002 } else { 0.005 }));
    }
    if near && !look.snow {
        // Flowers, more of them in spring, and along the verges.
        let season = match (south, look.season) {
            (false, Season::Spring) => 0.11,
            (false, Season::Summer) => 0.07,
            (false, Season::Autumn) => 0.02,
            (false, Season::Winter) => 0.0,
            (true, Season::Spring) => 0.13,
            (true, Season::Summer) => 0.02,
            (true, Season::Autumn) => 0.03,
            (true, Season::Winter) => 0.04,
        };
        let ground = match cover {
            Cover::Meadow | Cover::Fallow => 1.0,
            Cover::Grass | Cover::Scrub | Cover::Rock => 0.8,
            Cover::Orchard | Cover::Olives => 0.5,
            Cover::Garden => 0.4,
            _ => 0.0,
        };
        let verge = if off.is_some_and(|d| d < 9.0) {
            1.6
        } else {
            1.0
        };
        chances.push((Kind::Flowers, season * ground * verge));
        // Ferns in the woods; brown and fewer in winter.
        if cover == Cover::Forest || (cover == Cover::Scrub && !south) {
            let ferns = if south { 0.03 } else { 0.12 };
            let season = if look.season == Season::Winter {
                0.4
            } else {
                1.0
            };
            let ground = if cover == Cover::Forest { 1.0 } else { 0.25 };
            chances.push((Kind::Fern, ferns * season * ground));
        }
        if cover == Cover::Forest && look.season == Season::Autumn {
            chances.push((Kind::Mushrooms, if south { 0.01 } else { 0.03 }));
        }
    }
    let mut sum = 0.0;
    for (kind, chance) in chances {
        sum += chance;
        if roll < sum {
            // The large things keep a few metres off the road.
            let large = matches!(kind, Kind::Boulders | Kind::Trunk | Kind::Stump);
            if large && off.is_some_and(|d| d < 6.0) {
                return None;
            }
            return Some(kind);
        }
    }
    None
}

/// How much room a thing takes around its point, metres.
fn room_of(kind: Kind) -> f32 {
    match kind {
        Kind::Boulders => 2.2,
        Kind::Trunk => 2.6,
        Kind::Stump => 0.9,
        Kind::Flowers => 0.4,
        Kind::Fern => 0.6,
        Kind::Mushrooms => 0.3,
    }
}

/// How far from a tree's trunk it keeps, metres: the small things grow at
/// a tree's foot.
fn trunk_room(kind: Kind) -> f32 {
    match kind {
        Kind::Boulders | Kind::Trunk | Kind::Stump => 0.8,
        _ => 0.3,
    }
}

/// How steep the ground is at a point: metres up for a metre across.
pub fn slope_at(g: &Grid, p: Vec2) -> f32 {
    let h = |dx: f32, dz: f32| g.height(p.x + dx, p.y + dz);
    let (dx, dz) = (
        (h(1.5, 0.0) - h(-1.5, 0.0)) / 3.0,
        (h(0.0, 1.5) - h(0.0, -1.5)) / 3.0,
    );
    dx.hypot(dz)
}

/// Rock as the country has it: grey in the north, limestone in the south,
/// red sandstone in the desert.
fn rock_of(climate: Climate) -> [f32; 4] {
    rgb(match climate {
        Climate::Desert => 0xa36a4c,
        c if c.south() => 0xc2b7a0,
        _ => 0xa9a59b,
    })
}

const BARK: u32 = 0x6b4c36;
const WOOD: u32 = 0xc8a46e;
const MOSS: u32 = 0x6f8f3e;
const SNOW: u32 = 0xf0f2f4;

/// Puts a thing of `kind` at `p` (`near` the road: within `SMALL_M`).
#[allow(clippy::too_many_arguments)]
fn place(
    found: &mut Undergrowth,
    route: &Route,
    look: Look,
    cover: Cover,
    kind: Kind,
    p: Vec2,
    seed: u32,
    near: bool,
    room: &Room,
) {
    let g = &route.grid;
    // Nothing grows on a city's paving.
    if g.cell_at(p.x, p.y).is_some_and(|(i, j)| {
        let (cover, tint, _) = g.cover(i, j);
        crate::tower::paved(cover, tint)
    }) {
        return;
    }
    let ground = |q: Vec2| Vec3::new(q.x, g.height(q.x, q.y), q.y);
    let south = route.climate.south();
    let snowy = |color: [f32; 4]| if look.snow { rgb(SNOW) } else { color };
    match kind {
        Kind::Boulders => {
            // One, or a large one and a few smaller around it: of basalt
            // on a volcano's ground, none on its lava.
            let (cell, tint, _) = g
                .cell_at(p.x, p.y)
                .map_or((cover, 0, 0), |(i, j)| g.cover(i, j));
            if crate::lava::is_lava(cell, tint) {
                return;
            }
            let rock = if crate::lava::ground(cell, tint).is_some() {
                rgb(0x48423e)
            } else {
                rock_of(route.climate)
            };
            let rock = brighten(rock, 0.92 + dice(seed, 10) * 0.16);
            // Moss on top in the woods of the north, lichen elsewhere.
            let top = snowy(if cover == Cover::Forest && !south {
                rgb(MOSS)
            } else {
                brighten(rock, 1.1)
            });
            let count = 1 + (dice(seed, 11) * 3.6) as u32;
            let big = 0.6 + dice(seed, 12) * 1.0;
            for n in 0..count {
                let s = seed.wrapping_mul(31).wrapping_add(n);
                let (at, size) = if n == 0 {
                    (p, big)
                } else {
                    let a = dice(s, 13) * TAU;
                    let q = p + Vec2::new(a.cos(), a.sin()) * (big * 0.9 + dice(s, 14) * 0.7);
                    (q, big * (0.3 + dice(s, 15) * 0.35))
                };
                if n > 0 && !room.free(at, size, 0.6) {
                    continue;
                }
                boulder(&mut found.large, ground(at), size, s, rock, top);
                found.counts[0] += 1;
            }
            // Flowers at their feet, in their season, where a rider sees
            // them.
            if near && !look.snow && route.climate != Climate::Desert && blooms(look.season, south)
            {
                let s = seed.wrapping_mul(17);
                let a = dice(s, 16) * TAU;
                let q = p + Vec2::new(a.cos(), a.sin()) * (big + 0.3 + dice(s, 17) * 0.5);
                if dice(s, 18) < 0.6 && room.free(q, 0.3, 0.3) {
                    flowers(&mut found.small, ground(q), s, route.climate, look.season);
                    found.counts[3] += 1;
                }
            }
        }
        Kind::Trunk => {
            let a = dice(seed, 20) * TAU;
            let along = Vec2::new(a.cos(), a.sin());
            let length = 2.0 + dice(seed, 21) * 3.5;
            let radius = 0.14 + dice(seed, 22) * 0.16;
            let (from, to) = (p - along * length / 2.0, p + along * length / 2.0);
            if !room.free(from, radius + 0.3, 0.8) || !room.free(to, radius + 0.3, 0.8) {
                return;
            }
            let lie = |q: Vec2| ground(q) + Vec3::Y * radius * 0.6;
            let moss = (!south).then(|| snowy(rgb(MOSS)));
            trunk(
                &mut found.large,
                lie(from),
                lie(to),
                radius,
                seed,
                moss,
                look.snow,
            );
            found.counts[1] += 1;
        }
        Kind::Stump => {
            let radius = 0.2 + dice(seed, 23) * 0.18;
            stump(&mut found.large, ground(p), radius, seed, look.snow, g);
            found.counts[1] += 1;
        }
        Kind::Flowers => {
            // They nod in the wind, and so do the ferns.
            let (from, at) = (found.small.corner_count(), ground(p));
            flowers(&mut found.small, at, seed, route.climate, look.season);
            let to = found.small.corner_count();
            found.small.sways_by(from..to, at.y, 0.5, NODS);
            found.counts[3] += 1;
        }
        Kind::Fern => {
            let (from, at) = (found.small.corner_count(), ground(p));
            fern(&mut found.small, at, seed, look.season, south);
            let to = found.small.corner_count();
            found.small.sways_by(from..to, at.y, 0.5, NODS);
            found.counts[4] += 1;
        }
        Kind::Mushrooms => {
            let count = 2 + (dice(seed, 24) * 4.0) as u32;
            let cap = [0xb8442e, 0xc79a5a, 0x8b5a2b, 0xe08a3a][(dice(seed, 25) * 4.0) as usize % 4];
            for n in 0..count {
                let s = seed.wrapping_mul(13).wrapping_add(n);
                let a = dice(s, 26) * TAU;
                let q = p + Vec2::new(a.cos(), a.sin()) * dice(s, 27) * 0.3;
                mushroom(&mut found.small, ground(q), 0.5 + dice(s, 28), rgb(cap), s);
            }
            found.counts[5] += 1;
        }
    }
}

/// Whether flowers bloom in `season`: in the south, in its wet months.
fn blooms(season: Season, south: bool) -> bool {
    match season {
        Season::Spring => true,
        Season::Summer => !south,
        Season::Autumn => south,
        Season::Winter => south,
    }
}

/// A boulder of about `size` metres sunk into the ground at `at`: an
/// icosahedron whose corners stand a little in or out, wider than high,
/// turned as the dice say; its upper faces `top` (moss, lichen, snow).
/// Its faces under the ground are left out.
fn boulder(m: &mut FlatMesh, at: Vec3, size: f32, seed: u32, rock: [f32; 4], top: [f32; 4]) {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let flat = 0.55 + dice(seed, 40) * 0.25;
    let turn = Quat::from_rotation_y(dice(seed, 41) * TAU);
    let centre = at + Vec3::Y * size * flat * 0.45;
    let corners = [
        (-1., t, 0.),
        (1., t, 0.),
        (-1., -t, 0.),
        (1., -t, 0.),
        (0., -1., t),
        (0., 1., t),
        (0., -1., -t),
        (0., 1., -t),
        (t, 0., -1.),
        (t, 0., 1.),
        (-t, 0., -1.),
        (-t, 0., 1.),
    ];
    let v: Vec<Vec3> = corners
        .iter()
        .enumerate()
        .map(|(k, &(x, y, z))| {
            let out = 1.0 + (dice(seed, 50 + k as u32) - 0.5) * 0.36;
            let p = Vec3::new(x, y, z).normalize() * out * size * 0.5;
            centre + turn * Vec3::new(p.x * 1.15, p.y * flat, p.z)
        })
        .collect();
    let faces = [
        (0, 11, 5),
        (0, 5, 1),
        (0, 1, 7),
        (0, 7, 10),
        (0, 10, 11),
        (1, 5, 9),
        (5, 11, 4),
        (11, 10, 2),
        (10, 7, 6),
        (7, 1, 8),
        (3, 9, 4),
        (3, 4, 2),
        (3, 2, 6),
        (3, 6, 8),
        (3, 8, 9),
        (4, 9, 5),
        (2, 4, 11),
        (6, 2, 10),
        (8, 6, 7),
        (9, 8, 1),
    ];
    for (n, (a, b, c)) in faces.into_iter().enumerate() {
        let (a, b, c) = (v[a], v[b], v[c]);
        if a.y.max(b.y).max(c.y) < at.y - 0.05 {
            continue;
        }
        let normal = (b - a).cross(c - a).normalize_or_zero();
        let up = if normal.dot(a - centre) < 0.0 {
            -normal.y
        } else {
            normal.y
        };
        let mossy = ((up - 0.45) / 0.35).clamp(0.0, 1.0);
        let shade = brighten(rock, 0.95 + dice(seed, 70 + n as u32) * 0.1);
        m.tri_outward(a, b, c, centre, mix(shade, top, mossy));
    }
}

/// A trunk fallen long ago from `from` to `to`, `radius` thick: six sides
/// of bark, moss on its upper ones (`moss`, in the north), its broken ends
/// pale wood, a branch's stub.
fn trunk(
    m: &mut FlatMesh,
    from: Vec3,
    to: Vec3,
    radius: f32,
    seed: u32,
    moss: Option<[f32; 4]>,
    snow: bool,
) {
    const SIDES: usize = 6;
    let axis = (to - from).normalize_or(Vec3::X);
    let across = axis.cross(Vec3::Y).normalize_or(Vec3::Z);
    let up = across.cross(axis).normalize_or(Vec3::Y);
    let turn = dice(seed, 30) * TAU;
    let ring = |centre: Vec3, k: usize| {
        let a = turn + k as f32 / SIDES as f32 * TAU;
        centre + (across * a.cos() + up * a.sin()) * radius
    };
    let (bark, wood) = (rgb(BARK), rgb(WOOD));
    let middle = (from + to) / 2.0;
    for k in 0..SIDES {
        let (a, b) = (ring(from, k), ring(from, (k + 1) % SIDES));
        let (c, d) = (ring(to, (k + 1) % SIDES), ring(to, k));
        let facing = ((a + b) / 2.0 - from).normalize_or_zero().y;
        let color = match moss {
            _ if snow && facing > 0.5 => rgb(SNOW),
            Some(moss) if facing > 0.5 => moss,
            _ => brighten(bark, 0.9 + 0.2 * facing.max(0.0)),
        };
        let out = (a + b + c + d) / 4.0;
        m.tri_outward(a, b, c, out - (out - middle).normalize_or_zero(), color);
        m.tri_outward(a, c, d, out - (out - middle).normalize_or_zero(), color);
        // The ends: pale wood.
        m.tri_facing(from, b, a, -axis, wood);
        m.tri_facing(to, d, c, axis, wood);
    }
    // A branch's stub, up and aside.
    let at = from.lerp(to, 0.3 + dice(seed, 31) * 0.4);
    let out = (up + across * (dice(seed, 32) - 0.5) * 1.5).normalize_or(Vec3::Y);
    m.limb(
        at,
        at + out * (radius * 3.0),
        radius * 0.7,
        radius * 0.25,
        turn,
        bark,
    );
}

/// A stump: a short trunk cut a little above the ground, pale wood on top
/// with a darker heart, and three roots going into the ground.
fn stump(m: &mut FlatMesh, foot: Vec3, radius: f32, seed: u32, snow: bool, g: &Grid) {
    const SIDES: usize = 7;
    let height = 0.25 + dice(seed, 33) * 0.35;
    let turn = dice(seed, 34) * TAU;
    let at = |k: usize, r: f32, y: f32| {
        let a = turn + k as f32 / SIDES as f32 * TAU;
        foot + Vec3::new(a.cos() * r, y, a.sin() * r)
    };
    let (bark, wood) = (rgb(BARK), rgb(WOOD));
    let top = foot + Vec3::Y * height;
    let inside = foot + Vec3::Y * height / 2.0;
    for k in 0..SIDES {
        let (a, b) = (at(k, radius * 1.1, -0.15), at(k + 1, radius * 1.1, -0.15));
        let (c, d) = (at(k + 1, radius, height), at(k, radius, height));
        let shade = brighten(
            bark,
            0.88 + 0.12 * (k as f32 / SIDES as f32 * TAU).cos().abs(),
        );
        m.tri_outward(a, b, c, inside, shade);
        m.tri_outward(a, c, d, inside, shade);
        let cut = if snow { rgb(SNOW) } else { wood };
        m.tri_facing(d, c, top, Vec3::Y, cut);
    }
    if !snow {
        // Its heart, darker.
        let heart: Vec<Vec3> = (0..SIDES)
            .map(|k| at(k, radius * 0.35, height + 0.004))
            .collect();
        for k in 0..SIDES {
            m.tri_facing(
                heart[k],
                heart[(k + 1) % SIDES],
                top + Vec3::Y * 0.004,
                Vec3::Y,
                brighten(wood, 0.78),
            );
        }
    }
    for n in 0..3 {
        let a = turn + (n as f32 + dice(seed, 35 + n)) / 3.0 * TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let end = foot + out * radius * 2.6;
        let end = end.with_y(g.height(end.x, end.z) - 0.05);
        m.limb(
            foot + out * radius * 0.7 + Vec3::Y * height * 0.35,
            end,
            radius * 0.5,
            radius * 0.12,
            a,
            bark,
        );
    }
}

/// A clump of flowers: a few leaves on the ground and three to six
/// flowers on their stems, each a star of petals facing the sky or a
/// spike (lupins, foxgloves, lavender), of one colour of the season's.
fn flowers(m: &mut FlatMesh, at: Vec3, seed: u32, climate: Climate, season: Season) {
    let south = climate.south();
    let palette: &[u32] = match (south, season) {
        (false, Season::Spring) => &[0xf4f1e8, 0xf2d43a, 0x6f8fd8, 0xc35bb0, 0xf4f1e8],
        (false, Season::Summer) => &[0xf4f1e8, 0xf2c53a, 0x8a6fd0, 0x4a7fd6, 0xe8452f],
        (false, _) => &[0x9a6fc4, 0xf2c53a],
        (true, Season::Spring) => &[0xf2d43a, 0xe8452f, 0x9a6fc4, 0xf4f1e8, 0xe39ac0],
        (true, Season::Summer) => &[0x9a6fc4, 0xf2d43a],
        (true, _) => &[0xf2d43a, 0xf4f1e8, 0x9a6fc4],
    };
    let color = rgb(palette[(dice(seed, 80) * palette.len() as f32) as usize % palette.len()]);
    let leaf = rgb(if south { 0x6d8a45 } else { 0x4f8a3a });
    let stem = brighten(leaf, 0.85);
    // Spikes are purple or blue.
    let spike = (color[2] > color[1]) && dice(seed, 81) < 0.45;
    for k in 0..3 {
        let a = dice(seed, 82 + k) * TAU;
        let length = 0.16 + dice(seed, 85 + k) * 0.12;
        let along = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-along.z, 0.0, along.x) * 0.05;
        m.tri_facing(
            at + side + Vec3::Y * 0.02,
            at - side + Vec3::Y * 0.02,
            at + along * length + Vec3::Y * 0.07,
            Vec3::Y,
            leaf,
        );
    }
    let count = 3 + (dice(seed, 88) * 4.0) as u32;
    for n in 0..count {
        let s = seed.wrapping_mul(29).wrapping_add(n);
        let a = dice(s, 1) * TAU;
        let foot = at + Vec3::new(a.cos(), 0.0, a.sin()) * (0.04 + dice(s, 2) * 0.3);
        let height = if spike {
            0.32 + dice(s, 3) * 0.22
        } else {
            0.14 + dice(s, 3) * 0.2
        };
        let lean = Vec3::new(dice(s, 4) - 0.5, 0.0, dice(s, 5) - 0.5) * 0.08;
        let top = foot + Vec3::Y * height + lean;
        let across = Vec3::new(a.sin(), 0.0, -a.cos()) * 0.012;
        m.tri_facing(
            foot - across,
            foot + across,
            top,
            Vec3::new(a.cos(), 0.0, a.sin()),
            stem,
        );
        m.tri_facing(
            foot - across,
            foot + across,
            top,
            -Vec3::new(a.cos(), 0.0, a.sin()),
            stem,
        );
        let shade = brighten(color, 0.92 + dice(s, 6) * 0.16);
        if spike {
            m.cone(top - Vec3::Y * 0.16, 0.04, 0.24, 4, a, shade);
        } else {
            // Five petals round a heart, facing the sky.
            let r = 0.045 + dice(s, 7) * 0.025;
            let petals: Vec<Vec3> = (0..5)
                .map(|k| {
                    let b = a + k as f32 / 5.0 * TAU;
                    top + Vec3::new(b.cos() * r, (k % 2) as f32 * 0.008, b.sin() * r)
                })
                .collect();
            for k in 0..5 {
                m.tri_facing(top, petals[k], petals[(k + 1) % 5], Vec3::Y, shade);
            }
        }
    }
}

/// A fern: seven to ten fronds arching out from its heart, the colour of
/// its season (fresh in spring, rust in autumn, dead brown in winter).
fn fern(m: &mut FlatMesh, at: Vec3, seed: u32, season: Season, south: bool) {
    let color = rgb(match season {
        Season::Spring => 0x7cb04a,
        Season::Summer if south => 0x6d8a45,
        Season::Summer => 0x4f8a3a,
        Season::Autumn => {
            [0xb5662e, 0xa0522d, 0xc98b2c, 0x8f8a3a][(dice(seed, 90) * 4.0) as usize % 4]
        }
        Season::Winter => 0x7a5a3a,
    });
    let fronds = 7 + (dice(seed, 91) * 4.0) as u32;
    let size = 0.6 + dice(seed, 92) * 0.5;
    // Lower in winter: their fronds lie down.
    let rise = if season == Season::Winter { 0.35 } else { 1.0 };
    let turn = dice(seed, 93) * TAU;
    for k in 0..fronds {
        let a = turn + (k as f32 + dice(seed, 100 + k) * 0.5) / fronds as f32 * TAU;
        let along = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-along.z, 0.0, along.x);
        let long = size * (0.8 + dice(seed, 120 + k) * 0.4);
        let point = |t: f32, up: f32| at + along * long * t + Vec3::Y * up * long * rise;
        let (base, first, second, tip) = (
            point(0.0, 0.05),
            point(0.35, 0.42),
            point(0.7, 0.4),
            point(1.0, 0.12),
        );
        let (w1, w2) = (long * 0.11, long * 0.08);
        let shade = brighten(color, 0.9 + dice(seed, 140 + k) * 0.2);
        let light = brighten(shade, 1.1);
        m.tri_facing(base, first + side * w1, first - side * w1, Vec3::Y, shade);
        m.quad_facing(
            first - side * w1,
            first + side * w1,
            second + side * w2,
            second - side * w2,
            Vec3::Y,
            light,
        );
        m.tri_facing(second - side * w2, second + side * w2, tip, Vec3::Y, shade);
    }
}

/// A mushroom: a pale stem, a cap of `cap`, `size` from small to large.
fn mushroom(m: &mut FlatMesh, at: Vec3, size: f32, cap: [f32; 4], seed: u32) {
    let height = 0.05 + 0.06 * size;
    let radius = 0.035 + 0.04 * size;
    let turn = dice(seed, 150) * TAU;
    m.limb(
        at - Vec3::Y * 0.02,
        at + Vec3::Y * height,
        radius * 0.55,
        radius * 0.45,
        turn,
        rgb(0xeee6d2),
    );
    m.cone(
        at + Vec3::Y * (height - 0.01),
        radius,
        radius * 0.8,
        6,
        turn,
        cap,
    );
}

/// Where something may lie on the ground near the road.
pub struct Room<'a> {
    route: &'a Route,
    pub line: Line<'a>,
    ways: Ways<'a>,
    houses: Houses<'a>,
    trunks: Near<usize>,
    walls: Near<(usize, usize)>,
    /// The outlines of the pools, the pitches, the cemeteries and the car
    /// parks, filed under every square they cover.
    shapes: Vec<&'a [[f32; 2]]>,
    filed: Near<usize>,
}

impl<'a> Room<'a> {
    pub fn of(route: &'a Route) -> Self {
        let mut trunks = Near::new();
        for (n, tree) in route.trees.iter().enumerate() {
            if tree.3 != Tree::HEDGE {
                trunks.add(tree.0, tree.1, n);
            }
        }
        let mut walls = Near::new();
        for (n, wall) in route.walls.iter().enumerate() {
            for (k, pair) in wall.points.windows(2).enumerate() {
                walls.add_along(pair[0], pair[1], (n, k));
            }
        }
        let shapes: Vec<&[[f32; 2]]> = route
            .pools
            .iter()
            .map(Vec::as_slice)
            .chain(route.pitches.iter().map(|pitch| pitch.points.as_slice()))
            .chain(route.cemeteries.iter().map(Vec::as_slice))
            .chain(route.car_parks.iter().map(Vec::as_slice))
            .collect();
        let mut filed = Near::new();
        let side = Near::<usize>::SQUARE_M;
        for (n, shape) in shapes.iter().enumerate() {
            let (mut low, mut high) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
            for p in shape.iter() {
                low = low.min(Vec2::from(*p));
                high = high.max(Vec2::from(*p));
            }
            let mut x = low.x;
            while x <= high.x + side {
                let mut z = low.y;
                while z <= high.y + side {
                    filed.add(x.min(high.x), z.min(high.y), n);
                    z += side;
                }
                x += side;
            }
        }
        Self {
            route,
            line: Line::of(route),
            ways: Ways::of(route),
            houses: Houses::of(&route.buildings),
            trunks,
            walls,
            shapes,
            filed,
        }
    }

    /// Whether `p` is clear, `room` metres all around, and `trunk` metres
    /// from a tree's trunk.
    pub fn free(&self, p: Vec2, room: f32, trunk: f32) -> bool {
        let route = self.route;
        // The road, and what lies beside it.
        if let Some((d, k, _)) = self.line.off(p.x, p.y) {
            let beside = route.beside(k);
            let taken = [
                beside.edge + route.shoulder_at(k),
                beside.walk.1,
                beside.park.map_or(0.0, |park| park.1),
            ]
            .into_iter()
            .fold(0.0, f32::max);
            if d < taken + room + 0.6 {
                return false;
            }
        }
        if self
            .ways
            .within(p.x, p.y, |way| Some(way.width / 2.0 + room + 0.25))
        {
            return false;
        }
        if self.houses.within(p.x, p.y, room + 0.4)
            || route.by_a_railway(p.x, p.y)
            || route.grid.cover_at(p.x, p.y) == Some(Cover::Water)
        {
            return false;
        }
        if self.trunks.around(p.x, p.y).any(|n| {
            let tree = &route.trees[n];
            Vec2::new(tree.0, tree.1).distance(p) < trunk + room * 0.6
        }) {
            return false;
        }
        if self.walls.around(p.x, p.y).any(|(n, k)| {
            let points = &route.walls[n].points;
            crate::route::to_segment(p, Vec2::from(points[k]), Vec2::from(points[k + 1]))
                < room + 0.3
        }) {
            return false;
        }
        if self
            .filed
            .around(p.x, p.y)
            .any(|n| touches(self.shapes[n], p, room + 0.3))
        {
            return false;
        }
        !route.roundabouts.iter().any(|ring| {
            Vec2::from(ring.middle).distance(p) < ring.radius + ring.width / 2.0 + room + 0.5
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::{made_up_sized, village};

    fn look(season: Season) -> Look {
        Look {
            season,
            snow: false,
        }
    }

    #[test]
    fn nothing_lies_on_the_road_a_way_or_in_a_house() {
        let route = village();
        for season in [
            Season::Spring,
            Season::Summer,
            Season::Autumn,
            Season::Winter,
        ] {
            let found = undergrowth(&route, look(season));
            let line = Line::of(&route);
            let ways = Ways::of(&route);
            let houses = Houses::of(&route.buildings);
            for m in [&found.large, &found.small] {
                for p in m.corners() {
                    if let Some((d, k, _)) = line.off(p.x, p.z) {
                        assert!(d > route.half_width_at(k) + route.shoulder_at(k), "{p}");
                    }
                    assert!(
                        !ways.within(p.x, p.z, |way| Some(way.width / 2.0)),
                        "on a way at {p}"
                    );
                    assert!(!houses.within(p.x, p.z, 0.0), "in a house at {p}");
                }
            }
        }
    }

    #[test]
    fn what_grows_is_the_seasons_and_the_same_every_time() {
        // Woods and meadows in stripes across the made-up road (along
        // z = 40, from x = 10 to 106), on gentle ground.
        let (nx, nz) = (40, 30);
        let (forest, meadow) = (3u8, 2u8);
        let cover: Vec<u8> = (0..nx * nz)
            .map(|k| {
                if (k % nx) / 5 % 2 == 0 {
                    forest
                } else {
                    meadow
                }
            })
            .collect();
        let detail = vec![0u8; nx * nz];
        let route = made_up_sized(r#""roads":[],"#, (nx, nz), &cover, &detail, 10, &|i, j| {
            ((i + j) % 3) as i16
        });
        let spring = undergrowth(&route, look(Season::Spring));
        let [_, _, _, flowers, ferns, mushrooms] = spring.counts;
        assert!(flowers > 20 && ferns > 20, "{:?}", spring.counts);
        assert_eq!(mushrooms, 0);
        // Mushrooms in autumn; no flowers in a northern winter, nor under
        // the snow anything small.
        let autumn = undergrowth(&route, look(Season::Autumn));
        assert!(autumn.counts[5] > 0, "{:?}", autumn.counts);
        let winter = undergrowth(&route, look(Season::Winter));
        assert_eq!(winter.counts[3], 0);
        let snowy = undergrowth(
            &route,
            Look {
                season: Season::Winter,
                snow: true,
            },
        );
        assert_eq!(snowy.small.triangle_count(), 0);
        // Fallen trunks and stumps in the wood.
        assert!(spring.counts[1] > 0, "{:?}", spring.counts);
        // The same at every ride.
        let again = undergrowth(&route, look(Season::Spring));
        assert_eq!(again.counts, spring.counts);
        assert_eq!(again.small.positions(), spring.small.positions());
    }

    #[test]
    fn boulders_lie_where_the_ground_is_rock_sunk_into_it() {
        let (nx, nz) = (40, 30);
        let rock = 13u8;
        let cover = vec![rock; nx * nz];
        let detail = vec![0u8; nx * nz];
        let route = made_up_sized(r#""roads":[],"#, (nx, nz), &cover, &detail, 10, &|i, _| {
            (i * 5) as i16
        });
        let found = undergrowth(&route, look(Season::Summer));
        assert!(found.counts[0] > 50, "{:?}", found.counts);
        // Each sits in the ground: none floats.
        let g = &route.grid;
        let mut sunk = 0;
        for (corners, _) in found.large.faces() {
            let low = corners
                .iter()
                .map(|c| c.y - g.height(c.x, c.z))
                .fold(f32::MAX, f32::min);
            assert!(low < 1.5, "{corners:?}");
            if low < 0.0 {
                sunk += 1;
            }
        }
        assert!(sunk > 50);
    }
}
