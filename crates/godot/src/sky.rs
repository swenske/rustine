//! The sky of a route, as the Bevy game paints it: a dome around the
//! rider in the hour's colours, its stars, and the moon (`daylight::dome`,
//! `Dome::colors`, `moon_disc`), painted again twice a second; the
//! streak of a shooting star (`rustine_game::meteors`), every frame one
//! falls; and after a shower, a rainbow (`rustine_game::rainbow`), added
//! to the sky behind it.

use glam::Vec3;
use godot::classes::base_material_3d::{BlendMode, CullMode, Flags, ShadingMode};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{MeshInstance3D, Node3D, StandardMaterial3D};
use godot::obj::{Gd, NewAlloc, NewGd};
use rustine_game::daylight::{Daylight, Dome, SKY_M, dome, moon_disc};
use rustine_game::geometry::{FlatMesh, mix, rgb};
use rustine_game::meteors::Streak;
use rustine_game::rainbow;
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
    /// A shooting star's streak, added to the sky behind it.
    meteor: Gd<MeshInstance3D>,
    /// A rainbow's bows, added the same way.
    bow: Gd<MeshInstance3D>,
}

/// How wide a shooting star's head is, as a share of how far it is.
const STREAK_WIDE: f32 = 0.0018;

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
        let mut streaking = StandardMaterial3D::new_gd();
        streaking.set_shading_mode(ShadingMode::UNSHADED);
        streaking.set_blend_mode(BlendMode::ADD);
        streaking.set_cull_mode(CullMode::DISABLED);
        streaking.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
        streaking.set_flag(Flags::SRGB_VERTEX_COLOR, false);
        streaking.set_flag(Flags::DISABLE_FOG, true);
        let mut meteor = MeshInstance3D::new_alloc();
        meteor.set_material_override(&streaking);
        meteor.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        meteor.set_visible(false);
        root.add_child(&meteor);
        let mut bow = MeshInstance3D::new_alloc();
        bow.set_material_override(&streaking);
        bow.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        bow.set_visible(false);
        root.add_child(&bow);
        Self {
            root,
            shape,
            dome,
            node,
            moon_shape: moon_disc(),
            moon,
            meteor,
            bow,
        }
    }

    /// The rainbow, as much of it as the weather has (`strength`,
    /// `Weather::rainbow`) and the sun towards `sun` allows, its colours
    /// brought down by `by` as the sky's; painted again with the sky.
    pub fn rainbow(&mut self, strength: f32, sun: Vec3, by: f32) {
        let strength = strength * rainbow::seen(sun);
        let shown = strength > 0.01;
        if self.bow.is_visible() != shown {
            self.bow.set_visible(shown);
        }
        if !shown {
            return;
        }
        let (m, colors) = rainbow::bows(sun, SKY_M * 0.85);
        let lit = strength * by;
        let colors: Vec<[f32; 4]> = colors
            .into_iter()
            .map(|c| [c[0] * lit, c[1] * lit, c[2] * lit, 1.0])
            .collect();
        self.bow.set_mesh(&repainted(&m, &colors));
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

    /// The shooting star falling, if one is, its colours brought down by
    /// `by` as the sky's: a sliver from its bright head to its tail, which
    /// fades into the sky.
    pub fn meteor(&mut self, streak: Option<Streak>, by: f32) {
        let Some(streak) = streak.filter(|streak| streak.bright > 0.01) else {
            if self.meteor.is_visible() {
                self.meteor.set_visible(false);
            }
            return;
        };
        let far = SKY_M * 0.9;
        let (head, tail) = (streak.head * far, streak.tail * far);
        let side = (head - tail).cross(head).normalize_or(Vec3::Y) * far * STREAK_WIDE;
        let mut m = FlatMesh::new();
        let white = rgb(0xffffff);
        // Both faces are drawn: the corners as they come.
        m.tri(head + side, head - side, tail - side * 0.15, white);
        m.tri(head + side, tail - side * 0.15, tail + side * 0.15, white);
        let lit = 1.6 * streak.bright * by;
        let (glow, none) = ([0.85 * lit, 0.92 * lit, lit, 1.0], [0.0, 0.0, 0.0, 1.0]);
        let colors = [glow, glow, none, glow, none, none];
        self.meteor.set_mesh(&repainted(&m, &colors));
        if !self.meteor.is_visible() {
            self.meteor.set_visible(true);
        }
    }

    /// The dome stays around the rider, on the ground.
    pub fn carry(&mut self, rider: Vec3) {
        self.root.set_position(vector(rider.with_y(0.0)));
    }
}
