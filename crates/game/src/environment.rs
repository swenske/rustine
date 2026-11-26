//! The land around the velodrome: faceted ground that rises into hills far
//! away, and trees. Everything comes from a seed, so it is the same on every
//! run (and, later, on every player's machine).

use glam::{Vec2, Vec3};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::season::{Look, Season};
use crate::velodrome;

/// Deterministic hash of two integers and a seed into [0, 1).
fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

/// Smooth value noise in [0, 1).
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (xf, yf) = (x - x.floor(), y - y.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v) = (s(xf), s(yf));
    let a = hash(xi, yi, seed);
    let b = hash(xi + 1, yi, seed);
    let c = hash(xi, yi + 1, seed);
    let d = hash(xi + 1, yi + 1, seed);
    let top = a + (b - a) * u;
    let bottom = c + (d - c) * u;
    top + (bottom - top) * v
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    for octave in 0..4 {
        sum += amp * noise(x * freq, y * freq, seed + octave);
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / 0.9375
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub const SEED: u32 = 0x5275_7374; // "Rust"
/// The flat ground sits a little below the track's zero, so the infield and
/// the blue band (at 0) never fight with it for the same pixels.
pub const GROUND_LEVEL: f32 = -0.12;
const EXTENT: f32 = 520.0;
const CELLS: i32 = 70;

/// Ground height: flat around the velodrome, gentle bumps beyond, hills on
/// the horizon.
pub fn height(x: f32, z: f32) -> f32 {
    // The velodrome area is an oval, a bit larger than the track.
    let ox = (x.abs() - velodrome::straight_m() / 2.0).max(0.0);
    let r = (ox * ox + z * z).sqrt();
    let near = smoothstep(48.0, 110.0, r);
    let far = smoothstep(170.0, 420.0, r);
    GROUND_LEVEL
        + near * (fbm(x / 70.0, z / 70.0, SEED) * 9.0 - 2.0)
        + far * fbm(x / 140.0, z / 140.0, SEED + 7) * 70.0
}

pub fn ground_mesh() -> FlatMesh {
    ground_mesh_in(Look::default())
}

/// The land around the velodrome, as the season has it.
pub fn ground_mesh_in(look: Look) -> FlatMesh {
    let mut m = FlatMesh::new();
    let (grass, grass_dark, hill, dry) = if look.snow {
        (0xeef0f2, 0xdfe3e6, 0xf2f3f5, 0xe8eaec)
    } else {
        match look.season {
            Season::Spring => (0x92c860, 0x76a84c, 0xaccf70, 0xc4bc7c),
            Season::Summer => (0x8cbf5d, 0x6f9d48, 0xa8c66c, 0xc9b77a),
            Season::Autumn => (0x9aaa5a, 0x7f8f46, 0xb0b066, 0xc4a870),
            Season::Winter => (0x98a06a, 0x858c5e, 0xa6aa78, 0xb4a888),
        }
    };
    let (grass, grass_dark, hill, dry) = (rgb(grass), rgb(grass_dark), rgb(hill), rgb(dry));
    let step = 2.0 * EXTENT / CELLS as f32;
    let point = |i: i32, j: i32| {
        let x = -EXTENT + i as f32 * step;
        let z = -EXTENT + j as f32 * step;
        Vec3::new(x, height(x, z), z)
    };
    for i in 0..CELLS {
        for j in 0..CELLS {
            let (a, b, c, d) = (
                point(i, j),
                point(i + 1, j),
                point(i + 1, j + 1),
                point(i, j + 1),
            );
            for (k, (p, q, r)) in [(a, d, c), (a, c, b)].into_iter().enumerate() {
                let centre = (p + q + r) / 3.0;
                let jitter = hash(i * 2 + k as i32, j, SEED + 3);
                let mut color = mix(grass, grass_dark, jitter * 0.6);
                color = mix(color, hill, smoothstep(6.0, 40.0, centre.y));
                color = mix(color, dry, smoothstep(40.0, 70.0, centre.y) * 0.7);
                m.tri_facing(p, q, r, Vec3::Y, color);
            }
        }
    }
    m
}

/// Trees in a wide ring around the velodrome, clear of the stand.
pub fn trees_mesh() -> FlatMesh {
    trees_mesh_in(Look::default())
}

/// The same, as the season has them.
pub fn trees_mesh_in(look: Look) -> FlatMesh {
    let mut m = FlatMesh::new();
    let trunk = rgb(0x8a5a3b);
    let (palette, _, light) = crate::route::leaves_of(look.season);
    let white = |color: [f32; 4]| {
        if look.snow {
            mix(color, rgb(0xf4f6f8), 0.45)
        } else {
            color
        }
    };
    let leaves = [palette[0], palette[1], palette[2], palette[3]].map(|leaf| white(rgb(leaf)));
    let pine = white(rgb(0x2f5d3a));
    let light = rgb(light);
    let mut placed: Vec<Vec2> = Vec::new();
    let mut n = 0;
    let mut tries = 0;
    while n < 260 && tries < 6000 {
        tries += 1;
        let a = hash(tries, 1, SEED) * std::f32::consts::TAU;
        let r = 60.0 + hash(tries, 2, SEED).powf(0.7) * 280.0;
        let pos = Vec2::new(a.cos() * r * 1.3, a.sin() * r);
        // Keep the stand side open, and away from the track.
        if pos.y < -20.0 && pos.y > -75.0 && pos.x.abs() < 60.0 {
            continue;
        }
        if placed.iter().any(|p| p.distance(pos) < 7.0) {
            continue;
        }
        placed.push(pos);
        n += 1;
        let base = Vec3::new(pos.x, height(pos.x, pos.y) - 0.2, pos.y);
        let size = 0.8 + hash(tries, 3, SEED) * 0.6;
        let turn = hash(tries, 4, SEED) * 3.0;
        // It sways in the wind, from its foot to its top.
        let from = m.corner_count();
        let pine_tree = hash(tries, 5, SEED) < 0.4;
        let tall = if pine_tree { 9.2 } else { 7.2 } * size;
        if pine_tree {
            // Pine: a trunk and stacked cones.
            m.stem(base, base + Vec3::Y * 2.0 * size, 0.5 * size, 2, trunk);
            for (k, (radius, height, lift)) in [(3.2, 5.0, 1.6), (2.5, 4.2, 3.8), (1.7, 3.4, 5.8)]
                .into_iter()
                .enumerate()
            {
                let shade = mix(pine, light, 0.08 * k as f32);
                m.cone(
                    base + Vec3::Y * lift * size,
                    radius * size,
                    height * size,
                    7,
                    turn + k as f32,
                    shade,
                );
            }
        } else {
            // Round tree: a trunk and one or two lumps of leaves.
            let color =
                leaves[(hash(tries, 6, SEED) * leaves.len() as f32) as usize % leaves.len()];
            m.stem(base, base + Vec3::Y * 3.0 * size, 0.6 * size, 3, trunk);
            m.icosahedron(
                base + Vec3::Y * 4.6 * size,
                Vec3::new(3.0, 2.6, 3.0) * size,
                color,
                mix(color, light, 0.45),
            );
            if hash(tries, 7, SEED) < 0.5 {
                let side = Vec3::new(1.6, 0.0, 0.8) * size;
                m.icosahedron(
                    base + Vec3::Y * 3.8 * size + side,
                    Vec3::new(1.8, 1.6, 1.8) * size,
                    color,
                    mix(color, light, 0.45),
                );
            }
        }
        m.sways(from..m.corner_count(), base.y, tall);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_deterministic_and_bounded() {
        for i in 0..200 {
            let (x, y) = (i as f32 * 0.37, i as f32 * 0.91);
            let v = fbm(x, y, SEED);
            assert!((0.0..=1.0).contains(&v));
            assert_eq!(v, fbm(x, y, SEED));
        }
    }

    #[test]
    fn the_velodrome_stands_on_flat_ground() {
        for &(x, z) in &[(0.0, 0.0), (40.0, 30.0), (-60.0, -35.0), (0.0, -45.0)] {
            assert_eq!(height(x, z), GROUND_LEVEL, "at {x}, {z}");
        }
        assert!(height(450.0, 0.0) > 5.0);
    }

    #[test]
    fn meshes_are_built() {
        assert!(ground_mesh().triangle_count() == (CELLS * CELLS * 2) as usize);
        assert!(trees_mesh().triangle_count() > 1000);
    }
}
