//! A flat shape laid on the ground as the ground is drawn, the way paint
//! lies on it: cut along the sides and the diagonals of the squares the
//! ground's triangles make (the grid's cells, and their finer squares near
//! the road, `Grid::steps`) wherever the ground bends under it, each
//! piece lies on the ground, a little above it. Nothing of it stands above
//! the ground beside it nor sinks into it, whatever the ground does: what
//! a path is drawn with, so that it is painted on the country rather than
//! laid over it.

use glam::{Vec2, Vec3};
use rustine_world::Grid;

use crate::geometry::{FlatMesh, mix};

/// A point of a shape laid out flat (x and z), and its colour there.
pub type Corner = (Vec2, [f32; 4]);

/// Lays the triangle `corners` on the ground, `lift` above it, its colour
/// blended from corner to corner.
pub fn triangle(m: &mut FlatMesh, g: &Grid, corners: [Corner; 3], lift: f32) {
    triangle_within(m, g, corners, lift, STRAY_M);
}

/// The same, straying from the ground by `stray` at most (less than
/// `lift`): fewer pieces, for what is only seen from afar.
pub fn triangle_within(m: &mut FlatMesh, g: &Grid, corners: [Corner; 3], lift: f32, stray: f32) {
    for piece in pieces_within(g, &corners, stray) {
        let lifted: Vec<(Vec3, [f32; 4])> = piece
            .iter()
            .map(|(p, color)| (Vec3::new(p.x, g.height(p.x, p.y) + lift, p.y), *color))
            .collect();
        for k in 1..lifted.len().saturating_sub(1) {
            m.tri_shaded([lifted[0], lifted[k], lifted[k + 1]], Vec3::Y);
        }
    }
}

/// Lays the flat convex quad `corners` (a loop) on the ground, as two
/// triangles.
pub fn quad(m: &mut FlatMesh, g: &Grid, corners: [Corner; 4], lift: f32) {
    quad_within(m, g, corners, lift, STRAY_M);
}

/// The same, straying from the ground by `stray` at most.
pub fn quad_within(m: &mut FlatMesh, g: &Grid, corners: [Corner; 4], lift: f32, stray: f32) {
    let [a, b, c, d] = corners;
    triangle_within(m, g, [a, b, c], lift, stray);
    triangle_within(m, g, [a, c, d], lift, stray);
}

/// How far the pieces of a shape may stray from the ground they are laid
/// on, metres: less than anything is drawn above it.
pub const STRAY_M: f32 = 0.01;
/// Into how many pieces a shape is cut at most.
const MOST_PIECES: usize = 512;
/// By how much a line of the grid has to cross a piece to cut it,
/// metres: what the numbers of a point a few kilometres from the middle
/// of the world can tell apart, and then some.
const CROSSES_M: f32 = 0.01;

/// The pieces of a flat convex polygon that each lie on the ground as it
/// is drawn: cut along the lines of the grid (its cells' sides and
/// diagonals; in a cell cut finer near the road, its squares' too) where
/// the ground bends under it, and only there. A piece is whole where the
/// ground under it is flat enough (within `STRAY_M` of it, or `stray`,
/// everywhere it is looked at); else it is cut by the line of the grid nearest its
/// middle, and each half looked at again, down to a triangle of the
/// ground's own, which is flat.
pub fn pieces(g: &Grid, polygon: &[Corner]) -> Vec<Vec<Corner>> {
    pieces_within(g, polygon, STRAY_M)
}

/// The same, the pieces straying from the ground by `stray` at most.
pub fn pieces_within(g: &Grid, polygon: &[Corner], stray: f32) -> Vec<Vec<Corner>> {
    let mut out = Vec::new();
    let mut todo = vec![polygon.to_vec()];
    while let Some(piece) = todo.pop() {
        if piece.len() < 3 {
            continue;
        }
        // However the ground bends under it, a shape is cut into so many
        // pieces at most.
        if out.len() + todo.len() > MOST_PIECES || flat_enough(g, &piece, stray) {
            out.push(piece);
            continue;
        }
        match cut_once(g, &piece) {
            Some((under, over)) => {
                todo.push(under);
                todo.push(over);
            }
            None => out.push(piece),
        }
    }
    out
}

/// Whether a polygon drawn as a fan from its first corner, its corners on
/// the ground, lies on the ground everywhere it is looked at: the middle
/// of each triangle, of each of its sides, and halfway from its middle to
/// each corner.
fn flat_enough(g: &Grid, polygon: &[Corner], stray: f32) -> bool {
    let corners: Vec<Vec3> = polygon
        .iter()
        .map(|(p, _)| Vec3::new(p.x, g.height(p.x, p.y), p.y))
        .collect();
    let on = |p: Vec3| (p.y - g.height(p.x, p.z)).abs() < stray;
    (1..corners.len() - 1).all(|k| {
        let (a, b, c) = (corners[0], corners[k], corners[k + 1]);
        let middle = (a + b + c) / 3.0;
        [
            middle,
            (a + b) / 2.0,
            (b + c) / 2.0,
            (c + a) / 2.0,
            (a + middle) / 2.0,
            (b + middle) / 2.0,
            (c + middle) / 2.0,
        ]
        .into_iter()
        .all(on)
    })
}

/// A polygon cut in two by the line of the grid that crosses it nearest
/// its middle: of the cells' lattice if one does, else of the finer one
/// of the cell its middle is in. None when none crosses it.
fn cut_once(g: &Grid, polygon: &[Corner]) -> Option<(Vec<Corner>, Vec<Corner>)> {
    let middle = polygon.iter().map(|(p, _)| *p).sum::<Vec2>() / polygon.len() as f32;
    let steps = g
        .cell_at(middle.x, middle.y)
        .map_or(0, |(i, j)| g.steps(i, j))
        .max(1);
    let (x0, z0) = (g.x0, g.z0);
    for side in [g.cell, g.cell / steps as f32] {
        let families: [&dyn Fn(Vec2) -> f32; 3] = [
            &|p: Vec2| (p.x - x0) / side,
            &|p: Vec2| (p.y - z0) / side,
            &|p: Vec2| ((p.x - x0) - (p.y - z0)) / side,
        ];
        // Of the lines that cross it, the one nearest its middle.
        let mut best: Option<(f32, usize, f32)> = None;
        for (n, family) in families.iter().enumerate() {
            let values: Vec<f32> = polygon.iter().map(|(p, _)| family(*p)).collect();
            let low = values.iter().copied().fold(f32::INFINITY, f32::min);
            let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let centre = family(middle);
            let margin = CROSSES_M / side;
            let crosses = |line: f32| line > low + margin && line < high - margin;
            let line = [centre.round(), centre.floor(), centre.ceil()]
                .into_iter()
                .find(|line| crosses(*line));
            if let Some(line) = line {
                let off = (line - centre).abs() / (high - low);
                if best.is_none_or(|(least, ..)| off < least) {
                    best = Some((off, n, line));
                }
            }
        }
        if let Some((_, n, line)) = best {
            let family = families[n];
            let (under, over) = split(polygon, |p| family(p) - line);
            if under.len() >= 3 && over.len() >= 3 {
                return Some((under, over));
            }
        }
    }
    None
}

/// A flat convex polygon cut in two along where `side` changes sign: what
/// is under 0, and the rest; the colour of a corner the cut makes is
/// blended between the two it lies between.
fn split(polygon: &[Corner], side: impl Fn(Vec2) -> f32) -> (Vec<Corner>, Vec<Corner>) {
    let (mut under, mut over) = (Vec::new(), Vec::new());
    for k in 0..polygon.len() {
        let ((p, pc), (q, qc)) = (polygon[k], polygon[(k + 1) % polygon.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp < 0.0 {
            under.push((p, pc));
        } else {
            over.push((p, pc));
        }
        if (sp < 0.0) != (sq < 0.0) {
            let t = sp / (sp - sq);
            let cut = (p + (q - p) * t, mix(pc, qc, t));
            under.push(cut);
            over.push(cut);
        }
    }
    (under, over)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::made_up_ground;

    #[test]
    fn a_shape_laid_on_bumpy_ground_lies_on_it_everywhere() {
        // Ground that rises and falls by up to a metre and a half from one
        // node of ten metres to the next.
        let (nx, nz) = crate::route::tests::MADE_UP;
        let grass = vec![0u8; nx * nz];
        let bumpy = |i: usize, j: usize| ((i * 7 + j * 3) % 5 * 4) as i16;
        let route = made_up_ground("", &grass, &grass, 10, &bumpy);
        let g = &route.grid;
        let mut m = FlatMesh::new();
        let red = [1.0, 0.0, 0.0, 1.0];
        let blue = [0.0, 0.0, 1.0, 1.0];
        let (a, b, c) = (
            Vec2::new(3.0, 4.0),
            Vec2::new(41.0, 17.0),
            Vec2::new(12.0, 33.0),
        );
        triangle(&mut m, g, [(a, red), (b, blue), (c, red)], 0.05);
        assert!(m.triangle_count() > 10);
        let mut area = 0.0;
        for (corners, _) in m.faces() {
            // Every corner 5 cm over the ground, and the middle of every
            // piece too, as near as the ground is looked at.
            for p in corners {
                assert!((p.y - g.height(p.x, p.z) - 0.05).abs() < 1e-3, "{p}");
            }
            let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
            assert!(
                (middle.y - g.height(middle.x, middle.z) - 0.05).abs() < STRAY_M + 1e-3,
                "{middle}"
            );
            let flat = corners.map(|p| Vec2::new(p.x, p.z));
            area += (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]).abs() / 2.0;
            // Facing up.
            let n = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
            assert!(n.y > 0.0);
        }
        // Nothing lost, nothing added.
        let whole = (b - a).perp_dot(c - a).abs() / 2.0;
        assert!((area - whole).abs() < whole * 1e-3, "{area} {whole}");
    }

    #[test]
    fn colours_blend_from_corner_to_corner_across_the_pieces() {
        let (nx, nz) = crate::route::tests::MADE_UP;
        let grass = vec![0u8; nx * nz];
        let route = made_up_ground("", &grass, &grass, 10, &|_, _| 0);
        let (red, blue) = ([1.0, 0.0, 0.0, 1.0], [0.0, 0.0, 1.0, 1.0]);
        let corners = [
            (Vec2::new(0.5, 0.5), red),
            (Vec2::new(30.5, 0.5), blue),
            (Vec2::new(0.5, 9.5), red),
        ];
        // On flat ground, it is whole.
        assert_eq!(pieces(&route.grid, &corners).len(), 1);
        // On bumpy ground, cut where the ground bends.
        let bumpy = |i: usize, j: usize| ((i * 7 + j * 3) % 5 * 4) as i16;
        let bumpy = made_up_ground("", &grass, &grass, 10, &bumpy);
        let found = pieces(&bumpy.grid, &corners);
        assert!(found.len() >= 3, "{}", found.len());
        for piece in found {
            for (p, color) in piece {
                // As blue as it is far east: red in the west, blue at the
                // eastern corner.
                let blue = (p.x - 0.5) / 30.0;
                assert!((color[2] - blue).abs() < 1e-3, "{p} {color:?}");
                assert!((color[0] - (1.0 - blue)).abs() < 1e-3, "{p} {color:?}");
            }
        }
    }
}
