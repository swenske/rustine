//! What says how many laps the rider has done: over the road a few
//! metres after the start of a loop, a gantry (two posts beyond what lies
//! beside the road, on the pavement's edge in a street where houses stand
//! behind it) carrying a panel of orange lights that writes them in
//! large letters, by night as by day, under a banner in Rustine's
//! colours, lit from inside once it is dark; at the velodrome, a
//! scoreboard at the edge of its infield with the same lights and banner,
//! and a second panel under the laps, the lap going on timed
//! (`big_screen::chrono_text`). A game shell lights the lights `dots` and
//! `chrono_dots` say, writes the banner and lights its box
//! (`banner_box`).

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Cover, Houses, Line, Rails, Route, Way, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::life::{cover_at, facing, heading_at, right_of};
use crate::tr;
use crate::velodrome::RADIUS_M;

/// How far after the start of a loop the gantry stands at the soonest,
/// and how much further it may be, metres, where there is no room.
const AFTER_M: f32 = 25.0;
const FURTHER_M: f32 = 200.0;
/// Its posts' room: how far from the strips beside the road they stand,
/// and how much free ground each needs around it.
const BACK_M: f32 = 0.9;
const ROOM_M: f32 = 1.2;
/// On a street's pavement, how far from the kerb a post stands.
const ON_KERB_M: f32 = 0.35;
/// How high the beam is over the road, metres: the panel under it leaves
/// room for a lorry.
const BEAM_M: f32 = 6.0;
/// The panel: how high it is, and how wide at most.
const PANEL_HIGH_M: f32 = 1.35;
const PANEL_WIDE_M: f32 = 6.0;
/// The banner over the beam: how high it is.
const BANNER_M: f32 = 1.0;
/// The velodrome's scoreboard: its panels (as many lights as a gantry's,
/// smaller), how high the middle of the lower one, the lap's time,
/// stands, the gap to the laps' over it, and its banner.
const BOARD_WIDE_M: f32 = 4.0;
const BOARD_HIGH_M: f32 = 0.75;
const BOARD_AT_M: f32 = 1.45;
const BOARD_GAP_M: f32 = 0.2;
/// How far before the bend at the end of the home straight it stands.
const BOARD_BEFORE_BEND_M: f32 = 3.0;
const BOARD_BANNER_M: f32 = 0.5;
/// How many lights the panel has across at least, and up (seven for a
/// letter, one above and one under).
const COLUMNS: usize = 48;
const ROWS: usize = 9;

/// A panel of lights of a board: the laps done, or (the velodrome's
/// scoreboard only) the lap going on timed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Laps,
    Chrono,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// Over the road: its posts so far to the left and to the right of
    /// the road's middle, the ground at each so far above the road (below
    /// it, negative).
    Gantry {
        left: f32,
        right: f32,
        left_foot: f32,
        right_foot: f32,
    },
    /// The velodrome's lap counter, at the edge of its infield.
    Scoreboard,
}

/// Where a board stands (for a gantry, the middle of the road under it),
/// which way its face looks (the angle a model whose face looks to +z is
/// turned by), and what kind it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LapBoard {
    pub foot: Vec3,
    pub turn: f32,
    pub kind: Kind,
}

/// The laps a rider has done, `ridden` metres into a loop `length` long:
/// none until the first is over.
pub fn laps_done(ridden: f64, length: f32) -> u32 {
    (ridden.max(0.0) / f64::from(length.max(1.0))) as u32
}

/// What the board says: the laps done.
pub fn words(laps: u32) -> String {
    tr!("hud.lap_board", n = laps)
}

/// What the banner over the panel says.
pub const BANNER: &str = "RUSTINE";
/// The banner's orange, Rustine's.
pub const BANNER_ORANGE: u32 = 0xe76f51;

/// The lights of a letter, seven rows of five, from the top: capitals,
/// figures and a few marks; a letter not known is left dark (`plain`
/// makes accented letters capitals it knows).
pub(crate) fn glyph(c: char) -> [&'static str; 7] {
    match c {
        '.' => [
            ".....", ".....", ".....", ".....", ".....", ".##..", ".##..",
        ],
        ',' => [
            ".....", ".....", ".....", ".....", ".##..", "..#..", ".#...",
        ],
        ':' => [
            ".....", ".##..", ".##..", ".....", ".##..", ".##..", ".....",
        ],
        '-' => [
            ".....", ".....", ".....", "#####", ".....", ".....", ".....",
        ],
        '\'' => [
            "..#..", "..#..", ".#...", ".....", ".....", ".....", ".....",
        ],
        '/' => [
            ".....", "....#", "...#.", "..#..", ".#...", "#....", ".....",
        ],
        '(' => [
            "...#.", "..#..", ".#...", ".#...", ".#...", "..#..", "...#.",
        ],
        ')' => [
            ".#...", "..#..", "...#.", "...#.", "...#.", "..#..", ".#...",
        ],
        '!' => [
            "..#..", "..#..", "..#..", "..#..", "..#..", ".....", "..#..",
        ],
        '?' => [
            ".###.", "#...#", "....#", "...#.", "..#..", ".....", "..#..",
        ],
        '+' => [
            ".....", "..#..", "..#..", "#####", "..#..", "..#..", ".....",
        ],
        '%' => [
            "##...", "##..#", "...#.", "..#..", ".#...", "#..##", "...##",
        ],
        '\u{b7}' => [
            ".....", ".....", ".....", "..#..", ".....", ".....", ".....",
        ],
        '0' => [
            ".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###.",
        ],
        '1' => [
            "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.",
        ],
        '2' => [
            ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####",
        ],
        '3' => [
            "####.", "....#", "....#", ".###.", "....#", "....#", "####.",
        ],
        '4' => [
            "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.",
        ],
        '5' => [
            "#####", "#....", "####.", "....#", "....#", "#...#", ".###.",
        ],
        '6' => [
            "..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###.",
        ],
        '7' => [
            "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#...",
        ],
        '8' => [
            ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.",
        ],
        '9' => [
            ".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##..",
        ],
        'A' => [
            ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
        'B' => [
            "####.", "#...#", "#...#", "####.", "#...#", "#...#", "####.",
        ],
        'C' => [
            ".###.", "#...#", "#....", "#....", "#....", "#...#", ".###.",
        ],
        'D' => [
            "####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####.",
        ],
        'E' => [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
        'F' => [
            "#####", "#....", "#....", "####.", "#....", "#....", "#....",
        ],
        'G' => [
            ".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####",
        ],
        'H' => [
            "#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
        'I' => [
            ".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###.",
        ],
        'J' => [
            "..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##..",
        ],
        'K' => [
            "#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#",
        ],
        'L' => [
            "#....", "#....", "#....", "#....", "#....", "#....", "#####",
        ],
        'M' => [
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
        ],
        'N' => [
            "#...#", "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#",
        ],
        'O' => [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
        'P' => [
            "####.", "#...#", "#...#", "####.", "#....", "#....", "#....",
        ],
        'Q' => [
            ".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#",
        ],
        'R' => [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
        ],
        'S' => [
            ".####", "#....", "#....", ".###.", "....#", "....#", "####.",
        ],
        'T' => [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..",
        ],
        'U' => [
            "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
        'V' => [
            "#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#..",
        ],
        'W' => [
            "#...#", "#...#", "#...#", "#.#.#", "#.#.#", "#.#.#", ".#.#.",
        ],
        'X' => [
            "#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#",
        ],
        'Y' => [
            "#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#..",
        ],
        'Z' => [
            "#####", "....#", "...#.", "..#..", ".#...", "#....", "#####",
        ],
        _ => ["....."; 7],
    }
}

/// Which lights of a panel `COLUMNS` (or more) across and `ROWS` up are
/// lit to write `text`, in capitals, in its middle: (column, row from the
/// top) of each.
pub fn lit(text: &str) -> (usize, Vec<(usize, usize)>) {
    let letters: Vec<char> = plain(text).chars().collect();
    let wide = (letters.len() * 6).saturating_sub(1);
    let columns = COLUMNS.max(wide + 2);
    let first = (columns - wide) / 2;
    let mut on = Vec::new();
    for (n, c) in letters.iter().enumerate() {
        for (row, line) in glyph(*c).iter().enumerate() {
            for (column, light) in line.chars().enumerate() {
                if light == '#' {
                    on.push((first + n * 6 + column, row + 1));
                }
            }
        }
    }
    (columns, on)
}

/// `text` in the capitals the lights write: accented letters as their
/// own without the accent, ligatures as their two letters.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_uppercase().chars() {
        let bare = match c {
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
            'Ç' | 'Ć' | 'Č' => "C",
            'Ď' | 'Đ' => "D",
            'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => "E",
            'Ğ' => "G",
            'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' | 'İ' => "I",
            'Ł' | 'Ľ' => "L",
            'Ñ' | 'Ń' | 'Ň' => "N",
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => "O",
            'Ř' => "R",
            'Ś' | 'Š' | 'Ş' => "S",
            'Ť' | 'Ţ' => "T",
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' => "U",
            'Ý' | 'Ÿ' => "Y",
            'Ź' | 'Ż' | 'Ž' => "Z",
            'Æ' => "AE",
            'Œ' => "OE",
            'ß' | 'ẞ' => "SS",
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(bare);
    }
    out
}

/// How far from a gantry a wire passes, over it or beside it, metres.
const WIRE_CLEARS_M: f32 = 0.8;

/// Whether a piece of wire comes through a gantry from `left` to `right`,
/// lower than `top`.
fn goes_through([a, b]: [Vec3; 2], left: Vec2, right: Vec2, top: f32) -> bool {
    let along = (right - left).normalize_or(Vec2::X);
    let long = left.distance(right);
    (0..=16).any(|k| {
        let p = a.lerp(b, k as f32 / 16.0);
        let d = Vec2::new(p.x, p.z) - left;
        p.y < top
            && (-WIRE_CLEARS_M..=long + WIRE_CLEARS_M).contains(&d.dot(along))
            && d.perp_dot(along).abs() < WIRE_CLEARS_M
    })
}

impl LapBoard {
    /// A loop's: a few metres after its start, over the road, its posts
    /// beyond what lies beside it (its shoulder, pavement, parking) on
    /// both sides, facing the rider who comes; a little further where
    /// that ground is taken (a house, a way that opens there, water, a
    /// tree, a railway, a bridge) or a wire hangs across it. In a street
    /// lined with houses, its
    /// posts stand on the edge of the pavements. None for a road with
    /// ends, or where no room is found.
    pub fn of_route(route: &Route) -> Option<Self> {
        if !route.closed || route.line.len() < 4 {
            return None;
        }
        let step = route.step().max(0.5);
        let (line, ways, rails) = (Line::of(route), Ways::of(route), Rails::of(route));
        let houses = Houses::of(&route.buildings);
        let first = (AFTER_M / step) as usize;
        let last = (((AFTER_M + FURTHER_M) / step) as usize).min(route.line.len() - 2);
        // The wires over that stretch of the road.
        let middle = route.line[(first + last) / 2];
        let wires = crate::power::wires_near(
            route,
            Vec2::new(middle[0], middle[1]),
            FURTHER_M / 2.0 + 30.0,
        );
        let mouth_near = |k: usize| {
            let reach = (6.0 / step).ceil() as usize;
            (k.saturating_sub(reach)..=k + reach)
                .any(|i| route.in_mouth(i, 1.0) || route.in_mouth(i, -1.0))
        };
        let free = |at: Vec2, out: f32| {
            !houses.within(at.x, at.y, ROOM_M)
                && !ways.within(at.x, at.y, |way| {
                    (way.kind != Way::STREAM).then_some(way.width / 2.0 + ROOM_M)
                })
                && !rails.near(at.x, at.y, ROOM_M)
                && cover_at(route, at) != Some(Cover::Water)
                && !route
                    .trees
                    .iter()
                    .any(|tree| Vec2::new(tree.0, tree.1).distance(at) < ROOM_M + 1.0)
                // Another stretch of the road that passes near.
                && line.off(at.x, at.y).is_none_or(|(d, _, _)| d >= out - 0.3)
        };
        (first..=last).find_map(|k| {
            if route.on_bridge(k) || route.in_tunnel(k) || mouth_near(k) {
                return None;
            }
            let beside = route.beside(k);
            let taken = [
                beside.edge + route.shoulder_at(k),
                beside.walk.1,
                beside.park.map_or(0.0, |park| park.1),
            ];
            let p = route.line[k];
            let (middle, heading) = (Vec2::new(p[0], p[1]), heading_at(route, k));
            let post = |out: f32, side: f32| middle + right_of(heading) * out * side;
            let beyond = taken.into_iter().fold(0.0, f32::max) + BACK_M;
            let out = if free(post(beyond, 1.0), beyond) && free(post(beyond, -1.0), beyond) {
                beyond
            } else {
                // A street: on the edge of its pavements, short of where
                // people walk; or, where the pavement starts at the kerb,
                // just beyond it, short of where cars park.
                if !route.street_at(k) {
                    return None;
                }
                let clear = |out: f32| {
                    [1.0, -1.0].into_iter().all(|side| {
                        let at = post(out, side);
                        !houses.within(at.x, at.y, 0.4) && cover_at(route, at) != Some(Cover::Water)
                    })
                };
                let kerb = beside.edge + ON_KERB_M;
                let past = beside.walk.1 + ON_KERB_M;
                let room_past = beside.walk.1 > beside.walk.0
                    && beside.park.is_none_or(|park| park.0 >= past + 0.3);
                if kerb + 0.15 <= beside.walk.0 && clear(kerb) {
                    kerb
                } else if room_past && clear(past) {
                    past
                } else {
                    return None;
                }
            };
            // No wire through it, from post to post.
            let (left, right) = (post(out, -1.0), post(out, 1.0));
            let top = p[2] + BEAM_M + BANNER_M + WIRE_CLEARS_M;
            if wires
                .iter()
                .any(|wire| goes_through(*wire, left, right, top))
            {
                return None;
            }
            let foot = |side: f32| {
                let at = post(out, side);
                route.grid.height(at.x, at.y).max(p[2] - 2.0) - p[2]
            };
            Some(Self {
                foot: Vec3::new(p[0], p[2], p[1]),
                turn: facing(heading),
                kind: Kind::Gantry {
                    left: out,
                    right: out,
                    left_foot: foot(-1.0),
                    right_foot: foot(1.0),
                },
            })
        })
    }

    /// The velodrome's lap counter: at the edge of the infield at the end
    /// of the home straight, just before the bend, clear of the blue band,
    /// low, facing the riders who come along it: the time of the lap just
    /// done in sight for the seconds it stays.
    pub fn velodrome() -> Self {
        // The finish line is in the middle of the home straight (x = 0),
        // which is ridden towards -x along z = -RADIUS_M.
        let x = -(crate::velodrome::straight_m() / 2.0 - BOARD_BEFORE_BEND_M);
        Self {
            // 2 m in from the track's edge: the cameras that go by the
            // infield (« Côté », the orbit) keep it out of their sight.
            foot: Vec3::new(x, 0.0, -RADIUS_M + 2.0 + BOARD_WIDE_M / 2.0),
            turn: facing(Vec2::new(-1.0, 0.0)),
            kind: Kind::Scoreboard,
        }
    }

    /// A panel of lights: its middle (around the foot), its half width and
    /// its height; its face looks to +z. The scoreboard's lap going on is
    /// under its laps.
    fn panel_of(&self, which: Panel) -> (Vec3, f32, f32) {
        let up = match (self.kind, which) {
            (Kind::Scoreboard, Panel::Laps) => BOARD_HIGH_M + BOARD_GAP_M,
            _ => 0.0,
        };
        match self.kind {
            Kind::Gantry { left, right, .. } => (
                Vec3::new(
                    (right - left) / 2.0,
                    BEAM_M - PANEL_HIGH_M / 2.0 - 0.05,
                    0.0,
                ),
                ((left + right - 0.8) / 2.0).min(PANEL_WIDE_M / 2.0),
                PANEL_HIGH_M,
            ),
            Kind::Scoreboard => (
                Vec3::new(0.0, BOARD_AT_M + up, 0.0),
                BOARD_WIDE_M / 2.0,
                BOARD_HIGH_M,
            ),
        }
    }

    /// A panel's box and its lights all out, around the foot.
    fn panel_mesh(&self, m: &mut FlatMesh, which: Panel) {
        let (centre, half, high) = self.panel_of(which);
        m.cuboid(
            centre,
            Vec3::new(half + 0.08, high / 2.0 + 0.08, 0.15),
            Quat::IDENTITY,
            rgb(0x202226),
        );
        m.cuboid(
            centre + Vec3::Z * 0.1,
            Vec3::new(half, high / 2.0, 0.06),
            Quat::IDENTITY,
            rgb(0x0c0c0e),
        );
        let (columns, _) = lit("");
        for (at, size) in self.dots_at(which, columns, &all_lights(columns)) {
            m.quad_facing(
                at + Vec3::new(-size, -size, 0.0),
                at + Vec3::new(size, -size, 0.0),
                at + Vec3::new(size, size, 0.0),
                at + Vec3::new(-size, size, 0.0),
                Vec3::Z,
                rgb(0x2a1a14),
            );
        }
    }

    /// Its frame, around its foot, its face to +z: for a gantry its posts,
    /// its beam, the banner over it, and the panel with all its lights
    /// out.
    pub fn mesh(&self) -> FlatMesh {
        let mut m = FlatMesh::new();
        let block = |m: &mut FlatMesh, center: Vec3, half: Vec3, color: u32| {
            m.cuboid(center, half, Quat::IDENTITY, rgb(color));
        };
        match self.kind {
            Kind::Gantry {
                left,
                right,
                left_foot,
                right_foot,
            } => {
                let steel = 0x3a3d44;
                let top = BEAM_M + 0.35 + BANNER_M;
                for (x, foot) in [(-left, left_foot), (right, right_foot)] {
                    block(
                        &mut m,
                        Vec3::new(x, (foot + top) / 2.0, 0.0),
                        Vec3::new(0.12, (top - foot) / 2.0, 0.12),
                        steel,
                    );
                    // Its foot, in concrete.
                    block(
                        &mut m,
                        Vec3::new(x, foot + 0.1, 0.0),
                        Vec3::new(0.3, 0.25, 0.3),
                        0xa8a39a,
                    );
                }
                let middle = (right - left) / 2.0;
                let span = (left + right) / 2.0;
                // The beam (the banner over it is `banner_box`).
                block(
                    &mut m,
                    Vec3::new(middle, BEAM_M + 0.175, 0.0),
                    Vec3::new(span, 0.175, 0.2),
                    steel,
                );
                // The panel, hung under the beam, and its lights out.
                self.panel_mesh(&mut m, Panel::Laps);
            }
            Kind::Scoreboard => {
                // On two legs, the banner over the panels as on a gantry.
                let top = self.banner_box_at().0.y + BOARD_BANNER_M / 2.0;
                for x in [-BOARD_WIDE_M / 2.0 + 0.3, BOARD_WIDE_M / 2.0 - 0.3] {
                    block(
                        &mut m,
                        Vec3::new(x, top / 2.0, -0.2),
                        Vec3::new(0.08, top / 2.0, 0.08),
                        0x3a3d44,
                    );
                }
                self.panel_mesh(&mut m, Panel::Laps);
                self.panel_mesh(&mut m, Panel::Chrono);
            }
        }
        m
    }

    /// The banner's box in Rustine's colours, around the foot: its middle
    /// and half its size.
    fn banner_box_at(&self) -> (Vec3, Vec3) {
        match self.kind {
            Kind::Gantry { left, right, .. } => (
                Vec3::new((right - left) / 2.0, BEAM_M + 0.35 + BANNER_M / 2.0, 0.0),
                Vec3::new((left + right) / 2.0 - 0.1, BANNER_M / 2.0, 0.06),
            ),
            Kind::Scoreboard => {
                let (centre, _, high) = self.panel_of(Panel::Laps);
                (
                    Vec3::new(0.0, centre.y + high / 2.0 + 0.1 + BOARD_BANNER_M / 2.0, 0.0),
                    Vec3::new(BOARD_WIDE_M / 2.0 + 0.08, BOARD_BANNER_M / 2.0, 0.06),
                )
            }
        }
    }

    /// The banner's box, around the foot: a game shell lights it from
    /// inside once it is dark.
    pub fn banner_box(&self) -> FlatMesh {
        let (centre, half) = self.banner_box_at();
        let mut m = FlatMesh::new();
        m.cuboid(centre, half, Quat::IDENTITY, rgb(BANNER_ORANGE));
        m
    }

    /// The whole board where it stands, in the world: what a camera keeps
    /// out of.
    pub fn placed_mesh(&self) -> FlatMesh {
        let mut m = self.mesh();
        m.append(self.banner_box());
        m.placed(self.foot, self.turn)
    }

    /// Where the given lights of the panel are, around the foot, and half
    /// the side of each.
    fn dots_at(&self, which: Panel, columns: usize, on: &[(usize, usize)]) -> Vec<(Vec3, f32)> {
        let (centre, half, high) = self.panel_of(which);
        let pitch = (2.0 * half / columns as f32).min(high / ROWS as f32);
        let size = pitch * 0.36;
        let corner = centre
            + Vec3::new(
                -pitch * columns as f32 / 2.0 + pitch / 2.0,
                pitch * ROWS as f32 / 2.0 - pitch / 2.0,
                0.17,
            );
        on.iter()
            .map(|(column, row)| {
                (
                    corner + Vec3::new(*column as f32 * pitch, -(*row as f32) * pitch, 0.0),
                    size,
                )
            })
            .collect()
    }

    /// The lights a panel has lit to say `text`, as a mesh around its
    /// foot, their face to +z: the game shell draws it glowing.
    pub fn dots(&self, text: &str) -> FlatMesh {
        self.panel_dots(Panel::Laps, text)
    }

    /// The same, on the scoreboard's panel of the lap going on.
    pub fn chrono_dots(&self, text: &str) -> FlatMesh {
        self.panel_dots(Panel::Chrono, text)
    }

    fn panel_dots(&self, which: Panel, text: &str) -> FlatMesh {
        let mut m = FlatMesh::new();
        let (columns, on) = lit(text);
        for (at, size) in self.dots_at(which, columns, &on) {
            let at = at + Vec3::Z * 0.01;
            m.quad_facing(
                at + Vec3::new(-size, -size, 0.0),
                at + Vec3::new(size, -size, 0.0),
                at + Vec3::new(size, size, 0.0),
                at + Vec3::new(-size, size, 0.0),
                Vec3::Z,
                rgb(0xff8a3d),
            );
        }
        m
    }

    /// Where the banner's words are written, around the foot, and how
    /// high a letter is.
    pub fn banner(&self) -> (Vec3, f32) {
        let (centre, half) = self.banner_box_at();
        (
            Vec3::new(centre.x, centre.y, half.z + 0.01),
            2.0 * half.y * 0.95,
        )
    }
}

/// Every light of a panel `columns` across.
fn all_lights(columns: usize) -> Vec<(usize, usize)> {
    (0..ROWS)
        .flat_map(|row| (0..columns).map(move |column| (column, row)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_board_counts_the_laps_done() {
        assert_eq!(laps_done(0.0, 1000.0), 0);
        assert_eq!(laps_done(999.0, 1000.0), 0);
        assert_eq!(laps_done(1000.0, 1000.0), 1);
        assert_eq!(laps_done(2500.0, 1000.0), 2);
        assert_eq!(words(0), "Tours 0");
    }

    #[test]
    fn a_loop_has_its_gantry_over_the_road_and_a_road_with_ends_none() {
        let mut route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        assert!(LapBoard::of_route(&route).is_none());
        route.closed = true;
        let board = LapBoard::of_route(&route).unwrap();
        let Kind::Gantry { left, right, .. } = board.kind else {
            panic!("{:?}", board.kind);
        };
        // Its posts beyond the road on both sides, and not in a house.
        let line = rustine_world::Line::of(&route);
        let (_, k, _) = line.off(board.foot.x, board.foot.z).unwrap();
        let edge = route.half_width_at(k);
        assert!(left > edge && right > edge, "{left} {right}");
        assert!(board.mesh().triangle_count() > 0);
        assert!(board.dots("Tour 2").triangle_count() > 0);
        assert!(board.banner().0.y > BEAM_M);
        assert!(LapBoard::velodrome().mesh().triangle_count() > 0);
        // A wire across the road where it stands, lower than its top: it
        // goes on to where none comes through it.
        let at = Vec2::new(board.foot.x, board.foot.z);
        let across = right_of(heading_at(&route, k)) * 12.0;
        let mut wired = route.clone();
        wired.power = vec![rustine_world::PowerLine {
            kind: rustine_world::PowerKind::Low,
            points: vec![(at - across).into(), (at + across).into()],
            walls: vec![],
        }];
        let moved = LapBoard::of_route(&wired).unwrap();
        assert!(moved.foot.distance(board.foot) > 2.0 * WIRE_CLEARS_M);
        // The velodrome's says them with lights too, under its banner, all
        // of them on its panel.
        let board = LapBoard::velodrome();
        assert!(board.dots(&words(3)).triangle_count() > 0);
        let (centre, half, high) = board.panel_of(Panel::Laps);
        assert!(board.banner().0.y > centre.y + high / 2.0);
        let (columns, on) = lit(&words(3));
        for (at, size) in board.dots_at(Panel::Laps, columns, &on) {
            assert!(at.x.abs() + size <= half, "{at}");
            assert!((at.y - centre.y).abs() + size <= high / 2.0, "{at}");
        }
        // Under the laps, the lap going on, on a panel of its own.
        let (low, _, low_high) = board.panel_of(Panel::Chrono);
        assert!(low.y + low_high / 2.0 < centre.y - high / 2.0);
        assert!(low.y - low_high / 2.0 > 0.5);
        let (columns, on) = lit("1:02,47");
        assert_eq!(columns, COLUMNS, "a lap's time fits");
        for (at, size) in board.dots_at(Panel::Chrono, columns, &on) {
            assert!((at.y - low.y).abs() + size <= low_high / 2.0, "{at}");
        }
        assert!(board.chrono_dots("18,66").triangle_count() > 0);
        // The banner's words on its box, in front.
        let (middle, box_half) = board.banner_box_at();
        let (words_at, letter) = board.banner();
        assert!((words_at.y - middle.y).abs() < 1e-4 && words_at.z > box_half.z);
        assert!(letter < 2.0 * box_half.y);
        // At the end of the home straight, before the bend, in the infield.
        let end = crate::velodrome::straight_m() / 2.0;
        assert!(
            board.foot.x < -0.8 * end && board.foot.x > -end,
            "{}",
            board.foot
        );
        assert!(board.foot.z - BOARD_WIDE_M / 2.0 > -RADIUS_M + 1.0);
        // Where it stands, as a camera keeps out of it.
        let placed = board.placed_mesh();
        assert!(placed.corners().all(|p| (p - board.foot).length() < 6.0));
    }

    #[test]
    fn the_panel_writes_in_capitals_in_its_middle() {
        let (columns, on) = lit("Tour 2");
        assert_eq!(columns, COLUMNS);
        // T, O, U, R, a space and 2: six letters of five lights and a gap.
        let used: Vec<usize> = on.iter().map(|(c, _)| *c).collect();
        let (low, high) = (used.iter().min().unwrap(), used.iter().max().unwrap());
        assert_eq!(high - low + 1, 6 * 6 - 1);
        assert!(low.abs_diff(columns - 1 - high) <= 1, "{low} {high}");
        // Every light within the rows, one dark row above and under.
        assert!(on.iter().all(|(_, row)| (1..ROWS - 1).contains(row)));
        // The top of the T is a row of five.
        assert_eq!(on.iter().filter(|(c, r)| *r == 1 && c - low < 5).count(), 5);
        // A longer text has a wider panel.
        assert!(lit("Runde 1234567").0 > COLUMNS);
        assert!(lit("").1.is_empty());
    }
}
