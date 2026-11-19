//! What lights the night: the handful of lights `rustine_game::night`
//! moves from lamp to lamp as the rider goes (street lamps, lit windows,
//! cars' headlights, walkers' torches, the bike's own lamps), none
//! casting a shadow.
//!
//! The Bevy game's lights are in lumens: here each has the energy that
//! lights a face as that one did, brought down as the sun is
//! (`light.rs`), falling off with the square of the distance.

use std::f32::consts::PI;

use glam::{Affine3A, Quat, Vec3};
use godot::builtin::Color;
use godot::classes::light_3d::Param;
use godot::classes::{Light3D, Node3D, OmniLight3D, SpotLight3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::night::{CARS, LAMPS, Lighting, Shines, TORCHES, WINDOWS};
use rustine_game::ride::looking_to;

use crate::convert::{quaternion, vector};
use crate::light::day;

/// A light's energy for so many lumens of the Bevy game's.
fn energy(lumens: f32) -> f32 {
    lumens * day() / (4.0 * PI * PI)
}

pub struct NightLights {
    pub root: Gd<Node3D>,
    lights: Vec<(Shines, Gd<Light3D>)>,
}

impl NightLights {
    pub fn new() -> Self {
        let mut root = Node3D::new_alloc();
        let sodium = Color::from_rgb(1.0, 0.78, 0.5);
        let indoors = Color::from_rgb(1.0, 0.72, 0.42);
        let halogen = Color::from_rgb(1.0, 0.93, 0.8);
        let mut lights = Vec::new();
        let mut add = |shines: Shines, light: Gd<Light3D>| {
            root.add_child(&light);
            lights.push((shines, light));
        };
        for n in 0..LAMPS {
            add(Shines::StreetLamp(n), spot(sodium, 1.05));
        }
        for n in 0..WINDOWS {
            add(Shines::Window(n), omni(indoors, 9.0));
        }
        add(Shines::Fire, omni(Color::from_rgb(1.0, 0.5, 0.16), 14.0));
        for n in 0..CARS {
            add(Shines::Headlights(n), spot(halogen, 0.5));
        }
        for n in 0..TORCHES {
            add(
                Shines::Torch(n),
                spot(Color::from_rgb(1.0, 0.96, 0.88), 0.36),
            );
        }
        add(
            Shines::BikeFront,
            spot(Color::from_rgb(0.95, 0.97, 1.0), 0.42),
        );
        add(
            Shines::BikeRear,
            omni(Color::from_rgb(1.0, 0.05, 0.03), 4.0),
        );
        Self { root, lights }
    }

    /// Puts each light where `lighting` wants it, as strong; hides the
    /// others.
    pub fn place(&mut self, lighting: &Lighting) {
        for (shines, light) in &mut self.lights {
            let Some((at, look, lumens)) = lighting.wanted(*shines) else {
                if light.is_visible() {
                    light.set_visible(false);
                }
                continue;
            };
            if !light.is_visible() {
                light.set_visible(true);
            }
            light.set_position(vector(at));
            light.set_quaternion(quaternion(looking_to(look, Vec3::Y)));
            light.set_param(Param::ENERGY, energy(lumens));
        }
    }
}

/// Where a body stands: its place and its turn, for `Lighting::now`.
pub fn placed(position: Vec3, rotation: Quat) -> Affine3A {
    Affine3A::from_rotation_translation(rotation, position)
}

/// A lamp's light, a cone `outer` radians wide on each side, within 40 m.
fn spot(color: Color, outer: f32) -> Gd<Light3D> {
    let mut light = SpotLight3D::new_alloc();
    light.set_color(color);
    light.set_param(Param::RANGE, 40.0);
    light.set_param(Param::SPOT_ANGLE, outer.to_degrees());
    light.set_param(Param::ATTENUATION, 2.0);
    light.set_param(Param::SIZE, 0.1);
    light.set_shadow(false);
    light.set_visible(false);
    light.upcast()
}

/// A light all around, within `range` metres.
fn omni(color: Color, range: f32) -> Gd<Light3D> {
    let mut light = OmniLight3D::new_alloc();
    light.set_color(color);
    light.set_param(Param::RANGE, range);
    light.set_param(Param::ATTENUATION, 2.0);
    light.set_param(Param::SIZE, 0.1);
    light.set_shadow(false);
    light.set_visible(false);
    light.upcast()
}
