//! The vehicles of the roads: cars of seven kinds (a small car, a
//! hatchback, a saloon, an estate, an SUV, a sports coupé, a van) and
//! two-wheelers of three (a roadster, a sports bike, a scooter).
//!
//! A car's body is shaped by its sections along it (`Shape`): from the
//! bumper up the bonnet to the windscreen, its cabin, its boot or its
//! hatch, each section with its sill, its shoulder and its top. Its glass
//! is set in its frame (the pillars are the body's), its wheels have
//! their rims and hubs under their arches, and it has its lamps, its
//! grille, its bumpers, its plates, its mirrors and the lines of its
//! doors; an estate and an SUV their roof rails, a coupé its spoiler. A
//! two-wheeler has its wheels, its fork, its frame, its engine, its tank
//! or its body, its seat, its exhaust, its lamps; when it rides, its rider
//! in a helmet, as each kind is ridden.
//!
//! No engine here: meshes (`FlatMesh`) that the game shell turns into its
//! own. Model frame: forward is -Z, up is +Y, right is +X, the origin on
//! the ground under the middle of the vehicle.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec2, Vec3};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::life::{COATS, GLASS, TROUSERS, TYRE, dice, pick};

/// What drives on the roads, and what is parked by them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Vehicle {
    /// A small car, three doors, short and tall.
    City,
    /// A hatchback, five doors.
    Hatch,
    /// A saloon: a bonnet, a cabin, a boot.
    Saloon,
    /// An estate: the roof goes on to the back.
    Estate,
    /// An SUV: high off the ground, roof rails, black arches.
    Suv,
    /// A sports coupé: low, a long bonnet, a fastback, a spoiler.
    Coupe,
    /// A van: a short bonnet and a box behind, no windows at the back.
    Van,
    /// A motorbike with nothing round its engine.
    Roadster,
    /// A sports motorbike in its fairing, its rider low over the tank.
    Sport,
    /// A scooter: small wheels, a shield in front, a floor for the feet.
    Scooter,
}

impl Vehicle {
    pub const ALL: [Vehicle; 10] = [
        Vehicle::City,
        Vehicle::Hatch,
        Vehicle::Saloon,
        Vehicle::Estate,
        Vehicle::Suv,
        Vehicle::Coupe,
        Vehicle::Van,
        Vehicle::Roadster,
        Vehicle::Sport,
        Vehicle::Scooter,
    ];

    /// Its place in `ALL`.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|v| *v == self).unwrap_or(0)
    }

    /// How common each is on the roads, out of a hundred.
    fn share(self) -> u32 {
        match self {
            Vehicle::City => 17,
            Vehicle::Hatch => 22,
            Vehicle::Saloon => 11,
            Vehicle::Estate => 8,
            Vehicle::Suv => 14,
            Vehicle::Coupe => 3,
            Vehicle::Van => 11,
            Vehicle::Roadster => 5,
            Vehicle::Sport => 3,
            Vehicle::Scooter => 6,
        }
    }

    /// The vehicle a number draws, as common as each is on the roads.
    pub fn of(seed: u32) -> Vehicle {
        Self::drawn(seed, &Self::ALL)
    }

    /// A car, never a two-wheeler: what a barge carries, what waits in a
    /// car park.
    pub fn car_of(seed: u32) -> Vehicle {
        Self::drawn(seed, &Self::ALL[..7])
    }

    fn drawn(seed: u32, among: &[Vehicle]) -> Vehicle {
        let total: u32 = among.iter().map(|v| v.share()).sum();
        let mut roll = (dice(seed, 201) * total as f32) as u32;
        for vehicle in among {
            if roll < vehicle.share() {
                return *vehicle;
            }
            roll -= vehicle.share();
        }
        among[0]
    }

    /// Whether it has two wheels.
    pub fn two_wheels(self) -> bool {
        matches!(self, Vehicle::Roadster | Vehicle::Sport | Vehicle::Scooter)
    }

    /// Half its width (its body: the mirrors stand a little further out)
    /// and half its length, metres.
    pub fn half(self) -> Vec2 {
        match self {
            Vehicle::City => Vec2::new(0.85, 1.85),
            Vehicle::Hatch => Vec2::new(0.9, 2.125),
            Vehicle::Saloon => Vec2::new(0.915, 2.375),
            Vehicle::Estate => Vec2::new(0.915, 2.4),
            Vehicle::Suv => Vec2::new(0.92, 2.225),
            Vehicle::Coupe => Vec2::new(0.92, 2.2),
            Vehicle::Van => Vec2::new(0.92, 2.425),
            Vehicle::Roadster => Vec2::new(0.4, 1.08),
            Vehicle::Sport => Vec2::new(0.36, 1.05),
            Vehicle::Scooter => Vec2::new(0.36, 0.95),
        }
    }

    /// Where its headlight shines from: the middle of its front, at the
    /// height of its lamps.
    pub fn headlight(self) -> Vec3 {
        match self.shape() {
            Some(shape) => {
                let front = shape.body[0];
                Vec3::new(0.0, front[2] - 0.08, front[0] - 0.05)
            }
            None => self.bike().lamp + Vec3::Z * -0.1,
        }
    }

    /// The colours it is painted in.
    fn paints(self) -> &'static [u32] {
        match self {
            Vehicle::Coupe => &[
                0xc8202b, 0xf0c419, 0x1f4fa3, 0x16171a, 0xf2f0ea, 0x2f7d4a, 0xe06a1a, 0xb9bcc2,
            ],
            Vehicle::Van => &[
                0xf2f0ea, 0xf2f0ea, 0xf2f0ea, 0xeeeeea, 0xb9bcc2, 0x4a4e57, 0x3d5f8f, 0xd9c9a3,
            ],
            Vehicle::Roadster | Vehicle::Sport => &[
                0x16171a, 0xc8202b, 0x1f4fa3, 0xf2f0ea, 0xf0c419, 0x2f7d4a, 0xe06a1a, 0x6b6f77,
            ],
            Vehicle::Scooter => &[
                0xf2f0ea, 0x16171a, 0xc8202b, 0x8fc3d9, 0xe8dcb5, 0x9fd3b5, 0x6b6f77, 0x3d5f8f,
            ],
            _ => &[
                0xf2f0ea, 0xb9bcc2, 0x4a4e57, 0xb23a3a, 0x3d5f8f, 0x23262b, 0xd9c9a3, 0x8a1f24,
                0x2d5a3d, 0x5c6b7a, 0x9aa0a6, 0x1d2f4f,
            ],
        }
    }

    /// How many looks of it the game shell keeps (paints).
    pub fn looks(self) -> u32 {
        self.paints().len() as u32
    }
}

/// How far a motorbike on its side stand leans, radians.
const STAND_LEAN: f32 = 0.13;

/// White, as a plate is; the blue of its band.
const PLATE: u32 = 0xf2f2ee;
const PLATE_BAND: u32 = 0x1f3f9a;
/// Black plastic: bumpers, trims, grilles.
const PLASTIC: u32 = 0x2a2c30;
const ALLOY: u32 = 0xb9bcc2;
const CHROME: u32 = 0xc9ccd1;
const LAMP: u32 = 0xf6efd2;
const TAIL: u32 = 0xc4232b;
const AMBER: u32 = 0xe8902a;
const SEAT: u32 = 0x1f2022;
const ENGINE: u32 = 0x3a3c40;
const HELMETS: [u32; 6] = [0xf2f0ea, 0x16171a, 0xc8202b, 0x1f4fa3, 0xf0c419, 0x6b6f77];

/// A car's shape: its sections along it and what it has.
struct Shape {
    /// The body below the windows, front to back: at each section, how
    /// far along (z), its sill, its top and half its width.
    body: &'static [[f32; 4]],
    /// The cabin, front to back: where the windscreen stands on the body,
    /// the top of the windscreen, the end of the roof, the foot of the
    /// rear glass (z, and the roof's height there; at the windscreen's
    /// foot and the rear glass's, the body's top).
    cabin: [[f32; 2]; 4],
    /// Half the roof's width.
    roof: f32,
    /// Where the axles are (z), the wheels' radius and width.
    axles: [f32; 2],
    wheel: [f32; 2],
    /// Where the doors meet (z).
    doors: &'static [f32],
    /// Whether its sides are glass behind the front doors.
    rear_glass: bool,
    rails: bool,
    spoiler: bool,
    /// Black plastic round its arches and along its sills.
    cladding: bool,
}

impl Vehicle {
    fn shape(self) -> Option<&'static Shape> {
        Some(match self {
            Vehicle::City => &CITY,
            Vehicle::Hatch => &HATCH,
            Vehicle::Saloon => &SALOON,
            Vehicle::Estate => &ESTATE,
            Vehicle::Suv => &SUV,
            Vehicle::Coupe => &COUPE,
            Vehicle::Van => &VAN,
            _ => return None,
        })
    }
}

const CITY: Shape = Shape {
    body: &[
        [-1.85, 0.28, 0.68, 0.79],
        [-1.75, 0.2, 0.77, 0.84],
        [-1.1, 0.18, 0.87, 0.85],
        [-0.8, 0.18, 0.9, 0.85],
        [1.42, 0.2, 0.94, 0.85],
        [1.76, 0.24, 0.94, 0.83],
        [1.85, 0.3, 0.86, 0.79],
    ],
    cabin: [[-0.8, 0.0], [-0.12, 1.47], [1.46, 1.45], [1.78, 0.0]],
    roof: 0.71,
    axles: [-1.22, 1.18],
    wheel: [0.29, 0.18],
    doors: &[0.45],
    rear_glass: true,
    rails: false,
    spoiler: false,
    cladding: false,
};

const HATCH: Shape = Shape {
    body: &[
        [-2.125, 0.28, 0.67, 0.83],
        [-2.02, 0.2, 0.77, 0.89],
        [-1.3, 0.19, 0.87, 0.9],
        [-0.95, 0.19, 0.9, 0.9],
        [1.55, 0.21, 0.95, 0.9],
        [1.98, 0.25, 0.95, 0.88],
        [2.125, 0.32, 0.86, 0.83],
    ],
    cabin: [[-0.95, 0.0], [-0.15, 1.45], [1.55, 1.42], [2.02, 0.0]],
    roof: 0.73,
    axles: [-1.33, 1.3],
    wheel: [0.31, 0.2],
    doors: &[0.2, 1.25],
    rear_glass: true,
    rails: false,
    spoiler: false,
    cladding: false,
};

const SALOON: Shape = Shape {
    body: &[
        [-2.375, 0.28, 0.65, 0.85],
        [-2.27, 0.2, 0.75, 0.9],
        [-1.45, 0.19, 0.85, 0.915],
        [-0.9, 0.19, 0.88, 0.915],
        [1.3, 0.21, 0.93, 0.915],
        [2.2, 0.25, 0.96, 0.9],
        [2.375, 0.32, 0.88, 0.86],
    ],
    cabin: [[-0.9, 0.0], [-0.05, 1.44], [0.95, 1.43], [1.72, 0.0]],
    roof: 0.72,
    axles: [-1.45, 1.4],
    wheel: [0.32, 0.21],
    doors: &[0.25, 1.35],
    rear_glass: true,
    rails: false,
    spoiler: false,
    cladding: false,
};

const ESTATE: Shape = Shape {
    body: &[
        [-2.4, 0.28, 0.65, 0.85],
        [-2.29, 0.2, 0.75, 0.9],
        [-1.45, 0.19, 0.85, 0.915],
        [-0.9, 0.19, 0.88, 0.915],
        [1.3, 0.21, 0.93, 0.915],
        [2.26, 0.25, 0.95, 0.9],
        [2.4, 0.32, 0.87, 0.86],
    ],
    cabin: [[-0.9, 0.0], [-0.05, 1.47], [2.1, 1.45], [2.32, 0.0]],
    roof: 0.73,
    axles: [-1.45, 1.42],
    wheel: [0.32, 0.21],
    doors: &[0.25, 1.35],
    rear_glass: true,
    rails: true,
    spoiler: false,
    cladding: false,
};

const SUV: Shape = Shape {
    body: &[
        [-2.225, 0.4, 0.8, 0.86],
        [-2.12, 0.32, 0.89, 0.905],
        [-1.3, 0.3, 0.99, 0.92],
        [-0.9, 0.3, 1.03, 0.92],
        [1.6, 0.32, 1.07, 0.92],
        [2.1, 0.36, 1.07, 0.905],
        [2.225, 0.42, 0.99, 0.87],
    ],
    cabin: [[-0.9, 0.0], [-0.1, 1.64], [1.72, 1.62], [2.13, 0.0]],
    roof: 0.77,
    axles: [-1.35, 1.33],
    wheel: [0.36, 0.23],
    doors: &[0.3, 1.4],
    rear_glass: true,
    rails: true,
    spoiler: false,
    cladding: true,
};

const COUPE: Shape = Shape {
    body: &[
        [-2.2, 0.2, 0.53, 0.86],
        [-2.08, 0.14, 0.62, 0.9],
        [-1.3, 0.13, 0.74, 0.92],
        [-0.55, 0.13, 0.8, 0.92],
        [1.1, 0.14, 0.84, 0.92],
        [2.0, 0.18, 0.87, 0.9],
        [2.2, 0.26, 0.8, 0.86],
    ],
    cabin: [[-0.55, 0.0], [0.22, 1.27], [0.78, 1.25], [1.95, 0.0]],
    roof: 0.66,
    axles: [-1.38, 1.3],
    wheel: [0.33, 0.25],
    doors: &[0.85],
    rear_glass: true,
    rails: false,
    spoiler: true,
    cladding: false,
};

const VAN: Shape = Shape {
    body: &[
        [-2.425, 0.32, 0.75, 0.86],
        [-2.3, 0.26, 0.87, 0.91],
        [-1.75, 0.24, 1.0, 0.92],
        [-1.4, 0.24, 1.05, 0.92],
        [2.3, 0.26, 1.05, 0.92],
        [2.425, 0.32, 1.02, 0.9],
    ],
    cabin: [[-1.4, 0.0], [-0.85, 1.93], [2.42, 1.94], [2.425, 1.94]],
    roof: 0.88,
    axles: [-1.62, 1.55],
    wheel: [0.33, 0.21],
    doors: &[-0.3, 0.95],
    rear_glass: false,
    rails: false,
    spoiler: false,
    cladding: false,
};

/// Draws the vehicle `vehicle` standing at `at`, turned `turn`, in the
/// look `k` gives (its paint, `k` modulo their count; its rims, its
/// rider and the rest as `k` draws them): its lamps painted on
/// when `lamps` (one that is parked) or left to the lamps that shine
/// (`lamps_of`, one that drives); a two-wheeler with its rider when
/// `ridden`, else on its stand.
pub fn draw(
    m: &mut FlatMesh,
    at: Vec3,
    turn: Quat,
    vehicle: Vehicle,
    k: u32,
    lamps: bool,
    ridden: bool,
) {
    let paints = vehicle.paints();
    let paint = rgb(paints[k as usize % paints.len()]);
    let mut kit = Kit { m, at, turn };
    match vehicle.shape() {
        Some(shape) => car(&mut kit, vehicle, shape, paint, k, lamps),
        None => {
            if !ridden {
                // On its stand: a scooter upright, a motorbike leaning on
                // its side stand.
                let lean = if vehicle == Vehicle::Scooter {
                    0.0
                } else {
                    STAND_LEAN
                };
                kit.turn = turn * Quat::from_rotation_z(lean);
            }
            bike(&mut kit, vehicle, paint, k, lamps, ridden);
        }
    }
}

/// A car as it is seen from afar: its body and its cabin, in its paint.
pub fn far(m: &mut FlatMesh, at: Vec3, turn: Quat, vehicle: Vehicle, k: u32) {
    let paints = vehicle.paints();
    let paint = rgb(paints[k as usize % paints.len()]);
    let half = vehicle.half();
    let mut block = |up: f32, back: f32, size: Vec3, color: [f32; 4]| {
        m.cuboid(at + turn * Vec3::new(0.0, up, back), size, turn, color);
    };
    block(0.55, 0.0, Vec3::new(half.x, 0.33, half.y), paint);
    let high = if vehicle == Vehicle::Van { 0.45 } else { 0.27 };
    let long = half.y * if vehicle == Vehicle::Van { 0.72 } else { 0.5 };
    let cabin = if vehicle == Vehicle::Van {
        paint
    } else {
        rgb(GLASS)
    };
    block(
        0.88 + high,
        half.y * 0.15,
        Vec3::new(half.x * 0.86, high, long),
        cabin,
    );
}

/// The lamps that shine of a vehicle: in front and behind, each in a mesh
/// of its own (for a material that glows), white.
pub fn lamps_of(vehicle: Vehicle) -> [FlatMesh; 2] {
    let (mut front, mut rear) = (FlatMesh::new(), FlatMesh::new());
    let white = [1.0; 4];
    match vehicle.shape() {
        Some(shape) => {
            let (ahead, behind) = car_lamps(shape);
            for (lamp, mesh) in [(ahead, &mut front), (behind, &mut rear)] {
                let mut kit = Kit {
                    m: mesh,
                    at: Vec3::ZERO,
                    turn: Quat::IDENTITY,
                };
                for quad in lamp {
                    let out = if quad[0].z < 0.0 {
                        Vec3::NEG_Z
                    } else {
                        Vec3::Z
                    };
                    let quad = quad.map(|p| p + out * 0.004);
                    kit.poly(&quad, out, white);
                }
            }
        }
        None => {
            let b = vehicle.bike();
            let mut kit = Kit {
                m: &mut front,
                at: Vec3::ZERO,
                turn: Quat::IDENTITY,
            };
            kit.disc(b.lamp + Vec3::Z * -0.004, b.lamp_r, Vec3::NEG_Z, 8, white);
            let mut kit = Kit {
                m: &mut rear,
                at: Vec3::ZERO,
                turn: Quat::IDENTITY,
            };
            let t = b.tail_lamp + Vec3::Z * 0.004;
            kit.poly(
                &[
                    t + Vec3::new(-0.06, -0.025, 0.0),
                    t + Vec3::new(0.06, -0.025, 0.0),
                    t + Vec3::new(0.06, 0.025, 0.0),
                    t + Vec3::new(-0.06, 0.025, 0.0),
                ],
                Vec3::Z,
                white,
            );
        }
    }
    [front, rear]
}

/// The indicators of a vehicle, its left ones and its right ones (in
/// front and behind), each side in a mesh of its own, for a material
/// that glows amber and is shown only while it flashes
/// (`traffic::Car::indicates`).
pub fn indicators_of(vehicle: Vehicle) -> [FlatMesh; 2] {
    let white = [1.0; 4];
    [-1.0f32, 1.0].map(|side| {
        let mut mesh = FlatMesh::new();
        let mut kit = Kit {
            m: &mut mesh,
            at: Vec3::ZERO,
            turn: Quat::IDENTITY,
        };
        match vehicle.shape() {
            Some(shape) => {
                for quad in car_indicators(shape, side) {
                    let out = if quad[0].z < 0.0 {
                        Vec3::NEG_Z
                    } else {
                        Vec3::Z
                    };
                    let quad = quad.map(|p| p + out * 0.006);
                    kit.poly(&quad, out, white);
                }
            }
            None => {
                // On the faces of its amber ones, at its corners.
                let b = vehicle.bike();
                kit.disc(
                    b.lamp
                        + BIKE_INDICATOR[0] * Vec3::new(side, 1.0, 1.0)
                        + Vec3::new(side * b.lamp_r, 0.0, -0.036),
                    0.03,
                    Vec3::NEG_Z,
                    8,
                    white,
                );
                kit.disc(
                    b.tail_lamp
                        + BIKE_INDICATOR[1] * Vec3::new(side, 1.0, 1.0)
                        + Vec3::new(0.0, 0.0, 0.036),
                    0.03,
                    Vec3::Z,
                    8,
                    white,
                );
            }
        }
        mesh
    })
}

/// Where a two-wheeler's indicators are, from its headlamp (beyond its
/// radius) and from its rear lamp: its right ones.
const BIKE_INDICATOR: [Vec3; 2] = [Vec3::new(0.08, -0.04, 0.04), Vec3::new(0.12, -0.06, -0.02)];

/// A car's indicators on one side (-1 its left, 1 its right): a quad
/// under its headlamp and one under its rear lamp, at its corner. Its
/// body has them in amber, and they glow there when they flash.
fn car_indicators(shape: &Shape, side: f32) -> [[Vec3; 4]; 2] {
    let (front, back) = (shape.body[0], shape.body[shape.body.len() - 1]);
    // Its corners in the same order whichever side it is on.
    let quad = |z: f32, inner: f32, outer: f32, y0: f32, y1: f32| {
        let (x0, x1) = (inner.min(outer), inner.max(outer));
        [
            Vec3::new(x0, y0, z),
            Vec3::new(x1, y0, z),
            Vec3::new(x1, y1, z),
            Vec3::new(x0, y1, z),
        ]
    };
    let (fz, fy, fh) = (front[0] - 0.006, front[2], front[3]);
    let (bz, by, bh) = (back[0] + 0.006, back[2], back[3]);
    [
        quad(
            fz,
            side * fh * 0.82 - side * 0.06,
            side * fh * 0.82 + side * 0.06,
            fy - 0.205,
            fy - 0.155,
        ),
        if shape.rear_glass {
            quad(
                bz,
                side * bh * 0.58,
                side * bh * 0.92,
                by - 0.235,
                by - 0.185,
            )
        } else {
            // A van's, under its tall lamps.
            quad(
                bz,
                side * bh * 0.8,
                side * bh * 0.95,
                back[1] + 0.15,
                back[1] + 0.23,
            )
        },
    ]
}

/// Draws a model's parts, given in its own frame, where it stands.
struct Kit<'a> {
    m: &'a mut FlatMesh,
    at: Vec3,
    turn: Quat,
}

impl Kit<'_> {
    fn p(&self, v: Vec3) -> Vec3 {
        self.at + self.turn * v
    }

    /// A flat convex polygon facing `out` (in the model's frame).
    fn poly(&mut self, points: &[Vec3], out: Vec3, color: [f32; 4]) {
        let toward = self.turn * out;
        for k in 1..points.len().saturating_sub(1) {
            let (a, b, c) = (self.p(points[0]), self.p(points[k]), self.p(points[k + 1]));
            self.m.tri_facing(a, b, c, toward, color);
        }
    }

    /// The same, seen from both sides.
    fn sheet(&mut self, points: &[Vec3], out: Vec3, color: [f32; 4]) {
        self.poly(points, out, color);
        self.poly(points, -out, color);
    }

    /// A triangle facing away from `inside`.
    fn tri_out(&mut self, a: Vec3, b: Vec3, c: Vec3, inside: Vec3, color: [f32; 4]) {
        let (a, b, c, inside) = (self.p(a), self.p(b), self.p(c), self.p(inside));
        self.m.tri_outward(a, b, c, inside, color);
    }

    fn block(&mut self, center: Vec3, half: Vec3, color: [f32; 4]) {
        self.m.cuboid(self.p(center), half, self.turn, color);
    }

    fn tilted(&mut self, center: Vec3, half: Vec3, tilt: Quat, color: [f32; 4]) {
        self.m.cuboid(self.p(center), half, self.turn * tilt, color);
    }

    /// A rod of `sides` faces from one point to another, `radius` thick.
    fn rod(&mut self, from: Vec3, to: Vec3, radius: f32, sides: u32, color: [f32; 4]) {
        let axis = (to - from).normalize_or(Vec3::Y);
        let side = axis.any_orthonormal_vector();
        let other = axis.cross(side);
        let ring = |at: Vec3, k: u32| {
            let a = k as f32 / sides as f32 * TAU;
            at + (side * a.cos() + other * a.sin()) * radius
        };
        let middle = (from + to) / 2.0;
        for k in 0..sides {
            let (a, b) = (ring(from, k), ring(from, k + 1));
            let (c, d) = (ring(to, k + 1), ring(to, k));
            let shade = mix(color, [0.0, 0.0, 0.0, 1.0], 0.12 * (k % 2) as f32);
            self.tri_out(a, b, c, middle, shade);
            self.tri_out(a, c, d, middle, shade);
        }
    }

    /// A flat disc of `sides` corners facing `out`.
    fn disc(&mut self, center: Vec3, radius: f32, out: Vec3, sides: u32, color: [f32; 4]) {
        let u = out.any_orthonormal_vector();
        let v = out.cross(u);
        let rim: Vec<Vec3> = (0..sides)
            .map(|k| {
                let a = k as f32 / sides as f32 * TAU;
                center + (u * a.cos() + v * a.sin()) * radius
            })
            .collect();
        self.poly(&rim, out, color);
    }

    /// A body lofted through its sections (each a ring of points, all of
    /// the same count, the first ones at the front): its sides from each
    /// section to the next, coloured face by face as `color` says (the
    /// face between ring points `j` and `j + 1`, from section `s`), and
    /// its ends closed if `ends`.
    fn loft(
        &mut self,
        sections: &[Vec<Vec3>],
        ends: bool,
        color: &dyn Fn(usize, usize) -> Option<[f32; 4]>,
        end_color: [f32; 4],
    ) {
        let middle = |ring: &[Vec3]| ring.iter().copied().sum::<Vec3>() / ring.len() as f32;
        for s in 0..sections.len() - 1 {
            let (a, b) = (&sections[s], &sections[s + 1]);
            let inside = (middle(a) + middle(b)) / 2.0;
            let n = a.len();
            for j in 0..n {
                let Some(color) = color(s, j) else {
                    continue;
                };
                let l = (j + 1) % n;
                self.tri_out(a[j], a[l], b[l], inside, color);
                self.tri_out(a[j], b[l], b[j], inside, color);
            }
        }
        if ends {
            for (ring, out) in [
                (&sections[0], Vec3::NEG_Z),
                (&sections[sections.len() - 1], Vec3::Z),
            ] {
                self.poly(ring, out, end_color);
            }
        }
    }
}

/// A convex flat polygon drawn in by `margin` from each of its sides.
fn inset(points: &[Vec3], margin: f32) -> Vec<Vec3> {
    let n = points.len();
    let normal = (1..n - 1)
        .map(|k| (points[k] - points[0]).cross(points[k + 1] - points[0]))
        .sum::<Vec3>()
        .normalize_or(Vec3::Y);
    // Each side moved in, and where each moved side meets the next.
    let inward = |k: usize| {
        let along = (points[(k + 1) % n] - points[k]).normalize_or_zero();
        normal.cross(along)
    };
    (0..n)
        .map(|k| {
            let (before, after) = ((k + n - 1) % n, k);
            let (a, b) = (inward(before), inward(after));
            let sum = a + b;
            let cos = a.dot(b).clamp(-0.9, 1.0);
            points[k] + sum.normalize_or_zero() * margin * (2.0 / (1.0 + cos)).sqrt()
        })
        .collect()
}

/// What a car's body is at `z`: its sill, top and half width, between
/// its sections.
fn body_at(shape: &Shape, z: f32) -> [f32; 3] {
    let body = shape.body;
    let k = body
        .windows(2)
        .position(|pair| z <= pair[1][0])
        .unwrap_or(body.len() - 2);
    let (a, b) = (body[k], body[k + 1]);
    let t = ((z - a[0]) / (b[0] - a[0]).max(1e-4)).clamp(0.0, 1.0);
    [
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// A section of a car's body at `z`: up its side from the sill, the
/// shoulder, then in to its top, round from the bottom on its left.
fn body_ring(z: f32, sill: f32, top: f32, half: f32) -> Vec<Vec3> {
    let shoulder = top - 0.07;
    let low = sill + 0.12;
    vec![
        Vec3::new(-half * 0.95, sill, z),
        Vec3::new(half * 0.95, sill, z),
        Vec3::new(half, low.min(shoulder), z),
        Vec3::new(half, shoulder, z),
        Vec3::new(half * 0.93, top, z),
        Vec3::new(-half * 0.93, top, z),
        Vec3::new(-half, shoulder, z),
        Vec3::new(-half, low.min(shoulder), z),
    ]
}

/// The lamps of a car, in front and behind: each a quad on its front or
/// its back.
#[allow(clippy::type_complexity)]
fn car_lamps(shape: &Shape) -> (Vec<[Vec3; 4]>, Vec<[Vec3; 4]>) {
    let (front, back) = (shape.body[0], shape.body[shape.body.len() - 1]);
    let quad = |z: f32, x0: f32, x1: f32, y0: f32, y1: f32| {
        [
            Vec3::new(x0, y0, z),
            Vec3::new(x1, y0, z),
            Vec3::new(x1, y1, z),
            Vec3::new(x0, y1, z),
        ]
    };
    let mut ahead = Vec::new();
    let mut behind = Vec::new();
    for side in [-1.0f32, 1.0] {
        let (fz, fy, fh) = (front[0] - 0.006, front[2], front[3]);
        ahead.push(quad(
            fz,
            side * fh * 0.48,
            side * fh * 0.92,
            fy - 0.15,
            fy - 0.03,
        ));
        let (bz, by, bh) = (back[0] + 0.006, back[2], back[3]);
        behind.push(if shape.rear_glass {
            quad(bz, side * bh * 0.58, side * bh * 0.92, by - 0.17, by - 0.05)
        } else {
            // A van's, tall at its corners.
            quad(
                bz,
                side * bh * 0.8,
                side * bh * 0.95,
                back[1] + 0.25,
                by - 0.04,
            )
        });
    }
    (ahead, behind)
}

/// A car of `shape`, painted `paint`.
fn car(kit: &mut Kit, vehicle: Vehicle, shape: &Shape, paint: [f32; 4], k: u32, lamps: bool) {
    let plastic = rgb(PLASTIC);
    let glass = rgb(GLASS);
    let body = shape.body;
    // Its body below the windows: the sides painted, the bottom left out.
    let sections: Vec<Vec<Vec3>> = body
        .iter()
        .map(|&[z, sill, top, half]| body_ring(z, sill, top, half))
        .collect();
    kit.loft(&sections, true, &|_, j| (j != 0).then_some(paint), paint);
    // Its cabin: from the windscreen's foot to the rear glass's, the
    // body's top below and the roof above; painted, its glass set in it.
    // A two-tone small car has its roof white or black.
    let roof_paint = if vehicle == Vehicle::City && dice(k, 210) < 0.3 {
        rgb(if paint[0] > 0.5 { 0x23262b } else { 0xf2f0ea })
    } else {
        paint
    };
    let cabin: Vec<(f32, f32, f32, f32)> = shape
        .cabin
        .iter()
        .map(|&[z, roof]| {
            let [_, top, half] = body_at(shape, z);
            (z, top, roof.max(top), half * 0.93)
        })
        .collect();
    let ring = |&(z, belt, roof, half): &(f32, f32, f32, f32)| {
        // Where the cabin comes down to the body (the windscreen's foot,
        // the rear glass's), its top is as wide as the body's.
        let roof_half = if roof <= belt + 1e-3 {
            half
        } else {
            shape.roof.min(half)
        };
        vec![
            Vec3::new(-half, belt, z),
            Vec3::new(half, belt, z),
            Vec3::new(roof_half, roof, z),
            Vec3::new(-roof_half, roof, z),
        ]
    };
    let rings: Vec<Vec<Vec3>> = cabin.iter().map(ring).collect();
    kit.loft(
        &rings,
        true,
        &|s, j| match j {
            0 => None,
            2 if s == 1 => Some(roof_paint),
            _ => Some(paint),
        },
        paint,
    );
    // The glass: the windscreen, the rear glass, the side windows, each
    // set a few centimetres in from its frame and just proud of it.
    let proud = |points: &[Vec3], out: Vec3| -> Vec<Vec3> {
        inset(points, 0.05)
            .iter()
            .map(|p| *p + out * 0.006)
            .collect()
    };
    let face_out = |points: &[Vec3]| {
        let n = (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or_zero();
        let middle = points.iter().copied().sum::<Vec3>() / points.len() as f32;
        if n.dot(middle - Vec3::new(0.0, 0.9, middle.z)) < 0.0 {
            -n
        } else {
            n
        }
    };
    let screen = [rings[0][1], rings[1][2], rings[1][3], rings[0][0]];
    let out = face_out(&screen);
    kit.poly(&proud(&screen, out), out, glass);
    // A point of a face given by its corners (bottom left, bottom right,
    // top right, top left), so far across it and up it, just proud of it.
    let on = |face: [Vec3; 4], u: f32, v: f32, out: Vec3| {
        let bottom = face[0].lerp(face[1], u);
        let top = face[3].lerp(face[2], u);
        bottom.lerp(top, v) + out * 0.012
    };
    // A strip on a face from one point of it to another.
    let strip = |kit: &mut Kit,
                 face: [Vec3; 4],
                 from: [f32; 2],
                 to: [f32; 2],
                 wide: f32,
                 out: Vec3,
                 color| {
        let (a, b) = (on(face, from[0], from[1], out), on(face, to[0], to[1], out));
        let (a2, b2) = (
            on(face, from[0], from[1] + wide, out),
            on(face, to[0], to[1] + wide, out),
        );
        kit.poly(&[a, b, b2, a2], out, color);
    };
    // Its wipers, at the windscreen's foot.
    let wipers = [screen[3], screen[0], screen[1], screen[2]];
    for (from, to) in [([0.1, 0.05], [0.46, 0.1]), ([0.54, 0.05], [0.9, 0.1])] {
        strip(kit, wipers, from, to, 0.02, out, rgb(0x16171a));
    }
    // A sunroof on some.
    if matches!(vehicle, Vehicle::Hatch | Vehicle::Saloon | Vehicle::Suv) && dice(k, 240) < 0.3 {
        let roof = [rings[1][3], rings[1][2], rings[2][2], rings[2][3]];
        let up = face_out(&roof);
        let sunroof = [
            on(roof, 0.2, 0.12, up),
            on(roof, 0.8, 0.12, up),
            on(roof, 0.8, 0.5, up),
            on(roof, 0.2, 0.5, up),
        ];
        kit.poly(&sunroof, up, glass);
    }
    let last = rings.len() - 1;
    let rear = [
        rings[last][0],
        rings[last - 1][3],
        rings[last - 1][2],
        rings[last][1],
    ];
    if vehicle != Vehicle::Van {
        let out = face_out(&rear);
        kit.poly(&proud(&rear, out), out, glass);
        let rear_face = [rear[0], rear[3], rear[2], rear[1]];
        // The third brake lamp, at the top of the rear glass; a wiper on
        // a hatch.
        strip(
            kit,
            rear_face,
            [0.4, 0.93],
            [0.6, 0.93],
            0.035,
            out,
            rgb(TAIL),
        );
        if matches!(
            vehicle,
            Vehicle::City | Vehicle::Hatch | Vehicle::Estate | Vehicle::Suv
        ) {
            strip(
                kit,
                rear_face,
                [0.5, 0.05],
                [0.22, 0.45],
                0.025,
                out,
                rgb(0x16171a),
            );
        }
    }
    // A fin of an aerial at the back of the roof, on some.
    if vehicle != Vehicle::Van && dice(k, 241) < 0.6 {
        let [z, roof] = shape.cabin[2];
        kit.tilted(
            Vec3::new(0.0, roof + 0.03, z - 0.12),
            Vec3::new(0.018, 0.035, 0.07),
            Quat::from_rotation_x(-0.35),
            rgb(0x23262b),
        );
    }
    // A van's back: its two doors, a window in each.
    if vehicle == Vehicle::Van {
        let (z, belt, roof, half) = cabin[last];
        let r = shape.roof.min(half);
        for side in [-1.0f32, 1.0] {
            let window = [
                Vec3::new(side * 0.06, belt + 0.12, z),
                Vec3::new(side * r * 0.85, belt + 0.12, z),
                Vec3::new(side * r * 0.85, roof - 0.12, z),
                Vec3::new(side * 0.06, roof - 0.12, z),
            ]
            .map(|p| p + Vec3::Z * 0.006);
            kit.poly(&window, Vec3::Z, glass);
        }
        let split = [
            Vec3::new(-0.012, body[body.len() - 1][1] + 0.1, z + 0.008),
            Vec3::new(0.012, body[body.len() - 1][1] + 0.1, z + 0.008),
            Vec3::new(0.012, roof - 0.04, z + 0.008),
            Vec3::new(-0.012, roof - 0.04, z + 0.008),
        ];
        kit.poly(&split, Vec3::Z, plastic);
    }
    for side in [-1.0f32, 1.0] {
        let x = |p: &Vec3| Vec3::new(p.x.abs() * side, p.y, p.z);
        let i = if side > 0.0 { (1, 2) } else { (0, 3) };
        // The side: from the windscreen's foot along the roof to the rear
        // glass's; glass from one door to the next.
        let outline: Vec<Vec3> = vec![
            x(&rings[0][i.0]),
            x(&rings[1][i.1]),
            x(&rings[2][i.1]),
            x(&rings[last][i.0]),
        ];
        let out = Vec3::X * side;
        let side_out = face_out(&[outline[0], outline[1], outline[2]]);
        let window = proud(&outline, side_out);
        // Cut where the side's glass ends: a van's behind its front doors.
        let glass_to = if shape.rear_glass {
            f32::INFINITY
        } else {
            shape.doors[0]
        };
        // The cabin's side is not flat (the body narrows towards its
        // back): what goes on it follows its faces, or its middle would
        // sink into the paint.
        let faces = side_faces(&rings, i, side);
        let on_side = |kit: &mut Kit, points: &[Vec3], proud: f32, color| {
            for face in &faces {
                let piece = laid_on(points, face, side, proud);
                if piece.len() >= 3 {
                    kit.poly(&piece, side_out, color);
                }
            }
        };
        let kept = clip_z(&window, f32::NEG_INFINITY, glass_to);
        if kept.len() >= 3 {
            on_side(kit, &kept, 0.006, glass);
            // Its trim under the glass: chrome on a saloon, black on the
            // others.
            let trim = if vehicle == Vehicle::Saloon {
                rgb(CHROME)
            } else {
                rgb(0x16171a)
            };
            let (a, b) = (window[0], window[3]);
            let b = if b.z > glass_to {
                a.lerp(b, (glass_to - a.z) / (b.z - a.z))
            } else {
                b
            };
            on_side(
                kit,
                &[a - Vec3::Y * 0.04, b - Vec3::Y * 0.04, b, a],
                0.009,
                trim,
            );
        }
        // The pillars between the doors' windows.
        for &z in shape.doors {
            if z > glass_to + 0.01 {
                continue;
            }
            let pillar = clip_z(&window, z - 0.05, z + 0.05);
            if pillar.len() >= 3 {
                on_side(kit, &pillar, 0.012, roof_paint);
            }
        }
        // The lines of its doors, down its side; a handle on each door,
        // near its back.
        let doors_from = shape.cabin[0][0] + 0.05;
        for &z in std::iter::once(&doors_from).chain(shape.doors) {
            let [sill, top, half] = body_at(shape, z);
            let line = [
                Vec3::new(side * (half + 0.003), sill + 0.14, z - 0.008),
                Vec3::new(side * (half + 0.003), sill + 0.14, z + 0.008),
                Vec3::new(side * (half + 0.003), top - 0.08, z + 0.008),
                Vec3::new(side * (half + 0.003), top - 0.08, z - 0.008),
            ];
            kit.poly(&line, out, mix(paint, [0.0, 0.0, 0.0, 1.0], 0.55));
            if z > doors_from {
                let [_, top, half] = body_at(shape, z - 0.22);
                kit.block(
                    Vec3::new(side * (half + 0.006), top - 0.16, z - 0.22),
                    Vec3::new(0.008, 0.018, 0.07),
                    mix(paint, [0.0, 0.0, 0.0, 1.0], 0.3),
                );
            }
        }
        // Its mirror, at the foot of the windscreen.
        let z = shape.cabin[0][0] + 0.25;
        let [_, top, half] = body_at(shape, z);
        kit.block(
            Vec3::new(side * (half + 0.09), top + 0.1, z),
            Vec3::new(0.08, 0.055, 0.035),
            paint,
        );
        kit.block(
            Vec3::new(side * (half + 0.09), top + 0.1, z + 0.037),
            Vec3::new(0.065, 0.042, 0.003),
            glass,
        );
        // Its wheels, under their arches.
        let [r, w] = shape.wheel;
        for &az in &shape.axles {
            let [sill, _, half] = body_at(shape, az);
            let arch = if shape.cladding {
                plastic
            } else {
                rgb(0x18191b)
            };
            arch_over(kit, shape, side, az, r, sill, arch, shape.cladding);
            let rim = match vehicle {
                Vehicle::Van => rgb(0x8d9196),
                Vehicle::Coupe => {
                    if dice(k, 211) < 0.5 {
                        rgb(0x2b2d31)
                    } else {
                        rgb(ALLOY)
                    }
                }
                _ => {
                    if dice(k, 212) < 0.7 {
                        rgb(ALLOY)
                    } else {
                        rgb(0x4a4e57)
                    }
                }
            };
            // Its face just proud of the body's side, the arch round it.
            let outer = side * (half + 0.004);
            car_wheel(
                kit,
                Vec3::new(outer - side * w / 2.0, r, az),
                r,
                w,
                side,
                rim,
            );
        }
        // Its fuel filler, above the rear wheel on its right.
        if side > 0.0 {
            let z = shape.axles[1] - shape.wheel[0] * 0.2;
            let [_, top, half] = body_at(shape, z);
            let x = half + 0.004;
            kit.poly(
                &[
                    Vec3::new(x, top - 0.2, z - 0.05),
                    Vec3::new(x, top - 0.2, z + 0.05),
                    Vec3::new(x, top - 0.11, z + 0.05),
                    Vec3::new(x, top - 0.11, z - 0.05),
                ],
                out,
                mix(paint, [0.0, 0.0, 0.0, 1.0], 0.25),
            );
        }
        // A van's rubbing strip along its side.
        if vehicle == Vehicle::Van {
            let (from, to) = (body[1][0] + 0.3, body[body.len() - 1][0] - 0.1);
            let [sill, _, half] = body_at(shape, 0.0);
            let x = side * (half + 0.006);
            kit.poly(
                &[
                    Vec3::new(x, sill + 0.36, from),
                    Vec3::new(x, sill + 0.36, to),
                    Vec3::new(x, sill + 0.43, to),
                    Vec3::new(x, sill + 0.43, from),
                ],
                out,
                plastic,
            );
        }
        // Black along its sills, between the wheels, on an SUV.
        if shape.cladding {
            let (a, b) = (shape.axles[0] + r + 0.12, shape.axles[1] - r - 0.12);
            let [sill_a, _, half_a] = body_at(shape, a);
            let [sill_b, _, half_b] = body_at(shape, b);
            kit.poly(
                &[
                    Vec3::new(side * (half_a + 0.004), sill_a + 0.01, a),
                    Vec3::new(side * (half_b + 0.004), sill_b + 0.01, b),
                    Vec3::new(side * (half_b + 0.004), sill_b + 0.16, b),
                    Vec3::new(side * (half_a + 0.004), sill_a + 0.16, a),
                ],
                out,
                plastic,
            );
        }
        // Roof rails.
        if shape.rails {
            let (from, to) = (shape.cabin[1][0] + 0.1, shape.cabin[2][0] - 0.05);
            let (y0, y1) = (shape.cabin[1][1], shape.cabin[2][1]);
            let rx = side * (shape.roof - 0.08);
            kit.rod(
                Vec3::new(rx, y0 + 0.06, from),
                Vec3::new(rx, y1 + 0.06, to),
                0.022,
                4,
                rgb(0x2b2d31),
            );
            for (z, y) in [(from, y0), (to, y1)] {
                kit.block(
                    Vec3::new(rx, y + 0.03, z),
                    Vec3::new(0.025, 0.035, 0.05),
                    rgb(0x2b2d31),
                );
            }
        }
    }
    // In front: the bumper, the grille, the plate, the lamps.
    let front = body[0];
    let (fz, sill, top, half) = (front[0] - 0.004, front[1], front[2], front[3]);
    let span = |x: f32, y0: f32, y1: f32, z: f32| {
        [
            Vec3::new(-x, y0, z),
            Vec3::new(x, y0, z),
            Vec3::new(x, y1, z),
            Vec3::new(-x, y1, z),
        ]
    };
    kit.poly(
        &span(half * 0.97, sill, sill + 0.13, fz),
        Vec3::NEG_Z,
        plastic,
    );
    let grille_top = top - 0.08;
    kit.poly(
        &span(half * 0.42, grille_top - 0.17, grille_top, fz),
        Vec3::NEG_Z,
        rgb(0x1b1c1f),
    );
    // Its bars, across the grille.
    for bar in 1..3 {
        let y = grille_top - 0.17 * bar as f32 / 3.0;
        kit.poly(
            &span(half * 0.4, y - 0.008, y + 0.008, fz - 0.002),
            Vec3::NEG_Z,
            mix(paint, rgb(0x1b1c1f), 0.4),
        );
    }
    plate(kit, Vec3::new(0.0, sill + 0.08, fz - 0.003), Vec3::NEG_Z);
    // A skid plate under an SUV's bumpers.
    if shape.cladding {
        kit.poly(
            &span(half * 0.5, sill - 0.02, sill + 0.05, fz - 0.002),
            Vec3::NEG_Z,
            rgb(0x9aa0a6),
        );
    }
    let (ahead, behind) = car_lamps(shape);
    if lamps {
        for quad in &ahead {
            kit.poly(quad, Vec3::NEG_Z, rgb(LAMP));
        }
        for quad in &behind {
            kit.poly(quad, Vec3::Z, rgb(TAIL));
        }
    }
    // Its indicators, amber, under the lamps.
    for side in [-1.0f32, 1.0] {
        let x = side * half * 0.82;
        kit.poly(
            &[
                Vec3::new(x - 0.05, top - 0.2, fz - 0.002),
                Vec3::new(x + 0.05, top - 0.2, fz - 0.002),
                Vec3::new(x + 0.05, top - 0.16, fz - 0.002),
                Vec3::new(x - 0.05, top - 0.16, fz - 0.002),
            ],
            Vec3::NEG_Z,
            rgb(AMBER),
        );
    }
    // Fog lamps in the bumper, on some.
    if vehicle != Vehicle::Van && dice(k, 242) < 0.5 {
        for side in [-1.0f32, 1.0] {
            kit.disc(
                Vec3::new(side * half * 0.66, sill + 0.07, fz - 0.003),
                0.04,
                Vec3::NEG_Z,
                6,
                rgb(0xd9d2b8),
            );
        }
    }
    // A ladder rack on some vans.
    if vehicle == Vehicle::Van && dice(k, 243) < 0.4 {
        let roof = shape.cabin[2][1];
        let alloy = rgb(0x8d9196);
        let (from, to) = (shape.cabin[1][0] + 0.2, shape.cabin[2][0] - 0.15);
        for side in [-1.0f32, 1.0] {
            let x = side * (shape.roof - 0.1);
            kit.rod(
                Vec3::new(x, roof + 0.12, from),
                Vec3::new(x, roof + 0.12, to),
                0.02,
                4,
                alloy,
            );
            for z in [from + 0.1, to - 0.1] {
                kit.rod(
                    Vec3::new(x, roof, z),
                    Vec3::new(x, roof + 0.12, z),
                    0.015,
                    4,
                    alloy,
                );
            }
        }
        for n in 0..4 {
            let z = from + (to - from) * (n as f32 + 0.5) / 4.0;
            let x = shape.roof - 0.1;
            kit.rod(
                Vec3::new(-x, roof + 0.12, z),
                Vec3::new(x, roof + 0.12, z),
                0.015,
                4,
                alloy,
            );
        }
    }
    // Behind: the bumper, the plate, an exhaust (two on a coupé), a
    // spoiler on a coupé.
    let back = body[body.len() - 1];
    let (bz, sill, top, half) = (back[0] + 0.004, back[1], back[2], back[3]);
    kit.poly(&span(half * 0.97, sill, sill + 0.14, bz), Vec3::Z, plastic);
    plate(
        kit,
        Vec3::new(0.0, (sill + top) / 2.0 + 0.02, bz + 0.003),
        Vec3::Z,
    );
    if shape.cladding {
        kit.poly(
            &span(half * 0.5, sill - 0.02, sill + 0.05, bz + 0.002),
            Vec3::Z,
            rgb(0x9aa0a6),
        );
    }
    // Its indicators behind, amber, under its lamps (those in front are
    // under its headlamps).
    for side in [-1.0f32, 1.0] {
        let quad = car_indicators(shape, side)[1].map(|p| p + Vec3::Z * 0.002);
        kit.poly(&quad, Vec3::Z, rgb(AMBER));
    }
    let pipes: &[f32] = if vehicle == Vehicle::Coupe {
        &[-0.45, -0.3, 0.3, 0.45]
    } else if vehicle == Vehicle::Van {
        &[]
    } else {
        &[-0.5]
    };
    for &x in pipes {
        kit.rod(
            Vec3::new(x, sill + 0.03, bz - 0.15),
            Vec3::new(x, sill + 0.03, bz + 0.05),
            0.035,
            6,
            rgb(CHROME),
        );
    }
    if shape.spoiler {
        let [_, top, half] = body_at(shape, back[0] - 0.18);
        let z = back[0] - 0.18;
        for side in [-1.0f32, 1.0] {
            kit.block(
                Vec3::new(side * half * 0.6, top + 0.06, z),
                Vec3::new(0.025, 0.06, 0.05),
                rgb(0x1b1c1f),
            );
        }
        kit.tilted(
            Vec3::new(0.0, top + 0.13, z + 0.02),
            Vec3::new(half * 0.82, 0.012, 0.11),
            Quat::from_rotation_x(-0.12),
            rgb(0x1b1c1f),
        );
    }
}

/// The points of a flat polygon between two lengths along the vehicle
/// (z), as cut there.
fn clip_z(points: &[Vec3], from: f32, to: f32) -> Vec<Vec3> {
    let cut = |points: &[Vec3], keep: &dyn Fn(f32) -> f32| -> Vec<Vec3> {
        let mut out = Vec::new();
        for k in 0..points.len() {
            let (p, q) = (points[k], points[(k + 1) % points.len()]);
            let (sp, sq) = (keep(p.z), keep(q.z));
            if sp >= 0.0 {
                out.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                out.push(p + (q - p) * (sp / (sp - sq)));
            }
        }
        out
    };
    let after = cut(points, &|z| z - from);
    if after.len() < 3 {
        return after;
    }
    cut(&after, &|z| to - z)
}

/// The faces of a cabin's side, as its rings are lofted: triangles, from
/// the ring points `i` (its foot, its top) of each ring to the next.
fn side_faces(rings: &[Vec<Vec3>], i: (usize, usize), side: f32) -> Vec<[Vec3; 3]> {
    let mut faces = Vec::new();
    for pair in rings.windows(2) {
        let [a, b, c, d] = [pair[0][i.0], pair[0][i.1], pair[1][i.1], pair[1][i.0]];
        // The loft goes round the ring: up the right side, down the left,
        // and cuts each side along another of its diagonals.
        let halves = if side > 0.0 {
            [[a, b, c], [a, c, d]]
        } else {
            [[b, a, d], [b, d, c]]
        };
        for face in halves {
            let [p, q, r] = face;
            if ((q.z - p.z) * (r.y - p.y) - (q.y - p.y) * (r.z - p.z)).abs() > 1e-5 {
                faces.push(face);
            }
        }
    }
    faces
}

/// The part of a polygon that is over a face of a car's side, seen from
/// the side, laid on it and `proud` of it.
fn laid_on(points: &[Vec3], face: &[Vec3; 3], side: f32, proud: f32) -> Vec<Vec3> {
    let across = |a: Vec3, b: Vec3, p: Vec3| (b.z - a.z) * (p.y - a.y) - (b.y - a.y) * (p.z - a.z);
    let way = across(face[0], face[1], face[2]).signum();
    let mut kept = points.to_vec();
    for k in 0..3 {
        let (a, b) = (face[k], face[(k + 1) % 3]);
        let within = |p: Vec3| across(a, b, p) * way;
        let mut cut = Vec::new();
        for j in 0..kept.len() {
            let (p, q) = (kept[j], kept[(j + 1) % kept.len()]);
            let (sp, sq) = (within(p), within(q));
            if sp >= 0.0 {
                cut.push(p);
            }
            if (sp >= 0.0) != (sq >= 0.0) {
                cut.push(p + (q - p) * (sp / (sp - sq)));
            }
        }
        kept = cut;
    }
    let mut normal = (face[1] - face[0]).cross(face[2] - face[0]).normalize();
    if normal.x * side < 0.0 {
        normal = -normal;
    }
    for p in &mut kept {
        p.x = face[0].x - ((p.y - face[0].y) * normal.y + (p.z - face[0].z) * normal.z) / normal.x;
        *p += normal * proud;
    }
    kept
}

/// The arch over a wheel on a car's side, behind the wheel: a ring of
/// dark, wider black plastic on an SUV.
#[allow(clippy::too_many_arguments)]
fn arch_over(
    kit: &mut Kit,
    shape: &Shape,
    side: f32,
    z: f32,
    r: f32,
    sill: f32,
    color: [f32; 4],
    wide: bool,
) {
    const PIECES: usize = 8;
    let (inner, outer) = (r + 0.025, r + if wide { 0.1 } else { 0.06 });
    let proud = if wide { 0.012 } else { 0.004 };
    // On the body's side wherever it is along the car.
    let point = |k: usize, radius: f32| {
        let a = PI * k as f32 / PIECES as f32;
        let at = z + a.cos() * radius;
        let [_, _, half] = body_at(shape, at);
        Vec3::new(side * (half + proud), r + a.sin() * radius, at)
    };
    for k in 0..PIECES {
        let quad = [
            point(k, inner),
            point(k + 1, inner),
            point(k + 1, outer),
            point(k, outer),
        ];
        if quad.iter().all(|p| p.y > sill - 0.05) {
            kit.poly(&quad, Vec3::X * side, color);
        }
    }
}

/// A car's wheel: its tyre, its rim, five spokes and its hub, on the
/// side `side` (its outer face out).
fn car_wheel(kit: &mut Kit, center: Vec3, r: f32, w: f32, side: f32, rim: [f32; 4]) {
    const SIDES: u32 = 12;
    let outer = center + Vec3::X * side * w / 2.0;
    let inner = center - Vec3::X * side * w / 2.0;
    let at = |x: Vec3, k: u32, radius: f32| {
        let a = k as f32 / SIDES as f32 * TAU;
        x + Vec3::new(0.0, a.sin() * radius, a.cos() * radius)
    };
    let tyre = rgb(TYRE);
    for k in 0..SIDES {
        let (a, b) = (at(outer, k, r), at(outer, k + 1, r));
        let (c, d) = (at(inner, k + 1, r), at(inner, k, r));
        let shade = mix(tyre, [0.0, 0.0, 0.0, 1.0], 0.15 * (k % 2) as f32);
        kit.tri_out(a, b, c, center, shade);
        kit.tri_out(a, c, d, center, shade);
    }
    let out = Vec3::X * side;
    let face = |radius: f32, lift: f32| -> Vec<Vec3> {
        (0..SIDES)
            .map(|k| at(outer + out * lift, k, radius))
            .collect()
    };
    kit.poly(&face(r, 0.0), out, tyre);
    kit.poly(&face(r * 0.66, 0.004), out, rim);
    // Five dark gaps between its spokes.
    let dark = mix(rim, [0.0, 0.0, 0.0, 1.0], 0.75);
    for spoke in 0..5 {
        let a = spoke as f32 / 5.0 * TAU + 0.3;
        let point = |angle: f32, radius: f32| {
            outer + out * 0.008 + Vec3::new(0.0, angle.sin() * radius, angle.cos() * radius)
        };
        kit.poly(
            &[
                point(a, r * 0.24),
                point(a + 0.42, r * 0.58),
                point(a + 0.85, r * 0.24),
            ],
            out,
            dark,
        );
    }
    kit.disc(
        outer + out * 0.012,
        r * 0.13,
        out,
        6,
        mix(rim, [0.0, 0.0, 0.0, 1.0], 0.3),
    );
}

/// A number plate standing at `center`, facing `out`: white, the blue
/// band on its left.
fn plate(kit: &mut Kit, center: Vec3, out: Vec3) {
    let right = Vec3::Y.cross(out).normalize_or(Vec3::X);
    let (w, h) = (0.26, 0.055);
    let corner = |x: f32, y: f32| center + right * x + Vec3::Y * y;
    kit.poly(
        &[corner(-w, -h), corner(w, -h), corner(w, h), corner(-w, h)],
        out,
        rgb(PLATE),
    );
    // Its band on the left of whoever reads it (`right` is their right).
    let (a, b) = (-w, -w + 0.05);
    let lift = out * 0.002;
    kit.poly(
        &[
            corner(a, -h) + lift,
            corner(b, -h) + lift,
            corner(b, h) + lift,
            corner(a, h) + lift,
        ],
        out,
        rgb(PLATE_BAND),
    );
}

/// Where the parts of a two-wheeler are.
struct Bike {
    /// The axles (z) and the wheels' radius and width, front and back.
    axles: [f32; 2],
    wheels: [[f32; 2]; 2],
    /// The top of its fork, where it turns.
    head: Vec3,
    /// Its headlamp, and its radius; its rear lamp.
    lamp: Vec3,
    lamp_r: f32,
    tail_lamp: Vec3,
    /// Its seat, from its front to its back (z), and its height.
    seat: [f32; 3],
    /// Where its handlebar's grips are (the right one).
    grip: Vec3,
    /// Where its rider sits, holds its shoulders and its head, and puts
    /// its knees and feet (right ones).
    hips: Vec3,
    shoulders: Vec3,
    head_at: Vec3,
    knee: Vec3,
    foot: Vec3,
}

impl Vehicle {
    fn bike(self) -> Bike {
        match self {
            Vehicle::Sport => Bike {
                axles: [-0.7, 0.68],
                wheels: [[0.31, 0.13], [0.31, 0.19]],
                head: Vec3::new(0.0, 0.92, -0.5),
                lamp: Vec3::new(0.0, 0.8, -0.95),
                lamp_r: 0.06,
                tail_lamp: Vec3::new(0.0, 0.98, 0.98),
                seat: [0.08, 0.5, 0.9],
                grip: Vec3::new(0.3, 0.92, -0.42),
                hips: Vec3::new(0.0, 1.02, 0.3),
                shoulders: Vec3::new(0.0, 1.36, -0.12),
                head_at: Vec3::new(0.0, 1.5, -0.26),
                knee: Vec3::new(0.2, 0.86, -0.1),
                foot: Vec3::new(0.17, 0.52, 0.25),
            },
            Vehicle::Scooter => Bike {
                axles: [-0.62, 0.58],
                wheels: [[0.22, 0.11], [0.22, 0.13]],
                head: Vec3::new(0.0, 1.0, -0.56),
                lamp: Vec3::new(0.0, 1.0, -0.64),
                lamp_r: 0.055,
                tail_lamp: Vec3::new(0.0, 0.74, 0.8),
                seat: [0.02, 0.62, 0.78],
                grip: Vec3::new(0.31, 1.04, -0.52),
                hips: Vec3::new(0.0, 0.92, 0.3),
                shoulders: Vec3::new(0.0, 1.46, 0.16),
                head_at: Vec3::new(0.0, 1.66, 0.12),
                knee: Vec3::new(0.15, 0.97, -0.16),
                foot: Vec3::new(0.13, 0.4, -0.2),
            },
            _ => Bike {
                axles: [-0.72, 0.7],
                wheels: [[0.31, 0.12], [0.31, 0.17]],
                head: Vec3::new(0.0, 0.96, -0.5),
                lamp: Vec3::new(0.0, 0.9, -0.64),
                lamp_r: 0.085,
                tail_lamp: Vec3::new(0.0, 0.88, 0.9),
                seat: [0.04, 0.56, 0.84],
                grip: Vec3::new(0.36, 1.04, -0.4),
                hips: Vec3::new(0.0, 0.96, 0.3),
                shoulders: Vec3::new(0.0, 1.46, 0.06),
                head_at: Vec3::new(0.0, 1.63, -0.02),
                knee: Vec3::new(0.18, 0.96, -0.12),
                foot: Vec3::new(0.16, 0.42, 0.14),
            },
        }
    }
}

/// A two-wheeler painted `paint`, its rider on it when `ridden`.
fn bike(kit: &mut Kit, vehicle: Vehicle, paint: [f32; 4], k: u32, lamps: bool, ridden: bool) {
    let b = vehicle.bike();
    let dark = rgb(0x1f2022);
    let metal = rgb(CHROME);
    let scooter = vehicle == Vehicle::Scooter;
    // Its wheels.
    for (n, &z) in b.axles.iter().enumerate() {
        let [r, w] = b.wheels[n];
        let rim = if scooter || dice(k, 220) < 0.5 {
            rgb(0x2b2d31)
        } else {
            rgb(ALLOY)
        };
        bike_wheel(kit, Vec3::new(0.0, r, z), r, w, rim);
    }
    let [rf, _] = b.wheels[0];
    let front_axle = Vec3::new(0.0, rf, b.axles[0]);
    let [rr, _] = b.wheels[1];
    let rear_axle = Vec3::new(0.0, rr, b.axles[1]);
    // The fork, from the front axle up to where it turns.
    for x in [-0.075f32, 0.075] {
        kit.rod(
            front_axle + Vec3::X * x,
            b.head + Vec3::X * x + Vec3::Y * 0.02,
            0.025,
            6,
            if scooter { dark } else { metal },
        );
    }
    // A mudguard over the front wheel.
    let guard = front_axle + Vec3::new(0.0, rf + 0.05, 0.02);
    kit.tilted(
        guard,
        Vec3::new(0.065, 0.012, rf * 0.75),
        Quat::from_rotation_x(0.25),
        if scooter { paint } else { dark },
    );
    // The handlebar, its grips and its mirrors.
    let g = b.grip;
    kit.rod(
        Vec3::new(-g.x, g.y, g.z),
        Vec3::new(g.x, g.y, g.z),
        0.014,
        4,
        dark,
    );
    for side in [-1.0f32, 1.0] {
        kit.rod(
            Vec3::new(side * (g.x - 0.1), g.y, g.z),
            Vec3::new(side * (g.x + 0.02), g.y, g.z),
            0.022,
            6,
            rgb(0x111214),
        );
        let stalk = Vec3::new(side * (g.x - 0.12), g.y, g.z + 0.02);
        let mirror = stalk + Vec3::new(side * 0.06, 0.2, -0.02);
        kit.rod(stalk, mirror, 0.008, 3, dark);
        kit.block(mirror, Vec3::new(0.055, 0.035, 0.012), dark);
    }
    match vehicle {
        Vehicle::Scooter => scooter_body(kit, &b, paint, k),
        Vehicle::Sport => sport_body(kit, &b, paint, k),
        _ => roadster_body(kit, &b, paint, k),
    }
    // Its brakes: a disc each side of the front wheel, one on the right
    // of the rear, each with its caliper.
    for (n, sides) in [(0usize, &[-1.0f32, 1.0][..]), (1, &[1.0f32][..])] {
        let [r, w] = b.wheels[n];
        let axle = Vec3::new(0.0, r, b.axles[n]);
        for &side in sides {
            let out = Vec3::X * side;
            let at = axle + out * (w / 2.0 + 0.022);
            kit.disc(at, r * 0.5, out, 10, rgb(CHROME));
            kit.disc(at + out * 0.003, r * 0.18, out, 6, rgb(0x55585e));
            kit.block(
                at + Vec3::new(0.0, r * 0.38, if n == 0 { 0.12 } else { -0.12 }),
                Vec3::new(0.018, 0.04, 0.05),
                if scooter { dark } else { rgb(0x8a6a2a) },
            );
        }
    }
    // Its chain, on its left, and the sprocket it turns.
    if !scooter {
        let [r, w] = b.wheels[1];
        let x = -(w / 2.0 + 0.03);
        kit.rod(
            Vec3::new(x, r + 0.1, b.axles[1] - 0.6),
            Vec3::new(x, r + 0.02, b.axles[1]),
            0.014,
            4,
            dark,
        );
        kit.disc(
            Vec3::new(x - 0.002, r, b.axles[1]),
            r * 0.4,
            Vec3::NEG_X,
            10,
            rgb(0x3a3c40),
        );
    }
    // The swingarm, from the frame to the rear axle.
    for x in [-0.09f32, 0.09] {
        kit.rod(
            Vec3::new(x, rr + 0.14, b.axles[1] - 0.55),
            rear_axle + Vec3::X * x,
            0.028,
            4,
            if scooter { rgb(ENGINE) } else { dark },
        );
    }
    // A mudguard over the rear wheel, the plate on it.
    kit.tilted(
        rear_axle + Vec3::new(0.0, rr + 0.1, 0.12),
        Vec3::new(0.07, 0.012, 0.14),
        Quat::from_rotation_x(-0.5),
        dark,
    );
    let plate_at = Vec3::new(0.0, rr + 0.32, b.axles[1] + 0.2);
    kit.poly(
        &[
            plate_at + Vec3::new(-0.1, -0.07, 0.0),
            plate_at + Vec3::new(0.1, -0.07, 0.0),
            plate_at + Vec3::new(0.1, 0.07, 0.0),
            plate_at + Vec3::new(-0.1, 0.07, 0.0),
        ],
        Vec3::Z,
        rgb(PLATE),
    );
    kit.poly(
        &[
            plate_at + Vec3::new(-0.1, -0.07, 0.002),
            plate_at + Vec3::new(-0.08, -0.07, 0.002),
            plate_at + Vec3::new(-0.08, 0.07, 0.002),
            plate_at + Vec3::new(-0.1, 0.07, 0.002),
        ],
        Vec3::Z,
        rgb(PLATE_BAND),
    );
    // Its lamps, painted on when it stands.
    if lamps {
        kit.disc(
            b.lamp + Vec3::Z * -0.002,
            b.lamp_r,
            Vec3::NEG_Z,
            8,
            rgb(LAMP),
        );
        let t = b.tail_lamp + Vec3::Z * 0.002;
        kit.poly(
            &[
                t + Vec3::new(-0.06, -0.025, 0.0),
                t + Vec3::new(0.06, -0.025, 0.0),
                t + Vec3::new(0.06, 0.025, 0.0),
                t + Vec3::new(-0.06, 0.025, 0.0),
            ],
            Vec3::Z,
            rgb(TAIL),
        );
    }
    // Indicators, amber, at its corners.
    for side in [-1.0f32, 1.0] {
        kit.block(
            b.lamp + BIKE_INDICATOR[0] * Vec3::new(side, 1.0, 1.0) + Vec3::X * side * b.lamp_r,
            Vec3::new(0.025, 0.02, 0.03),
            rgb(AMBER),
        );
        kit.block(
            b.tail_lamp + BIKE_INDICATOR[1] * Vec3::new(side, 1.0, 1.0),
            Vec3::new(0.025, 0.02, 0.03),
            rgb(AMBER),
        );
    }
    if ridden {
        rider(kit, &b, k);
    } else if !scooter {
        // Its side stand, on its left: its foot on the ground once the
        // bike leans on it (`draw`).
        kit.rod(
            Vec3::new(-0.1, 0.3, 0.0),
            Vec3::new(-0.27, 0.27 * STAND_LEAN.tan(), 0.1),
            0.015,
            4,
            dark,
        );
    } else {
        // Its stand, under its middle.
        for x in [-0.12f32, 0.12] {
            kit.rod(
                Vec3::new(x, 0.25, 0.05),
                Vec3::new(x, 0.0, 0.15),
                0.015,
                4,
                dark,
            );
        }
    }
}

/// A two-wheeler's wheel: its tyre, a rim on each side and its hub.
fn bike_wheel(kit: &mut Kit, center: Vec3, r: f32, w: f32, rim: [f32; 4]) {
    const SIDES: u32 = 14;
    let at = |x: f32, k: u32, radius: f32| {
        let a = k as f32 / SIDES as f32 * TAU;
        center + Vec3::new(x, a.sin() * radius, a.cos() * radius)
    };
    let tyre = rgb(TYRE);
    let half = w / 2.0;
    for k in 0..SIDES {
        let (a, b) = (at(half, k, r), at(half, k + 1, r));
        let (c, d) = (at(-half, k + 1, r), at(-half, k, r));
        kit.tri_out(a, b, c, center, tyre);
        kit.tri_out(a, c, d, center, tyre);
    }
    for side in [-1.0f32, 1.0] {
        let out = Vec3::X * side;
        let face = |radius: f32, lift: f32| -> Vec<Vec3> {
            (0..SIDES)
                .map(|k| at(side * (half + lift), k, radius))
                .collect()
        };
        kit.poly(&face(r, 0.0), out, tyre);
        kit.poly(&face(r * 0.74, 0.004), out, rim);
        kit.poly(
            &face(r * 0.5, 0.008),
            out,
            mix(rim, [0.0, 0.0, 0.0, 1.0], 0.65),
        );
        kit.disc(center + out * (half + 0.014), r * 0.12, out, 6, rgb(CHROME));
    }
}

/// A roadster's own parts: its round lamp, its tank, its seat, its tail,
/// its engine out in the open, its frame and its exhaust.
fn roadster_body(kit: &mut Kit, b: &Bike, paint: [f32; 4], _k: u32) {
    let dark = rgb(0x1f2022);
    // The lamp in its shell, the clocks above it.
    kit.rod(b.lamp + Vec3::Z * 0.1, b.lamp, b.lamp_r + 0.01, 8, dark);
    kit.block(
        b.lamp + Vec3::new(0.0, 0.12, 0.08),
        Vec3::new(0.07, 0.03, 0.04),
        dark,
    );
    // The tank: wide at its knees, narrow at its front.
    let ring = |z: f32, low: f32, high: f32, half: f32| {
        vec![
            Vec3::new(-half * 0.7, low, z),
            Vec3::new(half * 0.7, low, z),
            Vec3::new(half, (low + high) / 2.0, z),
            Vec3::new(half * 0.6, high, z),
            Vec3::new(-half * 0.6, high, z),
            Vec3::new(-half, (low + high) / 2.0, z),
        ]
    };
    let tank = [
        ring(-0.45, 0.82, 0.98, 0.1),
        ring(-0.3, 0.74, 1.02, 0.16),
        ring(-0.08, 0.74, 1.0, 0.17),
        ring(0.08, 0.78, 0.9, 0.13),
    ];
    kit.loft(
        &tank,
        true,
        &|_, j| {
            Some(if j == 3 {
                mix(paint, [1.0; 4], 0.15)
            } else {
                paint
            })
        },
        paint,
    );
    seat(kit, b);
    // Its tail, up behind the seat.
    let tail = [
        ring(b.seat[1] - 0.04, 0.8, b.seat[2], 0.1),
        ring(b.tail_lamp.z - 0.02, 0.84, b.tail_lamp.y + 0.04, 0.06),
    ];
    kit.loft(&tail, true, &|_, _| Some(paint), paint);
    engine(kit, b);
    // Its radiator, in front of the engine.
    kit.tilted(
        Vec3::new(0.0, 0.66, b.head.z + 0.22),
        Vec3::new(0.15, 0.13, 0.025),
        Quat::from_rotation_x(-0.25),
        rgb(0x2b2d31),
    );
    // The frame, from where the fork turns down to the swingarm.
    for x in [-0.1f32, 0.1] {
        kit.rod(
            b.head + Vec3::new(x * 0.5, -0.05, 0.06),
            Vec3::new(x, 0.52, 0.18),
            0.024,
            4,
            dark,
        );
    }
    // The exhaust, on its right.
    kit.rod(
        Vec3::new(0.08, 0.38, -0.2),
        Vec3::new(0.18, 0.4, 0.25),
        0.035,
        6,
        rgb(CHROME),
    );
    kit.rod(
        Vec3::new(0.18, 0.4, 0.25),
        Vec3::new(0.2, 0.5, 0.65),
        0.06,
        8,
        rgb(0x6b6f77),
    );
}

/// A sports bike's own parts: its fairing round its front, its screen,
/// two small lamps, its tank, its seat high behind, its tail.
fn sport_body(kit: &mut Kit, b: &Bike, paint: [f32; 4], k: u32) {
    let second = pick(&[0xf2f0ea, 0x16171a, 0xb9bcc2], k, 221);
    let ring = |z: f32, low: f32, high: f32, half: f32| {
        vec![
            Vec3::new(-half * 0.5, low, z),
            Vec3::new(half * 0.5, low, z),
            Vec3::new(half, low + (high - low) * 0.35, z),
            Vec3::new(half * 0.85, low + (high - low) * 0.8, z),
            Vec3::new(half * 0.4, high, z),
            Vec3::new(-half * 0.4, high, z),
            Vec3::new(-half * 0.85, low + (high - low) * 0.8, z),
            Vec3::new(-half, low + (high - low) * 0.35, z),
        ]
    };
    // The fairing, from its nose back past the engine.
    let fairing = [
        ring(-1.0, 0.74, 0.86, 0.06),
        ring(-0.82, 0.6, 1.0, 0.2),
        ring(-0.5, 0.42, 1.0, 0.25),
        ring(-0.15, 0.34, 0.86, 0.23),
        ring(0.12, 0.38, 0.7, 0.16),
    ];
    kit.loft(
        &fairing,
        true,
        &|s, j| match (s, j) {
            (_, 0) => None,
            (2 | 3, 2 | 7) => Some(second),
            _ => Some(paint),
        },
        paint,
    );
    // Its screen, tinted.
    kit.sheet(
        &[
            Vec3::new(-0.16, 1.0, -0.82),
            Vec3::new(0.16, 1.0, -0.82),
            Vec3::new(0.12, 1.13, -0.6),
            Vec3::new(-0.12, 1.13, -0.6),
        ],
        Vec3::new(0.0, 0.8, -0.6).normalize(),
        rgb(0x2a3440),
    );
    // Its two lamps, either side of its nose.
    for side in [-1.0f32, 1.0] {
        kit.poly(
            &[
                Vec3::new(side * 0.03, 0.78, -0.97),
                Vec3::new(side * 0.15, 0.82, -0.86),
                Vec3::new(side * 0.15, 0.88, -0.86),
                Vec3::new(side * 0.03, 0.84, -0.97),
            ],
            Vec3::new(side * 0.4, 0.0, -1.0).normalize(),
            rgb(0x2b2f36),
        );
    }
    // The tank.
    let tank = |z: f32, low: f32, high: f32, half: f32| {
        vec![
            Vec3::new(-half, low, z),
            Vec3::new(half, low, z),
            Vec3::new(half * 0.7, high, z),
            Vec3::new(-half * 0.7, high, z),
        ]
    };
    kit.loft(
        &[
            tank(-0.42, 0.88, 1.04, 0.12),
            tank(-0.2, 0.84, 1.08, 0.17),
            tank(0.06, 0.84, 0.96, 0.15),
        ],
        true,
        &|_, _| Some(paint),
        paint,
    );
    seat(kit, b);
    // The tail, high and pointed.
    kit.loft(
        &[
            ring(b.seat[1] - 0.05, 0.76, b.seat[2] + 0.02, 0.13),
            ring(0.75, 0.86, 1.02, 0.09),
            ring(b.tail_lamp.z + 0.02, 0.94, 1.02, 0.03),
        ],
        true,
        &|_, j| Some(if j == 2 || j == 7 { second } else { paint }),
        paint,
    );
    engine(kit, b);
    // The exhaust, short, under its right.
    kit.rod(
        Vec3::new(0.06, 0.3, -0.25),
        Vec3::new(0.16, 0.36, 0.3),
        0.035,
        6,
        rgb(0x6b6f77),
    );
    kit.rod(
        Vec3::new(0.16, 0.36, 0.3),
        Vec3::new(0.2, 0.46, 0.55),
        0.065,
        6,
        rgb(0x2b2d31),
    );
}

/// A scooter's own parts: its shield, its floor, its body round its
/// engine behind, its seat, a top box on some, its lamp in its handlebar.
fn scooter_body(kit: &mut Kit, b: &Bike, paint: [f32; 4], k: u32) {
    let dark = rgb(0x2b2d31);
    // The shield in front of the rider's legs.
    let shield = |z: f32, low: f32, high: f32, half: f32| {
        vec![
            Vec3::new(-half, low, z),
            Vec3::new(half, low, z),
            Vec3::new(half * 0.75, high, z),
            Vec3::new(-half * 0.75, high, z),
        ]
    };
    kit.loft(
        &[
            shield(-0.66, 0.3, 0.98, 0.2),
            shield(-0.5, 0.3, 0.96, 0.24),
            shield(-0.4, 0.34, 0.9, 0.2),
        ],
        true,
        &|_, _| Some(paint),
        paint,
    );
    // The cover of its handlebar, its lamp in front.
    kit.block(
        Vec3::new(0.0, b.grip.y, b.grip.z - 0.06),
        Vec3::new(0.18, 0.06, 0.09),
        paint,
    );
    kit.block(
        Vec3::new(0.0, b.grip.y + 0.07, b.grip.z - 0.02),
        Vec3::new(0.08, 0.02, 0.05),
        dark,
    );
    // The floor.
    kit.block(
        Vec3::new(0.0, 0.33, -0.18),
        Vec3::new(0.17, 0.035, 0.27),
        dark,
    );
    // The body round its engine, under the seat.
    let ring = |z: f32, low: f32, high: f32, half: f32| {
        vec![
            Vec3::new(-half * 0.8, low, z),
            Vec3::new(half * 0.8, low, z),
            Vec3::new(half, (low + high) * 0.5, z),
            Vec3::new(half * 0.8, high, z),
            Vec3::new(-half * 0.8, high, z),
            Vec3::new(-half, (low + high) * 0.5, z),
        ]
    };
    kit.loft(
        &[
            ring(0.05, 0.3, 0.6, 0.15),
            ring(0.3, 0.36, 0.7, 0.21),
            ring(0.62, 0.42, 0.74, 0.19),
            ring(0.84, 0.6, 0.74, 0.1),
        ],
        true,
        &|_, _| Some(paint),
        paint,
    );
    seat(kit, b);
    // The engine and its exhaust by the rear wheel, on the right.
    kit.block(
        Vec3::new(-0.08, 0.3, 0.38),
        Vec3::new(0.07, 0.1, 0.22),
        rgb(ENGINE),
    );
    kit.rod(
        Vec3::new(0.12, 0.24, 0.2),
        Vec3::new(0.15, 0.32, 0.62),
        0.045,
        6,
        rgb(0x6b6f77),
    );
    // A tall screen on some, smoked.
    if dice(k, 223) < 0.4 {
        kit.sheet(
            &[
                Vec3::new(-0.2, b.grip.y + 0.05, b.grip.z - 0.12),
                Vec3::new(0.2, b.grip.y + 0.05, b.grip.z - 0.12),
                Vec3::new(0.17, b.grip.y + 0.42, b.grip.z - 0.02),
                Vec3::new(-0.17, b.grip.y + 0.42, b.grip.z - 0.02),
            ],
            Vec3::new(0.0, 0.3, -1.0).normalize(),
            rgb(0x2a3440),
        );
    }
    // A top box on some.
    if dice(k, 222) < 0.45 {
        kit.block(
            Vec3::new(0.0, 0.93, 0.78),
            Vec3::new(0.19, 0.13, 0.17),
            rgb(0x2b2d31),
        );
    }
}

/// A seat, black, along the bike.
fn seat(kit: &mut Kit, b: &Bike) {
    let [from, to, y] = b.seat;
    let ring = |z: f32, h: f32, half: f32| {
        vec![
            Vec3::new(-half, y - h, z),
            Vec3::new(half, y - h, z),
            Vec3::new(half * 0.8, y, z),
            Vec3::new(-half * 0.8, y, z),
        ]
    };
    kit.loft(
        &[
            ring(from, 0.08, 0.1),
            ring((from + to) / 2.0, 0.08, 0.15),
            ring(to, 0.06, 0.12),
        ],
        true,
        &|_, _| Some(rgb(SEAT)),
        rgb(SEAT),
    );
}

/// An engine in the frame: its block, its cylinders, finned, and its
/// case.
fn engine(kit: &mut Kit, b: &Bike) {
    let z = (b.axles[0] + b.axles[1]) / 2.0 - 0.1;
    kit.block(
        Vec3::new(0.0, 0.45, z + 0.05),
        Vec3::new(0.16, 0.13, 0.2),
        rgb(ENGINE),
    );
    kit.tilted(
        Vec3::new(0.0, 0.66, z - 0.14),
        Vec3::new(0.14, 0.12, 0.1),
        Quat::from_rotation_x(0.35),
        rgb(0x55585e),
    );
    for fin in 0..3 {
        kit.tilted(
            Vec3::new(0.0, 0.6 + fin as f32 * 0.06, z - 0.12 - fin as f32 * 0.02),
            Vec3::new(0.16, 0.008, 0.11),
            Quat::from_rotation_x(0.35),
            rgb(0x6b6f77),
        );
    }
    kit.block(
        Vec3::new(0.17, 0.42, z + 0.05),
        Vec3::new(0.012, 0.08, 0.08),
        rgb(CHROME),
    );
}

/// A rider on its two-wheeler, as it is ridden: in a helmet, its jacket,
/// its gloves on the grips, its boots on the pegs or the floor.
fn rider(kit: &mut Kit, b: &Bike, k: u32) {
    let jacket = pick(&COATS, k, 230);
    let jacket = mix(jacket, rgb(0x23262b), 0.35);
    let trousers = pick(&TROUSERS, k, 231);
    let helmet = pick(&HELMETS, k, 232);
    let black = rgb(0x1b1c1f);
    // Its body, from its hips to its shoulders: its seat in its
    // trousers, its jacket, wider at the shoulders.
    let (hips, shoulders) = (b.hips, b.shoulders);
    let back = (shoulders - hips).normalize();
    let tilt = Quat::from_rotation_arc(Vec3::Y, back);
    let length = (shoulders - hips).length();
    kit.tilted(hips, Vec3::new(0.16, 0.1, 0.13), tilt, trousers);
    kit.tilted(
        hips + back * (length * 0.45),
        Vec3::new(0.16, length * 0.4, 0.11),
        tilt,
        jacket,
    );
    kit.tilted(
        shoulders - back * 0.05,
        Vec3::new(0.2, 0.07, 0.12),
        tilt,
        jacket,
    );
    // Its head in its helmet, the visor dark in front.
    let helmet_at = b.head_at;
    let center = kit.p(helmet_at);
    kit.m.icosahedron(
        center,
        Vec3::new(0.14, 0.15, 0.16),
        helmet,
        mix(helmet, [1.0; 4], 0.25),
    );
    let ahead = (Vec3::new(0.0, 0.0, -1.0) + back * 0.25).normalize();
    kit.tilted(
        helmet_at + ahead * 0.12 + Vec3::Y * 0.01,
        Vec3::new(0.09, 0.045, 0.03),
        Quat::from_rotation_arc(Vec3::NEG_Z, ahead),
        rgb(0x15181c),
    );
    for side in [-1.0f32, 1.0] {
        let flip = |p: Vec3| Vec3::new(p.x * side, p.y, p.z);
        // Its arm, from its shoulder to the grip, the glove on it.
        let shoulder = shoulders + Vec3::X * side * 0.2 - back * 0.04;
        let elbow = (shoulder + flip(b.grip)) / 2.0 + Vec3::new(side * 0.08, -0.05, 0.0);
        kit.rod(shoulder, elbow, 0.055, 4, jacket);
        kit.rod(elbow, flip(b.grip), 0.048, 4, jacket);
        kit.block(
            flip(b.grip) + Vec3::Y * 0.01,
            Vec3::new(0.05, 0.045, 0.05),
            black,
        );
        // Its leg: from its hip to its knee, its shin down to its foot,
        // its boot.
        let hip = hips + Vec3::X * side * 0.12;
        kit.rod(hip, flip(b.knee), 0.075, 4, trousers);
        kit.rod(flip(b.knee), flip(b.foot), 0.06, 4, trousers);
        kit.block(
            flip(b.foot) + Vec3::new(0.0, 0.02, -0.06),
            Vec3::new(0.05, 0.05, 0.12),
            black,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(vehicle: Vehicle, k: u32, lamps: bool, ridden: bool) -> FlatMesh {
        let mut m = FlatMesh::new();
        draw(
            &mut m,
            Vec3::ZERO,
            Quat::IDENTITY,
            vehicle,
            k,
            lamps,
            ridden,
        );
        m
    }

    #[test]
    fn each_vehicle_has_its_indicators_at_its_corners_in_front_and_behind() {
        for vehicle in Vehicle::ALL {
            let body = drawn(vehicle, 0, false, vehicle.two_wheels());
            let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
            for p in body.corners() {
                low = low.min(p);
                high = high.max(p);
            }
            let [left, right] = indicators_of(vehicle);
            for (mesh, side) in [(&left, -1.0f32), (&right, 1.0)] {
                assert!(mesh.triangle_count() >= 4, "{vehicle:?}");
                let (mut ahead, mut behind) = (false, false);
                for p in mesh.corners() {
                    // On its own side, within the vehicle, off the ground.
                    assert!(p.x * side > 0.0, "{vehicle:?} {p}");
                    assert!(p.x.abs() <= vehicle.half().x + 0.01, "{vehicle:?} {p}");
                    assert!(p.y > 0.3 && p.y < high.y, "{vehicle:?} {p}");
                    assert!(p.z > low.z - 0.05 && p.z < high.z + 0.05, "{vehicle:?} {p}");
                    ahead |= p.z < 0.0;
                    behind |= p.z > 0.0;
                }
                assert!(ahead && behind, "{vehicle:?}");
            }
        }
    }

    /// Writes each vehicle as it drives, its lamps and its indicators,
    /// for a look outside the game: a line a triangle, its nine
    /// coordinates then its colour, in `$VEHICLES/<vehicle>.txt`.
    /// `VEHICLES=dir cargo test -p rustine-game vehicles_to_look_at --
    /// --ignored`.
    #[test]
    #[ignore]
    fn vehicles_to_look_at() {
        use std::fmt::Write as _;
        let Ok(dir) = std::env::var("VEHICLES") else {
            return;
        };
        std::fs::create_dir_all(&dir).unwrap();
        for vehicle in Vehicle::ALL {
            let mut out = String::new();
            let mut write = |mesh: &FlatMesh, paint: Option<[f32; 3]>| {
                for (corners, colour) in mesh.faces() {
                    let c = paint.unwrap_or([colour[0], colour[1], colour[2]]);
                    for p in corners {
                        let _ = write!(out, "{} {} {} ", p.x, p.y, p.z);
                    }
                    let _ = writeln!(out, "{} {} {}", c[0], c[1], c[2]);
                }
            };
            write(&drawn(vehicle, 0, false, vehicle.two_wheels()), None);
            let [front, rear] = lamps_of(vehicle);
            write(&front, Some([1.0, 0.95, 0.8]));
            write(&rear, Some([0.9, 0.05, 0.05]));
            // Its right ones flashing.
            let [_, right] = indicators_of(vehicle);
            write(&right, Some([1.0, 0.75, 0.0]));
            std::fs::write(format!("{dir}/{vehicle:?}.txt"), out).unwrap();
        }
    }

    #[test]
    fn each_vehicle_stands_on_its_wheels_within_its_size() {
        for vehicle in Vehicle::ALL {
            for k in 0..vehicle.looks() {
                let m = drawn(vehicle, k, true, vehicle.two_wheels());
                assert!(m.triangle_count() > 150, "{vehicle:?}");
                let half = vehicle.half();
                let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
                for p in m.corners() {
                    low = low.min(p);
                    high = high.max(p);
                }
                // On the ground, never in it.
                assert!(low.y.abs() < 0.01, "{vehicle:?} {low}");
                // As long as it says; as wide, but for its mirrors.
                let slack = if vehicle.two_wheels() { 0.08 } else { 0.2 };
                assert!(
                    high.z <= half.y + 0.06 && -low.z <= half.y + 0.06,
                    "{vehicle:?} {low} {high}"
                );
                assert!(
                    high.z > half.y - 0.15 && -low.z > half.y - 0.15,
                    "{vehicle:?} {low} {high}"
                );
                assert!(
                    high.x <= half.x + slack && -low.x <= half.x + slack,
                    "{vehicle:?} {high}"
                );
            }
        }
    }

    #[test]
    fn each_fits_where_cars_park_and_pass() {
        for vehicle in Vehicle::ALL {
            let half = vehicle.half();
            // Its widest, its wheels' faces (`car_wheel`) out of its body.
            assert!(half.x + 0.02 <= crate::life::CAR_HALF_M.x, "{vehicle:?}");
            assert!(half.y <= crate::life::CAR_HALF_M.y, "{vehicle:?}");
            let m = drawn(vehicle, 0, true, false);
            let widest = m
                .corners()
                .filter(|p| p.y < 0.75)
                .map(|p| p.x.abs())
                .fold(0.0f32, f32::max);
            assert!(widest <= half.x + 0.02, "{vehicle:?} {widest}");
        }
    }

    #[test]
    fn the_cars_are_of_their_sizes_and_shapes() {
        let height = |vehicle: Vehicle| {
            drawn(vehicle, 0, true, false)
                .corners()
                .map(|p| p.y)
                .fold(f32::MIN, f32::max)
        };
        // A coupé is the lowest, a van the highest, an SUV higher than a
        // saloon; a small car shorter than all.
        assert!(height(Vehicle::Coupe) < 1.35);
        assert!(height(Vehicle::Van) > 1.9);
        assert!(height(Vehicle::Suv) > height(Vehicle::Saloon) + 0.15);
        let cars = &Vehicle::ALL[..7];
        assert!(cars.iter().all(|v| v.half().y >= Vehicle::City.half().y));
        // A van has no glass behind its front doors on its sides.
        let glass_behind = |vehicle: Vehicle| {
            drawn(vehicle, 0, true, false)
                .faces()
                .filter(|(corners, color)| {
                    (0..3).all(|c| (color[c] - rgb(GLASS)[c]).abs() < 1e-4)
                        && corners.iter().all(|p| p.x.abs() > 0.6 && p.z > 0.2)
                })
                .count()
        };
        assert_eq!(glass_behind(Vehicle::Van), 0);
        assert!(glass_behind(Vehicle::Hatch) > 0);
    }

    #[test]
    fn no_paint_covers_the_glass_of_a_cars_sides() {
        // Seen from the side, nothing painted lies over the glass but the
        // pillars between its windows, which stand proud of it.
        let over = |[a, b, c]: [Vec3; 3], y: f32, z: f32| -> Option<f32> {
            let area = (b.z - a.z) * (c.y - a.y) - (b.y - a.y) * (c.z - a.z);
            if area.abs() < 1e-6 {
                return None;
            }
            let v = ((z - a.z) * (c.y - a.y) - (y - a.y) * (c.z - a.z)) / area;
            let w = ((b.z - a.z) * (y - a.y) - (b.y - a.y) * (z - a.z)) / area;
            (v >= 0.0 && w >= 0.0 && v + w <= 1.0)
                .then_some(a.x + (b.x - a.x) * v + (c.x - a.x) * w)
        };
        for vehicle in Vehicle::ALL.into_iter().filter(|v| !v.two_wheels()) {
            let shape = vehicle.shape().unwrap();
            let mesh = drawn(vehicle, 0, false, false);
            let faces: Vec<_> = mesh.faces().collect();
            let is_glass = |c: &[f32; 4]| (0..3).all(|k| (c[k] - rgb(GLASS)[k]).abs() < 1e-4);
            for side in [-1.0f32, 1.0] {
                let mut seen = 0;
                for (corners, _) in faces.iter().filter(|(corners, colour)| {
                    let n = (corners[1] - corners[0])
                        .cross(corners[2] - corners[0])
                        .normalize_or_zero();
                    is_glass(colour) && n.x.abs() > 0.8 && corners.iter().all(|p| p.x * side > 0.3)
                }) {
                    for (u, v) in [(0.33, 0.33), (0.1, 0.1), (0.8, 0.1), (0.1, 0.8)] {
                        let p = corners[0]
                            + (corners[1] - corners[0]) * u
                            + (corners[2] - corners[0]) * v;
                        // Not a pillar's, nor the mirror's.
                        if shape.doors.iter().any(|z| (z - p.z).abs() < 0.06)
                            || p.z < shape.cabin[0][0] + 0.35
                        {
                            continue;
                        }
                        seen += 1;
                        for (other, colour) in &faces {
                            if is_glass(colour) {
                                continue;
                            }
                            if let Some(x) = over(*other, p.y, p.z) {
                                assert!(
                                    x * side < p.x * side,
                                    "{vehicle:?}: paint over the glass at {p}"
                                );
                            }
                        }
                    }
                }
                assert!(seen > 0, "{vehicle:?} has no glass on its side {side}");
            }
        }
    }

    #[test]
    fn the_lamps_that_shine_are_where_the_lamps_are() {
        for vehicle in Vehicle::ALL {
            let [front, rear] = lamps_of(vehicle);
            let half = vehicle.half();
            assert!(front.triangle_count() > 0 && rear.triangle_count() > 0);
            assert!(front.corners().all(|p| p.z < -half.y * 0.5), "{vehicle:?}");
            assert!(rear.corners().all(|p| p.z > half.y * 0.5), "{vehicle:?}");
            // Its headlight shines from in front of it.
            let light = vehicle.headlight();
            assert!(
                light.z < -half.y * 0.5 && light.y > 0.4,
                "{vehicle:?} {light}"
            );
        }
    }

    #[test]
    fn the_roads_have_every_kind_as_common_as_it_is() {
        let mut counts = [0u32; 10];
        for seed in 0..20_000 {
            counts[Vehicle::of(seed).index()] += 1;
        }
        for vehicle in Vehicle::ALL {
            let share = counts[vehicle.index()] as f32 / 200.0;
            assert!(
                (share - vehicle.share() as f32).abs() < 1.5,
                "{vehicle:?} {share}"
            );
        }
        assert!((0..2000).all(|seed| !Vehicle::car_of(seed).two_wheels()));
        // A motorbike leans on its stand, a ridden one carries its rider.
        let parked = drawn(Vehicle::Roadster, 1, true, false);
        let ridden = drawn(Vehicle::Roadster, 1, false, true);
        let top = |m: &FlatMesh| m.corners().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!(
            top(&ridden) > 1.6 && top(&parked) < 1.4,
            "{} {}",
            top(&ridden),
            top(&parked)
        );
    }
}
