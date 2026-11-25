//! A volcano's lava (`rustine_world::corridor`'s Glutberg): the cells of
//! rock its file tints as lava (its crater's lake, its flows), drawn apart
//! a little above the ground, in its own colours, glowing day and night
//! (crates/godot's `world.rs`); and where its light falls at night
//! (`night.rs`' fires). Its tints, and the volcano's other grounds
//! (basalt, old flows, ash, cinders), whatever the climate: a game that
//! does not know them draws rock and sand as ever.

use std::collections::HashSet;

use glam::Vec3;
use rustine_world::{Cover, Route};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::life::dice;

/// A rock's tints: basalt, lava, an old flow; a sand's: ash, cinders.
pub const BASALT: u8 = 4;
pub const LAVA: u8 = 5;
pub const OLD_FLOW: u8 = 6;
pub const ASH: u8 = 4;
pub const CINDER: u8 = 5;
/// How far above the ground the lava's face lies, metres: over the
/// ground's own triangles, which are its crust's colour.
const LIFT_M: f32 = 0.12;
/// One light of the night for so many cells of lava across.
const LIGHT_EVERY: usize = 6;

/// The volcano's ground, if a cell is of it: the same all year.
pub fn ground(cover: Cover, tint: u8) -> Option<u32> {
    Some(match (cover, tint) {
        (Cover::Rock, BASALT) => 0x353335,
        (Cover::Rock, LAVA) => 0x2b1a14,
        (Cover::Rock, OLD_FLOW) => 0x2e2a29,
        (Cover::Sand, ASH) => 0x4a4647,
        (Cover::Sand, CINDER) => 0x7d3b2a,
        _ => return None,
    })
}

/// Whether a cell is lava.
pub fn is_lava(cover: Cover, tint: u8) -> bool {
    cover == Cover::Rock && tint == LAVA
}

/// The lava of a route, and where its light falls at night.
pub struct Lava {
    pub mesh: FlatMesh,
    pub lights: Vec<Vec3>,
}

pub fn lava(route: &Route) -> Lava {
    let g = &route.grid;
    let mut mesh = FlatMesh::new();
    let mut blocks = HashSet::new();
    let mut lights = Vec::new();
    let node = |i: usize, j: usize| {
        Vec3::new(
            g.x0 + i as f32 * g.cell,
            g.node(i, j) + LIFT_M,
            g.z0 + j as f32 * g.cell,
        )
    };
    for j in 0..g.nz {
        for i in 0..g.nx {
            let (cover, tint, _) = g.cover(i, j);
            if !is_lava(cover, tint) {
                continue;
            }
            let (nw, ne, se, sw) = (
                node(i, j),
                node(i + 1, j),
                node(i + 1, j + 1),
                node(i, j + 1),
            );
            // Bright where it runs, darker red where its crust floats.
            let hot = |salt: u32| {
                let t = dice(i as u32 ^ 0x1a7a, j as u32 ^ salt);
                mix(rgb(0xffa040), rgb(0xc8361a), t * t)
            };
            mesh.tri_facing(nw, ne, se, Vec3::Y, hot(1));
            mesh.tri_facing(nw, se, sw, Vec3::Y, hot(2));
            if blocks.insert((i / LIGHT_EVERY, j / LIGHT_EVERY)) {
                lights.push((nw + se) / 2.0 + Vec3::Y * 2.0);
            }
        }
    }
    Lava { mesh, lights }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glutberg_s_lava_glows_in_its_crater_and_its_flows() {
        let route = Route::parse(&rustine_world::corridor::le_glutberg()).unwrap();
        let lava = lava(&route);
        assert!(
            lava.mesh.triangle_count() > 300,
            "{}",
            lava.mesh.triangle_count()
        );
        assert!(lava.lights.len() > 5, "{}", lava.lights.len());
        // Its lights near the road's end, where the crater is.
        let end = route.line[route.line.len() - 1];
        let near = lava
            .lights
            .iter()
            .filter(|p| (p.x - end[0]).hypot(p.z - end[1]) < 400.0)
            .count();
        assert!(near > 0);
    }
}
