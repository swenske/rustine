//! What a village is known by and what a rider reads by the road, as
//! `poi.rs` places them: a calvary, a statue of the Virgin, a wash house, a
//! war memorial; the sign of a mountain pass, a road's kilometre marker,
//! the sign of a cycle route. Each is drawn in its own frame, its front
//! towards +z, at the foot `at` and turned by `turn` (`life::pen`); what
//! it says is a [`Lettering`] for the game shell to write.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3};

use crate::geometry::{FlatMesh, rgb};
use crate::life::{dice, pen, pick};
use crate::poi::Lettering;
use crate::tr;

/// How wide a letter is, for each metre it is high (as `poi.rs` has it).
const LETTER_WIDE: f32 = 0.7;
const STONE: [u32; 4] = [0xc9c2b2, 0xd3ccbc, 0xbdb6a6, 0xd8d0bd];
const WHITE: u32 = 0xf4f2ec;
const DARK: u32 = 0x1e2124;
const POST: u32 = 0x9aa0a6;

/// Where a point of the model is, in the world.
fn place(at: Vec3, turn: f32, p: Vec3) -> Vec3 {
    at + Quat::from_rotation_y(turn) * p
}

/// A calvary: a cross of stone (or of iron) on three steps.
pub fn calvary(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let stone = pick(&STONE, k, 21);
    let mut p = pen(m, at, turn);
    // Three steps, the lowest going into the ground wherever it slopes.
    for (bottom, top, half) in [(-0.4, 0.25, 1.1f32), (0.25, 0.5, 0.85), (0.5, 0.75, 0.6)] {
        p.block(
            Vec3::new(0.0, (bottom + top) / 2.0, 0.0),
            Vec3::new(half, (top - bottom) / 2.0, half),
            stone,
        );
    }
    p.block(
        Vec3::new(0.0, 1.2, 0.0),
        Vec3::new(0.32, 0.45, 0.32),
        crate::geometry::mix(stone, rgb(0x8f8a80), 0.2),
    );
    if dice(k, 22) < 0.5 {
        // Of stone all through.
        p.block(Vec3::new(0.0, 2.85, 0.0), Vec3::new(0.13, 1.2, 0.13), stone);
        p.block(
            Vec3::new(0.0, 3.45, 0.0),
            Vec3::new(0.65, 0.12, 0.12),
            stone,
        );
    } else {
        // An iron cross on a stone shaft.
        let iron = rgb(0x2b2c2e);
        p.block(Vec3::new(0.0, 2.3, 0.0), Vec3::new(0.15, 0.65, 0.15), stone);
        p.block(Vec3::new(0.0, 3.55, 0.0), Vec3::new(0.04, 0.6, 0.04), iron);
        p.block(
            Vec3::new(0.0, 3.75, 0.0),
            Vec3::new(0.42, 0.035, 0.035),
            iron,
        );
    }
}

/// A statue on its pedestal: the Virgin, in white or in a blue mantle.
pub fn statue(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let stone = pick(&STONE, k, 23);
    let robe = pick(&[WHITE, 0xe9e4d8, 0xbcd0e6], k, 24);
    {
        let mut p = pen(m, at, turn);
        p.block(Vec3::new(0.0, 0.1, 0.0), Vec3::new(0.6, 0.35, 0.6), stone);
        p.block(Vec3::new(0.0, 1.05, 0.0), Vec3::new(0.38, 0.6, 0.38), stone);
        p.block(Vec3::new(0.0, 1.7, 0.0), Vec3::new(0.46, 0.05, 0.46), stone);
        p.ball(Vec3::new(0.0, 3.08, 0.02), 0.13, rgb(0xefe9dc));
    }
    m.cone(at + Vec3::Y * 1.75, 0.3, 1.3, 8, turn, robe);
    // Her hands joined in front.
    let hands = place(at, turn, Vec3::new(0.0, 2.55, 0.2));
    m.cuboid(
        hands,
        Vec3::new(0.05, 0.08, 0.05),
        Quat::from_rotation_y(turn),
        robe,
    );
}

/// A wash house: a basin of water under a roof of tiles that slopes to
/// the front, on posts, against a wall of stone at the back.
pub fn lavoir(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let stone = pick(&STONE, k, 25);
    let tiles = pick(&[0xa95e41, 0x9b5239, 0x8b5a45, 0x5d6470], k, 26);
    let wood = rgb(0x6e4a2e);
    let mut p = pen(m, at, turn);
    // The floor of stones, and the basin in it.
    p.block(
        Vec3::new(0.0, -0.25, 0.0),
        Vec3::new(3.0, 0.35, 2.2),
        crate::geometry::mix(stone, rgb(0x8f8a80), 0.25),
    );
    for (x, z, hx, hz) in [
        (0.0, 1.35, 2.25, 0.15),
        (0.0, -1.35, 2.25, 0.15),
        (2.1, 0.0, 0.15, 1.2),
        (-2.1, 0.0, 0.15, 1.2),
    ] {
        p.block(Vec3::new(x, 0.25, z), Vec3::new(hx, 0.25, hz), stone);
    }
    p.block(
        Vec3::new(0.0, 0.32, 0.0),
        Vec3::new(1.95, 0.02, 1.2),
        rgb(0x4f6f78),
    );
    // The wall at the back, its two ends, the posts at the front.
    p.block(Vec3::new(0.0, 1.5, -2.0), Vec3::new(3.0, 1.6, 0.2), stone);
    for x in [-2.85, 2.85] {
        p.block(Vec3::new(x, 0.6, -0.9), Vec3::new(0.15, 0.7, 1.1), stone);
    }
    for x in [-2.8, 0.0, 2.8] {
        p.block(Vec3::new(x, 1.2, 2.0), Vec3::new(0.11, 1.2, 0.11), wood);
    }
    p.block(Vec3::new(0.0, 2.42, 2.0), Vec3::new(3.0, 0.1, 0.12), wood);
    // The roof: from the top of the wall down past the posts.
    let (back, front) = (Vec3::new(0.0, 3.15, -2.3), Vec3::new(0.0, 2.45, 2.55));
    let slope = (front - back).normalize();
    let middle = (back + front) / 2.0;
    p.tilted(
        middle,
        Vec3::new(3.3, 0.08, (front - back).length() / 2.0),
        Quat::from_rotation_x(-slope.y.atan2(slope.z)),
        tiles,
    );
}

/// A war memorial: an obelisk on its plinth, on a step, behind four
/// posts and their chains.
pub fn memorial(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let stone = pick(&[0xd6d0c4, 0xcfc9bc, 0xbab4a8], k, 27);
    let iron = rgb(0x2b2c2e);
    {
        let mut p = pen(m, at, turn);
        p.block(Vec3::new(0.0, -0.1, 0.0), Vec3::new(1.25, 0.3, 1.25), stone);
        p.block(
            Vec3::new(0.0, 0.85, 0.0),
            Vec3::new(0.62, 0.65, 0.62),
            stone,
        );
        p.block(
            Vec3::new(0.0, 1.55, 0.0),
            Vec3::new(0.7, 0.06, 0.7),
            crate::geometry::mix(stone, rgb(0x8f8a80), 0.2),
        );
        p.block(Vec3::new(0.0, 2.6, 0.0), Vec3::new(0.36, 1.0, 0.36), stone);
        for x in [-1.75f32, 1.75] {
            for z in [-1.75f32, 1.75] {
                p.block(Vec3::new(x, 0.25, z), Vec3::new(0.08, 0.45, 0.08), iron);
            }
        }
    }
    m.cone(
        place(at, turn, Vec3::new(0.0, 3.6, 0.0)),
        0.5,
        0.55,
        4,
        turn + PI / 4.0,
        stone,
    );
    // The chains, from post to post.
    let corners = [(-1.75, -1.75), (1.75, -1.75), (1.75, 1.75), (-1.75, 1.75)];
    for n in 0..4 {
        let (a, b) = (corners[n], corners[(n + 1) % 4]);
        m.beam(
            place(at, turn, Vec3::new(a.0, 0.55, a.1)),
            place(at, turn, Vec3::new(b.0, 0.55, b.1)),
            0.035,
            iron,
        );
    }
}

/// A board on two posts, `wide` by `high`, its middle `up` above the
/// ground: a back of metal, a white border and its colour in front.
fn board(m: &mut FlatMesh, at: Vec3, turn: f32, wide: f32, high: f32, up: f32, face: u32) {
    let mut p = pen(m, at, turn);
    let (bottom, top) = (-0.3, up + high / 2.0 - 0.05);
    for x in [-wide * 0.38, wide * 0.38] {
        p.block(
            Vec3::new(x, (bottom + top) / 2.0, -0.04),
            Vec3::new(0.035, (top - bottom) / 2.0, 0.035),
            rgb(POST),
        );
    }
    p.block(
        Vec3::new(0.0, up, 0.0),
        Vec3::new(wide / 2.0 + 0.04, high / 2.0 + 0.04, 0.012),
        rgb(0x8c9196),
    );
    p.block(
        Vec3::new(0.0, up, 0.016),
        Vec3::new(wide / 2.0 + 0.035, high / 2.0 + 0.035, 0.004),
        rgb(WHITE),
    );
    p.block(
        Vec3::new(0.0, up, 0.022),
        Vec3::new(wide / 2.0, high / 2.0, 0.004),
        rgb(face),
    );
}

/// Words on a board: in the middle, `up` above the ground, as high as fits
/// `wide` up to `letter_m`.
fn words(
    at: Vec3,
    turn: f32,
    text: String,
    up: f32,
    wide: f32,
    letter_m: f32,
    ink: u32,
) -> Lettering {
    let chars = text.chars().count().max(1) as f32;
    Lettering {
        at: place(at, turn, Vec3::new(0.0, up, 0.03)),
        turn,
        letter_m: letter_m.min(wide / (chars * LETTER_WIDE)),
        text,
        ink,
        wide_m: wide,
    }
}

/// The sign at the top of a pass: its name and its height, in white on
/// brown.
pub fn pass_sign(
    m: &mut FlatMesh,
    at: Vec3,
    turn: f32,
    name: &str,
    altitude: Option<u32>,
) -> Vec<Lettering> {
    let (wide, high, up) = (2.0, 0.95, 2.0);
    board(m, at, turn, wide, high, up, 0x5a3a22);
    let mut out = vec![words(
        at,
        turn,
        name.to_string(),
        up + if altitude.is_some() { 0.17 } else { 0.0 },
        wide - 0.25,
        0.24,
        WHITE,
    )];
    if let Some(m) = altitude {
        out.push(words(
            at,
            turn,
            tr!("hud.pass_altitude", m = m),
            up - 0.22,
            wide - 0.5,
            0.15,
            WHITE,
        ));
    }
    out
}

/// A fire hydrant, as France's: a red post, its cap, its outlets either
/// side.
pub fn hydrant(m: &mut FlatMesh, at: Vec3, turn: f32) {
    let red = rgb(0xc8102e);
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 0.3, 0.0), Vec3::new(0.11, 0.6, 0.11), red);
    p.block(Vec3::new(0.0, 0.93, 0.0), Vec3::new(0.13, 0.04, 0.13), red);
    p.block(
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.07, 0.04, 0.07),
        rgb(0x9aa0a6),
    );
    for x in [-0.16, 0.16] {
        p.block(Vec3::new(x, 0.62, 0.0), Vec3::new(0.06, 0.05, 0.05), red);
    }
}

/// A post box, yellow, on its grey post: its slot and its plate to the
/// front (+z).
pub fn post_box(m: &mut FlatMesh, at: Vec3, turn: f32) {
    let yellow = rgb(0xf2c200);
    let mut p = pen(m, at, turn);
    p.block(
        Vec3::new(0.0, 0.2, 0.0),
        Vec3::new(0.05, 0.75, 0.05),
        rgb(POST),
    );
    p.block(
        Vec3::new(0.0, 1.15, 0.03),
        Vec3::new(0.22, 0.27, 0.15),
        yellow,
    );
    p.block(
        Vec3::new(0.0, 1.43, 0.03),
        Vec3::new(0.23, 0.02, 0.16),
        rgb(0x2f5fa8),
    );
    p.block(
        Vec3::new(0.0, 1.27, 0.185),
        Vec3::new(0.12, 0.012, 0.004),
        rgb(DARK),
    );
    p.block(
        Vec3::new(0.0, 1.0, 0.185),
        Vec3::new(0.1, 0.06, 0.004),
        rgb(0x2f5fa8),
    );
}

/// A bus stop: its pole and its board, the stop's name under it; and,
/// `sheltered`, its shelter behind, of glass under a roof, a bench in it.
/// Its front (+z) to the road.
pub fn bus_stop(
    m: &mut FlatMesh,
    at: Vec3,
    turn: f32,
    name: Option<&str>,
    sheltered: bool,
) -> Vec<Lettering> {
    let blue = 0x1f5fa8;
    let mut p = pen(m, at, turn);
    // Its pole beside the shelter, its board clear of the roof.
    let pole = Vec3::new(if sheltered { 1.5 } else { 0.9 }, 0.0, 0.25);
    p.block(
        pole + Vec3::new(0.0, 1.1, 0.0),
        Vec3::new(0.035, 1.4, 0.035),
        rgb(POST),
    );
    // Its boards on the pole's face, not through it.
    let face = pole + Vec3::new(0.0, 0.0, 0.035 + 0.025);
    p.block(
        face + Vec3::new(0.0, 2.3, 0.0),
        Vec3::new(0.25, 0.2, 0.02),
        rgb(blue),
    );
    p.block(
        face + Vec3::new(0.0, 1.85, -0.005),
        Vec3::new(0.25, 0.18, 0.015),
        rgb(WHITE),
    );
    if sheltered {
        let (glass, frame) = (rgb(0xb9cdd5), rgb(0x5b6168));
        // Its back and its sides of glass in a frame, its roof, its bench.
        p.block(
            Vec3::new(-0.6, 1.15, -0.65),
            Vec3::new(1.45, 1.05, 0.02),
            glass,
        );
        for x in [-2.05, 0.85] {
            p.block(Vec3::new(x, 1.15, -0.2), Vec3::new(0.02, 1.05, 0.45), glass);
            p.block(Vec3::new(x, 1.15, 0.25), Vec3::new(0.04, 1.15, 0.04), frame);
            p.block(
                Vec3::new(x, 1.15, -0.65),
                Vec3::new(0.04, 1.15, 0.04),
                frame,
            );
        }
        p.block(
            Vec3::new(-0.6, 2.33, -0.2),
            Vec3::new(1.6, 0.05, 0.6),
            frame,
        );
        p.block(
            Vec3::new(-0.6, 0.45, -0.45),
            Vec3::new(1.1, 0.03, 0.17),
            rgb(0x8a8f93),
        );
    }
    let mut out = vec![words(
        place(at, turn, face),
        turn,
        "BUS".to_string(),
        2.3,
        0.42,
        0.16,
        WHITE,
    )];
    if let Some(name) = name {
        out.push(words(
            place(at, turn, face),
            turn,
            name.to_string(),
            1.85,
            0.44,
            0.07,
            DARK,
        ));
    }
    out
}

/// A bend's balise (France's J4): a white chevron on blue, pointing right
/// (as its front, +z, is seen) where the road turns right, else left, on a
/// post.
pub fn bend_balise(m: &mut FlatMesh, at: Vec3, turn: f32, right: bool) {
    let (wide, high, up) = (0.5, 0.5, 1.25);
    let mut p = pen(m, at, turn);
    p.block(
        Vec3::new(0.0, (up - 0.3) / 2.0, -0.03),
        Vec3::new(0.03, (up + 0.3) / 2.0, 0.03),
        rgb(POST),
    );
    p.block(
        Vec3::new(0.0, up, 0.004),
        Vec3::new(wide / 2.0, high / 2.0, 0.004),
        rgb(0x8c9196),
    );
    p.block(
        Vec3::new(0.0, up, 0.011),
        Vec3::new(wide / 2.0 - 0.01, high / 2.0 - 0.01, 0.003),
        rgb(0x1b4f9c),
    );
    // Two arms meeting at its tip.
    let side = if right { 1.0 } else { -1.0 };
    let (tip, back, reach) = (0.12 * side, -0.1 * side, 0.16);
    let arm = Vec3::new(tip - back, -reach, 0.0);
    let angle = arm.y.atan2(arm.x);
    for (y, a) in [(1.0, angle), (-1.0, -angle)] {
        p.tilted(
            Vec3::new((tip + back) / 2.0, up + y * reach / 2.0, 0.016),
            Vec3::new(arm.length() / 2.0 + 0.03, 0.045, 0.003),
            Quat::from_rotation_z(a),
            rgb(WHITE),
        );
    }
}

/// How wide a plate or a sign is for a name, metres: so much a letter,
/// within bounds.
fn wide_for(name: &str, per_letter: f32, bounds: (f32, f32)) -> f32 {
    (0.2 + name.chars().count() as f32 * per_letter).clamp(bounds.0, bounds.1)
}

/// How wide a street's plate is for its name, metres.
pub fn street_plate_wide(name: &str) -> f32 {
    wide_for(name, 0.055, (0.5, 1.4))
}

/// A street's name on its plate at its corner, as France's villages have
/// them: white on blue, a white border, on a post as high as a wall's
/// plate would be. Its face (+z) to the road.
pub fn street_plate(m: &mut FlatMesh, at: Vec3, turn: f32, name: &str) -> Vec<Lettering> {
    let up = 2.3;
    pen(m, at, turn).block(
        Vec3::new(0.0, (up - 0.3) / 2.0, -0.03),
        Vec3::new(0.03, (up + 0.3) / 2.0, 0.03),
        rgb(POST),
    );
    plate(m, at + Vec3::Y * up, turn, name)
}

/// The same plate on the wall of the house at the corner: `middle` on the
/// wall's face, its face (+z) out of the wall.
pub fn street_plate_on_wall(
    m: &mut FlatMesh,
    middle: Vec3,
    turn: f32,
    name: &str,
) -> Vec<Lettering> {
    plate(m, middle, turn, name)
}

/// A street's plate, its middle `at`, its back against what holds it.
fn plate(m: &mut FlatMesh, at: Vec3, turn: f32, name: &str) -> Vec<Lettering> {
    let wide = street_plate_wide(name);
    let high = 0.24;
    let mut p = pen(m, at, turn);
    p.block(
        Vec3::new(0.0, 0.0, 0.008),
        Vec3::new(wide / 2.0, high / 2.0, 0.008),
        rgb(WHITE),
    );
    p.block(
        Vec3::new(0.0, 0.0, 0.014),
        Vec3::new(wide / 2.0 - 0.02, high / 2.0 - 0.02, 0.004),
        rgb(0x1f4e9c),
    );
    let mut written = words(at, turn, name.to_string(), 0.0, wide - 0.08, 0.1, WHITE);
    written.at = place(at, turn, Vec3::new(0.0, 0.0, 0.035));
    vec![written]
}

/// How wide a river's sign is for its name, metres.
pub fn river_sign_wide(name: &str) -> f32 {
    wide_for(name, 0.12, (0.8, 2.6))
}

/// A stream's or a river's name on its sign before the bridge, as France
/// has them: white on blue, on a post by the road.
pub fn river_sign(m: &mut FlatMesh, at: Vec3, turn: f32, name: &str) -> Vec<Lettering> {
    let wide = river_sign_wide(name);
    let (high, up) = (0.4, 1.9);
    board(m, at, turn, wide, high, up, 0x1f4e9c);
    vec![words(
        at,
        turn,
        name.to_string(),
        up,
        wide - 0.15,
        0.2,
        WHITE,
    )]
}

/// A house dug into a cliff, as the Seine's chalk has them: its front of
/// chalk at the foot of the rock, the rock behind it (the ground rises
/// there), a door, its windows, a chimney out of the hillside above. Its
/// front (+z) to the road.
pub fn troglodyte(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let chalk = pick(&[0xe6dfcc, 0xdcd4bd, 0xece6d6], k, 63);
    let (wood, glass) = (rgb(0x5a4430), rgb(0x2e3a48));
    let mut p = pen(m, at, turn);
    // The front, set into the hillside behind.
    p.block(Vec3::new(0.0, 2.0, -0.9), Vec3::new(3.5, 2.6, 0.9), chalk);
    p.block(
        Vec3::new(0.0, 4.55, -0.85),
        Vec3::new(3.6, 0.1, 0.95),
        crate::geometry::mix(chalk, rgb(0x8f8a80), 0.25),
    );
    // Its door, its windows.
    p.block(
        Vec3::new(-1.7, 1.05, 0.02),
        Vec3::new(0.5, 1.05, 0.04),
        wood,
    );
    for (x, y) in [(0.3, 1.55), (1.9, 1.55), (0.3, 3.3), (1.9, 3.3)] {
        p.block(Vec3::new(x, y, 0.02), Vec3::new(0.42, 0.5, 0.04), glass);
        p.block(
            Vec3::new(x, y - 0.56, 0.06),
            Vec3::new(0.5, 0.05, 0.08),
            chalk,
        );
    }
    // Its chimney, out of the hillside above.
    p.block(
        Vec3::new(2.4, 5.4, -2.2),
        Vec3::new(0.3, 1.1, 0.3),
        crate::geometry::mix(chalk, rgb(0xa0846a), 0.4),
    );
    // The rock it is dug into, behind it (where the ground rises, the
    // hill's own).
    let rock = pick(&[0xd9d2bf, 0xcfc7b2], k, 64);
    m.icosahedron(
        place(at, turn, Vec3::new(0.0, 2.2, -5.6)),
        Vec3::new(4.6, 3.8, 4.6),
        rock,
        crate::geometry::mix(rock, rgb(0x6f8a4a), 0.5),
    );
}

/// A park's name in two lines, split at the space nearest its middle.
fn two_lines(name: &str) -> (String, String) {
    let middle = name.chars().count() / 2;
    let split = name
        .char_indices()
        .filter(|(_, c)| *c == ' ')
        .map(|(at, _)| at)
        .min_by_key(|at| name[..*at].chars().count().abs_diff(middle));
    match split {
        Some(at) => (name[..at].to_string(), name[at + 1..].to_string()),
        None => (name.to_string(), String::new()),
    }
}

/// How wide a park's sign is for its name, metres.
pub fn park_sign_wide(name: &str) -> f32 {
    let (a, b) = two_lines(name);
    wide_for(if a.len() > b.len() { &a } else { &b }, 0.13, (1.4, 3.0))
}

/// A regional or a national park's sign where the road comes into it:
/// its name in white on brown, in two lines, on two posts.
pub fn park_sign(m: &mut FlatMesh, at: Vec3, turn: f32, name: &str) -> Vec<Lettering> {
    let wide = park_sign_wide(name);
    let (high, up) = (0.8, 1.9);
    board(m, at, turn, wide, high, up, 0x5b3b20);
    let (first, second) = two_lines(name);
    vec![
        words(at, turn, first, up + 0.17, wide - 0.2, 0.2, WHITE),
        words(at, turn, second, up - 0.17, wide - 0.2, 0.2, WHITE),
    ]
}

/// How wide a town's sign is for its name, metres.
pub fn town_sign_wide(name: &str) -> f32 {
    // Its name is in capitals, wider than most letters.
    (0.5 + name.chars().count() as f32 * 0.19).clamp(1.1, 3.2)
}

/// A town's sign where the road comes into it, as France has them: white,
/// bordered in red, its name in black capitals, on two posts; where the
/// road leaves it (`end`), the same barred in red from corner to corner.
pub fn town_sign(m: &mut FlatMesh, at: Vec3, turn: f32, name: &str, end: bool) -> Vec<Lettering> {
    let wide = town_sign_wide(name);
    let (high, up, red) = (0.56, 1.7, rgb(0xc8102e));
    let mut p = pen(m, at, turn);
    let (bottom, top) = (-0.3, up + high / 2.0 - 0.05);
    for x in [-wide * 0.38, wide * 0.38] {
        p.block(
            Vec3::new(x, (bottom + top) / 2.0, -0.04),
            Vec3::new(0.035, (top - bottom) / 2.0, 0.035),
            rgb(POST),
        );
    }
    p.block(
        Vec3::new(0.0, up, 0.0),
        Vec3::new(wide / 2.0 + 0.02, high / 2.0 + 0.02, 0.012),
        rgb(0x8c9196),
    );
    p.block(
        Vec3::new(0.0, up, 0.016),
        Vec3::new(wide / 2.0, high / 2.0, 0.004),
        red,
    );
    p.block(
        Vec3::new(0.0, up, 0.022),
        Vec3::new(wide / 2.0 - 0.05, high / 2.0 - 0.05, 0.004),
        rgb(WHITE),
    );
    if end {
        // Over the name, from its lower left to its upper right.
        let (w, h) = (wide - 0.1, high - 0.1);
        p.tilted(
            Vec3::new(0.0, up, 0.036),
            Vec3::new(w.hypot(h) / 2.0, 0.035, 0.003),
            Quat::from_rotation_z(h.atan2(w)),
            red,
        );
    }
    vec![words(
        at,
        turn,
        name.to_uppercase(),
        up,
        wide - 0.22,
        0.24,
        DARK,
    )]
}

/// The sign before a bridge worth its name: its name and how long and how
/// high it is, in white on brown, as a pass's.
pub fn bridge_sign(
    m: &mut FlatMesh,
    at: Vec3,
    turn: f32,
    name: &str,
    size: String,
) -> Vec<Lettering> {
    let (wide, high, up) = (2.0, 0.95, 2.0);
    board(m, at, turn, wide, high, up, 0x5a3a22);
    vec![
        words(
            at,
            turn,
            name.to_string(),
            up + 0.17,
            wide - 0.25,
            0.24,
            WHITE,
        ),
        words(at, turn, size, up - 0.22, wide - 0.3, 0.15, WHITE),
    ]
}

/// A cyclist's milestone on a climb, as on the cols of the Alps and the
/// Vosges: a white board on a post, a yellow band at its top with the
/// col's name when it has one, how far the summit is, and under it how
/// steep the next kilometre is and how high this one stands.
pub fn milestone(
    m: &mut FlatMesh,
    at: Vec3,
    turn: f32,
    name: Option<&str>,
    summit: String,
    facts: String,
) -> Vec<Lettering> {
    let (wide, high, up) = (0.7, 0.62, 1.15);
    board(m, at, turn, wide, high, up, WHITE);
    let mut p = pen(m, at, turn);
    // On the face, under the words.
    p.block(
        Vec3::new(0.0, up + high / 2.0 - 0.08, 0.025),
        Vec3::new(wide / 2.0, 0.08, 0.002),
        rgb(0xf0c419),
    );
    let mut out = Vec::new();
    if let Some(name) = name {
        out.push(words(
            at,
            turn,
            name.to_string(),
            up + high / 2.0 - 0.08,
            wide - 0.08,
            0.09,
            DARK,
        ));
    }
    out.push(words(at, turn, summit, up + 0.04, wide - 0.1, 0.12, DARK));
    out.push(words(at, turn, facts, up - 0.16, wide - 0.1, 0.09, DARK));
    out
}

/// A kilometre marker: a white stone with a cap the colour of its road
/// (yellow for a département's, red for a national road), its number on
/// the cap and the marker's below.
pub fn marker(
    m: &mut FlatMesh,
    at: Vec3,
    turn: f32,
    road: &str,
    number: Option<u32>,
) -> Vec<Lettering> {
    let cap = match road.chars().next() {
        Some('N') => 0xc8262c,
        Some('D') => 0xf0c419,
        _ => WHITE,
    };
    let mut p = pen(m, at, turn);
    p.block(
        Vec3::new(0.0, 0.2, 0.0),
        Vec3::new(0.23, 0.45, 0.13),
        rgb(WHITE),
    );
    p.block(
        Vec3::new(0.0, 0.76, 0.0),
        Vec3::new(0.23, 0.12, 0.135),
        rgb(cap),
    );
    p.block(
        Vec3::new(0.0, 0.9, 0.0),
        Vec3::new(0.16, 0.04, 0.135),
        rgb(cap),
    );
    let mut out = vec![words(at, turn, road.to_string(), 0.77, 0.4, 0.1, DARK)];
    out[0].at = place(at, turn, Vec3::new(0.0, 0.77, 0.14));
    if let Some(n) = number {
        let mut said = words(at, turn, n.to_string(), 0.42, 0.36, 0.14, DARK);
        said.at = place(at, turn, Vec3::new(0.0, 0.42, 0.135));
        out.push(said);
    }
    out
}

/// The sign of a cycle route: its number and a bicycle, in white on green.
pub fn cycle_sign(m: &mut FlatMesh, at: Vec3, turn: f32, number: &str) -> Vec<Lettering> {
    let (wide, high, up) = (0.62, 0.62, 2.0);
    board(m, at, turn, wide, high, up, 0x2e8b3d);
    // The bicycle: two wheels of eight bars, a frame.
    let white = rgb(WHITE);
    let pt = |x: f32, y: f32| place(at, turn, Vec3::new(x, up + y, 0.03));
    for cx in [-0.13f32, 0.13] {
        for n in 0..8 {
            let (a, b) = (n as f32 / 8.0 * TAU, (n + 1) as f32 / 8.0 * TAU);
            let r = 0.085;
            m.beam(
                pt(cx + r * a.cos(), -0.12 + r * a.sin()),
                pt(cx + r * b.cos(), -0.12 + r * b.sin()),
                0.018,
                white,
            );
        }
    }
    for (a, b) in [
        ((-0.13, -0.12), (-0.02, -0.03)),
        ((-0.02, -0.03), (0.1, -0.03)),
        ((0.1, -0.03), (0.13, -0.12)),
        ((-0.13, -0.12), (0.0, -0.12)),
        ((0.0, -0.12), (-0.02, -0.03)),
        ((0.0, -0.12), (0.1, -0.03)),
        ((0.1, -0.03), (0.08, 0.02)),
    ] {
        m.beam(pt(a.0, a.1), pt(b.0, b.1), 0.018, white);
    }
    vec![words(
        at,
        turn,
        number.to_string(),
        up + 0.14,
        wide - 0.1,
        0.16,
        WHITE,
    )]
}

/// The old tower of a transformer: a square tower of brick or render, its
/// door, its little roof, and the insulators where the wires came in.
pub fn transformer(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let walls = pick(&[0xa6563c, 0x9a4e37, 0xe2d8c3, 0xd8ccb0], k, 28);
    let roof = pick(&[0x8b5a45, 0x5d6470, 0xa95e41], k, 29);
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 3.6, 0.0), Vec3::new(1.3, 4.0, 1.3), walls);
    p.block(
        Vec3::new(0.0, 7.65, 0.0),
        Vec3::new(1.45, 0.08, 1.45),
        crate::geometry::mix(walls, rgb(0x6b6258), 0.3),
    );
    p.block(
        Vec3::new(0.0, 1.05, 1.31),
        Vec3::new(0.5, 1.05, 0.02),
        rgb(0x3f5a4a),
    );
    for x in [-0.6f32, 0.0, 0.6] {
        p.block(
            Vec3::new(x, 6.9, 1.42),
            Vec3::new(0.06, 0.12, 0.12),
            rgb(0x8a6a4a),
        );
    }
    m.cone(
        place(at, turn, Vec3::new(0.0, 7.73, 0.0)),
        1.95,
        1.1,
        4,
        turn + PI / 4.0,
        roof,
    );
}

/// The flags over a town hall's door: France's, out from the wall on two
/// poles, `out` the way out of the wall, `along` along it, reaching no
/// further out than `reach`.
pub fn flags(m: &mut FlatMesh, door: Vec3, out: Vec3, along: Vec3, reach: f32) {
    let pole = rgb(0xd8d5cf);
    for (side, colours) in [
        (-1.0f32, [0x2b4a9a, 0xf4f2ec, 0xd2302c]),
        (1.0, [0x2b4a9a, 0xf4f2ec, 0xd2302c]),
    ] {
        let foot = door + along * (side * 0.45) + Vec3::Y * 0.2;
        let tip = foot
            + (out * 1.6 + along * (side * 0.5) + Vec3::Y * 1.1).normalize()
                * (2.2 * reach / 1.6).min(2.2);
        m.beam(foot, tip, 0.05, pole);
        // The cloth hangs from the pole: three bands from the pole out.
        let reach = tip - foot;
        let hang = Vec3::NEG_Y * 0.75;
        for (n, colour) in colours.into_iter().enumerate() {
            let (a, b) = (
                foot + reach * (0.35 + 0.2 * n as f32),
                foot + reach * (0.55 + 0.2 * n as f32),
            );
            let face = reach.cross(Vec3::Y).normalize_or(Vec3::X);
            m.quad_both(a, b, b + hang, a + hang, face, rgb(colour));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_parks_name_goes_on_two_lines() {
        assert_eq!(
            two_lines("Parc naturel régional du Vexin français"),
            (
                "Parc naturel régional".to_string(),
                "du Vexin français".to_string()
            )
        );
        assert_eq!(
            two_lines("Cévennes"),
            ("Cévennes".to_string(), String::new())
        );
        let mut m = FlatMesh::new();
        let words = park_sign(&mut m, Vec3::ZERO, 0.0, "Parc national des Cévennes");
        assert_eq!(words.len(), 2);
        assert!(m.triangle_count() > 0);
    }
}
