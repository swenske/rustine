//! A rider's body: a bike and a cyclist (`rustine_game::rider`), its
//! wheels and cranks turning and its legs following the pedals, in the
//! stance its rig says.

use glam::{Quat, Vec3};
use godot::builtin::Vector3;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::geometry::{FlatMesh, rgb};
use rustine_game::rider::{
    BOTTOM_BRACKET, Colors, Placed, Stance, WHEEL_RADIUS, WHEELBASE_HALF, bottle_mesh, crank_mesh,
    forearm_mesh, frame_mesh, hand_mesh, head_mesh, hips_mesh, posed, posed_riding, shin_mesh,
    shoe_mesh, thigh_mesh, torso_mesh, upper_arm_mesh, wheel_mesh,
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
    /// On the saddle, but for a photo.
    pub stance: Stance,
    /// How far through a drink from the bottle (0 none).
    pub drink: f32,
    /// On the saddle, how far out of it (0 seated, 1 standing on the
    /// pedals: `RideSession::dance`).
    pub dance: f32,
}

pub struct Body {
    pub root: Gd<Node3D>,
    /// The bike, under which its frame, wheels, crank and lamps are.
    bike: Gd<Node3D>,
    frame: Gd<MeshInstance3D>,
    wheels: Vec<(f32, Gd<MeshInstance3D>)>,
    crank: Gd<MeshInstance3D>,
    /// The cyclist: torso, hips, head, and the segments of its legs and
    /// arms, as `rider::Posed` lists them.
    torso: Gd<MeshInstance3D>,
    hips: Gd<MeshInstance3D>,
    head: Gd<MeshInstance3D>,
    legs: [Gd<MeshInstance3D>; 4],
    arms: [Gd<MeshInstance3D>; 4],
    /// The hands in their gloves, the feet in their shoes.
    hands: [Gd<MeshInstance3D>; 2],
    feet: [Gd<MeshInstance3D>; 2],
    bottle: Gd<MeshInstance3D>,
    /// The bike's lamps (in front, behind, and the brake lamp): each node,
    /// its glow and how strong it is in the Bevy game.
    lamps: [(Gd<MeshInstance3D>, Gd<StandardMaterial3D>, f32); 3],
}

impl Body {
    /// A body in these colours, drawn with this material.
    pub fn new(colors: &Colors, material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        let mut bike = Node3D::new_alloc();
        root.add_child(&bike);
        let frame = instance(&frame_mesh(colors), material);
        bike.add_child(&frame);
        let wheel = wheel_mesh(colors);
        let wheels: Vec<_> = [WHEELBASE_HALF, -WHEELBASE_HALF]
            .into_iter()
            .map(|z| {
                let mut node = instance(&wheel, material);
                node.set_position(Vector3::new(0.0, WHEEL_RADIUS, z));
                bike.add_child(&node);
                (z, node)
            })
            .collect();
        let mut crank = instance(&crank_mesh(colors), material);
        crank.set_position(vector(BOTTOM_BRACKET));
        bike.add_child(&crank);
        let mut piece = |mesh: &FlatMesh| {
            let node = instance(mesh, material);
            root.add_child(&node);
            node
        };
        let torso = piece(&torso_mesh(colors));
        let hips = piece(&hips_mesh(colors));
        let head = piece(&head_mesh(colors));
        let (thigh, shin) = (thigh_mesh(colors), shin_mesh(colors));
        let legs = [&thigh, &shin, &thigh, &shin].map(&mut piece);
        let (upper, fore) = (upper_arm_mesh(colors), forearm_mesh(colors));
        let arms = [&upper, &fore, &upper, &fore].map(&mut piece);
        let (hand, shoe) = (hand_mesh(colors), shoe_mesh(colors));
        let hands = [&hand, &hand].map(&mut piece);
        let feet = [&shoe, &shoe].map(&mut piece);
        let bottle = piece(&bottle_mesh(colors));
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
            bike.add_child(&node);
            (node, material, strongest)
        });
        Self {
            root,
            bike,
            frame,
            wheels,
            crank,
            torso,
            hips,
            head,
            legs,
            arms,
            hands,
            feet,
            bottle,
            lamps,
        }
    }

    /// Drawn as a ghost: it casts no shadow.
    pub fn ghostly(&mut self) {
        let mut nodes = vec![
            &mut self.frame,
            &mut self.crank,
            &mut self.torso,
            &mut self.hips,
            &mut self.head,
            &mut self.bottle,
        ];
        nodes.extend(self.wheels.iter_mut().map(|(_, node)| node));
        nodes.extend(self.legs.iter_mut());
        nodes.extend(self.arms.iter_mut());
        nodes.extend(self.hands.iter_mut());
        nodes.extend(self.feet.iter_mut());
        for node in nodes {
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        }
    }

    /// Other colours: its meshes are made again where they are.
    pub fn recolor(&mut self, colors: &Colors) {
        self.frame.set_mesh(&array_mesh(&frame_mesh(colors)));
        let wheel = array_mesh(&wheel_mesh(colors));
        for (_, node) in &mut self.wheels {
            node.set_mesh(&wheel);
        }
        self.crank.set_mesh(&array_mesh(&crank_mesh(colors)));
        self.torso.set_mesh(&array_mesh(&torso_mesh(colors)));
        self.hips.set_mesh(&array_mesh(&hips_mesh(colors)));
        self.head.set_mesh(&array_mesh(&head_mesh(colors)));
        let (thigh, shin) = (
            array_mesh(&thigh_mesh(colors)),
            array_mesh(&shin_mesh(colors)),
        );
        for (k, node) in self.legs.iter_mut().enumerate() {
            node.set_mesh(if k % 2 == 0 { &thigh } else { &shin });
        }
        let (upper, fore) = (
            array_mesh(&upper_arm_mesh(colors)),
            array_mesh(&forearm_mesh(colors)),
        );
        for (k, node) in self.arms.iter_mut().enumerate() {
            node.set_mesh(if k % 2 == 0 { &upper } else { &fore });
        }
        self.bottle.set_mesh(&array_mesh(&bottle_mesh(colors)));
        let (hand, shoe) = (
            array_mesh(&hand_mesh(colors)),
            array_mesh(&shoe_mesh(colors)),
        );
        for node in &mut self.hands {
            node.set_mesh(&hand);
        }
        for node in &mut self.feet {
            node.set_mesh(&shoe);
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
        let posed = match rig.stance {
            Stance::Seated => posed_riding(rig.crank_angle, rig.stand, rig.drink, rig.dance),
            stance => posed(stance, rig.crank_angle, rig.stand, rig.drink),
        };
        self.bike.set_position(vector(posed.bike.0));
        self.bike.set_quaternion(quaternion(posed.bike.1));
        for (_, wheel) in &mut self.wheels {
            wheel.set_quaternion(quaternion(Quat::from_rotation_x(rig.wheel_angle)));
        }
        // The crank mesh is built at angle 0; turning it about +X by a
        // negative angle brings the forward pedal down.
        self.crank
            .set_quaternion(quaternion(Quat::from_rotation_x(-posed.crank_angle)));
        put(&mut self.torso, posed.torso);
        for (node, (at, turn)) in [
            (&mut self.hips, posed.hips),
            (&mut self.head, posed.head),
            (&mut self.bottle, posed.bottle),
        ] {
            node.set_position(vector(at));
            node.set_quaternion(quaternion(turn));
        }
        for (node, placed) in self.legs.iter_mut().zip(posed.legs) {
            put(node, placed);
        }
        for (node, placed) in self.arms.iter_mut().zip(posed.arms) {
            put(node, placed);
        }
        for (node, (at, turn)) in self
            .hands
            .iter_mut()
            .zip(posed.hands)
            .chain(self.feet.iter_mut().zip(posed.feet))
        {
            node.set_position(vector(at));
            node.set_quaternion(quaternion(turn));
        }
    }
}

/// A piece where it goes, turned and stretched.
fn put(node: &mut Gd<MeshInstance3D>, (at, turn, stretch): Placed) {
    node.set_position(vector(at));
    node.set_quaternion(quaternion(turn));
    node.set_scale(vector(stretch));
}
