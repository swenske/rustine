//! A [`FlatMesh`] as Godot's mesh, and what everything is drawn with: the
//! one material, and the same as a shader for the squares of the world
//! ([`Materials`]).

use godot::builtin::{PackedColorArray, PackedVector3Array, VarArray, Variant};
use godot::classes::base_material_3d::Flags;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, Material, MeshInstance3D, Shader, ShaderMaterial, StandardMaterial3D,
};
use godot::meta::ToGodot;
use godot::obj::{EngineEnum, Gd, Inherits, NewAlloc, NewGd};
use rustine_game::geometry::FlatMesh;

use crate::convert::{corner, vector};

/// What the world is lit with.
#[derive(Clone)]
pub struct Materials {
    /// The one material ([`material`]): the models, the velodrome, what
    /// moves, the clouds.
    pub lit: Gd<StandardMaterial3D>,
    /// The same for the squares of a route's world, as a shader
    /// (`shaders/land.gdshader`): the ground answers the weather there.
    pub land: Gd<ShaderMaterial>,
    /// And for what sways in the wind (`shaders/swaying.gdshader`): the
    /// trees, each corner moved by as much as it says it sways.
    pub swaying: Gd<ShaderMaterial>,
    /// Whether what sways does (the video settings; not in the light
    /// mode): else it is drawn as all that is lit.
    pub windy: bool,
    /// How wet the ground was last said to be, and the wind.
    wet: f32,
    wind: glam::Vec2,
    /// How long the world has stood still since the start, seconds.
    held: f32,
}

impl Materials {
    pub fn new() -> Self {
        let mut shader = Shader::new_gd();
        shader.set_code(include_str!("shaders/land.gdshader"));
        let mut land = ShaderMaterial::new_gd();
        land.set_shader(&shader);
        let mut shader = Shader::new_gd();
        shader.set_code(include_str!("shaders/swaying.gdshader"));
        let mut swaying = ShaderMaterial::new_gd();
        swaying.set_shader(&shader);
        Self {
            lit: material(),
            land,
            swaying,
            windy: true,
            wet: 0.0,
            wind: glam::Vec2::ZERO,
            held: 0.0,
        }
    }

    /// What the trees and what grows at their feet are drawn with: what
    /// sways, or, without wind, the one material.
    pub fn sways(&self) -> Gd<Material> {
        if self.windy {
            self.swaying.clone().upcast()
        } else {
            self.lit.clone().upcast()
        }
    }

    /// The wind: which way it blows on the ground (east, south) as long
    /// as it is strong, 0 to 1 and a little more; and, of the frame's
    /// `delta` seconds, how many the world stood `still`: what sways
    /// holds its lean meanwhile. Told only as it changes.
    pub fn blow(&mut self, wind: glam::Vec2, still: f32) {
        if wind.distance(self.wind) > 0.004 {
            self.wind = wind;
            let said = godot::builtin::Vector2::new(wind.x, wind.y);
            self.swaying
                .set_shader_parameter("wind", &said.to_variant());
        }
        if still > 0.0 {
            self.held += still;
            self.swaying
                .set_shader_parameter("held", &self.held.to_variant());
        }
    }

    /// How wet the ground is, 0 to 1
    /// (`rustine_game::weather::Weather::soaked`): what a road is made of
    /// shines for it. Told only as it changes.
    pub fn soak(&mut self, wet: f32) {
        let wet = wet.clamp(0.0, 1.0);
        if (wet - self.wet).abs() < 0.004 && (wet == 0.0) == (self.wet == 0.0) {
            return;
        }
        self.wet = wet;
        self.land.set_shader_parameter("wet", &wet.to_variant());
    }
}

/// The same triangles, colours in their corners. Godot sees the front of
/// a face where its corners turn the other way than they do in the game's
/// meshes: each triangle's second and third corners swap.
pub fn array_mesh(m: &FlatMesh) -> Gd<ArrayMesh> {
    repainted(m, m.colors())
}

/// The same, in other colours: one for each corner.
pub fn repainted(m: &FlatMesh, colors: &[[f32; 4]]) -> Gd<ArrayMesh> {
    let mut mesh = ArrayMesh::new_gd();
    let (positions, normals) = (m.positions(), m.normals());
    if positions.is_empty() {
        return mesh;
    }
    let order = (0..positions.len() / 3).flat_map(|t| [3 * t, 3 * t + 2, 3 * t + 1]);
    let (mut v, mut n, mut c) = (Vec::new(), Vec::new(), Vec::new());
    for i in order {
        v.push(vector(glam::Vec3::from_array(positions[i])));
        n.push(vector(glam::Vec3::from_array(normals[i])));
        c.push(corner(colors[i]));
    }
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(
        ArrayType::VERTEX.ord() as usize,
        &PackedVector3Array::from(v.as_slice()).to_variant(),
    );
    arrays.set(
        ArrayType::NORMAL.ord() as usize,
        &PackedVector3Array::from(n.as_slice()).to_variant(),
    );
    arrays.set(
        ArrayType::COLOR.ord() as usize,
        &PackedColorArray::from(c.as_slice()).to_variant(),
    );
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}

/// The one material: the colour is in the corners (in sRGB, read back as
/// linear: `convert::corner`), on a rough surface that reflects little (as the Bevy game's: roughness 0.92,
/// reflectance 0.2, that is 0.64 % at normal incidence).
pub fn material() -> Gd<StandardMaterial3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
    material.set_flag(Flags::SRGB_VERTEX_COLOR, true);
    material.set_roughness(0.92);
    material.set_metallic(0.0);
    material.set_specular(0.08);
    material
}

/// The riders' (the rider's own, those riding together, the pacers): the
/// one material, and where a tree or a house hides one, its silhouette
/// in a light coral seen through it (Godot's stencil, in X-ray), so
/// that nobody is lost from sight; off in the photo mode ([`see_through`]).
pub fn riders() -> Gd<StandardMaterial3D> {
    let mut material = material();
    see_through(&mut material, true);
    // A light coral, against the greens of the woods and the reds of a
    // brick wall alike.
    material.set_stencil_effect_color(godot::builtin::Color::from_rgba(1.0, 0.72, 0.6, 0.8));
    material
}

/// Whether the riders show through what hides them.
pub fn see_through(material: &mut Gd<StandardMaterial3D>, on: bool) {
    use godot::classes::base_material_3d::StencilMode;
    material.set_stencil_mode(if on {
        StencilMode::XRAY
    } else {
        StencilMode::DISABLED
    });
}

/// A ghost's: the colours in the corners, pale, seen through, glowing a
/// little so that it shows at night too.
pub fn ghost() -> Gd<StandardMaterial3D> {
    use godot::classes::base_material_3d::{Feature, Transparency};
    let mut material = material();
    material.set_transparency(Transparency::ALPHA_DEPTH_PRE_PASS);
    material.set_albedo(godot::builtin::Color::from_rgba(0.82, 0.9, 1.0, 0.4));
    material.set_feature(Feature::EMISSION, true);
    material.set_emission(godot::builtin::Color::from_rgb(0.55, 0.7, 0.9));
    material.set_emission_energy_multiplier(0.25);
    material
}

/// Water: its colour in its corners as the ground's, but smooth and
/// shining, its surface rippled by small waves (a normal map of noise,
/// laid on it from above in the world's metres, which [`ripple`] moves):
/// the sun glitters on it, a road of light towards a low sun.
pub fn water() -> Gd<StandardMaterial3D> {
    use godot::classes::base_material_3d::{Feature, TextureParam};
    use godot::classes::{FastNoiseLite, NoiseTexture2D};
    let mut material = StandardMaterial3D::new_gd();
    material.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
    material.set_flag(Flags::SRGB_VERTEX_COLOR, true);
    material.set_roughness(0.12);
    material.set_metallic(0.0);
    material.set_specular(0.7);
    let mut noise = FastNoiseLite::new_gd();
    noise.set_frequency(0.035);
    noise.set_fractal_octaves(3);
    let mut waves = NoiseTexture2D::new_gd();
    waves.set_width(512);
    waves.set_height(512);
    waves.set_seamless(true);
    waves.set_as_normal_map(true);
    waves.set_bump_strength(3.0);
    waves.set_noise(&noise);
    material.set_feature(Feature::NORMAL_MAPPING, true);
    material.set_texture(TextureParam::NORMAL, &waves);
    material.set_normal_scale(0.7);
    material.set_flag(Flags::UV1_USE_TRIPLANAR, true);
    material.set_flag(Flags::UV1_USE_WORLD_TRIPLANAR, true);
    material.set_uv1_scale(godot::builtin::Vector3::new(
        WAVES_PER_M,
        WAVES_PER_M,
        WAVES_PER_M,
    ));
    material
}

/// How many times the waves' pattern repeats a metre: once every 20 m.
const WAVES_PER_M: f32 = 0.05;

/// The water's waves `t` seconds on, drifting slowly one way; and how it
/// shines in this darkness (0 by day, 1 at night): the sun glitters on
/// it, the night's light (a moon brighter than life) hardly, and at night
/// it is dark, not the blue of a lit day.
pub fn ripple(material: &mut Gd<StandardMaterial3D>, t: f32, night: f32) {
    let drift = t * 0.6 * WAVES_PER_M;
    material.set_uv1_offset(godot::builtin::Vector3::new(drift, 0.0, drift * 0.6));
    let night = night.clamp(0.0, 1.0);
    material.set_specular(0.7 - 0.6 * night);
    material.set_roughness(0.12 + 0.5 * night);
    let lit = 1.0 - 0.6 * night;
    material.set_albedo(godot::builtin::Color::from_rgb(lit, lit, lit));
}

/// What is painted rather than lit (an aircraft far up, the rain): its
/// corners' colours as they are, out of the haze, under no light and
/// casting nothing.
pub fn painted() -> Gd<StandardMaterial3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_shading_mode(godot::classes::base_material_3d::ShadingMode::UNSHADED);
    material.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
    material.set_flag(Flags::SRGB_VERTEX_COLOR, true);
    material.set_flag(Flags::DISABLE_FOG, true);
    material
}

/// What glows by itself (a lit window, a lamp), as the Bevy game's
/// emissive `glow` (linear); its strength is the shell's to bring down as
/// the camera opens ([`glow_at`]).
pub fn glowing(albedo: [f32; 4], glow: [f32; 3]) -> (Gd<StandardMaterial3D>, f32) {
    let mut material = StandardMaterial3D::new_gd();
    material.set_albedo(crate::convert::srgb(albedo));
    material.set_feature(godot::classes::base_material_3d::Feature::EMISSION, true);
    let strongest = glow[0].max(glow[1]).max(glow[2]).max(1e-6);
    material.set_emission(crate::convert::srgb([
        glow[0] / strongest,
        glow[1] / strongest,
        glow[2] / strongest,
        1.0,
    ]));
    (material, strongest)
}

/// How much brighter than their colours stained glass and clock faces
/// lit from behind are, before the camera's dimming: brighter, the
/// tone mapping washes the glass's deep colours out to pastels.
const BACKLIT: f32 = 2.6;

/// What is lit from behind in its own colours, its corners' (stained
/// glass, a clock's face): under no light, in the haze; as strong as
/// [`backlit_at`] says.
pub fn backlit() -> Gd<StandardMaterial3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_shading_mode(godot::classes::base_material_3d::ShadingMode::UNSHADED);
    material.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
    material.set_flag(Flags::SRGB_VERTEX_COLOR, true);
    material
}

/// Brings what is lit from behind to its strength, `by` the painted
/// colours' dimming (`light::painted_dim`).
pub fn backlit_at(material: &mut Gd<StandardMaterial3D>, by: f32) {
    let k = BACKLIT * by;
    material.set_albedo(godot::builtin::Color::from_rgba(k, k, k, 1.0));
}

/// How much brighter than its colours a volcano's lava is, by day and at
/// night: by day under the glow's threshold, or the glow of so large a
/// lake tints and darkens the whole picture.
const LAVA_DAY: f32 = 0.9;
const LAVA_NIGHT: f32 = 3.4;

/// Brings lava to its strength in this darkness (0 by day, 1 at night),
/// `by` the painted colours' dimming: it glows day and night.
pub fn lava_at(material: &mut Gd<StandardMaterial3D>, night: f32, by: f32) {
    let k = (LAVA_DAY + (LAVA_NIGHT - LAVA_DAY) * night) * by;
    material.set_albedo(godot::builtin::Color::from_rgba(k, k, k, 1.0));
}

/// How much brighter than its colours a city's neon is, by day (under
/// the glow's threshold) and at night.
const NEON_DAY: f32 = 0.95;
const NEON_NIGHT: f32 = 2.8;

/// Brings neon to its strength in this darkness, `by` the painted
/// colours' dimming.
pub fn neon_at(material: &mut Gd<StandardMaterial3D>, night: f32, by: f32) {
    let k = (NEON_DAY + (NEON_NIGHT - NEON_DAY) * night) * by;
    material.set_albedo(godot::builtin::Color::from_rgba(k, k, k, 1.0));
}

/// A glowing material as strong as the Bevy game's, `by` the painted
/// colours' dimming (`light::painted_dim`).
pub fn glow_at(material: &mut Gd<StandardMaterial3D>, strongest: f32, by: f32) {
    material.set_emission_energy_multiplier(strongest * by);
}

/// A node that draws this mesh with that material.
pub fn instance(m: &FlatMesh, material: &Gd<impl Inherits<Material>>) -> Gd<MeshInstance3D> {
    let mut node = MeshInstance3D::new_alloc();
    node.set_mesh(&array_mesh(m));
    node.set_material_override(material);
    node
}
