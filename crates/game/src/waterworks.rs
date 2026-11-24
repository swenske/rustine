//! What is built at the water near the road (the route's `waterworks`): a
//! quay's stone wall along the bank, down into the water, under its
//! coping; a pontoon's deck of planks out over the water on its posts; a
//! groyne's row of wooden posts down a beach into the sea (one long timber
//! further from the road); a jetty of stone standing out of the water; a
//! slipway's ramp of concrete down into it; a weir across a stream, its
//! sill and the foam of the water falling over it.

use glam::{Quat, Vec2, Vec3};
use rustine_world::{Climate, Cover, Line, Route, WaterworkKind};

use crate::geometry::{FlatMesh, mix, rgb};
use crate::life::dice;

/// How near the road a groyne has each of its posts drawn, metres.
const POSTS_NEAR_M: f32 = 120.0;
/// How far apart a groyne's posts stand, metres.
const POST_EVERY_M: f32 = 0.45;
/// How far apart a pontoon's posts stand along it, metres.
const PONTOON_POSTS_M: f32 = 4.0;

/// The points of a line every `step` metres at most.
fn densified(points: &[[f32; 2]], step: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
        let pieces = (a.distance(b) / step).ceil().max(1.0) as usize;
        for k in 0..pieces {
            out.push(a.lerp(b, k as f32 / pieces as f32));
        }
    }
    if let Some(last) = points.last() {
        out.push(Vec2::from(*last));
    }
    out
}

/// The level of the water a work stands in: a cell of water lies at its
/// level, so the lowest of the ground under it where that is water, else
/// the lowest of the ground (a stream too narrow to be water).
fn level_of(route: &Route, points: &[Vec2]) -> f32 {
    let g = &route.grid;
    let wet = points
        .iter()
        .filter(|p| g.cover_at(p.x, p.y) == Some(Cover::Water))
        .map(|p| g.height(p.x, p.y))
        .fold(f32::MAX, f32::min);
    if wet < f32::MAX {
        wet
    } else {
        points
            .iter()
            .map(|p| g.height(p.x, p.y))
            .fold(f32::MAX, f32::min)
    }
}

/// A box from `p` to `q`, `wide` across, from `low` to `top`.
fn slab(m: &mut FlatMesh, p: Vec2, q: Vec2, wide: f32, low: f32, top: f32, color: [f32; 4]) {
    let length = p.distance(q);
    if length < 0.05 || top <= low {
        return;
    }
    let along = (q - p) / length;
    let middle = (p + q) / 2.0;
    m.cuboid(
        Vec3::new(middle.x, (low + top) / 2.0, middle.y),
        Vec3::new(length / 2.0 + 0.02, (top - low) / 2.0, wide / 2.0),
        Quat::from_rotation_y((-along.y).atan2(along.x)),
        color,
    );
}

/// A sloping deck from `p` at `yp` to `q` at `yq`, `wide` across: its top
/// and its two sides, `deep` down.
fn ramp(
    m: &mut FlatMesh,
    (p, yp): (Vec2, f32),
    (q, yq): (Vec2, f32),
    wide: f32,
    deep: f32,
    color: [f32; 4],
) {
    let length = p.distance(q);
    if length < 0.05 {
        return;
    }
    let along = (q - p) / length;
    let side = Vec2::new(-along.y, along.x) * (wide / 2.0);
    let at = |r: Vec2, y: f32| Vec3::new(r.x, y, r.y);
    let (a, b, c, d) = (
        at(p - side, yp),
        at(q - side, yq),
        at(q + side, yq),
        at(p + side, yp),
    );
    m.quad_facing(a, b, c, d, Vec3::Y, color);
    let darker = crate::route::brighten(color, 0.8);
    let down = Vec3::Y * deep;
    let out = Vec3::new(side.x, 0.0, side.y);
    m.quad_facing(a, b, b - down, a - down, -out, darker);
    m.quad_facing(d, c, c - down, d - down, out, darker);
}

pub fn waterworks(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    if route.waterworks.is_empty() {
        return m;
    }
    let g = &route.grid;
    let line = Line::of(route);
    let south = route.climate == Climate::Mediterranean;
    let stone = rgb(if south { 0xb3a58e } else { 0x8f8a80 });
    let concrete = rgb(0xa29e94);
    let planks = [rgb(0x8b6b4a), rgb(0x7f6042), rgb(0x947552)];
    let timber = [rgb(0x5f5244), rgb(0x6b5d4c), rgb(0x564a3e)];
    let dark = rgb(0x4e3d2e);
    let foam = rgb(0xe9f0f1);
    for (n, work) in route.waterworks.iter().enumerate() {
        let k = n as u32;
        let points = densified(&work.points, 2.0);
        let level = level_of(route, &points);
        let ground = |p: Vec2| g.height(p.x, p.y);
        let wet = |p: Vec2| g.cover_at(p.x, p.y) == Some(Cover::Water);
        match work.kind {
            WaterworkKind::Quay => {
                // From the bank's top down into the water, its coping
                // lighter.
                let coping = mix(stone, rgb(0xd8d2c6), 0.35);
                for pair in points.windows(2) {
                    let (p, q) = (pair[0], pair[1]);
                    let along = (q - p).normalize_or_zero();
                    let side = Vec2::new(-along.y, along.x) * 3.0;
                    let around = [p, q, p + side, p - side, q + side, q - side].map(ground);
                    let top = ground(p).max(ground(q)) + 0.25;
                    let low = around.iter().copied().fold(f32::MAX, f32::min) - 1.0;
                    slab(&mut m, p, q, 0.8, low.min(top - 0.8), top, stone);
                    slab(&mut m, p, q, 1.0, top - 0.05, top + 0.12, coping);
                }
            }
            WaterworkKind::Pontoon => {
                // Its deck just above the water, up the bank on land; its
                // posts down into the water, their heads above the deck.
                let points = densified(&work.points, 1.0);
                let level = level_of(route, &points);
                let deck = |p: Vec2| (level + 0.45).max(ground(p) + 0.2);
                let mut along_m = 0.0;
                let mut next_post = 0.0;
                for (j, pair) in points.windows(2).enumerate() {
                    let (p, q) = (pair[0], pair[1]);
                    let color =
                        planks[(dice(k.wrapping_mul(31) ^ j as u32, 71) * 3.0) as usize % 3];
                    ramp(&mut m, (p, deck(p)), (q, deck(q)), 2.0, 0.25, color);
                    along_m += p.distance(q);
                    if along_m >= next_post || j + 2 == points.len() {
                        next_post = along_m + PONTOON_POSTS_M;
                        let across = (q - p).normalize_or_zero().perp() * 0.95;
                        for post in [q + across, q - across] {
                            let foot = if wet(post) {
                                level - 1.5
                            } else {
                                ground(post) - 0.3
                            };
                            m.beam(
                                Vec3::new(post.x, foot, post.y),
                                Vec3::new(post.x, deck(q) + 0.45, post.y),
                                0.2,
                                dark,
                            );
                        }
                    }
                }
            }
            WaterworkKind::Groyne => {
                // A row of posts as high as a man's waist out of the sand,
                // and out of the sea; further from the road, one timber.
                let near = work
                    .points
                    .iter()
                    .any(|p| line.off(p[0], p[1]).is_some_and(|(d, ..)| d < POSTS_NEAR_M));
                if near {
                    let posts = densified(&work.points, POST_EVERY_M);
                    for (j, p) in posts.iter().enumerate() {
                        let seed = k.wrapping_mul(53) ^ j as u32;
                        let foot = ground(*p) - 0.6;
                        let top = ground(*p) + 0.9 + dice(seed, 72) * 0.35;
                        m.cuboid(
                            Vec3::new(p.x, (foot + top) / 2.0, p.y),
                            Vec3::new(0.14, (top - foot) / 2.0, 0.14),
                            Quat::from_rotation_y(dice(seed, 73) * 0.6),
                            timber[(dice(seed, 74) * 3.0) as usize % 3],
                        );
                    }
                } else {
                    for pair in points.windows(2) {
                        let (p, q) = (pair[0], pair[1]);
                        let low = ground(p).min(ground(q)) - 0.6;
                        slab(
                            &mut m,
                            p,
                            q,
                            0.28,
                            low,
                            ground(p).max(ground(q)) + 1.0,
                            timber[0],
                        );
                    }
                }
            }
            WaterworkKind::Jetty => {
                // Stone out of the water, as high as a wave would not top;
                // its top lighter.
                let top = |p: Vec2| (level + 2.2).max(ground(p) + 0.5);
                let cap = mix(concrete, rgb(0xd8d4ca), 0.3);
                for pair in points.windows(2) {
                    let (p, q) = (pair[0], pair[1]);
                    let high = top(p).max(top(q));
                    slab(
                        &mut m,
                        p,
                        q,
                        4.0,
                        level - 2.0,
                        high - 0.15,
                        if south { stone } else { concrete },
                    );
                    slab(&mut m, p, q, 4.1, high - 0.15, high, cap);
                }
            }
            WaterworkKind::Slipway => {
                // On the ground down the bank, and on under the water.
                let surface = |p: Vec2| {
                    if wet(p) {
                        level - 0.25
                    } else {
                        ground(p) + 0.06
                    }
                };
                for pair in points.windows(2) {
                    let (p, q) = (pair[0], pair[1]);
                    ramp(&mut m, (p, surface(p)), (q, surface(q)), 4.0, 0.4, concrete);
                }
            }
            WaterworkKind::Weir => {
                // Its sill across, the water falling over it white on
                // either side.
                let sill = mix(stone, concrete, 0.5);
                let points = densified(&work.points, 1.0);
                let level = level_of(route, &points);
                for pair in points.windows(2) {
                    let (p, q) = (pair[0], pair[1]);
                    let top = level + 0.25;
                    slab(&mut m, p, q, 1.2, level - 0.8, top, sill);
                    let across = (q - p).normalize_or_zero().perp();
                    for side in [1.0, -1.0] {
                        let (a, b) = (p + across * side * 1.3, q + across * side * 1.3);
                        if ground(a) > top || ground(b) > top {
                            continue;
                        }
                        let y = level + 0.04;
                        ramp(&mut m, (a, y), (b, y), 1.4, 0.0, foam);
                    }
                }
            }
            WaterworkKind::Other => {}
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustine_world::Waterwork;

    #[test]
    fn what_is_built_at_the_water_stands_there() {
        // The village of the importer's tests: a pontoon out into its pond,
        // a weir across its river, a quay along it, a slipway into the
        // pond.
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        assert_eq!(route.waterworks.len(), 4);
        let m = waterworks(&route);
        assert!(m.triangle_count() > 100, "{}", m.triangle_count());
        // The pontoon's deck above the pond's water, out to its end.
        let pontoon = &route.waterworks[0];
        assert_eq!(pontoon.kind, WaterworkKind::Pontoon);
        let end = Vec2::from(pontoon.points[1]);
        let water = route.grid.height(end.x, end.y);
        let deck: Vec<f32> = m
            .positions()
            .iter()
            .filter(|p| (p[0] - end.x).abs() < 0.8 && (p[2] - end.y).abs() < 1.1)
            .map(|p| p[1])
            .collect();
        assert!(
            deck.iter().any(|y| (y - water - 0.45).abs() < 0.05),
            "{water}: {deck:?}"
        );
        // No boat goes there.
        assert!(route.by_the_works(end.x, end.y));
        assert!(!route.by_the_works(-320.0, 88.0));
        // A groyne near the road, post by post; a kind not known, nothing.
        let mut beach = route.clone();
        beach.waterworks = vec![
            Waterwork {
                kind: WaterworkKind::Groyne,
                points: vec![[0.0, 20.0], [0.0, 40.0]],
            },
            Waterwork {
                kind: WaterworkKind::Other,
                points: vec![[0.0, 60.0], [0.0, 80.0]],
            },
        ];
        let posts = waterworks(&beach).triangle_count();
        assert!(posts >= 40 * 12, "{posts}");
    }
}
