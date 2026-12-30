//! What is ridden, drawn: the velodrome, or a route's world as
//! `rustine_game::route::World` makes it.

use glam::{Mat3, Quat, Vec3};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::label_3d::DrawFlags;
use godot::classes::{Label3D, MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc};
use rustine_game::night::Nightscape;
use rustine_game::route::World;
use rustine_game::season::Look;
use rustine_game::{environment, life, velodrome};
use rustine_world::Route;
use std::time::Instant;
use tracing::info;

use crate::falling::SHELTERS;
use crate::mesh::{Materials, glow_at, glowing, instance};

/// How much further than the haze's end a square of the world is still
/// drawn: Godot measures to its middle, which lies up to half its
/// diagonal beyond its nearest point.
const SQUARE_REACH_M: f32 = rustine_game::route::TILE_M * 0.71 + 60.0;
/// How much the reach may change before the squares are told again.
const RETOLD: f32 = 0.05;
/// How far what sways may lean out of where it stands, metres (the
/// tallest tree's top in a storm, `shaders/swaying.gdshader`).
const SWAYS_M: f32 = 3.0;

/// The world being ridden, and what in it changes with the hour and the
/// weather.
pub struct Drawn {
    pub root: Gd<Node3D>,
    /// What glows in the dark, and the darkness it lights up from.
    pub lamps: Vec<(Gd<MeshInstance3D>, f32)>,
    /// The clouds more weather shows, and the cover they show from.
    pub cloud_layers: Vec<(Gd<MeshInstance3D>, f32)>,
    /// What the lamps glow with, and how strongly in the Bevy game.
    lamp: Option<(Gd<StandardMaterial3D>, f32)>,
    /// Stained glass and clock faces as the day lights them, and as they
    /// are lit from behind at night, in their colours; and what the
    /// latter are drawn with.
    stained: Vec<(Gd<MeshInstance3D>, Gd<MeshInstance3D>)>,
    stained_material: Option<Gd<StandardMaterial3D>>,
    /// Where the night's lights go, on a route.
    pub nightscape: Option<Nightscape>,
    /// What its water is drawn with, which ripples.
    water: Option<Gd<StandardMaterial3D>>,
    /// The tops of its chimneys, on a route.
    pub chimneys: Vec<Vec3>,
    /// A volcano's fumaroles, and what its lava is drawn with.
    pub vents: Vec<Vec3>,
    lava: Option<Gd<StandardMaterial3D>>,
    /// What a city's neon is drawn with.
    neon: Option<Gd<StandardMaterial3D>>,
    /// The squares of the world (ground and all on it, its water, what
    /// glows, its stained glass), which the weather may hide whole; and
    /// how far they are drawn (none: as far as they go).
    squares: Vec<Gd<MeshInstance3D>>,
    seen_m: Option<f32>,
    /// Its trees and what grows at their feet: they sway in the wind, or
    /// not ([`Drawn::blown`]).
    swaying: Vec<Gd<MeshInstance3D>>,
}

impl Drawn {
    /// The velodrome and the land around it, as the season has it.
    pub fn velodrome(materials: &Materials, look: Look) -> Self {
        let mut root = Node3D::new_alloc();
        for mesh in [
            velodrome::track_mesh(&velodrome::Palette::default()),
            velodrome::stand_mesh(),
            environment::ground_mesh_in(look),
            life::velodrome_still(),
            velodrome::banners_mesh(),
        ] {
            let mut node = instance(&mesh, &materials.lit);
            node.set_layer_mask_value(SHELTERS, true);
            root.add_child(&node);
        }
        // The banners' names on the wall, in the light of the world.
        for banner in velodrome::banners() {
            root.add_child(&banner_name(&banner));
        }
        // Its trees sway in the wind.
        let mut trees = instance(&environment::trees_mesh_in(look), &materials.sways());
        trees.set_layer_mask_value(SHELTERS, true);
        // A crown that leans is still drawn where its square ends.
        trees.set_extra_cull_margin(SWAYS_M);
        root.add_child(&trees);
        Self {
            root,
            lamps: Vec::new(),
            cloud_layers: Vec::new(),
            lamp: None,
            stained: Vec::new(),
            stained_material: None,
            nightscape: None,
            water: None,
            chimneys: Vec::new(),
            vents: Vec::new(),
            lava: None,
            neon: None,
            squares: Vec::new(),
            seen_m: None,
            swaying: vec![trees],
        }
    }
}

/// A banner's name, as its brand writes it, flat on the wall, tilted as
/// the banner is.
fn banner_name(banner: &velodrome::Banner) -> Gd<Label3D> {
    /// How many pixels high a letter is drawn, before it is sized in
    /// metres.
    const FONT_PX: i32 = 64;
    let (at, toward, right, letter_m) = velodrome::name_at(banner);
    let mut name = Label3D::new_alloc();
    name.set_position(crate::convert::vector(at));
    // Its letters along its x, their tops along its y, its face to its z.
    let up = toward.cross(right).normalize();
    name.set_quaternion(crate::convert::quaternion(Quat::from_mat3(
        &Mat3::from_cols(right, up, toward),
    )));
    name.set_font_size(FONT_PX);
    // Drawn bold: its outline in its own colour.
    name.set_outline_size(10);
    name.set_outline_modulate(crate::convert::srgb(banner.brand.ink()));
    name.set_pixel_size(letter_m / FONT_PX as f32);
    name.set_draw_flag(DrawFlags::DOUBLE_SIDED, false);
    name.set_draw_flag(DrawFlags::SHADED, true);
    name.set_modulate(crate::convert::srgb(banner.brand.ink()));
    name.set_text(banner.brand.name());
    name
}

/// A route's world on its way to the screen, a square of ground at a
/// time: Godot takes a while over each mesh, and the loading screen goes
/// on meanwhile. Once all are in, [`Building::finish`] adds what glows at
/// night and the clouds.
pub struct Building {
    world: World,
    root: Gd<Node3D>,
    next: usize,
    squares: Vec<Gd<MeshInstance3D>>,
    started: Instant,
}

impl Building {
    pub fn new(world: World) -> Self {
        Self {
            world,
            root: Node3D::new_alloc(),
            next: 0,
            squares: Vec::new(),
            started: Instant::now(),
        }
    }

    /// Puts more squares in, until `until`; true once all of them are:
    /// the land's, then those of what sways in the wind.
    pub fn step(&mut self, materials: &Materials, until: Instant) -> bool {
        let land = self.world.tiles.len();
        while self.next < land + self.world.swaying.len() {
            if Instant::now() >= until {
                return false;
            }
            let mut node = match self.world.tiles.get(self.next) {
                Some(tile) => instance(tile, &materials.land),
                None => {
                    let mut node =
                        instance(&self.world.swaying[self.next - land], &materials.sways());
                    // A crown that leans is still drawn where its square
                    // ends.
                    node.set_extra_cull_margin(SWAYS_M);
                    node
                }
            };
            // The rain stops on it (`falling.rs`).
            node.set_layer_mask_value(SHELTERS, true);
            self.root.add_child(&node);
            self.squares.push(node);
            self.next += 1;
        }
        true
    }

    /// How many of the squares are in, 0 to 1.
    pub fn share(&self) -> f32 {
        let all = self.world.tiles.len() + self.world.swaying.len();
        self.next as f32 / all.max(1) as f32
    }

    /// Lets it go, unfinished.
    pub fn free(self) {
        let mut root = self.root;
        root.queue_free();
    }

    /// The world done: a mesh for each square of ground (Godot leaves out
    /// those the camera does not see), what glows at night, and the
    /// clouds.
    pub fn finish(self, route: &Route, materials: &Materials) -> Drawn {
        let material = &materials.lit;
        let Self {
            world,
            mut root,
            mut squares,
            started,
            ..
        } = self;
        let pieces = world.tiles.len() + world.swaying.len();
        // The squares so far: the land's, then those of what sways.
        let swaying = squares[world.tiles.len().min(squares.len())..].to_vec();
        // The lit windows and the street lamps' heads: warm, glowing by
        // themselves.
        let (lamp, strongest) = glowing([1.0, 0.78, 0.45, 1.0], [1.7, 1.0, 0.38]);
        let mut lamps = Vec::new();
        for (tile, from) in &world.glowing {
            let mut node = instance(tile, &lamp);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_visible(false);
            root.add_child(&node);
            squares.push(node.clone());
            lamps.push((node, *from));
        }
        // Stained glass and clock faces: lit as all else by day, lit from
        // behind in their colours from the evening; never both.
        let backlit = crate::mesh::backlit();
        let mut stained = Vec::new();
        for (day, night) in world.stained.iter().zip(&world.stained_lit) {
            let mut by_day = instance(day, material);
            by_day.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            root.add_child(&by_day);
            let mut lit = instance(night, &backlit);
            lit.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            lit.set_visible(false);
            root.add_child(&lit);
            squares.extend([by_day.clone(), lit.clone()]);
            stained.push((by_day, lit));
        }
        // A volcano's lava, glowing day and night.
        let lava = (world.lava.triangle_count() > 0).then(|| {
            let lava = crate::mesh::backlit();
            let mut node = instance(&world.lava, &lava);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            root.add_child(&node);
            lava
        });
        // A city's neon, glowing day and night.
        let neon = (world.neon.triangle_count() > 0).then(|| {
            let neon = crate::mesh::backlit();
            let mut node = instance(&world.neon, &neon);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            root.add_child(&node);
            neon
        });
        // The shops' panes, clear.
        let clear = crate::mesh::clear_glass();
        for tile in &world.panes {
            let mut node = instance(tile, &clear);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            root.add_child(&node);
            squares.push(node);
        }
        // The water, shining.
        let water = crate::mesh::water();
        for tile in &world.water {
            let mut node = instance(tile, &water);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_layer_mask_value(SHELTERS, true);
            root.add_child(&node);
            squares.push(node);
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
            "route {}: {:.1} km, {} triangles ({}) in {} pieces, put on the screen in {} ms",
            route.name,
            route.length / 1000.0,
            world.triangles,
            shares.join(", "),
            pieces,
            started.elapsed().as_millis()
        );
        Drawn {
            root,
            lamps,
            cloud_layers,
            lamp: Some((lamp, strongest)),
            stained,
            stained_material: Some(backlit),
            nightscape: Some(world.nightscape),
            water: Some(water),
            chimneys: world.chimneys,
            vents: world.vents,
            lava,
            neon,
            squares,
            seen_m: None,
            swaying,
        }
    }
}

impl Drawn {
    /// Draws the squares of the world only as far as this weather lets
    /// anything be seen (`beyond`, metres; none: all of them): in a fog
    /// or a downpour, the land the haze hides whole is not drawn.
    pub fn seen_within(&mut self, beyond: Option<f32>) {
        let close = |a: f32, b: f32| (a - b).abs() <= RETOLD * a.max(b);
        let same = match (self.seen_m, beyond) {
            (None, None) => true,
            (Some(was), Some(now)) => close(was, now),
            _ => false,
        };
        if same {
            return;
        }
        self.seen_m = beyond;
        let end = beyond.map_or(0.0, |m| m + SQUARE_REACH_M);
        for square in &mut self.squares {
            square.set_visibility_range_end(end);
            square.set_visibility_range_end_margin(if end > 0.0 { 40.0 } else { 0.0 });
        }
    }

    /// What sways in the wind drawn as the video settings have it now
    /// (`Materials::windy`).
    pub fn blown(&mut self, materials: &Materials) {
        let material = materials.sways();
        for node in &mut self.swaying {
            node.set_material_override(&material);
        }
    }

    /// The water's waves, `t` seconds on, and how it shines in this
    /// darkness (0 by day, 1 at night).
    pub fn ripple(&mut self, t: f32, night: f32) {
        if let Some(water) = &mut self.water {
            crate::mesh::ripple(water, t, night);
        }
    }

    /// Lights what glows from this darkness (0 by day, 1 at night), as
    /// strong as the Bevy game's `by` the painted colours' dimming, and
    /// shows the clouds this cover of the sky has.
    pub fn show(&mut self, night: f32, cover: f32, by: f32) {
        if let Some((material, strongest)) = &mut self.lamp {
            glow_at(material, *strongest, by);
        }
        for (lamp, from) in &mut self.lamps {
            let wanted = night >= *from;
            if lamp.is_visible() != wanted {
                lamp.set_visible(wanted);
            }
        }
        let lit = night >= rustine_game::daylight::EVENING;
        if let Some(material) = &mut self.stained_material {
            crate::mesh::backlit_at(material, by);
        }
        if let Some(material) = &mut self.lava {
            crate::mesh::lava_at(material, night, by);
        }
        if let Some(material) = &mut self.neon {
            crate::mesh::neon_at(material, night, by);
        }
        for (by_day, at_night) in &mut self.stained {
            if at_night.is_visible() != lit {
                at_night.set_visible(lit);
                by_day.set_visible(!lit);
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
