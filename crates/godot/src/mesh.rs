//! A [`FlatMesh`] as Godot's mesh, and the one material everything is
//! drawn with.

use godot::builtin::{PackedColorArray, PackedVector3Array, VarArray, Variant};
use godot::classes::base_material_3d::Flags;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, MeshInstance3D, StandardMaterial3D};
use godot::meta::ToGodot;
use godot::obj::{EngineEnum, Gd, NewAlloc, NewGd};
use rustine_game::geometry::FlatMesh;

use crate::convert::{linear, vector};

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
        c.push(linear(colors[i]));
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

/// The one material: the colour is in the corners, linear, on a rough
/// surface that reflects little (as the Bevy game's: roughness 0.92,
/// reflectance 0.2, that is 0.64 % at normal incidence).
pub fn material() -> Gd<StandardMaterial3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
    material.set_flag(Flags::SRGB_VERTEX_COLOR, false);
    material.set_roughness(0.92);
    material.set_metallic(0.0);
    material.set_specular(0.08);
    material
}

/// What is painted rather than lit (the sky): its corners' colours as
/// they are, linear, out of the haze, under no light and casting nothing.
pub fn painted() -> Gd<StandardMaterial3D> {
    let mut material = StandardMaterial3D::new_gd();
    material.set_shading_mode(godot::classes::base_material_3d::ShadingMode::UNSHADED);
    material.set_flag(Flags::ALBEDO_FROM_VERTEX_COLOR, true);
    material.set_flag(Flags::SRGB_VERTEX_COLOR, false);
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

/// A glowing material as strong as the Bevy game's, `by` the painted
/// colours' dimming (`light::painted_dim`).
pub fn glow_at(material: &mut Gd<StandardMaterial3D>, strongest: f32, by: f32) {
    material.set_emission_energy_multiplier(strongest * by);
}

/// A node that draws this mesh with that material.
pub fn instance(m: &FlatMesh, material: &Gd<StandardMaterial3D>) -> Gd<MeshInstance3D> {
    let mut node = MeshInstance3D::new_alloc();
    node.set_mesh(&array_mesh(m));
    node.set_material_override(material);
    node
}
