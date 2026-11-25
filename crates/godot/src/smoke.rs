//! Smoke from the chimneys (`rustine_game::smoke`): a handful of plumes,
//! each soft puffs that rise, swell, drift with the ride's wind and thin
//! out, moved to the nearest chimneys that smoke as the rider goes.
//! Painted, as the rain is: brought down as the light is.

use glam::Vec3;
use godot::builtin::{Color, PackedColorArray, PackedFloat32Array, Vector2, Vector3};
use godot::classes::base_material_3d::{
    BillboardMode, CullMode, Flags, ShadingMode, TextureParam, Transparency,
};
use godot::classes::cpu_particles_3d::{DrawOrder, EmissionShape, Parameter};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::gradient_texture_2d::Fill;
use godot::classes::{
    CpuParticles3D, Curve, Gradient, GradientTexture2D, Node3D, QuadMesh, StandardMaterial3D,
};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::season::Season;
use rustine_game::smoke::{self, PLUMES};

use crate::convert::vector;

/// How often the plumes go to the nearest chimneys, seconds.
const PICK_EVERY_S: f32 = 1.0;
/// How long a puff lives, seconds.
const PUFF_S: f64 = 9.0;

pub struct Smoke {
    pub root: Gd<Node3D>,
    /// Each plume, and the chimney it is on.
    plumes: Vec<(Gd<CpuParticles3D>, Option<Vec3>)>,
    material: Gd<StandardMaterial3D>,
    since: f32,
}

fn gradient(stops: &[(f32, Color)]) -> Gd<Gradient> {
    let mut gradient = Gradient::new_gd();
    gradient.set_offsets(
        &stops
            .iter()
            .map(|(at, _)| *at)
            .collect::<PackedFloat32Array>(),
    );
    gradient.set_colors(&stops.iter().map(|(_, c)| *c).collect::<PackedColorArray>());
    gradient
}

impl Smoke {
    /// The plumes of a route, its wind from `seed`.
    pub fn new(seed: u32) -> Self {
        let mut root = Node3D::new_alloc();
        let wind = smoke::wind(seed);
        // A soft round puff, its edge gone.
        let white = |a: f32| Color::from_rgba(1.0, 1.0, 1.0, a);
        let mut texture = GradientTexture2D::new_gd();
        texture.set_gradient(&gradient(&[
            (0.0, white(1.0)),
            (0.55, white(0.7)),
            (1.0, white(0.0)),
        ]));
        texture.set_fill(Fill::RADIAL);
        texture.set_fill_from(Vector2::new(0.5, 0.5));
        texture.set_fill_to(Vector2::new(1.0, 0.5));
        texture.set_width(64);
        texture.set_height(64);
        let mut material = StandardMaterial3D::new_gd();
        material.set_shading_mode(ShadingMode::UNSHADED);
        material.set_transparency(Transparency::ALPHA);
        material.set_billboard_mode(BillboardMode::PARTICLES);
        material.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
        material.set_cull_mode(CullMode::DISABLED);
        material.set_texture(TextureParam::ALBEDO, &texture);
        let mut quad = QuadMesh::new_gd();
        quad.set_size(Vector2::new(1.0, 1.0));
        quad.set_material(&material);
        // Over its life a puff comes in, then thins out; and swells.
        let fade = gradient(&[
            (0.0, white(0.0)),
            (0.08, white(0.85)),
            (0.45, white(0.55)),
            (1.0, white(0.0)),
        ]);
        let mut swell = Curve::new_gd();
        swell.add_point(Vector2::new(0.0, 0.3));
        swell.add_point(Vector2::new(1.0, 1.0));
        let plumes = (0..PLUMES)
            .map(|_| {
                let mut plume = CpuParticles3D::new_alloc();
                plume.set_amount(26);
                plume.set_lifetime(PUFF_S);
                plume.set_pre_process_time(PUFF_S);
                plume.set_mesh(&quad);
                plume.set_use_local_coordinates(false);
                plume.set_draw_order(DrawOrder::VIEW_DEPTH);
                plume.set_emission_shape(EmissionShape::SPHERE);
                plume.set_emission_sphere_radius(0.12);
                plume.set_direction(Vector3::UP);
                plume.set_spread(8.0);
                for (param, low, high) in [
                    (Parameter::INITIAL_LINEAR_VELOCITY, 0.45, 0.7),
                    (Parameter::DAMPING, 0.04, 0.08),
                    (Parameter::SCALE, 1.6, 2.6),
                    (Parameter::ANGLE, 0.0, 360.0),
                ] {
                    plume.set_param_min(param, low);
                    plume.set_param_max(param, high);
                }
                plume.set_param_curve(Parameter::SCALE, &swell);
                plume.set_color_ramp(&fade);
                // It rises, and the wind takes it.
                plume.set_gravity(vector(wind * 0.18 + Vec3::Y * 0.05));
                plume.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                plume.set_emitting(false);
                root.add_child(&plume);
                (plume, None)
            })
            .collect();
        Self {
            root,
            plumes,
            material,
            since: PICK_EVERY_S,
        }
    }

    /// A frame later (`dt`): the plumes on a volcano's `vents` and on the
    /// `chimneys` that smoke at this `hour` in this `season` nearest to the
    /// `rider`, their grey brought down by `dim` (`light::painted_dim`).
    pub fn step(
        &mut self,
        (chimneys, vents): (&[Vec3], &[Vec3]),
        rider: Vec3,
        hour: f32,
        season: Season,
        dim: f32,
        dt: f32,
    ) {
        self.material
            .set_albedo(Color::from_rgb(0.7 * dim, 0.7 * dim, 0.72 * dim));
        self.since += dt;
        if self.since < PICK_EVERY_S {
            return;
        }
        self.since = 0.0;
        let wanted = smoke::plumes(chimneys, vents, rider, hour, season);
        // A plume stays on its chimney while it is wanted; the others go
        // to the chimneys left, or stop and let their last puffs go.
        let mut left: Vec<Vec3> = wanted
            .iter()
            .copied()
            .filter(|at| !self.plumes.iter().any(|(_, on)| *on == Some(*at)))
            .collect();
        for (plume, on) in &mut self.plumes {
            if on.is_some_and(|at| wanted.contains(&at)) {
                continue;
            }
            match left.pop() {
                Some(at) => {
                    plume.set_position(vector(at));
                    plume.restart();
                    plume.set_emitting(true);
                    *on = Some(at);
                }
                None => {
                    if on.take().is_some() {
                        plume.set_emitting(false);
                    }
                }
            }
        }
    }
}
