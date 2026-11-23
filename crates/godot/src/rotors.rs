//! The rotors of a route's wind turbines (`rustine_game::turbines`): a
//! node each, turned every frame with the world's time.

use godot::classes::{MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::turbines::{Rotor, rotor_mesh, rotors};
use rustine_world::Route;

use crate::convert::{quaternion, vector};
use crate::mesh::instance;

pub struct Rotors {
    pub root: Gd<Node3D>,
    turning: Vec<(Gd<MeshInstance3D>, Rotor)>,
}

impl Rotors {
    /// The rotors of `route`'s turbines, drawn with `material`.
    pub fn of(route: &Route, material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        let turning = rotors(route)
            .into_iter()
            .map(|rotor| {
                let mut node = instance(&rotor_mesh(rotor.radius), material);
                node.set_position(vector(rotor.hub));
                node.set_quaternion(quaternion(rotor.rotation(0.0)));
                root.add_child(&node);
                (node, rotor)
            })
            .collect();
        Self { root, turning }
    }

    /// As they stand `seconds` into the world's time.
    pub fn turn(&mut self, seconds: f32) {
        for (node, rotor) in &mut self.turning {
            node.set_quaternion(quaternion(rotor.rotation(seconds)));
        }
    }
}
