//! Faceted meshes: every triangle carries its own normal and colour, which
//! gives the flat-shaded low-poly look. Everything in the world is built
//! with [`FlatMesh`] and drawn with one vertex-coloured material.
//!
//! When light is worked out by tracing rays (`raytracing.rs`), meshes are
//! built another way, the only one rays can be traced through: no colours
//! in the vertices, where the engine does not look for them, but for each
//! face the place of its colour in a palette, a texture the material
//! reads ([`palette`], [`palette_uv`]); and an index, and tangents.
//!
//! [`FlatMesh`] itself, with the shapes and colours, is the game's own
//! (`rustine_game::geometry`): here it becomes Bevy's mesh ([`BevyMesh`]).

use std::sync::atomic::{AtomicBool, Ordering};

use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::image::ImageSampler;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

pub use rustine_game::geometry::{FlatMesh, mix, rgb};

/// Whether meshes are built for rays to be traced through them: decided
/// once, at start, before the first mesh.
static FOR_RAYS: AtomicBool = AtomicBool::new(false);

/// From now on, meshes are built for rays to be traced through them.
pub fn build_for_rays() {
    FOR_RAYS.store(true, Ordering::Relaxed);
}

/// The levels of red, of green and of blue the palette has: 128 each,
/// two million colours, a step nobody sees.
const LEVELS: usize = 128;
/// The palette is that many squares of red by green, one for each level
/// of blue, in rows of sixteen.
const ACROSS: usize = 16;

/// The level a part of a linear colour falls on.
fn level(linear: f32) -> usize {
    let srgb = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (srgb.clamp(0.0, 1.0) * (LEVELS - 1) as f32).round() as usize
}

/// Where a colour is in the palette: the middle of its point.
pub fn palette_uv(color: [f32; 4]) -> [f32; 2] {
    let (r, g, b) = (level(color[0]), level(color[1]), level(color[2]));
    let (x, y) = ((b % ACROSS) * LEVELS + r, (b / ACROSS) * LEVELS + g);
    [
        (x as f32 + 0.5) / (ACROSS * LEVELS) as f32,
        (y as f32 + 0.5) / (LEVELS * LEVELS / ACROSS) as f32,
    ]
}

/// The palette: every colour a face can have, each at its place, read
/// point by point (nothing is blended between two neighbours, which are
/// not neighbours in colour).
pub fn palette() -> Image {
    let (width, height) = (ACROSS * LEVELS, LEVELS * LEVELS / ACROSS);
    let byte = |level: usize| (level * 255 / (LEVELS - 1)) as u8;
    let mut data = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let b = (y / LEVELS) * ACROSS + x / LEVELS;
            data.extend_from_slice(&[byte(x % LEVELS), byte(y % LEVELS), byte(b), 255]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: width as u32,
            height: height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// A [`FlatMesh`] as Bevy's mesh.
pub trait BevyMesh {
    fn build(self) -> Mesh;
    /// A mesh that is drawn and never touched again, with the box it
    /// stands in: the engine keeps it on the graphics card only, which
    /// halves what a whole country takes in memory, and no longer has
    /// the mesh at hand to work out the box by itself.
    fn build_still(self) -> (Mesh, Aabb);
    /// A mesh with its colours in its vertices whatever the light is
    /// worked out with: for what is painted rather than lit (the sky),
    /// or brighter than a palette goes (the clouds). Rays go through it
    /// as if it were not there.
    fn build_painted(self) -> Mesh;
}

impl BevyMesh for FlatMesh {
    fn build(self) -> Mesh {
        build_for(self, RenderAssetUsages::default())
    }

    fn build_still(self) -> (Mesh, Aabb) {
        let mut low = Vec3::splat(f32::MAX);
        let mut high = Vec3::splat(f32::MIN);
        for p in self.positions() {
            low = low.min(Vec3::from_array(*p));
            high = high.max(Vec3::from_array(*p));
        }
        let around = if self.positions().is_empty() {
            Aabb::default()
        } else {
            Aabb::from_min_max(low, high)
        };
        (build_for(self, RenderAssetUsages::RENDER_WORLD), around)
    }

    fn build_painted(self) -> Mesh {
        painted(self, RenderAssetUsages::default())
    }
}

fn painted(m: FlatMesh, usages: RenderAssetUsages) -> Mesh {
    let (positions, normals, colors) = m.into_parts();
    Mesh::new(PrimitiveTopology::TriangleList, usages)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
}

fn build_for(m: FlatMesh, usages: RenderAssetUsages) -> Mesh {
    if !FOR_RAYS.load(Ordering::Relaxed) {
        return painted(m, usages);
    }
    let (positions, normals, colors) = m.into_parts();
    // What rays can be traced through: positions, normals, texture
    // coordinates and tangents, nothing else, and an index of 32 bits.
    let count = positions.len() as u32;
    let places: Vec<[f32; 2]> = colors.iter().map(|c| palette_uv(*c)).collect();
    // No texture is laid on a face: any direction in its plane does.
    let tangents: Vec<[f32; 4]> = normals
        .iter()
        .map(|n| {
            let tangent = Vec3::from_array(*n).any_orthonormal_vector();
            [tangent.x, tangent.y, tangent.z, 1.0]
        })
        .collect();
    Mesh::new(PrimitiveTopology::TriangleList, usages)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, places)
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
        .with_inserted_indices(Indices::U32((0..count).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_found_at_its_place_in_the_palette() {
        let image = palette();
        let (width, height) = (image.width() as usize, image.height() as usize);
        assert_eq!((width, height), (2048, 1024));
        let data = image.data.as_ref().unwrap();
        for hex in [0x000000, 0xffffff, 0xf2dcb3, 0x3f93ea, 0x2f2c2a, 0xc8553d] {
            let [u, v] = palette_uv(rgb(hex));
            assert!((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v));
            // The point the coordinates fall in, read as a shader that
            // blends nothing reads it.
            let (x, y) = ((u * width as f32) as usize, (v * height as f32) as usize);
            let found = &data[(y * width + x) * 4..][..4];
            let [_, r, g, b] = hex.to_be_bytes();
            for (found, wanted) in found.iter().zip([r, g, b]) {
                assert!(
                    found.abs_diff(wanted) <= 1,
                    "{hex:06x}: {found} for {wanted}"
                );
            }
            assert_eq!(found[3], 255);
        }
        // Brighter than white is white: the palette has nothing above.
        assert_eq!(palette_uv([3.0, 3.0, 3.0, 1.0]), palette_uv(rgb(0xffffff)));
    }

    #[test]
    fn colours_are_as_bevy_makes_them() {
        for byte in 0..=255u8 {
            let hex = u32::from(byte) * 0x010101;
            let ours = rgb(hex);
            let bevy = Color::srgb_u8(byte, byte, byte).to_linear().to_f32_array();
            assert_eq!(ours, bevy, "{byte}");
        }
    }

    #[test]
    fn the_box_around_a_still_mesh_holds_all_of_it() {
        let mut m = FlatMesh::new();
        for (x, z) in [(50.0, 50.0), (150.0, 150.0), (-50.0, -50.0)] {
            let at = Vec3::new(x, 0.0, z);
            m.tri_facing(at, at + Vec3::X, at + Vec3::Z, Vec3::Y, rgb(0x808080));
        }
        let (_, around) = m.build_still();
        assert!((Vec3::from(around.min()) - Vec3::new(-50.0, 0.0, -50.0)).length() < 1e-3);
        assert!((Vec3::from(around.max()) - Vec3::new(151.0, 0.0, 151.0)).length() < 1e-3);
    }
}
