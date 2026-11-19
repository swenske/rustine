//! Vines: in the vineyards near the road (`Cover::Vineyard`), rows of
//! vines on their stakes, each parcel's rows turned its own way (by its
//! shade), green in spring and summer, yellow and red in autumn, bare in
//! winter. Never on the road nor on a way.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rustine_world::{Cover, Route, Way, Ways};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::life::{dice, pick};
use crate::route::Nearness;
use crate::season::{Look, Season};

/// Vines are drawn this close to the road, no further.
const WITHIN_M: f32 = 100.0;
/// From one row to the next, and how long a piece of row is at most.
const ROW_M: f32 = 2.4;
const PIECE_M: f32 = 3.0;
/// How wide and how high the leaves of a row are, and how high they start.
const WIDE_M: f32 = 0.45;
const LOW_M: f32 = 0.35;
const HIGH_M: f32 = 1.1;

pub fn vines(route: &Route, look: Look) -> FlatMesh {
    let mut m = FlatMesh::new();
    let g = &route.grid;
    let near = Nearness::of(route);
    let (line, ways) = (rustine_world::Line::of(route), Ways::of(route));
    let clear = |p: Vec2| {
        line.off(p.x, p.y)
            .is_none_or(|(d, k, _)| d > route.half_width_at(k) + route.shoulder_at(k) + 1.5)
            && !ways.within(p.x, p.y, |way: &Way| Some(way.width / 2.0 + 0.6))
            && !route.by_a_railway(p.x, p.y)
    };
    let stake = rgb(0x6b5440);
    for j in 0..g.nz {
        for i in 0..g.nx {
            let (cover, _, shade) = g.cover(i, j);
            if cover != Cover::Vineyard {
                continue;
            }
            let corner = Vec2::new(g.x0 + i as f32 * g.cell, g.z0 + j as f32 * g.cell);
            let middle = corner + Vec2::splat(g.cell / 2.0);
            if !near.within(middle.x, middle.y, WITHIN_M) {
                continue;
            }
            // The parcel's rows: its shade turns them, the same all over it.
            let angle = f32::from(shade) / 16.0 * PI;
            let (along, across) = (
                Vec2::new(angle.cos(), angle.sin()),
                Vec2::new(-angle.sin(), angle.cos()),
            );
            let k = u32::from(shade) * 7919 + 1;
            let leaves = leaves_of(look, k);
            // Each row a line through the cell at an even spacing, cut to
            // the cell (rows of the next cells go on where these stop).
            let (reach, c) = (g.cell * 0.75, middle.dot(across));
            let mut n = ((c - reach) / ROW_M).ceil();
            while n * ROW_M <= c + reach {
                let origin = middle + across * (n * ROW_M - c);
                if let Some((a, b)) = clipped(origin, along, corner, g.cell) {
                    row(
                        &mut m, route, a, b, across, leaves, stake, look.snow, &clear,
                    );
                }
                n += 1.0;
            }
        }
    }
    m
}

/// The leaves of a parcel's vines, as the season has them (none in
/// winter).
fn leaves_of(look: Look, k: u32) -> Option<[f32; 4]> {
    let color = match look.season {
        Season::Spring => pick(&[0x86b04c, 0x92bb55, 0x7aa545], k, 1),
        Season::Summer => pick(&[0x4f7a32, 0x5a8638, 0x47702f], k, 1),
        Season::Autumn => pick(&[0xb39a3e, 0xa0663a, 0xbfa04c, 0x8c5236, 0x8f8a3c], k, 1),
        Season::Winter => return None,
    };
    Some(if look.snow {
        mix(color, rgb(0xf4f6f8), 0.45)
    } else {
        color
    })
}

/// The part of the line through `origin` along `along` that lies in the
/// square cell at `corner`, `side` metres a side.
fn clipped(origin: Vec2, along: Vec2, corner: Vec2, side: f32) -> Option<(Vec2, Vec2)> {
    let (mut t0, mut t1) = (f32::MIN, f32::MAX);
    for (o, d, low, high) in [
        (origin.x, along.x, corner.x, corner.x + side),
        (origin.y, along.y, corner.y, corner.y + side),
    ] {
        if d.abs() < 1e-6 {
            if o < low || o > high {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - o) / d, (high - o) / d);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    (t1 - t0 > 0.5).then(|| (origin + along * t0, origin + along * t1))
}

/// A row from `a` to `b`, in pieces: leaves, a little higher or lower
/// from one piece to the next, or in winter the bare stakes and their
/// wire. A piece that would be on a road or a way is left out.
#[allow(clippy::too_many_arguments)]
fn row(
    m: &mut FlatMesh,
    route: &Route,
    a: Vec2,
    b: Vec2,
    across: Vec2,
    leaves: Option<[f32; 4]>,
    stake: [f32; 4],
    snow: bool,
    clear: &dyn Fn(Vec2) -> bool,
) {
    let g = &route.grid;
    let length = a.distance(b);
    let pieces = (length / PIECE_M).ceil().max(1.0) as usize;
    let at = |p: Vec2, up: f32| Vec3::new(p.x, g.height(p.x, p.y) + up, p.y);
    let up = Vec3::Y;
    let side = Vec3::new(across.x, 0.0, across.y);
    for n in 0..pieces {
        let (p, q) = (
            a.lerp(b, n as f32 / pieces as f32),
            a.lerp(b, (n + 1) as f32 / pieces as f32),
        );
        if !clear(p) || !clear(q) {
            continue;
        }
        let k = (p.x * 3.0) as i32 as u32 ^ ((p.y * 5.0) as i32 as u32).rotate_left(9);
        match leaves {
            Some(color) => {
                // A shade or so from one piece to the next.
                let color = mix(color, rgb(0x4a4a2a), dice(k, 3) * 0.35);
                let high = HIGH_M - dice(k, 4) * 0.3;
                let half = across * (WIDE_M / 2.0);
                let (pl, pr, ql, qr) = (p - half, p + half, q - half, q + half);
                m.quad_facing(
                    at(pl, high),
                    at(ql, high),
                    at(qr, high),
                    at(pr, high),
                    up,
                    color,
                );
                for (s, (u, v)) in [(-1.0, (pl, ql)), (1.0, (pr, qr))] {
                    m.quad_facing(
                        at(u, LOW_M),
                        at(v, LOW_M),
                        at(v, high),
                        at(u, high),
                        side * s,
                        color,
                    );
                }
            }
            None => {
                // Bare: the trunks and the wire.
                let wood = if snow {
                    mix(stake, rgb(0xf4f6f8), 0.3)
                } else {
                    stake
                };
                m.beam(at(p, -0.1), at(p, HIGH_M - 0.1), 0.06, wood);
                m.quad_both(at(p, 0.55), at(q, 0.55), at(q, 0.6), at(p, 0.6), side, wood);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_cut_to_its_cell() {
        let (a, b) = clipped(Vec2::new(5.0, 5.0), Vec2::X, Vec2::ZERO, 10.0).unwrap();
        assert!((a - Vec2::new(0.0, 5.0)).length() < 1e-4);
        assert!((b - Vec2::new(10.0, 5.0)).length() < 1e-4);
        assert!(clipped(Vec2::new(5.0, 15.0), Vec2::X, Vec2::ZERO, 10.0).is_none());
        let (a, b) = clipped(
            Vec2::new(5.0, 5.0),
            Vec2::new(1.0, 1.0).normalize(),
            Vec2::ZERO,
            10.0,
        )
        .unwrap();
        assert!(a.distance(Vec2::ZERO) < 1e-3 && b.distance(Vec2::splat(10.0)) < 1e-3);
    }

    #[test]
    fn no_vine_far_from_the_road_nor_on_it() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        // The village's vineyards are further than vines are drawn.
        let summer = Look {
            season: Season::Summer,
            snow: false,
        };
        assert_eq!(vines(&route, summer).triangle_count(), 0);
    }
}
