//! A rider's body: a bike and a cyclist (`rustine_game::rider`), its
//! wheels and cranks turning and its legs following the pedals.

use glam::{Quat, Vec3};
use godot::builtin::Vector3;
use godot::classes::{MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::rider::{
    BOTTOM_BRACKET, Colors, WHEEL_RADIUS, WHEELBASE_HALF, body_mesh, crank_mesh, frame_mesh, leg,
    shin_mesh, thigh_mesh, wheel_mesh,
};

use crate::convert::{quaternion, vector};
use crate::mesh::instance;

/// What moves a body: as the ride says.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rig {
    pub crank_angle: f32,
    pub wheel_angle: f32,
    /// From 0, riding, to 1, stopped with the right foot on the ground.
    pub stand: f32,
}

pub struct Body {
    pub root: Gd<Node3D>,
    wheels: Vec<(f32, Gd<MeshInstance3D>)>,
    crank: Gd<MeshInstance3D>,
    /// Each segment of a leg: its side (-1 left, 1 right), whether it is
    /// the thigh, and its node.
    legs: Vec<(f32, bool, Gd<MeshInstance3D>)>,
}

impl Body {
    /// A body in these colours, drawn with this material.
    pub fn new(colors: &Colors, material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        root.add_child(&instance(&frame_mesh(colors), material));
        root.add_child(&instance(&body_mesh(colors), material));
        let wheel = wheel_mesh(colors);
        let wheels: Vec<_> = [WHEELBASE_HALF, -WHEELBASE_HALF]
            .into_iter()
            .map(|z| {
                let mut node = instance(&wheel, material);
                node.set_position(Vector3::new(0.0, WHEEL_RADIUS, z));
                root.add_child(&node);
                (z, node)
            })
            .collect();
        let mut crank = instance(&crank_mesh(colors), material);
        crank.set_position(vector(BOTTOM_BRACKET));
        root.add_child(&crank);
        let (thigh, shin) = (thigh_mesh(colors), shin_mesh(colors));
        let mut legs = Vec::new();
        for side in [-1.0, 1.0] {
            for upper in [true, false] {
                let node = instance(if upper { &thigh } else { &shin }, material);
                root.add_child(&node);
                legs.push((side, upper, node));
            }
        }
        Self {
            root,
            wheels,
            crank,
            legs,
        }
    }

    /// Puts the body where it is and turns its parts.
    pub fn place(&mut self, position: Vec3, rotation: Quat, rig: Rig) {
        self.root.set_position(vector(position));
        self.root.set_quaternion(quaternion(rotation));
        for (_, wheel) in &mut self.wheels {
            wheel.set_quaternion(quaternion(Quat::from_rotation_x(rig.wheel_angle)));
        }
        // The crank mesh is built at angle 0; turning it about +X by a
        // negative angle brings the forward pedal down.
        self.crank
            .set_quaternion(quaternion(Quat::from_rotation_x(-rig.crank_angle)));
        for (side, upper, node) in &mut self.legs {
            let (translation, rotation, scale) = leg(*side, *upper, rig.crank_angle, rig.stand);
            node.set_position(vector(translation));
            node.set_quaternion(quaternion(rotation));
            node.set_scale(vector(scale));
        }
    }
}
