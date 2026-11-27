//! The cars of a route, as `rustine_game::traffic` drives them: on the
//! other roads, and on the rider's by its rules (`manners`). Each is
//! drawn from the shared meshes of its vehicle (`life::Models`), its
//! lamps on, its indicators flashing on the side it says
//! (`Car::indicates`); a two-wheeler leans into its bends as it rides
//! them.

use glam::{Affine3A, Quat, Vec3};
use godot::classes::{MeshInstance3D, Node3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::night::HEADLIGHTS_FROM;
use rustine_game::ride::looking_to;
use rustine_game::traffic::{Car, Network, Rider, Turn};

use crate::convert::{quaternion, vector};
use crate::life::{Models, part};

/// How far a two-wheeler leans into a bend at most, radians.
const MOST_LEAN: f32 = 0.6;
/// How often an indicator flashes, a second: on half of each.
const FLASHES_HZ: f32 = 1.5;

pub struct Traffic {
    pub root: Gd<Node3D>,
    network: Network,
    /// Each car, its node, how it is turned now and how it leans (a
    /// two-wheeler), and where it was drawn last.
    cars: Vec<Shown>,
    /// Seconds, for the indicators' flashes.
    clock: f32,
}

struct Shown {
    car: Car,
    node: Gd<Node3D>,
    /// Its indicators, left and right: shown while they flash.
    indicators: [Gd<MeshInstance3D>; 2],
    turn: Quat,
    lean: f32,
    last: Option<Vec3>,
}

impl Traffic {
    /// The cars of a route, set out on its roads (`network`).
    pub fn of(network: Network, cars: Vec<Car>, models: &Models) -> Self {
        let mut root = Node3D::new_alloc();
        let cars = cars
            .into_iter()
            .map(|car| {
                let mut node = Node3D::new_alloc();
                let n = car.vehicle.index();
                let looks = &models.vehicles[n];
                let body = &looks[car.seed as usize % looks.len()];
                part(&mut node, body, &models.material, true);
                let [front, rear] = &models.vehicle_lamps[n];
                part(&mut node, front, &models.lamp.0, false);
                part(&mut node, rear, &models.rear_lamp.0, false);
                let indicators = [0, 1].map(|side| {
                    let mut lamp = part(
                        &mut node,
                        &models.vehicle_indicators[n][side],
                        &models.indicator.0,
                        false,
                    );
                    lamp.set_visible(false);
                    lamp
                });
                root.add_child(&node);
                Shown {
                    car,
                    node,
                    indicators,
                    turn: Quat::IDENTITY,
                    lean: 0.0,
                    last: None,
                }
            })
            .collect();
        Self {
            root,
            network,
            cars,
            clock: 0.0,
        }
    }

    /// A frame of `dt` seconds later, the rider where it is on the road
    /// (none outside a ride).
    pub fn drive(&mut self, riders: &[Rider], dt: f32) {
        let mut all: Vec<&mut Car> = self.cars.iter_mut().map(|shown| &mut shown.car).collect();
        self.network.step(&mut all, riders, dt);
        self.clock = (self.clock + dt).rem_euclid(1000.0);
        let flash = (self.clock * FLASHES_HZ).fract() < 0.5;
        for one in &mut self.cars {
            let side = one.car.indicates();
            for (lamp, turn) in one.indicators.iter_mut().zip([Turn::Left, Turn::Right]) {
                let lit = flash && side == Some(turn);
                if lamp.is_visible() != lit {
                    lamp.set_visible(lit);
                }
            }
            let Some(at) = one.car.shown else {
                one.last = None;
                continue;
            };
            let facing = looking_to(one.car.forward, Vec3::Y);
            let before = one.turn;
            one.turn = one.turn.slerp(facing, 1.0 - (-3.5 * dt).exp());
            let mut drawn = one.turn;
            if one.car.vehicle.two_wheels() && dt > 1e-4 {
                // Into the bend, as far as its speed round it asks:
                // leaning left (about its forward axis) as it turns left.
                let (from, to) = (
                    (before * Vec3::NEG_Z).with_y(0.0),
                    (one.turn * Vec3::NEG_Z).with_y(0.0),
                );
                let yaw = from.cross(to).y.atan2(from.dot(to)) / dt;
                let speed = one.last.map_or(0.0, |last| last.distance(at) / dt);
                let wanted = (speed * yaw / 9.81).atan().clamp(-MOST_LEAN, MOST_LEAN);
                one.lean += (wanted - one.lean) * (1.0 - (-5.0 * dt).exp());
                drawn = one.turn * Quat::from_rotation_z(one.lean);
            }
            one.last = Some(at);
            one.node.set_position(vector(at));
            one.node.set_quaternion(quaternion(drawn));
        }
    }

    /// Where each car is, and whether it is to be seen: what lights the
    /// road in front of them at night (`night::Lighting`).
    pub fn placed(&self) -> Vec<(Affine3A, bool)> {
        self.cars
            .iter()
            .map(|one| {
                let at = one.car.shown.unwrap_or(Vec3::ZERO);
                // Moved so that its lamps shine from where they are on it.
                let lamps = one.car.vehicle.headlight() - HEADLIGHTS_FROM;
                (
                    Affine3A::from_rotation_translation(one.turn, at)
                        * Affine3A::from_translation(lamps),
                    one.car.shown.is_some(),
                )
            })
            .collect()
    }
}
