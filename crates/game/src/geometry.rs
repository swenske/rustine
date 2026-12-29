//! Faceted meshes: every triangle carries its own normal and colour, which
//! gives the flat-shaded low-poly look. Everything in the world is built
//! as a [`FlatMesh`]; what draws the game turns it into the engine's own
//! mesh, from its corners, their normals and their colours (linear).

use std::collections::BTreeMap;

use glam::{Quat, Vec3};

/// An sRGB colour given as `0xRRGGBB`, converted to the linear RGBA that
/// vertex colours use.
pub fn rgb(hex: u32) -> [f32; 4] {
    let [_, r, g, b] = hex.to_be_bytes();
    [linear(r), linear(g), linear(b), 1.0]
}

/// An sRGB byte as linear light.
fn linear(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Mixes two linear colours.
pub fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// The colour of a surface that shines when it is wet, by so much: 0 not
/// at all (every colour [`rgb`] gives), 1 as asphalt does, a mirror in its
/// puddles. It is kept in the colour's fourth number, as 1 less it:
/// nothing is drawn through, so nothing else reads it, and a colour mixed
/// with another (a shoulder fading into the grass) shines as much as the
/// mix says. What draws the ground answers the rain with it (crates/godot's
/// `shaders/land.gdshader`).
pub fn shining(color: [f32; 4], shine: f32) -> [f32; 4] {
    [color[0], color[1], color[2], 1.0 - shine.clamp(0.0, 1.0)]
}

/// What a wall or a roof is made of, as the shader of the ground draws it
/// (`shaders/land.gdshader`): kept where [`shining`] keeps its shine, in
/// steps too small to shine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matter {
    Rubble = 1,
    Ashlar,
    Brick,
    Wood,
    Render,
    Tiles,
    Slate,
}

/// What each matter's shine is a multiple of (the shader's 0.02).
pub const MATTER_STEP: f32 = 0.02;

/// A wall's or a roof's colour, with what it is made of.
pub fn made_of(color: [f32; 4], matter: Matter) -> [f32; 4] {
    shining(color, matter as u8 as f32 * MATTER_STEP)
}

/// How much a colour shines when wet ([`shining`]).
pub fn shine_of(color: [f32; 4]) -> f32 {
    1.0 - color[3]
}

/// How tall what sways in the wind is at most, metres: the top of
/// something that tall moves as far as anything does
/// ([`FlatMesh::sways`]).
pub const TALLEST_M: f32 = 25.0;

/// How far a corner sways in the wind, 0 (not at all) to 1 (as the top of
/// the tallest tree does): what [`FlatMesh::sways`] keeps in its colour.
pub fn sway_of(color: [f32; 4]) -> f32 {
    1.0 - color[3]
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
    pub fn corners(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.positions.iter().map(|p| Vec3::from_array(*p))
    }

    /// The middle of each four-sided face and which way it looks, for a
    /// mesh made of them only (as `faces_of` makes one).
    pub fn quad_middles(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        let (quads, _) = self.positions.as_chunks::<6>();
        let (normals, _) = self.normals.as_chunks::<6>();
        quads.iter().zip(normals).map(|(corners, normals)| {
            let middle = corners.iter().map(|c| Vec3::from_array(*c)).sum::<Vec3>() / 6.0;
            (middle, Vec3::from_array(normals[0]))
        })
    }

    /// Every triangle: its three corners and its colour.
    pub fn faces(&self) -> impl Iterator<Item = ([Vec3; 3], [f32; 4])> + '_ {
        let (triangles, _) = self.positions.as_chunks::<3>();
        let (colors, _) = self.colors.as_chunks::<3>();
        triangles
            .iter()
            .zip(colors)
            .map(|(corners, colors)| (corners.map(Vec3::from_array), colors[0]))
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

    /// Keeps only the triangles `keep` says yes to, given their corners.
    pub fn retain(&mut self, keep: impl Fn([Vec3; 3]) -> bool) {
        let mut kept = 0;
        for k in (0..self.positions.len()).step_by(3) {
            let corners = [0, 1, 2].map(|c| Vec3::from_array(self.positions[k + c]));
            if keep(corners) {
                for c in 0..3 {
                    self.positions[kept + c] = self.positions[k + c];
                    self.normals[kept + c] = self.normals[k + c];
                    self.colors[kept + c] = self.colors[k + c];
                }
                kept += 3;
            }
        }
        self.positions.truncate(kept);
        self.normals.truncate(kept);
        self.colors.truncate(kept);
    }

    /// Adds a triangle facing `toward` (a direction).
    pub fn tri_facing(&mut self, a: Vec3, b: Vec3, c: Vec3, toward: Vec3, color: [f32; 4]) {
        if (b - a).cross(c - a).dot(toward) >= 0.0 {
            self.tri(a, b, c, color);
        } else {
            self.tri(a, c, b, color);
        }
    }

    /// Adds a triangle facing `toward`, a colour in each corner that the
    /// face blends from one to the next: still flat, its light the same
    /// all over, but its colour fading, as where a path's earth gives way
    /// to the grass beside it.
    pub fn tri_shaded(&mut self, corners: [(Vec3, [f32; 4]); 3], toward: Vec3) {
        let [(a, ca), (b, cb), (c, cc)] = corners;
        let (b, cb, c, cc) = if (b - a).cross(c - a).dot(toward) >= 0.0 {
            (b, cb, c, cc)
        } else {
            (c, cc, b, cb)
        };
        let n = (b - a).cross(c - a).normalize_or_zero();
        if n == Vec3::ZERO {
            return;
        }
        for (p, color) in [(a, ca), (b, cb), (c, cc)] {
            self.positions.push(p.to_array());
            self.normals.push(n.to_array());
            self.colors.push(color);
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

    /// A trunk: a beam from `from` to `to`, `thickness` wide, in so many
    /// `pieces` end to end and without ends (one is in the ground, the
    /// other in what it bears): in the wind it bends along them rather
    /// than leaning as one stick ([`FlatMesh::sways`]). Its sides are a
    /// beam's.
    pub fn stem(&mut self, from: Vec3, to: Vec3, thickness: f32, pieces: u32, color: [f32; 4]) {
        let axis = to - from;
        let len = axis.length();
        if len < 1e-4 {
            return;
        }
        let rotation = Quat::from_rotation_arc(Vec3::Y, axis / len);
        let half = thickness / 2.0;
        let pieces = pieces.max(1);
        let ring = |along: f32| {
            [(-1., 1.), (1., 1.), (1., -1.), (-1., -1.)]
                .map(|(x, z)| from + axis * along + rotation * Vec3::new(x * half, 0.0, z * half))
        };
        for piece in 0..pieces {
            let (low, high) = (piece as f32, (piece + 1) as f32);
            let inside = from + axis * ((low + 0.5) / pieces as f32);
            let (low, high) = (ring(low / pieces as f32), ring(high / pieces as f32));
            for side in 0..4 {
                let next = (side + 1) % 4;
                self.tri_outward(low[side], low[next], high[next], inside, color);
                self.tri_outward(low[side], high[next], high[side], inside, color);
            }
        }
    }

    /// A branch: three sides from `from` to `to`, `thick` across at its
    /// foot and `thin` at its tip, no ends (one is in what it grows from,
    /// the other too small to see).
    pub fn limb(
        &mut self,
        from: Vec3,
        to: Vec3,
        thick: f32,
        thin: f32,
        turn: f32,
        color: [f32; 4],
    ) {
        let axis = to - from;
        let len = axis.length();
        if len < 1e-4 {
            return;
        }
        let rotation = Quat::from_rotation_arc(Vec3::Y, axis / len) * Quat::from_rotation_y(turn);
        let corner = |k: usize, radius: f32| {
            let a = k as f32 / 3.0 * std::f32::consts::TAU;
            rotation * Vec3::new(a.cos() * radius, 0.0, a.sin() * radius)
        };
        for k in 0..3 {
            let (a, b) = (corner(k, thick / 2.0), corner((k + 1) % 3, thick / 2.0));
            let (c, d) = (corner(k, thin / 2.0), corner((k + 1) % 3, thin / 2.0));
            let out = (a + b) / 2.0;
            let quad = [from + a, from + b, to + d, to + c];
            self.tri_facing(quad[0], quad[1], quad[2], out, color);
            self.tri_facing(quad[0], quad[2], quad[3], out, color);
        }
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

    /// The triangles of a colour among `colors` that stand upright (a
    /// wall's, not a roof's), taken out of this mesh into one of their
    /// own: stained glass, drawn apart.
    pub fn take_upright(&mut self, colors: &[[f32; 4]]) -> FlatMesh {
        let mut out = FlatMesh::new();
        let mut kept = 0;
        for k in (0..self.positions.len()).step_by(3) {
            let normal = Vec3::from_array(self.normals[k]);
            let taken = colors.contains(&self.colors[k]) && normal.y.abs() <= 0.3;
            for c in k..k + 3 {
                if taken {
                    out.positions.push(self.positions[c]);
                    out.normals.push(self.normals[c]);
                    out.colors.push(self.colors[c]);
                } else {
                    self.positions[kept] = self.positions[c];
                    self.normals[kept] = self.normals[c];
                    self.colors[kept] = self.colors[c];
                    kept += 1;
                }
            }
        }
        self.positions.truncate(kept);
        self.normals.truncate(kept);
        self.colors.truncate(kept);
        out
    }

    /// The same triangles, each corner in the colour `paint` gives its
    /// own.
    pub fn repainted(&self, paint: impl Fn([f32; 4]) -> [f32; 4]) -> FlatMesh {
        FlatMesh {
            positions: self.positions.clone(),
            normals: self.normals.clone(),
            colors: self.colors.iter().map(|c| paint(*c)).collect(),
        }
    }

    /// How many corners it has: where what is added next starts.
    pub fn corner_count(&self) -> usize {
        self.positions.len()
    }

    /// Those of its corners sway in the wind (what was added since
    /// [`FlatMesh::corner_count`] said where it would start): something
    /// that stands on `foot_y` and is `height` metres tall, each of its
    /// corners by how high it is on it (none at its foot, most at its
    /// top), a tall thing more than a short one ([`TALLEST_M`]). It is
    /// kept in each colour's fourth number, as 1 less it ([`sway_of`]),
    /// the way [`shining`] keeps how a road shines: what sways is drawn
    /// apart from what shines, by what reads that number as swaying
    /// (crates/godot's `shaders/swaying.gdshader`).
    pub fn sways(&mut self, corners: std::ops::Range<usize>, foot_y: f32, height: f32) {
        self.sways_by(corners, foot_y, height, height / TALLEST_M);
    }

    /// The same, the top of it swaying by `most` (0 to 1) whatever its
    /// height: a flower nods more than a tree of its height would.
    pub fn sways_by(
        &mut self,
        corners: std::ops::Range<usize>,
        foot_y: f32,
        height: f32,
        most: f32,
    ) {
        let tall = most.clamp(0.0, 1.0);
        for (position, color) in self.positions[corners.clone()]
            .iter()
            .zip(&mut self.colors[corners])
        {
            let up = ((position[1] - foot_y) / height.max(1e-3)).clamp(0.0, 1.0);
            // As the square of how high it is: held at its foot, it
            // bends more and more towards its top.
            color[3] = 1.0 - up * up * tall;
        }
    }

    /// Paints each corner again, in the colour `paint` gives it for where
    /// it is and the colour it has.
    pub fn paint_at(&mut self, paint: impl Fn(Vec3, [f32; 4]) -> [f32; 4]) {
        for (position, color) in self.positions.iter().zip(&mut self.colors) {
            *color = paint(Vec3::from_array(*position), *color);
        }
    }

    /// The same mesh, made round a foot and turned by `turn` about the
    /// vertical (a model whose face looks to +z), set at `foot` in the
    /// world.
    pub fn placed(mut self, foot: Vec3, turn: f32) -> FlatMesh {
        let rotation = Quat::from_rotation_y(turn);
        for p in &mut self.positions {
            *p = (foot + rotation * Vec3::from(*p)).to_array();
        }
        for n in &mut self.normals {
            *n = (rotation * Vec3::from(*n)).to_array();
        }
        self
    }

    /// Adds all of another mesh to this one.
    pub fn append(&mut self, mut other: FlatMesh) {
        self.positions.append(&mut other.positions);
        self.normals.append(&mut other.normals);
        self.colors.append(&mut other.colors);
    }

    /// The corners of its triangles, three by three, counter-clockwise
    /// seen from the front.
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }

    /// Which way each corner's face looks.
    pub fn normals(&self) -> &[[f32; 3]] {
        &self.normals
    }

    /// Each corner's colour, linear.
    pub fn colors(&self) -> &[[f32; 4]] {
        &self.colors
    }

    /// What it is made of, for what draws it: corners, normals, colours.
    #[allow(clippy::type_complexity)]
    pub fn into_parts(self) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 4]>) {
        (self.positions, self.normals, self.colors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // Put together again, nothing is missing.
        let mut whole = FlatMesh::new();
        for tile in m.clone().tiles(100.0) {
            whole.append(tile);
        }
        assert_eq!(whole.triangle_count(), m.triangle_count());
    }

    #[test]
    fn what_shines_when_wet_is_said_by_its_colour_and_kept() {
        let (road, grass) = (shining(rgb(0x6a6661), 1.0), rgb(0x7ea05a));
        // The colour itself is what it was; a plain one shines not at all.
        assert_eq!(road[..3], rgb(0x6a6661)[..3]);
        assert_eq!(shine_of(road), 1.0);
        assert_eq!(shine_of(grass), 0.0);
        assert_eq!(shine_of(shining(grass, 3.0)), 1.0);
        // Halfway into the grass, half as much.
        assert!((shine_of(mix(road, grass, 0.5)) - 0.5).abs() < 1e-6);
        // Cut into squares, put together, painted: it goes with the colour.
        let mut m = FlatMesh::new();
        for x in [10.0, 150.0] {
            let at = Vec3::new(x, 0.0, 10.0);
            m.tri_facing(at, at + Vec3::X, at + Vec3::Z, Vec3::Y, road);
            m.tri_shaded(
                [(at, road), (at + Vec3::X, grass), (at + Vec3::Z, grass)],
                Vec3::Y,
            );
        }
        let mut whole = FlatMesh::new();
        for tile in m.clone().tiles(100.0) {
            whole.append(tile);
        }
        let shines = |m: &FlatMesh| m.colors().iter().filter(|c| shine_of(**c) > 0.0).count();
        assert_eq!(shines(&whole), 2 * (3 + 1));
        // Dried where a roof is over it (a tunnel).
        whole.paint_at(|p, c| if p.x > 100.0 { shining(c, 0.0) } else { c });
        assert_eq!(shines(&whole), 3 + 1);
        assert_eq!(whole.triangle_count(), 4);
    }

    #[test]
    fn what_sways_in_the_wind_sways_more_the_higher_it_is() {
        let mut m = FlatMesh::new();
        let green = rgb(0x4f8a3c);
        // A wall that stands still, then a tree of 10 m on ground at 100 m:
        // a trunk and a crown.
        m.cuboid(
            Vec3::new(-20.0, 101.0, 0.0),
            Vec3::ONE,
            Quat::IDENTITY,
            green,
        );
        let still = m.corner_count();
        let foot = Vec3::new(0.0, 100.0, 0.0);
        m.beam(foot, foot + Vec3::Y * 4.0, 0.5, rgb(0x8a5a3b));
        m.icosahedron(foot + Vec3::Y * 7.0, Vec3::splat(3.0), green, green);
        m.sways(still..m.corner_count(), foot.y, 10.0);
        let sway = |k: usize| sway_of(m.colors()[k]);
        // The wall not at all, nor the tree's foot; its top the most, by
        // as much as a tree of that height does; higher, more.
        assert!((0..still).all(|k| sway(k) == 0.0));
        let tree: Vec<(f32, f32)> = (still..m.corner_count())
            .map(|k| (m.positions()[k][1] - foot.y, sway(k)))
            .collect();
        for (up, by) in &tree {
            let said = (up / 10.0).clamp(0.0, 1.0).powi(2) * (10.0 / TALLEST_M);
            assert!((by - said).abs() < 1e-5, "{up} m up: {by}");
        }
        // Its top, nearly 10 m up, nearly as far as a tree of 10 m goes.
        let most = tree.iter().map(|(_, by)| *by).fold(0.0, f32::max);
        assert!(
            most > 0.85 * 10.0 / TALLEST_M && most <= 10.0 / TALLEST_M,
            "{most}"
        );
        assert!(tree.iter().any(|(up, by)| *up < 0.3 && *by < 0.01));
        // The colours are what they were, and it goes with them into the
        // squares.
        assert_eq!(m.colors()[still + 50][..3], green[..3]);
        let swaying: usize = m
            .clone()
            .tiles(100.0)
            .iter()
            .map(|tile| tile.colors().iter().filter(|c| sway_of(**c) > 0.0).count())
            .sum();
        assert_eq!(swaying, tree.iter().filter(|(_, by)| *by > 0.0).count());
        // A thing taller than any sways no further than the tallest.
        let mut tall = FlatMesh::new();
        tall.beam(Vec3::ZERO, Vec3::Y * 60.0, 1.0, green);
        tall.sways(0..tall.corner_count(), 0.0, 60.0);
        assert!(
            tall.colors()
                .iter()
                .all(|c| (0.0..=1.0).contains(&sway_of(*c)))
        );
        assert!(tall.colors().iter().any(|c| sway_of(*c) == 1.0));
    }

    #[test]
    fn a_trunk_in_pieces_has_a_beams_sides_and_bends_in_the_wind() {
        let (from, to) = (Vec3::new(1.0, 100.0, 2.0), Vec3::new(1.6, 106.0, 2.0));
        let bark = rgb(0x7d5638);
        let area = |m: &FlatMesh| -> f32 {
            m.positions()
                .chunks(3)
                .map(|t| {
                    let [a, b, c] = [t[0], t[1], t[2]].map(Vec3::from_array);
                    (b - a).cross(c - a).length() / 2.0
                })
                .sum()
        };
        let mut beam = FlatMesh::new();
        beam.beam(from, to, 0.4, bark);
        let mut whole = FlatMesh::new();
        whole.stem(from, to, 0.4, 1, bark);
        let mut pieces = FlatMesh::new();
        pieces.stem(from, to, 0.4, 4, bark);
        // Four sides a piece and no ends: a beam's sides, less its two
        // ends, however many pieces.
        assert_eq!(beam.triangle_count(), 12);
        assert_eq!(whole.triangle_count(), 8);
        assert_eq!(pieces.triangle_count(), 32);
        let sides = area(&beam) - 2.0 * 0.4 * 0.4;
        assert!((area(&whole) - sides).abs() < 1e-3);
        assert!((area(&pieces) - sides).abs() < 1e-3);
        // Every corner on one of the beam's four long edges, and its
        // faces turned as the beam's sides are.
        let edges: Vec<Vec3> = beam
            .positions()
            .iter()
            .map(|p| Vec3::from_array(*p))
            .collect();
        let axis = (to - from).normalize();
        for corner in pieces.positions().iter().map(|p| Vec3::from_array(*p)) {
            let off = (corner - from) - axis * (corner - from).dot(axis);
            assert!(
                edges.iter().any(|edge| {
                    let beside = (*edge - from) - axis * (*edge - from).dot(axis);
                    beside.distance(off) < 1e-4
                }),
                "{corner}"
            );
        }
        let facing = |m: &FlatMesh| -> Vec<Vec3> {
            let mut all = normals(m);
            all.retain(|n| n.dot(axis).abs() < 0.5);
            all
        };
        for normal in facing(&pieces) {
            assert!(facing(&beam).iter().any(|n| n.distance(normal) < 1e-4));
        }
        // One stick has corners at its foot and its top only: it leans.
        // In pieces it has some all the way up, each swaying further than
        // the one under it: it bends.
        let swaying = |m: &mut FlatMesh| -> Vec<f32> {
            m.sways(0..m.corner_count(), from.y, 10.0);
            let mut by: Vec<f32> = m.colors().iter().map(|c| sway_of(*c)).collect();
            by.sort_by(f32::total_cmp);
            by.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
            by
        };
        assert!(swaying(&mut whole).len() <= 4, "{:?}", swaying(&mut whole));
        assert!(swaying(&mut pieces).len() >= 5);
        // No pieces at all is one.
        let mut none = FlatMesh::new();
        none.stem(from, to, 0.4, 0, bark);
        assert_eq!(none.triangle_count(), 8);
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

    #[test]
    fn the_box_around_corners() {
        let mut m = FlatMesh::new();
        m.tri_facing(Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::Y, rgb(0));
        assert_eq!(m.corners().count(), 3);
        assert_eq!(m.faces().count(), 1);
        let (p, n, c) = m.clone().into_parts();
        assert_eq!((p.len(), n.len(), c.len()), (3, 3, 3));
        assert_eq!(m.positions().len(), 3);
    }
}
