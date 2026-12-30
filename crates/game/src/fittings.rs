//! What hangs on a house near the road, and stands at its foot: its
//! gutters under the slopes of its roof, the pipe that comes down from
//! one at a corner, a letter box by its door, and, by one house in five,
//! its bins. Off the road and what lies beside it.

use glam::{Quat, Vec2, Vec3};
use rustine_world::Grid;

use crate::geometry::{FlatMesh, rgb};
use crate::route::{Corridor, chance};

/// How near the road's middle a house has them, metres: further, nobody
/// sees them.
const NEAR_M: f32 = 28.0;
/// How much further than the road's shoulder its bins stand.
const OFF_THE_ROAD_M: f32 = 1.5;
const ZINC: u32 = 0x9aa1a3;

/// The gutters of a house drawn as a box under two slopes: `corners`, its
/// ridge along the first of its walls, its eaves at `eaves`; `n`, its
/// number.
pub(crate) fn fit(
    m: &mut FlatMesh,
    g: &Grid,
    road: &Corridor,
    corners: &[Vec2; 4],
    eaves: f32,
    n: u32,
) {
    let middle = corners.iter().copied().sum::<Vec2>() / 4.0;
    for (a, b) in [(corners[0], corners[1]), (corners[3], corners[2])] {
        let wall = (a + b) / 2.0;
        if road.distance(wall) > NEAR_M {
            continue;
        }
        let along = (b - a).normalize_or(Vec2::X);
        let out = {
            let out = Vec2::new(-along.y, along.x);
            if out.dot(wall - middle) >= 0.0 {
                out
            } else {
                -out
            }
        };
        let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
        let zinc = rgb(ZINC);
        let line = out * 0.07;
        m.beam(
            at(a + line, eaves - 0.02),
            at(b + line, eaves - 0.02),
            0.11,
            zinc,
        );
        // Its pipe, at the end its number says, down to the ground.
        let (corner, inward) = if chance(n, 91) < 0.5 {
            (a, along)
        } else {
            (b, -along)
        };
        let pipe = corner + inward * 0.18 + line;
        let foot = g.height(pipe.x, pipe.y);
        if eaves - foot > 1.5 {
            m.beam(at(pipe, eaves - 0.05), at(pipe, foot), 0.075, zinc);
        }
        // Its bins, beside it.
        if chance(n, 92) >= 0.2 || wall.distance(a) < 1.6 {
            continue;
        }
        let turn = Quat::from_rotation_y((-along.y).atan2(along.x));
        for (k, lid) in [0x2f5d3a, 0xd9b52a].into_iter().enumerate() {
            let p = corner + inward * (0.75 + 0.62 * k as f32) + out * 0.42;
            if road.covers(p, OFF_THE_ROAD_M) {
                continue;
            }
            let ground = g.height(p.x, p.y);
            m.cuboid(
                at(p, ground + 0.48),
                Vec3::new(0.24, 0.48, 0.27),
                turn,
                rgb(0x3b4043),
            );
            m.cuboid(
                at(p, ground + 0.99),
                Vec3::new(0.26, 0.035, 0.3),
                turn,
                rgb(lid),
            );
        }
    }
}
