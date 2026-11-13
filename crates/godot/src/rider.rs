//! A rider's body: a bike and a cyclist (`rustine_game::rider`), its
//! wheels and cranks turning and its legs following the pedals.

use glam::{Quat, Vec3};
use godot::builtin::Vector3;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::geometry::{FlatMesh, rgb};
use rustine_game::rider::{
    BOTTOM_BRACKET, Colors, WHEEL_RADIUS, WHEELBASE_HALF, body_mesh, crank_mesh, frame_mesh, leg,
    shin_mesh, thigh_mesh, wheel_mesh,
};

use crate::convert::{quaternion, vector};
use crate::mesh::{array_mesh, glow_at, glowing, instance};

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
    /// The frame and the cyclist's body.
    frame: Gd<MeshInstance3D>,
    torso: Gd<MeshInstance3D>,
    wheels: Vec<(f32, Gd<MeshInstance3D>)>,
    crank: Gd<MeshInstance3D>,
    /// Each segment of a leg: its side (-1 left, 1 right), whether it is
    /// the thigh, and its node.
    legs: Vec<(f32, bool, Gd<MeshInstance3D>)>,
    /// The bike's lamps (in front, behind, and the brake lamp): each node,
    /// its glow and how strong it is in the Bevy game.
    lamps: [(Gd<MeshInstance3D>, Gd<StandardMaterial3D>, f32); 3],
}

impl Body {
    /// A body in these colours, drawn with this material.
    pub fn new(colors: &Colors, material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        let frame = instance(&frame_mesh(colors), material);
        let torso = instance(&body_mesh(colors), material);
        root.add_child(&frame);
        root.add_child(&torso);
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
        // Under the bars, and on the seat post under the saddle, glowing.
        let lamps = [
            ((0.0, 0.86, -0.53), (0.03, 0.022, 0.03), [7.0, 7.0, 6.5]),
            ((0.0, 0.86, 0.2), (0.022, 0.03, 0.012), [5.0, 0.3, 0.2]),
            ((0.0, 0.86, 0.205), (0.026, 0.034, 0.012), [18.0, 0.8, 0.5]),
        ]
        .map(|(at, half, glow)| {
            let mut block = FlatMesh::new();
            block.cuboid(
                Vec3::from(at),
                Vec3::from(half),
                Quat::IDENTITY,
                rgb(0xffffff),
            );
            let (material, strongest) = glowing([1.0, 1.0, 1.0, 1.0], glow);
            let mut node = instance(&block, &material);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_visible(false);
            root.add_child(&node);
            (node, material, strongest)
        });
        Self {
            root,
            frame,
            torso,
            wheels,
            crank,
            legs,
            lamps,
        }
    }

    /// Other colours: its meshes are made again where they are.
    pub fn recolor(&mut self, colors: &Colors) {
        self.frame.set_mesh(&array_mesh(&frame_mesh(colors)));
        self.torso.set_mesh(&array_mesh(&body_mesh(colors)));
        let wheel = array_mesh(&wheel_mesh(colors));
        for (_, node) in &mut self.wheels {
            node.set_mesh(&wheel);
        }
        self.crank.set_mesh(&array_mesh(&crank_mesh(colors)));
        let (thigh, shin) = (
            array_mesh(&thigh_mesh(colors)),
            array_mesh(&shin_mesh(colors)),
        );
        for (_, upper, node) in &mut self.legs {
            node.set_mesh(if *upper { &thigh } else { &shin });
        }
    }

    /// The lamps at night (`lit`), the brake lamp while braking, as
    /// strong as the Bevy game's `by` the painted colours' dimming.
    pub fn lamps(&mut self, lit: bool, braking: bool, by: f32) {
        for (k, (node, material, strongest)) in self.lamps.iter_mut().enumerate() {
            let shown = if k == 2 { braking } else { lit };
            if node.is_visible() != shown {
                node.set_visible(shown);
            }
            if shown {
                glow_at(material, *strongest, by);
            }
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
