//! What falls from the sky: the rain and, in winter, the snow
//! (`rustine_game::weather`), in one of two ways.
//!
//! In the full picture, drops and flakes of their own (Godot's GPU
//! particles, moved by `shaders/falling.gdshader`), each falling where it
//! is in the world: the rider rides through them, they stop on what is
//! over them (a bridge, a roof, the leaves of a tree, the hill over a
//! tunnel) and on the ground, where a drop splashes; it rains harder or
//! less without starting again. They stay in a box that goes with the
//! camera (one left behind comes back in ahead), so the air is as full
//! of them at any speed; the wind takes them along, and a drop is a
//! streak along the way it comes at the camera, aslant for a rider who
//! goes fast. What shelters is known from above in a square around the
//! camera, moved by steps (`weather::shelter_at`): Godot looks at what
//! stands in it again each time it moves, so never at every frame.
//!
//! In the light mode, or where a processor draws the picture, the lighter
//! way the game always had: layers of streaks (and of flakes) in a box
//! around the camera, two boxes high, which fall through it; fewer layers
//! shown as it rains less, none in a tunnel.

use glam::{Vec2, Vec3};
use godot::builtin::{Aabb, Color, Vector2, Vector3};
use godot::classes::base_material_3d::{DistanceFadeMode, Flags};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::gpu_particles_3d::{DrawOrder, TransformAlign};
use godot::classes::gpu_particles_collision_height_field_3d::{Resolution, UpdateMode};
use godot::classes::particle_process_material::Parameter;
use godot::classes::{
    GpuParticles3D, GpuParticlesCollisionHeightField3D, MeshInstance3D, Node3D,
    ParticleProcessMaterial, Shader, ShaderMaterial, StandardMaterial3D,
};
use godot::meta::ToGodot;
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::geometry::rgb;
use rustine_game::weather::{
    self, DROPS, FLAKES, Fall, RAIN_BOX, RAIN_FALLS, SHELTER_M, SNOW_FALLS,
};

use crate::convert::vector;
use crate::mesh::{array_mesh, painted};

/// The layer of what the rain stops on: the squares of the world and the
/// velodrome carry it (`world.rs`), besides the one everything is drawn
/// in.
pub const SHELTERS: i32 = 2;

/// How far ahead of the camera the drops' box is carried, metres: a rider
/// rides into the rain.
const AHEAD_M: f32 = 6.0;

/// How near the camera a drop and a flake start to show, and from where
/// they show whole, metres.
const STREAKS_FROM_M: (f32, f32) = (0.3, 1.2);
const FLAKES_FROM_M: (f32, f32) = (0.3, 1.0);

/// A frame of what falls.
pub struct Now {
    /// The camera, and which way it looks.
    pub eye: Vec3,
    pub ahead: Vec3,
    /// How hard it rains and snows, 0 to 1.
    pub rain: f32,
    pub snow: f32,
    /// The camera is in a tunnel.
    pub sheltered: bool,
    /// The wind: which way it blows on the ground (east, south), as
    /// long as it is strong.
    pub wind: Vec2,
    /// What a painted colour is brought down by (`light::painted_dim`).
    pub dim: f32,
    /// The world's seconds, and how many went by (none: it stands still).
    pub seconds: f32,
    pub dt: f32,
    /// How long the frame took, seconds.
    pub frame_s: f32,
}

pub struct Falling {
    pub root: Gd<Node3D>,
    /// What both ways are painted with.
    streaks: Gd<StandardMaterial3D>,
    flakes: Gd<StandardMaterial3D>,
    /// The lighter way: the layers, and how far each has fallen through
    /// its box.
    rain: Vec<Gd<MeshInstance3D>>,
    snow: Vec<Gd<MeshInstance3D>>,
    fallen: f32,
    flaked: f32,
    /// The drops and the flakes of their own, and whether they are the
    /// way taken.
    drops: Shower,
    crystals: Shower,
    shelter: Gd<GpuParticlesCollisionHeightField3D>,
    sheltering: Option<Vec3>,
    own: bool,
    /// Where the camera was a frame ago, and how fast it goes by, m/s.
    eye: Option<Vec3>,
    passing: Vec3,
}

/// Drops or flakes of their own, and how they last were told to fall.
struct Shower {
    node: Gd<GpuParticles3D>,
    /// What moves them (`shaders/falling.gdshader`), told as it changes.
    told: Gd<ShaderMaterial>,
    /// How fast they fall, m/s.
    falls: f32,
    amount: f32,
    still: bool,
    wind: Vec2,
}

/// How they are, besides where they start (`Fall`): how fast they fall,
/// m/s, each a little faster or slower and larger or smaller (the least
/// and the most), how far they wander sideways, m/s, whether they are
/// streaks, and how many drops each throws up where it lands.
struct Manner {
    falls: f32,
    speeds: (f32, f32),
    sizes: (f32, f32),
    wanders: f32,
    streak: bool,
    splashes: i32,
}

impl Shower {
    fn new(fall: Fall, manner: Manner, shader: &Gd<Shader>, seed: u32) -> Self {
        let mut told = ShaderMaterial::new_gd();
        told.set_shader(shader);
        let pair = |(least, most): (f32, f32)| Vector2::new(least, most).to_variant();
        told.set_shader_parameter("half_wide", &fall.half_wide_m.to_variant());
        told.set_shader_parameter("above", &fall.above_m.to_variant());
        told.set_shader_parameter("half_high", &fall.half_high_m.to_variant());
        told.set_shader_parameter("down", &Vector3::new(0.0, -manner.falls, 0.0).to_variant());
        told.set_shader_parameter("speeds", &pair(manner.speeds));
        told.set_shader_parameter("sizes", &pair(manner.sizes));
        told.set_shader_parameter("wanders", &manner.wanders.to_variant());
        told.set_shader_parameter("streak", &manner.streak.to_variant());
        told.set_shader_parameter("splashes", &manner.splashes.to_variant());
        told.set_shader_parameter("amount", &0.0f32.to_variant());
        let mut node = GpuParticles3D::new_alloc();
        node.set_amount(fall.most);
        node.set_lifetime(f64::from(fall.falls_s));
        // The air is full of them from the first frame.
        node.set_pre_process_time(f64::from(fall.falls_s));
        node.set_use_local_coordinates(false);
        // Moved at every frame drawn: one that comes back in on the other
        // side of its box is never drawn on its way across it.
        node.set_fixed_fps(0);
        node.set_interpolate(false);
        node.set_draw_order(DrawOrder::INDEX);
        node.set_process_material(&told);
        // The same at every run: a capture can be made again.
        node.set_use_fixed_seed(true);
        node.set_seed(seed);
        let reach = fall.half_wide_m + 30.0;
        node.set_visibility_aabb(Aabb::new(
            Vector3::new(-reach, -60.0, -reach),
            Vector3::new(2.0 * reach, 120.0, 2.0 * reach),
        ));
        node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        node.set_emitting(false);
        Self {
            node,
            told,
            falls: manner.falls,
            amount: 0.0,
            still: false,
            wind: Vec2::ZERO,
        }
    }

    /// So much of it falls (0: none), in its box around `at`, taken along
    /// by the `wind`; `still`: the world stands still.
    fn fall(&mut self, amount: f32, at: Vec3, wind: Vec2, still: bool) {
        let amount = if amount > 0.04 { amount.min(1.0) } else { 0.0 };
        if amount == 0.0 && self.amount == 0.0 {
            return;
        }
        self.node.set_position(vector(at));
        self.told
            .set_shader_parameter("centre", &vector(at).to_variant());
        if wind.distance(self.wind) > 0.01 {
            self.wind = wind;
            let down = vector(weather::carried(wind, self.falls));
            self.told.set_shader_parameter("down", &down.to_variant());
        }
        if still != self.still {
            self.still = still;
            self.node.set_speed_scale(if still { 0.0 } else { 1.0 });
        }
        if (amount - self.amount).abs() < 0.01 && (amount > 0.0) == (self.amount > 0.0) {
            return;
        }
        let starts = amount > 0.0 && self.amount == 0.0;
        self.amount = amount;
        self.told
            .set_shader_parameter("amount", &amount.to_variant());
        self.node.set_emitting(amount > 0.0);
        if starts {
            // From nothing: the air filled at once, as if it had been
            // falling (a weather that is held, a photo's).
            self.node.restart();
        }
    }
}

impl Falling {
    pub fn new() -> Self {
        let mut root = Node3D::new_alloc();
        // One that passes right before the camera is not drawn, and
        // fades in from there: no bar nor square across the picture.
        let near = |(least, whole): (f32, f32)| {
            let mut material = painted();
            material.set_flag(Flags::DISABLE_FOG, false);
            material.set_distance_fade(DistanceFadeMode::PIXEL_DITHER);
            material.set_distance_fade_min_distance(least);
            material.set_distance_fade_max_distance(whole);
            material
        };
        let streaks = near(STREAKS_FROM_M);
        let flakes = near(FLAKES_FROM_M);
        let mut layer = |mesh, material: &Gd<StandardMaterial3D>| {
            let mut node = MeshInstance3D::new_alloc();
            node.set_mesh(&array_mesh(&mesh));
            node.set_material_override(material);
            node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
            node.set_visible(false);
            root.add_child(&node);
            node
        };
        let rain = (0..weather::LAYERS)
            .map(|n| layer(weather::rain(n), &streaks))
            .collect();
        let snow = (0..weather::LAYERS)
            .map(|n| layer(weather::snow(n), &flakes))
            .collect();

        // A drop's splash where it meets the ground: a few specks thrown
        // up, which fall back at once.
        let mut thrown = ParticleProcessMaterial::new_gd();
        thrown.set_direction(Vector3::UP);
        thrown.set_spread(65.0);
        thrown.set_param_min(Parameter::INITIAL_LINEAR_VELOCITY, 0.7);
        thrown.set_param_max(Parameter::INITIAL_LINEAR_VELOCITY, 1.6);
        thrown.set_gravity(Vector3::new(0.0, -9.8, 0.0));
        let mut splashes = GpuParticles3D::new_alloc();
        splashes.set_name("Splashes");
        splashes.set_amount(DROPS.most / 2);
        splashes.set_lifetime(0.22);
        splashes.set_use_local_coordinates(false);
        splashes.set_process_material(&thrown);
        splashes.set_draw_pass_mesh(0, &array_mesh(&weather::speck(0.022, rgb(0xb9c3cf))));
        splashes.set_transform_align(TransformAlign::Z_BILLBOARD);
        splashes.set_material_override(&streaks);
        splashes.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        splashes.set_visibility_aabb(Aabb::new(
            Vector3::new(-60.0, -60.0, -60.0),
            Vector3::new(120.0, 120.0, 120.0),
        ));
        splashes.set_emitting(false);
        root.add_child(&splashes);

        let mut shader = Shader::new_gd();
        shader.set_code(include_str!("shaders/falling.gdshader"));

        // The rain's drops: streaks along the way they come.
        let mut drops = Shower::new(
            DROPS,
            Manner {
                falls: RAIN_FALLS,
                speeds: (0.92, 1.08),
                sizes: (0.75, 1.3),
                wanders: 0.0,
                streak: true,
                splashes: 2,
            },
            &shader,
            17,
        );
        drops
            .node
            .set_draw_pass_mesh(0, &array_mesh(&weather::drop()));
        drops.node.set_material_override(&streaks);
        root.add_child(&drops.node);
        drops.node.set_sub_emitter("../Splashes");

        // The snow's flakes: small squares turned to the camera, slow,
        // wandering a little; small and smaller: none looks like a square
        // near the camera.
        let mut crystals = Shower::new(
            FLAKES,
            Manner {
                falls: SNOW_FALLS,
                speeds: (0.75, 1.3),
                sizes: (0.5, 1.2),
                wanders: 0.45,
                streak: false,
                splashes: 0,
            },
            &shader,
            23,
        );
        crystals
            .node
            .set_draw_pass_mesh(0, &array_mesh(&weather::speck(0.05, rgb(0xf4f6f8))));
        crystals
            .node
            .set_transform_align(TransformAlign::Z_BILLBOARD);
        crystals.node.set_material_override(&flakes);
        root.add_child(&crystals.node);

        // What shelters from them, seen from above in a square around
        // the camera: looked at again only when it moves.
        let mut shelter = GpuParticlesCollisionHeightField3D::new_alloc();
        shelter.set_size(Vector3::new(SHELTER_M, SHELTER_M, SHELTER_M));
        shelter.set_resolution(Resolution::RESOLUTION_512);
        shelter.set_update_mode(UpdateMode::WHEN_MOVED);
        shelter.set_follow_camera_enabled(false);
        shelter.set_heightfield_mask(1 << (SHELTERS - 1));
        root.add_child(&shelter);

        Self {
            root,
            streaks,
            flakes,
            rain,
            snow,
            fallen: 0.0,
            flaked: 0.0,
            drops,
            crystals,
            shelter,
            sheltering: None,
            own: false,
            eye: None,
            passing: Vec3::ZERO,
        }
    }

    /// Which way they fall: as drops and flakes of their own (`own`), or
    /// as the layers.
    pub fn of_their_own(&mut self, own: bool) {
        self.own = own;
    }

    /// A frame of the rain and the snow.
    pub fn frame(&mut self, now: &Now) {
        self.fallen = (self.fallen + now.dt * RAIN_FALLS) % RAIN_BOX.y;
        self.flaked = (self.flaked + now.dt * SNOW_FALLS) % RAIN_BOX.y;
        let dim = Color::from_rgb(now.dim, now.dim, now.dim);
        self.streaks.set_albedo(dim);
        self.flakes.set_albedo(dim);
        // Nothing falls in a tunnel.
        let (rain, snow) = if now.sheltered {
            (0.0, 0.0)
        } else {
            (now.rain, now.snow)
        };

        // The layers, where they are the way taken.
        let layers = |amount: f32| {
            if self.own {
                0
            } else {
                weather::falling(amount)
            }
        };
        let shown = layers(rain);
        for (layer, node) in self.rain.iter_mut().enumerate() {
            let wanted = layer < shown;
            if node.is_visible() != wanted {
                node.set_visible(wanted);
            }
            // Two boxes high, the lower one around the camera, falling
            // by one box and again.
            if wanted {
                node.set_position(vector(
                    now.eye - Vec3::Y * (RAIN_BOX.y * 0.75 + self.fallen),
                ));
            }
        }
        let shown = layers(snow);
        // Drifting a little as it falls.
        let drift = Vec3::new((now.seconds * 0.4).sin(), 0.0, (now.seconds * 0.3).cos()) * 0.8;
        for (layer, node) in self.snow.iter_mut().enumerate() {
            let wanted = layer < shown;
            if node.is_visible() != wanted {
                node.set_visible(wanted);
            }
            if wanted {
                node.set_position(vector(
                    now.eye - Vec3::Y * (RAIN_BOX.y * 0.75 + self.flaked) + drift,
                ));
            }
        }

        // The drops and the flakes of their own.
        let (rain, snow) = if self.own { (rain, snow) } else { (0.0, 0.0) };
        let still = now.dt <= 0.0;
        // How fast the camera goes by: a drop is a streak along the way
        // it comes at it. A photo's drops keep theirs.
        if !still {
            let moved = now.eye - self.eye.unwrap_or(now.eye);
            self.passing = weather::passing(self.passing, moved, now.frame_s);
        }
        self.eye = Some(now.eye);
        let ahead = Vec3::new(now.ahead.x, 0.0, now.ahead.z).normalize_or_zero() * AHEAD_M;
        self.drops.fall(rain, now.eye + ahead, now.wind, still);
        self.crystals.fall(snow, now.eye + ahead, now.wind, still);
        if rain > 0.0 {
            self.drops
                .told
                .set_shader_parameter("passing", &vector(self.passing).to_variant());
        }
        if rain > 0.0 || snow > 0.0 {
            let at = weather::shelter_at(now.eye);
            if self.sheltering != Some(at) {
                self.sheltering = Some(at);
                self.shelter.set_position(vector(at));
            }
        }
    }
}
