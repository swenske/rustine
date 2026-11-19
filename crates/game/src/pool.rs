//! Outdoor pools (`Route::pools`): water a little under a coping of white
//! stone, level, the basin's sides down to the ground where it slopes.

use glam::{Vec2, Vec3};
use rustine_world::Route;

use crate::geometry::{FlatMesh, rgb};
use crate::route::{drawn_in, triangles_of};

/// How wide the coping around the water is, and how far under it the
/// water lies, metres.
const COPING_M: f32 = 0.35;
const WATER_DOWN_M: f32 = 0.08;
const WATER: u32 = 0x3fa7c4;
const COPING: u32 = 0xe9e5dc;

pub fn pools(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    for ring in &route.pools {
        pool(&mut m, route, ring);
    }
    m
}

fn pool(m: &mut FlatMesh, route: &Route, ring: &[[f32; 2]]) {
    let mut inner: Vec<Vec2> = ring.iter().map(|p| Vec2::from(*p)).collect();
    // Against the clock, as `drawn_in` gives its outline.
    let area: f32 = (0..inner.len())
        .map(|k| inner[k].perp_dot(inner[(k + 1) % inner.len()]))
        .sum();
    if area < 0.0 {
        inner.reverse();
    }
    let outer = drawn_in(&inner, -COPING_M).unwrap_or_else(|| inner.clone());
    let g = &route.grid;
    let grounds: Vec<f32> = outer.iter().map(|p| g.height(p.x, p.y)).collect();
    let level = grounds.iter().copied().fold(f32::MIN, f32::max) + 0.1;
    let low = grounds.iter().copied().fold(f32::MAX, f32::min) - 0.3;
    let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let (water, coping) = (rgb(WATER), rgb(COPING));
    for [a, b, c] in triangles_of(&inner) {
        let y = level - WATER_DOWN_M;
        m.tri_facing(at(a, y), at(b, y), at(c, y), Vec3::Y, water);
    }
    let n = inner.len();
    for k in 0..n {
        let (i0, i1, o0, o1) = (inner[k], inner[(k + 1) % n], outer[k], outer[(k + 1) % n]);
        // The coping, its edge over the water, and the side of the basin.
        m.quad_facing(
            at(o0, level),
            at(o1, level),
            at(i1, level),
            at(i0, level),
            Vec3::Y,
            coping,
        );
        let inward = at((i0 + i1) / 2.0 - (o0 + o1) / 2.0, 0.0);
        m.quad_facing(
            at(i0, level - WATER_DOWN_M),
            at(i1, level - WATER_DOWN_M),
            at(i1, level),
            at(i0, level),
            inward,
            coping,
        );
        m.quad_facing(
            at(o0, low),
            at(o1, low),
            at(o1, level),
            at(o0, level),
            -inward,
            crate::geometry::mix(coping, rgb(0xb9b3a6), 0.4),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pools_are_drawn_and_none_is_on_the_road() {
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        assert_eq!(route.pools.len(), 2);
        let m = pools(&route);
        assert!(m.triangle_count() > 0);
        // Nothing of them is on the road.
        let line = rustine_world::Line::of(&route);
        for (face, _) in m.faces() {
            if let Some((d, k, _)) = line.off(face[0].x, face[0].z) {
                assert!(
                    d > route.half_width_at(k),
                    "a pool on the road at {}",
                    face[0]
                );
            }
        }
    }
}
