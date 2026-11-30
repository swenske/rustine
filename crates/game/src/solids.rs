//! What a camera keeps out of: the triangles of what stands (houses,
//! walls, bridges, a velodrome's boards and its stand…), as they are
//! drawn, in squares of ground, and where a line from one point to
//! another first meets one of them (`Solids::first_hit`). The ground is
//! not among them: a camera keeps above it by its height
//! (`camera::blocked`). Only what stands near the road is kept, where a
//! ride's cameras go.

use std::collections::HashMap;

use glam::{Vec2, Vec3};

use crate::geometry::FlatMesh;

/// The side of a square of ground, metres.
const SQUARE_M: f32 = 4.0;
/// A triangle no higher than this over its longest side is too thin to
/// keep a camera out of, metres.
const THIN_M: f32 = 0.25;

/// The triangles of what stands, by the squares of ground they are over.
#[derive(Debug, Default)]
pub struct Solids {
    triangles: Vec<[[f32; 3]; 3]>,
    squares: HashMap<(i32, i32), Vec<u32>>,
}

fn square(x: f32, z: f32) -> (i32, i32) {
    ((x / SQUARE_M).floor() as i32, (z / SQUARE_M).floor() as i32)
}

impl Solids {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many triangles it holds.
    pub fn len(&self) -> usize {
        self.triangles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Adds the triangles of `mesh` one of whose corners, or whose middle,
    /// `near` says is near where cameras go (x, z); but the thin ones (a
    /// post, a wire, a rail, a window's frame), which a camera flies
    /// through rather than jump for: the wall behind a frame is kept.
    pub fn add(&mut self, mesh: &FlatMesh, near: impl Fn(f32, f32) -> bool) {
        for ([a, b, c], _) in mesh.faces() {
            let middle = (a + b + c) / 3.0;
            if ![a, b, c, middle].iter().any(|p| near(p.x, p.z)) {
                continue;
            }
            // Its height over its longest side.
            let longest = (b - a).length().max((c - b).length()).max((a - c).length());
            if (b - a).cross(c - a).length() < THIN_M * longest {
                continue;
            }
            let k = self.triangles.len() as u32;
            self.triangles
                .push([a.to_array(), b.to_array(), c.to_array()]);
            let (i0, j0) = square(a.x.min(b.x).min(c.x), a.z.min(b.z).min(c.z));
            let (i1, j1) = square(a.x.max(b.x).max(c.x), a.z.max(b.z).max(c.z));
            for j in j0..=j1 {
                for i in i0..=i1 {
                    self.squares.entry((i, j)).or_default().push(k);
                }
            }
        }
    }

    /// Adds the whole of `mesh`.
    pub fn add_all(&mut self, mesh: &FlatMesh) {
        self.add(mesh, |_, _| true);
    }

    /// Where the line from `from` to `to` first meets a triangle, from 0
    /// (at `from`) to 1 (at `to`); none when it meets nothing.
    pub fn first_hit(&self, from: Vec3, to: Vec3) -> Option<f32> {
        if self.triangles.is_empty() {
            return None;
        }
        let along = to - from;
        let (a, b) = (Vec2::new(from.x, from.z), Vec2::new(to.x, to.z));
        let (i0, j0) = square(a.x.min(b.x), a.y.min(b.y));
        let (i1, j1) = square(a.x.max(b.x), a.y.max(b.y));
        let mut first: Option<f32> = None;
        for j in j0..=j1 {
            for i in i0..=i1 {
                let Some(triangles) = self.squares.get(&(i, j)) else {
                    continue;
                };
                let low = Vec2::new(i as f32, j as f32) * SQUARE_M;
                if !crosses(a, b, low, low + Vec2::splat(SQUARE_M)) {
                    continue;
                }
                for k in triangles {
                    let [p, q, r] = self.triangles[*k as usize].map(Vec3::from_array);
                    if let Some(t) = meets(from, along, p, q, r)
                        && first.is_none_or(|first| t < first)
                    {
                        first = Some(t);
                    }
                }
            }
        }
        first
    }
}

/// Whether the line from `a` to `b` crosses the square from `low` to
/// `high`, seen from above (a hair wider, for what lies on its edge).
fn crosses(a: Vec2, b: Vec2, low: Vec2, high: Vec2) -> bool {
    let (low, high) = (low - Vec2::splat(0.01), high + Vec2::splat(0.01));
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (start, step, min, max) in [(a.x, d.x, low.x, high.x), (a.y, d.y, low.y, high.y)] {
        if step.abs() < 1e-9 {
            if start < min || start > max {
                return false;
            }
            continue;
        }
        let (mut near, mut far) = ((min - start) / step, (max - start) / step);
        if near > far {
            std::mem::swap(&mut near, &mut far);
        }
        t0 = t0.max(near);
        t1 = t1.min(far);
        if t0 > t1 {
            return false;
        }
    }
    true
}

/// Where the line from `from` along `along` (0 to 1) meets the triangle
/// `p`, `q`, `r`, from either side.
fn meets(from: Vec3, along: Vec3, p: Vec3, q: Vec3, r: Vec3) -> Option<f32> {
    let (e1, e2) = (q - p, r - p);
    let h = along.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = from - p;
    let u = s.dot(h) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let w = s.cross(e1);
    let v = along.dot(w) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(w) * inv;
    (0.0..=1.0).contains(&t).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Quat;

    fn a_house() -> Solids {
        // Ten metres wide, six high, from x = 10 to 20, z = -5 to 5.
        let mut mesh = FlatMesh::new();
        mesh.cuboid(
            Vec3::new(15.0, 3.0, 0.0),
            Vec3::new(5.0, 3.0, 5.0),
            Quat::IDENTITY,
            [1.0; 4],
        );
        let mut solids = Solids::new();
        solids.add_all(&mesh);
        solids
    }

    #[test]
    fn a_line_into_a_house_meets_its_wall() {
        let solids = a_house();
        // From x = 0 to x = 30 at two metres up: its west wall, at a third.
        let t = solids
            .first_hit(Vec3::new(0.0, 2.0, 0.0), Vec3::new(30.0, 2.0, 0.0))
            .expect("the wall");
        assert!((t - 1.0 / 3.0).abs() < 1e-4, "{t}");
        // The other way, its east wall.
        let t = solids
            .first_hit(Vec3::new(30.0, 2.0, 0.0), Vec3::new(0.0, 2.0, 0.0))
            .expect("the wall");
        assert!((t - 1.0 / 3.0).abs() < 1e-4, "{t}");
        // Into it from above, through its roof.
        let t = solids
            .first_hit(Vec3::new(15.0, 12.0, 0.0), Vec3::new(15.0, 0.0, 0.0))
            .expect("the roof");
        assert!((t - 0.5).abs() < 1e-4, "{t}");
    }

    #[test]
    fn a_line_beside_over_or_short_of_it_meets_nothing() {
        let solids = a_house();
        // Beside it.
        let none = [
            (Vec3::new(0.0, 2.0, 8.0), Vec3::new(30.0, 2.0, 8.0)),
            // Over it.
            (Vec3::new(0.0, 7.0, 0.0), Vec3::new(30.0, 7.0, 0.0)),
            // Short of it.
            (Vec3::new(0.0, 2.0, 0.0), Vec3::new(9.5, 2.0, 0.0)),
            // Straight up, beside it.
            (Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.0, 30.0, 0.0)),
        ];
        for (from, to) in none {
            assert_eq!(solids.first_hit(from, to), None, "{from} {to}");
        }
    }

    #[test]
    fn only_what_is_near_is_kept() {
        let mut mesh = FlatMesh::new();
        for x in [0.0, 100.0] {
            mesh.cuboid(Vec3::new(x, 1.0, 0.0), Vec3::ONE, Quat::IDENTITY, [1.0; 4]);
        }
        let mut solids = Solids::new();
        solids.add(&mesh, |x, _| x < 50.0);
        assert_eq!(solids.len(), 12);
        let far = solids.first_hit(Vec3::new(90.0, 1.0, 0.0), Vec3::new(110.0, 1.0, 0.0));
        assert_eq!(far, None);
        let near = solids.first_hit(Vec3::new(-10.0, 1.0, 0.0), Vec3::new(10.0, 1.0, 0.0));
        assert!(near.is_some());
    }

    #[test]
    fn a_post_is_too_thin_to_keep_out_of() {
        let mut mesh = FlatMesh::new();
        mesh.beam(Vec3::ZERO, Vec3::new(0.0, 4.0, 0.0), 0.12, [1.0; 4]);
        let mut solids = Solids::new();
        solids.add_all(&mesh);
        assert!(solids.is_empty());
    }
}
