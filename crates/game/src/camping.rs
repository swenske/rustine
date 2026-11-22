//! The campsites near the road (`Route::campsites`): their pitches, in rows
//! along the longest side of their outline, each with what stands on it
//! (a tent, a family's tent, a caravan and its car, a camper van, a mobile
//! home on its deck), or nothing; never on a house, a way, the water, a
//! pool, the road nor against a tree. Fewer tents out of summer, none in
//! winter: the mobile homes stay. The same at every ride.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rustine_world::{Cover, Houses, Line, Near, Route, Ways};

use crate::geometry::{FlatMesh, rgb};
use crate::life::{car, dice, facing, pen, pick};
use crate::route::brighten;
use crate::season::Season;

/// A pitch's side, metres, and how many pitches a campsite has at most.
const PITCH_M: f32 = 9.5;
const MOST: usize = 160;

/// What stands on a pitch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pitched {
    Tent,
    FamilyTent,
    Caravan,
    Camper,
    MobileHome,
}

const TENTS: [u32; 6] = [0x2a9d8f, 0xe76f51, 0xe9c46a, 0x457b9d, 0x6a994e, 0xf4a261];
const HOMES: [u32; 4] = [0xe8e2d4, 0xc8a77a, 0xd9d4c7, 0x9fb5a3];

/// Whether `p` is inside a ring.
fn inside(ring: &[[f32; 2]], p: Vec2) -> bool {
    let mut hit = false;
    for k in 0..ring.len() {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        if (a[1] <= p.y) != (b[1] <= p.y)
            && p.x < a[0] + (p.y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            hit = !hit;
        }
    }
    hit
}

/// What stands on each pitch of a route's campsites: where, turned which
/// way, and what.
pub fn pitches(route: &Route, season: Season) -> Vec<(Vec2, f32, Pitched)> {
    let (line, ways, houses) = (
        Line::of(route),
        Ways::of(route),
        Houses::of(&route.buildings),
    );
    let mut trees: Near<Vec2> = Near::new();
    for tree in &route.trees {
        trees.add(tree.0, tree.1, Vec2::new(tree.0, tree.1));
    }
    let mut out = Vec::new();
    for (n, ring) in route.campsites.iter().enumerate() {
        // Rows along its longest side.
        let (mut along, mut longest) = (Vec2::X, 0.0);
        for k in 0..ring.len() {
            let (a, b) = (Vec2::from(ring[k]), Vec2::from(ring[(k + 1) % ring.len()]));
            if a.distance(b) > longest {
                longest = a.distance(b);
                along = (b - a).normalize_or(Vec2::X);
            }
        }
        let across = along.perp();
        let origin = Vec2::from(ring[0]);
        let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
        for p in ring {
            let d = Vec2::from(*p) - origin;
            let q = Vec2::new(d.dot(along), d.dot(across));
            lo = lo.min(q);
            hi = hi.max(q);
        }
        let mut count = 0;
        let mut i = lo.x + PITCH_M / 2.0;
        while i < hi.x && count < MOST {
            let mut j = lo.y + PITCH_M / 2.0;
            while j < hi.y && count < MOST {
                let p = origin + along * i + across * j;
                j += PITCH_M;
                let clear = inside(ring, p)
                    && [Vec2::ZERO, along, -along, across, -across]
                        .iter()
                        .all(|d| inside(ring, p + *d * 3.5))
                    && !houses.within(p.x, p.y, 3.0)
                    && !ways.within(p.x, p.y, |way| Some(way.width / 2.0 + 2.0))
                    && route.grid.cover_at(p.x, p.y) != Some(Cover::Water)
                    && line
                        .off(p.x, p.y)
                        .is_none_or(|(d, k, _)| d > route.half_width_at(k) + 6.0)
                    && !trees.around(p.x, p.y).any(|t| t.distance(p) < 3.2)
                    && !route.pools.iter().any(|pool| inside(pool, p));
                if !clear {
                    continue;
                }
                count += 1;
                let seed = (n as u32).wrapping_mul(7919) ^ (count as u32).wrapping_mul(104_729);
                let roll = dice(seed, 31);
                // Mobile homes all year; the rest in summer, fewer in
                // spring and autumn, none in winter.
                let out_of_season = match season {
                    Season::Summer => 0.0,
                    Season::Spring | Season::Autumn => 0.55,
                    Season::Winter => 1.0,
                };
                let what = match roll {
                    r if r < 0.22 => Some(Pitched::MobileHome),
                    r if r < 0.85 && dice(seed, 32) < out_of_season => None,
                    r if r < 0.47 => Some(Pitched::Tent),
                    r if r < 0.6 => Some(Pitched::FamilyTent),
                    r if r < 0.74 => Some(Pitched::Caravan),
                    r if r < 0.85 => Some(Pitched::Camper),
                    _ => None,
                };
                if let Some(what) = what {
                    let turn = facing(along) + if dice(seed, 33) < 0.5 { 0.0 } else { FRAC_PI_2 };
                    out.push((p, turn, what));
                }
            }
            i += PITCH_M;
        }
    }
    out
}

/// The campsites of a route, as the season has them.
pub fn campsites(route: &Route, season: Season) -> FlatMesh {
    let mut m = FlatMesh::new();
    for (n, (p, turn, what)) in pitches(route, season).into_iter().enumerate() {
        let k = n as u32 ^ 0xca39;
        let at = Vec3::new(p.x, route.grid.height(p.x, p.y), p.y);
        match what {
            Pitched::Tent => tent(&mut m, at, turn, 2.1, 1.5, 1.15, k),
            Pitched::FamilyTent => {
                tent(&mut m, at, turn, 4.2, 2.8, 1.9, k);
                car(
                    &mut m,
                    at + Vec3::new(turn.cos(), 0.0, -turn.sin()) * 3.4,
                    turn,
                    k,
                    false,
                );
            }
            Pitched::Caravan => {
                caravan(&mut m, at, turn, k);
                car(
                    &mut m,
                    at + Vec3::new(turn.cos(), 0.0, -turn.sin()) * 3.2,
                    turn,
                    k,
                    false,
                );
            }
            Pitched::Camper => camper(&mut m, at, turn, k),
            Pitched::MobileHome => mobile_home(&mut m, at, turn, k),
        }
    }
    m
}

/// A ridge tent, `long` by `wide` and `high`, its door to the front (-Z).
fn tent(m: &mut FlatMesh, at: Vec3, turn: f32, long: f32, wide: f32, high: f32, k: u32) {
    let color = pick(&TENTS, k, 34);
    let mut p = pen(m, at, turn);
    let (l, w) = (long / 2.0, wide / 2.0);
    let ridge = [Vec3::new(0.0, high, -l), Vec3::new(0.0, high, l)];
    for side in [-1.0f32, 1.0] {
        let (a, b) = (Vec3::new(side * w, 0.02, -l), Vec3::new(side * w, 0.02, l));
        p.sheet(a, b, ridge[1], color);
        p.sheet(a, ridge[1], ridge[0], color);
    }
    let end = brighten(color, 0.8);
    p.sheet(
        Vec3::new(-w, 0.02, -l),
        Vec3::new(w, 0.02, -l),
        ridge[0],
        end,
    );
    p.sheet(Vec3::new(-w, 0.02, l), Vec3::new(w, 0.02, l), ridge[1], end);
    // Its door, open, darker.
    p.sheet(
        Vec3::new(-w * 0.45, 0.02, -l - 0.01),
        Vec3::new(w * 0.45, 0.02, -l - 0.01),
        Vec3::new(0.0, high * 0.75, -l - 0.01),
        rgb(0x22252b),
    );
}

/// A caravan: its body, its band, its windows, its wheels and its bar.
fn caravan(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let (white, band) = (
        rgb(0xf1f0ea),
        pick(&[0x3a6ea5, 0x8c3b3b, 0x6b705c, 0xc98a2e], k, 35),
    );
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 1.45, 0.0), Vec3::new(1.1, 1.05, 2.3), white);
    p.block(Vec3::new(0.0, 0.95, 0.0), Vec3::new(1.11, 0.12, 2.31), band);
    for z in [-1.2f32, 1.0] {
        p.block(
            Vec3::new(1.11, 1.7, z),
            Vec3::new(0.01, 0.28, 0.55),
            rgb(0x3a4652),
        );
        p.block(
            Vec3::new(-1.11, 1.7, z),
            Vec3::new(0.01, 0.28, 0.55),
            rgb(0x3a4652),
        );
    }
    p.block(
        Vec3::new(0.0, 0.3, 0.2),
        Vec3::new(1.15, 0.3, 0.3),
        rgb(0x22252b),
    );
    p.block(
        Vec3::new(0.0, 0.35, -2.9),
        Vec3::new(0.06, 0.06, 0.6),
        rgb(0x3b3f45),
    );
}

/// A camper van: its living box over its cab, its windscreen, its windows.
fn camper(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let (white, band) = (rgb(0xeeede6), pick(&[0x3a6ea5, 0x6b705c, 0x9a3a2a], k, 36));
    let mut p = pen(m, at, turn);
    p.block(Vec3::new(0.0, 1.65, 0.5), Vec3::new(1.15, 1.25, 2.4), white);
    p.block(Vec3::new(0.0, 1.0, -2.4), Vec3::new(1.05, 0.65, 0.6), white);
    p.block(
        Vec3::new(0.0, 2.65, -2.0),
        Vec3::new(1.15, 0.28, 0.5),
        white,
    );
    p.block(
        Vec3::new(0.0, 1.35, -3.01),
        Vec3::new(0.95, 0.32, 0.01),
        rgb(0x3a4652),
    );
    p.block(Vec3::new(0.0, 1.0, 0.5), Vec3::new(1.16, 0.1, 2.41), band);
    p.block(
        Vec3::new(1.16, 1.9, 0.8),
        Vec3::new(0.01, 0.3, 0.6),
        rgb(0x3a4652),
    );
    for z in [-2.2f32, 1.9] {
        p.block(
            Vec3::new(0.0, 0.35, z),
            Vec3::new(1.12, 0.35, 0.35),
            rgb(0x22252b),
        );
    }
}

/// A mobile home: a long box under a low roof, its windows and door, on a
/// deck of wood with its rail, a table and two chairs on it.
fn mobile_home(m: &mut FlatMesh, at: Vec3, turn: f32, k: u32) {
    let (walls, roof) = (pick(&HOMES, k, 37), rgb(0x6b6f74));
    let wood = rgb(0x9a6b45);
    let mut p = pen(m, at, turn);
    p.block(
        Vec3::new(0.0, 0.35, 0.0),
        Vec3::new(1.95, 0.3, 4.1),
        rgb(0x55575b),
    );
    p.block(Vec3::new(0.0, 1.75, 0.0), Vec3::new(1.95, 1.1, 4.1), walls);
    p.block(Vec3::new(0.0, 2.92, 0.0), Vec3::new(2.15, 0.08, 4.3), roof);
    for z in [-2.6f32, 0.0, 2.6] {
        p.block(
            Vec3::new(1.96, 1.85, z),
            Vec3::new(0.01, 0.45, 0.6),
            rgb(0x3a4652),
        );
    }
    // The deck along its side, and its rail.
    p.block(Vec3::new(3.3, 0.5, -1.4), Vec3::new(1.3, 0.05, 2.2), wood);
    for z in [-3.55f32, 0.75] {
        p.block(Vec3::new(3.3, 0.95, z), Vec3::new(1.3, 0.04, 0.03), wood);
    }
    p.block(
        Vec3::new(4.58, 0.95, -1.4),
        Vec3::new(0.03, 0.04, 2.2),
        wood,
    );
    p.block(
        Vec3::new(3.4, 0.9, -1.4),
        Vec3::new(0.4, 0.03, 0.4),
        rgb(0xd8d5cf),
    );
    for z in [-2.1f32, -0.7] {
        p.block(
            Vec3::new(3.4, 0.75, z),
            Vec3::new(0.2, 0.03, 0.2),
            rgb(0x3b3f45),
        );
    }
    p.block(
        Vec3::new(1.96, 1.6, -1.4),
        Vec3::new(0.01, 0.95, 0.45),
        brighten(walls, 0.7),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::village;

    #[test]
    fn a_campsite_has_its_pitches_and_none_out_of_it() {
        // The village's campsite, south of its single lane: pitches inside
        // it, none on a way, a house or the road; in winter only mobile
        // homes.
        let route = village();
        assert_eq!(route.campsites.len(), 1);
        let summer = pitches(&route, Season::Summer);
        assert!(summer.len() >= 12, "{}", summer.len());
        let ring = &route.campsites[0];
        let line = Line::of(&route);
        for (p, _, _) in &summer {
            assert!(inside(ring, *p));
            assert!(line.off(p.x, p.y).is_none_or(|(d, ..)| d > 8.0));
        }
        let kinds: std::collections::HashSet<_> = summer.iter().map(|(_, _, what)| *what).collect();
        assert!(kinds.len() >= 4, "{kinds:?}");
        let winter = pitches(&route, Season::Winter);
        assert!(
            !winter.is_empty()
                && winter
                    .iter()
                    .all(|(_, _, what)| *what == Pitched::MobileHome)
        );
        assert!(campsites(&route, Season::Summer).triangle_count() > 500);
    }
}
