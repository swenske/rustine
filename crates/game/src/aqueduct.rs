//! A canal over a valley (`rustine_world::Aqueduct`): one bridge of
//! masonry arches (`bridge.rs`' own), as wide as the canal and its two
//! towpaths, whose piers keep off the roads under it; its water between
//! two copings, at the canal's level, and on each side a towpath, which
//! goes on a little onto the embankment.

use glam::{Vec2, Vec3};
use rustine_world::{Aqueduct, Line, Route, Way, Ways};

use crate::bridge::{Vaults, arches};
use crate::geometry::{FlatMesh, rgb};
use crate::route::way_color;

/// How wide the stone along the water is, metres.
const COPING_M: f32 = 0.35;
/// How far under its towpaths the top of its arches is: the depth of its
/// trough, and the stone under it.
const CROWN_M: f32 = 2.6;
/// How far its towpaths go on beyond it.
const ONTO_M: f32 = 10.0;
const COPING: u32 = 0xb8ab96;
const TROUGH: u32 = 0x6f6557;

/// What the canals' bridges of a route are made of: their stone and
/// their paths, and their water, which is drawn as water.
#[derive(Default)]
pub struct Aqueducts {
    pub stone: FlatMesh,
    pub water: FlatMesh,
}

pub fn aqueducts(route: &Route) -> Aqueducts {
    let mut out = Aqueducts::default();
    if route.aqueducts.is_empty() {
        return out;
    }
    let (line, ways) = (Line::of(route), Ways::of(route));
    for bridge in &route.aqueducts {
        aqueduct(&mut out, route, &line, &ways, bridge);
    }
    out
}

fn aqueduct(out: &mut Aqueducts, route: &Route, line: &Line, ways: &Ways, bridge: &Aqueduct) {
    let (from, to) = (Vec2::from(bridge.from), Vec2::from(bridge.to));
    let length = from.distance(to);
    if length < 4.0 {
        return;
    }
    let along = (to - from) / length;
    let side = Vec3::new(-along.y, 0.0, along.x);
    // A point `s` along it, `a` across, `up` over the water.
    let at = |s: f32, a: f32, up: f32| {
        let p = from + along * s;
        let t = (s / length).clamp(0.0, 1.0);
        let level = bridge.levels[0] + (bridge.levels[1] - bridge.levels[0]) * t;
        Vec3::new(p.x, level + up, p.y) + side * a
    };
    let half = bridge.half_width();
    // Its arches, between parapets: their deck a pavement's height under
    // the towpaths, as a road's is under its footways.
    let pieces = (length / 2.0).ceil() as usize;
    let deck_up = Aqueduct::PATHS_UP_M - rustine_world::PAVEMENT_UP_M;
    let points: Vec<Vec3> = (0..=pieces)
        .map(|k| at(length * k as f32 / pieces as f32, 0.0, deck_up))
        .collect();
    let across = vec![side; points.len()];
    let inner = vec![half; points.len()];
    // No pier on a road under it.
    let free = |s: f32| {
        (-4..=4).all(|k| {
            let p = at(s, half * k as f32 / 4.0, 0.0);
            line.off(p.x, p.z)
                .is_none_or(|(d, k, _)| d > route.half_width_at(k) + route.shoulder_at(k) + 1.4)
                && !ways.within(p.x, p.z, |way| {
                    (matches!(way.kind, Way::ROAD | Way::MOTORWAY) && way.heights.is_none())
                        .then_some(way.width / 2.0 + 1.6)
                })
        })
    };
    let vaults = Vaults {
        crown_m: CROWN_M,
        free: &free,
    };
    arches(&mut out.stone, route, &points, &across, &inner, &vaults);
    // The water, and the stone along it.
    out.water.quad_facing(
        at(0.0, -bridge.trough, 0.0),
        at(length, -bridge.trough, 0.0),
        at(length, bridge.trough, 0.0),
        at(0.0, bridge.trough, 0.0),
        Vec3::Y,
        rgb(0x5f8fae),
    );
    let m = &mut out.stone;
    let up = Aqueduct::PATHS_UP_M;
    for (s, path) in [(-1.0f32, bridge.paths[0]), (1.0, bridge.paths[1])] {
        let (water, stone) = (s * bridge.trough, s * (bridge.trough + COPING_M));
        m.quad_facing(
            at(0.0, water, -0.4),
            at(length, water, -0.4),
            at(length, water, up),
            at(0.0, water, up),
            -side * s,
            rgb(TROUGH),
        );
        m.quad_facing(
            at(0.0, water, up),
            at(length, water, up),
            at(length, stone, up),
            at(0.0, stone, up),
            Vec3::Y,
            rgb(COPING),
        );
        // The towpath, on beyond the bridge until it lies on the bank.
        let color = way_color(&Way {
            kind: path.kind,
            width: path.width,
            points: Vec::new(),
            heights: None,
            lanes: None,
            oneway: 0,
            street: false,
            foot: false,
            surface: path.surface,
            parking: false,
            speed: None,
        });
        let outer = s * half;
        m.quad_facing(
            at(0.0, stone, up),
            at(length, stone, up),
            at(length, outer, up),
            at(0.0, outer, up),
            Vec3::Y,
            color,
        );
        for (end, on) in [(0.0, -ONTO_M), (length, length + ONTO_M)] {
            // Down onto the bank, its sides into it.
            let low = |a: f32, up: f32| {
                let p = at(on, a, up);
                p.with_y(route.grid.height(p.x, p.z).min(p.y).max(p.y - 1.5) + 0.03)
            };
            m.quad_facing(
                at(end, stone, up),
                at(end, outer, up),
                low(outer, up),
                low(stone, up),
                Vec3::Y,
                color,
            );
            for (a, toward) in [(stone, -side * s), (outer, side * s)] {
                let down = Vec3::Y * 1.5;
                m.quad_facing(
                    at(end, a, up),
                    low(a, up),
                    low(a, up) - down,
                    at(end, a, up) - down,
                    toward,
                    rgb(crate::route::BANK),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::village;
    use rustine_world::AqueductPath;

    #[test]
    fn a_canal_s_bridge_carries_its_water_and_stands_off_the_road() {
        // Over the village's road, square to it, 9 m up.
        let mut route = village();
        let p = route.line[20];
        let h = crate::route::heading(&route, 20);
        let (middle, across) = (Vec2::new(p[0], p[1]), Vec2::new(-h.y, h.x) * 40.0);
        let path = AqueductPath {
            width: 3.0,
            kind: Way::TRACK,
            surface: Some(1),
        };
        route.aqueducts = vec![Aqueduct {
            from: (middle - across).into(),
            to: (middle + across).into(),
            levels: [p[2] + 9.0; 2],
            trough: 4.0,
            paths: [path; 2],
        }];
        let drawn = aqueducts(&route);
        // Its water at the canal's level, all along.
        assert!(drawn.water.triangle_count() >= 2);
        assert!(
            drawn
                .water
                .corners()
                .all(|c| (c.y - p[2] - 9.0).abs() < 1e-3)
        );
        // Nothing of its stone on the road, up to a lorry's height.
        let line = Line::of(&route);
        for (corners, _) in drawn.stone.faces() {
            let middle = corners.iter().copied().sum::<Vec3>() / 3.0;
            if middle.y < p[2] + 4.3 {
                let clear = line
                    .off(middle.x, middle.z)
                    .is_none_or(|(d, k, _)| d > route.half_width_at(k) + 0.3);
                assert!(clear, "stone on the road at {middle}");
            }
        }
        // None of it where there is none.
        assert_eq!(aqueducts(&village()).stone.triangle_count(), 0);
    }
}
