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
//!
//! Here: the shapes of what lives, where it is placed, and how some of it
//! moves; what draws the game spawns and moves it (`crates/godot`'s
//! `life.rs`).

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec2, Vec3};
use rustine_world::{
    Beside, Building, Climate, Cover, Line, Near, PoiKind, Route, Tree, Way, Ways,
};
use tracing::{debug, info};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::lake::{self, Lake, Still};
use crate::poi::{self, Lettering};
use crate::prepare::Step;
use crate::route::brighten;
use crate::season::Season;
use crate::vehicles::{self, Vehicle};
use crate::velodrome;

pub const SKIN: [u32; 3] = [0xf1c9a5, 0xd9a47c, 0x8d5a3b];
pub const HAIR: [u32; 4] = [0x3b2f2a, 0x6b4a2f, 0xc9a35a, 0xd8d5cf];
pub const COATS: [u32; 6] = [0xe07a5f, 0x3d405b, 0x81b29a, 0xf2cc8f, 0x5b7fa6, 0xb5546a];
pub const TROUSERS: [u32; 3] = [0x2f3e55, 0x4a4238, 0x6b6f7a];
pub const DOGS: [u32; 4] = [0x8a5a34, 0x2b2622, 0xe8dcc6, 0xb9a27d];
pub const PAINT: [u32; 7] = [
    0xf2f0ea, 0xb9bcc2, 0x4a4e57, 0xb23a3a, 0x3d5f8f, 0x23262b, 0xd9c9a3,
];
pub const TRACTORS: [u32; 3] = [0x3f7d3a, 0xc23b2e, 0x2f5f9e];
pub const UMBRELLAS: [u32; 6] = [0x1f2126, 0x24365a, 0xb3262b, 0x2f6b3a, 0xe0b422, 0x6a3d7a];
pub const TYRE: u32 = 0x24262a;
pub const GLASS: u32 = 0x33414f;

/// A number in [0, 1) from two others: the same every time.
pub fn dice(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca6b) ^ 0x4c69_6665;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

pub fn pick(colors: &[u32], a: u32, b: u32) -> [f32; 4] {
    rgb(colors[(dice(a, b) * colors.len() as f32) as usize % colors.len()])
}

/// Draws a model somewhere, turned some way: every block of it is given
/// in the model's own frame.
pub struct Pen<'a> {
    m: &'a mut FlatMesh,
    at: Vec3,
    turn: Quat,
}

impl Pen<'_> {
    pub(crate) fn block(&mut self, center: Vec3, half: Vec3, color: [f32; 4]) {
        self.m
            .cuboid(self.at + self.turn * center, half, self.turn, color);
    }

    pub(crate) fn tilted(&mut self, center: Vec3, half: Vec3, tilt: Quat, color: [f32; 4]) {
        self.m
            .cuboid(self.at + self.turn * center, half, self.turn * tilt, color);
    }

    /// A cone standing on `base`, `sides` faces around.
    pub(crate) fn cone(&mut self, base: Vec3, radius: f32, height: f32, color: [f32; 4]) {
        self.m
            .cone(self.at + self.turn * base, radius, height, 8, 0.0, color);
    }

    /// A sheet of cloth between three points of the model, seen from both
    /// sides: a sail.
    pub(crate) fn sheet(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 4]) {
        let [a, b, c] = [a, b, c].map(|p| self.at + self.turn * p);
        self.m.tri(a, b, c, color);
        self.m.tri(a, c, b, color);
    }

    /// A beam from one point of the model to another.
    pub(crate) fn beam(&mut self, from: Vec3, to: Vec3, thickness: f32, color: [f32; 4]) {
        let (from, to) = (self.at + self.turn * from, self.at + self.turn * to);
        self.m.beam(from, to, thickness, color);
    }

    pub(crate) fn ball(&mut self, center: Vec3, radius: f32, color: [f32; 4]) {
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

pub fn pen(m: &mut FlatMesh, at: Vec3, turn: f32) -> Pen<'_> {
    turned(m, at, Quat::from_rotation_y(turn))
}

/// A pen that draws turned every way: for what leans as the ground does.
pub fn turned(m: &mut FlatMesh, at: Vec3, turn: Quat) -> Pen<'_> {
    Pen { m, at, turn }
}

/// How something set on sloping ground sits: facing along `ahead`, its
/// nose up by `rise` (metres a metre) and its right side up by `lean`.
/// The model's frame is the usual one: forward -Z, up +Y, right +X.
pub fn sitting(ahead: Vec2, rise: f32, lean: f32) -> Quat {
    let forward = Vec3::new(ahead.x, rise, ahead.y).normalize();
    let side = right_of(ahead);
    let right = Vec3::new(side.x, lean, side.y).normalize();
    let up = right.cross(forward).normalize();
    let right = forward.cross(up).normalize();
    Quat::from_mat3(&glam::Mat3::from_cols(right, up, -forward))
}

/// How high a walker's hips are: where the legs swing from.
pub const HIP: f32 = 0.82;

/// A person without legs: they come apart, to walk.
pub fn torso(p: &mut Pen, k: u32) {
    holding(p, k, Holds::Nothing);
}

/// What a walker holds up in the left hand (the right one holds the
/// dog's lead): an umbrella when it rains, a torch out in the country at
/// night.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    Nothing,
    Umbrella,
    Torch,
}

impl Holds {
    pub const ALL: [Self; 3] = [Self::Nothing, Self::Umbrella, Self::Torch];
}

/// Where a walker's torch shines from, and a runner's lamp on the
/// forehead, in the walker's frame.
pub const TORCH_LENS: Vec3 = Vec3::new(-0.235, 0.985, -0.455);
pub const HEADLAMP: Vec3 = Vec3::new(0.0, 1.62, -0.118);

/// A walker's body, holding up what it `holds`.
pub fn holding(p: &mut Pen, k: u32, holds: Holds) {
    let (coat, skin) = (pick(&COATS, k, 1), pick(&SKIN, k, 2));
    p.block(Vec3::new(0.0, 1.12, 0.0), Vec3::new(0.19, 0.30, 0.11), coat);
    for side in [-1.0, 1.0] {
        if side < 0.0 && holds != Holds::Nothing {
            continue;
        }
        p.block(
            Vec3::new(side * 0.245, 1.10, 0.0),
            Vec3::new(0.05, 0.28, 0.06),
            coat,
        );
    }
    if holds != Holds::Nothing {
        // The upper arm down to the elbow, the forearm up or forward.
        p.block(
            Vec3::new(-0.245, 1.25, 0.0),
            Vec3::new(0.05, 0.14, 0.06),
            coat,
        );
        let elbow = Vec3::new(-0.245, 1.13, 0.0);
        let hand = if holds == Holds::Umbrella {
            Vec3::new(-0.2, 1.28, -0.27)
        } else {
            Vec3::new(-0.235, 1.02, -0.3)
        };
        p.beam(elbow, hand, 0.1, coat);
        p.ball(hand, 0.05, skin);
        let dark = rgb(0x2a2a2e);
        if holds == Holds::Umbrella {
            let top = Vec3::new(-0.06, 2.14, -0.08);
            p.beam(hand - Vec3::Y * 0.08, top, 0.025, dark);
            p.cone(top - Vec3::Y * 0.2, 0.56, 0.22, pick(&UMBRELLAS, k, 5));
        } else {
            p.beam(
                hand + Vec3::new(0.0, 0.0, 0.04),
                TORCH_LENS + Vec3::new(0.0, 0.005, 0.015),
                0.05,
                dark,
            );
        }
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
pub fn leg(p: &mut Pen, k: u32) {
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
pub fn person(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32, seated: bool) {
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
pub fn dog_body(p: &mut Pen, k: u32, lead: Option<Vec3>) {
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
pub fn dog_legs(p: &mut Pen, k: u32) {
    for side in [-0.07, 0.07] {
        p.block(
            Vec3::new(side, -0.15, 0.0),
            Vec3::new(0.03, 0.15, 0.035),
            pick(&DOGS, k, 5),
        );
    }
}

/// A cow, grazing or looking up.
pub fn cow(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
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
pub fn edge_post(m: &mut FlatMesh, at: Vec3, turn: f32) {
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
pub fn fence_post(m: &mut FlatMesh, at: Vec3) {
    m.cuboid(
        at + Vec3::Y * 0.55,
        Vec3::new(0.05, 0.55, 0.05),
        Quat::IDENTITY,
        rgb(0x8a6a48),
    );
}

/// A length of paddock fence: a post at `from`, and two rails to `to`.
pub fn fence(m: &mut FlatMesh, from: Vec3, to: Vec3) {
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
pub fn bale(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let straw = mix(rgb(0xd8b45e), rgb(0xb89048), dice(k, 85));
    let mut p = pen(m, at, turn);
    let half = Vec3::new(0.62, 0.72 * 0.92, 0.72 * 0.38);
    for eighth in 0..4 {
        let tilt = Quat::from_rotation_x(eighth as f32 * PI / 4.0);
        p.tilted(Vec3::Y * 0.7, half, tilt, straw);
    }
}

/// A car of the kind `k` draws (`Vehicle::car_of`), in its paint: its
/// lamps painted on (a car that is parked) or left to lights that shine
/// (one that drives, `vehicles::lamps_of`).
pub fn car(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32, lamps: bool) {
    car_turned(m, at, Quat::from_rotation_y(turn), k, lamps);
}

/// The same, turned every way: a car parked on a slope.
pub fn car_turned(m: &mut FlatMesh, at: Vec3, turn: Quat, k: u32, lamps: bool) {
    vehicles::draw(m, at, turn, Vehicle::car_of(k), k, lamps, false);
}

pub fn tractor(m: &mut FlatMesh, k: u32) {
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

pub fn bird_body(color: [f32; 4]) -> FlatMesh {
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
pub fn wing(color: [f32; 4]) -> FlatMesh {
    let mut m = FlatMesh::new();
    let (root_front, root_back) = (Vec3::new(0.0, 0.0, -0.14), Vec3::new(0.0, 0.0, 0.12));
    let (tip_front, tip_back) = (Vec3::new(0.62, 0.0, -0.02), Vec3::new(0.56, 0.0, 0.1));
    m.quad_both(root_front, tip_front, tip_back, root_back, Vec3::Y, color);
    m
}

/// How many looks a paraglider has: the colours of its wing.
pub const PARAGLIDER_LOOKS: [[u32; 2]; 4] = [
    [0xe63946, 0xf6f1e7],
    [0x1d3557, 0xf4a261],
    [0x2a9d8f, 0xe9c46a],
    [0xff7f11, 0x3a86ff],
];

/// A paraglider, facing -Z: its wing, an arc of cells in two colours eleven
/// metres across, a little curved from front to back; its lines down to
/// its pilot, sitting in a harness seven metres below, its legs ahead. The
/// pilot is at the origin.
pub fn paraglider(colors: [u32; 2], k: u32) -> FlatMesh {
    const SPAN: f32 = 11.0;
    const CHORD: f32 = 2.8;
    const DROP: f32 = 7.0;
    const CELLS: usize = 12;
    let mut m = FlatMesh::new();
    let r = SPAN / 2.0 / 62f32.to_radians().sin();
    // A point of the wing: so far across (0 to CELLS), so far back (0 at
    // its leading edge, 1 at its trailing one), on its top or under.
    let point = |i: f32, back: f32, top: bool| {
        let a = (-62.0 + 124.0 * i / CELLS as f32).to_radians();
        let camber = if top {
            0.32 * (std::f32::consts::PI * back.clamp(0.0, 1.0)).sin()
        } else {
            0.0
        };
        let thin = 1.0 - 0.35 * (i / CELLS as f32 * 2.0 - 1.0).abs();
        Vec3::new(
            r * a.sin(),
            DROP + r * (a.cos() - 1.0) + camber * thin,
            -CHORD * 0.35 * thin + CHORD * thin * back,
        )
    };
    for i in 0..CELLS {
        let color = rgb(colors[i % 2]);
        let (i0, i1) = (i as f32, i as f32 + 1.0);
        for (from, to) in [(0.0f32, 0.5f32), (0.5, 1.0)] {
            m.quad_both(
                point(i0, from, true),
                point(i1, from, true),
                point(i1, to, true),
                point(i0, to, true),
                Vec3::Y,
                color,
            );
        }
        m.quad_both(
            point(i0, 0.0, false),
            point(i1, 0.0, false),
            point(i1, 1.0, false),
            point(i0, 1.0, false),
            Vec3::NEG_Y,
            brighten(color, 0.8),
        );
    }
    // Its lines, from under the wing down to the harness's two risers.
    let line = rgb(0x3a3a3a);
    for i in [1.0f32, 3.5, 6.0, 8.5, 11.0] {
        for back in [0.1f32, 0.5] {
            let from = point(i, back, false);
            let riser = Vec3::new(0.25 * from.x.signum(), 1.0, 0.0);
            m.beam(from, riser, 0.012, line);
        }
    }
    // Its pilot, in a harness, legs ahead.
    let (suit, harness) = (
        pick(&[0x2b2d42, 0xd94f3d, 0x2f6fb5, 0x3c6e47], k, 151),
        rgb(0x22252b),
    );
    let mut p = pen(&mut m, Vec3::ZERO, 0.0);
    p.block(
        Vec3::new(0.0, 0.35, 0.1),
        Vec3::new(0.24, 0.22, 0.32),
        harness,
    );
    p.block(
        Vec3::new(0.0, 0.75, 0.05),
        Vec3::new(0.19, 0.28, 0.12),
        suit,
    );
    p.block(
        Vec3::new(0.0, 1.13, 0.02),
        Vec3::new(0.11, 0.12, 0.11),
        pick(&[0xf4f2ec, 0xd94f3d, 0x1f2a36], k, 152),
    );
    p.block(
        Vec3::new(0.0, 0.42, -0.45),
        Vec3::new(0.16, 0.08, 0.32),
        suit,
    );
    m
}

pub fn squirrel() -> FlatMesh {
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
pub fn sheep(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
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
pub fn horse(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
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
pub fn deer(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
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
pub fn rabbit() -> FlatMesh {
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

/// A rabbit's burrow: a dark hole in the grass, the earth dug out of it
/// heaped behind (towards -z, the way a rabbit runs into it).
pub fn burrow() -> FlatMesh {
    let mut m = FlatMesh::new();
    let (hole, earth) = (rgb(0x241b14), rgb(0x7a5b3d));
    let rim: Vec<Vec3> = (0..8)
        .map(|k| {
            let a = k as f32 / 8.0 * std::f32::consts::TAU;
            Vec3::new(a.cos() * 0.13, 0.015, a.sin() * 0.1)
        })
        .collect();
    for k in 0..8 {
        m.tri_facing(
            Vec3::new(0.0, 0.015, 0.0),
            rim[k],
            rim[(k + 1) % 8],
            Vec3::Y,
            hole,
        );
    }
    // The heap: low, wider than the hole, just behind it.
    let heap = Vec3::new(0.0, 0.0, -0.2);
    let ring: Vec<Vec3> = (0..6)
        .map(|k| {
            let a = k as f32 / 6.0 * std::f32::consts::TAU;
            heap + Vec3::new(a.cos() * 0.26, 0.0, a.sin() * 0.16)
        })
        .collect();
    let top = heap + Vec3::Y * 0.11;
    for k in 0..6 {
        m.tri_outward(
            ring[k],
            ring[(k + 1) % 6],
            top,
            heap + Vec3::Y * 0.03,
            earth,
        );
    }
    m
}

/// An airliner, a few thousand metres up, at night: a grey shape whose
/// lights are what shows (red on the left wingtip, green on the right,
/// white at the tail), brighter than a colour goes so that they glow.
pub fn airliner() -> FlatMesh {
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
pub fn strobe() -> FlatMesh {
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
pub fn light_aircraft() -> FlatMesh {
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
pub fn trail(
    from: &[Vec3],
    length: f32,
    wide: f32,
    wider: f32,
    color: u32,
    opacity: f32,
) -> FlatMesh {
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
#[derive(Debug, Clone)]
pub struct Path {
    points: Vec<Vec3>,
    at: Vec<f32>,
    /// A ring: its end is its start, and going along it never turns back.
    closed: bool,
}

impl Path {
    pub fn new(points: Vec<Vec3>) -> Option<Self> {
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

    pub fn length(&self) -> f32 {
        *self.at.last().unwrap_or(&0.0)
    }

    /// A ring: its end is its start, and going along it never turns back.
    pub fn closed(&self) -> bool {
        self.closed
    }

    /// Where the line is `s` metres along, and which way it goes there.
    pub fn sample(&self, s: f32) -> (Vec3, Vec3) {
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

/// A rabbit or a squirrel that waits by the road and crosses it when
/// somebody comes. A rabbit runs into its burrow across the road and
/// goes down it, out again by the road once nobody is near; a squirrel
/// runs to the foot of a tree, climbs it and is lost in its leaves.
pub struct Dasher {
    pub from: Vec3,
    pub to: Vec3,
    /// How far across it is, from 0 to 1; none while it waits.
    pub run: Option<f32>,
    /// Across, it stays there until the rider who sent it has gone.
    pub resting: bool,
    /// How high up the tree at `to` its leaves begin, for a squirrel.
    pub tree: Option<f32>,
    /// How far up the tree it is (down the burrow, below 0).
    pub up: f32,
    /// In the leaves, or down the burrow: seen no more.
    pub gone: bool,
    /// A rabbit, whose burrow is at `to`.
    pub burrow: bool,
    /// How high the ground is on the way across, evenly from `from` to
    /// `to` (the road on its bank, the verges): what it runs over.
    pub over: Option<[f32; ACROSS]>,
}

/// How many heights of the ground a rabbit or a squirrel knows on its way
/// across.
pub const ACROSS: usize = 12;

/// How high the ground is on the way from `from` to `to`, across the road
/// at its point `k`: the road where it is, else the ground.
pub fn across(route: &Route, k: usize, from: Vec2, to: Vec2) -> [f32; ACROSS] {
    let p = route.line[k];
    let (middle, road) = (Vec2::new(p[0], p[1]), p[2]);
    let reach = route.half_width_at(k) + route.shoulder_at(k);
    let heading = heading_at(route, k);
    std::array::from_fn(|n| {
        let at = from.lerp(to, n as f32 / (ACROSS - 1) as f32);
        let ground = route.grid.height(at.x, at.y);
        let off = (at - middle).dot(right_of(heading)).abs();
        if off <= reach {
            ground.max(road)
        } else {
            ground
        }
    })
}

/// The lowest of the ground around `at`, within `reach`: where a hole is
/// dug on a slope, and shows all round.
pub fn lowest_around(route: &Route, at: Vec2, reach: f32) -> f32 {
    [Vec2::ZERO, Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y]
        .iter()
        .map(|d| {
            let p = at + *d * reach;
            route.grid.height(p.x, p.y)
        })
        .fold(f32::MAX, f32::min)
}

/// How fast a squirrel goes up a trunk, metres a second.
const CLIMBS_MPS: f32 = 1.8;
/// How deep a rabbit goes down its burrow before it is seen no more, and
/// how fast.
const BURROW_M: f32 = 0.35;
const DIVES_MPS: f32 = 1.4;
/// How far everybody is when a rabbit comes out of its burrow again.
const COMES_OUT_M: f32 = 60.0;

impl Dasher {
    pub fn new(from: Vec3, to: Vec3) -> Self {
        Self {
            from,
            to,
            run: None,
            resting: false,
            tree: None,
            up: 0.0,
            gone: false,
            burrow: false,
            over: None,
        }
    }

    /// The same, running over the ground `over` says rather than straight
    /// from `from` to `to` ([`across`]).
    pub fn over(self, over: [f32; ACROSS]) -> Self {
        Self {
            over: Some(over),
            ..self
        }
    }

    /// A rabbit, which runs into its burrow at `to`.
    pub fn to_burrow(from: Vec3, to: Vec3) -> Self {
        Self {
            burrow: true,
            ..Self::new(from, to)
        }
    }

    /// A rabbit down its burrow comes out by the road again once the
    /// rider at `rider` is far from both: says whether it did.
    pub fn comes_out(&mut self, rider: Vec3) -> bool {
        let far = rider.distance(self.from) > COMES_OUT_M && rider.distance(self.to) > COMES_OUT_M;
        if !(self.burrow && self.gone && far) {
            return false;
        }
        self.run = None;
        self.up = 0.0;
        self.gone = false;
        self.resting = false;
        true
    }

    /// One that runs to the foot of a tree at `to`, whose leaves begin
    /// `leaves` metres up.
    pub fn to_tree(from: Vec3, to: Vec3, leaves: f32) -> Self {
        Self {
            tree: Some(leaves),
            ..Self::new(from, to)
        }
    }

    /// Going up its tree.
    pub fn climbing(&self) -> bool {
        self.run == Some(1.0) && self.tree.is_some() && !self.gone
    }

    /// Goes on for `dt` seconds with the rider at `rider`: where it is, and
    /// whether it has just come across (to its tree, for a squirrel).
    pub fn step(&mut self, rider: Vec3, dt: f32) -> (Vec3, bool) {
        if self.burrow && self.run == Some(1.0) {
            if !self.gone {
                self.up = (self.up - DIVES_MPS * dt).max(-BURROW_M);
                self.gone = self.up <= -BURROW_M;
            }
            return (self.to + Vec3::Y * self.up, false);
        }
        if let (Some(leaves), Some(1.0)) = (self.tree, self.run) {
            if !self.gone {
                self.up = (self.up + CLIMBS_MPS * dt).min(leaves);
                self.gone = self.up >= leaves;
            }
            return (self.to + Vec3::Y * self.up, false);
        }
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
        let mut at = self.from.lerp(self.to, run) + Vec3::Y * hop;
        if let Some(over) = &self.over {
            let s = run * (ACROSS - 1) as f32;
            let n = (s.floor() as usize).min(ACROSS - 2);
            let t = s - n as f32;
            at.y = over[n] + (over[n + 1] - over[n]) * t + 0.03 + hop;
        }
        if run < 1.0 {
            self.run = Some(run);
            return (at, false);
        }
        if self.tree.is_some() || self.burrow {
            // At the foot of its tree, or at its burrow: up it goes, or
            // down.
            self.run = Some(1.0);
            return (self.to, true);
        }
        // It waits on the other side for the next one, not for this rider.
        (self.from, self.to) = (self.to, self.from);
        if let Some(over) = &mut self.over {
            over.reverse();
        }
        self.run = None;
        self.resting = rider.distance(self.from) < 40.0;
        (self.from, true)
    }
}

/// What crosses the sky: a small aeroplane by day, an airliner at night,
/// when its lights are what is seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Craft {
    Light,
    Airliner,
}

impl Craft {
    pub const ALL: [Self; 2] = [Self::Light, Self::Airliner];

    /// The one that flies at this darkness (`Daylight::night`).
    pub fn at(night: f32) -> Self {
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
    pub fn flight(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Light => (800.0, 2000.0, 60.0, 3.5),
            Self::Airliner => (3200.0, 6000.0, 150.0, 1.8),
        }
    }
}

/// How far a walker's arms reach from its middle, metres.
pub const WALKER_HALF_M: f32 = 0.3;
/// Half the width of the widest vehicle with its wheels, and half the
/// length of the longest (`Vehicle::half`).
pub const CAR_HALF_M: Vec2 = Vec2::new(0.94, 2.43);
/// How far a vehicle's wheels stand out of its body, metres.
const WHEELS_OUT_M: f32 = 0.02;
/// Where a dog trots, from its walker: straight ahead, on the walker's own
/// line. A walker turns about at each end of its line: a dog at its side
/// would be on the road one way, among the parked cars the other.
pub const DOG_AHEAD: Vec3 = Vec3::new(0.0, 0.0, -1.15);
// Each fits the strip it is given beside a road.
const _: () = assert!(
    2.0 * WALKER_HALF_M <= Beside::WALK_M
        && 2.0 * CAR_HALF_M.x <= Beside::PARK_M
        && DOG_AHEAD.x == 0.0
);

/// The points of the road, by the square of ground they are in: to tell
/// what is close to the road, and where along it.
pub struct Roadside {
    squares: HashMap<(i32, i32), Vec<u32>>,
    pub(crate) points: Vec<Vec2>,
}

/// The side of those squares, metres.
pub const SQUARE_M: f32 = 32.0;

impl Roadside {
    pub fn of(route: &Route) -> Self {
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
    pub fn nearest(&self, p: Vec2) -> Option<(usize, f32)> {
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
    pub fn within(&self, p: Vec2, metres: f32) -> bool {
        self.nearest(p).is_some_and(|(_, d)| d < metres)
    }
}

/// The buildings, by the square of ground their middle is in: to keep
/// what is placed out of their walls.
pub struct Built<'a> {
    squares: HashMap<(i32, i32), Vec<&'a Building>>,
}

impl<'a> Built<'a> {
    pub(crate) fn of(route: &'a Route) -> Self {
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
pub fn touches(outline: &[[f32; 2]], p: Vec2, metres: f32) -> bool {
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
pub fn heading_at(route: &Route, k: usize) -> Vec2 {
    let last = route.line.len() - 1;
    let (a, b) = (
        route.line[k.saturating_sub(1)],
        route.line[(k + 1).min(last)],
    );
    Vec2::new(b[0] - a[0], b[1] - a[1]).normalize_or(Vec2::X)
}

/// To the right of a heading, on the ground.
/// How steep the road is at one of its points, metres a metre along it.
pub fn grade_at(route: &Route, k: usize) -> f32 {
    let last = route.line.len() - 1;
    let (a, b) = (
        route.line[k.saturating_sub(1)],
        route.line[(k + 1).min(last)],
    );
    let run = Vec2::new(b[0] - a[0], b[1] - a[1]).length();
    if run < 1e-3 { 0.0 } else { (b[2] - a[2]) / run }
}

pub fn right_of(heading: Vec2) -> Vec2 {
    Vec2::new(-heading.y, heading.x)
}

/// What covers the ground at a point, for what lives there: nothing by a
/// railway, where no field nor animal is.
pub fn cover_at(route: &Route, p: Vec2) -> Option<Cover> {
    if route.by_a_railway(p.x, p.y) {
        return None;
    }
    route.grid.cover_at(p.x, p.y)
}

pub fn on_ground(route: &Route, p: Vec2) -> Vec3 {
    Vec3::new(p.x, route.grid.height(p.x, p.y), p.y)
}

/// The angle a model is turned by to face along a heading on the ground.
pub fn facing(heading: Vec2) -> f32 {
    (-heading.x).atan2(-heading.y)
}

/// The houses that stand by the road: for each, the point of the road it
/// is at, and on which side (1 on the right).
pub fn houses_by_the_road(route: &Route, roadside: &Roadside) -> Vec<(usize, f32)> {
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

/// How far from a stud farm or a riding centre the herds are horses,
/// metres.
const STABLES_M: f32 = 600.0;

/// What a herd in the meadow at `centre` is, as a die: cows mostly (below
/// 0.55), a flock of sheep (below 0.85), or a few horses; horses only
/// around a stud farm or a riding centre.
fn herd_of(route: &Route, centre: Vec2, seed: u32) -> f32 {
    let stables = route.pois.iter().any(|poi| {
        poi.kind == PoiKind::Stables && Vec2::new(poi.x, poi.z).distance(centre) < STABLES_M
    });
    if stables {
        0.85 + dice(seed, 58) * 0.15
    } else {
        dice(seed, 58)
    }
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
            let kind = herd_of(route, centre, seed);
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
        vehicles::draw(
            &mut m,
            at,
            parked_car.turn,
            parked_car.vehicle,
            parked_car.seed,
            true,
            false,
        );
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
/// away from houses, not at the mouth of a side road, on no other way, not
/// in water, and not on a bridge.
pub fn by_the_road(
    route: &Route,
    line: &Line,
    ways: &Ways,
    built: &Built,
    k: usize,
    side: f32,
    p: Vec2,
) -> bool {
    let beside = route.beside(k);
    !route.on_bridge(k)
        && !route.in_tunnel(k)
        && line
            .off(p.x, p.y)
            .is_none_or(|(d, ..)| d >= beside.walk.1 + 0.2)
        && !(k.saturating_sub(3)..=k + 3).any(|at| route.in_mouth(at, side))
        && !built.within(p, 12.0)
        && !ways.within(p.x, p.y, |way| Some(way.width / 2.0 + 0.6))
        && cover_at(route, p) != Some(Cover::Water)
}

/// The posts at the edges of the country roads, every fifty metres on
/// either side: beyond where people walk, on asphalt that is not a
/// street. How many.
pub fn edge_posts(route: &Route, roadside: &Roadside, built: &Built, m: &mut FlatMesh) -> usize {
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
pub fn fences(
    route: &Route,
    roadside: &Roadside,
    built: &Built,
    m: &mut FlatMesh,
) -> (f32, Option<usize>) {
    let (line, ways) = (Line::of(route), Ways::of(route));
    // Where a real fence runs, none of the game's own.
    let real = crate::wall::fences_near(route);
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
                let may = !route.street_at(k)
                    && by_the_road(route, &line, &ways, built, k, side, at)
                    && !crate::wall::fenced(route, &real, at, 6.0);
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
pub fn fence_runs(spots: &[Option<(Vec3, bool)>]) -> Vec<Vec<Vec3>> {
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
pub fn roe_deer(route: &Route, roadside: &Roadside, built: &Built, m: &mut FlatMesh) -> usize {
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
pub fn hay(route: &Route, roadside: &Roadside, built: &Built, m: &mut FlatMesh) -> usize {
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

/// A car parked beside the road, or a two-wheeler.
pub struct Parked {
    at: Vec2,
    y: f32,
    /// The way it points.
    nose: Vec2,
    /// How it sits: turned to its nose, leaning as the ground does.
    turn: Quat,
    seed: u32,
    vehicle: Vehicle,
    /// The point of the road it is parked at.
    k: usize,
}

impl Parked {
    /// How far a point of the ground is from the car: 0 under it.
    #[cfg(test)]
    fn distance(&self, p: Vec2) -> f32 {
        let half = self.half();
        let from = p - self.at;
        let across = from.dot(right_of(self.nose)).abs() - half.x;
        let along = from.dot(self.nose).abs() - half.y;
        Vec2::new(across.max(0.0), along.max(0.0)).length()
    }

    /// Half its width with its wheels, and half its length.
    fn half(&self) -> Vec2 {
        self.vehicle.half() + Vec2::new(WHEELS_OUT_M, 0.0)
    }

    /// Its four corners and the middles of its sides.
    fn outline(&self) -> [Vec2; 8] {
        let half = self.half();
        let (right, ahead) = (right_of(self.nose) * half.x, self.nose * half.y);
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

/// How far the ground under a parked car may be from where it stands,
/// metres: further, and it would hang over the void or sink into a bank.
const PARKED_OVER_M: f32 = 0.35;

/// The cars parked beside the road, in front of some of the houses: on
/// the strip that is theirs, beyond the one people walk on, where the
/// ground is about level with them.
pub fn parked_cars(route: &Route, roadside: &Roadside, built: &Built) -> Vec<Parked> {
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
        // A car mostly, now and then a motorbike or a scooter.
        let vehicle = Vehicle::of(seed ^ 0x9a1e);
        let half = vehicle.half() + Vec2::new(WHEELS_OUT_M, 0.0);
        let nose = if dice(seed, 62) < 0.5 {
            heading
        } else {
            -heading
        };
        // Level with the road, on the ground or just over a ditch; up the
        // road's slope as the road is, and leaning as the verge does
        // across (a little at most: wheels on a kerb, not in a ditch).
        let ground = |p: Vec2| route.grid.height(p.x, p.y).max(route.line[k][2] - 0.25);
        let y = ground(at);
        let rise = grade_at(route, k) * nose.dot(heading);
        let across = right_of(nose) * half.x;
        let lean =
            ((ground(at + across) - ground(at - across)) / (2.0 * half.x)).clamp(-0.08, 0.08);
        let car = Parked {
            at,
            y,
            nose,
            turn: sitting(nose, rise.clamp(-0.3, 0.3), lean),
            seed,
            vehicle,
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
        // None of it on another road's asphalt, its shoulder or its
        // pavement: a car whose middle was off a street once stood half
        // on its bank.
        let on_a_way = outline.iter().chain([&at]).any(|p| {
            ways.within(p.x, p.y, |way| {
                let beyond = if way.street {
                    rustine_world::KERB_M + crate::route::WAY_PAVEMENT_M
                } else {
                    crate::route::WAY_SHOULDER_M
                };
                Some(way.width / 2.0 + beyond + 0.2)
            })
        });
        // Nor in a car park, whose bays it would stand across.
        let in_a_car_park = route.car_parks.iter().any(|ring| {
            let ring: Vec<Vec2> = ring.iter().map(|p| Vec2::from(*p)).collect();
            outline.iter().any(|p| crate::cemetery::inside(&ring, *p))
        });
        let in_a_tree = trees
            .around(at.x, at.y)
            .any(|(tree, keep)| tree.distance(at) < keep);
        // Nor where the ground under it falls away, or rises into it: on
        // a steep verge nobody parks.
        let off_the_ground = outline.iter().any(|p| {
            let under = route.grid.height(p.x, p.y);
            y - under > PARKED_OVER_M || under - y > PARKED_OVER_M
        });
        if !on_its_strip
            || in_a_wall
            || on_a_way
            || in_a_car_park
            || in_a_tree
            || off_the_ground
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
pub fn verge(route: &Route, built: &Built, from: usize, to: usize, side: f32) -> Option<Path> {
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
pub fn strolls(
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
/// `clear` allows, every few metres of it on the path as it is drawn. A
/// path that crosses a road is two walks, and nobody is led across.
pub fn ramble(route: &Route, way: &Way, clear: &dyn Fn(Vec2) -> bool) -> Option<Path> {
    let line = crate::route::way_line(route, way);
    let longest = line
        .split(|p| !clear(Vec2::new(p.x, p.z)))
        .max_by_key(|stretch| stretch.len())?;
    let points = longest.iter().map(|p| *p + Vec3::Y * 0.07).collect();
    Path::new(points).filter(|path| path.length() > 60.0)
}

/// Where a walker of the paths has no business: on the road and on what
/// lies beside it, and on the roads cars drive on.
pub fn off_the_roads<'a>(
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
pub fn rambles(route: &Route, roadside: &Roadside) -> Vec<(u32, Path)> {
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
        // Walks along the water are taken more.
        let by_water = way.points.iter().step_by(3).any(|p| {
            (0..8).any(|n| {
                let a = n as f32 / 8.0 * std::f32::consts::TAU;
                cover_at(route, Vec2::from(*p) + Vec2::new(a.cos(), a.sin()) * 20.0)
                    == Some(Cover::Water)
            })
        });
        if !near || dice(seed, 73) > if by_water { 0.85 } else { 0.3 } {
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
pub fn rides(route: &Route, roadside: &Roadside) -> Vec<(u32, Path)> {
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
pub fn rider_colors(k: u32) -> crate::rider::Colors {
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
        bottle: pick(&[0xf4f2ec, 0x2f6fb5, 0xd94f3d, 0x1f2a36, 0x80b918], 135),
        gloves: pick(&[0x1c1d21, 0xf4f2ec, 0x2f6fb5], 136),
        socks: pick(&[0xf4f2ec, 0x1c1d21], 137),
        shoes: pick(&[0xf4f2ec, 0x1c1d21, 0x2f6fb5], 138),
        jersey2: pick(&[0xf4f2ec, 0x1f2a36, 0xf2c14e], 139),
        pattern: rustine_net::appearance::Pattern::ALL[(dice(k, 140) * 5.0) as usize % 5],
        discs: dice(k, 141) < 0.7,
    }
}

/// What moves around a route, and where: placed from what the route says
/// of its land, the same at every ride. What draws the game gives each
/// its meshes and moves it.
#[derive(Debug, Clone)]
pub enum Mover {
    /// Someone out for a walk, up and down a path, from a number of theirs;
    /// `afield`, out in the country (with a torch at night).
    Walker { seed: u32, path: Path, afield: bool },
    /// A cyclist on a track, or on the route's greenway: how far along it
    /// starts, metres, how fast it rides, m/s, negative the other way, how
    /// far to its right of the line it keeps, how large it is (a child's
    /// smaller), and whether it pulls over onto the shoulder for the rider
    /// who comes up behind it, keeping `aside` to its right then.
    Cyclist {
        seed: u32,
        path: Path,
        s: f32,
        speed: f32,
        right: f32,
        scale: f32,
        aside: Option<f32>,
    },
    /// The `n`th tractor at work, up and down its field.
    Tractor {
        n: usize,
        path: Path,
        s: f32,
        speed: f32,
    },
    /// A flight of birds turning around a place in the sky: white ones by
    /// the water.
    Birds {
        centre: Vec3,
        white: bool,
        seed: u32,
    },
    /// A bird of prey, turning slowly high over the fields.
    Raptor { centre: Vec3, seed: u32 },
    /// A paraglider turning in a thermal over a mountainside, by day in
    /// fair weather ([`paraglider`], `motion::paraglider`).
    Paraglider { centre: Vec3, seed: u32 },
    /// A rabbit in the open, waiting at `from` to cross the road to its
    /// burrow at `to` ([`Dasher`]), facing it (radians), over the ground
    /// `over` says ([`across`]).
    Rabbit {
        from: Vec3,
        to: Vec3,
        facing: f32,
        over: [f32; ACROSS],
    },
    /// A squirrel by the woods, which runs across to the foot of the tree
    /// at `to` and climbs it, up to where its leaves begin (`leaves`
    /// metres up).
    Squirrel {
        from: Vec3,
        to: Vec3,
        facing: f32,
        leaves: f32,
        over: [f32; ACROSS],
    },
    /// Eyes in a wood by the road, shining now and then from dusk to dawn
    /// ([`Watcher`]): between them, at `at`.
    Eyes {
        at: Vec3,
        watcher: Watcher,
        seed: u32,
    },
    /// Life on and by the water (`lake.rs`).
    Lake(Lake),
    /// A name on a board over a shop front (`poi.rs`).
    Lettering(Lettering),
    /// The people at a terrace's tables, by day in fair weather.
    Terrace(Still),
}

impl Mover {
    /// Whether it is out in that season: what a lake has in summer only,
    /// or but in winter ([`Lake::in_season`]); the rest always.
    pub fn in_season(&self, season: Season) -> bool {
        match self {
            Self::Lake(lake) => lake.in_season(season),
            Self::Terrace(_) => season != Season::Winter,
            _ => true,
        }
    }
}

/// What looks at the road from the woods, at night: its eyes catch the
/// light, a pair of dots that shine a few seconds and are gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watcher {
    /// On a branch, a few metres up: wide amber eyes.
    Owl,
    /// Low on the ground: yellow-green.
    Fox,
    /// A little higher, set wider: reddish.
    Boar,
    /// At a man's waist: green-white.
    Deer,
}

impl Watcher {
    pub const ALL: [Self; 4] = [Self::Owl, Self::Fox, Self::Boar, Self::Deer];

    /// How high its eyes are, metres, give or take (`dice` 0 to 1).
    pub fn height(self, dice: f32) -> f32 {
        match self {
            Self::Owl => 3.0 + 3.0 * dice,
            Self::Fox => 0.32,
            Self::Boar => 0.55,
            Self::Deer => 1.15,
        }
    }

    /// How far apart its eyes are, and how large each is drawn, metres:
    /// larger than life, for two dots to show from the road.
    pub fn eyes(self) -> (f32, f32) {
        match self {
            Self::Owl => (0.16, 0.05),
            Self::Fox => (0.12, 0.035),
            Self::Boar => (0.18, 0.035),
            Self::Deer => (0.2, 0.045),
        }
    }

    /// The colour the light they catch shines in: brighter than a colour
    /// goes, so that it glows.
    pub fn shine(self) -> [f32; 3] {
        match self {
            Self::Owl => [9.0, 6.0, 1.5],
            Self::Fox => [7.0, 8.0, 2.5],
            Self::Boar => [8.0, 2.6, 1.2],
            Self::Deer => [5.0, 8.0, 6.0],
        }
    }
}

/// How dark it is when eyes start to shine (`Daylight::night`): from dusk
/// to dawn.
pub const EYES_FROM_NIGHT: f32 = 0.3;
/// From how far to how far from the rider they shine, metres.
pub const EYES_SEEN_M: (f32, f32) = (12.0, 80.0);

/// Whether a pair of eyes shines at `t` (seconds), the rider `away`
/// metres from it, with the night at `night`: now and then, a few seconds
/// at a time, with a blink; not by day, not too close (it has fled), not
/// too far.
pub fn eyes_shine(seed: u32, t: f32, away: f32, night: f32) -> bool {
    if night < EYES_FROM_NIGHT || !(EYES_SEEN_M.0..EYES_SEEN_M.1).contains(&away) {
        return false;
    }
    let period = 18.0 + 30.0 * dice(seed, 151);
    let open = 3.0 + 3.0 * dice(seed, 152);
    let at = (t + dice(seed, 153) * period).rem_euclid(period);
    let blink = open * (0.35 + 0.3 * dice(seed, 154));
    at < open && !(blink..blink + 0.15).contains(&at)
}

/// An eye: a small bright stone, as large as one unit.
pub fn eye() -> FlatMesh {
    let mut m = FlatMesh::new();
    m.icosahedron(
        Vec3::ZERO,
        Vec3::ONE,
        [1.0, 1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0],
    );
    m
}

/// How high up a tree its leaves begin, give or take: as `route::trees`
/// draws it. What climbs it is lost there.
fn leaves_from(&Tree(_, _, height, kind): &Tree) -> f32 {
    let from = match kind {
        Tree::CONIFER => 0.3 * height,
        Tree::PINE => 0.7 * height,
        Tree::OLIVE => 0.45 * height,
        Tree::ORCHARD => height - 2.2,
        _ => height - 1.3 * (height * 0.3).clamp(2.0, 6.5),
    };
    from.max(1.5)
}

/// Everything that moves around a route, in the order it is brought in.
pub fn movers(route: &Route) -> Vec<Mover> {
    movers_saying(route, &mut |_| {})
}

/// The same, saying what it places as it goes (the loading screen's
/// steps).
pub fn movers_saying(route: &Route, said: &mut dyn FnMut(Step)) -> Vec<Mover> {
    said(Step::Walkers);
    let started = std::time::Instant::now();
    let roadside = Roadside::of(route);
    let built = Built::of(route);
    let step = route.step().max(0.5);
    let mut out = Vec::new();
    let (mut walkers, mut tractors, mut flights, mut squirrels) = (0, 0, 0, 0);
    let (mut raptors, mut rabbits, mut eyes) = (0, 0, 0);
    // Where the first of each kind is, kilometres along: to go and look.
    let km = |k: usize| k as f32 * step / 1000.0;
    let (mut first_stroll, mut first_tractor, mut first_squirrel) = (None, None, None);
    let (mut first_rabbit, mut first_eyes, mut first_ramble) = (None, None, None);

    // People on the paths and the tracks.
    let line = Line::of(route);
    for (seed, path) in rambles(route, &roadside) {
        let (start, _) = path.sample(0.0);
        if let Some((_, k, _)) = line.off(start.x, start.z) {
            first_ramble = Some(first_ramble.map_or(km(k), |first: f32| first.min(km(k))));
        }
        out.push(Mover::Walker {
            seed,
            path,
            afield: true,
        });
        walkers += 1;
    }

    // Riders on the tracks and paths nobody walks.
    let mut cyclists = 0;
    for (seed, path) in rides(route, &roadside) {
        let speed = 4.5 + 2.5 * dice(seed, 121);
        out.push(Mover::Cyclist {
            seed,
            s: dice(seed, 122) * path.length(),
            path,
            speed: if dice(seed, 123) < 0.5 { speed } else { -speed },
            right: 0.5,
            scale: 1.0,
            aside: None,
        });
        cyclists += 1;
    }
    let met = greenway_cyclists(route);
    let greenway_riders = met.len();
    out.extend(met);

    // And on the verge where there are houses: a village.
    for (k, seed, path) in strolls(route, &roadside, &built, 34 - walkers) {
        out.push(Mover::Walker {
            seed,
            path,
            afield: false,
        });
        walkers += 1;
        first_stroll.get_or_insert(km(k));
    }

    // The trees a squirrel may climb: not a hedge.
    said(Step::Animals);
    let mut climbable: Near<(Vec2, f32)> = Near::new();
    for tree in route.trees.iter().filter(|tree| tree.3 != Tree::HEDGE) {
        climbable.add(
            tree.0,
            tree.1,
            (Vec2::new(tree.0, tree.1), leaves_from(tree)),
        );
    }

    let every = (40.0 / step).ceil() as usize;
    for k in (0..route.line.len()).step_by(every) {
        let seed = k as u32;
        let here = roadside.points[k];
        let heading = heading_at(route, k);
        let side = if dice(seed, 81) < 0.5 { 1.0 } else { -1.0 };
        let out_ = right_of(heading) * side;

        // A tractor at work, up and down a field.
        let field = here + out_ * (35.0 + dice(seed, 82) * 110.0);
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
                out.push(Mover::Tractor {
                    n: tractors,
                    s: dice(seed, 84) * path.length(),
                    path,
                    speed: 2.2,
                });
                tractors += 1;
                first_tractor.get_or_insert(km(k));
            }
        }

        // Birds over the country: white ones by the water.
        if flights < 26 && dice(seed, 85) < 0.14 {
            let over = here + out_ * (20.0 + dice(seed, 86) * 90.0);
            let by_water = (-2..=2)
                .any(|n| cover_at(route, over + out_ * (n as f32 * 60.0)) == Some(Cover::Water));
            let white = by_water || route.climate.south() && dice(seed, 87) < 0.5;
            let centre = on_ground(route, over) + Vec3::Y * (22.0 + dice(seed, 88) * 25.0);
            out.push(Mover::Birds {
                centre,
                white,
                seed,
            });
            flights += 1;
        }

        // A bird of prey, turning slowly high over the fields.
        let field = here + out_ * (40.0 + dice(seed, 124) * 120.0);
        if raptors < 8
            && dice(seed, 125) < 0.05
            && matches!(cover_at(route, field), Some(Cover::Crop | Cover::Meadow))
        {
            let centre = on_ground(route, field) + Vec3::Y * (55.0 + dice(seed, 126) * 40.0);
            out.push(Mover::Raptor { centre, seed });
            raptors += 1;
        }

        // A rabbit in the open by the road, which bolts across it into its
        // burrow, a few steps further.
        let reach = route.half_width_at(k) + 3.0;
        let (from, to) = (here + out_ * reach, here - out_ * (reach + 2.5));
        let open = |p: Vec2| matches!(cover_at(route, p), Some(Cover::Meadow | Cover::Grass));
        if rabbits < 20
            && dice(seed, 127) < 0.12
            && open(from + out_ * 3.0)
            && open(to - out_ * 3.0)
            && !built.within(from, 20.0)
        {
            // On the ground, the burrow dug into it: on a slope, as low
            // as its lowest side.
            let over = across(route, k, from, to);
            out.push(Mover::Rabbit {
                from: Vec3::new(from.x, over[0] + 0.03, from.y),
                to: Vec3::new(to.x, lowest_around(route, to, 0.3), to.y),
                facing: facing(-out_),
                over,
            });
            rabbits += 1;
            first_rabbit.get_or_insert(km(k));
        }

        // Eyes in the wood by the road, for the night.
        let into = here + out_ * (route.half_width_at(k) + 9.0 + dice(seed, 155) * 22.0);
        let wooded = |p: Vec2| cover_at(route, p) == Some(Cover::Forest);
        if eyes < 40 && dice(seed, 156) < 0.3 && wooded(into) && !built.within(into, 15.0) {
            let pick = dice(seed, 157);
            let watcher = match pick {
                p if p < 0.3 => Watcher::Owl,
                p if p < 0.65 => Watcher::Fox,
                p if p < 0.85 => Watcher::Boar,
                _ => Watcher::Deer,
            };
            let at = on_ground(route, into) + Vec3::Y * watcher.height(dice(seed, 158));
            out.push(Mover::Eyes { at, watcher, seed });
            eyes += 1;
            first_eyes.get_or_insert(km(k));
        }

        // A squirrel where the road goes through the woods or along their
        // edge: it waits on one side, and will cross to a tree that stands
        // a few metres from the other, to climb it.
        let reach = route.half_width_at(k) + 2.5;
        let from = here + out_ * reach;
        let tree = (squirrels < 24 && dice(seed, 89) < 0.35)
            .then(|| {
                climbable
                    .around(here.x, here.y)
                    .filter(|(at, _)| {
                        let off = *at - here;
                        let across = -off.dot(out_);
                        (reach + 0.8..reach + 9.0).contains(&across) && off.dot(heading).abs() < 5.0
                    })
                    .min_by(|a, b| a.0.distance(here).total_cmp(&b.0.distance(here)))
            })
            .flatten();
        if let Some((trunk, leaves)) = tree {
            let wooded = |p: Vec2| cover_at(route, p) == Some(Cover::Forest);
            if wooded(trunk) || wooded(from + out_ * 4.0) {
                // At the foot of the trunk, on the side it comes from.
                let foot = trunk - (trunk - from).normalize_or(-out_) * 0.35;
                let over = across(route, k, from, foot);
                out.push(Mover::Squirrel {
                    from: Vec3::new(from.x, over[0] + 0.03, from.y),
                    to: Vec3::new(foot.x, over[ACROSS - 1] + 0.03, foot.y),
                    facing: facing(foot - from),
                    leaves,
                    over,
                });
                squirrels += 1;
                first_squirrel.get_or_insert(km(k));
            }
        }
    }
    // On and by the water.
    said(Step::Water);
    let lakes = lake::life(route);
    let (afloat, beaches) = (
        lakes
            .iter()
            .filter(|l| matches!(l, Lake::Afloat { .. }))
            .count(),
        lakes
            .iter()
            .filter(|l| matches!(l, Lake::Beach { .. }))
            .count(),
    );
    let moored = lakes
        .iter()
        .filter(|l| matches!(l, Lake::Moored(_)))
        .count();
    let anglers = lakes
        .iter()
        .filter(|l| matches!(l, Lake::Angler(_)))
        .count();
    for life in &lakes {
        let (what, at) = match life {
            Lake::Afloat { what, path, .. } => (format!("{what:?}"), path.sample(0.0).0),
            Lake::Fish { at, .. } => ("a fish".into(), *at),
            Lake::Fire { at, .. } => ("a fire".into(), *at),
            Lake::Beach { swimmers, .. } => (
                "swimmers".into(),
                swimmers.first().map_or(Vec3::ZERO, |s| s.0),
            ),
            Lake::Angler(_) | Lake::Moored(_) | Lake::Anchored(_) => continue,
        };
        if let Some((k, d)) = roadside.nearest(Vec2::new(at.x, at.z)) {
            debug!("by the water: {what} {d:.0} m from km {:.2}", km(k));
        }
    }
    out.extend(lakes.into_iter().map(Mover::Lake));
    let gliders = paragliders(route);
    info!("life on {}: {} paragliders", route.name, gliders.len());
    out.extend(gliders);
    // The points of interest: the names over the shop fronts, and the
    // people on the terraces.
    said(Step::Terraces);
    let placed = poi::place(route);
    info!(
        "points of interest on {}: {} standing, {} shop fronts ({} names), {} terraces with people",
        route.name,
        placed.counts[0],
        placed.counts[1],
        placed.letterings.len(),
        placed.counts[2]
    );
    out.extend(placed.letterings.into_iter().map(Mover::Lettering));
    out.extend(placed.terraces.into_iter().map(Mover::Terrace));
    info!(
        "life on {}: {afloat} afloat, {moored} barges moored, {anglers} anglers and {beaches} \
         beaches by the water",
        route.name
    );
    info!(
        "life on {}: {walkers} walkers (on the paths from km {first_ramble:.1?}, in a village \
         from km {first_stroll:.1?}), \
         {tractors} tractors (km {first_tractor:.1?}), {flights} flights of birds, {squirrels} \
         squirrels (km {first_squirrel:.1?}), {cyclists} cyclists ({greenway_riders} on the \
         route's greenways), {raptors} birds of prey, \
         {rabbits} rabbits (km {first_rabbit:.1?}), {eyes} pairs of eyes in the woods (km \
         {first_eyes:.1?}), placed in {} ms",
        route.name,
        started.elapsed().as_millis()
    );
    out
}

/// The cyclists a rider meets on the route's greenways and overtakes:
/// one every 350 m or so, more than half of them coming the other way,
/// a family now and then (a grown-up and a child or two behind, smaller).
/// Those going the rider's way ride slower than most riders, and pull over
/// onto the shoulder when one comes up behind them; all keep to their
/// right. Twelve on a greenway at most, forty on a route.
pub fn greenway_cyclists(route: &Route) -> Vec<Mover> {
    let count = route.line.len();
    let mut out = Vec::new();
    for (g, greenway) in route.greenways.iter().enumerate() {
        let at: Vec<usize> = greenway.points(count).collect();
        let points: Vec<Vec3> = at
            .iter()
            .map(|&k| Vec3::new(route.line[k][0], route.line[k][2], route.line[k][1]))
            .collect();
        let Some(path) = Path::new(points) else {
            continue;
        };
        let length = path.length();
        if length < 300.0 {
            continue;
        }
        let half = route.half_width_at(at[at.len() / 2]);
        let (right, aside) = ((half - 0.55).max(0.35), half + 0.45);
        for n in 0..((length / 350.0).ceil() as usize).min(12) {
            if out.len() >= 40 {
                break;
            }
            let seed = (g as u32).wrapping_mul(4099) ^ (n as u32).wrapping_mul(7177) ^ 0x6e3e;
            let s = dice(seed, 181) * length;
            let ours = dice(seed, 182) < 0.45;
            let speed = if ours {
                3.6 + 1.6 * dice(seed, 183)
            } else {
                -(4.5 + 2.5 * dice(seed, 183))
            };
            // A family: a grown-up, then a child or two behind, slower.
            let family = dice(seed, 184) < 0.2;
            let (riders, speed) = if family {
                (2 + usize::from(dice(seed, 185) < 0.5), speed * 0.75)
            } else {
                (1, speed)
            };
            for r in 0..riders {
                let behind = r as f32 * 3.5 * speed.signum();
                out.push(Mover::Cyclist {
                    seed: seed ^ (r as u32) << 9,
                    path: path.clone(),
                    s: (s - behind).clamp(0.0, length),
                    speed,
                    right,
                    scale: if r == 0 { 1.0 } else { 0.72 },
                    aside: ours.then_some(aside),
                });
            }
        }
    }
    out
}

/// Where the route runs in the mountains: paragliders turning in thermals
/// over the slopes above it, 150 m or more above the road, a few hundred
/// metres to a kilometre and a half from it; four at most, two kilometres
/// apart along the road at least. The same at every ride.
pub fn paragliders(route: &Route) -> Vec<Mover> {
    let step = route.step().max(0.5);
    let every = (400.0 / step).round().max(1.0) as usize;
    let mut out = Vec::new();
    let mut last: Option<usize> = None;
    for k in (0..route.line.len()).step_by(every) {
        let seed = k as u32 ^ 0x9a7a;
        if out.len() >= 4 || last.is_some_and(|l| (k - l) as f32 * step < 2000.0) {
            continue;
        }
        let side = if dice(seed, 161) < 0.5 { 1.0 } else { -1.0 };
        let away = 300.0 + dice(seed, 162) * 1200.0;
        let p = Vec2::new(route.line[k][0], route.line[k][1])
            + right_of(heading_at(route, k)) * side * away;
        if route.grid.cell_at(p.x, p.y).is_none() {
            continue;
        }
        let ground = route.grid.height(p.x, p.y);
        if ground - route.line[k][2] < 150.0 || dice(seed, 163) > 0.6 {
            continue;
        }
        let centre = Vec3::new(p.x, ground + 120.0 + dice(seed, 164) * 180.0, p.y);
        out.push(Mover::Paraglider { centre, seed });
        last = Some(k);
    }
    out
}

/// How far out of the track's inner edge people walk around it.
pub const PROMENADE_M: f32 = 17.0;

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

/// How long the sky stays empty after a crossing, seconds.
pub const EMPTY_S: f32 = 70.0;

/// The height over the camera at which something `ahead` metres in front
/// of it shows in the sky of the picture, metres, for a camera that looks
/// up by `pitch` (radians, negative looking down) and sees `half_fov`
/// above its middle. A camera that follows a rider looks down at the road
/// and shows only a few degrees of sky, the top of which the figures of
/// the ride cover: an airliner where airliners fly would never be seen. A
/// third of the way up that sky, and never on the ground nor overhead.
pub fn in_the_sky(pitch: f32, half_fov: f32, ahead: f32) -> f32 {
    let top = pitch + half_fov;
    let elevation = (0.35 * top).clamp(0.03, 0.45);
    ahead * elevation.tan()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_a_greenway_cyclists_come_and_go_and_pull_over() {
        let mut route = crate::route::tests::village();
        assert!(greenway_cyclists(&route).is_empty(), "no greenway, nobody");
        let last = route.line.len() - 1;
        route.greenways = vec![rustine_world::Greenway { from: 0, to: last }];
        let met = greenway_cyclists(&route);
        assert!(met.len() >= 2, "{}", met.len());
        for mover in &met {
            let Mover::Cyclist {
                speed,
                right,
                aside,
                scale,
                ..
            } = mover
            else {
                panic!("{mover:?}");
            };
            // Keeping to their right, on the road; those going the rider's
            // way slower than a rider, and pulling over for one.
            assert!(*right > 0.0 && *right < route.half_width_at(last / 2));
            assert_eq!(aside.is_some(), *speed > 0.0);
            if *speed > 0.0 {
                assert!(*speed < 5.3 && aside.unwrap() > route.half_width_at(last / 2));
            }
            assert!(*scale == 1.0 || *scale < 0.8);
        }
    }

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
    fn a_squirrel_runs_to_its_tree_climbs_it_and_is_gone() {
        let (near, foot) = (Vec3::ZERO, Vec3::new(0.0, 0.0, 9.0));
        let mut squirrel = Dasher::to_tree(near, foot, 4.0);
        let rider = Vec3::new(20.0, 0.0, 0.0);
        let mut seen = Vec::new();
        for _ in 0..300 {
            seen.push(squirrel.step(rider, 1.0 / 30.0).0);
            if squirrel.gone {
                break;
            }
        }
        assert!(squirrel.gone, "it got to the leaves");
        let at_foot = seen.iter().position(|at| *at == foot).unwrap();
        assert!(at_foot > 10, "it ran across");
        // Then straight up the trunk, to where the leaves begin.
        for pair in seen[at_foot..].windows(2) {
            assert!(pair[1].y >= pair[0].y && pair[1].x == foot.x && pair[1].z == foot.z);
        }
        assert_eq!(seen.last().map(|at| at.y), Some(4.0));
        // And it does not come down for the next rider.
        for _ in 0..100 {
            assert!(squirrel.step(Vec3::new(20.0, 0.0, 9.0), 0.1).0.y == 4.0);
        }
    }

    #[test]
    fn squirrels_are_by_the_woods_and_each_has_its_tree() {
        let route = village();
        let trunks: Vec<Vec2> = route
            .trees
            .iter()
            .filter(|tree| tree.3 != Tree::HEDGE)
            .map(|tree| Vec2::new(tree.0, tree.1))
            .collect();
        for mover in movers(&route) {
            if let Mover::Squirrel { to, leaves, .. } = mover {
                let foot = Vec2::new(to.x, to.z);
                let trunk = trunks
                    .iter()
                    .min_by(|a, b| a.distance(foot).total_cmp(&b.distance(foot)))
                    .unwrap();
                assert!(
                    trunk.distance(foot) < 0.4,
                    "a squirrel at {foot} has no tree"
                );
                assert!(leaves >= 1.5);
            }
        }
    }

    #[test]
    fn eyes_shine_now_and_then_from_dusk_to_dawn() {
        // At night, at a good distance: some of the time, not all of it.
        let shining = (0..2000)
            .filter(|k| eyes_shine(7, *k as f32 * 0.05, 40.0, 1.0))
            .count();
        assert!((40..1000).contains(&shining), "{shining} of 2000");
        // Never by day, nor once the rider is on it (it has fled), nor
        // too far to be seen.
        for k in 0..2000 {
            let t = k as f32 * 0.05;
            assert!(!eyes_shine(7, t, 40.0, 0.0));
            assert!(!eyes_shine(7, t, 5.0, 1.0));
            assert!(!eyes_shine(7, t, 200.0, 1.0));
        }
        // An owl's are up a tree, a fox's near the ground.
        assert!(Watcher::Owl.height(0.0) > 2.5 && Watcher::Fox.height(0.5) < 0.5);
    }

    #[test]
    fn a_rabbit_runs_into_its_burrow_and_comes_out_later() {
        let (near, burrow) = (Vec3::ZERO, Vec3::new(0.0, 0.0, 11.0));
        let mut rabbit = Dasher::to_burrow(near, burrow);
        // A rider who stops 20 m away, by the side it waits on.
        let rider = Vec3::new(20.0, 0.0, 0.0);
        let mut seen = Vec::new();
        for _ in 0..200 {
            seen.push(rabbit.step(rider, 1.0 / 30.0).0);
            if rabbit.gone {
                break;
            }
        }
        let landed = seen.iter().position(|at| *at == burrow).unwrap();
        assert!(landed > 10, "it ran across");
        assert!(rabbit.gone, "and went down its burrow");
        assert!(seen.last().unwrap().y < -0.3);
        // Not out again while the rider is there; out by the road once
        // nobody is near.
        assert!(!rabbit.comes_out(rider));
        assert!(rabbit.comes_out(Vec3::new(0.0, 0.0, 200.0)));
        assert_eq!(rabbit.step(Vec3::new(0.0, 0.0, 200.0), 0.1).0, near);
        assert!(!rabbit.gone);
    }

    #[test]
    fn a_rabbit_runs_over_the_road_on_its_bank_and_its_burrow_is_in_the_ground() {
        // A road on a bank half a metre above the fields.
        let mut route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let k = route.line.len() / 2;
        let (x, z) = (route.line[k][0], route.line[k][1]);
        let road = route.grid.height(x, z) + 0.5;
        route.line[k][2] = road;
        let heading = heading_at(&route, k);
        let middle = Vec2::new(x, z);
        let reach = route.half_width_at(k) + 3.0;
        let (from, to) = (
            middle + right_of(heading) * reach,
            middle - right_of(heading) * (reach + 2.5),
        );
        let over = across(&route, k, from, to);
        // The ground at both ends, the road in the middle.
        assert_eq!(over[0], route.grid.height(from.x, from.y));
        assert_eq!(over[ACROSS / 2], road);
        let hole = lowest_around(&route, to, 0.3);
        assert!(hole <= route.grid.height(to.x, to.y));
        let start = Vec3::new(from.x, over[0] + 0.03, from.y);
        let mut rabbit = Dasher::to_burrow(start, Vec3::new(to.x, hole, to.y)).over(over);
        let rider = start + Vec3::new(20.0, 0.0, 0.0);
        let mut highest = f32::MIN;
        for _ in 0..200 {
            let (at, _) = rabbit.step(rider, 1.0 / 30.0);
            if rabbit.run.is_some_and(|run| run < 1.0) {
                // Never under the road, nor in the air over the fields.
                let off = (Vec2::new(at.x, at.z) - middle).length();
                if off < route.half_width_at(k) {
                    assert!(at.y >= road, "{} under the road {road}", at.y);
                }
                highest = highest.max(at.y);
            }
        }
        assert!(highest < road + 0.03 + 0.15);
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
    fn what_sits_on_a_slope_leans_with_it() {
        for ahead in [Vec2::X, Vec2::new(0.6, -0.8), -Vec2::Y] {
            let turn = sitting(ahead, 0.1, 0.05);
            let forward = turn * Vec3::NEG_Z;
            let flat = Vec2::new(forward.x, forward.z);
            assert!(flat.normalize().dot(ahead) > 0.999, "{forward}");
            assert!((forward.y / flat.length() - 0.1).abs() < 1e-4, "{forward}");
            // The right side up, and up still up.
            let right = turn * Vec3::X;
            assert!(right.y > 0.04 && Vec2::new(right.x, right.z).dot(right_of(ahead)) > 0.99);
            assert!((turn * Vec3::Y).y > 0.99);
            // On the flat, as a turn about the vertical does.
            let level = sitting(ahead, 0.0, 0.0);
            let yaw = Quat::from_rotation_y(facing(ahead));
            for v in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert!((level * v).distance(yaw * v) < 1e-4, "{v}");
            }
        }
    }

    #[test]
    fn a_parked_car_is_as_steep_as_the_road() {
        let route = village();
        let (roadside, built) = (Roadside::of(&route), Built::of(&route));
        let cars = parked_cars(&route, &roadside, &built);
        assert!(!cars.is_empty());
        for car in &cars {
            let forward = car.turn * Vec3::NEG_Z;
            let along = Vec2::new(forward.x, forward.z);
            let rise = grade_at(&route, car.k) * car.nose.dot(heading_at(&route, car.k));
            assert!(
                (forward.y / along.length() - rise.clamp(-0.3, 0.3)).abs() < 1e-3,
                "a car at km {} on a {rise} slope points {forward}",
                car.k
            );
        }
    }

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
        // And no car has a wheel where people walk, let alone on the road,
        // nor hangs over the void.
        for car in &cars {
            for corner in car.outline() {
                let (d, k, _) = line.off(corner.x, corner.y).unwrap();
                assert!(d >= route.beside(k).walk.1 - 1e-3, "{d} at {corner}");
                assert!(!built.within(corner, 0.3));
                let under = route.grid.height(corner.x, corner.y);
                assert!(
                    (car.y - under).abs() <= PARKED_OVER_M,
                    "{} over {under} at {corner}",
                    car.y
                );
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
    fn nobody_parks_on_another_road_nor_beside_a_greenway() {
        let mut route = village();
        let (roadside, built) = (Roadside::of(&route), Built::of(&route));
        let cars = parked_cars(&route, &roadside, &built);
        assert!(!cars.is_empty());
        // No part of a car on another road, its shoulder or its pavement.
        for car in &cars {
            for p in car.outline() {
                for way in &route.ways {
                    let beyond = if way.street {
                        rustine_world::KERB_M + crate::route::WAY_PAVEMENT_M
                    } else {
                        crate::route::WAY_SHOULDER_M
                    };
                    for piece in way.points.windows(2) {
                        let d = rustine_world::to_segment(p.x, p.y, piece[0], piece[1]).0;
                        assert!(
                            d >= way.width / 2.0 + beyond,
                            "a car at {} on a way",
                            car.at
                        );
                    }
                }
            }
        }
        // Where no car comes, none is parked.
        let last = route.line.len() - 1;
        route.greenways = vec![rustine_world::Greenway { from: 0, to: last }];
        let (roadside, built) = (Roadside::of(&route), Built::of(&route));
        assert!(parked_cars(&route, &roadside, &built).is_empty());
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
        // (The paths to and over the footbridge are too short for a walk.)
        let long = |way: &Way| {
            let length: f32 = way
                .points
                .windows(2)
                .map(|pair| Vec2::from(pair[0]).distance(Vec2::from(pair[1])))
                .sum();
            length > 100.0
        };
        for way in &route.ways {
            if !matches!(way.kind, Way::PATH | Way::TRACK) || !long(way) {
                continue;
            }
            let walk = ramble(&route, way, &clear).expect("a walk on each");
            walks += 1;
            let (mut s, mut sides) = (0.0, Vec::new());
            while s <= walk.length() {
                let p = walk.sample(s).0;
                let (d, k, away) = line.off(p.x, p.z).unwrap_or((f32::MAX, 0, [0.0; 2]));
                let beside = route.beside(k);
                let taken = beside.park.map_or(beside.walk.1, |park| park.1);
                assert!(d > taken, "{d} from the road at {p}");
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
            burrow(),
            eye(),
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

    #[test]
    fn around_a_riding_centre_the_herds_are_horses() {
        let route = crate::route::tests::village();
        let stables = route
            .pois
            .iter()
            .find(|poi| poi.kind == rustine_world::PoiKind::Stables)
            .expect("the village's riding centre");
        let near = Vec2::new(stables.x, stables.z) + Vec2::new(30.0, -40.0);
        assert!((0..50).all(|seed| herd_of(&route, near, seed) >= 0.85));
        let far = Vec2::new(stables.x, stables.z) + Vec2::new(STABLES_M + 10.0, 0.0);
        assert!((0..50).any(|seed| herd_of(&route, far, seed) < 0.55));
    }
}
