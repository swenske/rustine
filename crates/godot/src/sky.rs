//! The sky of a route, as the Bevy game paints it: a dome around the
//! rider in the hour's colours, its stars, and the moon (`daylight::dome`,
//! `Dome::colors`, `moon_disc`), painted again twice a second.

use glam::Vec3;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::daylight::{Daylight, Dome, SKY_M, dome, moon_disc};
use rustine_game::geometry::{FlatMesh, mix, rgb};
use rustine_game::ride::looking_to;

use crate::convert::{quaternion, vector};
use crate::mesh::{painted, repainted};

pub struct Sky {
    /// Carried around the rider.
    pub root: Gd<Node3D>,
    shape: FlatMesh,
    dome: Dome,
    node: Gd<MeshInstance3D>,
    moon_shape: FlatMesh,
    moon: Gd<MeshInstance3D>,
}

impl Sky {
    pub fn new() -> Self {
        let material: Gd<StandardMaterial3D> = painted();
        let mut root = Node3D::new_alloc();
        let (shape, dome) = dome();
        let mut node = MeshInstance3D::new_alloc();
        node.set_material_override(&material);
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        root.add_child(&node);
        let mut moon = MeshInstance3D::new_alloc();
        moon.set_material_override(&material);
        moon.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        moon.set_visible(false);
        root.add_child(&moon);
        Self {
            root,
            shape,
            dome,
            node,
            moon_shape: moon_disc(),
            moon,
        }
    }

    /// Paints the dome and the moon in the colours of `daylight`, brought
    /// down by `by` (`light::painted_dim`): painted, the sky is as bright
    /// whatever the camera does.
    pub fn paint(&mut self, daylight: &Daylight, by: f32) {
        let dim = |c: [f32; 4]| [c[0] * by, c[1] * by, c[2] * by, c[3]];
        let colors: Vec<[f32; 4]> = self.dome.colors(daylight).into_iter().map(dim).collect();
        self.node.set_mesh(&repainted(&self.shape, &colors));
        let shown = daylight.moon_shown > 0.02;
        self.moon.set_visible(shown);
        if shown {
            self.moon.set_position(vector(daylight.moon * SKY_M * 0.97));
            self.moon
                .set_quaternion(quaternion(looking_to(daylight.moon, Vec3::Y)));
            let lit = dim(mix(
                daylight.sky(daylight.moon),
                rgb(0xf4f1e6),
                daylight.moon_shown,
            ));
            let corners = self.moon_shape.positions().len();
            self.moon
                .set_mesh(&repainted(&self.moon_shape, &vec![lit; corners]));
        }
    }

    /// The dome stays around the rider, on the ground.
    pub fn carry(&mut self, rider: Vec3) {
        self.root.set_position(vector(rider.with_y(0.0)));
    }
}
