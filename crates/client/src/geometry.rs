//! Faceted meshes: every triangle carries its own normal and colour, which
//! gives the flat-shaded low-poly look. Everything in the world is built
//! with [`FlatMesh`] and drawn with one vertex-coloured material.
//!
//! When light is worked out by tracing rays (`raytracing.rs`), meshes are
//! built another way, the only one rays can be traced through: no colours
//! in the vertices, where the engine does not look for them, but for each
//! face the place of its colour in a palette, a texture the material
//! reads ([`palette`], [`palette_uv`]); and an index, and tangents.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::image::ImageSampler;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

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

/// An sRGB colour given as `0xRRGGBB`, converted to the linear RGBA that
/// vertex colours use.
pub fn rgb(hex: u32) -> [f32; 4] {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::srgb_u8(r, g, b).to_linear().to_f32_array()
}

/// Mixes two linear colours.
pub fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

#[derive(Default, Clone)]
pub struct FlatMesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl FlatMesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn triangle_count(&self) -> usize {
        self.positions.len() / 3
    }

    /// The same triangles in several meshes, one for each square of
    /// ground of `side` metres they stand on: the engine then leaves out
    /// those that are out of sight, which one mesh for a whole country
    /// never is.
    pub fn tiles(self, side: f32) -> Vec<FlatMesh> {
        let mut tiles: BTreeMap<(i32, i32), FlatMesh> = BTreeMap::new();
        for k in (0..self.positions.len()).step_by(3) {
            let [a, b, c] = [0, 1, 2].map(|corner| Vec3::from_array(self.positions[k + corner]));
            let middle = (a + b + c) / 3.0;
            let square = (
                (middle.x / side).floor() as i32,
                (middle.z / side).floor() as i32,
            );
            let tile = tiles.entry(square).or_default();
            tile.positions.extend_from_slice(&self.positions[k..k + 3]);
            tile.normals.extend_from_slice(&self.normals[k..k + 3]);
            tile.colors.extend_from_slice(&self.colors[k..k + 3]);
        }
        tiles.into_values().collect()
    }

    /// Every corner of every triangle.
    #[cfg(test)]
    pub fn corners(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.positions.iter().map(|p| Vec3::from_array(*p))
    }

    /// The middle of each four-sided face and which way it looks, for a
    /// mesh made of them only (as `faces_of` makes one).
    pub fn quad_middles(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        self.positions
            .chunks_exact(6)
            .zip(self.normals.chunks_exact(6))
            .map(|(corners, normals)| {
                let middle = corners.iter().map(|c| Vec3::from_array(*c)).sum::<Vec3>() / 6.0;
                (middle, Vec3::from_array(normals[0]))
            })
    }

    /// Every triangle: its three corners and its colour.
    #[cfg(test)]
    pub fn faces(&self) -> impl Iterator<Item = ([Vec3; 3], [f32; 4])> + '_ {
        self.positions
            .chunks_exact(3)
            .zip(self.colors.chunks_exact(3))
            .map(|(corners, colors)| {
                (
                    [0, 1, 2].map(|corner| Vec3::from_array(corners[corner])),
                    colors[0],
                )
            })
    }

    /// Adds a triangle as given: counter-clockwise seen from the front.
    pub fn tri(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 4]) {
        let n = (b - a).cross(c - a).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        for p in [a, b, c] {
            self.positions.push(p.to_array());
            self.normals.push(n.to_array());
            self.colors.push(color);
        }
    }

    /// Adds a triangle facing `toward` (a direction).
    pub fn tri_facing(&mut self, a: Vec3, b: Vec3, c: Vec3, toward: Vec3, color: [f32; 4]) {
        if (b - a).cross(c - a).dot(toward) >= 0.0 {
            self.tri(a, b, c, color);
        } else {
            self.tri(a, c, b, color);
        }
    }

    /// Adds a triangle facing away from `inside` (a point).
    pub fn tri_outward(&mut self, a: Vec3, b: Vec3, c: Vec3, inside: Vec3, color: [f32; 4]) {
        let centroid = (a + b + c) / 3.0;
        self.tri_facing(a, b, c, centroid - inside, color);
    }

    /// Adds the quad `a b c d` (a closed loop) facing `toward`.
    pub fn quad_facing(
        &mut self,
        a: Vec3,
        b: Vec3,
        c: Vec3,
        d: Vec3,
        toward: Vec3,
        color: [f32; 4],
    ) {
        self.tri_facing(a, b, c, toward, color);
        self.tri_facing(a, c, d, toward, color);
    }

    /// Adds the quad on both sides, for thin walls seen from either side.
    pub fn quad_both(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, toward: Vec3, color: [f32; 4]) {
        self.quad_facing(a, b, c, d, toward, color);
        self.quad_facing(a, b, c, d, -toward, color);
    }

    /// A box with half sizes `half`, rotated then moved to `center`.
    pub fn cuboid(&mut self, center: Vec3, half: Vec3, rotation: Quat, color: [f32; 4]) {
        let corner = |x: f32, y: f32, z: f32| center + rotation * (half * Vec3::new(x, y, z));
        let faces = [
            [(-1., -1., 1.), (1., -1., 1.), (1., 1., 1.), (-1., 1., 1.)],
            [
                (-1., -1., -1.),
                (-1., 1., -1.),
                (1., 1., -1.),
                (1., -1., -1.),
            ],
            [(1., -1., -1.), (1., 1., -1.), (1., 1., 1.), (1., -1., 1.)],
            [
                (-1., -1., -1.),
                (-1., -1., 1.),
                (-1., 1., 1.),
                (-1., 1., -1.),
            ],
            [(-1., 1., -1.), (-1., 1., 1.), (1., 1., 1.), (1., 1., -1.)],
            [
                (-1., -1., -1.),
                (1., -1., -1.),
                (1., -1., 1.),
                (-1., -1., 1.),
            ],
        ];
        for face in faces {
            let [a, b, c, d] = face.map(|(x, y, z)| corner(x, y, z));
            self.tri_outward(a, b, c, center, color);
            self.tri_outward(a, c, d, center, color);
        }
    }

    /// A box whose long axis runs from `from` to `to`, `thickness` wide.
    pub fn beam(&mut self, from: Vec3, to: Vec3, thickness: f32, color: [f32; 4]) {
        let axis = to - from;
        let len = axis.length();
        if len < 1e-4 {
            return;
        }
        let rotation = Quat::from_rotation_arc(Vec3::Y, axis / len);
        let half = Vec3::new(thickness / 2.0, len / 2.0, thickness / 2.0);
        self.cuboid((from + to) / 2.0, half, rotation, color);
    }

    /// A cone standing on `base`, `sides` faces around.
    pub fn cone(
        &mut self,
        base: Vec3,
        radius: f32,
        height: f32,
        sides: u32,
        turn: f32,
        color: [f32; 4],
    ) {
        let apex = base + Vec3::Y * height;
        let inside = base + Vec3::Y * (height / 3.0);
        let ring: Vec<Vec3> = (0..sides)
            .map(|i| {
                let a = turn + i as f32 / sides as f32 * std::f32::consts::TAU;
                base + Vec3::new(a.cos() * radius, 0.0, a.sin() * radius)
            })
            .collect();
        for i in 0..ring.len() {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            self.tri_outward(p, q, apex, inside, color);
            self.tri_facing(p, q, base, Vec3::NEG_Y, color);
        }
    }

    /// An icosahedron (20 faces) scaled by `scale`, shaded per face with
    /// `color` lightened on top.
    pub fn icosahedron(&mut self, center: Vec3, scale: Vec3, color: [f32; 4], top: [f32; 4]) {
        let t = (1.0 + 5f32.sqrt()) / 2.0;
        let v = [
            (-1., t, 0.),
            (1., t, 0.),
            (-1., -t, 0.),
            (1., -t, 0.),
            (0., -1., t),
            (0., 1., t),
            (0., -1., -t),
            (0., 1., -t),
            (t, 0., -1.),
            (t, 0., 1.),
            (-t, 0., -1.),
            (-t, 0., 1.),
        ]
        .map(|(x, y, z)| center + Vec3::new(x, y, z).normalize() * scale);
        let faces = [
            (0, 11, 5),
            (0, 5, 1),
            (0, 1, 7),
            (0, 7, 10),
            (0, 10, 11),
            (1, 5, 9),
            (5, 11, 4),
            (11, 10, 2),
            (10, 7, 6),
            (7, 1, 8),
            (3, 9, 4),
            (3, 4, 2),
            (3, 2, 6),
            (3, 6, 8),
            (3, 8, 9),
            (4, 9, 5),
            (2, 4, 11),
            (6, 2, 10),
            (8, 6, 7),
            (9, 8, 1),
        ];
        for (a, b, c) in faces {
            let (a, b, c) = (v[a], v[b], v[c]);
            let up = (((a + b + c) / 3.0 - center).y / scale.y).clamp(-1.0, 1.0);
            let shade = mix(color, top, (up * 0.5 + 0.5).powf(1.5));
            self.tri_outward(a, b, c, center, shade);
        }
    }

    /// A ring (torus) around the X axis: a wheel.
    pub fn ring_x(
        &mut self,
        center: Vec3,
        radius: f32,
        tube: f32,
        segments: u32,
        sides: u32,
        color: [f32; 4],
    ) {
        use std::f32::consts::TAU;
        let point = |i: u32, j: u32| {
            let a = i as f32 / segments as f32 * TAU;
            let b = j as f32 / sides as f32 * TAU;
            let r = radius + tube * b.cos();
            center + Vec3::new(tube * b.sin(), r * a.cos(), r * a.sin())
        };
        for i in 0..segments {
            let mid = (i as f32 + 0.5) / segments as f32 * TAU;
            let tube_center = center + Vec3::new(0.0, radius * mid.cos(), radius * mid.sin());
            for j in 0..sides {
                let (a, b, c, d) = (
                    point(i, j),
                    point(i + 1, j),
                    point(i + 1, j + 1),
                    point(i, j + 1),
                );
                self.tri_outward(a, b, c, tube_center, color);
                self.tri_outward(a, c, d, tube_center, color);
            }
        }
    }

    pub fn build(self) -> Mesh {
        self.build_for(RenderAssetUsages::default())
    }

    /// A mesh that is drawn and never touched again, with the box it
    /// stands in: the engine keeps it on the graphics card only, which
    /// halves what a whole country takes in memory, and no longer has
    /// the mesh at hand to work out the box by itself.
    pub fn build_still(self) -> (Mesh, Aabb) {
        let mut low = Vec3::splat(f32::MAX);
        let mut high = Vec3::splat(f32::MIN);
        for p in &self.positions {
            low = low.min(Vec3::from_array(*p));
            high = high.max(Vec3::from_array(*p));
        }
        let around = if self.positions.is_empty() {
            Aabb::default()
        } else {
            Aabb::from_min_max(low, high)
        };
        (self.build_for(RenderAssetUsages::RENDER_WORLD), around)
    }

    /// A mesh with its colours in its vertices whatever the light is
    /// worked out with: for what is painted rather than lit (the sky),
    /// or brighter than a palette goes (the clouds). Rays go through it
    /// as if it were not there.
    pub fn build_painted(self) -> Mesh {
        self.painted(RenderAssetUsages::default())
    }

    fn painted(self, usages: RenderAssetUsages) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, usages)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
    }

    fn build_for(self, usages: RenderAssetUsages) -> Mesh {
        if !FOR_RAYS.load(Ordering::Relaxed) {
            return self.painted(usages);
        }
        // What rays can be traced through: positions, normals, texture
        // coordinates and tangents, nothing else, and an index of 32 bits.
        let count = self.positions.len() as u32;
        let places: Vec<[f32; 2]> = self.colors.iter().map(|c| palette_uv(*c)).collect();
        // No texture is laid on a face: any direction in its plane does.
        let tangents: Vec<[f32; 4]> = self
            .normals
            .iter()
            .map(|n| {
                let tangent = Vec3::from_array(*n).any_orthonormal_vector();
                [tangent.x, tangent.y, tangent.z, 1.0]
            })
            .collect();
        Mesh::new(PrimitiveTopology::TriangleList, usages)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, places)
            .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, tangents)
            .with_inserted_indices(Indices::U32((0..count).collect()))
    }

    /// Some of the four-sided faces of one colour, each a hair in front
    /// of itself, in a mesh of their own: for what is to be drawn again
    /// with another material, such as windows with a light behind them.
    /// `keep` says which, from a face's first corner.
    pub fn faces_of(&self, color: [f32; 4], keep: impl Fn(Vec3) -> bool) -> FlatMesh {
        let mut out = FlatMesh::new();
        let mut k = 0;
        while k + 6 <= self.positions.len() {
            // A four-sided face is two triangles of the same colour, one
            // after the other.
            if self.colors[k] != color || self.colors[k + 3] != color {
                k += 3;
                continue;
            }
            if keep(Vec3::from_array(self.positions[k])) {
                let lift = Vec3::from_array(self.normals[k]) * 0.02;
                for corner in k..k + 6 {
                    let at = Vec3::from_array(self.positions[corner]) + lift;
                    out.positions.push(at.to_array());
                    out.normals.push(self.normals[corner]);
                    out.colors.push([1.0; 4]);
                }
            }
            k += 6;
        }
        out
    }

    /// Adds all of another mesh to this one.
    pub fn append(&mut self, mut other: FlatMesh) {
        self.positions.append(&mut other.positions);
        self.normals.append(&mut other.normals);
        self.colors.append(&mut other.colors);
    }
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
    fn a_mesh_is_cut_into_tiles_without_losing_a_triangle() {
        let mut m = FlatMesh::new();
        let colour = rgb(0x808080);
        // Four small triangles, one in each of four squares of 100 m, and
        // one that straddles two of them: it goes where its middle is.
        for (x, z) in [(50.0, 50.0), (150.0, 50.0), (50.0, 150.0), (-50.0, -50.0)] {
            let at = Vec3::new(x, 0.0, z);
            m.tri_facing(at, at + Vec3::X, at + Vec3::Z, Vec3::Y, colour);
        }
        let wide = Vec3::new(90.0, 0.0, 20.0);
        m.tri_facing(wide, wide + Vec3::X * 40.0, wide + Vec3::Z, Vec3::Y, colour);
        let tiles = m.clone().tiles(100.0);
        assert_eq!(tiles.len(), 4);
        let counts: Vec<usize> = tiles.iter().map(FlatMesh::triangle_count).collect();
        assert_eq!(counts.iter().sum::<usize>(), m.triangle_count());
        assert!(counts.contains(&2));
        // One square for everything: the mesh as it was.
        assert_eq!(m.clone().tiles(10_000.0).len(), 2);
        assert_eq!(m.clone().tiles(1.0e6).len(), 2);
        // Faces of one colour come out on their own, those asked for.
        let (pane, wall) = (rgb(0x112233), rgb(0x445566));
        let mut house = FlatMesh::new();
        for x in [0.0, 10.0, 20.0] {
            let a = Vec3::new(x, 0.0, 0.0);
            house.quad_facing(
                a,
                a + Vec3::X,
                a + Vec3::X + Vec3::Y,
                a + Vec3::Y,
                Vec3::Z,
                pane,
            );
            house.tri_facing(a, a + Vec3::X, a + Vec3::Y, Vec3::Z, wall);
        }
        assert_eq!(house.faces_of(pane, |_| true).triangle_count(), 6);
        assert_eq!(house.faces_of(wall, |_| true).triangle_count(), 0);
        let some = house.faces_of(pane, |corner| corner.x > 5.0);
        assert_eq!(some.triangle_count(), 4);
        assert!(some.corners().all(|p| (p.z - 0.02).abs() < 1e-6));
        // Put together again, nothing is missing; and the box around a
        // mesh holds all of it.
        let mut whole = FlatMesh::new();
        for tile in m.clone().tiles(100.0) {
            whole.append(tile);
        }
        assert_eq!(whole.triangle_count(), m.triangle_count());
        let (_, around) = m.build_still();
        assert!((Vec3::from(around.min()) - Vec3::new(-50.0, 0.0, -50.0)).length() < 1e-3);
        assert!((Vec3::from(around.max()) - Vec3::new(151.0, 0.0, 151.0)).length() < 1e-3);
    }

    fn normals(m: &FlatMesh) -> Vec<Vec3> {
        m.normals
            .iter()
            .step_by(3)
            .map(|n| Vec3::from_array(*n))
            .collect()
    }

    #[test]
    fn cuboid_faces_point_outwards() {
        let mut m = FlatMesh::new();
        let center = Vec3::new(1.0, 2.0, 3.0);
        m.cuboid(
            center,
            Vec3::new(1.0, 0.5, 2.0),
            Quat::from_rotation_y(0.3),
            rgb(0xffffff),
        );
        assert_eq!(m.triangle_count(), 12);
        for (i, n) in normals(&m).iter().enumerate() {
            let p = Vec3::from_array(m.positions[i * 3]);
            assert!(n.dot(p - center) > 0.0);
        }
    }

    #[test]
    fn facing_flips_when_needed() {
        let mut m = FlatMesh::new();
        let (a, b, c) = (Vec3::ZERO, Vec3::X, Vec3::Z);
        m.tri_facing(a, b, c, Vec3::Y, rgb(0));
        m.tri_facing(a, c, b, Vec3::Y, rgb(0));
        assert!(normals(&m).iter().all(|n| n.y > 0.99));
    }

    #[test]
    fn closed_shapes_have_outward_normals() {
        let mut m = FlatMesh::new();
        m.icosahedron(Vec3::ZERO, Vec3::ONE, rgb(0x00ff00), rgb(0xffffff));
        m.ring_x(Vec3::ZERO, 0.34, 0.03, 12, 4, rgb(0));
        assert_eq!(m.triangle_count(), 20 + 12 * 4 * 2);
        for (i, n) in normals(&m).iter().take(20).enumerate() {
            assert!(n.dot(Vec3::from_array(m.positions[i * 3])) > 0.0);
        }
    }

    #[test]
    fn colours_are_linear() {
        assert_eq!(rgb(0xffffff), [1.0, 1.0, 1.0, 1.0]);
        let mid = rgb(0x808080)[0];
        assert!(mid > 0.2 && mid < 0.23);
    }
}
