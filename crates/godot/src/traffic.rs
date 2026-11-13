//! The cars of a route, as `rustine_game::traffic` drives them: on the
//! other roads, and on the rider's by its rules (`manners`). Each is
//! drawn from the shared meshes (`life::Models`), its lamps on.

use std::sync::Arc;

use glam::{Affine3A, Quat, Vec3};
use godot::classes::Node3D;
use godot::obj::{Gd, NewAlloc};
use rustine_game::life::Roadside;
use rustine_game::ride::looking_to;
use rustine_game::traffic::{Car, Network, Rider, cars};
use rustine_world::Route;

use crate::convert::{quaternion, vector};
use crate::life::{Models, part};

pub struct Traffic {
    pub root: Gd<Node3D>,
    network: Network,
    /// Each car, its node, and how it is turned now.
    cars: Vec<(Car, Gd<Node3D>, Quat)>,
}

impl Traffic {
    pub fn of(route: Arc<Route>, models: &Models) -> Self {
        let roadside = Roadside::of(&route);
        let network = Network::of(route, &roadside);
        let mut root = Node3D::new_alloc();
        let cars = cars(&network)
            .into_iter()
            .map(|car| {
                let mut node = Node3D::new_alloc();
                let body = &models.cars[car.seed as usize % models.cars.len()];
                part(&mut node, body, &models.material, true);
                part(&mut node, &models.headlamps, &models.lamp.0, false);
                part(&mut node, &models.rear_lamps, &models.rear_lamp.0, false);
                root.add_child(&node);
                (car, node, Quat::IDENTITY)
            })
            .collect();
        Self {
            root,
            network,
            cars,
        }
    }

    /// A frame of `dt` seconds later, the rider where it is on the road
    /// (none outside a ride).
    pub fn drive(&mut self, rider: Option<Rider>, dt: f32) {
        let mut all: Vec<&mut Car> = self.cars.iter_mut().map(|(car, _, _)| car).collect();
        self.network.step(&mut all, rider, dt);
        for (car, node, turn) in &mut self.cars {
            let Some(shown) = car.shown else {
                continue;
            };
            let facing = looking_to(car.forward, Vec3::Y);
            *turn = turn.slerp(facing, 1.0 - (-3.5 * dt).exp());
            node.set_position(vector(shown));
            node.set_quaternion(quaternion(*turn));
        }
    }

    /// Where each car is, and whether it is to be seen: what lights the
    /// road in front of them at night (`night::Lighting`).
    pub fn placed(&self) -> Vec<(Affine3A, bool)> {
        self.cars
            .iter()
            .map(|(car, _, turn)| {
                let at = car.shown.unwrap_or(Vec3::ZERO);
                (
                    Affine3A::from_rotation_translation(*turn, at),
                    car.shown.is_some(),
                )
            })
            .collect()
    }
}
