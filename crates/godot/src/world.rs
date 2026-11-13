//! What is ridden, drawn: the velodrome, or a route's world as
//! `rustine_game::route::World` makes it.

use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::route::World;
use rustine_game::{environment, life, velodrome};
use rustine_world::Route;
use tracing::info;

use crate::convert::srgb;
use crate::mesh::instance;

/// The world being ridden, and what in it changes with the hour and the
/// weather.
pub struct Drawn {
    pub root: Gd<Node3D>,
    /// What glows in the dark, and the darkness it lights up from.
    pub lamps: Vec<(Gd<MeshInstance3D>, f32)>,
    /// The clouds more weather shows, and the cover they show from.
    pub cloud_layers: Vec<(Gd<MeshInstance3D>, f32)>,
}

impl Drawn {
    /// The velodrome and the land around it.
    pub fn velodrome(material: &Gd<StandardMaterial3D>) -> Self {
        let mut root = Node3D::new_alloc();
        for mesh in [
            velodrome::track_mesh(&velodrome::Palette::default()),
            velodrome::stand_mesh(),
            environment::ground_mesh(),
            environment::trees_mesh(),
            life::velodrome_still(),
        ] {
            root.add_child(&instance(&mesh, material));
        }
        Self {
            root,
            lamps: Vec::new(),
            cloud_layers: Vec::new(),
        }
    }

    /// A route's world: a mesh for each square of ground (Godot leaves
    /// out those the camera does not see), what glows at night, and the
    /// clouds.
    pub fn route(route: &Route, material: &Gd<StandardMaterial3D>) -> Self {
        let started = std::time::Instant::now();
        let world = World::build(route, true);
        let mut root = Node3D::new_alloc();
        let pieces = world.tiles.len();
        for tile in &world.tiles {
            root.add_child(&instance(tile, material));
        }
        let lamp = lamp_material();
        let mut lamps = Vec::new();
        for (tile, from) in &world.glowing {
            let mut node = instance(tile, &lamp);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_visible(false);
            root.add_child(&node);
            lamps.push((node, *from));
        }
        // Lit as the world is, and casting no shadow.
        let mut clouds = instance(&world.clouds, material);
        clouds.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        root.add_child(&clouds);
        let mut cloud_layers = Vec::new();
        for (layer, from) in &world.more_clouds {
            let mut node = instance(layer, material);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_visible(false);
            root.add_child(&node);
            cloud_layers.push((node, *from));
        }
        let shares: Vec<String> = world
            .shares
            .iter()
            .map(|(name, count)| format!("{name} {count}"))
            .collect();
        info!(
            "route {}: {:.1} km, {} triangles ({}) in {} pieces, built in {} ms",
            route.name,
            route.length / 1000.0,
            world.triangles,
            shares.join(", "),
            pieces,
            started.elapsed().as_millis()
        );
        Self {
            root,
            lamps,
            cloud_layers,
        }
    }

    /// Lights what glows from this darkness (0 by day, 1 at night) and
    /// shows the clouds this cover of the sky has.
    pub fn show(&mut self, night: f32, cover: f32) {
        for (lamp, from) in &mut self.lamps {
            let wanted = night >= *from;
            if lamp.is_visible() != wanted {
                lamp.set_visible(wanted);
            }
        }
        for (layer, from) in &mut self.cloud_layers {
            let wanted = cover >= *from;
            if layer.is_visible() != wanted {
                layer.set_visible(wanted);
            }
        }
    }
}

/// The lit windows and the street lamps' heads: warm, glowing by
/// themselves (as the Bevy game's: emissive 1.7, 1.0, 0.38, linear).
fn lamp_material() -> Gd<StandardMaterial3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_albedo(srgb([1.0, 0.78, 0.45, 1.0]));
    material.set_feature(godot::classes::base_material_3d::Feature::EMISSION, true);
    material.set_emission(srgb([1.0, 1.0 / 1.7, 0.38 / 1.7, 1.0]));
    material.set_emission_energy_multiplier(1.7);
    material
}
