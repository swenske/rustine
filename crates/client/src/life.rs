//! Life around the road and the track: people out for a walk, some with
//! their dog, some for a run, cyclists on the tracks, cars on the other
//! roads and parked by the houses, tractors at work, cows, sheep and
//! horses in the meadows, roe deer by the woods, birds overhead and a bird
//! of prey higher, a squirrel or a rabbit across the road now and then,
//! an airliner across the sky ahead.
//!
//! None of it is in a route's file: it is placed from what the file says
//! of the land (meadows, fields, woods, houses, the other roads), the same
//! at every ride. Nothing ever stands or moves where a rider can ride:
//! what is parked or walks keeps to the verge, and cars keep to the other
//! roads. Beside the road each has a strip of its own (`Route::beside`):
//! people walk next to the road, cars are parked beyond them, and neither
//! is ever on the other's ground.
//!
//! What does not move (cows, parked cars, the people in the stand) goes
//! into the world's own meshes and costs nothing more to draw. What moves
//! is a few hundred small things at most, drawn from a handful of meshes.
//!
//! Model frame, as for a rider: forward is -Z, up is +Y, the origin is on
//! the ground.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use rustine_world::{Beside, Building, Climate, Cover, Line, Near, Route, Tree, Way, Ways};

use crate::Screen;
use crate::geometry::{BevyMesh, FlatMesh, mix, rgb};
use crate::ride::RiderPose;
use crate::route::{Course, VelodromeWorld};
use crate::scene::{MainCamera, RiderMaterial};
use crate::velodrome;

const SKIN: [u32; 3] = [0xf1c9a5, 0xd9a47c, 0x8d5a3b];
const HAIR: [u32; 4] = [0x3b2f2a, 0x6b4a2f, 0xc9a35a, 0xd8d5cf];
const COATS: [u32; 6] = [0xe07a5f, 0x3d405b, 0x81b29a, 0xf2cc8f, 0x5b7fa6, 0xb5546a];
const TROUSERS: [u32; 3] = [0x2f3e55, 0x4a4238, 0x6b6f7a];
const DOGS: [u32; 4] = [0x8a5a34, 0x2b2622, 0xe8dcc6, 0xb9a27d];
const PAINT: [u32; 7] = [
    0xf2f0ea, 0xb9bcc2, 0x4a4e57, 0xb23a3a, 0x3d5f8f, 0x23262b, 0xd9c9a3,
];
const TRACTORS: [u32; 3] = [0x3f7d3a, 0xc23b2e, 0x2f5f9e];
const TYRE: u32 = 0x24262a;
const GLASS: u32 = 0x33414f;

/// A number in [0, 1) from two others: the same every time.
pub(crate) fn dice(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca6b) ^ 0x4c69_6665;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

fn pick(colors: &[u32], a: u32, b: u32) -> [f32; 4] {
    rgb(colors[(dice(a, b) * colors.len() as f32) as usize % colors.len()])
}

/// Draws a model somewhere, turned some way: every block of it is given
/// in the model's own frame.
struct Pen<'a> {
    m: &'a mut FlatMesh,
    at: Vec3,
    turn: Quat,
}

impl Pen<'_> {
    fn block(&mut self, center: Vec3, half: Vec3, color: [f32; 4]) {
        self.m
            .cuboid(self.at + self.turn * center, half, self.turn, color);
    }

    fn tilted(&mut self, center: Vec3, half: Vec3, tilt: Quat, color: [f32; 4]) {
        self.m
            .cuboid(self.at + self.turn * center, half, self.turn * tilt, color);
    }

    fn ball(&mut self, center: Vec3, radius: f32, color: [f32; 4]) {
        let top = crate::geometry::mix(color, [1.0; 4], 0.12);
        // The solid's own points are 1.9 from its middle.
        let scale = Vec3::splat(radius / 1.9);
        self.m
            .icosahedron(self.at + self.turn * center, scale, color, top);
    }

    /// A wheel on an axle across the model: two boxes, one turned an
    /// eighth, make eight sides.
    fn wheel(&mut self, center: Vec3, radius: f32, width: f32) {
        let half = Vec3::new(width / 2.0, radius * 0.92, radius * 0.38);
        for eighth in 0..4 {
            let tilt = Quat::from_rotation_x(eighth as f32 * PI / 4.0);
            self.tilted(center, half, tilt, rgb(TYRE));
        }
    }
}

fn pen(m: &mut FlatMesh, at: Vec3, turn: f32) -> Pen<'_> {
    Pen {
        m,
        at,
        turn: Quat::from_rotation_y(turn),
    }
}

/// How high a walker's hips are: where the legs swing from.
const HIP: f32 = 0.82;

/// A person without legs: they come apart, to walk.
fn torso(p: &mut Pen, k: u32) {
    let (coat, skin) = (pick(&COATS, k, 1), pick(&SKIN, k, 2));
    p.block(Vec3::new(0.0, 1.12, 0.0), Vec3::new(0.19, 0.30, 0.11), coat);
    for side in [-1.0, 1.0] {
        p.block(
            Vec3::new(side * 0.245, 1.10, 0.0),
            Vec3::new(0.05, 0.28, 0.06),
            coat,
        );
    }
    p.ball(Vec3::new(0.0, 1.57, 0.0), 0.115, skin);
    // Hair, or a cap.
    p.block(
        Vec3::new(0.0, 1.655, 0.02),
        Vec3::new(0.10, 0.045, 0.11),
        pick(&HAIR, k, 3),
    );
}

/// One leg, hanging from the origin: the hip.
fn leg(p: &mut Pen, k: u32) {
    p.block(
        Vec3::new(0.0, -0.39, 0.0),
        Vec3::new(0.07, 0.39, 0.08),
        pick(&TROUSERS, k, 4),
    );
    p.block(
        Vec3::new(0.0, -0.79, -0.04),
        Vec3::new(0.07, 0.04, 0.13),
        rgb(0x2a2a2e),
    );
}

/// Somebody who stands, or sits when `seated`: all of a piece.
fn person(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32, seated: bool) {
    let drop = if seated { 0.36 } else { 0.0 };
    let mut p = pen(m, at - Vec3::Y * drop, turn);
    torso(&mut p, k);
    for side in [-0.09, 0.09] {
        if seated {
            // Thighs forward, shins down.
            let trousers = pick(&TROUSERS, k, 4);
            p.block(
                Vec3::new(side, HIP - 0.02, -0.2),
                Vec3::new(0.07, 0.07, 0.22),
                trousers,
            );
            p.block(
                Vec3::new(side, HIP - 0.24, -0.38),
                Vec3::new(0.065, 0.2, 0.07),
                trousers,
            );
        } else {
            let mut hip = Pen {
                m: &mut *p.m,
                at: p.at + p.turn * Vec3::new(side, HIP, 0.0),
                turn: p.turn,
            };
            leg(&mut hip, k);
        }
    }
}

/// A dog without legs, and the lead that goes up to a hand on its left.
fn dog_body(p: &mut Pen, k: u32, lead: Option<Vec3>) {
    let coat = pick(&DOGS, k, 5);
    p.block(Vec3::new(0.0, 0.40, 0.0), Vec3::new(0.10, 0.10, 0.28), coat);
    p.block(
        Vec3::new(0.0, 0.53, -0.33),
        Vec3::new(0.075, 0.08, 0.10),
        coat,
    );
    p.block(
        Vec3::new(0.0, 0.50, -0.45),
        Vec3::new(0.045, 0.04, 0.05),
        rgb(0x2b2622),
    );
    // Ears and a tail.
    for side in [-0.06, 0.06] {
        p.block(
            Vec3::new(side, 0.63, -0.30),
            Vec3::new(0.025, 0.04, 0.03),
            coat,
        );
    }
    p.tilted(
        Vec3::new(0.0, 0.55, 0.33),
        Vec3::new(0.025, 0.025, 0.12),
        Quat::from_rotation_x(0.9),
        coat,
    );
    if let Some(hand) = lead {
        let from = p.at + p.turn * Vec3::new(0.0, 0.5, -0.24);
        p.m.beam(from, p.at + p.turn * hand, 0.02, rgb(0x5a3c2a));
    }
}

/// A pair of a dog's legs, hanging from the origin.
fn dog_legs(p: &mut Pen, k: u32) {
    for side in [-0.07, 0.07] {
        p.block(
            Vec3::new(side, -0.15, 0.0),
            Vec3::new(0.03, 0.15, 0.035),
            pick(&DOGS, k, 5),
        );
    }
}

/// A cow, grazing or looking up.
fn cow(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let coats = [
        (0xf1ece2, 0x2e2a28),
        (0xf1ece2, 0x7a4a2c),
        (0x8a5a36, 0x6f4526),
        (0xe6d5b5, 0xcbb48d),
    ];
    let (base, patch) = coats[(dice(k, 6) * coats.len() as f32) as usize % coats.len()];
    let (base, patch) = (rgb(base), rgb(patch));
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 0.98, 0.0), Vec3::new(0.30, 0.31, 0.78), base);
    // Patches, a little proud of the hide.
    p.block(
        Vec3::new(0.0, 1.06, 0.28),
        Vec3::new(0.315, 0.2, 0.26),
        patch,
    );
    p.block(
        Vec3::new(0.12, 1.12, -0.42),
        Vec3::new(0.2, 0.185, 0.16),
        patch,
    );
    for (x, z) in [(-0.2, -0.58), (0.2, -0.58), (-0.2, 0.6), (0.2, 0.6)] {
        p.block(Vec3::new(x, 0.34, z), Vec3::new(0.065, 0.34, 0.07), base);
    }
    let grazing = dice(k, 7) < 0.6;
    let (neck, head) = if grazing {
        (Vec3::new(0.0, 0.62, -0.95), Vec3::new(0.0, 0.26, -1.12))
    } else {
        (Vec3::new(0.0, 1.22, -0.88), Vec3::new(0.0, 1.38, -1.08))
    };
    let tilt = Quat::from_rotation_x(if grazing { -0.9 } else { 0.5 });
    p.tilted(neck, Vec3::new(0.13, 0.15, 0.3), tilt, base);
    p.block(head, Vec3::new(0.13, 0.14, 0.2), patch);
    p.block(
        head + Vec3::new(0.0, -0.03, -0.2),
        Vec3::new(0.11, 0.09, 0.05),
        rgb(0xd9a79b),
    );
}

/// A post at the edge of a country road, as French and Spanish roads
/// have every fifty metres: white, a black band near the top, and a
/// reflector each way.
fn edge_post(m: &mut FlatMesh, at: Vec3, turn: f32) {
    let mut p = pen(m, at, turn);
    p.block(
        Vec3::new(0.0, 0.5, 0.0),
        Vec3::new(0.05, 0.5, 0.035),
        rgb(0xf0efe9),
    );
    p.block(
        Vec3::new(0.0, 0.86, 0.0),
        Vec3::new(0.052, 0.07, 0.037),
        rgb(0x26272a),
    );
    p.block(
        Vec3::new(0.0, 0.72, 0.0),
        Vec3::new(0.035, 0.03, 0.04),
        rgb(0xd9452b),
    );
}

/// A post of a paddock fence.
fn fence_post(m: &mut FlatMesh, at: Vec3) {
    m.cuboid(
        at + Vec3::Y * 0.55,
        Vec3::new(0.05, 0.55, 0.05),
        Quat::IDENTITY,
        rgb(0x8a6a48),
    );
}

/// A length of paddock fence: a post at `from`, and two rails to `to`.
fn fence(m: &mut FlatMesh, from: Vec3, to: Vec3) {
    fence_post(m, from);
    let across = (to - from).cross(Vec3::Y).normalize_or(Vec3::X);
    for high in [0.48, 0.92] {
        let (a, b) = (from + Vec3::Y * high, to + Vec3::Y * high);
        let rail = Vec3::Y * 0.05;
        m.quad_both(
            a - rail,
            b - rail,
            b + rail,
            a + rail,
            across,
            rgb(0x9c7b55),
        );
    }
}

/// A round bale of hay, lying on its side: eight faces round, as a
/// wheel is drawn.
fn bale(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let straw = mix(rgb(0xd8b45e), rgb(0xb89048), dice(k, 85));
    let mut p = pen(m, at, turn);
    let half = Vec3::new(0.62, 0.72 * 0.92, 0.72 * 0.38);
    for eighth in 0..4 {
        let tilt = Quat::from_rotation_x(eighth as f32 * PI / 4.0);
        p.tilted(Vec3::Y * 0.7, half, tilt, straw);
    }
}

/// A car: its paint, and whether its lamps are painted on (a car that is
/// parked) or left to lights that shine (one that drives).
fn car(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32, lamps: bool) {
    let paint = pick(&PAINT, k, 8);
    let mut p = pen(m, at, turn);
    p.block(
        Vec3::new(0.0, 0.56, 0.0),
        Vec3::new(0.86, 0.27, 2.05),
        paint,
    );
    p.block(
        Vec3::new(0.0, 1.02, 0.2),
        Vec3::new(0.76, 0.21, 1.05),
        rgb(GLASS),
    );
    p.block(
        Vec3::new(0.0, 1.25, 0.2),
        Vec3::new(0.78, 0.035, 1.0),
        paint,
    );
    // Pillars at the corners of the cabin.
    for (x, z) in [(-0.74, -0.82), (0.74, -0.82), (-0.74, 1.22), (0.74, 1.22)] {
        p.block(Vec3::new(x, 1.02, z), Vec3::new(0.04, 0.21, 0.04), paint);
    }
    for (x, z) in [(-0.84, -1.3), (0.84, -1.3), (-0.84, 1.3), (0.84, 1.3)] {
        p.wheel(Vec3::new(x, 0.33, z), 0.34, 0.2);
    }
    if lamps {
        for x in [-0.6, 0.6] {
            p.block(
                Vec3::new(x, 0.62, -2.06),
                Vec3::new(0.17, 0.08, 0.02),
                rgb(0xf6efd2),
            );
            p.block(
                Vec3::new(x, 0.66, 2.06),
                Vec3::new(0.17, 0.07, 0.02),
                rgb(0xa3262a),
            );
        }
    }
}

/// The lamps of a car that drives, front and rear: each in a mesh of its
/// own, for a material that shines.
fn headlamps() -> FlatMesh {
    let mut m = FlatMesh::new();
    let mut p = pen(&mut m, Vec3::ZERO, 0.0);
    for x in [-0.6, 0.6] {
        p.block(
            Vec3::new(x, 0.62, -2.07),
            Vec3::new(0.17, 0.08, 0.02),
            [1.0; 4],
        );
    }
    m
}

fn rear_lamps() -> FlatMesh {
    let mut m = FlatMesh::new();
    let mut p = pen(&mut m, Vec3::ZERO, 0.0);
    for x in [-0.6, 0.6] {
        p.block(
            Vec3::new(x, 0.66, 2.07),
            Vec3::new(0.17, 0.07, 0.02),
            [1.0; 4],
        );
    }
    m
}

fn tractor(m: &mut FlatMesh, k: u32) {
    let paint = pick(&TRACTORS, k, 9);
    let mut p = pen(m, Vec3::ZERO, 0.0);
    // The bonnet, the cab and its roof.
    p.block(
        Vec3::new(0.0, 1.22, -0.95),
        Vec3::new(0.38, 0.33, 0.85),
        paint,
    );
    p.block(Vec3::new(0.0, 0.9, 0.3), Vec3::new(0.5, 0.25, 0.75), paint);
    p.block(
        Vec3::new(0.0, 1.75, 0.45),
        Vec3::new(0.52, 0.55, 0.6),
        rgb(GLASS),
    );
    p.block(Vec3::new(0.0, 2.34, 0.45), Vec3::new(0.6, 0.05, 0.7), paint);
    p.block(
        Vec3::new(0.3, 1.95, -1.3),
        Vec3::new(0.04, 0.4, 0.04),
        rgb(0x3a3a3d),
    );
    for x in [-0.72, 0.72] {
        p.wheel(Vec3::new(x, 0.82, 0.55), 0.84, 0.42);
        p.wheel(Vec3::new(x * 0.9, 0.5, -1.45), 0.5, 0.28);
    }
    // What it pulls: a harrow, close to the ground.
    p.block(
        Vec3::new(0.0, 0.5, 1.75),
        Vec3::new(0.06, 0.06, 0.55),
        rgb(0x3a3a3d),
    );
    p.block(
        Vec3::new(0.0, 0.32, 2.5),
        Vec3::new(1.7, 0.1, 0.35),
        rgb(0x8a3b2c),
    );
}

fn bird_body(color: [f32; 4]) -> FlatMesh {
    let mut m = FlatMesh::new();
    let mut p = pen(&mut m, Vec3::ZERO, 0.0);
    p.block(Vec3::ZERO, Vec3::new(0.06, 0.05, 0.2), color);
    p.block(
        Vec3::new(0.0, 0.01, 0.26),
        Vec3::new(0.08, 0.012, 0.09),
        color,
    );
    m
}

/// A right wing, from the origin: the left one is its mirror.
fn wing(color: [f32; 4]) -> FlatMesh {
    let mut m = FlatMesh::new();
    let (root_front, root_back) = (Vec3::new(0.0, 0.0, -0.14), Vec3::new(0.0, 0.0, 0.12));
    let (tip_front, tip_back) = (Vec3::new(0.62, 0.0, -0.02), Vec3::new(0.56, 0.0, 0.1));
    m.quad_both(root_front, tip_front, tip_back, root_back, Vec3::Y, color);
    m
}

fn squirrel() -> FlatMesh {
    let coat = rgb(0xa4522a);
    let mut m = FlatMesh::new();
    let mut p = pen(&mut m, Vec3::ZERO, 0.0);
    p.block(Vec3::new(0.0, 0.1, 0.0), Vec3::new(0.05, 0.055, 0.11), coat);
    p.block(
        Vec3::new(0.0, 0.17, -0.13),
        Vec3::new(0.04, 0.04, 0.05),
        coat,
    );
    // The tail, up and over the back.
    p.tilted(
        Vec3::new(0.0, 0.22, 0.13),
        Vec3::new(0.04, 0.12, 0.045),
        Quat::from_rotation_x(-0.5),
        rgb(0xc06a36),
    );
    m
}

/// A sheep, grazing: a woolly body, a dark face, thin dark legs.
fn sheep(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let wool = mix(rgb(0xece6d8), rgb(0xd4cbb8), dice(k, 61));
    let dark = rgb(0x2e2a28);
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 0.62, 0.0), Vec3::new(0.24, 0.22, 0.42), wool);
    p.block(Vec3::new(0.0, 0.74, 0.1), Vec3::new(0.25, 0.14, 0.26), wool);
    for (x, z) in [(-0.13, -0.28), (0.13, -0.28), (-0.13, 0.3), (0.13, 0.3)] {
        p.block(Vec3::new(x, 0.2, z), Vec3::new(0.035, 0.2, 0.04), dark);
    }
    let grazing = dice(k, 62) < 0.65;
    let head = if grazing {
        Vec3::new(0.0, 0.32, -0.58)
    } else {
        Vec3::new(0.0, 0.78, -0.52)
    };
    p.block(head, Vec3::new(0.08, 0.1, 0.13), dark);
}

/// A horse: tall, long-legged, its mane and tail darker.
fn horse(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let coats = [0x7a4a2c, 0x3a2a22, 0xa0703e, 0xd9cbb5, 0x5a3c28];
    let coat = rgb(coats[(dice(k, 63) * coats.len() as f32) as usize % coats.len()]);
    let mane = mix(coat, rgb(0x1c1714), 0.6);
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 1.32, 0.0), Vec3::new(0.27, 0.3, 0.82), coat);
    for (x, z) in [(-0.17, -0.6), (0.17, -0.6), (-0.17, 0.62), (0.17, 0.62)] {
        p.block(Vec3::new(x, 0.55, z), Vec3::new(0.065, 0.55, 0.075), coat);
        p.block(Vec3::new(x, 0.05, z), Vec3::new(0.07, 0.05, 0.08), mane);
    }
    let grazing = dice(k, 64) < 0.6;
    let (neck, head, tilt) = if grazing {
        (
            Vec3::new(0.0, 0.95, -1.05),
            Vec3::new(0.0, 0.4, -1.25),
            -0.8,
        )
    } else {
        (Vec3::new(0.0, 1.75, -0.95), Vec3::new(0.0, 2.05, -1.2), 0.6)
    };
    p.tilted(
        neck,
        Vec3::new(0.13, 0.18, 0.42),
        Quat::from_rotation_x(tilt),
        coat,
    );
    p.tilted(
        head,
        Vec3::new(0.11, 0.13, 0.3),
        Quat::from_rotation_x(tilt * 0.6),
        coat,
    );
    p.tilted(
        Vec3::new(0.0, 1.15, 0.92),
        Vec3::new(0.06, 0.38, 0.06),
        Quat::from_rotation_x(0.35),
        mane,
    );
}

/// A roe deer at the edge of a wood: slim, on thin legs, a pale rump.
fn deer(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let coat = mix(rgb(0x8a5a34), rgb(0xa06a3e), dice(k, 65));
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 0.92, 0.0), Vec3::new(0.15, 0.18, 0.46), coat);
    p.block(
        Vec3::new(0.0, 0.95, 0.47),
        Vec3::new(0.13, 0.12, 0.03),
        rgb(0xeee6d8),
    );
    for (x, z) in [(-0.09, -0.36), (0.09, -0.36), (-0.09, 0.36), (0.09, 0.36)] {
        p.block(Vec3::new(x, 0.38, z), Vec3::new(0.03, 0.38, 0.035), coat);
    }
    let grazing = dice(k, 66) < 0.5;
    let (neck, head, tilt) = if grazing {
        (Vec3::new(0.0, 0.62, -0.58), Vec3::new(0.0, 0.3, -0.7), -0.9)
    } else {
        (Vec3::new(0.0, 1.25, -0.52), Vec3::new(0.0, 1.5, -0.62), 0.5)
    };
    p.tilted(
        neck,
        Vec3::new(0.07, 0.1, 0.24),
        Quat::from_rotation_x(tilt),
        coat,
    );
    p.block(head, Vec3::new(0.07, 0.08, 0.15), coat);
}

/// A rabbit, grey-brown with a white scut.
fn rabbit() -> FlatMesh {
    let coat = rgb(0x8f7d66);
    let mut m = FlatMesh::new();
    let mut p = pen(&mut m, Vec3::ZERO, 0.0);
    p.block(Vec3::new(0.0, 0.1, 0.0), Vec3::new(0.065, 0.07, 0.12), coat);
    p.block(
        Vec3::new(0.0, 0.17, -0.12),
        Vec3::new(0.045, 0.045, 0.06),
        coat,
    );
    for x in [-0.025, 0.025] {
        p.tilted(
            Vec3::new(x, 0.26, -0.11),
            Vec3::new(0.012, 0.06, 0.02),
            Quat::from_rotation_x(0.3),
            coat,
        );
    }
    p.block(
        Vec3::new(0.0, 0.13, 0.13),
        Vec3::new(0.03, 0.03, 0.02),
        rgb(0xf2efe8),
    );
    m
}

/// An airliner, a few thousand metres up, at night: a grey shape whose
/// lights are what shows (red on the left wingtip, green on the right,
/// white at the tail), brighter than a colour goes so that they glow.
fn airliner() -> FlatMesh {
    let body = rgb(0x8a929e);
    let wings = rgb(0x7c848f);
    let mut m = FlatMesh::new();
    m.beam(
        Vec3::new(0.0, 0.0, -19.0),
        Vec3::new(0.0, 0.0, 19.0),
        3.8,
        body,
    );
    for side in [-1.0, 1.0] {
        m.quad_both(
            Vec3::new(side * 1.5, 0.0, -4.0),
            Vec3::new(side * 17.0, 0.5, 5.0),
            Vec3::new(side * 17.0, 0.5, 7.5),
            Vec3::new(side * 1.5, 0.0, 3.5),
            Vec3::Y,
            wings,
        );
        m.quad_both(
            Vec3::new(side * 1.0, 0.5, 15.0),
            Vec3::new(side * 6.0, 0.8, 18.0),
            Vec3::new(side * 6.0, 0.8, 19.5),
            Vec3::new(side * 1.0, 0.5, 18.5),
            Vec3::Y,
            wings,
        );
        let light = if side < 0.0 {
            [6.0, 0.35, 0.25, 1.0]
        } else {
            [0.35, 5.0, 0.9, 1.0]
        };
        m.cuboid(
            Vec3::new(side * 17.0, 0.5, 6.2),
            Vec3::splat(1.6),
            Quat::IDENTITY,
            light,
        );
    }
    m.cuboid(
        Vec3::new(0.0, 0.6, 19.8),
        Vec3::splat(1.4),
        Quat::IDENTITY,
        [5.0, 5.0, 5.0, 1.0],
    );
    m.quad_both(
        Vec3::new(0.0, 1.5, 14.0),
        Vec3::new(0.0, 7.0, 18.0),
        Vec3::new(0.0, 7.0, 19.5),
        Vec3::new(0.0, 1.5, 19.0),
        Vec3::X,
        rgb(0x3d5f8f),
    );
    m
}

/// The flash an airliner gives every second or so, on its back.
fn strobe() -> FlatMesh {
    let mut m = FlatMesh::new();
    m.cuboid(
        Vec3::new(0.0, 2.8, 1.0),
        Vec3::splat(1.6),
        Quat::IDENTITY,
        [9.0, 9.0, 9.0, 1.0],
    );
    m
}

/// A small aeroplane of the kind that flies over the country by day: a
/// high wing, one propeller, white with a red stripe. Its nose is
/// towards -Z, as an airliner's.
fn light_aircraft() -> FlatMesh {
    let white = rgb(0xf1efe9);
    let stripe = rgb(0xb5342c);
    let glass = rgb(0x46566b);
    let dark = rgb(0x3a3a3a);
    let mut m = FlatMesh::new();
    m.beam(
        Vec3::new(0.0, 0.0, -3.6),
        Vec3::new(0.0, 0.0, 0.6),
        1.25,
        white,
    );
    m.beam(
        Vec3::new(0.0, 0.15, 0.6),
        Vec3::new(0.0, 0.3, 4.0),
        0.6,
        white,
    );
    m.cuboid(
        Vec3::new(0.0, 0.35, -1.6),
        Vec3::new(0.64, 0.25, 0.7),
        Quat::IDENTITY,
        glass,
    );
    m.cuboid(
        Vec3::new(0.0, -0.1, -1.0),
        Vec3::new(0.64, 0.08, 2.6),
        Quat::IDENTITY,
        stripe,
    );
    // The engine's cowling and the propeller.
    m.cuboid(
        Vec3::new(0.0, 0.0, -3.75),
        Vec3::new(0.5, 0.45, 0.2),
        Quat::IDENTITY,
        dark,
    );
    m.cuboid(
        Vec3::new(0.0, 0.0, -3.98),
        Vec3::new(0.08, 0.95, 0.03),
        Quat::IDENTITY,
        dark,
    );
    for side in [-1.0, 1.0] {
        // The wing over the cabin, its strut, the tailplane and a wheel.
        m.quad_both(
            Vec3::new(side * 0.5, 0.7, -2.2),
            Vec3::new(side * 5.5, 0.85, -2.1),
            Vec3::new(side * 5.5, 0.85, -0.9),
            Vec3::new(side * 0.5, 0.7, -0.6),
            Vec3::Y,
            white,
        );
        m.beam(
            Vec3::new(side * 0.6, -0.4, -1.4),
            Vec3::new(side * 2.6, 0.75, -1.5),
            0.08,
            white,
        );
        m.quad_both(
            Vec3::new(side * 0.2, 0.3, 3.2),
            Vec3::new(side * 1.8, 0.3, 3.4),
            Vec3::new(side * 1.8, 0.3, 4.0),
            Vec3::new(side * 0.2, 0.3, 4.1),
            Vec3::Y,
            white,
        );
        m.cuboid(
            Vec3::new(side * 0.9, -0.9, -1.2),
            Vec3::new(0.12, 0.25, 0.25),
            Quat::IDENTITY,
            dark,
        );
    }
    m.quad_both(
        Vec3::new(0.0, 0.5, 3.0),
        Vec3::new(0.0, 1.9, 3.7),
        Vec3::new(0.0, 1.9, 4.2),
        Vec3::new(0.0, 0.5, 4.2),
        Vec3::X,
        stripe,
    );
    m
}

/// The trail an aeroplane leaves behind it (towards +Z) from each of
/// `from`: `length` metres, from `wide` to `wider` across, as thick as
/// `opacity` by the aeroplane and thinning out to nothing at its end. A
/// flat ribbon and a standing one, so that one is seen from wherever,
/// even from nearly the same height.
fn trail(from: &[Vec3], length: f32, wide: f32, wider: f32, color: u32, opacity: f32) -> FlatMesh {
    const PIECES: u32 = 14;
    let mut m = FlatMesh::new();
    for start in from {
        for n in 0..PIECES {
            let (t0, t1) = (n as f32 / PIECES as f32, (n + 1) as f32 / PIECES as f32);
            let (a, b) = (
                *start + Vec3::Z * length * t0,
                *start + Vec3::Z * length * t1,
            );
            let (w0, w1) = (
                (wide + (wider - wide) * t0) / 2.0,
                (wide + (wider - wide) * t1) / 2.0,
            );
            let mut shade = rgb(color);
            shade[3] = opacity * (1.0 - (t0 + t1) / 2.0).powf(1.6);
            for (across, toward) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::X)] {
                m.quad_both(
                    a - across * w0,
                    a + across * w0,
                    b + across * w1,
                    b - across * w1,
                    toward,
                    shade,
                );
            }
        }
    }
    m
}

/// A line to go along: its points, and how far along it each one is.
pub struct Path {
    points: Vec<Vec3>,
    at: Vec<f32>,
    /// A ring: its end is its start, and going along it never turns back.
    closed: bool,
}

impl Path {
    pub(crate) fn new(points: Vec<Vec3>) -> Option<Self> {
        let mut at = Vec::with_capacity(points.len());
        let mut so_far = 0.0;
        for (k, point) in points.iter().enumerate() {
            if k > 0 {
                so_far += point.distance(points[k - 1]);
            }
            at.push(so_far);
        }
        let closed = points.len() > 3 && points[0].distance(points[points.len() - 1]) < 1.5;
        (points.len() >= 2 && so_far > 1.0).then_some(Self { points, at, closed })
    }

    pub(crate) fn length(&self) -> f32 {
        *self.at.last().unwrap_or(&0.0)
    }

    /// Where the line is `s` metres along, and which way it goes there.
    pub(crate) fn sample(&self, s: f32) -> (Vec3, Vec3) {
        let s = s.clamp(0.0, self.length());
        let k = self
            .at
            .partition_point(|at| *at <= s)
            .clamp(1, self.points.len() - 1);
        let (a, b) = (self.points[k - 1], self.points[k]);
        let span = (self.at[k] - self.at[k - 1]).max(1e-3);
        let position = a.lerp(b, (s - self.at[k - 1]) / span);
        (position, (b - a).normalize_or(Vec3::NEG_Z))
    }
}

/// Something that goes along a line, to its end and back, keeping to its
/// right of it.
#[derive(Component)]
struct Traveller {
    path: Arc<Path>,
    /// Metres along the line.
    s: f32,
    /// Metres a second; negative on the way back.
    speed: f32,
    /// How far to its right of the line it keeps.
    right: f32,
}

/// A leg, or a pair of them: swings from where it hangs.
#[derive(Component)]
struct Swing {
    /// Radians a second.
    rate: f32,
    reach: f32,
    phase: f32,
}

/// A wing: beats around the body's long axis.
#[derive(Component)]
struct Flap {
    side: f32,
    rate: f32,
    phase: f32,
}

/// A bird that turns around a place in the sky.
#[derive(Component)]
struct Circling {
    centre: Vec3,
    radius: f32,
    /// Radians a second.
    turn: f32,
    phase: f32,
}

/// A squirrel that waits by the road and crosses it when somebody comes.
#[derive(Component)]
struct Dasher {
    from: Vec3,
    to: Vec3,
    /// How far across it is, from 0 to 1; none while it waits.
    run: Option<f32>,
    /// Across, it stays there until the rider who sent it has gone.
    resting: bool,
}

impl Dasher {
    fn new(from: Vec3, to: Vec3) -> Self {
        Self {
            from,
            to,
            run: None,
            resting: false,
        }
    }

    /// Goes on for `dt` seconds with the rider at `rider`: where it is, and
    /// whether it has just come across.
    fn step(&mut self, rider: Vec3, dt: f32) -> (Vec3, bool) {
        let away = rider.distance(self.from);
        let Some(run) = self.run else {
            if self.resting {
                self.resting = away < 40.0;
            } else if (14.0..34.0).contains(&away) {
                // Somebody is coming, and is not here yet: off it goes.
                self.run = Some(0.0);
            }
            return (self.from, false);
        };
        let across = self.from.distance(self.to).max(1.0);
        let run = (run + 5.5 * dt / across).min(1.0);
        let hop = (run * across * 4.0).sin().abs() * 0.14;
        let at = self.from.lerp(self.to, run) + Vec3::Y * hop;
        if run < 1.0 {
            self.run = Some(run);
            return (at, false);
        }
        // It waits on the other side for the next one, not for this rider.
        (self.from, self.to) = (self.to, self.from);
        self.run = None;
        self.resting = rider.distance(self.from) < 40.0;
        (self.from, true)
    }
}

/// What crosses the sky: a small aeroplane by day, an airliner at night,
/// when its lights are what is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Craft {
    Light,
    Airliner,
}

impl Craft {
    const ALL: [Self; 2] = [Self::Light, Self::Airliner];

    /// The one that flies at this darkness (`Daylight::night`).
    fn at(night: f32) -> Self {
        if night > 0.5 {
            Self::Airliner
        } else {
            Self::Light
        }
    }

    /// How far ahead of the camera it passes and how far it flies,
    /// metres, how long that takes, seconds, and how much larger than
    /// life it is drawn: at its distance an airliner is a few pixels.
    /// All of it inside the sky (`daylight::SKY_M` around).
    fn flight(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Light => (800.0, 2000.0, 60.0, 3.5),
            Self::Airliner => (3200.0, 6000.0, 150.0, 1.8),
        }
    }
}

/// Which craft a mesh of the sky is.
#[derive(Component)]
struct Shows(Craft);

/// A light that flashes: lit for `lit` seconds every `every`.
#[derive(Component)]
struct Blink {
    every: f32,
    lit: f32,
}

/// What flies across the sky the camera looks at, again and again.
#[derive(Component)]
struct Airliner {
    /// Which crossing this is: each comes from another side.
    crossing: u32,
    /// What flies this time, chosen when it starts.
    craft: Craft,
    /// Seconds since it came over the horizon.
    since: f32,
    /// Where this crossing passes its middle, from the camera, and which
    /// way it flies: chosen when it starts, from where the camera looks.
    /// It goes along with the camera, as the sky does.
    middle: Vec3,
    along: Vec3,
}

/// What a ride on a route brought to life: goes when the ride ends.
#[derive(Component, Clone, Copy)]
pub(crate) struct RouteLife;

/// The meshes living things are drawn from, made once.
#[derive(Resource)]
pub(crate) struct Models {
    walkers: Vec<(Handle<Mesh>, Handle<Mesh>)>,
    dogs: Vec<(Handle<Mesh>, Handle<Mesh>)>,
    cars: Vec<Handle<Mesh>>,
    headlamps: Handle<Mesh>,
    rear_lamps: Handle<Mesh>,
    tractors: Vec<Handle<Mesh>>,
    /// A body and a wing, dark birds then white ones.
    birds: [(Handle<Mesh>, Handle<Mesh>); 2],
    squirrel: Handle<Mesh>,
    rabbit: Handle<Mesh>,
    /// What crosses the sky ([`Craft`]), and its trail.
    aircraft: [(Handle<Mesh>, Handle<Mesh>); 2],
    strobe: Handle<Mesh>,
    /// Trails, which thin out to nothing.
    trail: Handle<StandardMaterial>,
    /// What shines by itself: lamps, white then red.
    lamp: Handle<StandardMaterial>,
    rear_lamp: Handle<StandardMaterial>,
    /// What is too far up for the haze and the shadows.
    sky: Handle<StandardMaterial>,
}

fn build_models(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut one = |draw: &dyn Fn(&mut Pen)| {
        let mut m = FlatMesh::new();
        draw(&mut pen(&mut m, Vec3::ZERO, 0.0));
        meshes.add(m.build())
    };
    let walkers = (0..6)
        .map(|k| (one(&|p| torso(p, k)), one(&|p| leg(p, k))))
        .collect();
    // The hand that holds the lead, from where the dog trots.
    let hand = Vec3::new(WALKER_HALF_M - 0.055, 0.85, 0.0) - DOG_AHEAD;
    let dogs = (0..4)
        .map(|k| {
            (
                one(&|p| dog_body(p, k, Some(hand))),
                one(&|p| dog_legs(p, k)),
            )
        })
        .collect();
    let mut solid = |draw: &dyn Fn(&mut FlatMesh)| {
        let mut m = FlatMesh::new();
        draw(&mut m);
        meshes.add(m.build())
    };
    let cars = (0..PAINT.len() as u32 * 2)
        .map(|k| solid(&|m| car(m, Vec3::ZERO, 0.0, k, false)))
        .collect();
    let tractors = (0..TRACTORS.len() as u32)
        .map(|k| solid(&|m| tractor(m, k * 7)))
        .collect();
    let dark = rgb(0x2f2c2a);
    let white = rgb(0xf4f2ec);
    let shining = |color: LinearRgba| StandardMaterial {
        base_color: Color::WHITE,
        emissive: color,
        ..default()
    };
    let models = Models {
        walkers,
        dogs,
        cars,
        headlamps: meshes.add(headlamps().build()),
        rear_lamps: meshes.add(rear_lamps().build()),
        tractors,
        birds: [
            (
                meshes.add(bird_body(dark).build()),
                meshes.add(wing(dark).build()),
            ),
            (
                meshes.add(bird_body(white).build()),
                meshes.add(wing(white).build()),
            ),
        ],
        squirrel: meshes.add(squirrel().build()),
        rabbit: meshes.add(rabbit().build()),
        aircraft: [
            (
                meshes.add(light_aircraft().build_painted()),
                // A short one, by day.
                meshes.add(
                    trail(&[Vec3::new(0.0, 0.2, 4.3)], 60.0, 0.3, 2.5, 0xffffff, 0.45)
                        .build_painted(),
                ),
            ),
            (
                meshes.add(airliner().build_painted()),
                // Shorter than a real one, and faint: it is night.
                meshes.add(
                    trail(
                        &[Vec3::new(-5.0, 0.0, 22.0), Vec3::new(5.0, 0.0, 22.0)],
                        450.0,
                        2.4,
                        10.0,
                        0xd6d9df,
                        0.55,
                    )
                    .build_painted(),
                ),
            ),
        ],
        strobe: meshes.add(strobe().build_painted()),
        trail: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            fog_enabled: false,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
        // Bright enough to glow in the haze of the evening.
        lamp: materials.add(shining(LinearRgba::new(60.0, 52.0, 34.0, 1.0))),
        rear_lamp: materials.add(shining(LinearRgba::new(22.0, 1.2, 0.8, 1.0))),
        sky: materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            fog_enabled: false,
            opaque_render_method: bevy::material::OpaqueRendererMethod::Forward,
            ..default()
        }),
    };
    commands.insert_resource(models);
}

/// How far a walker's arms reach from its middle, metres.
const WALKER_HALF_M: f32 = 0.3;
/// Half the width of a car with its wheels, and half its length.
const CAR_HALF_M: Vec2 = Vec2::new(0.94, 2.1);
/// Where a dog trots, from its walker: straight ahead, on the walker's own
/// line. A walker turns about at each end of its line: a dog at its side
/// would be on the road one way, among the parked cars the other.
const DOG_AHEAD: Vec3 = Vec3::new(0.0, 0.0, -1.15);
// Each fits the strip it is given beside a road.
const _: () = assert!(
    2.0 * WALKER_HALF_M <= Beside::WALK_M
        && 2.0 * CAR_HALF_M.x <= Beside::PARK_M
        && DOG_AHEAD.x == 0.0
);

/// Somebody who walks along a line, alone or with a dog.
fn spawn_walker(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    tag: impl Bundle,
    path: &Arc<Path>,
    k: u32,
) {
    let mat = MeshMaterial3d(material.clone());
    let (body, leg) = &models.walkers[k as usize % models.walkers.len()];
    // Some go for a run, without a dog.
    let runs = dice(k, 16) < 0.25;
    let pace = if runs {
        2.5 + 0.8 * dice(k, 11)
    } else {
        1.1 + 0.4 * dice(k, 11)
    };
    let (stride, reach) = if runs { (3.1, 0.85) } else { (4.6, 0.5) };
    let traveller = Traveller {
        path: path.clone(),
        s: dice(k, 12) * path.length(),
        speed: if dice(k, 13) < 0.5 { pace } else { -pace },
        right: 0.0,
    };
    let with_dog = dice(k, 14) < 0.4;
    commands
        .spawn((tag, traveller, Transform::default(), Visibility::default()))
        .with_children(|p| {
            p.spawn((Mesh3d(body.clone()), mat.clone()));
            for (side, phase) in [(-0.09, 0.0), (0.09, PI)] {
                p.spawn((
                    Swing {
                        rate: pace * stride,
                        reach,
                        phase,
                    },
                    Mesh3d(leg.clone()),
                    mat.clone(),
                    Transform::from_xyz(side, HIP, 0.0),
                ));
            }
            if !with_dog || runs {
                return;
            }
            let (dog, legs) = &models.dogs[(dice(k, 15) * 4.0) as usize % models.dogs.len()];
            p.spawn((
                Mesh3d(dog.clone()),
                mat.clone(),
                Transform::from_translation(DOG_AHEAD),
            ))
            .with_children(|d| {
                for (z, phase) in [(-0.2, 0.0), (0.2, PI)] {
                    d.spawn((
                        Swing {
                            rate: pace * 9.0,
                            reach: 0.45,
                            phase,
                        },
                        Mesh3d(legs.clone()),
                        mat.clone(),
                        Transform::from_xyz(0.0, 0.3, z),
                    ));
                }
            });
        });
}

/// A car, its lamps on, with what drives it.
pub(crate) fn spawn_car(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    driver: impl Bundle,
    k: u32,
) {
    let body = models.cars[k as usize % models.cars.len()].clone();
    commands
        .spawn((
            driver,
            Mesh3d(body),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|p| {
            p.spawn((
                crate::night::Headlamps,
                Mesh3d(models.headlamps.clone()),
                MeshMaterial3d(models.lamp.clone()),
                NotShadowCaster,
            ));
            p.spawn((
                Mesh3d(models.rear_lamps.clone()),
                MeshMaterial3d(models.rear_lamp.clone()),
                NotShadowCaster,
            ));
        });
}

/// A flight of birds that turns over a place.
fn spawn_birds(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    tag: impl Bundle + Clone,
    centre: Vec3,
    white: bool,
    k: u32,
) {
    let (body, wing) = &models.birds[usize::from(white)];
    let mat = MeshMaterial3d(material.clone());
    let count = 4 + (dice(k, 31) * 6.0) as u32;
    let turn = if dice(k, 32) < 0.5 { 1.0 } else { -1.0 } * (0.25 + 0.2 * dice(k, 33));
    for bird in 0..count {
        let seed = k.wrapping_mul(97).wrapping_add(bird);
        let circling = Circling {
            centre: centre + Vec3::Y * (dice(seed, 34) * 9.0 - 4.0),
            radius: 9.0 + dice(seed, 35) * 22.0,
            turn: turn * (0.85 + 0.3 * dice(seed, 36)),
            phase: dice(seed, 37) * TAU,
        };
        let rate = 7.0 + 5.0 * dice(seed, 38);
        commands
            .spawn((
                tag.clone(),
                circling,
                Mesh3d(body.clone()),
                mat.clone(),
                Transform::from_scale(Vec3::splat(1.25)),
                Visibility::default(),
                NotShadowCaster,
            ))
            .with_children(|p| {
                for side in [1.0, -1.0] {
                    p.spawn((
                        Flap {
                            side,
                            rate,
                            phase: dice(seed, 39) * TAU,
                        },
                        Mesh3d(wing.clone()),
                        mat.clone(),
                        Transform::from_scale(Vec3::new(side, 1.0, 1.0)),
                        NotShadowCaster,
                    ));
                }
            });
    }
}

fn spawn_airliner(commands: &mut Commands, models: &Models, tag: impl Bundle, k: u32) {
    let craft = Craft::Light;
    commands
        .spawn((
            tag,
            Airliner {
                crossing: k,
                craft,
                // Not all rides start with it in the same corner of the
                // sky, none waits long for the first one, and the camera
                // is where the ride is by then.
                since: craft.flight().2 + EMPTY_S * 0.9 * dice(k, 42),
                middle: Vec3::ZERO,
                along: Vec3::X,
            },
            Transform::default(),
            Visibility::default(),
        ))
        .with_children(|sky| {
            for craft in Craft::ALL {
                let (plane, trail) = models.aircraft[craft as usize].clone();
                sky.spawn((
                    Shows(craft),
                    Mesh3d(plane),
                    MeshMaterial3d(models.sky.clone()),
                    Transform::default(),
                    Visibility::Hidden,
                    NotShadowCaster,
                    NotShadowReceiver,
                ))
                .with_children(|plane| {
                    plane.spawn((
                        Mesh3d(trail),
                        MeshMaterial3d(models.trail.clone()),
                        Transform::default(),
                        Visibility::Inherited,
                        NotShadowCaster,
                        NotShadowReceiver,
                    ));
                    if craft == Craft::Airliner {
                        plane.spawn((
                            Blink {
                                every: 1.2,
                                lit: 0.09,
                            },
                            Mesh3d(models.strobe.clone()),
                            MeshMaterial3d(models.sky.clone()),
                            Transform::default(),
                            Visibility::Hidden,
                            NotShadowCaster,
                            NotShadowReceiver,
                        ));
                    }
                });
            }
        });
}

/// The points of the road, by the square of ground they are in: to tell
/// what is close to the road, and where along it.
pub(crate) struct Roadside {
    squares: HashMap<(i32, i32), Vec<u32>>,
    pub(crate) points: Vec<Vec2>,
}

/// The side of those squares, metres.
const SQUARE_M: f32 = 32.0;

impl Roadside {
    pub(crate) fn of(route: &Route) -> Self {
        let points: Vec<Vec2> = route.line.iter().map(|p| Vec2::new(p[0], p[1])).collect();
        let mut squares: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (k, p) in points.iter().enumerate() {
            squares.entry(Self::square(*p)).or_default().push(k as u32);
        }
        Self { squares, points }
    }

    fn square(p: Vec2) -> (i32, i32) {
        (
            (p.x / SQUARE_M).floor() as i32,
            (p.y / SQUARE_M).floor() as i32,
        )
    }

    /// The point of the road nearest to `p`, if one is within a square or
    /// so: which, and how far.
    pub(crate) fn nearest(&self, p: Vec2) -> Option<(usize, f32)> {
        let (i, j) = Self::square(p);
        let mut best: Option<(usize, f32)> = None;
        for di in -1..=1 {
            for dj in -1..=1 {
                for k in self.squares.get(&(i + di, j + dj)).into_iter().flatten() {
                    let d = self.points[*k as usize].distance(p);
                    if best.is_none_or(|(_, least)| d < least) {
                        best = Some((*k as usize, d));
                    }
                }
            }
        }
        best
    }

    /// Whether the road, anywhere along it, comes within `metres` of `p`.
    pub(crate) fn within(&self, p: Vec2, metres: f32) -> bool {
        self.nearest(p).is_some_and(|(_, d)| d < metres)
    }
}

/// The buildings, by the square of ground their middle is in: to keep
/// what is placed out of their walls.
struct Built<'a> {
    squares: HashMap<(i32, i32), Vec<&'a Building>>,
}

impl<'a> Built<'a> {
    fn of(route: &'a Route) -> Self {
        let mut squares: HashMap<(i32, i32), Vec<&Building>> = HashMap::new();
        for building in &route.buildings {
            if let Some(first) = building.2.first() {
                let square = Roadside::square(Vec2::new(first[0], first[1]));
                squares.entry(square).or_default().push(building);
            }
        }
        Self { squares }
    }

    /// Whether a wall stands within `metres` of `p`, or `p` is indoors.
    fn within(&self, p: Vec2, metres: f32) -> bool {
        let (i, j) = Roadside::square(p);
        (-1..=1).any(|di| {
            (-1..=1).any(|dj| {
                self.squares
                    .get(&(i + di, j + dj))
                    .into_iter()
                    .flatten()
                    .any(|building| touches(&building.2, p, metres))
            })
        })
    }
}

/// Whether an outline has `p` inside it, or one of its sides within
/// `metres` of it.
fn touches(outline: &[[f32; 2]], p: Vec2, metres: f32) -> bool {
    let mut inside = false;
    for k in 0..outline.len() {
        let (a, b) = (
            Vec2::from(outline[k]),
            Vec2::from(outline[(k + 1) % outline.len()]),
        );
        let along = b - a;
        let t = ((p - a).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0);
        if (a + along * t).distance(p) < metres {
            return true;
        }
        // A ray from `p` to the east crosses this side: once more in, or
        // out.
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// Which way the road goes at one of its points, on the ground.
fn heading_at(route: &Route, k: usize) -> Vec2 {
    let last = route.line.len() - 1;
    let (a, b) = (
        route.line[k.saturating_sub(1)],
        route.line[(k + 1).min(last)],
    );
    Vec2::new(b[0] - a[0], b[1] - a[1]).normalize_or(Vec2::X)
}

/// To the right of a heading, on the ground.
fn right_of(heading: Vec2) -> Vec2 {
    Vec2::new(-heading.y, heading.x)
}

fn cover_at(route: &Route, p: Vec2) -> Option<Cover> {
    route.grid.cover_at(p.x, p.y)
}

fn on_ground(route: &Route, p: Vec2) -> Vec3 {
    Vec3::new(p.x, route.grid.height(p.x, p.y), p.y)
}

/// The angle a model is turned by to face along a heading on the ground.
fn facing(heading: Vec2) -> f32 {
    (-heading.x).atan2(-heading.y)
}

/// The houses that stand by the road: for each, the point of the road it
/// is at, and on which side (1 on the right).
fn houses_by_the_road(route: &Route, roadside: &Roadside) -> Vec<(usize, f32)> {
    let mut found = Vec::new();
    for building in &route.buildings {
        if building.0 != Building::HOUSE || building.2.is_empty() {
            continue;
        }
        let sum = building
            .2
            .iter()
            .fold(Vec2::ZERO, |sum, p| sum + Vec2::new(p[0], p[1]));
        let middle = sum / building.2.len() as f32;
        let Some((k, away)) = roadside.nearest(middle) else {
            continue;
        };
        if away > 30.0 {
            continue;
        }
        let side = right_of(heading_at(route, k)).dot(middle - roadside.points[k]);
        found.push((k, side.signum()));
    }
    found.sort_by_key(|(k, _)| *k);
    found
}

/// What stands still along a route and goes into its own meshes: the cows
/// in the meadows and the fences along them, the cars parked by the
/// houses, the posts at the edges of country roads, the bales in the
/// fields.
pub fn still(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    let roadside = Roadside::of(route);
    let built = Built::of(route);
    let step = route.step().max(0.5);
    let every = (40.0 / step).ceil() as usize;

    // Where the first of each kind is, kilometres along: to go and look.
    let km = |k: usize| k as f32 * step / 1000.0;
    let (mut first_herd, mut first_parked, mut parked) = (None, None, 0);
    let mut herds = 0;

    // Herds, in the meadows on either side.
    if route.climate == Climate::Temperate {
        for k in (0..route.line.len()).step_by(every) {
            let seed = k as u32;
            if herds >= 90 || dice(seed, 51) > 0.3 {
                continue;
            }
            let side = if dice(seed, 52) < 0.5 { 1.0 } else { -1.0 };
            let away = 22.0 + dice(seed, 53) * 90.0;
            let centre = roadside.points[k] + right_of(heading_at(route, k)) * side * away;
            if cover_at(route, centre) != Some(Cover::Meadow) {
                continue;
            }
            herds += 1;
            first_herd.get_or_insert(km(k));
            // Cows mostly; a flock of sheep, or a few horses.
            let kind = dice(seed, 58);
            let (count, spread) = match kind {
                k if k < 0.55 => (3 + (dice(seed, 54) * 5.0) as u32, 13.0),
                k if k < 0.85 => (6 + (dice(seed, 54) * 9.0) as u32, 9.0),
                _ => (2 + (dice(seed, 54) * 3.0) as u32, 16.0),
            };
            for head in 0..count {
                let cow_seed = seed.wrapping_mul(31).wrapping_add(head);
                let a = dice(cow_seed, 55) * TAU;
                let p = centre + Vec2::new(a.cos(), a.sin()) * (3.0 + dice(cow_seed, 56) * spread);
                if cover_at(route, p) == Some(Cover::Meadow) && !roadside.within(p, 9.0) {
                    let (at, turn) = (on_ground(route, p), dice(cow_seed, 57) * TAU);
                    match kind {
                        k if k < 0.55 => cow(&mut m, at, turn, cow_seed),
                        k if k < 0.85 => sheep(&mut m, at, turn, cow_seed),
                        _ => horse(&mut m, at, turn, cow_seed),
                    }
                }
            }
        }
    }

    let deer_seen = roe_deer(route, &roadside, &built, &mut m);
    let posts = edge_posts(route, &roadside, &built, &mut m);
    let (fenced, first_fence) = fences(route, &roadside, &built, &mut m);
    let first_fence = first_fence.map(km);
    let bales = hay(route, &roadside, &built, &mut m);

    // Cars parked on the verge, in front of some of the houses.
    for parked_car in parked_cars(route, &roadside, &built) {
        parked += 1;
        first_parked.get_or_insert(km(parked_car.k));
        let at = Vec3::new(parked_car.at.x, parked_car.y, parked_car.at.y);
        car(&mut m, at, facing(parked_car.nose), parked_car.seed, true);
    }
    info!(
        "still life on {}: {herds} herds (first at km {first_herd:.1?}), {parked} parked cars \
         (first at km {first_parked:.1?}), {posts} edge posts, {fenced:.0} m of fence (first at km {first_fence:.1?}), \
         {bales} bales, {deer_seen} roe deer",
        route.name
    );
    m
}

/// Whether something may stand at `p`, `out` metres from the middle of
/// the road at its point `k`, on the `side` it is on: beyond where people
/// walk however the road goes from there and wherever it comes back,
/// away from houses, not at the mouth of a side road, on no other way and
/// not in water.
fn by_the_road(
    route: &Route,
    line: &Line,
    ways: &Ways,
    built: &Built,
    k: usize,
    side: f32,
    p: Vec2,
) -> bool {
    let beside = route.beside(k);
    line.off(p.x, p.y)
        .is_none_or(|(d, ..)| d >= beside.walk.1 + 0.2)
        && !(k.saturating_sub(3)..=k + 3).any(|at| route.in_mouth(at, side))
        && !built.within(p, 12.0)
        && !ways.within(p.x, p.y, |way| Some(way.width / 2.0 + 0.6))
        && cover_at(route, p) != Some(Cover::Water)
}

/// The posts at the edges of the country roads, every fifty metres on
/// either side: beyond where people walk, on asphalt that is not a
/// street. How many.
fn edge_posts(route: &Route, roadside: &Roadside, built: &Built, m: &mut FlatMesh) -> usize {
    let (line, ways) = (Line::of(route), Ways::of(route));
    let every = (50.0 / route.step().max(0.5)).round().max(1.0) as usize;
    let mut posts = 0;
    for k in (0..route.line.len()).step_by(every) {
        let beside = route.beside(k);
        if route.street_at(k) || beside.park.is_none() {
            continue;
        }
        let heading = heading_at(route, k);
        for side in [1.0, -1.0] {
            let at = roadside.points[k] + right_of(heading) * side * (beside.walk.1 + 0.35);
            if !by_the_road(route, &line, &ways, built, k, side, at) {
                continue;
            }
            // Level with the road, on the ground or just over a ditch.
            let y = route.grid.height(at.x, at.y).max(route.line[k][2] - 0.4);
            edge_post(m, Vec3::new(at.x, y, at.y), facing(heading));
            posts += 1;
        }
    }
    posts
}

/// Paddock fences where a meadow comes to the road, a little beyond the
/// posts, in whole runs (`fence_runs`). How long, metres, and the point
/// of the road the first starts by.
fn fences(
    route: &Route,
    roadside: &Roadside,
    built: &Built,
    m: &mut FlatMesh,
) -> (f32, Option<usize>) {
    let (line, ways) = (Line::of(route), Ways::of(route));
    let every = (3.0 / route.step().max(0.5)).round().max(1.0) as usize;
    let mut fenced = 0.0;
    let mut first: Option<usize> = None;
    for side in [1.0, -1.0] {
        let spots: Vec<_> = (0..route.line.len())
            .step_by(every)
            .map(|k| {
                let beside = route.beside(k);
                let at = roadside.points[k]
                    + right_of(heading_at(route, k)) * side * (beside.walk.1 + 1.3);
                let may =
                    !route.street_at(k) && by_the_road(route, &line, &ways, built, k, side, at);
                may.then(|| {
                    let meadow = cover_at(route, at) == Some(Cover::Meadow);
                    (on_ground(route, at), meadow)
                })
            })
            .collect();
        for run in fence_runs(&spots) {
            // Where it starts, as a point of the road: the nearest spot.
            if let Some(n) = spots
                .iter()
                .position(|spot| spot.is_some_and(|(at, _)| at == run[0]))
            {
                first = Some(first.map_or(n * every, |k| k.min(n * every)));
            }
            for pair in run.windows(2) {
                fence(m, pair[0], pair[1]);
                fenced += pair[0].distance(pair[1]);
            }
            fence_post(m, run[run.len() - 1]);
        }
    }
    (fenced, first)
}

/// The runs of fence along one side of the road, from spots three metres
/// apart: where a fence may stand (some), and whether a meadow is there.
/// A run goes along the meadow and over a gap of a spot or two the map
/// of the land puts elsewhere (its cells do not follow a paddock's edge);
/// it stops where a fence may not stand, and one shorter than a paddock's
/// side is not put up at all.
fn fence_runs(spots: &[Option<(Vec3, bool)>]) -> Vec<Vec<Vec3>> {
    const GAP: usize = 2;
    const SHORTEST: usize = 6;
    let mut runs = Vec::new();
    let mut run: Vec<Vec3> = Vec::new();
    let mut gap: Vec<Vec3> = Vec::new();
    let mut close = |run: &mut Vec<Vec3>| {
        if run.len() >= SHORTEST {
            runs.push(std::mem::take(run));
        }
        run.clear();
    };
    for spot in spots {
        match *spot {
            Some((at, true)) => {
                for at in gap.drain(..).chain([at]) {
                    // A jump (the road turned sharply): another run.
                    if run.last().is_some_and(|last| last.distance(at) > 6.0) {
                        close(&mut run);
                    }
                    run.push(at);
                }
            }
            Some((at, false)) if !run.is_empty() && gap.len() < GAP => gap.push(at),
            _ => {
                close(&mut run);
                gap.clear();
            }
        }
    }
    close(&mut run);
    runs
}

/// Roe deer at the edge of the woods, out in the open a little way from
/// the trees, a few together. How many.
fn roe_deer(route: &Route, roadside: &Roadside, built: &Built, m: &mut FlatMesh) -> usize {
    let every = (60.0 / route.step().max(0.5)).ceil() as usize;
    let (mut groups, mut deer_seen) = (0, 0);
    let open = |p: Vec2| {
        matches!(
            cover_at(route, p),
            Some(Cover::Meadow | Cover::Crop | Cover::Grass | Cover::Fallow)
        )
    };
    for k in (0..route.line.len()).step_by(every) {
        let seed = k as u32 ^ 0xdee5;
        if groups >= 30 || dice(seed, 71) > 0.25 {
            continue;
        }
        let side = if dice(seed, 72) < 0.5 { 1.0 } else { -1.0 };
        let p = roadside.points[k]
            + right_of(heading_at(route, k)) * side * (30.0 + dice(seed, 73) * 110.0);
        let edge = (0..8).any(|n| {
            let a = n as f32 / 8.0 * TAU;
            cover_at(route, p + Vec2::new(a.cos(), a.sin()) * 14.0) == Some(Cover::Forest)
        });
        if !open(p) || !edge || built.within(p, 30.0) || roadside.within(p, 25.0) {
            continue;
        }
        groups += 1;
        for n in 0..1 + (dice(seed, 74) * 3.0) as u32 {
            let k = seed.wrapping_mul(13).wrapping_add(n);
            let at = p + Vec2::new(dice(k, 75) - 0.5, dice(k, 76) - 0.5) * 7.0;
            if open(at) {
                deer(m, on_ground(route, at), dice(k, 77) * TAU, k);
                deer_seen += 1;
            }
        }
    }
    deer_seen
}

/// Round bales in some of the fields along the road, in the rows a baler
/// leaves them in. How many.
fn hay(route: &Route, roadside: &Roadside, built: &Built, m: &mut FlatMesh) -> usize {
    let ways = Ways::of(route);
    let every = (40.0 / route.step().max(0.5)).ceil() as usize;
    let (mut fields, mut bales) = (0, 0);
    for k in (0..route.line.len()).step_by(every) {
        let seed = k as u32 ^ 0xba1e;
        if fields >= 120 || dice(seed, 81) > 0.15 {
            continue;
        }
        let side = if dice(seed, 82) < 0.5 { 1.0 } else { -1.0 };
        let away = 25.0 + dice(seed, 83) * 110.0;
        let centre = roadside.points[k] + right_of(heading_at(route, k)) * side * away;
        if cover_at(route, centre) != Some(Cover::Crop) {
            continue;
        }
        fields += 1;
        let row = dice(seed, 84) * TAU;
        let along = Vec2::new(row.cos(), row.sin());
        let count = 3 + (dice(seed, 86) * 6.0) as u32;
        for n in 0..count {
            let k = seed.wrapping_mul(17).wrapping_add(n);
            let lay = (n as f32 - count as f32 / 2.0) * 11.0 + (dice(k, 87) - 0.5) * 4.0;
            let p = centre + along * lay + right_of(along) * (dice(k, 88) - 0.5) * 5.0;
            if cover_at(route, p) == Some(Cover::Crop)
                && !roadside.within(p, 12.0)
                && !built.within(p, 2.0)
                && !ways.within(p.x, p.y, |way| Some(way.width / 2.0 + 1.5))
            {
                bale(m, on_ground(route, p), row + (dice(k, 89) - 0.5) * 0.6, k);
                bales += 1;
            }
        }
    }
    bales
}

/// A car parked beside the road.
struct Parked {
    at: Vec2,
    y: f32,
    /// The way it points.
    nose: Vec2,
    seed: u32,
    /// The point of the road it is parked at.
    k: usize,
}

impl Parked {
    /// How far a point of the ground is from the car: 0 under it.
    #[cfg(test)]
    fn distance(&self, p: Vec2) -> f32 {
        let from = p - self.at;
        let across = from.dot(right_of(self.nose)).abs() - CAR_HALF_M.x;
        let along = from.dot(self.nose).abs() - CAR_HALF_M.y;
        Vec2::new(across.max(0.0), along.max(0.0)).length()
    }

    /// Its four corners and the middles of its sides.
    fn outline(&self) -> [Vec2; 8] {
        let (right, ahead) = (right_of(self.nose) * CAR_HALF_M.x, self.nose * CAR_HALF_M.y);
        [
            (1.0, 1.0),
            (1.0, 0.0),
            (1.0, -1.0),
            (0.0, -1.0),
            (-1.0, -1.0),
            (-1.0, 0.0),
            (-1.0, 1.0),
            (0.0, 1.0),
        ]
        .map(|(x, z)| self.at + right * x + ahead * z)
    }
}

/// The cars parked beside the road, in front of some of the houses: on
/// the strip that is theirs, beyond the one people walk on.
fn parked_cars(route: &Route, roadside: &Roadside, built: &Built) -> Vec<Parked> {
    let (line, ways) = (Line::of(route), Ways::of(route));
    // Trees, and how far from each a car stands: a trunk, or a bush.
    let mut trees: Near<(Vec2, f32)> = Near::new();
    for tree in &route.trees {
        let keep = if tree.3 == Tree::HEDGE { 2.4 } else { 1.4 };
        trees.add(tree.0, tree.1, (Vec2::new(tree.0, tree.1), keep));
    }
    let (mut cars, mut last) = (Vec::new(), None);
    for (k, side) in houses_by_the_road(route, roadside) {
        let seed = k as u32 ^ 0x5eed;
        let beside = route.beside(k);
        // Beside asphalt only.
        let Some(out) = beside.parked() else {
            continue;
        };
        if dice(seed, 61) > 0.4 || last.is_some_and(|l: usize| k < l + 4) {
            continue;
        }
        // Nobody parks across the mouth of a side road.
        if (k.saturating_sub(1)..=k + 1).any(|at| route.in_mouth(at, side)) {
            continue;
        }
        let heading = heading_at(route, k);
        let at = roadside.points[k] + right_of(heading) * side * out;
        let nose = if dice(seed, 62) < 0.5 {
            heading
        } else {
            -heading
        };
        // Level with the road, on the ground or just over a ditch.
        let y = route.grid.height(at.x, at.y).max(route.line[k][2] - 0.25);
        let car = Parked {
            at,
            y,
            nose,
            seed,
            k,
        };
        // All of it beyond where people walk, wherever the road goes
        // from here and where it comes back on itself; in no wall of a
        // house that stands at the edge of the road; on no other road,
        // path or stream; in no tree, and not in a pond.
        let outline = car.outline();
        let on_its_strip = outline
            .iter()
            .all(|p| line.off(p.x, p.y).is_none_or(|(d, ..)| d >= beside.walk.1));
        let in_a_wall = outline.iter().any(|p| built.within(*p, 0.3));
        let on_a_way = ways.within(at.x, at.y, |way| Some(way.width / 2.0 + 1.2));
        let in_a_tree = trees
            .around(at.x, at.y)
            .any(|(tree, keep)| tree.distance(at) < keep);
        if !on_its_strip
            || in_a_wall
            || on_a_way
            || in_a_tree
            || cover_at(route, at) == Some(Cover::Water)
        {
            continue;
        }
        last = Some(k);
        cars.push(car);
    }
    cars
}

/// A stretch of verge to walk along, beside the road: on the strip that
/// is the walkers', as far as no wall stands in the way.
fn verge(route: &Route, built: &Built, from: usize, to: usize, side: f32) -> Option<Path> {
    let points = (from..=to.min(route.line.len() - 1))
        // Up to where another way opens onto the road: cars turn there.
        .take_while(|k| !route.in_mouth(*k, side))
        .map(|k| {
            let beside = route.beside(k);
            let out = right_of(heading_at(route, k)) * side * beside.walked();
            let p = route.line[k];
            // On the shoulder, which slopes away from the road, or on a
            // street's pavement.
            Vec3::new(p[0] + out.x, p[2] + beside.raised, p[1] + out.y)
        })
        .take_while(|p| !built.within(Vec2::new(p.x, p.z), 0.5))
        .collect();
    Path::new(points).filter(|path| path.length() > 25.0)
}

/// Where people stroll in the villages: stretches of verge where houses
/// stand, with the point of the road each starts at and the dice of who
/// walks it. No more than `room` of them.
fn strolls(
    route: &Route,
    roadside: &Roadside,
    built: &Built,
    room: usize,
) -> Vec<(usize, u32, Path)> {
    let step = route.step().max(0.5);
    let houses = houses_by_the_road(route, roadside);
    let stretch = (90.0 / step).ceil() as usize;
    let (mut found, mut next) = (Vec::new(), 0);
    for (n, (k, side)) in houses.iter().enumerate() {
        let seed = *k as u32 ^ 0xbeef;
        let neighbours = houses[n..]
            .iter()
            .take_while(|(other, _)| *other < k + stretch)
            .count();
        if *k < next || neighbours < 3 || found.len() >= room || dice(seed, 74) > 0.5 {
            continue;
        }
        if let Some(path) = verge(route, built, *k, k + stretch, *side) {
            found.push((*k, seed, path));
            next = k + stretch;
        }
    }
    found
}

/// The walk a path or a track offers: the longest stretch of it that
/// `clear` allows, every few metres of it on the ground. A path that
/// crosses a road is two walks, and nobody is led across.
fn ramble(route: &Route, way: &Way, clear: &dyn Fn(Vec2) -> bool) -> Option<Path> {
    let mut dense: Vec<Vec2> = Vec::new();
    for pair in way.points.windows(2) {
        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
        let pieces = (a.distance(b) / 4.0).ceil().max(1.0) as usize;
        dense.extend((0..pieces).map(|piece| a.lerp(b, piece as f32 / pieces as f32)));
    }
    dense.extend(way.points.last().map(|last| Vec2::from(*last)));
    let longest = dense
        .split(|p| !clear(*p))
        .max_by_key(|stretch| stretch.len())?;
    let points = longest
        .iter()
        .map(|p| on_ground(route, *p) + Vec3::Y * 0.07)
        .collect();
    Path::new(points).filter(|path| path.length() > 60.0)
}

/// Where a walker of the paths has no business: on the road and on what
/// lies beside it, and on the roads cars drive on.
fn off_the_roads<'a>(
    route: &'a Route,
    line: &'a Line<'a>,
    ways: &'a Ways<'a>,
) -> impl Fn(Vec2) -> bool + 'a {
    move |p: Vec2| {
        let off_the_road = line.off(p.x, p.y).is_none_or(|(d, k, _)| {
            let beside = route.beside(k);
            d > beside.park.map_or(beside.walk.1, |park| park.1) + 0.4
        });
        let on_a_road = ways.within(p.x, p.y, |way| {
            matches!(way.kind, Way::ROAD | Way::MOTORWAY).then_some(way.width / 2.0 + 0.5)
        });
        off_the_road && !on_a_road
    }
}

/// The walks on the paths and the tracks near the road, with the dice of
/// who goes on each.
fn rambles(route: &Route, roadside: &Roadside) -> Vec<(u32, Path)> {
    let (line, ways) = (Line::of(route), Ways::of(route));
    let clear = off_the_roads(route, &line, &ways);
    let mut found = Vec::new();
    for (n, way) in route.ways.iter().enumerate() {
        let seed = n as u32 ^ 0xface;
        if !(way.kind == Way::PATH || way.kind == Way::TRACK) || found.len() >= 18 {
            continue;
        }
        let near = way
            .points
            .iter()
            .any(|p| roadside.within(Vec2::from(*p), 120.0));
        if !near || dice(seed, 73) > 0.3 {
            continue;
        }
        if let Some(path) = ramble(route, way, &clear) {
            found.push((seed, path));
        }
    }
    found
}

/// The tracks and paths near the road that nobody walks ([`rambles`]
/// takes the others), long enough to ride: other cyclists' rides.
fn rides(route: &Route, roadside: &Roadside) -> Vec<(u32, Path)> {
    let (line, ways) = (Line::of(route), Ways::of(route));
    let clear = off_the_roads(route, &line, &ways);
    let mut found = Vec::new();
    for (n, way) in route.ways.iter().enumerate() {
        let seed = n as u32 ^ 0xface;
        if !(way.kind == Way::PATH || way.kind == Way::TRACK) || found.len() >= 8 {
            continue;
        }
        // Not a walkers' one, and not all the others.
        if dice(seed, 73) <= 0.3 || dice(seed, 128) > 0.35 {
            continue;
        }
        let near = way
            .points
            .iter()
            .any(|p| roadside.within(Vec2::from(*p), 150.0));
        if !near {
            continue;
        }
        if let Some(path) = ramble(route, way, &clear).filter(|p| p.length() > 250.0) {
            found.push((seed, path));
        }
    }
    found
}

/// Another cyclist's colours: a jersey, shorts, a bike, a helmet.
fn rider_colors(k: u32) -> crate::rider::Colors {
    let jerseys = [
        0xd94f3d, 0x2f6fb5, 0xf2c14e, 0x3a9d6a, 0xf4f2ec, 0x7a3fa0, 0x1f2a36,
    ];
    let frames = [0x1f1f22, 0xc9302c, 0x2f5f9e, 0xe8e6e0, 0x4a8c4a, 0xf0a020];
    let pick =
        |list: &[u32], b: u32| rgb(list[(dice(k, b) * list.len() as f32) as usize % list.len()]);
    let jersey = pick(&jerseys, 131);
    crate::rider::Colors {
        frame: pick(&frames, 132),
        wheel: rgb(0x26272a),
        jersey,
        sleeves: jersey,
        shorts: rgb(0x1c1d21),
        skin: pick(&SKIN, 133),
        helmet: pick(&[0xf4f2ec, 0x1f2a36, 0xd94f3d, 0x2f6fb5], 134),
    }
}

/// A cyclist of the country, whose cranks and wheels turn as it goes.
#[derive(Component)]
struct Pedalling;

fn pedal(
    time: Res<Time>,
    mut riders: Query<(&Traveller, &mut crate::rider::Rig), With<Pedalling>>,
) {
    let dt = time.delta_secs().min(0.1);
    for (traveller, mut rig) in &mut riders {
        let speed = traveller.speed.abs();
        rig.crank_angle = (rig.crank_angle + 85.0 / 60.0 * TAU * dt) % TAU;
        rig.wheel_angle = (rig.wheel_angle - speed / crate::rider::WHEEL_RADIUS * dt) % TAU;
    }
}

/// A bird of prey, alone, gliding round high up.
fn spawn_raptor(
    commands: &mut Commands,
    models: &Models,
    material: &Handle<StandardMaterial>,
    tag: impl Bundle + Clone,
    centre: Vec3,
    k: u32,
) {
    let (body, wing) = &models.birds[0];
    let mat = MeshMaterial3d(material.clone());
    let circling = Circling {
        centre,
        radius: 35.0 + dice(k, 141) * 35.0,
        turn: if dice(k, 142) < 0.5 { 0.12 } else { -0.12 },
        phase: dice(k, 143) * TAU,
    };
    commands
        .spawn((
            tag,
            circling,
            Mesh3d(body.clone()),
            mat.clone(),
            Transform::from_scale(Vec3::splat(3.2)),
            Visibility::default(),
            NotShadowCaster,
        ))
        .with_children(|p| {
            for side in [1.0, -1.0] {
                p.spawn((
                    // It glides, and only now and then beats its wings.
                    Flap {
                        side,
                        rate: 1.4,
                        phase: dice(k, 144) * TAU,
                    },
                    Mesh3d(wing.clone()),
                    mat.clone(),
                    Transform::from_scale(Vec3::new(side, 1.0, 1.0)),
                    NotShadowCaster,
                ));
            }
        });
}

/// Brings a route to life, when a ride on it starts.
fn enter_route(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    course: Res<Course>,
    models: Res<Models>,
    material: Res<RiderMaterial>,
) {
    let Some(route) = course.route.as_deref() else {
        return;
    };
    let started = std::time::Instant::now();
    let roadside = Roadside::of(route);
    let built = Built::of(route);
    let material = &material.0;
    let step = route.step().max(0.5);
    let (mut walkers, mut tractors, mut flights, mut squirrels) = (0, 0, 0, 0);
    let (mut raptors, mut rabbits) = (0, 0);
    // Where the first of each kind is, kilometres along: to go and look.
    let km = |k: usize| k as f32 * step / 1000.0;
    let (mut first_stroll, mut first_tractor, mut first_squirrel) = (None, None, None);

    // People on the paths and the tracks.
    for (seed, path) in rambles(route, &roadside) {
        spawn_walker(
            &mut commands,
            &models,
            material,
            RouteLife,
            &Arc::new(path),
            seed,
        );
        walkers += 1;
    }

    // Riders on the tracks and paths nobody walks.
    let mut cyclists = 0;
    for (seed, path) in rides(route, &roadside) {
        let colors = rider_colors(seed);
        let rider = crate::rider::spawn(&mut commands, &mut meshes, material, &colors);
        let speed = 4.5 + 2.5 * dice(seed, 121);
        commands.entity(rider).insert((
            RouteLife,
            Traveller {
                s: dice(seed, 122) * path.length(),
                path: Arc::new(path),
                speed: if dice(seed, 123) < 0.5 { speed } else { -speed },
                right: 0.5,
            },
            Pedalling,
        ));
        cyclists += 1;
    }

    // And on the verge where there are houses: a village.
    for (k, seed, path) in strolls(route, &roadside, &built, 34 - walkers) {
        spawn_walker(
            &mut commands,
            &models,
            material,
            RouteLife,
            &Arc::new(path),
            seed,
        );
        walkers += 1;
        first_stroll.get_or_insert(km(k));
    }

    let every = (40.0 / step).ceil() as usize;
    for k in (0..route.line.len()).step_by(every) {
        let seed = k as u32;
        let here = roadside.points[k];
        let heading = heading_at(route, k);
        let side = if dice(seed, 81) < 0.5 { 1.0 } else { -1.0 };
        let out = right_of(heading) * side;

        // A tractor at work, up and down a field.
        let field = here + out * (35.0 + dice(seed, 82) * 110.0);
        if tractors < 10 && dice(seed, 83) < 0.08 && cover_at(route, field) == Some(Cover::Crop) {
            // Along the road, as far as the field goes each way.
            let reach = |way: f32| {
                (1..14)
                    .map(|n| field + heading * way * (n as f32 * 8.0))
                    .take_while(|p| {
                        cover_at(route, *p) == Some(Cover::Crop) && !roadside.within(*p, 14.0)
                    })
                    .last()
                    .unwrap_or(field)
            };
            let (from, to) = (reach(-1.0), reach(1.0));
            let pieces = (from.distance(to) / 6.0).ceil().max(1.0) as usize;
            let points = (0..=pieces)
                .map(|n| on_ground(route, from.lerp(to, n as f32 / pieces as f32)))
                .collect();
            if let Some(path) = Path::new(points).filter(|path| path.length() > 40.0) {
                let model = models.tractors[tractors % models.tractors.len()].clone();
                commands.spawn((
                    RouteLife,
                    Traveller {
                        s: dice(seed, 84) * path.length(),
                        path: Arc::new(path),
                        speed: 2.2,
                        right: 0.0,
                    },
                    Mesh3d(model),
                    MeshMaterial3d(material.clone()),
                    Transform::default(),
                    Visibility::default(),
                ));
                tractors += 1;
                first_tractor.get_or_insert(km(k));
            }
        }

        // Birds over the country: white ones by the water.
        if flights < 26 && dice(seed, 85) < 0.14 {
            let over = here + out * (20.0 + dice(seed, 86) * 90.0);
            let by_water = (-2..=2)
                .any(|n| cover_at(route, over + out * (n as f32 * 60.0)) == Some(Cover::Water));
            let white = by_water || route.climate == Climate::Mediterranean && dice(seed, 87) < 0.5;
            let centre = on_ground(route, over) + Vec3::Y * (22.0 + dice(seed, 88) * 25.0);
            spawn_birds(
                &mut commands,
                &models,
                material,
                RouteLife,
                centre,
                white,
                seed,
            );
            flights += 1;
        }

        // A bird of prey, turning slowly high over the fields.
        let field = here + out * (40.0 + dice(seed, 124) * 120.0);
        if raptors < 8
            && dice(seed, 125) < 0.05
            && matches!(cover_at(route, field), Some(Cover::Crop | Cover::Meadow))
        {
            let centre = on_ground(route, field) + Vec3::Y * (55.0 + dice(seed, 126) * 40.0);
            spawn_raptor(&mut commands, &models, material, RouteLife, centre, seed);
            raptors += 1;
        }

        // A rabbit in the open by the road, which bolts across it.
        let reach = route.half_width_at(k) + 3.0;
        let (from, to) = (here + out * reach, here - out * reach);
        let open = |p: Vec2| matches!(cover_at(route, p), Some(Cover::Meadow | Cover::Grass));
        if rabbits < 20
            && dice(seed, 127) < 0.12
            && open(from + out * 3.0)
            && open(to - out * 3.0)
            && !built.within(from, 20.0)
        {
            let y = route.line[k][2] + 0.03;
            let from = Vec3::new(from.x, y, from.y);
            commands.spawn((
                RouteLife,
                Dasher::new(from, Vec3::new(to.x, y, to.y)),
                Mesh3d(models.rabbit.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(from)
                    .with_rotation(Quat::from_rotation_y(facing(-out))),
                Visibility::default(),
            ));
            rabbits += 1;
        }

        // A squirrel where the road goes through the woods: it waits on
        // one side, and will cross.
        let reach = route.half_width_at(k) + 2.5;
        let (from, to) = (here + out * reach, here - out * reach);
        let wooded = cover_at(route, from + out * 4.0) == Some(Cover::Forest)
            && cover_at(route, to - out * 4.0) == Some(Cover::Forest);
        if squirrels < 24 && wooded && dice(seed, 89) < 0.35 {
            let y = route.line[k][2] + 0.03;
            let from = Vec3::new(from.x, y, from.y);
            commands.spawn((
                RouteLife,
                Dasher::new(from, Vec3::new(to.x, y, to.y)),
                Mesh3d(models.squirrel.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_translation(from)
                    .with_rotation(Quat::from_rotation_y(facing(-out))),
                Visibility::default(),
            ));
            squirrels += 1;
            first_squirrel.get_or_insert(km(k));
        }
    }
    spawn_airliner(&mut commands, &models, RouteLife, route.line.len() as u32);
    info!(
        "life on {}: {walkers} walkers (in a village from km {first_stroll:.1?}), \
         {tractors} tractors (km {first_tractor:.1?}), {flights} flights of birds, {squirrels} \
         squirrels (km {first_squirrel:.1?}), {cyclists} cyclists, {raptors} birds of prey, \
         {rabbits} rabbits, placed in {} ms",
        route.name,
        started.elapsed().as_millis()
    );
}

fn leave_route(mut commands: Commands, life: Query<Entity, With<RouteLife>>) {
    for entity in &life {
        commands.entity(entity).despawn();
    }
}

/// How far out of the track's inner edge people walk around it.
const PROMENADE_M: f32 = 17.0;

/// The people who stand and sit around the velodrome: in the stand, and a
/// few cars parked behind it. Goes into the velodrome's own meshes.
pub fn velodrome_still() -> FlatMesh {
    let mut m = FlatMesh::new();
    let half_len = velodrome::straight_m() / 2.0 - 2.0;
    let wall_z = -(velodrome::RADIUS_M
        + velodrome::WIDTH_M * velodrome::BANK_STRAIGHT_DEG.to_radians().cos())
        - 0.15;
    // The stand's rows, as it builds them: a few of its seats are taken.
    for tier in 0..7u32 {
        let z = wall_z - 1.5 - tier as f32 - 0.62;
        let y = 1.2 + tier as f32 * 0.55 + 0.36;
        for seat in 0..(2.0 * half_len / 0.7) as u32 {
            let seed = tier * 1000 + seat;
            if dice(seed, 91) > 0.11 {
                continue;
            }
            let x = -half_len + 0.5 + seat as f32 * 0.7;
            // They look at the track: towards +Z.
            person(&mut m, Vec3::new(x, y, z + 0.1), PI, seed, true);
        }
    }
    // A car park behind the stand.
    for slot in 0..9u32 {
        if dice(slot, 92) < 0.3 {
            continue;
        }
        let x = -half_len * 0.8 + slot as f32 * 3.1;
        let z = wall_z - 16.0;
        let y = crate::environment::height(x, z) + 0.02;
        car(&mut m, Vec3::new(x, y, z), 0.0, slot + 40, true);
    }
    m
}

/// Life around the velodrome: people who stroll around it, birds, the
/// airliner. There from the start, and hidden with the velodrome.
fn enter_velodrome(mut commands: Commands, models: Res<Models>, material: Res<RiderMaterial>) {
    let material = &material.0;
    // The way around the track, on the flat ground outside it.
    let around: Vec<Vec3> = (0..=250)
        .map(|n| {
            let (at, _) = velodrome::surface(n as f32, velodrome::WIDTH_M);
            let station = velodrome::station(n as f32);
            let out = at + station.outward * PROMENADE_M;
            Vec3::new(
                out.x,
                crate::environment::height(out.x, out.z) + 0.03,
                out.z,
            )
        })
        .collect();
    if let Some(path) = Path::new(around).map(Arc::new) {
        for walker in 0..7 {
            spawn_walker(
                &mut commands,
                &models,
                material,
                VelodromeWorld,
                &path,
                walker + 300,
            );
        }
    }
    for (flight, (x, z)) in [(70.0, -60.0), (-90.0, 40.0), (20.0, 110.0)]
        .into_iter()
        .enumerate()
    {
        let centre = Vec3::new(x, 26.0 + flight as f32 * 7.0, z);
        spawn_birds(
            &mut commands,
            &models,
            material,
            VelodromeWorld,
            centre,
            false,
            flight as u32 + 500,
        );
    }
    spawn_airliner(&mut commands, &models, VelodromeWorld, 7);
    info!("life at the velodrome: 7 people out for a walk, 3 flights of birds");
}

fn travel(time: Res<Time>, mut travellers: Query<(&mut Traveller, &mut Transform)>) {
    let dt = time.delta_secs().min(0.1);
    for (mut traveller, mut transform) in &mut travellers {
        let length = traveller.path.length();
        let mut s = traveller.s + traveller.speed * dt;
        if traveller.path.closed {
            s = s.rem_euclid(length);
        } else if s < 0.0 || s > length {
            // At an end of the line: about turn.
            s = s.clamp(0.0, length);
            traveller.speed = -traveller.speed;
        }
        traveller.s = s;
        let (position, along) = traveller.path.sample(s);
        let forward = if traveller.speed < 0.0 { -along } else { along };
        let right = Vec3::new(-forward.z, 0.0, forward.x).normalize_or(Vec3::X);
        transform.translation = position + right * traveller.right;
        transform.look_to(forward, Vec3::Y);
    }
}

fn swing(time: Res<Time>, mut limbs: Query<(&Swing, &mut Transform)>) {
    let t = time.elapsed_secs();
    for (swing, mut transform) in &mut limbs {
        let angle = swing.reach * (t * swing.rate + swing.phase).sin();
        transform.rotation = Quat::from_rotation_x(angle);
    }
}

fn fly(
    time: Res<Time>,
    mut birds: Query<(&Circling, &mut Transform), Without<Flap>>,
    mut wings: Query<(&Flap, &mut Transform), Without<Circling>>,
) {
    let t = time.elapsed_secs();
    for (circling, mut transform) in &mut birds {
        let a = circling.phase + t * circling.turn;
        let offset = Vec3::new(a.cos(), 0.0, a.sin()) * circling.radius;
        let lift = Vec3::Y * (1.5 * (a * 2.3).sin());
        // Along the circle, the way it turns, leaning into it.
        let tangent = Vec3::new(-a.sin(), 0.0, a.cos()) * circling.turn.signum();
        transform.translation = circling.centre + offset + lift;
        transform.look_to(tangent, Vec3::Y);
        transform.rotate_local_z(-0.3 * circling.turn.signum());
    }
    for (flap, mut transform) in &mut wings {
        // A few beats, then a glide.
        let beat = (t * flap.rate + flap.phase).sin();
        let glide = (t * 0.7 + flap.phase).sin().max(0.0);
        transform.rotation = Quat::from_rotation_z(flap.side * (0.15 + 0.6 * beat * (1.0 - glide)));
    }
}

fn dash(
    time: Res<Time>,
    pose: Res<RiderPose>,
    mut squirrels: Query<(&mut Dasher, &mut Transform)>,
) {
    let dt = time.delta_secs().min(0.1);
    for (mut dasher, mut transform) in &mut squirrels {
        if dasher.run.is_none() && !dasher.resting {
            // Waiting: nothing moves until somebody comes.
            let away = pose.position.distance(dasher.from);
            if !(14.0..34.0).contains(&away) {
                continue;
            }
        }
        let (at, across) = dasher.step(pose.position, dt);
        transform.translation = at;
        if across {
            // Facing the road it came over.
            let back = (dasher.to - dasher.from).normalize_or(Vec3::X);
            transform.look_to(back, Vec3::Y);
        }
    }
}

/// How long the sky stays empty after a crossing, seconds.
const EMPTY_S: f32 = 70.0;

/// The height over the camera at which something `ahead` metres in front
/// of it shows in the sky of the picture, metres. A camera that follows a
/// rider looks down at the road and shows only a few degrees of sky, the
/// top of which the figures of the ride cover: an airliner where
/// airliners fly would never be seen. A third of the way up that sky, and
/// never on the ground nor overhead.
fn in_the_sky(camera: &Transform, projection: &Projection, ahead: f32) -> f32 {
    let half_fov = match projection {
        Projection::Perspective(p) => p.fov / 2.0,
        _ => 0.4,
    };
    let top = camera.forward().y.asin() + half_fov;
    let elevation = (0.35 * top).clamp(0.03, 0.45);
    ahead * elevation.tan()
}

fn cross_the_sky(
    time: Res<Time>,
    clock: Res<crate::daylight::Clock>,
    camera: Query<(&Transform, &Projection), (With<MainCamera>, Without<Airliner>)>,
    mut airliners: Query<(&mut Airliner, &mut Transform)>,
) {
    let Ok((camera, projection)) = camera.single() else {
        return;
    };
    for (mut airliner, mut transform) in &mut airliners {
        airliner.since += time.delta_secs();
        if airliner.since > airliner.craft.flight().2 + EMPTY_S {
            // The next one, across what the camera looks at now, from
            // one side or the other and a little askew: what flies at
            // this hour.
            airliner.craft = Craft::at(crate::daylight::Daylight::at(clock.hour).night);
            airliner.since = 0.0;
            airliner.crossing += 1;
            let k = airliner.crossing;
            let looks = camera.forward().with_y(0.0).normalize_or(Vec3::NEG_Z);
            let across = Vec3::new(-looks.z, 0.0, looks.x);
            let side = if dice(k, 43) < 0.5 { -1.0 } else { 1.0 };
            let askew = (dice(k, 44) - 0.5) * 0.7;
            airliner.along = (across * side + looks * askew).normalize();
            let ahead = airliner.craft.flight().0;
            airliner.middle = looks * ahead + Vec3::Y * in_the_sky(camera, projection, ahead);
        }
        // Between two crossings it waits further than anything is drawn.
        let (_, flight_m, crossing_s, scale) = airliner.craft.flight();
        let shown = airliner.since <= crossing_s;
        let travelled = (airliner.since / crossing_s - 0.5) * flight_m;
        let far = if shown {
            Vec3::ZERO
        } else {
            Vec3::Y * 50_000.0
        };
        transform.translation =
            camera.translation + airliner.middle + airliner.along * travelled + far;
        transform.look_to(airliner.along, Vec3::Y);
        transform.scale = Vec3::splat(scale);
    }
}

/// Shows the craft that flies, and hides the other.
fn show_craft(flights: Query<&Airliner>, mut crafts: Query<(&Shows, &ChildOf, &mut Visibility)>) {
    for (shows, parent, mut visibility) in &mut crafts {
        let Ok(flight) = flights.get(parent.parent()) else {
            continue;
        };
        let wanted = if flight.craft == shows.0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(wanted);
    }
}

/// Lights that flash.
fn blink(time: Res<Time>, mut lights: Query<(&Blink, &mut Visibility)>) {
    let t = time.elapsed_secs();
    for (light, mut visibility) in &mut lights {
        let wanted = if t % light.every < light.lit {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        visibility.set_if_neq(wanted);
    }
}

pub struct LifePlugin;

impl Plugin for LifePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Startup,
            (build_models, enter_velodrome)
                .chain()
                .after(crate::scene::spawn_world),
        )
        .add_systems(
            OnEnter(Screen::Ride),
            enter_route.after(crate::route::enter),
        )
        .add_systems(OnExit(Screen::Ride), leave_route)
        .add_systems(
            Update,
            (
                travel,
                swing,
                fly,
                dash,
                (cross_the_sky, show_craft).chain(),
                blink,
                pedal,
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fences_go_in_whole_runs() {
        let at = |n: usize| Vec3::new(n as f32 * 3.0, 0.0, 0.0);
        // m: meadow, o: other land, x: no fence may stand.
        let spots = |plan: &str| -> Vec<Option<(Vec3, bool)>> {
            plan.chars()
                .enumerate()
                .map(|(n, c)| match c {
                    'm' => Some((at(n), true)),
                    'o' => Some((at(n), false)),
                    _ => None,
                })
                .collect()
        };
        let lengths =
            |plan: &str| -> Vec<usize> { fence_runs(&spots(plan)).iter().map(Vec::len).collect() };
        // A gap of one or two spots of other land is fenced over.
        assert_eq!(lengths("mmmmomommmoommm"), [15]);
        // Three is the end of the paddock, and what is left is too short.
        assert_eq!(lengths("mmmmmmooommm"), [6]);
        // Where a fence may not stand, it stops.
        assert_eq!(lengths("mmmmmmmxmmmmmmm"), [7, 7]);
        // Other land after a run is not fenced.
        assert_eq!(lengths("mmmmmmoo"), [6]);
        // A lone length is never put up.
        assert_eq!(lengths("ommo"), Vec::<usize>::new());
    }

    #[test]
    fn a_squirrel_crosses_once_and_stays_across() {
        let (near, far) = (Vec3::ZERO, Vec3::new(0.0, 0.0, 9.0));
        let mut squirrel = Dasher::new(near, far);
        // A rider who stops 20 m away, by the side it waits on.
        let rider = Vec3::new(20.0, 0.0, 0.0);
        let mut seen = Vec::new();
        for _ in 0..200 {
            seen.push(squirrel.step(rider, 1.0 / 30.0).0);
        }
        let landed = seen.iter().position(|at| *at == far).unwrap();
        assert!(landed > 10, "it ran across");
        assert!(
            seen[landed..].iter().all(|at| *at == far),
            "and stayed there"
        );
        // Once the rider has gone, the next one sends it back.
        squirrel.step(Vec3::new(0.0, 0.0, 80.0), 0.1);
        let back = (0..200)
            .map(|_| squirrel.step(Vec3::new(20.0, 0.0, 9.0), 1.0 / 30.0).0)
            .last();
        assert_eq!(back, Some(near));
    }

    #[test]
    fn a_line_is_gone_along_at_an_even_pace() {
        let path = Path::new(vec![
            Vec3::ZERO,
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 30.0),
        ])
        .unwrap();
        assert_eq!(path.length(), 40.0);
        let (at, along) = path.sample(5.0);
        assert_eq!((at, along), (Vec3::new(5.0, 0.0, 0.0), Vec3::X));
        let (at, along) = path.sample(25.0);
        assert_eq!((at, along), (Vec3::new(10.0, 0.0, 15.0), Vec3::Z));
        // Its ends are its ends.
        assert_eq!(path.sample(-3.0).0, Vec3::ZERO);
        assert_eq!(path.sample(99.0).0, Vec3::new(10.0, 0.0, 30.0));
        assert!(!path.closed);
        // A ring is gone round and round.
        let ring = Path::new(vec![
            Vec3::ZERO,
            Vec3::X * 9.0,
            Vec3::Z * 9.0,
            Vec3::X * 0.5,
        ])
        .unwrap();
        assert!(ring.closed);
        // A point, or nothing, is no line.
        assert!(Path::new(vec![Vec3::ZERO]).is_none());
        assert!(Path::new(vec![Vec3::ZERO, Vec3::ZERO]).is_none());
    }

    #[test]
    fn models_face_the_way_they_go() {
        // North is -Z: no turn. East is +X: a quarter turn to the right.
        assert!(facing(Vec2::new(0.0, -1.0)).abs() < 1e-6);
        let east = Quat::from_rotation_y(facing(Vec2::X)) * Vec3::NEG_Z;
        assert!(east.distance(Vec3::X) < 1e-5, "{east}");
        assert_eq!(right_of(Vec2::X), Vec2::Y);
    }

    #[test]
    fn walls_are_kept_clear_of() {
        let house = [[0.0, 0.0], [10.0, 0.0], [10.0, 6.0], [0.0, 6.0]];
        // Indoors, against a wall, and out in the garden.
        assert!(touches(&house, Vec2::new(5.0, 3.0), 0.5));
        assert!(touches(&house, Vec2::new(11.0, 3.0), 2.0));
        assert!(touches(&house, Vec2::new(-0.3, -0.3), 0.5));
        assert!(!touches(&house, Vec2::new(13.0, 3.0), 2.0));
        assert!(!touches(&house, Vec2::new(5.0, -4.0), 2.0));
        assert!(!touches(&[], Vec2::ZERO, 2.0));
    }

    use crate::route::tests::village;

    #[test]
    fn walkers_and_parked_cars_never_share_ground() {
        let route = village();
        let (roadside, built, line) = (Roadside::of(&route), Built::of(&route), Line::of(&route));
        let cars = parked_cars(&route, &roadside, &built);
        let walks = strolls(&route, &roadside, &built, 34);
        assert!(
            !cars.is_empty() && !walks.is_empty(),
            "nobody in the village"
        );
        for (_, _, walk) in &walks {
            let mut s = 0.0;
            while s <= walk.length() {
                let p = walk.sample(s).0;
                let p = Vec2::new(p.x, p.z);
                // Arms' length from any car, and off the road by as much.
                for car in &cars {
                    assert!(
                        car.distance(p) > WALKER_HALF_M,
                        "a walker at {p} is in a car"
                    );
                }
                let (d, k, _) = line.off(p.x, p.y).unwrap();
                assert!(
                    d >= route.half_width_at(k) + WALKER_HALF_M - 1e-3,
                    "{d} at {p}"
                );
                s += 0.5;
            }
        }
        // And no car has a wheel where people walk, let alone on the road.
        for car in &cars {
            for corner in car.outline() {
                let (d, k, _) = line.off(corner.x, corner.y).unwrap();
                assert!(d >= route.beside(k).walk.1 - 1e-3, "{d} at {corner}");
                assert!(!built.within(corner, 0.3));
            }
        }
    }

    #[test]
    fn people_walk_on_the_pavement() {
        // In the village's street, a stroll is on the pavement: above the
        // carriageway by its height, between the kerb and the walls.
        let route = village();
        let (roadside, built, line) = (Roadside::of(&route), Built::of(&route), Line::of(&route));
        let walks = strolls(&route, &roadside, &built, 34);
        assert!(!walks.is_empty());
        let mut on_pavement = 0;
        for (_, _, walk) in &walks {
            let mut s = 0.0;
            while s <= walk.length() {
                let p = walk.sample(s).0;
                let (d, k, _) = line.off(p.x, p.z).unwrap();
                if route.street_at(k) && route.settled(k) {
                    let edge = route.half_width_at(k);
                    assert!(d > edge + rustine_world::KERB_M && d < edge + route.shoulder_at(k));
                    let above = p.y - crate::route::tests::road_y(&route, p.x);
                    assert!(
                        (above - rustine_world::PAVEMENT_UP_M).abs() < 0.02,
                        "{above}"
                    );
                    on_pavement += 1;
                }
                s += 1.0;
            }
        }
        assert!(on_pavement > 20, "{on_pavement}");
    }

    #[test]
    fn nobody_parks_or_strolls_across_a_junction() {
        // The village's side street comes onto the road between its
        // houses: its mouth is the cars', the ones that turn there.
        let route = village();
        assert!(route.mouths.len() >= 4, "{:?}", route.mouths);
        let (roadside, built, line) = (Roadside::of(&route), Built::of(&route), Line::of(&route));
        let side_of = |p: Vec2, k: usize, away: [f32; 2]| {
            let _ = p;
            right_of(heading_at(&route, k))
                .dot(Vec2::from(away))
                .signum()
        };
        for car in parked_cars(&route, &roadside, &built) {
            let (_, k, away) = line.off(car.at.x, car.at.y).unwrap();
            assert!(
                !route.in_mouth(k, side_of(car.at, k, away)),
                "a car at {}",
                car.at
            );
        }
        for (_, _, walk) in strolls(&route, &roadside, &built, 34) {
            let mut s = 0.0;
            while s <= walk.length() {
                let p = walk.sample(s).0;
                let (_, k, away) = line.off(p.x, p.z).unwrap();
                let p = Vec2::new(p.x, p.z);
                assert!(!route.in_mouth(k, side_of(p, k, away)), "a walker at {p}");
                s += 1.0;
            }
        }
    }

    #[test]
    fn a_walk_on_a_path_ends_at_the_road() {
        // The village's track crosses the road and its path ends on it:
        // a walk is on one side, and stops short of what lies beside the
        // road; nor does it lead onto a road with cars.
        let route = village();
        let (line, ways) = (Line::of(&route), Ways::of(&route));
        let clear = off_the_roads(&route, &line, &ways);
        let mut walks = 0;
        for way in &route.ways {
            if !matches!(way.kind, Way::PATH | Way::TRACK) {
                continue;
            }
            let walk = ramble(&route, way, &clear).expect("a walk on each");
            walks += 1;
            let (mut s, mut sides) = (0.0, Vec::new());
            while s <= walk.length() {
                let p = walk.sample(s).0;
                let (d, k, away) = line.off(p.x, p.z).unwrap_or((f32::MAX, 0, [0.0; 2]));
                let beside = route.beside(k);
                assert!(d > beside.park.unwrap().1, "{d} from the road at {p}");
                if d < 60.0 {
                    let heading = heading_at(&route, k);
                    sides.push(right_of(heading).dot(Vec2::from(away)) > 0.0);
                }
                s += 1.0;
            }
            assert!(
                sides.iter().all(|side| *side == sides[0]),
                "the walk crosses the road"
            );
        }
        assert_eq!(walks, 2);
    }

    #[test]
    fn the_same_dice_every_time() {
        assert_eq!(dice(3, 7), dice(3, 7));
        assert_ne!(dice(3, 7), dice(7, 3));
        let rolls: Vec<f32> = (0..1000).map(|k| dice(k, 1)).collect();
        assert!(rolls.iter().all(|r| (0.0..1.0).contains(r)));
        let mean = rolls.iter().sum::<f32>() / 1000.0;
        assert!((0.45..0.55).contains(&mean), "{mean}");
    }

    #[test]
    fn everything_has_a_shape() {
        let mut m = FlatMesh::new();
        cow(&mut m, Vec3::ZERO, 0.3, 1);
        car(&mut m, Vec3::X * 5.0, 1.0, 2, true);
        person(&mut m, Vec3::X * 9.0, 0.0, 3, false);
        person(&mut m, Vec3::X * 11.0, 0.0, 4, true);
        tractor(&mut m, 5);
        for k in 0..6 {
            let at = Vec3::new(k as f32 * 3.0, 0.0, 6.0);
            sheep(&mut m, at, 0.2, k);
            horse(&mut m, at + Vec3::Z * 4.0, 1.1, k);
            deer(&mut m, at + Vec3::Z * 8.0, 2.0, k);
        }
        assert!(m.triangle_count() > 1000);
        // Nothing is drawn under the ground it stands on, nor absurdly
        // tall.
        assert!(
            m.corners().all(|p| (-0.05..3.0).contains(&p.y)),
            "a corner out of bounds"
        );
        for model in [
            squirrel(),
            rabbit(),
            airliner(),
            light_aircraft(),
            strobe(),
            trail(&[Vec3::ZERO], 60.0, 0.3, 2.5, 0xffffff, 0.45),
            wing(rgb(0)),
            bird_body(rgb(0)),
        ] {
            assert!(model.triangle_count() > 0);
        }
        // The people in the stand, and the cars behind it.
        assert!(velodrome_still().triangle_count() > 2000);
    }
}
