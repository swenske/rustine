//! A city's towers of glass (`rustine_world::GlassTower`, Lumenstadt's):
//! a box of glass on the ground, its floors' spandrels in bands, a taller
//! one stepping back two thirds of the way up, a plant room on its roof;
//! from the evening its offices lit here and there in strips (glowing with
//! the windows, `route.rs`' `glowing`), and on some a ring of neon under
//! the roof in a colour of its own, glowing day and night (`World::neon`,
//! as the skyway's). The paving of the city's squares too: a garden's
//! tint 1 (a game that does not know it draws a garden).

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Cover, GlassTower, Route};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::life::dice;

/// A garden's tint: paved, a city's square.
pub const PLAZA: u8 = 1;
/// How high a floor is, metres.
const FLOOR_M: f32 = 3.6;
/// A tower this tall steps back, at so much of its height, to so much of
/// its width.
const STEPS_FROM_M: f32 = 90.0;
const STEP_AT: f32 = 0.66;
const STEP_TO: f32 = 0.72;
/// The Tour Lumen's look.
const LUMEN: u8 = 9;

/// The ground of a city's square, if a cell is one.
pub fn ground(cover: Cover, tint: u8) -> Option<u32> {
    (cover == Cover::Garden && tint == PLAZA).then_some(0x9a9b9f)
}

/// Whether a cell is paved: nothing grows there.
pub fn paved(cover: Cover, tint: u8) -> bool {
    ground(cover, tint).is_some()
}

/// A look's glass and its spandrels, and the colour of its neon if it has
/// one.
fn look(look: u8) -> (u32, u32, Option<u32>) {
    match look {
        0 => (0x5f7f9c, 0x4a6680, Some(0x3fe8ff)),
        1 => (0x739a98, 0x5a7c7a, None),
        2 => (0x868c96, 0x6b717b, Some(0xff4fd8)),
        3 => (0x9aaabb, 0x7f8e9e, None),
        4 => (0x56688a, 0x44536f, Some(0xffb347)),
        5 => (0xa89c84, 0x8c826e, None),
        LUMEN => (0x6f9fc8, 0x55809f, Some(0x9d6bff)),
        _ => (0x7a8592, 0x626c78, None),
    }
}

/// What a city's towers make: by day, lit from the evening, at night, and
/// their neon.
pub struct Towers {
    pub glass: FlatMesh,
    pub evening: FlatMesh,
    pub late: FlatMesh,
    pub neon: FlatMesh,
}

pub fn towers(route: &Route) -> Towers {
    let mut out = Towers {
        glass: FlatMesh::new(),
        evening: FlatMesh::new(),
        late: FlatMesh::new(),
        neon: FlatMesh::new(),
    };
    for (n, t) in route.towers.iter().enumerate() {
        tower(&mut out, route, t, n as u32);
    }
    out
}

/// A box of glass from `foot` up `high`, `half` its sizes, turned `turn`.
fn tower(out: &mut Towers, route: &Route, t: &GlassTower, n: u32) {
    let (glass, spandrel, neon) = look(t.look);
    let turn = Quat::from_rotation_y(-t.turn);
    let middle = Vec2::from(t.at);
    // Standing on the lowest of its ground.
    let half = Vec2::new(t.width, t.depth) / 2.0;
    let foot = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .iter()
        .map(|(a, b)| {
            let p = turn * Vec3::new(a * half.x, 0.0, b * half.y);
            route.grid.height(middle.x + p.x, middle.y + p.z)
        })
        .fold(f32::MAX, f32::min);
    let base = Vec3::new(middle.x, foot, middle.y);
    let top = route.grid.height(middle.x, middle.y) + t.height;
    let stepped = t.height > STEPS_FROM_M && t.look != LUMEN;
    let mut parts = vec![(
        foot - 1.0,
        if stepped {
            foot + t.height * STEP_AT
        } else {
            top
        },
        half,
    )];
    if stepped {
        parts.push((foot + t.height * STEP_AT, top, half * STEP_TO));
    }
    for (from, to, half) in &parts {
        block(out, base, turn, *from, *to, *half, glass, spandrel, n);
    }
    let (_, to, half) = parts[parts.len() - 1];
    // Its roof: a plant room, or the Tour Lumen's terrace.
    if t.look != LUMEN {
        out.glass.cuboid(
            base.with_y(to + 2.0),
            Vec3::new(half.x * 0.45, 2.0, half.y * 0.4),
            turn,
            rgb(0x8d9096),
        );
    }
    out.glass.quad_facing(
        base + turn * Vec3::new(-half.x, 0.0, -half.y) + Vec3::Y * (to - base.y),
        base + turn * Vec3::new(half.x, 0.0, -half.y) + Vec3::Y * (to - base.y),
        base + turn * Vec3::new(half.x, 0.0, half.y) + Vec3::Y * (to - base.y),
        base + turn * Vec3::new(-half.x, 0.0, half.y) + Vec3::Y * (to - base.y),
        Vec3::Y,
        rgb(if t.look == LUMEN { 0xb7b4ad } else { 0x7c8087 }),
    );
    // A ring of neon under its roof.
    if let Some(color) = neon {
        ring(
            &mut out.neon,
            base,
            turn,
            to - 1.6,
            to - 0.9,
            half * 1.002,
            rgb(color),
        );
    }
}

/// One box of a tower: its four faces of glass, its spandrels in bands
/// every other floor, and its offices lit in strips from the evening.
#[allow(clippy::too_many_arguments)]
fn block(
    out: &mut Towers,
    base: Vec3,
    turn: Quat,
    from: f32,
    to: f32,
    half: Vec2,
    glass: u32,
    spandrel: u32,
    n: u32,
) {
    let corner = |a: f32, b: f32, y: f32| {
        base + turn * Vec3::new(a * half.x, 0.0, b * half.y) + Vec3::Y * (y - base.y)
    };
    let faces = [
        ((-1.0f32, -1.0f32), (1.0f32, -1.0f32)),
        ((1.0, -1.0), (1.0, 1.0)),
        ((1.0, 1.0), (-1.0, 1.0)),
        ((-1.0, 1.0), (-1.0, -1.0)),
    ];
    for (f, ((a0, b0), (a1, b1))) in faces.iter().enumerate() {
        let outward = turn * Vec3::new((a0 + a1) / 2.0, 0.0, (b0 + b1) / 2.0).normalize();
        let shade = 0.94 + 0.12 * dice(n, f as u32 + 1);
        let face = crate::route::brighten(rgb(glass), shade);
        out.glass.quad_facing(
            corner(*a0, *b0, from),
            corner(*a1, *b1, from),
            corner(*a1, *b1, to),
            corner(*a0, *b0, to),
            outward,
            face,
        );
        // Bands, just proud of the glass.
        let proud = outward * 0.05;
        let mut y = from + 1.0 + 2.0 * FLOOR_M;
        while y + 0.9 < to {
            out.glass.quad_facing(
                corner(*a0, *b0, y) + proud,
                corner(*a1, *b1, y) + proud,
                corner(*a1, *b1, y + 0.9) + proud,
                corner(*a0, *b0, y + 0.9) + proud,
                outward,
                rgb(spandrel),
            );
            y += 2.0 * FLOOR_M;
        }
        // Offices lit: on every third floor or so a strip of windows.
        let lit = outward * 0.08;
        let mut floor = 0u32;
        let mut y = from + 2.2;
        while y + 1.6 < to {
            floor += 1;
            let roll = dice(n.wrapping_mul(97).wrapping_add(f as u32), floor);
            if roll < 0.45 {
                let start = dice(n ^ 0x51, floor * 4 + f as u32);
                let long = 0.15 + 0.55 * dice(n ^ 0x7a, floor * 4 + f as u32);
                let (s0, s1) = (start * (1.0 - long), start * (1.0 - long) + long);
                let at = |s: f32, y: f32| {
                    let (a, b) = (a0 + (a1 - a0) * s, b0 + (b1 - b0) * s);
                    corner(a, b, y) + lit
                };
                let target = if roll < 0.28 {
                    &mut out.evening
                } else {
                    &mut out.late
                };
                target.quad_facing(
                    at(s0, y),
                    at(s1, y),
                    at(s1, y + 1.5),
                    at(s0, y + 1.5),
                    outward,
                    mix(rgb(0xffe3a8), rgb(0xd8ecff), dice(n ^ 0x33, floor)),
                );
            }
            y += FLOOR_M * 1.5;
        }
    }
}

/// A band of neon round a box, from `low` to `high`.
fn ring(
    m: &mut FlatMesh,
    base: Vec3,
    turn: Quat,
    low: f32,
    high: f32,
    half: Vec2,
    color: [f32; 4],
) {
    let corner = |a: f32, b: f32, y: f32| {
        base + turn * Vec3::new(a * half.x, 0.0, b * half.y) + Vec3::Y * (y - base.y)
    };
    for ((a0, b0), (a1, b1)) in [
        ((-1.0f32, -1.0f32), (1.0f32, -1.0f32)),
        ((1.0, -1.0), (1.0, 1.0)),
        ((1.0, 1.0), (-1.0, 1.0)),
        ((-1.0, 1.0), (-1.0, -1.0)),
    ] {
        let outward = turn * Vec3::new((a0 + a1) / 2.0, 0.0, (b0 + b1) / 2.0).normalize();
        let proud = outward * 0.12;
        m.quad_facing(
            corner(a0, b0, low) + proud,
            corner(a1, b1, low) + proud,
            corner(a1, b1, high) + proud,
            corner(a0, b0, high) + proud,
            outward,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lumenstadt_s_towers_stand_lit_and_some_ringed_with_neon() {
        let route = Route::parse(&rustine_world::corridor::la_voie_celeste()).unwrap();
        let towers = towers(&route);
        assert!(
            towers.glass.triangle_count() > 20_000,
            "{}",
            towers.glass.triangle_count()
        );
        assert!(towers.evening.triangle_count() > 2_000);
        assert!(towers.late.triangle_count() > 1_000);
        assert!(towers.neon.triangle_count() > 100);
        // Fewer offices lit from the evening than in all.
        assert!(towers.evening.triangle_count() < towers.glass.triangle_count());
    }
}
