//! An open-air 250 m velodrome: two straights, two banked bends, the blue
//! band inside, the painted lines, the outer wall and a stand.
//!
//! The track is laid out on its inner edge, ridden anticlockwise (inside on
//! the left), centred on the origin with the straights along X. Distances
//! along the track follow the inner edge; a rider's line is a lateral
//! offset from it.
//!
//! It is built as the rules have a track built (the UCI's, and the French
//! federation's guide to building a velodrome, FFC 2019): its inner edge
//! level all round, across it a straight line from that edge to the wall,
//! banked 12° along the straights and 42.84° round the middle of a bend of
//! 22 m (the guide's figure for a 250 m track of that radius). The banking
//! is brought up and down gradually, no more than a degree a metre of the
//! inner edge on the whole (the guide's rule; 2.5° at most), starting on
//! the straight before a bend and ending well into the straight after
//! it, the exit steeper than the entry, so that riders leaving a bend at
//! speed are not carried up the track. A line low on the track hardly
//! climbs into a bend (9 cm on the measurement line, 40 on the sprinters'
//! line); the higher the line, the more it climbs (3.3 m along the wall).

use std::f32::consts::PI;
use std::sync::OnceLock;

use glam::{Quat, Vec3};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::solids::Solids;

/// A lap: the server counts a rider's laps by the same.
pub const LAP_M: f32 = rustine_net::activity::TRACK_LAP_M;
pub const RADIUS_M: f32 = 22.0;
pub const WIDTH_M: f32 = 7.0;
/// The flat blue band ("côte d'azur") inside the track.
pub const BLUE_BAND_M: f32 = 1.0;
pub const BANK_STRAIGHT_DEG: f32 = 12.0;
/// The banking round the middle of a bend: the FFC's guide has 42.84° for
/// a 250 m track whose bends are 22 m round (85 km/h at most).
pub const BANK_BEND_DEG: f32 = 42.84;
/// Where the banking is brought up to a bend's, metres of the inner edge:
/// from this far before the bend starts to this far into it; and brought
/// down, from this far before it ends to this far after: a degree a metre
/// at most on the whole, longer and later going out than coming in.
const BANKING_IN_M: (f32, f32) = (6.0, 26.0);
const BANKING_OUT_M: (f32, f32) = (20.0, 16.0);
/// Where riders ride when nothing else decides: just above the sprinters'
/// line.
pub const RIDING_LINE_M: f32 = 0.6;

pub fn straight_m() -> f32 {
    (LAP_M - 2.0 * PI * RADIUS_M) / 2.0
}

/// The inner edge at a given distance, with the directions that matter.
#[derive(Debug, Clone, Copy)]
pub struct Station {
    pub inner: Vec3,
    /// Direction of travel, horizontal.
    pub forward: Vec3,
    /// Horizontal, away from the infield.
    pub outward: Vec3,
    /// Banking angle, radians.
    pub bank: f32,
}

/// From 0 to 1 as `t` goes from 0 to 1, gently at both ends (a half
/// wave): never steeper than half as much again as its mean.
fn eased(t: f32) -> f32 {
    0.5 - 0.5 * (PI * t.clamp(0.0, 1.0)).cos()
}

/// How far the banking is up to a bend's `s` metres along the track: 0
/// along the straights, 1 round the middle of the bends.
fn banked(s: f32) -> f32 {
    let st = straight_m();
    let bend = PI * RADIUS_M;
    let (before, into) = BANKING_IN_M;
    let (out, after) = BANKING_OUT_M;
    for start in [st, 2.0 * st + bend] {
        // Metres past this bend's start, from a little before it.
        let mut x = (s - start).rem_euclid(LAP_M);
        if x > LAP_M - before {
            x -= LAP_M;
        }
        if x <= bend + after {
            let up = eased((x + before) / (before + into));
            let down = eased((bend + after - x) / (out + after));
            return up.min(down);
        }
    }
    0.0
}

pub fn station(s: f32) -> Station {
    let s = s.rem_euclid(LAP_M);
    let st = straight_m();
    let bend = PI * RADIUS_M;
    // Work in a (u, v) plane seen from above, v pointing north; x = u and
    // z = -v in the world, whose up is +Y.
    let (u, v, du, dv) = if s < st {
        (-st / 2.0 + s, -RADIUS_M, 1.0, 0.0)
    } else if s < st + bend {
        let a = -PI / 2.0 + (s - st) / RADIUS_M;
        let (sin, cos) = a.sin_cos();
        (st / 2.0 + RADIUS_M * cos, RADIUS_M * sin, -sin, cos)
    } else if s < 2.0 * st + bend {
        (st / 2.0 - (s - st - bend), RADIUS_M, -1.0, 0.0)
    } else {
        let a = PI / 2.0 + (s - 2.0 * st - bend) / RADIUS_M;
        let (sin, cos) = a.sin_cos();
        (-st / 2.0 + RADIUS_M * cos, RADIUS_M * sin, -sin, cos)
    };
    let forward = Vec3::new(du, 0.0, -dv).normalize();
    let bank_deg = BANK_STRAIGHT_DEG + (BANK_BEND_DEG - BANK_STRAIGHT_DEG) * banked(s);
    Station {
        inner: Vec3::new(u, 0.0, -v),
        forward,
        outward: forward.cross(Vec3::Y),
        bank: bank_deg.to_radians(),
    }
}

/// Point of the track surface `d` metres out from the inner edge, and the
/// surface normal there.
pub fn surface(s: f32, d: f32) -> (Vec3, Vec3) {
    let st = station(s);
    let (sin, cos) = st.bank.sin_cos();
    let across = st.outward * cos + Vec3::Y * sin;
    let normal = Vec3::Y * cos - st.outward * sin;
    (st.inner + across * d, normal)
}

/// Where a point is against the track, seen from above: how far along
/// its inner edge (as `station` has it) and how far out from it,
/// horizontally (less than 0 in the infield).
pub fn across(x: f32, z: f32) -> (f32, f32) {
    let st = straight_m();
    let bend = PI * RADIUS_M;
    if x.abs() <= st / 2.0 {
        if z >= 0.0 {
            // The first straight, along z = R, ridden east.
            (x + st / 2.0, z - RADIUS_M)
        } else {
            // The second, along z = -R, ridden west.
            (st + bend + (st / 2.0 - x), -z - RADIUS_M)
        }
    } else {
        let east = x > 0.0;
        let dx = if east { x - st / 2.0 } else { x + st / 2.0 };
        let a = (-z).atan2(dx);
        let s = if east {
            st + (a + PI / 2.0) * RADIUS_M
        } else {
            2.0 * st + bend + (a.rem_euclid(2.0 * PI) - PI / 2.0) * RADIUS_M
        };
        (s.rem_euclid(LAP_M), dx.hypot(z) - RADIUS_M)
    }
}

/// How high the wall stands over the boards' outer edge, metres
/// (`track_mesh`).
const WALL_M: f32 = 1.0;
/// How far out of the track a camera still keeps over its boards'
/// slope, metres.
const SLOPE_BEYOND_M: f32 = 14.0;

/// How high a camera keeps above at (x, z), at least, less its own
/// margin: the infield, the boards; out of the track, as if the boards
/// went on, over the wall's height, so that a camera out there looks over
/// the wall and down at its rider rather than through the boards; then
/// the ground.
pub fn camera_floor(x: f32, z: f32) -> f32 {
    let ground = crate::environment::height(x, z);
    let (s, out) = across(x, z);
    if out <= 0.0 {
        return ground.max(0.0);
    }
    let bank = station(s).bank;
    let edge = WIDTH_M * bank.cos();
    let boards = out * bank.tan();
    if out <= edge - 0.3 {
        boards.max(ground)
    } else if out <= edge + SLOPE_BEYOND_M {
        (boards + WALL_M).max(ground)
    } else {
        ground
    }
}

/// What a camera keeps out of at the velodrome: its boards and wall, its
/// stand, its big screens and banners, its lap counter, each where it
/// stands.
pub fn solids() -> &'static Solids {
    static SOLIDS: OnceLock<Solids> = OnceLock::new();
    SOLIDS.get_or_init(|| {
        let mut solids = Solids::new();
        for mesh in [
            track_mesh(&Palette::default()),
            stand_mesh(),
            banners_mesh(),
            crate::lap_board::LapBoard::velodrome().placed_mesh(),
        ]
        .into_iter()
        .chain(
            crate::big_screen::screens()
                .iter()
                .map(crate::big_screen::Placed::placed_mesh),
        ) {
            solids.add_all(&mesh);
        }
        solids
    })
}

/// Where the velodrome is said to be: Lurenberg, in Listenbourg, a country
/// on no map. Latitude and longitude, degrees: out in the Atlantic, west of
/// Portugal, where the story has it.
pub const LURENBERG: (f64, f64) = (40.9, -11.6);

/// Where on Earth a rider `s` metres along the track and `d` metres out
/// from its inner edge is said to be: latitude and longitude, degrees. A
/// ride on the track draws its laps there.
pub fn position(s: f64, d: f32) -> (f64, f64) {
    const METRES_A_DEGREE: f64 = 111_320.0;
    let (at, _) = surface(s.rem_euclid(f64::from(LAP_M)) as f32, d);
    // North is -z in the game's world, east is x.
    let (north, east) = (-f64::from(at.z), f64::from(at.x));
    (
        LURENBERG.0 + north / METRES_A_DEGREE,
        LURENBERG.1 + east / (METRES_A_DEGREE * LURENBERG.0.to_radians().cos()),
    )
}

/// Distances where the track mesh is cut: every 2 m or so, where the
/// track turns and where its banking changes (the ends of the straights,
/// where the wall comes in and goes up as the banking does).
fn samples() -> Vec<f32> {
    let st = straight_m();
    let bend = PI * RADIUS_M;
    let mut out = Vec::new();
    let mut push_range = |start: f32, len: f32, n: u32| {
        for i in 0..n {
            out.push(start + len * i as f32 / n as f32);
        }
    };
    push_range(0.0, st, 28);
    push_range(st, bend, 36);
    push_range(st + bend, st, 28);
    push_range(2.0 * st + bend, bend, 36);
    out.push(LAP_M);
    out
}

pub struct Palette {
    pub wood: [f32; 4],
    pub wood_dark: [f32; 4],
    pub blue_band: [f32; 4],
    pub measure_line: [f32; 4],
    pub sprint_line: [f32; 4],
    pub stayer_line: [f32; 4],
    pub wall: [f32; 4],
    pub wall_stripe: [f32; 4],
    pub concrete: [f32; 4],
    pub infield: [f32; 4],
    pub infield_alt: [f32; 4],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            wood: rgb(0xd9a46a),
            wood_dark: rgb(0xc98f55),
            blue_band: rgb(0x5f9fd6),
            measure_line: rgb(0x2b2b2b),
            sprint_line: rgb(0xd64545),
            stayer_line: rgb(0x2f6db5),
            wall: rgb(0xf3eee2),
            wall_stripe: rgb(0x2f6db5),
            concrete: rgb(0xbdb4a2),
            infield: rgb(0x86b85a),
            infield_alt: rgb(0x81b356),
        }
    }
}

/// The riding surface with its lines, the blue band, the infield, the
/// finish line and the outer wall, as one mesh.
pub fn track_mesh(p: &Palette) -> FlatMesh {
    let mut m = FlatMesh::new();
    let s = samples();
    // Bands across the track: (from, to, colour) in metres from the inner
    // edge. The lines are drawn wider than real ones to read from afar.
    let bands = [
        (0.00, 0.14, p.wood),
        (0.14, 0.26, p.measure_line),
        (0.26, 0.78, p.wood),
        (0.78, 0.90, p.sprint_line),
        (0.90, 2.40, p.wood),
        (2.40, 2.52, p.stayer_line),
        (2.52, WIDTH_M, p.wood),
    ];
    for w in s.windows(2) {
        let (s0, s1) = (w[0], w[1]);
        let row = ((s0 / 3.0) as i32) % 2 == 0;
        for &(d0, d1, color) in &bands {
            let color = if color == p.wood && row {
                p.wood_dark
            } else {
                color
            };
            let (a, n) = surface(s0, d0);
            let (b, _) = surface(s0, d1);
            let (c, _) = surface(s1, d1);
            let (d, _) = surface(s1, d0);
            m.quad_facing(a, b, c, d, n, color);
        }
        // Blue band: flat, inside the inner edge.
        let (i0, i1) = (station(s0), station(s1));
        let (a, b) = (i0.inner - i0.outward * BLUE_BAND_M, i0.inner);
        let (c, d) = (i1.inner, i1.inner - i1.outward * BLUE_BAND_M);
        m.quad_facing(a, b, c, d, Vec3::Y, p.blue_band);
        // Infield: a fan towards the centre, in mown stripes.
        let stripe = if ((s0 / 6.0) as i32) % 2 == 0 {
            p.infield
        } else {
            p.infield_alt
        };
        let low = Vec3::new(0.0, -0.01, 0.0);
        m.tri_facing(a + low, d + low, low, Vec3::Y, stripe);
        // Outer wall: concrete under the track edge, a white barrier above
        // it with a blue stripe; seen from both sides.
        let (e0, _) = surface(s0, WIDTH_M);
        let (e1, _) = surface(s1, WIDTH_M);
        let ground = |e: Vec3| Vec3::new(e.x, -0.3, e.z);
        let out0 = i0.outward;
        m.quad_both(ground(e0), ground(e1), e1, e0, out0, p.concrete);
        let up = |e: Vec3, h: f32| e + Vec3::Y * h;
        m.quad_both(e0, e1, up(e1, 0.75), up(e0, 0.75), out0, p.wall);
        m.quad_both(
            up(e0, 0.75),
            up(e1, 0.75),
            up(e1, 1.0),
            up(e0, 1.0),
            out0,
            p.wall_stripe,
        );
        m.quad_facing(
            up(e0, 1.0),
            up(e1, 1.0),
            up(e1, 1.0) + out0 * 0.15,
            up(e0, 1.0) + out0 * 0.15,
            Vec3::Y,
            p.wall,
        );
        m.quad_both(
            ground(e0) + out0 * 0.15,
            ground(e1) + out0 * 0.15,
            up(e1, 1.0) + out0 * 0.15,
            up(e0, 1.0) + out0 * 0.15,
            out0,
            p.concrete,
        );
    }
    // Finish line across the home straight (in front of the stand): a white
    // band with a black line in its middle, just above the boards.
    let finish = finish_line_m();
    for (half, lift, color) in [(0.2, 0.01, rgb(0xffffff)), (0.06, 0.015, rgb(0x1f1f1f))] {
        let (a, n) = surface(finish - half, 0.0);
        let (b, _) = surface(finish - half, WIDTH_M);
        let (c, _) = surface(finish + half, WIDTH_M);
        let (d, _) = surface(finish + half, 0.0);
        let up = n * lift;
        m.quad_facing(a + up, b + up, c + up, d + up, n, color);
    }
    m
}

/// The finish line sits in the middle of the home straight, the one in
/// front of the stand (north side).
pub fn finish_line_m() -> f32 {
    let st = straight_m();
    st + PI * RADIUS_M + st / 2.0
}

/// A covered stand along the home straight, outside the wall.
pub fn stand_mesh() -> FlatMesh {
    let mut m = FlatMesh::new();
    let st = straight_m();
    let half_len = st / 2.0 - 2.0;
    // Home straight: v = +RADIUS_M in (u, v), i.e. z = -RADIUS_M; the
    // wall stands about WIDTH_M * cos(12°) further out.
    let wall_z = -(RADIUS_M + WIDTH_M * BANK_STRAIGHT_DEG.to_radians().cos()) - 0.15;
    let concrete = rgb(0xc9c0ad);
    let seats = [rgb(0xe07a5f), rgb(0xf2cc8f), rgb(0x81b29a), rgb(0x3d405b)];
    let tiers = 7;
    for t in 0..tiers {
        let depth = 1.0;
        let z0 = wall_z - 1.5 - t as f32 * depth;
        let top = 1.2 + t as f32 * 0.55;
        // Step block.
        m.cuboid(
            Vec3::new(0.0, top / 2.0, z0 - depth / 2.0),
            Vec3::new(half_len, top / 2.0, depth / 2.0),
            Quat::IDENTITY,
            concrete,
        );
        // Seats in blocks of colour.
        let blocks = 6;
        for b in 0..blocks {
            let x0 = -half_len + (b as f32 + 0.08) * (2.0 * half_len / blocks as f32);
            let x1 = -half_len + (b as f32 + 0.92) * (2.0 * half_len / blocks as f32);
            let color = seats[(b + t) % seats.len()];
            m.cuboid(
                Vec3::new((x0 + x1) / 2.0, top + 0.18, z0 - depth * 0.62),
                Vec3::new((x1 - x0) / 2.0, 0.18, 0.2),
                Quat::IDENTITY,
                color,
            );
        }
    }
    // Roof on posts.
    let back = wall_z - 1.5 - tiers as f32 * 1.0;
    let roof_y = 1.2 + tiers as f32 * 0.55 + 3.2;
    let roof = rgb(0xf3eee2);
    for i in 0..=5 {
        let x = -half_len + i as f32 * (2.0 * half_len / 5.0);
        m.beam(
            Vec3::new(x, 0.0, back - 0.3),
            Vec3::new(x, roof_y, back - 0.3),
            0.35,
            rgb(0x3d405b),
        );
    }
    m.cuboid(
        Vec3::new(0.0, roof_y + 0.15, (back + wall_z - 1.0) / 2.0),
        Vec3::new(half_len + 1.0, 0.15, (wall_z - 1.0 - back) / 2.0 + 1.5),
        Quat::from_rotation_x(-0.08),
        roof,
    );
    // Back wall.
    m.cuboid(
        Vec3::new(0.0, roof_y / 2.0, back - 0.6),
        Vec3::new(half_len, roof_y / 2.0, 0.3),
        Quat::IDENTITY,
        mix(concrete, rgb(0x3d405b), 0.25),
    );
    m
}

/// Whose banners hang on the track's wall, as at a real velodrome: Rustine
/// and other free projects of its author's, Janus, plextube and
/// gotochanger (their owner's wish of 2026-11-29), each in its colours,
/// with its logo at both ends and its name between (a game shell writes
/// it, `name_at`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Brand {
    Rustine,
    Janus,
    Plextube,
    Gotochanger,
}

impl Brand {
    const ALL: [Brand; 4] = [
        Brand::Rustine,
        Brand::Janus,
        Brand::Plextube,
        Brand::Gotochanger,
    ];

    /// Its name as its own logo writes it.
    pub fn name(self) -> &'static str {
        match self {
            Brand::Rustine => "RUSTINE",
            Brand::Janus => "janus",
            Brand::Plextube => "plextube",
            Brand::Gotochanger => "gotochanger",
        }
    }

    /// The colour its name is written in.
    pub fn ink(self) -> [f32; 4] {
        match self {
            Brand::Rustine => rgb(0xfbf5ea),
            Brand::Janus => rgb(0xf3efe6),
            Brand::Plextube => rgb(0x1b1b1f),
            Brand::Gotochanger => rgb(0x4da3ff),
        }
    }

    /// Its banner's ground, and the line round it.
    fn ground(self) -> ([f32; 4], [f32; 4]) {
        match self {
            Brand::Rustine => (rgb(0xe76f51), rgb(0xe76f51)),
            Brand::Janus => (rgb(0x1d1c1a), rgb(0x1d1c1a)),
            Brand::Plextube => (rgb(0xffffff), rgb(0x1b1b1f)),
            Brand::Gotochanger => (rgb(0x0b0f16), rgb(0x0b0f16)),
        }
    }
}

/// A banner on the inside of the track's wall, from `from` to `to` metres
/// along the track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Banner {
    pub from: f32,
    pub to: f32,
    pub brand: Brand,
}

/// A banner's length along the track, and how far each starts from the
/// last, metres; the finish line has none over it. They line the two
/// straights only: in the bends the wall is drawn in chords up to
/// 2.6 cm inside its curve, which cut through a banner, and a flat name
/// would go into it. At the ends of the straights, where the banking
/// changes, the wall comes in and goes up a little: they follow it.
const BANNER_M: f32 = 4.8;
const BANNER_EVERY_M: f32 = 6.0;
const FINISH_CLEAR_M: f32 = 2.0;
/// How high a banner's ground stands on the wall, from the track's edge,
/// metres (the wall's white is 0.75 high), its logos' size and its
/// name's letters'.
const BANNER_LOW_M: f32 = 0.08;
const BANNER_HIGH_M: f32 = 0.68;
const LOGO_M: f32 = 0.46;
const LETTER_M: f32 = 0.4;
/// How far from the wall's curve, towards the track, the ground, the
/// logos and the name stand, metres: the wall is drawn in chords, up to
/// 2 cm inside its curve, and the name is flat.
const GROUND_OFF_M: f32 = 0.025;
const LOGO_OFF_M: f32 = 0.035;
const NAME_OFF_M: f32 = 0.06;

/// The two straights: where along the track each starts.
fn straights() -> [f32; 2] {
    [0.0, straight_m() + PI * RADIUS_M]
}

/// The banners along the wall of the straights, as many as fit in the
/// middle of each, the brands in turn.
pub fn banners() -> Vec<Banner> {
    let finish = finish_line_m();
    let length = straight_m();
    let fit = (length / BANNER_EVERY_M).floor();
    let margin = (length - fit * BANNER_EVERY_M + BANNER_EVERY_M - BANNER_M) / 2.0;
    let mut out = Vec::new();
    for start in straights() {
        for k in 0..fit as u32 {
            let from = start + margin + k as f32 * BANNER_EVERY_M;
            let to = from + BANNER_M;
            if to < finish - FINISH_CLEAR_M || from > finish + FINISH_CLEAR_M {
                out.push(Banner {
                    from,
                    to,
                    brand: Brand::ALL[out.len() % Brand::ALL.len()],
                });
            }
        }
    }
    out
}

/// The way the wall's face looks `s` metres along the track (towards the
/// track, level), and the way along it a rider looking at it has on the
/// right (back along the track, rising as its edge rises there).
fn wall_facing(s: f32) -> (Vec3, Vec3) {
    const STEP_M: f32 = 0.05;
    let (behind, _) = surface(s - STEP_M, WIDTH_M);
    let (ahead, _) = surface(s + STEP_M, WIDTH_M);
    let right = (behind - ahead).normalize();
    let toward = right.cross(Vec3::Y).normalize();
    (toward, right)
}

/// A point on the wall's face `up` metres over the track's edge, `off`
/// metres towards the track, `s` metres along it; and the way the wall
/// faces there (towards the track, level).
fn on_wall(s: f32, up: f32, off: f32) -> (Vec3, Vec3) {
    let (edge, _) = surface(s, WIDTH_M);
    let (toward, _) = wall_facing(s);
    (edge + Vec3::Y * up + toward * off, toward)
}

/// Where a banner's name is written: the middle of its letters, the way
/// they face (towards the track, level), the way they are written along
/// (as the banner goes, which rises with the track's edge where the
/// banking changes), and how high a letter is.
pub fn name_at(banner: &Banner) -> (Vec3, Vec3, Vec3, f32) {
    let middle = (banner.from + banner.to) / 2.0;
    let (at, toward) = on_wall(middle, (BANNER_LOW_M + BANNER_HIGH_M) / 2.0, NAME_OFF_M);
    let (_, right) = wall_facing(middle);
    (at, toward, right, LETTER_M)
}

/// What a logo is drawn on: a plate on the wall, its middle at `at`,
/// `right` the way a rider looking at it has on the right, `up` its top
/// (both tilted as the banner is).
struct Plate {
    at: Vec3,
    right: Vec3,
    up: Vec3,
    toward: Vec3,
    /// Metres a unit of the logo's own drawing is.
    unit: f32,
    /// The drawing's middle, in its units (its y down, as in the logo's
    /// SVG).
    middle: (f32, f32),
}

impl Plate {
    fn point(&self, (x, y): (f32, f32)) -> Vec3 {
        self.at
            + self.right * ((x - self.middle.0) * self.unit)
            + self.up * ((self.middle.1 - y) * self.unit)
    }

    /// A shape of the drawing, its corners in turn, filled from its
    /// middle; each triangle `paint` says its colour from where its
    /// middle is in the drawing, lifted `lift` units off the plate.
    fn fill(
        &self,
        m: &mut FlatMesh,
        corners: &[(f32, f32)],
        lift: f32,
        paint: impl Fn((f32, f32)) -> [f32; 4],
    ) {
        let n = corners.len() as f32;
        let middle = corners
            .iter()
            .fold((0.0, 0.0), |(x, y), (cx, cy)| (x + cx / n, y + cy / n));
        let up = self.toward * (lift * self.unit);
        for k in 0..corners.len() {
            let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
            let centroid = ((middle.0 + a.0 + b.0) / 3.0, (middle.1 + a.1 + b.1) / 3.0);
            m.tri_facing(
                self.point(middle) + up,
                self.point(a) + up,
                self.point(b) + up,
                self.toward,
                paint(centroid),
            );
        }
    }

    /// A line round a shape: between its outer corners and its inner
    /// ones, as many, in turn.
    fn outline(
        &self,
        m: &mut FlatMesh,
        outer: &[(f32, f32)],
        inner: &[(f32, f32)],
        lift: f32,
        color: [f32; 4],
    ) {
        let up = self.toward * (lift * self.unit);
        let n = outer.len().min(inner.len());
        for k in 0..n {
            let next = (k + 1) % n;
            m.quad_facing(
                self.point(inner[k]) + up,
                self.point(outer[k]) + up,
                self.point(outer[next]) + up,
                self.point(inner[next]) + up,
                self.toward,
                color,
            );
        }
    }

    /// A ring between two circles round `(x, y)`.
    fn ring(
        &self,
        m: &mut FlatMesh,
        (x, y): (f32, f32),
        inner: f32,
        outer: f32,
        lift: f32,
        color: [f32; 4],
    ) {
        const PIECES: usize = 28;
        let up = self.toward * (lift * self.unit);
        let at = |r: f32, k: usize| {
            let a = k as f32 / PIECES as f32 * std::f32::consts::TAU;
            self.point((x + r * a.cos(), y + r * a.sin())) + up
        };
        for k in 0..PIECES {
            m.quad_facing(
                at(inner, k),
                at(outer, k),
                at(outer, k + 1),
                at(inner, k + 1),
                self.toward,
                color,
            );
        }
    }
}

/// The corners of a rectangle with rounded corners, in turn.
fn rounded(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 5;
    let mut out = Vec::new();
    for (cx, cy, from) in [
        (x1 - r, y0 + r, -PI / 2.0),
        (x1 - r, y1 - r, 0.0),
        (x0 + r, y1 - r, PI / 2.0),
        (x0 + r, y0 + r, PI),
    ] {
        for k in 0..=STEPS {
            let a = from + k as f32 / STEPS as f32 * PI / 2.0;
            out.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    out
}

/// A circle, as corners in turn.
fn circle((x, y): (f32, f32), r: f32) -> Vec<(f32, f32)> {
    (0..24)
        .map(|k| {
            let a = k as f32 / 24.0 * std::f32::consts::TAU;
            (x + r * a.cos(), y + r * a.sin())
        })
        .collect()
}

/// A brand's logo on its plate, as its SVG draws it.
fn logo(m: &mut FlatMesh, brand: Brand, s: f32) {
    let (at, toward) = on_wall(s, (BANNER_LOW_M + BANNER_HIGH_M) / 2.0, LOGO_OFF_M);
    // Looking at the wall (along -toward), the right hand, and up.
    let (_, right) = wall_facing(s);
    let up = toward.cross(right).normalize();
    let plate = |side: f32, middle: (f32, f32)| Plate {
        at,
        right,
        up,
        toward,
        unit: LOGO_M / side,
        middle,
    };
    match brand {
        // `assets/icon/rustine.svg`: a tube patch, its orange edge (lined
        // in cream on the orange banner), its dark rubber and a wheel.
        Brand::Rustine => {
            let p = plate(244.0, (128.0, 128.0));
            p.fill(m, &rounded(6.0, 6.0, 250.0, 250.0, 62.0), 0.0, |_| {
                rgb(0xfbf5ea)
            });
            p.fill(m, &rounded(12.0, 12.0, 244.0, 244.0, 58.0), 1.0, |_| {
                rgb(0xe76f51)
            });
            p.fill(m, &rounded(50.0, 50.0, 206.0, 206.0, 36.0), 2.0, |_| {
                rgb(0x2b2d42)
            });
            p.ring(m, (128.0, 128.0), 37.5, 52.5, 3.0, rgb(0xfbf5ea));
            p.fill(m, &circle((128.0, 128.0), 10.0), 3.0, |_| rgb(0xfbf5ea));
        }
        // Janus's symbol for a dark ground (its `brand/symbole`): a bar
        // in its orange between two light triangles.
        Brand::Janus => {
            let p = plate(80.0, (50.0, 50.0));
            p.fill(m, &rounded(45.0, 14.0, 55.0, 86.0, 3.0), 0.0, |_| {
                rgb(0xd8643c)
            });
            let light = rgb(0xf3efe6);
            p.fill(m, &[(14.0, 50.0), (39.5, 29.0), (39.5, 71.0)], 0.0, |_| {
                light
            });
            p.fill(m, &[(86.0, 50.0), (60.5, 71.0), (60.5, 29.0)], 0.0, |_| {
                light
            });
        }
        // plextube's (`docs/logo.svg`): a rounded square going from red to
        // orange across, a white play sign.
        Brand::Plextube => {
            let p = plate(32.0, (16.0, 16.0));
            let (red, orange) = (rgb(0xff4d5e), rgb(0xff8a3d));
            p.fill(m, &rounded(0.0, 0.0, 32.0, 32.0, 9.0), 0.0, |(x, y)| {
                mix(red, orange, ((x + y) / 64.0).clamp(0.0, 1.0))
            });
            p.fill(m, &[(12.5, 9.5), (22.5, 16.0), (12.5, 22.5)], 1.0, |_| {
                rgb(0xffffff)
            });
        }
        // gotochanger's (`internal/api/static/favicon.svg`): a tape
        // cartridge in blue lines, its two reels and their hubs, on a dark
        // rounded square.
        Brand::Gotochanger => {
            let p = plate(32.0, (16.0, 16.0));
            let blue = rgb(0x4da3ff);
            p.fill(m, &rounded(0.0, 0.0, 32.0, 32.0, 7.0), 0.0, |_| {
                rgb(0x1c2430)
            });
            p.outline(
                m,
                &rounded(3.0, 8.0, 29.0, 26.0, 3.5),
                &rounded(5.0, 10.0, 27.0, 24.0, 1.5),
                1.0,
                blue,
            );
            for x in [12.0, 20.0] {
                p.ring(m, (x, 17.0), 2.6, 4.6, 1.0, blue);
                p.fill(m, &circle((x, 17.0), 1.0), 1.0, |_| blue);
            }
            p.fill(
                m,
                &[(4.0, 21.0), (28.0, 21.0), (28.0, 23.0), (4.0, 23.0)],
                1.0,
                |_| blue,
            );
        }
    }
}

/// The banners on the wall: their grounds, following its curve, and
/// their logos; their names are a game shell's to write (`name_at`).
pub fn banners_mesh() -> FlatMesh {
    let mut m = FlatMesh::new();
    // A ground and the line round it: a strip along the wall.
    let strip = |m: &mut FlatMesh, from: f32, to: f32, low: f32, high: f32, off: f32, color| {
        let pieces = ((to - from) / 0.4).ceil().max(1.0) as usize;
        for k in 0..pieces {
            let (s0, s1) = (
                from + (to - from) * k as f32 / pieces as f32,
                from + (to - from) * (k + 1) as f32 / pieces as f32,
            );
            let (a, toward) = on_wall(s0, low, off);
            let (b, _) = on_wall(s1, low, off);
            let (c, _) = on_wall(s1, high, off);
            let (d, _) = on_wall(s0, high, off);
            m.quad_facing(a, b, c, d, toward, color);
        }
    };
    for banner in banners() {
        let (fill, line) = banner.brand.ground();
        strip(
            &mut m,
            banner.from,
            banner.to,
            BANNER_LOW_M,
            BANNER_HIGH_M,
            GROUND_OFF_M,
            line,
        );
        if fill != line {
            const EDGE_M: f32 = 0.025;
            strip(
                &mut m,
                banner.from + EDGE_M,
                banner.to - EDGE_M,
                BANNER_LOW_M + EDGE_M,
                BANNER_HIGH_M - EDGE_M,
                GROUND_OFF_M + 0.003,
                fill,
            );
        }
        let margin = (BANNER_HIGH_M - BANNER_LOW_M) / 2.0;
        logo(&mut m, banner.brand, banner.from + margin);
        logo(&mut m, banner.brand, banner.to - margin);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_found_again_along_the_track_and_out_from_it() {
        let mut s = 0.0;
        while s < LAP_M {
            let station = station(s);
            for out in [-3.0, -0.5, 0.0, 2.0, 5.0, 9.0] {
                let p = station.inner + station.outward * out;
                let (along, from) = across(p.x, p.z);
                // Along: the same, but for a lap's end, which is its start.
                let gap = (along - s).abs();
                assert!(gap.min(LAP_M - gap) < 1e-3, "{s} {out}: {along}");
                assert!((from - out).abs() < 1e-3, "{s} {out}: {from}");
            }
            s += 1.7;
        }
    }

    #[test]
    fn a_camera_keeps_over_the_boards_and_out_of_the_track_over_its_wall() {
        let mut s = 0.0;
        while s < LAP_M {
            for d in [0.0, 1.0, 3.0, 5.0, WIDTH_M - 0.4] {
                let (on, _) = surface(s, d);
                assert!(camera_floor(on.x, on.z) >= on.y - 1e-3, "{s} {d}");
            }
            // Just out of the track: the wall's top and more.
            let station = station(s);
            let (edge, _) = surface(s, WIDTH_M);
            let out = edge + station.outward * 0.5;
            assert!(camera_floor(out.x, out.z) > edge.y + WALL_M, "{s}");
            s += 2.3;
        }
        // In the infield, the ground's height.
        assert!(camera_floor(0.0, 0.0).abs() < 0.2);
    }

    #[test]
    fn the_finish_line_is_where_the_server_s_virtual_laps_begin() {
        let said = rustine_net::ride::TRACK_FINISH_M;
        assert!((f64::from(finish_line_m()) - said).abs() < 1e-3, "{said}");
    }

    #[test]
    fn a_lap_draws_its_250_metres_at_lurenberg() {
        const METRES_A_DEGREE: f64 = 111_320.0;
        let east = METRES_A_DEGREE * LURENBERG.0.to_radians().cos();
        let metres = |a: (f64, f64), b: (f64, f64)| {
            ((b.0 - a.0) * METRES_A_DEGREE).hypot((b.1 - a.1) * east)
        };
        // Along the measurement line, metre by metre: the lap's length.
        let lap: f64 = (0..250)
            .map(|k| metres(position(f64::from(k), 0.0), position(f64::from(k + 1), 0.0)))
            .sum();
        assert!((lap - 250.0).abs() < 1.0, "{lap}");
        // The second lap is over the first, and nobody leaves the place.
        assert!(metres(position(10.0, 0.6), position(260.0, 0.6)) < 0.01);
        for k in 0..250 {
            let at = position(f64::from(k), WIDTH_M);
            assert!(metres(at, LURENBERG) < 100.0, "{k}");
        }
    }

    #[test]
    fn the_lap_closes() {
        let (a, b) = (station(0.0), station(LAP_M));
        assert!(a.inner.distance(b.inner) < 1e-3);
        assert!((2.0 * straight_m() + 2.0 * PI * RADIUS_M - LAP_M).abs() < 1e-3);
    }

    #[test]
    fn the_path_is_continuous() {
        let mut prev = station(0.0).inner;
        let mut s = 0.0;
        while s < LAP_M {
            s += 0.25;
            let here = station(s).inner;
            assert!(prev.distance(here) < 0.26, "jump at {s}");
            prev = here;
        }
    }

    #[test]
    fn directions_are_sane() {
        for i in 0..250 {
            let st = station(i as f32);
            assert!((st.forward.length() - 1.0).abs() < 1e-4);
            assert!(st.outward.y.abs() < 1e-6 && st.forward.dot(st.outward).abs() < 1e-4);
            // Outward points away from the infield.
            assert!(st.outward.dot(Vec3::new(st.inner.x, 0.0, st.inner.z)) >= -1e-3);
        }
    }

    #[test]
    fn banking_follows_the_bends() {
        let st = straight_m();
        assert!((station(st / 2.0).bank.to_degrees() - BANK_STRAIGHT_DEG).abs() < 1e-3);
        let apex = st + PI * RADIUS_M / 2.0;
        assert!((station(apex).bank.to_degrees() - BANK_BEND_DEG).abs() < 1e-3);
        let (top, _) = surface(apex, WIDTH_M);
        assert!((top.y - WIDTH_M * BANK_BEND_DEG.to_radians().sin()).abs() < 1e-3);
    }

    #[test]
    fn the_banking_comes_as_the_rules_have_it() {
        // The FFC's guide: the inner edge level, the banking brought up
        // and down no faster than a degree a metre on the whole and 2.5°
        // at most, on part of the straights too, the exit steeper.
        let st = straight_m();
        let bend = PI * RADIUS_M;
        let deg = |s: f32| station(s).bank.to_degrees();
        let mut s = 0.0;
        while s < LAP_M {
            assert!(surface(s, 0.0).0.y.abs() < 1e-6, "{s}");
            let rate = (deg(s + 0.1) - deg(s)).abs() / 0.1;
            assert!(rate <= 2.5, "{s}: {rate}°/m");
            s += 0.1;
        }
        for start in [st, 2.0 * st + bend] {
            // From the straights' banking to the bends' in no less than a
            // metre a degree, either way.
            let between =
                |s: &f32| deg(*s) > BANK_STRAIGHT_DEG + 1e-3 && deg(*s) < BANK_BEND_DEG - 1e-3;
            let up: Vec<f32> = (0..400)
                .map(|k| start - 10.0 + k as f32 * 0.1)
                .filter(between)
                .collect();
            let (first, last) = (up[0], up[up.len() - 1]);
            assert!(
                last - first >= BANK_BEND_DEG - BANK_STRAIGHT_DEG,
                "{first} {last}"
            );
            let end = start + bend;
            let down: Vec<f32> = (0..500)
                .map(|k| end - 30.0 + k as f32 * 0.1)
                .filter(between)
                .collect();
            let (first, last) = (down[0], down[down.len() - 1]);
            assert!(
                last - first >= BANK_BEND_DEG - BANK_STRAIGHT_DEG,
                "{first} {last}"
            );
            // Already up a little where the bend starts, still well up
            // where it ends; steeper going out than coming in.
            assert!(deg(start) > BANK_STRAIGHT_DEG + 1.0);
            assert!(deg(end) > deg(start) + 5.0);
            for k in -5..26 {
                let x = k as f32;
                assert!(deg(end - x) >= deg(start + x) - 1e-3, "{x}");
            }
        }
    }

    #[test]
    fn a_low_line_hardly_climbs_into_a_bend_a_high_one_more() {
        // How much a line rises from the straights to the bends, and how
        // steeply at most: a few centimetres along the measurement line,
        // under 2 % along the sprinters' line, more the higher it is.
        let climb = |d: f32| {
            let (mut low, mut high, mut steepest) = (f32::MAX, f32::MIN, 0.0f32);
            let mut was = surface(0.0, d).0.y;
            for k in 1..=2500 {
                let y = surface(k as f32 * 0.1, d).0.y;
                (low, high) = (low.min(y), high.max(y));
                steepest = steepest.max((y - was).abs() / 0.1);
                was = y;
            }
            (high - low, steepest)
        };
        let rise =
            |d: f32| d * (BANK_BEND_DEG.to_radians().sin() - BANK_STRAIGHT_DEG.to_radians().sin());
        let mut was = (0.0, 0.0);
        for (d, steepest_at_most) in [(0.2, 0.005), (0.85, 0.021), (2.45, 0.06), (WIDTH_M, 0.17)] {
            let (up, steepest) = climb(d);
            assert!((up - rise(d)).abs() < 0.01, "{d}: {up}");
            assert!(steepest < steepest_at_most, "{d}: {steepest}");
            assert!(up > was.0 && steepest > was.1, "{d}");
            was = (up, steepest);
        }
        assert!(climb(0.2).0 < 0.1 && climb(0.85).0 < 0.45);
    }

    #[test]
    fn surface_normals_point_up() {
        for i in 0..250 {
            let (_, n) = surface(i as f32, 3.0);
            assert!(n.y > 0.7 && (n.length() - 1.0).abs() < 1e-4);
        }
    }

    #[test]
    fn meshes_are_built() {
        assert!(track_mesh(&Palette::default()).triangle_count() > 1000);
        assert!(stand_mesh().triangle_count() > 100);
        assert!(banners_mesh().triangle_count() > 1000);
    }

    #[test]
    fn the_banners_line_the_straights_in_turn_but_over_the_finish_line() {
        let all = banners();
        assert!(all.len() >= 16, "{}", all.len());
        let finish = finish_line_m();
        for (k, banner) in all.iter().enumerate() {
            // Within a straight, where the wall is as straight as drawn.
            assert!(
                straights()
                    .iter()
                    .any(|s| banner.from >= *s && banner.to <= s + straight_m()),
                "{banner:?}"
            );
            // The wall drawn from its corners stays within a centimetre
            // of where the banner is laid, where the banking changes too.
            let corners = samples();
            for w in corners.windows(2) {
                let (s0, s1) = (w[0], w[1]);
                if s1 < banner.from || s0 > banner.to {
                    continue;
                }
                let (a, _) = surface(s0, WIDTH_M);
                let (b, _) = surface(s1, WIDTH_M);
                let (curve, _) = surface((s0 + s1) / 2.0, WIDTH_M);
                assert!(((a + b) / 2.0).distance(curve) < 0.01, "{banner:?} {s0}");
            }
            assert!(banner.to < finish - FINISH_CLEAR_M || banner.from > finish + FINISH_CLEAR_M);
            assert_eq!(banner.brand, Brand::ALL[k % Brand::ALL.len()]);
            if let Some(next) = all.get(k + 1) {
                assert!(next.from > banner.to);
            }
        }
        // Each brand as often, give or take one.
        let count = |brand| all.iter().filter(|b| b.brand == brand).count();
        for brand in Brand::ALL {
            assert!(
                count(Brand::Rustine).abs_diff(count(brand)) <= 1,
                "{brand:?}"
            );
        }
    }

    #[test]
    fn a_logo_reads_as_its_drawing_from_the_track() {
        // plextube's play sign points to the right of whoever looks at the
        // wall from the track: its tip (the drawing's x 22.5) further from
        // the logo's middle (16) than its back (12.5).
        let s = banners()
            .into_iter()
            .find(|b| b.brand == Brand::Plextube)
            .unwrap()
            .from
            + 1.0;
        let mut m = FlatMesh::new();
        logo(&mut m, Brand::Plextube, s);
        let (at, toward) = on_wall(s, 0.4, 0.0);
        let right = Vec3::Y.cross(toward);
        let along: Vec<f32> = m
            .faces()
            .filter(|(_, color)| *color == rgb(0xffffff))
            .flat_map(|(corners, _)| corners)
            .map(|p| (p - at).dot(right))
            .collect();
        let tip = along.iter().copied().fold(f32::MIN, f32::max);
        let back = along.iter().copied().fold(f32::MAX, f32::min);
        assert!(back < 0.0 && tip > -back * 1.5, "{tip} {back}");
    }

    #[test]
    fn a_banner_stands_in_front_of_the_wall_its_name_further() {
        // The wall's face between two of its corners, where it is furthest
        // inside its curve: a banner, its logos and its name stand off it.
        let mut tilted = 0;
        for banner in banners() {
            let (name, toward, right, letter) = name_at(&banner);
            assert!((toward.length() - 1.0).abs() < 1e-4 && toward.y.abs() < 1e-6);
            assert!((right.length() - 1.0).abs() < 1e-4 && right.dot(toward).abs() < 1e-4);
            // Written back along the track, as a rider looking at the wall
            // reads, tilted as the track's edge rises.
            let middle = (banner.from + banner.to) / 2.0;
            assert!(right.dot(station(middle).forward) < -0.95);
            let (a, _) = surface(middle + 0.5, WIDTH_M);
            let (b, _) = surface(middle - 0.5, WIDTH_M);
            assert!(
                (right.y - (b.y - a.y) / a.distance(b)).abs() < 5e-3,
                "{banner:?}"
            );
            if right.y.abs() > 0.02 {
                tilted += 1;
            }
            assert!(letter > 0.2);
            let (edge, _) = surface(middle, WIDTH_M);
            let off = (name - edge).dot(toward);
            assert!(off > 0.04, "{off}");
            // Over the track's edge, under the wall's top.
            assert!(name.y > edge.y + 0.2 && name.y < edge.y + 0.75);
        }
        // Those at the ends of the straights.
        assert!(tilted >= 4, "{tilted}");
    }
}
