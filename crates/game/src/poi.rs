//! The points of interest by the road (OpenStreetMap's and the mapping
//! agencies', `rustine_world::Poi`): benches, picnic tables, fountains,
//! calvaries, statues, wash houses and war memorials where they stand
//! (`heritage.rs` draws the last four), off the road, the ways, the houses
//! and the water, as much room around them as they take; a café, a
//! restaurant, a bar, a bakery or a shop on the route's street has its
//! front: an awning, its name on a board above it (written by the game
//! shell, [`Lettering`]), and for those that serve, a terrace where the
//! pavement leaves room (tables, chairs, parasols, and people at the tables
//! by day in fair weather, but in winter). The signs a rider reads (a
//! pass's, a kilometre marker, a cycle route's) stand on the verge, just
//! beyond what lies beside the road, turned to whoever comes.
//!
//! Placed the same at every ride, with numbers drawn from positions
//! ([`dice`]).

use std::f32::consts::PI;

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Building, Cover, Houses, Line, Poi, PoiKind, Route, Tree, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::heritage;
use crate::i18n::number;
use crate::lake::Still;
use crate::life::{cover_at, dice, facing, pen, person, pick};
use crate::route::brighten;
use crate::tr;

/// Up to how far from the road's middle a shop front is looked for, and
/// how far from a point of interest its house may be, metres.
const FRONT_M: f32 = 45.0;
const HOUSE_M: f32 = 12.0;
/// How high an awning meets the wall, and how far out it reaches.
const AWNING_HIGH_M: f32 = 3.0;
const AWNING_OUT_M: f32 = 1.1;
/// Where the board with the name is, its middle, metres up the wall.
const BOARD_AT_M: f32 = 3.45;
/// How wide a letter of a name is, for each metre it is high.
const LETTER_WIDE: f32 = 0.7;

/// A name on a board over a shop front or on a sign, for the game shell to
/// write: its middle, the way it looks (the angle a text facing +z is
/// turned by), how high a letter is, metres, the text, its colour
/// (0xRRGGBB), and how wide it may be, metres: the shell, which knows its
/// font, writes it smaller where it would be wider than its board.
#[derive(Debug, Clone, PartialEq)]
pub struct Lettering {
    pub at: Vec3,
    pub turn: f32,
    pub letter_m: f32,
    pub text: String,
    pub ink: u32,
    pub wide_m: f32,
}

/// The colour of the names over the shop fronts.
pub const CREAM: u32 = 0xf2ede0;

/// What the points of interest of a route come to.
#[derive(Default)]
pub struct Placed {
    /// What stands and does not move: benches, tables, fountains, awnings,
    /// boards, the terraces' furniture.
    pub still: FlatMesh,
    pub letterings: Vec<Lettering>,
    /// The people at each terrace's tables.
    pub terraces: Vec<Still>,
    pub counts: [usize; 3],
    /// Where the signs by the road stand, and half their width: none
    /// stands on another.
    signs: Vec<(Vec2, f32)>,
}

/// A shop front: where its wall is (from, to), the way out of the house,
/// and the point of the road's line in front of it.
struct Front {
    a: Vec2,
    b: Vec2,
    out: Vec2,
    k: usize,
    /// How far its middle is from the road's middle.
    d: f32,
}

fn inside(ring: &[[f32; 2]], p: Vec2) -> bool {
    let mut hit = false;
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        if (a[1] <= p.y) != (b[1] <= p.y)
            && p.x < a[0] + (p.y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            hit = !hit;
        }
    }
    hit
}

fn to_edge(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// The front of the house a point of interest is in (or next to) that
/// faces the route's road, near enough to be seen from it.
fn front_of(route: &Route, line: &Line, p: Vec2) -> Option<Front> {
    let house = route
        .buildings
        .iter()
        .filter(|b| b.2.len() >= 3)
        .map(|b| {
            let ring = &b.2;
            let off = if inside(ring, p) {
                0.0
            } else {
                (0..ring.len())
                    .map(|k| {
                        to_edge(
                            p,
                            Vec2::from(ring[k]),
                            Vec2::from(ring[(k + 1) % ring.len()]),
                        )
                    })
                    .fold(f32::MAX, f32::min)
            };
            (off, ring)
        })
        .filter(|(off, _)| *off <= HOUSE_M)
        .min_by(|x, y| x.0.total_cmp(&y.0))?
        .1;
    let mut best: Option<Front> = None;
    for k in 0..house.len() {
        let (a, b) = (
            Vec2::from(house[k]),
            Vec2::from(house[(k + 1) % house.len()]),
        );
        if a.distance(b) < 2.5 {
            continue;
        }
        let mid = (a + b) / 2.0;
        let mut out = (b - a).perp().normalize_or(Vec2::X);
        if inside(house, mid + out * 0.3) {
            out = -out;
        }
        let Some((d, at, away)) = line.off(mid.x, mid.y) else {
            continue;
        };
        if d > FRONT_M || out.dot(-Vec2::from(away)) < 0.6 {
            continue;
        }
        if best.as_ref().is_none_or(|front| d < front.d) {
            best = Some(Front {
                a,
                b,
                out,
                k: at,
                d,
            });
        }
    }
    best
}

const AWNINGS: [u32; 6] = [0xb23a3a, 0x2f6b4f, 0x24406e, 0x7a2e3b, 0xc98a2e, 0x3f4a59];
const BOARDS: [u32; 4] = [0x22303f, 0x3a2a22, 0x1f3b2d, 0x4a1f28];
const CHAIRS: [u32; 4] = [0x3b3f45, 0x8a5a34, 0xd8d5cf, 0x2f6b4f];
const CANVAS: [u32; 4] = [0xf2efe6, 0xb23a3a, 0x2f6b4f, 0xe9c46a];

/// A shop's window and door, on its wall under the awning: a glass framed
/// in its awning's colour, a door at one end; and what shows its trade. A
/// bakery's loaves on their shelves; behind a café's, a restaurant's or a
/// bar's glass, a curtain halfway up, and a slate on the pavement; a
/// grocer's crates of fruit and vegetables out on the pavement, a
/// florist's buckets of flowers, a boutique's figures in its window, a
/// butcher's and a bookshop's goods on display, a hairdresser's chairs.
/// `pavement`: how much room lies between the wall and what people walk on.
#[allow(clippy::too_many_arguments)]
fn shop_window(
    m: &mut FlatMesh,
    at: &dyn Fn(f32, f32, f32) -> Vec3,
    wide: f32,
    k: u32,
    poi: &Poi,
    along: Vec2,
    out: Vec2,
    pavement: f32,
) {
    let out3 = Vec3::new(out.x, 0.0, out.y);
    let frame = pick(&AWNINGS, k, 1);
    let (glass, door_wide) = (rgb(0x3a4652), 0.95);
    let (left, right) = (-wide / 2.0 + 0.15, wide / 2.0 - 0.15);
    // The door at one end, the window the rest.
    let door_left = dice(k, 21) < 0.5;
    let (door, window) = if door_left {
        ((left, left + door_wide), (left + door_wide + 0.15, right))
    } else {
        ((right - door_wide, right), (left, right - door_wide - 0.15))
    };
    let (sill, head) = (0.55, 2.35);
    let pane =
        |m: &mut FlatMesh, from: f32, to: f32, bottom: f32, top: f32, off: f32, color: [f32; 4]| {
            m.quad_facing(
                at(from, off, bottom),
                at(to, off, bottom),
                at(to, off, top),
                at(from, off, top),
                out3,
                color,
            );
        };
    // The frames, then the glass and the door in them.
    pane(
        m,
        window.0 - 0.1,
        window.1 + 0.1,
        0.0,
        head + 0.12,
        0.03,
        frame,
    );
    pane(m, door.0 - 0.1, door.1 + 0.1, 0.0, head + 0.12, 0.03, frame);
    pane(m, window.0, window.1, sill, head, 0.045, glass);
    pane(m, door.0, door.1, 0.05, head, 0.045, brighten(glass, 1.15));
    pane(
        m,
        door.1 - 0.16,
        door.1 - 0.08,
        1.0,
        1.2,
        0.06,
        rgb(0xc9b25a),
    );
    if window.1 - window.0 < 0.6 {
        return;
    }
    let turn = facing(-out);
    let wide_window = window.1 - window.0;
    // Something in the window, a little behind its glass (drawn on it).
    let shown = |m: &mut FlatMesh, s: f32, up: f32, half: Vec3, color: [f32; 4]| {
        m.cuboid(
            at(s, 0.05 + half.z, up),
            half,
            Quat::from_rotation_y(turn),
            color,
        );
    };
    let trade = poi.trade.as_deref();
    match (poi.kind, trade) {
        (PoiKind::Bakery, _) => {
            // Loaves and baguettes on two shelves.
            for (row, up) in [0.95f32, 1.5].into_iter().enumerate() {
                shown(
                    m,
                    (window.0 + window.1) / 2.0,
                    up - 0.06,
                    Vec3::new(wide_window / 2.0 - 0.1, 0.02, 0.06),
                    rgb(0x8a6a48),
                );
                let loaves = (wide_window / 0.32) as usize;
                for n in 0..loaves {
                    let s = window.0
                        + 0.2
                        + n as f32 * (wide_window - 0.4)
                            / loaves.max(2).saturating_sub(1).max(1) as f32;
                    let crust = pick(
                        &[0xc98a3a, 0xb06f2a, 0xd9a25a],
                        k ^ (row as u32 * 31 + n as u32),
                        22,
                    );
                    let half = if (n + row) % 3 == 0 {
                        Vec3::new(0.13, 0.05, 0.06)
                    } else {
                        Vec3::new(0.08, 0.06, 0.06)
                    };
                    shown(m, s, up, half, crust);
                }
            }
        }
        (PoiKind::Cafe | PoiKind::Restaurant | PoiKind::Bar, _) => {
            // A curtain halfway up the window.
            let cloth = pick(&[0xf2efe6, 0xe8d9b5, 0xb23a3a], k, 23);
            pane(
                m,
                window.0 + 0.03,
                window.1 - 0.03,
                sill + 0.02,
                1.35,
                0.06,
                cloth,
            );
            slate(
                m,
                at(
                    door.0 - 0.6 * if door_left { -1.0 } else { 1.0 },
                    (pavement - 0.4).clamp(0.4, 0.9),
                    0.0,
                ),
                facing(along),
            );
        }
        (_, Some("grocery")) => {
            // Crates of fruit and vegetables on a stand on the pavement,
            // where there is room; posters in the window.
            for n in 0..2 {
                let s = window.0 + (n as f32 + 0.5) * wide_window / 2.0;
                shown(
                    m,
                    s,
                    1.55,
                    Vec3::new(0.25, 0.35, 0.01),
                    pick(&[0xe63946, 0xf4a261, 0x2a9d8f, 0xe9c46a], k ^ n, 24),
                );
            }
            if pavement > 1.2 {
                let crates = ((wide_window / 0.55) as usize).clamp(1, 5);
                for n in 0..crates {
                    let s = window.0 + 0.3 + n as f32 * 0.55;
                    let mut p = pen(m, at(s, 0.45, 0.0), turn);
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
                    let fruit = pick(
                        &[0xd62828, 0xf77f00, 0x80b918, 0xfcbf49, 0x6a994e, 0x9d0208],
                        k ^ n as u32,
                        25,
                    );
                    p.block(Vec3::new(0.0, 0.7, 0.0), Vec3::new(0.21, 0.05, 0.15), fruit);
                }
            }
        }
        (_, Some("flowers")) => {
            if pavement > 1.0 {
                let buckets = ((wide_window / 0.45) as usize).clamp(1, 6);
                for n in 0..buckets {
                    let s = window.0 + 0.25 + n as f32 * 0.45;
                    let mut p = pen(m, at(s, 0.35, 0.0), turn);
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
                    let bloom = pick(
                        &[0xe63973, 0xf4d35e, 0xf6f1e7, 0xd62828, 0x9b5de5],
                        k ^ n as u32,
                        26,
                    );
                    p.block(
                        Vec3::new(0.0, 0.62, 0.0),
                        Vec3::new(0.14, 0.07, 0.14),
                        bloom,
                    );
                }
            }
        }
        (_, Some("fashion")) => {
            // Two figures in the window, dressed.
            for n in 0..2u32 {
                let s = window.0 + (n as f32 + 0.5) * wide_window / 2.0;
                let dress = pick(
                    &[0x22223b, 0x9a031e, 0xe9c46a, 0x2a9d8f, 0xf2efe6],
                    k ^ n,
                    27,
                );
                shown(m, s, 1.15, Vec3::new(0.18, 0.42, 0.08), dress);
                shown(m, s, 1.72, Vec3::new(0.08, 0.1, 0.07), rgb(0xe8e2d6));
                shown(m, s, 0.66, Vec3::new(0.05, 0.1, 0.05), rgb(0x8c8c8c));
            }
        }
        (_, Some("butcher")) => {
            shown(
                m,
                (window.0 + window.1) / 2.0,
                0.95,
                Vec3::new(wide_window / 2.0 - 0.1, 0.08, 0.1),
                rgb(0xf2efe6),
            );
            for n in 0..(wide_window / 0.35) as u32 {
                let s = window.0 + 0.2 + n as f32 * 0.35;
                shown(
                    m,
                    s,
                    1.08,
                    Vec3::new(0.12, 0.04, 0.08),
                    pick(&[0xa4161a, 0xc75146, 0xe5989b], k ^ n, 28),
                );
            }
        }
        (_, Some("books")) => {
            for row in 0..2u32 {
                for n in 0..(wide_window / 0.2) as u32 {
                    let s = window.0 + 0.12 + n as f32 * 0.2;
                    let cover = pick(
                        &[0x264653, 0x2a9d8f, 0xe9c46a, 0xf4a261, 0xe76f51, 0x6d597a],
                        k ^ (n * 7 + row),
                        29,
                    );
                    shown(
                        m,
                        s,
                        1.0 + row as f32 * 0.5,
                        Vec3::new(0.07, 0.11, 0.02),
                        cover,
                    );
                }
            }
        }
        (_, Some("beauty")) => {
            // A chair facing a mirror, and a mirror.
            shown(
                m,
                (window.0 + window.1) / 2.0,
                1.45,
                Vec3::new(0.35, 0.4, 0.01),
                rgb(0xc7d3d9),
            );
            shown(
                m,
                (window.0 + window.1) / 2.0,
                0.85,
                Vec3::new(0.25, 0.3, 0.2),
                rgb(0x2b2d42),
            );
        }
        _ => {
            // Goods on a shelf, whatever they are.
            for n in 0..(wide_window / 0.4) as u32 {
                let s = window.0 + 0.2 + n as f32 * 0.4;
                shown(
                    m,
                    s,
                    1.05,
                    Vec3::new(0.14, 0.12, 0.06),
                    pick(&[0x8d99ae, 0xedf2f4, 0xef233c, 0x2b2d42], k ^ n, 30),
                );
            }
        }
    }
}

/// A slate on the pavement, its menu chalked on it: an A of wood.
fn slate(m: &mut FlatMesh, at: Vec3, turn: f32) {
    let mut p = pen(m, at, turn);
    for side in [-1.0f32, 1.0] {
        p.block(
            Vec3::new(0.0, 0.5, side * 0.15),
            Vec3::new(0.3, 0.45, 0.02),
            rgb(0x6e4e32),
        );
        p.block(
            Vec3::new(0.0, 0.55, side * 0.17),
            Vec3::new(0.24, 0.33, 0.005),
            rgb(0x2b3a32),
        );
    }
}

/// A shop front: its awning, the board with its name, and its terrace.
fn shop_front(route: &Route, poi: &Poi, front: &Front, placed: &mut Placed) {
    let k = (poi.x.to_bits() ^ poi.z.to_bits().rotate_left(7)) >> 3;
    let along = (front.b - front.a).normalize_or(Vec2::X);
    let length = front.a.distance(front.b);
    let wide = (length - 0.6).min(4.0);
    // Its middle: in front of the point, kept on the wall.
    let t = (Vec2::new(poi.x, poi.z) - front.a)
        .dot(along)
        .clamp(wide / 2.0 + 0.3, length - wide / 2.0 - 0.3);
    let foot = front.a + along * t;
    let ground = route.grid.height(foot.x, foot.y);
    let at = |s: f32, out: f32, up: f32| {
        let p = foot + along * s + front.out * out;
        Vec3::new(p.x, ground + up, p.y)
    };
    let m = &mut placed.still;
    // The awning, in stripes, and its fringe: over the pavement, never
    // over the road.
    let (color, white) = (pick(&AWNINGS, k, 1), rgb(0xf2efe6));
    let reach = (front.d - route.half_width_at(front.k) - 0.4).min(AWNING_OUT_M);
    let stripes = if reach < 0.5 {
        0
    } else {
        (wide / 0.4).round().max(2.0) as usize
    };
    let out3 = Vec3::new(front.out.x, 0.6, front.out.y);
    for n in 0..stripes {
        let (s0, s1) = (
            -wide / 2.0 + wide * n as f32 / stripes as f32,
            -wide / 2.0 + wide * (n + 1) as f32 / stripes as f32,
        );
        let paint = if n % 2 == 0 { color } else { white };
        m.quad_both(
            at(s0, 0.02, AWNING_HIGH_M),
            at(s1, 0.02, AWNING_HIGH_M),
            at(s1, reach, AWNING_HIGH_M - 0.45),
            at(s0, reach, AWNING_HIGH_M - 0.45),
            out3,
            paint,
        );
        m.quad_both(
            at(s0, reach, AWNING_HIGH_M - 0.45),
            at(s1, reach, AWNING_HIGH_M - 0.45),
            at(s1, reach, AWNING_HIGH_M - 0.68),
            at(s0, reach, AWNING_HIGH_M - 0.68),
            Vec3::new(front.out.x, 0.0, front.out.y),
            paint,
        );
    }
    // The name, on a board over the awning.
    if let Some(text) = poi.name.as_deref().filter(|text| !text.is_empty()) {
        let chars = text.chars().count() as f32;
        let letter_m = (0.32f32)
            .min((wide - 0.3) / (chars * LETTER_WIDE))
            .max(0.12);
        let board = (chars * letter_m * LETTER_WIDE + 0.4).clamp(1.0, wide);
        let turn = facing(-front.out);
        m.cuboid(
            at(0.0, 0.04, BOARD_AT_M),
            Vec3::new(board / 2.0, 0.27, 0.03),
            Quat::from_rotation_y(turn),
            pick(&BOARDS, k, 2),
        );
        placed.letterings.push(Lettering {
            at: at(0.0, 0.085, BOARD_AT_M),
            turn,
            letter_m,
            text: text.to_string(),
            ink: CREAM,
            wide_m: board - 0.3,
        });
    }
    // Its window and its door, under the awning, and what the window and
    // the pavement show of its trade.
    let beside = route.beside(front.k);
    let pavement = front.d
        - [
            beside.edge + route.shoulder_at(front.k),
            beside.walk.1,
            beside.park.map_or(0.0, |park| park.1),
        ]
        .into_iter()
        .fold(0.0, f32::max);
    shop_window(m, &at, wide, k, poi, along, front.out, pavement);
    if !poi.serves() {
        return;
    }
    // A terrace, where the pavement leaves room between its strips and the
    // wall: tables along the wall, two chairs at each, a parasol over them
    // where there is room.
    let beside = route.beside(front.k);
    let taken = [
        beside.edge + route.shoulder_at(front.k),
        beside.walk.1,
        beside.park.map_or(0.0, |park| park.1),
    ]
    .into_iter()
    .fold(0.0, f32::max);
    let room = front.d - taken - 0.3;
    if room < 0.9 {
        return;
    }
    let out = (0.45 + room.min(2.4) / 2.0).min(room - 0.4).max(0.45);
    let tables = ((wide / 1.9).floor() as usize).clamp(1, 4);
    let mut people = FlatMesh::new();
    let turn = facing(along);
    for n in 0..tables {
        let s = (n as f32 + 0.5 - tables as f32 / 2.0) * 1.9;
        let table = at(s, out, 0.0);
        let mut p = pen(m, table, turn);
        p.block(
            Vec3::new(0.0, 0.72, 0.0),
            Vec3::new(0.3, 0.02, 0.3),
            rgb(0xd8d5cf),
        );
        p.block(
            Vec3::new(0.0, 0.36, 0.0),
            Vec3::new(0.025, 0.36, 0.025),
            rgb(0x3b3f45),
        );
        let chair = pick(&CHAIRS, k, 3);
        for side in [-1.0f32, 1.0] {
            // Along the wall, either side of the table, facing it.
            let mut c = pen(m, table, turn + if side > 0.0 { PI } else { 0.0 });
            c.block(
                Vec3::new(0.0, 0.44, 0.55),
                Vec3::new(0.2, 0.025, 0.2),
                chair,
            );
            c.block(Vec3::new(0.0, 0.66, 0.74), Vec3::new(0.2, 0.2, 0.02), chair);
            for (x, z) in [(-0.17, 0.37), (0.17, 0.37), (-0.17, 0.73), (0.17, 0.73)] {
                c.block(Vec3::new(x, 0.22, z), Vec3::new(0.018, 0.22, 0.018), chair);
            }
            let seat = table
                + Quat::from_rotation_y(turn + if side > 0.0 { PI } else { 0.0 })
                    * Vec3::new(0.0, 0.08, 0.5);
            if dice(k ^ n as u32, 4 + side.max(0.0) as u32) < 0.55 {
                person(
                    &mut people,
                    seat,
                    turn + if side > 0.0 { PI } else { 0.0 },
                    k ^ (n as u32) << 3 ^ side.max(0.0) as u32,
                    true,
                );
            }
        }
        if room >= 1.8 && poi.kind != PoiKind::Bar || dice(k ^ n as u32, 6) < 0.3 && room >= 1.8 {
            m.beam(table, table + Vec3::Y * 2.2, 0.04, rgb(0xd8d5cf));
            m.cone(
                table + Vec3::Y * 1.95,
                0.95,
                0.35,
                8,
                0.2,
                pick(&CANVAS, k ^ n as u32, 7),
            );
        }
    }
    if people.triangle_count() > 0 {
        placed.terraces.push(Still(people));
    }
}

/// A bench: its seat and back, on a frame.
fn bench(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let wood = pick(&[0x8a5a34, 0x6e4a2e, 0x2f6b4f], k, 11);
    let frame = rgb(0x3b3f45);
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 0.45, 0.0), Vec3::new(0.85, 0.03, 0.2), wood);
    p.tilted(
        Vec3::new(0.0, 0.72, 0.22),
        Vec3::new(0.85, 0.16, 0.025),
        Quat::from_rotation_x(-0.2),
        wood,
    );
    for x in [-0.7, 0.7] {
        p.block(Vec3::new(x, 0.22, 0.0), Vec3::new(0.03, 0.22, 0.18), frame);
    }
}

/// A picnic table and its two benches, all of a piece.
fn picnic_table(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let wood = pick(&[0x9a6b3f, 0x7d5636], k, 12);
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 0.74, 0.0), Vec3::new(0.95, 0.03, 0.38), wood);
    for z in [-0.68, 0.68] {
        p.block(Vec3::new(0.0, 0.44, z), Vec3::new(0.95, 0.025, 0.14), wood);
    }
    for x in [-0.75, 0.75] {
        p.tilted(
            Vec3::new(x, 0.37, 0.0),
            Vec3::new(0.04, 0.04, 0.8),
            Quat::IDENTITY,
            wood,
        );
        for side in [-1.0, 1.0] {
            p.tilted(
                Vec3::new(x, 0.37, 0.28 * side),
                Vec3::new(0.035, 0.42, 0.035),
                Quat::from_rotation_x(0.55 * side),
                wood,
            );
        }
    }
}

/// A drinking fountain: a stone pillar with its tap and basin.
fn fountain(m: &mut FlatMesh, at: Vec3, turn: f32) {
    let stone = rgb(0x9a958c);
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.18, 0.5, 0.18), stone);
    p.block(
        Vec3::new(0.0, 0.25, -0.3),
        Vec3::new(0.25, 0.08, 0.16),
        stone,
    );
    p.block(
        Vec3::new(0.0, 0.85, -0.22),
        Vec3::new(0.03, 0.03, 0.06),
        rgb(0x8a7a52),
    );
}

/// Where a street's plate goes on the house at its corner: on that
/// house's wall along the street (the street opens onto the route at `p`),
/// near the route's road, as high as such plates are, facing the riders
/// who come along the route (else the other way). Its middle and its turn
/// (its face, +z, out of the wall), or none where no house stands there.
fn on_the_corner(route: &Route, line: &Line, p: Vec2, name: &str) -> Option<(Vec3, f32)> {
    let (_, k, away) = line.off(p.x, p.y)?;
    let away = Vec2::from(away).normalize_or(Vec2::X);
    let n = route.line.len();
    let index = |k: isize| {
        if route.closed {
            k.rem_euclid(n as isize) as usize
        } else {
            k.clamp(0, n as isize - 1) as usize
        }
    };
    let point = |k: usize| Vec2::new(route.line[k][0], route.line[k][1]);
    let ahead = (point(index(k as isize + 1)) - point(index(k as isize - 1))).normalize_or(Vec2::X);
    let road_m = route.half_width_at(k);
    let wide = heritage::street_plate_wide(name);
    // The best wall so far: whether it faces away from the riders who
    // come, how far its corner is from the road, its plate.
    let mut best: Option<(bool, f32, Vec3, f32)> = None;
    for b in &route.buildings {
        let ring = &b.2;
        if ring.len() < 3
            || matches!(
                b.0,
                Building::GREENHOUSE | Building::SILO | Building::BUNKER | Building::SHED
            )
            || !ring.iter().any(|c| Vec2::from(*c).distance(p) < 20.0)
        {
            continue;
        }
        let ground = ring
            .iter()
            .map(|c| route.grid.height(c[0], c[1]))
            .fold(f32::MAX, f32::min);
        let eaves = ground + b.1;
        for j in 0..ring.len() {
            let (a, c) = (Vec2::from(ring[j]), Vec2::from(ring[(j + 1) % ring.len()]));
            let length = a.distance(c);
            if length < wide + 0.8 || ((c - a) / length).dot(away).abs() < 0.7 {
                continue;
            }
            let mid = (a + c) / 2.0;
            let mut out = (c - a).perp() / length;
            if inside(ring, mid + out * 0.3) {
                out = -out;
            }
            // Beside the street, facing it.
            let off = (mid - p) - away * (mid - p).dot(away);
            if !(1.5..=8.0).contains(&off.length()) || out.dot(-off.normalize()) < 0.7 {
                continue;
            }
            // Its end at the route's road is the corner.
            let road = |q: Vec2| line.off(q.x, q.y).map_or(f32::MAX, |(d, _, _)| d);
            let (corner, far) = if road(a) <= road(c) { (a, c) } else { (c, a) };
            let from_road = road(corner) - road_m;
            if from_road > 12.0 {
                continue;
            }
            let at = corner + (far - corner).normalize_or(Vec2::X) * (0.35 + wide / 2.0);
            let here = route.grid.height(at.x, at.y);
            let y = (here + 2.6).min(eaves - 0.4);
            if y < here + 1.9 {
                continue;
            }
            let away_from_them = out.dot(-ahead) < 0.3;
            if best
                .as_ref()
                .is_none_or(|(worse, d, _, _)| (away_from_them, from_road) < (*worse, *d))
            {
                let middle = Vec3::new(at.x + out.x * 0.02, y, at.y + out.y * 0.02);
                best = Some((away_from_them, from_road, middle, facing(-out)));
            }
        }
    }
    best.map(|(_, _, middle, turn)| (middle, turn))
}

/// How far around its middle a point of interest takes room, metres.
/// What stands about a sign's place: the fences and walls it stands in
/// front of, never behind (a sign, a marker, a hydrant is not in a
/// garden), and the trunks it keeps clear of (never just behind a tree).
struct Around {
    barriers: Vec<(Vec2, Vec2)>,
    trunks: std::collections::HashMap<(i32, i32), Vec<Vec2>>,
}

/// The trunks are looked up in squares so wide, metres.
const TRUNKS_CELL_M: f32 = 8.0;
/// A sign keeps so far from a trunk, and the way from it to the road so
/// far, metres.
const TRUNK_OFF_M: f32 = 1.3;
const SIGHT_OFF_M: f32 = 1.0;

impl Around {
    fn of(route: &Route) -> Self {
        let barriers = route
            .fences
            .iter()
            .map(|f| &f.points)
            .chain(route.walls.iter().map(|w| &w.points))
            .flat_map(|points| {
                points
                    .windows(2)
                    .map(|w| (Vec2::from(w[0]), Vec2::from(w[1])))
            })
            .collect();
        let mut trunks: std::collections::HashMap<(i32, i32), Vec<Vec2>> =
            std::collections::HashMap::new();
        for t in &route.trees {
            let p = Vec2::new(t.0, t.1);
            trunks.entry(Self::cell(p)).or_default().push(p);
        }
        Self { barriers, trunks }
    }

    fn cell(p: Vec2) -> (i32, i32) {
        (
            (p.x / TRUNKS_CELL_M).floor() as i32,
            (p.y / TRUNKS_CELL_M).floor() as i32,
        )
    }

    /// Whether a fence or a wall stands between `from` and `to`.
    fn walled(&self, from: Vec2, to: Vec2) -> bool {
        self.barriers.iter().any(|(a, b)| crosses(from, to, *a, *b))
    }

    /// Whether a trunk stands within `within` of the stretch `a` to `b`.
    fn trunk(&self, a: Vec2, b: Vec2, within: f32) -> bool {
        let (low, high) = (
            a.min(b) - Vec2::splat(within),
            a.max(b) + Vec2::splat(within),
        );
        let (c0, c1) = (Self::cell(low), Self::cell(high));
        (c0.0..=c1.0).any(|i| {
            (c0.1..=c1.1).any(|j| {
                self.trunks
                    .get(&(i, j))
                    .is_some_and(|ps| ps.iter().any(|p| to_segment(*p, a, b) < within))
            })
        })
    }
}

/// Whether the stretches `a`–`b` and `c`–`d` cross.
fn crosses(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
    let (d1, d2) = (side(c, d, a), side(c, d, b));
    let (d3, d4) = (side(a, b, c), side(a, b, d));
    d1 * d2 < 0.0 && d3 * d4 < 0.0
}

/// How far a point is from a stretch.
fn to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn room_of(kind: PoiKind) -> f32 {
    match kind {
        PoiKind::Lavoir => 3.4,
        PoiKind::Memorial => 1.9,
        PoiKind::Calvary => 1.2,
        PoiKind::Statue => 0.65,
        PoiKind::Transformer => 1.8,
        PoiKind::BusStop => 1.6,
        PoiKind::Hydrant => 0.35,
        PoiKind::PostBox => 0.4,
        PoiKind::Street => 0.35,
        PoiKind::Troglodyte => 3.6,
        _ => 0.0,
    }
}

/// What draws a sign where it stands (its foot, its turn), and its words.
type Draw<'a> = &'a dyn Fn(&mut FlatMesh, Vec3, f32) -> Vec<Lettering>;

/// A sign by the road: where it is said to be, half its width, how many
/// points of the line it keeps off a bridge or a tunnel, how far along the
/// road it may go for room (metres, in this order), and what it is.
struct Sign<'a> {
    at: Vec2,
    half: f32,
    keep_off: isize,
    shifts: &'a [f32],
    draw: Draw<'a>,
}

/// Where a point of interest's sign goes looking for room: here, then a
/// little either way.
const AROUND: [f32; 9] = [0.0, 3.0, -3.0, 6.0, -6.0, 10.0, -10.0, 15.0, -15.0];

/// A sign by the road, where it is said to be: on the verge beyond all
/// that lies beside the road there (a little along it where a way, a house
/// or water is in the way; never on a bridge), turned to the rider who
/// comes, a little towards the road.
fn road_sign(
    route: &Route,
    line: &Line,
    clear: &dyn Fn(Vec2) -> bool,
    sign: &Sign,
    placed: &mut Placed,
) -> bool {
    let half = sign.half;
    let Some((_, k, away)) = line.off(sign.at.x, sign.at.y) else {
        return false;
    };
    let n = route.line.len();
    let index = |k: isize| {
        if route.closed {
            k.rem_euclid(n as isize) as usize
        } else {
            k.clamp(0, n as isize - 1) as usize
        }
    };
    let point = |k: usize| Vec2::new(route.line[k][0], route.line[k][1]);
    let ahead = (point(index(k as isize + 1)) - point(index(k as isize - 1))).normalize_or(Vec2::X);
    let away = Vec2::from(away);
    let step = route.step().max(0.5);
    for shift in sign.shifts {
        let at = index(k as isize + (shift / step).round() as isize);
        if (-sign.keep_off..=sign.keep_off).any(|j| {
            let near = index(at as isize + j);
            route.on_bridge(near) || route.in_tunnel(near)
        }) {
            continue;
        }
        let beside = route.beside(at);
        let taken = [
            beside.edge + route.shoulder_at(at),
            beside.walk.1,
            beside.park.map_or(0.0, |park| park.1),
        ]
        .into_iter()
        .fold(0.0, f32::max);
        let comes = -ahead;
        let looks = (comes - away * 0.45).normalize_or(comes);
        let across = looks.perp() * half;
        let spot = point(at) + away * (taken + 0.9 + across.dot(away).abs());
        if !(clear(spot) && clear(spot + across) && clear(spot - across)) {
            continue;
        }
        if placed
            .signs
            .iter()
            .any(|(other, room)| other.distance(spot) < room + half + 0.6)
        {
            continue;
        }
        placed.signs.push((spot, half));
        let foot = Vec3::new(spot.x, route.grid.height(spot.x, spot.y), spot.y);
        let words = (sign.draw)(&mut placed.still, foot, facing(-looks));
        placed.letterings.extend(words);
        return true;
    }
    false
}

/// A hydrant this near the road stands just beyond what lies beside it.
const HYDRANT_SNAP_M: f32 = 25.0;

/// A point of interest's sign by the road: a pass's, a kilometre marker,
/// a cycle route's.
fn poi_sign(
    route: &Route,
    line: &Line,
    clear: &dyn Fn(Vec2) -> bool,
    poi: &Poi,
    placed: &mut Placed,
) -> bool {
    let name = poi.name.as_deref().unwrap_or_default();
    let (half, draw): (f32, Draw) = match poi.kind {
        PoiKind::Col => (1.05, &|m, foot, turn| {
            heritage::pass_sign(m, foot, turn, name, poi.number)
        }),
        PoiKind::Marker => (0.25, &|m, foot, turn| {
            heritage::marker(m, foot, turn, name, poi.number)
        }),
        PoiKind::CycleRoute => (0.35, &|m, foot, turn| {
            heritage::cycle_sign(m, foot, turn, name)
        }),
        PoiKind::River => (heritage::river_sign_wide(name) / 2.0, &|m, foot, turn| {
            heritage::river_sign(m, foot, turn, name)
        }),
        PoiKind::Park => (heritage::park_sign_wide(name) / 2.0, &|m, foot, turn| {
            heritage::park_sign(m, foot, turn, name)
        }),
        PoiKind::Town | PoiKind::TownEnd => {
            (heritage::town_sign_wide(name) / 2.0, &|m, foot, turn| {
                heritage::town_sign(m, foot, turn, name, poi.kind == PoiKind::TownEnd)
            })
        }
        _ => return false,
    };
    let sign = Sign {
        at: Vec2::new(poi.x, poi.z),
        half,
        // A river's sign stands just before its bridge.
        keep_off: if poi.kind == PoiKind::River { 1 } else { 8 },
        shifts: &AROUND,
        draw,
    };
    if road_sign(route, line, clear, &sign, placed) {
        return true;
    }
    // A river that runs along the road leaves no room on its side: across
    // the road from it.
    let across = (poi.kind == PoiKind::River)
        .then(|| line.off(poi.x, poi.z))
        .flatten()
        .map(|(_, k, _)| 2.0 * Vec2::new(route.line[k][0], route.line[k][1]) - sign.at);
    across.is_some_and(|at| road_sign(route, line, clear, &Sign { at, ..sign }, placed))
}

/// A bridge worth its name (`SIGNED_LONG_M` long or `SIGNED_HIGH_M` high):
/// its name (else what it is: a viaduct, long and high, or a bridge), how
/// long and how high, on a sign on the right a few metres before it.
const SIGNED_LONG_M: f32 = 30.0;
const SIGNED_HIGH_M: f32 = 8.0;

fn bridge_signs(
    route: &Route,
    line: &Line,
    clear: &dyn Fn(Vec2) -> bool,
    placed: &mut Placed,
) -> usize {
    let count = route.line.len();
    let mut signs = 0;
    for bridge in &route.bridges {
        let at: Vec<usize> = bridge.points(count).collect();
        let length = route.step() * (at.len().max(1) - 1) as f32;
        let high = bridge.high.unwrap_or_else(|| {
            at.iter()
                .map(|&k| {
                    let p = route.line[k];
                    p[2] - route.grid.height(p[0], p[1])
                })
                .fold(0.0, f32::max)
        });
        if length < SIGNED_LONG_M && high < SIGNED_HIGH_M {
            continue;
        }
        let name = bridge.name.clone().unwrap_or_else(|| {
            if length >= 60.0 && high >= 10.0 {
                crate::i18n::t("hud.viaduct").to_string()
            } else {
                crate::i18n::t("hud.bridge").to_string()
            }
        });
        let size = tr!(
            "hud.bridge_size",
            length = length.round() as u32,
            high = high.round() as u32
        );
        // On the right of the road, as it comes to the bridge: before the
        // wall that holds it up, where it is high above the ground.
        let mut k = bridge.from;
        for _ in 0..(80.0 / route.step().max(0.5)) as usize {
            let before = if route.closed {
                (k + count - 1) % count
            } else {
                k.saturating_sub(1)
            };
            if before == k {
                break;
            }
            k = before;
            if !route.on_bridge(k)
                && crate::bridge::edge_above(route, k, 1.0) < crate::bridge::APPROACH_UP_M
            {
                break;
            }
        }
        let h = crate::route::heading(route, k);
        let p = Vec2::new(route.line[k][0], route.line[k][1]);
        let sign = Sign {
            at: p + Vec2::new(-h.y, h.x) * (route.half_width_at(k) + 3.0),
            half: 1.05,
            keep_off: 1,
            shifts: &[0.0, -3.0, -6.0, -10.0, -15.0, -20.0, -30.0],
            draw: &|m, foot, turn| heritage::bridge_sign(m, foot, turn, &name, size.clone()),
        };
        if road_sign(route, line, clear, &sign, placed) {
            signs += 1;
        }
    }
    signs
}

/// A climb that has its milestones: `CLIMB_M` long at least, rising
/// `CLIMB_RISE_M` at `CLIMB_GRADE` on average; going down `DIP_M` from
/// its top ends it.
const CLIMB_M: f32 = 3000.0;
const CLIMB_RISE_M: f32 = 120.0;
const CLIMB_GRADE: f32 = 0.03;
const DIP_M: f32 = 30.0;

/// A road's climbs, in the order it goes: the points of its line where
/// each starts and reaches its top.
pub fn climbs(route: &Route) -> Vec<(usize, usize)> {
    let n = route.line.len();
    let step = route.step().max(0.5);
    let height = |k: usize| route.line[k][2];
    let mut out = Vec::new();
    let (mut low, mut top) = (0, 0);
    for k in 1..n {
        if top == low && height(k) < height(low) {
            // Still going down to where it starts.
            (low, top) = (k, k);
            continue;
        }
        if height(k) > height(top) {
            top = k;
        }
        if height(top) - height(k) > DIP_M || k == n - 1 {
            let length = (top - low) as f32 * step;
            let rise = height(top) - height(low);
            if length >= CLIMB_M && rise >= CLIMB_RISE_M && rise / length >= CLIMB_GRADE {
                out.push((low, top));
            }
            (low, top) = (k, k);
        }
    }
    out
}

/// A route's climbs, metres along its road, as rides of it say them to
/// the server, which times them (`rustine_net::activity::Climb`).
pub fn climb_spans(route: &Route) -> Vec<rustine_net::activity::Climb> {
    let step = route.step().max(0.5);
    climbs(route)
        .into_iter()
        .map(|(low, top)| rustine_net::activity::Climb {
            from_m: (low as f32 * step).round() as u32,
            to_m: ((top as f32 * step).round() as u32).min(route.length.floor() as u32),
        })
        .collect()
}

/// The milestones of a road's climbs: one a kilometre before the top, on
/// the right, saying how far the summit is (and the col's name, when a
/// pass's sign stands at it), how steep the next kilometre is and how
/// high this one stands.
fn milestones(
    route: &Route,
    line: &Line,
    clear: &dyn Fn(Vec2) -> bool,
    placed: &mut Placed,
) -> usize {
    let step = route.step().max(0.5);
    let per_km = (1000.0 / step).round().max(1.0) as usize;
    let height = |k: usize| route.line[k][2];
    let mut signs = 0;
    for (low, top) in climbs(route) {
        let summit = Vec2::new(route.line[top][0], route.line[top][1]);
        let name = route
            .pois
            .iter()
            .filter(|poi| poi.kind == PoiKind::Col)
            .find(|poi| Vec2::new(poi.x, poi.z).distance(summit) < 300.0)
            .and_then(|poi| poi.name.clone());
        let mut km = 1;
        while top >= low + km * per_km {
            let k = top - km * per_km;
            let next = (k + per_km).min(top);
            let grade = (height(next) - height(k)) / ((next - k).max(1) as f32 * step);
            let summit = tr!("hud.milestone_summit", km = km);
            let facts = tr!(
                "hud.milestone_facts",
                pct = number(f64::from(grade * 100.0), 1),
                m = (route.base + height(k)).round() as i32
            );
            let h = crate::route::heading(route, k);
            let p = Vec2::new(route.line[k][0], route.line[k][1]);
            let sign = Sign {
                at: p + Vec2::new(-h.y, h.x) * (route.half_width_at(k) + 2.0),
                half: 0.4,
                keep_off: 1,
                shifts: &[0.0, 3.0, -3.0, 6.0, -6.0, 10.0, -10.0],
                draw: &|m, foot, turn| {
                    heritage::milestone(
                        m,
                        foot,
                        turn,
                        name.as_deref(),
                        summit.clone(),
                        facts.clone(),
                    )
                },
            };
            if road_sign(route, line, clear, &sign, placed) {
                signs += 1;
            }
            km += 1;
        }
    }
    signs
}

/// A bend tighter than this, metres of radius, in the mountains, has its
/// balises.
const BEND_RADIUS_M: f32 = 45.0;
/// ... when the road turns at least so much in it, radians.
const BEND_TURN: f32 = 1.0;
/// ... and the ground beyond its outside, 20 m off its edge, lies at least
/// so much lower, metres: the ravine's side.
const BEND_DROP_M: f32 = 4.0;
/// How far apart its balises stand along it, metres.
const BALISE_EVERY_M: f32 = 9.0;

/// Whether the ground beyond the outside of a bend falls away at the
/// line's point `k`: the ravine's side.
fn falls_away(route: &Route, k: usize, right: bool) -> bool {
    let h = crate::route::heading(route, k);
    let outside = if right { -h.perp() } else { h.perp() };
    let p = Vec2::new(route.line[k][0], route.line[k][1]);
    let (road, edge) = (route.line[k][2], route.half_width_at(k));
    let ground = |beyond: f32| {
        let q = p + outside * (edge + beyond);
        route.grid.height(q.x, q.y)
    };
    // Not a wall beside it, and still falling far from it: a slope, not a
    // bank down to a river.
    let (near, mid, far) = (ground(4.0), ground(12.0), ground(20.0));
    near < road + 1.0 && far < road - BEND_DROP_M && far < mid - 1.0
}

/// The tight bends of a mountain road whose outside is somewhere the
/// ravine's side: for each, its first and last points of the line, and
/// whether the road turns right in it.
fn ravine_bends(route: &Route) -> Vec<(usize, usize, bool)> {
    let n = route.line.len();
    if n < 8 {
        return Vec::new();
    }
    let step = route.step().max(0.5);
    let w = ((12.0 / step).round() as usize).max(1);
    let index = |k: isize| {
        if route.closed {
            k.rem_euclid(n as isize) as usize
        } else {
            k.clamp(0, n as isize - 1) as usize
        }
    };
    let heading = |k: isize| crate::route::heading(route, index(k));
    // How much the road turns from one point to the next, right positive
    // (a heading's perp is its right, as the milestones have it).
    let turn = |k: isize| {
        let (a, b) = (heading(k), heading(k + 1));
        a.perp_dot(b).atan2(a.dot(b))
    };
    let tight = |k: usize| {
        let k = k as isize;
        let over: f32 = (k - w as isize..k + w as isize).map(turn).sum();
        (over.abs() * BEND_RADIUS_M > 2.0 * w as f32 * step).then_some(over > 0.0)
    };
    let mut bends = Vec::new();
    let mut k = 0;
    while k < n {
        let Some(right) = tight(k) else {
            k += 1;
            continue;
        };
        let first = k;
        while k + 1 < n && tight(k + 1) == Some(right) {
            k += 1;
        }
        let last = k;
        k += 1;
        let turned: f32 = (first as isize - w as isize..last as isize + w as isize)
            .map(turn)
            .sum();
        if turned.abs() < BEND_TURN
            || (first..=last).any(|j| route.on_bridge(j) || route.in_tunnel(j))
        {
            continue;
        }
        // Somewhere in it, its outside falls away.
        if (first..=last).any(|j| falls_away(route, j, right)) {
            bends.push((first, last, right));
        }
    }
    bends
}

/// Along the outside of each tight bend over a ravine, its balises (France's
/// J4): a white chevron on blue pointing the way the road turns, facing
/// whoever comes along the route.
fn bend_balises(
    route: &Route,
    clear: &dyn Fn(Vec2) -> bool,
    bends: &[(usize, usize, bool)],
    placed: &mut Placed,
) -> usize {
    let step = route.step().max(0.5);
    let every = ((BALISE_EVERY_M / step).round() as usize).max(1);
    let mut count = 0;
    for &(first, last, right) in bends {
        let points = ((last - first) / every + 1).max(3);
        // Spread over the bend, where its outside falls away; two at least.
        let spots: Vec<(Vec2, Vec2)> = (0..points)
            .map(|j| first + (last - first) * j / (points - 1))
            .filter(|&k| falls_away(route, k, right))
            .filter_map(|k| {
                let h = crate::route::heading(route, k);
                let outside = if right { -h.perp() } else { h.perp() };
                let beside = route.beside(k);
                let taken = [
                    beside.edge + route.shoulder_at(k),
                    beside.walk.1,
                    beside.park.map_or(0.0, |park| park.1),
                ]
                .into_iter()
                .fold(0.0, f32::max);
                let spot = Vec2::new(route.line[k][0], route.line[k][1]) + outside * (taken + 1.0);
                clear(spot).then_some((spot, h))
            })
            .collect();
        if spots.len() < 2 {
            continue;
        }
        for (spot, h) in spots {
            if placed
                .signs
                .iter()
                .any(|(other, room)| other.distance(spot) < room + 0.5)
            {
                continue;
            }
            placed.signs.push((spot, 0.3));
            let foot = Vec3::new(spot.x, route.grid.height(spot.x, spot.y), spot.y);
            heritage::bend_balise(&mut placed.still, foot, facing(h), right);
            count += 1;
        }
    }
    count
}

/// Where the points of interest of a route go, and what they look like.
pub fn place(route: &Route) -> Placed {
    let mut placed = Placed::default();
    let climbing = !climbs(route).is_empty();
    let bends = ravine_bends(route);
    if route.pois.is_empty() && route.bridges.is_empty() && !climbing && bends.is_empty() {
        return placed;
    }
    let (line, ways) = (Line::of(route), Ways::of(route));
    let houses = Houses::of(&route.buildings);
    // Nothing of a way, a house or the water there.
    let aside = |p: Vec2| {
        !ways.within(p.x, p.y, |way| {
            (way.kind != Way::STREAM).then_some(way.width / 2.0 + 0.7)
        }) && !houses.within(p.x, p.y, 0.8)
            && cover_at(route, p) != Some(Cover::Water)
    };
    let clear = |p: Vec2| {
        let off_road = line.off(p.x, p.y).is_none_or(|(d, k, _)| {
            let beside = route.beside(k);
            let taken = [
                beside.edge + route.shoulder_at(k),
                beside.walk.1,
                beside.park.map_or(0.0, |park| park.1),
            ]
            .into_iter()
            .fold(0.0, f32::max);
            d > taken + 0.8
        });
        // Nor in a stream: one that runs along the road, or its bank.
        let in_a_stream = ways.within(p.x, p.y, |way| {
            (way.kind == Way::STREAM).then_some(way.width / 2.0 + 0.4)
        });
        off_road && aside(p) && !in_a_stream
    };
    // Where a sign may stand: clear, in front of the fences and walls (as
    // seen from the road's edge), no trunk on it nor between it and the
    // road.
    let around = Around::of(route);
    let in_front = |p: Vec2| {
        line.off(p.x, p.y).is_none_or(|(_, k, away)| {
            let road = Vec2::new(route.line[k][0], route.line[k][1])
                + Vec2::from(away) * route.half_width_at(k);
            !around.walled(road, p)
        })
    };
    let sign_clear = |p: Vec2| {
        clear(p)
            && in_front(p)
            && !around.trunk(p, p, TRUNK_OFF_M)
            && line.off(p.x, p.y).is_none_or(|(_, k, _)| {
                let road = Vec2::new(route.line[k][0], route.line[k][1]);
                !around.trunk(p, p.lerp(road, 0.8), SIGHT_OFF_M)
            })
    };
    // Clear there and all around, `room` metres.
    let free = |p: Vec2, room: f32| {
        clear(p)
            && (room < 0.3
                || (0..8).all(|n| {
                    let a = n as f32 / 8.0 * std::f32::consts::TAU;
                    clear(p + Vec2::new(a.cos(), a.sin()) * room)
                }))
    };
    placed.counts[0] += bridge_signs(route, &line, &sign_clear, &mut placed);
    placed.counts[0] += milestones(route, &line, &sign_clear, &mut placed);
    placed.counts[0] += bend_balises(route, &sign_clear, &bends, &mut placed);
    for poi in &route.pois {
        let p = Vec2::new(poi.x, poi.z);
        let k = (poi.x.to_bits() ^ poi.z.to_bits().rotate_left(7)) >> 3;
        if poi.kind == PoiKind::Townhall {
            // Its flags over its door, on the wall that faces the road.
            if let Some(front) = front_of(route, &line, p) {
                let middle = (front.a + front.b) / 2.0;
                let door = Vec3::new(
                    middle.x,
                    route.grid.height(middle.x, middle.y) + 3.3,
                    middle.y,
                ) + Vec3::new(front.out.x, 0.0, front.out.y) * 0.05;
                let reach = (front.d - route.half_width_at(front.k) - 0.4).min(1.6);
                if reach > 0.4 {
                    let along = (front.b - front.a).normalize_or(Vec2::X);
                    heritage::flags(
                        &mut placed.still,
                        door,
                        Vec3::new(front.out.x, 0.0, front.out.y),
                        Vec3::new(along.x, 0.0, along.y),
                        reach,
                    );
                    placed.counts[1] += 1;
                }
            }
            continue;
        }
        // What only says what lives around it.
        if poi.kind == PoiKind::Stables {
            continue;
        }
        if poi.indoors() {
            if let Some(front) = front_of(route, &line, p) {
                shop_front(route, poi, &front, &mut placed);
                placed.counts[1] += 1;
            }
            continue;
        }
        if poi.by_the_road() {
            if poi_sign(route, &line, &sign_clear, poi, &mut placed) {
                placed.counts[0] += 1;
            }
            continue;
        }
        // A street's plate goes on the house at its corner, where one
        // stands there.
        if poi.kind == PoiKind::Street {
            let name = poi.name.as_deref().unwrap_or_default();
            if let Some((middle, turn)) = on_the_corner(route, &line, p, name) {
                let words = heritage::street_plate_on_wall(&mut placed.still, middle, turn, name);
                placed.letterings.extend(words);
                placed.counts[0] += 1;
                continue;
            }
        }
        // Where it stands, a step aside if the data put it on a way (a few
        // steps for what takes room). A hydrant near the road stands on
        // the grass just beyond its pavement or its verge, in front of the
        // gardens.
        let room = room_of(poi.kind);
        let by_the_road = (poi.kind == PoiKind::Hydrant)
            .then(|| line.off(p.x, p.y))
            .flatten()
            .filter(|(d, ..)| *d < HYDRANT_SNAP_M)
            .and_then(|(_, k, away)| {
                let beside = route.beside(k);
                let taken = [
                    beside.edge + route.shoulder_at(k),
                    beside.walk.1,
                    beside.park.map_or(0.0, |park| park.1),
                ]
                .into_iter()
                .fold(0.0, f32::max);
                let (away, point) = (
                    Vec2::from(away),
                    Vec2::new(route.line[k][0], route.line[k][1]),
                );
                let shifts = [0.0f32, 2.0, -2.0, 4.0, -4.0, 7.0, -7.0];
                // On the grass beyond, else on the pavement against what
                // stands at its back.
                let grass = shifts
                    .iter()
                    .map(|shift| point + away * (taken + 1.2) + away.perp() * *shift)
                    .find(|q| free(*q, room) && in_front(*q));
                let pavement = (beside.walk.1 > beside.walk.0 + 0.6)
                    .then(|| {
                        shifts
                            .iter()
                            .map(|shift| {
                                point + away * (beside.walk.1 - 0.3) + away.perp() * *shift
                            })
                            .find(|q| aside(*q) && in_front(*q))
                    })
                    .flatten();
                grass.or(pavement)
            });
        // Near the road with no room beside it: left out, rather than in
        // a garden.
        let near_the_road = line.off(p.x, p.y).is_some_and(|(d, ..)| d < HYDRANT_SNAP_M);
        if poi.kind == PoiKind::Hydrant && by_the_road.is_none() && (near_the_road || !in_front(p))
        {
            continue;
        }
        let spots: Vec<Vec2> = by_the_road
            .into_iter()
            .chain(std::iter::once(p))
            .chain((1..=3 + room.ceil() as i32 * 2).flat_map(|r| {
                (0..8).map(move |n| {
                    let a = n as f32 / 8.0 * std::f32::consts::TAU;
                    p + Vec2::new(a.cos(), a.sin()) * r as f32
                })
            }))
            .filter(|q| {
                by_the_road == Some(*q)
                    || free(*q, room) && (poi.kind != PoiKind::Hydrant || in_front(*q))
            })
            .collect();
        // What takes room stands clear of the trees too, where it can: a
        // trunk went through a wash house's roof.
        let clear_of_trees = |q: &&Vec2| {
            room < 1.0
                || !route.trees.iter().any(|tree| {
                    let reach = room + if tree.3 == Tree::HEDGE { 1.5 } else { 0.7 };
                    (tree.0 - q.x).abs() < reach
                        && (tree.1 - q.y).abs() < reach
                        && Vec2::new(tree.0, tree.1).distance(**q) < reach
                })
        };
        let Some(&spot) = spots.iter().find(clear_of_trees).or(spots.first()) else {
            continue;
        };
        // Facing the road when it is near; else as the dice say.
        let turn = match line.off(spot.x, spot.y) {
            Some((d, _, away)) if d < 40.0 => facing(-Vec2::from(away)),
            _ => dice(k, 13) * 2.0 * PI,
        };
        let at = Vec3::new(spot.x, route.grid.height(spot.x, spot.y), spot.y);
        match poi.kind {
            PoiKind::Bench => bench(&mut placed.still, at, turn, k),
            PoiKind::Picnic => picnic_table(&mut placed.still, at, turn + PI / 2.0, k),
            PoiKind::Water => fountain(&mut placed.still, at, turn),
            // Their front is +z, a bench's -z: turned about to face the road.
            PoiKind::Calvary => heritage::calvary(&mut placed.still, at, turn + PI, k),
            PoiKind::Statue => heritage::statue(&mut placed.still, at, turn + PI, k),
            PoiKind::Lavoir => heritage::lavoir(&mut placed.still, at, turn + PI, k),
            PoiKind::Memorial => heritage::memorial(&mut placed.still, at, turn + PI, k),
            PoiKind::Transformer => heritage::transformer(&mut placed.still, at, turn + PI, k),
            PoiKind::Hydrant => heritage::hydrant(&mut placed.still, at, turn + PI),
            PoiKind::PostBox => heritage::post_box(&mut placed.still, at, turn + PI),
            PoiKind::Troglodyte => heritage::troglodyte(&mut placed.still, at, turn + PI, k),
            PoiKind::Street => {
                let name = poi.name.as_deref().unwrap_or_default();
                let words = heritage::street_plate(&mut placed.still, at, turn + PI, name);
                placed.letterings.extend(words);
            }
            PoiKind::BusStop => {
                let words = heritage::bus_stop(
                    &mut placed.still,
                    at,
                    turn + PI,
                    poi.name.as_deref(),
                    poi.number == Some(1),
                );
                placed.letterings.extend(words);
            }
            _ => continue,
        }
        placed.counts[0] += 1;
    }
    placed.counts[2] = placed.terraces.len();
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn village() -> Route {
        Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap()
    }

    #[test]
    fn the_village_has_its_bench_its_shop_fronts_and_their_names() {
        let route = village();
        let placed = place(&route);
        // The bench, the picnic table and the fountain; the calvary, the
        // statue, the wash house, the war memorial and the transformer's
        // tower; the pass's sign, the kilometre marker and the cycle
        // route's sign.
        // And the ravine's bridge, its sign before it; the village's sign
        // where the road comes into it, barred where it leaves; its bus
        // stop, its fire hydrant (on the pavement, in front of a garden's
        // wall) and its post box; the river's name before the bridge, the
        // side street's on its plate; the regional park's sign where the
        // road comes into it; the house dug into the hillside.
        assert_eq!(placed.counts[0], 21);
        // The café, the bakery, the hairdresser and the restaurant face
        // the street, and the town hall has its flags.
        assert_eq!(placed.counts[1], 5);
        let fronts: Vec<&Lettering> = placed
            .letterings
            .iter()
            .filter(|l| l.ink == CREAM)
            .collect();
        let mut names: Vec<&str> = fronts.iter().map(|l| l.text.as_str()).collect();
        names.sort();
        assert_eq!(
            names,
            ["Auberge du Pont", "Boulangerie Martin", "Café de la Place"]
        );
        // A board faces the street: its text is turned towards the road.
        let line = Line::of(&route);
        for lettering in fronts {
            let (d, _, away) = line.off(lettering.at.x, lettering.at.z).unwrap();
            let looks = Quat::from_rotation_y(lettering.turn) * Vec3::Z;
            assert!(
                Vec2::new(looks.x, looks.z).dot(-Vec2::from(away)) > 0.6,
                "{lettering:?}"
            );
            assert!(d < FRONT_M);
        }
    }

    #[test]
    fn a_wash_house_steps_aside_of_a_tree() {
        let mut route = village();
        let poi = route
            .pois
            .iter()
            .find(|poi| poi.kind == PoiKind::Lavoir)
            .expect("the village has one")
            .clone();
        route.pois = vec![poi.clone()];
        // Where its basin is drawn.
        let stands = |route: &Route| {
            let water = rgb(0x4f6f78);
            let of: Vec<Vec3> = place(route)
                .still
                .faces()
                .filter(|(_, color)| *color == water)
                .flat_map(|(corners, _)| corners)
                .collect();
            assert!(!of.is_empty());
            let middle = of.iter().sum::<Vec3>() / of.len() as f32;
            Vec2::new(middle.x, middle.z)
        };
        route.trees.clear();
        let there = stands(&route);
        route.trees = vec![Tree(there.x + 1.0, there.y, 12.0, Tree::BROADLEAF)];
        route.species.clear();
        let aside = stands(&route);
        let tree = there + Vec2::X;
        assert!(
            aside.distance(tree) > room_of(PoiKind::Lavoir) + 0.4,
            "{aside}"
        );
        assert!(aside.distance(there) < 12.0);
    }

    #[test]
    fn a_col_has_its_milestones_a_kilometre_apart_and_a_village_none() {
        assert!(climbs(&village()).is_empty());
        let route = Route::parse(&rustine_world::listenbourg::col_du_lurenberg()).unwrap();
        let found = climbs(&route);
        assert_eq!(found.len(), 1, "{found:?}");
        let (low, top) = found[0];
        let length = (top - low) as f32 * route.step();
        assert!(length > 24_000.0, "{length}");
        // As a ride says it, a climb the route can have.
        let spans = climb_spans(&route);
        assert_eq!(spans.len(), 1);
        assert!(spans[0].fits(route.length.floor() as u32));
        assert!(spans[0].to_m - spans[0].from_m > 24_000);
        let placed = place(&route);
        let said: Vec<&str> = placed
            .letterings
            .iter()
            .map(|l| l.text.as_str())
            .filter(|text| text.starts_with("Sommet à"))
            .collect();
        assert!(said.len() >= 20, "{said:?}");
        assert!(said.contains(&"Sommet à 1 km") && said.contains(&"Sommet à 20 km"));
        // A steady 5 %, but in the village at its foot; and the height of
        // each.
        let facts: Vec<&str> = placed
            .letterings
            .iter()
            .map(|l| l.text.as_str())
            .filter(|text| text.ends_with(" m") && text.contains(" % · "))
            .collect();
        assert_eq!(facts.len(), said.len());
        assert!(facts.contains(&"5,0 % · 1566 m"), "{facts:?}");
        let steady = facts.iter().filter(|f| f.starts_with("5,0 %")).count();
        assert!(steady + 1 >= said.len(), "{facts:?}");
        // Each stands alone: the road's kilometre markers, a kilometre
        // apart too, found their own room.
        let markers = placed.letterings.iter().filter(|l| l.text == "L 7").count();
        assert!(markers >= 20, "{markers}");
    }

    #[test]
    fn a_shop_front_has_its_window_its_door_and_its_trade() {
        // The café, the bakery, the hairdresser and the restaurant: a
        // window and a door each, in their frames; the bakery's loaves,
        // the hairdresser's mirror, the café's and the restaurant's
        // curtains and slates.
        let route = village();
        let placed = place(&route);
        let count = |color: u32| {
            placed
                .still
                .faces()
                .filter(|(_, c)| {
                    (c[0] - rgb(color)[0]).abs() < 1e-4 && (c[2] - rgb(color)[2]).abs() < 1e-4
                })
                .count()
        };
        assert!(count(0x3a4652) >= 4 * 2, "{}", count(0x3a4652));
        assert!(count(0xc7d3d9) >= 2, "the hairdresser's mirror");
        assert!(count(0x2b3a32) >= 2 * 2, "the slates");
        let loaves = [0xc98a3a, 0xb06f2a, 0xd9a25a]
            .map(count)
            .iter()
            .sum::<usize>();
        assert!(loaves > 12, "{loaves}");
    }

    /// A road along +x that turns about to the left round a hairpin 15 m
    /// across, on ground that falls away beyond `x = 5` (`drop` metres a
    /// metre).
    fn hairpin(drop: f32) -> Route {
        use base64::Engine;
        let mut line = Vec::new();
        for k in 0..50 {
            line.push([-200.0 + k as f32 * 4.0, 0.0, 0.0]);
        }
        for k in 0..=12 {
            let t = k as f32 / 12.0 * PI;
            line.push([15.0 * t.sin(), -15.0 + 15.0 * t.cos(), 0.0]);
        }
        for k in 1..50 {
            line.push([-k as f32 * 4.0, -30.0, 0.0]);
        }
        let (nx, nz, cell) = (80usize, 40usize, 5.0f32);
        let mut heights = Vec::new();
        for _ in 0..=nz {
            for i in 0..=nx {
                let x = -250.0 + i as f32 * cell;
                let h = -(x - 5.0).max(0.0) * drop;
                heights.extend(((h * 10.0) as i16).to_le_bytes());
            }
        }
        let b64 = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let json = serde_json::json!({
            "format": 1, "name": "Lacet", "closed": false, "length": 520.0, "base": 300.0,
            "line": line,
            "grid": {
                "x0": -250.0, "z0": -100.0, "cell": cell, "nx": nx, "nz": nz,
                "heights": b64(&heights), "cover": b64(&vec![0u8; nx * nz]),
                "detail": b64(&vec![0u8; nx * nz]),
            },
            "buildings": [], "trees": [], "roads": [], "landmarks": [], "wires": [],
        });
        Route::parse(&json.to_string()).unwrap()
    }

    #[test]
    fn a_tight_bend_over_a_ravine_has_its_balises_and_a_village_none() {
        assert!(ravine_bends(&village()).is_empty());
        // On level ground, a hairpin has none.
        let level = hairpin(0.0);
        assert!(ravine_bends(&level).is_empty());
        assert_eq!(place(&level).counts[0], 0);
        // Over a ravine, some along its outside where the ground falls
        // away, off the road, none on the inside.
        let ravine = hairpin(0.6);
        let bends = ravine_bends(&ravine);
        assert_eq!(bends.len(), 1);
        assert!(!bends[0].2, "it turns left");
        let placed = place(&ravine);
        assert!(placed.counts[0] >= 2, "{}", placed.counts[0]);
        let line = Line::of(&ravine);
        for (spot, _) in &placed.signs {
            assert!(spot.x > 5.0, "{spot}");
            assert!(Vec2::new(spot.x, spot.y).distance(Vec2::new(0.0, -15.0)) > 15.0);
            let (d, k, _) = line.off(spot.x, spot.y).unwrap();
            assert!(d > ravine.half_width_at(k) + 0.8, "{d}");
        }
    }

    #[test]
    fn a_street_plate_goes_on_the_house_at_its_corner() {
        let plate = |route: &Route| {
            place(route)
                .letterings
                .into_iter()
                .find(|l| l.text == "Rue de l'Église")
                .unwrap()
        };
        // No house at the side street's corner: its plate on a post.
        let mut route = village();
        let posted = plate(&route);
        // A house at its corner, its wall along the street: the plate on
        // that wall, near the road, as high as such plates are, its words
        // out of the wall.
        route.buildings.push(rustine_world::Building(
            Building::HOUSE,
            7.0,
            vec![[-36.0, -5.5], [-28.0, -5.5], [-28.0, -14.0], [-36.0, -14.0]],
            Default::default(),
        ));
        let walled = plate(&route);
        assert_ne!(posted.at, walled.at);
        assert!((walled.at.x + 36.0).abs() < 0.1, "{:?}", walled.at);
        assert!((-8.0..-5.5).contains(&walled.at.z), "{:?}", walled.at);
        let above = walled.at.y - route.grid.height(walled.at.x, walled.at.z);
        assert!((1.9..3.0).contains(&above), "{above}");
        let face = Quat::from_rotation_y(walled.turn) * Vec3::Z;
        assert!(face.x < -0.99, "{face}");
    }

    #[test]
    fn a_sign_never_stands_behind_a_fence_nor_just_behind_a_tree() {
        let text = include_str!("../../../scripts/tests/village.route.json");
        let route = village();
        let stop = ["BUS", "Mairie", "Rue de l'Église"];
        let marker = |placed: &Placed| {
            placed
                .letterings
                .iter()
                .find(|l| l.text == "D 914")
                .map(|l| Vec2::new(l.at.x, l.at.z))
        };
        let first = marker(&place(&route)).expect("the marker");
        // A tree where the marker stood: it goes a little along the road.
        let mut file: serde_json::Value = serde_json::from_str(text).unwrap();
        file["trees"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!([first.x, first.y, 12.0, 0]));
        let moved = marker(&place(&Route::parse(&file.to_string()).unwrap())).expect("moved");
        assert!(
            moved.distance(first) > TRUNK_OFF_M,
            "{moved} by the tree at {first}"
        );
        // A fence along each side, just beyond what lies beside the road:
        // no sign stands behind it.
        let n = route.line.len();
        let fence = |side: f32| -> Vec<[f32; 2]> {
            (0..n)
                .map(|k| {
                    let (a, b) = (
                        route.line[k.saturating_sub(1)],
                        route.line[(k + 1).min(n - 1)],
                    );
                    let ahead = Vec2::new(b[0] - a[0], b[1] - a[1]).normalize_or(Vec2::X);
                    let beside = route.beside(k);
                    let taken = (beside.edge + route.shoulder_at(k))
                        .max(beside.walk.1)
                        .max(beside.park.map_or(0.0, |p| p.1));
                    let p = Vec2::new(route.line[k][0], route.line[k][1])
                        + ahead.perp() * side * (taken + 0.5);
                    [p.x, p.y]
                })
                .collect()
        };
        file["fences"] = serde_json::json!([{ "points": fence(1.0) }, { "points": fence(-1.0) }]);
        let fenced = place(&Route::parse(&file.to_string()).unwrap());
        let signs: Vec<&str> = fenced
            .letterings
            .iter()
            .filter(|l| l.ink != CREAM && !stop.contains(&l.text.as_str()))
            .map(|l| l.text.as_str())
            .collect();
        assert!(signs.is_empty(), "{signs:?}");
    }

    #[test]
    fn the_signs_by_the_road_say_their_words_to_whoever_comes() {
        let route = village();
        let placed = place(&route);
        // The bus stop's board says so, and the stop's name, to the road;
        // so does the side street's plate.
        let stop = ["BUS", "Mairie", "Rue de l'Église"];
        assert_eq!(
            placed
                .letterings
                .iter()
                .filter(|l| stop.contains(&l.text.as_str()))
                .count(),
            3
        );
        let signs = || {
            placed
                .letterings
                .iter()
                .filter(|l| l.ink != CREAM && !stop.contains(&l.text.as_str()))
        };
        let mut said: Vec<&str> = signs().map(|l| l.text.as_str()).collect();
        said.sort();
        assert_eq!(
            said,
            [
                "3",
                "52 m de long · 9 m de haut",
                "Altitude 48 m",
                "Col des Essais",
                "D 914",
                "Le Ru",
                "Parc naturel régional",
                "Pont du Ru",
                "V16",
                "VILLENEUVE-LES-ESSAIS",
                "VILLENEUVE-LES-ESSAIS",
                "des Monts du Ru",
            ]
        );
        // Turned to the rider who rides east, and beyond the road's strips.
        let line = Line::of(&route);
        for lettering in signs() {
            let looks = Quat::from_rotation_y(lettering.turn) * Vec3::Z;
            assert!(looks.x < -0.6, "{lettering:?} looks {looks}");
            let (d, k, _) = line.off(lettering.at.x, lettering.at.z).unwrap();
            assert!(
                d > route
                    .beside(k)
                    .walk
                    .1
                    .max(route.half_width_at(k) + route.shoulder_at(k)),
                "{lettering:?}"
            );
        }
    }

    #[test]
    fn nothing_stands_on_the_road() {
        let route = village();
        let placed = place(&route);
        let line = Line::of(&route);
        for corner in placed.still.corners() {
            if let Some((d, k, _)) = line.off(corner.x, corner.z) {
                assert!(d > route.half_width_at(k), "{corner} on the road");
            }
        }
    }
}
