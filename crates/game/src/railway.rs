//! Railways: their ballast on a profile of their own (gentler than a
//! road's), sleepers and rails for each track, the masts and the wires of
//! an electrified line, their bridges, and where one crosses the route's
//! road on the level, the rails across the asphalt and the St Andrew's
//! crosses on each side.

use glam::{Vec2, Vec3};
use rustine_world::{Line, Railway, Route, Ways};

use crate::bridge::side_deck;
use crate::geometry::{FlatMesh, rgb};
use crate::route::{band_by, chance};

/// How far apart a railway's points are drawn, metres.
const PIECE_M: f32 = 4.0;
/// Sleepers are laid where the railway is this close to the road, no
/// further (beyond, the rails alone show).
const SLEEPERS_WITHIN_M: f32 = 250.0;
/// How far apart the masts of an electrified line are, and how high its
/// wire hangs above the rails.
const MASTS_M: f32 = 50.0;
const WIRE_UP_M: f32 = 5.6;

const BALLAST: u32 = 0x8d8579;
const SLEEPER: u32 = 0x9b958b;
const RAIL: u32 = 0x5d5853;
const MAST: u32 = 0x8c8f93;
const WIRE: u32 = 0x3a3a3c;

/// A railway every few metres, at the height of the top of its ballast:
/// on a bridge at its own heights; elsewhere level across, the ground's
/// height smoothed over some fifty metres each way (a railway climbs more
/// gently than a road), never under the ground anywhere across its
/// ballast; and where it crosses the route's road on the level, at the
/// road's height.
pub fn rail_line(route: &Route, rail: &Railway) -> Vec<Vec3> {
    let g = &route.grid;
    let mut flat: Vec<Vec2> = Vec::new();
    let mut own: Vec<Option<f32>> = Vec::new();
    for (k, pair) in rail.points.windows(2).enumerate() {
        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
        let pieces = (a.distance(b) / PIECE_M).ceil().max(1.0) as usize;
        for piece in 0..pieces + usize::from(k + 2 == rail.points.len()) {
            let t = piece as f32 / pieces as f32;
            flat.push(a.lerp(b, t));
            own.push(
                rail.heights
                    .as_ref()
                    .map(|heights| heights[k] + (heights[k + 1] - heights[k]) * t),
            );
        }
    }
    let n = flat.len();
    if own.iter().any(Option::is_some) || n < 2 {
        return flat
            .iter()
            .zip(&own)
            .map(|(p, y)| Vec3::new(p.x, y.unwrap_or_else(|| g.height(p.x, p.y)), p.y))
            .collect();
    }
    let half = rail.half_width();
    let high: Vec<f32> = (0..n)
        .map(|k| {
            let along =
                (flat[(k + 1).min(n - 1)] - flat[k.saturating_sub(1)]).normalize_or(Vec2::X);
            let across = along.perp() * half;
            [-1.0, -0.5, 0.0, 0.5, 1.0]
                .iter()
                .map(|side| {
                    let p = flat[k] + across * *side;
                    g.height(p.x, p.y)
                })
                .fold(f32::MIN, f32::max)
        })
        .collect();
    let smooth = |heights: &[f32]| -> Vec<f32> {
        (0..n)
            .map(|k| {
                let (from, to) = (k.saturating_sub(6), (k + 6).min(n - 1));
                let even = heights[from..=to].iter().sum::<f32>() / (to - from + 1) as f32;
                even.max(high[k])
            })
            .collect()
    };
    let mut heights = smooth(&smooth(&smooth(&high)));
    // On the level with the route's road where it crosses it.
    let line = Line::of(route);
    let crossings = crossings(route, &line, &flat);
    for (k, p) in flat.iter().enumerate() {
        if !crossings.iter().any(|c| c.abs_diff(k) <= 6) {
            continue;
        }
        let Some((d, at, _)) = line.off(p.x, p.y) else {
            continue;
        };
        let (road, edge) = (
            route.line[at][2],
            route.half_width_at(at) + route.shoulder_at(at),
        );
        if route.on_bridge(at) || (road - heights[k]).abs() > 2.0 || d > edge + 12.0 {
            continue;
        }
        let w = (1.0 - (d - edge).max(0.0) / 12.0).clamp(0.0, 1.0);
        let w = w * w * (3.0 - 2.0 * w);
        heights[k] = heights[k] * (1.0 - w) + (road - 0.02) * w;
    }
    flat.iter()
        .zip(heights)
        .map(|(p, y)| Vec3::new(p.x, y, p.y))
        .collect()
}

/// The railways of a route.
pub fn railways(route: &Route) -> FlatMesh {
    let mut m = FlatMesh::new();
    let (line, ways) = (Line::of(route), Ways::of(route));
    let lines: Vec<Vec<Vec3>> = route
        .railways
        .iter()
        .map(|rail| rail_line(route, rail))
        .collect();
    let on_road: Vec<Vec<bool>> = lines
        .iter()
        .map(|points| on_road(route, &line, points))
        .collect();
    for (n, rail) in route.railways.iter().enumerate() {
        if lines[n].len() < 2 {
            continue;
        }
        railway(&mut m, route, &line, rail, &lines[n], &on_road[n]);
    }
    // The masts and the wires of each electrified line, along all its
    // pieces as one.
    let clear = |p: Vec3| {
        let off_the_road = line
            .off(p.x, p.z)
            .is_none_or(|(d, k, _)| d > route.half_width_at(k) + route.shoulder_at(k) + 1.0);
        off_the_road
            && !ways.within(p.x, p.z, |way| {
                (way.heights.is_none()).then_some(way.width / 2.0 + 0.8)
            })
    };
    for pieces in electric_lines(route, &lines) {
        let (first, _) = pieces[0];
        let rail = &route.railways[first];
        let (points, on_road) = joined(&pieces, &lines, &on_road);
        if points.len() < 2 {
            continue;
        }
        let across = across_of(&points);
        masts(
            &mut m,
            &points,
            &across,
            rail.half_width(),
            rail.tracks.clamp(1, 4),
            &on_road,
            first as u32,
            &clear,
        );
    }
    m
}

/// How far apart the ends of two pieces of a line may be, along it and
/// across: the importer cuts a line where it goes onto a bridge, and the
/// bridge's piece reaches a few metres onto the ground on each side.
const JOINED_ALONG_M: f32 = 8.0;
const JOINED_ACROSS_M: f32 = 1.5;

/// An end of a railway: which, and whether it is its last point.
type End = (usize, bool);

/// The electrified lines of a route: its electrified railways joined end
/// to end where one goes on from another with as many tracks (a line is
/// cut where it goes onto a bridge, and wherever the map cuts it), in
/// order, each piece with whether it is walked backwards.
fn electric_lines(route: &Route, lines: &[Vec<Vec3>]) -> Vec<Vec<(usize, bool)>> {
    let usable = |k: usize| route.railways[k].electric && lines[k].len() >= 2;
    let flat = |p: Vec3| Vec2::new(p.x, p.z);
    // An end of a piece (its last point, or its first): where it is, and
    // the level way out of the piece there.
    let end = |k: usize, last: bool| -> (Vec2, Vec2) {
        let p = &lines[k];
        let (inner, outer) = if last {
            (p[p.len() - 2], p[p.len() - 1])
        } else {
            (p[1], p[0])
        };
        (
            flat(outer),
            (flat(outer) - flat(inner)).normalize_or(Vec2::X),
        )
    };
    let ends: Vec<End> = (0..lines.len())
        .filter(|&k| usable(k))
        .flat_map(|k| [(k, false), (k, true)])
        .collect();
    // Two ends that meet: out of one is into the other, the other's end
    // close along the first and very close across it. The closest pairs
    // first, each end in one pair at most.
    let mut pairs: Vec<(f32, End, End)> = Vec::new();
    for (i, &a) in ends.iter().enumerate() {
        for &b in &ends[i + 1..] {
            if a.0 == b.0 || route.railways[a.0].tracks != route.railways[b.0].tracks {
                continue;
            }
            let ((pa, out_a), (pb, out_b)) = (end(a.0, a.1), end(b.0, b.1));
            if out_a.dot(out_b) > -0.8 {
                continue;
            }
            let gap = pb - pa;
            let (along, across) = (gap.dot(out_a), gap.perp_dot(out_a).abs());
            if along.abs() <= JOINED_ALONG_M && across <= JOINED_ACROSS_M {
                pairs.push((across + 0.1 * along.abs(), a, b));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut partner: std::collections::HashMap<End, End> = std::collections::HashMap::new();
    for (_, a, b) in pairs {
        if !partner.contains_key(&a) && !partner.contains_key(&b) {
            partner.insert(a, b);
            partner.insert(b, a);
        }
    }
    // A piece walked forwards comes in at its first point and goes out at
    // its last; backwards, the other way.
    let mut walked = vec![false; lines.len()];
    let mut out = Vec::new();
    for start in (0..lines.len()).filter(|&k| usable(k)) {
        if walked[start] {
            continue;
        }
        // Back to where the line begins (or round a loop to this piece).
        let (mut k, mut backwards) = (start, false);
        while let Some(&(before, its_end)) = partner.get(&(k, backwards)) {
            if before == start || walked[before] {
                break;
            }
            (k, backwards) = (before, !its_end);
        }
        let mut pieces = Vec::new();
        loop {
            walked[k] = true;
            pieces.push((k, backwards));
            match partner.get(&(k, !backwards)) {
                Some(&(next, its_end)) if !walked[next] => (k, backwards) = (next, its_end),
                _ => break,
            }
        }
        out.push(pieces);
    }
    out
}

/// The points of a line's pieces one after the other, and whether each is
/// on the route's road; where a piece begins behind where the one before
/// ended (a bridge's piece reaching onto the ground), its points until it
/// goes on beyond.
fn joined(
    pieces: &[(usize, bool)],
    lines: &[Vec<Vec3>],
    on_road: &[Vec<bool>],
) -> (Vec<Vec3>, Vec<bool>) {
    let mut points: Vec<Vec3> = Vec::new();
    let mut road: Vec<bool> = Vec::new();
    for &(k, backwards) in pieces {
        let mut piece: Vec<(Vec3, bool)> = lines[k]
            .iter()
            .copied()
            .zip(on_road[k].iter().copied())
            .collect();
        if backwards {
            piece.reverse();
        }
        let mut from = 0;
        if let [.., before, last] = points[..] {
            let out = (last - before).with_y(0.0).normalize_or(Vec3::X);
            while from < piece.len() && (piece[from].0 - last).with_y(0.0).dot(out) <= 0.5 {
                from += 1;
            }
        }
        for &(p, on) in &piece[from..] {
            points.push(p);
            road.push(on);
        }
    }
    (points, road)
}

/// The level way across a line at each of its points.
fn across_of(points: &[Vec3]) -> Vec<Vec3> {
    let n = points.len();
    (0..n)
        .map(|k| {
            let along = (points[(k + 1).min(n - 1)] - points[k.saturating_sub(1)])
                .with_y(0.0)
                .normalize_or(Vec3::X);
            Vec3::new(-along.z, 0.0, along.x)
        })
        .collect()
}

/// Which points of a railway are on the route's road, on the level with
/// it, where it crosses it.
fn on_road(route: &Route, line: &Line, points: &[Vec3]) -> Vec<bool> {
    let flat: Vec<Vec2> = points.iter().map(|p| Vec2::new(p.x, p.z)).collect();
    let crossings = crossings(route, line, &flat);
    points
        .iter()
        .enumerate()
        .map(|(k, p)| {
            on_the_road(
                route,
                line,
                *p,
                crossings.iter().any(|c| c.abs_diff(k) <= 3),
            )
        })
        .collect()
}

/// Where a railway crosses the route's road: the points of it after which
/// it is on the other side of the road's middle, close to it.
fn crossings(route: &Route, line: &Line, flat: &[Vec2]) -> Vec<usize> {
    let side = |p: Vec2| {
        line.off(p.x, p.y).and_then(|(d, k, away)| {
            let h = crate::route::heading(route, k);
            let near = d < route.half_width_at(k) + route.shoulder_at(k) + 6.0;
            near.then(|| (h.x * away[1] - h.y * away[0]) > 0.0)
        })
    };
    let sides: Vec<Option<bool>> = flat.iter().map(|p| side(*p)).collect();
    (0..flat.len().saturating_sub(1))
        .filter(|&k| matches!((sides[k], sides[k + 1]), (Some(a), Some(b)) if a != b))
        .collect()
}

/// Where a point of a railway is on the route's road (or its sides), on
/// the level with it, where it crosses it.
fn on_the_road(route: &Route, line: &Line, p: Vec3, near_a_crossing: bool) -> bool {
    near_a_crossing
        && line.off(p.x, p.z).is_some_and(|(d, k, _)| {
            d < route.half_width_at(k) + route.shoulder_at(k)
                && !route.on_bridge(k)
                && (route.line[k][2] - p.y).abs() < 0.5
        })
}

/// A railway's ballast, its banks or its bridge's deck, its sleepers and
/// its rails, and its level crossings (its masts and wires are its line's,
/// `railways`).
fn railway(
    m: &mut FlatMesh,
    route: &Route,
    line: &Line,
    rail: &Railway,
    points: &[Vec3],
    on_road: &[bool],
) {
    let g = &route.grid;
    let n = points.len();
    let half = rail.half_width();
    let across = across_of(points);
    let bridge = rail.heights.is_some();
    let flat: Vec<Vec2> = points.iter().map(|p| Vec2::new(p.x, p.z)).collect();
    let crossing = |k: usize| on_road[k] || on_road[(k + 1).min(n - 1)];
    // The ballast, and its sides sloping down to the ground; on a bridge,
    // the deck under it.
    let ballast = rgb(BALLAST);
    band_by(
        m,
        points,
        false,
        |_| (-half, half),
        [0.0, 0.0],
        |k| (!crossing(k)).then_some(ballast),
    );
    if bridge {
        side_deck(m, route, line, points, half + 0.4, 0.0);
    } else {
        for side in [-1.0f32, 1.0] {
            let lifts = if side > 0.0 {
                [0.0, -0.45]
            } else {
                [-0.45, 0.0]
            };
            band_by(
                m,
                points,
                false,
                |_| {
                    if side > 0.0 {
                        (half, half + 0.9)
                    } else {
                        (-half - 0.9, -half)
                    }
                },
                lifts,
                |k| (!crossing(k)).then(|| crate::route::brighten(ballast, 0.9)),
            );
            // Where it stands above the ground, a bank down to it.
            for k in 0..n - 1 {
                if crossing(k) {
                    continue;
                }
                let edge = |k: usize| points[k] + across[k] * side * (half + 0.9) - Vec3::Y * 0.45;
                let (a, b) = (edge(k), edge(k + 1));
                let above = |p: Vec3| p.y - g.height(p.x, p.z);
                if above(a) < 0.15 && above(b) < 0.15 {
                    continue;
                }
                let foot = |p: Vec3, k: usize| {
                    let at = p + across[k] * side * (above(p).max(0.0) * 1.5 + 0.5);
                    Vec3::new(at.x, g.height(at.x, at.z) - 0.02, at.z)
                };
                m.quad_facing(
                    a,
                    b,
                    foot(b, k + 1),
                    foot(a, k),
                    Vec3::Y,
                    rgb(crate::route::BANK),
                );
            }
        }
    }
    // Each track: its sleepers near the road, its two rails all along (and
    // across the road where it crosses it, flush with the asphalt).
    // Which of its pieces are near the road: every fifth point of the
    // road is near enough to tell.
    let road: Vec<Vec2> = route
        .line
        .iter()
        .step_by(5)
        .map(|p| Vec2::new(p[0], p[1]))
        .collect();
    let near: Vec<bool> = flat
        .iter()
        .map(|p| road.iter().any(|q| q.distance(*p) < SLEEPERS_WITHIN_M))
        .collect();
    let tracks = rail.tracks.clamp(1, 4);
    for track in 0..tracks {
        let middle = (f32::from(track) - f32::from(tracks - 1) / 2.0) * Railway::TRACKS_APART_M;
        sleepers(m, points, &across, middle, on_road, &near);
        // Across the road, the boards of the crossing between and beside
        // the rails, darker than the asphalt.
        let boards = rail.gauge() / 2.0 + 0.45;
        band_by(
            m,
            points,
            false,
            |_| (middle - boards, middle + boards),
            [0.065, 0.065],
            |k| (on_road[k] && on_road[(k + 1).min(n - 1)]).then_some(rgb(0x4f4b47)),
        );
        for side in [-1.0f32, 1.0] {
            let at = middle + side * rail.gauge() / 2.0;
            // On the sleepers; across the road, just above its asphalt.
            for (lift, here) in [(0.2, false), (0.08, true)] {
                band_by(
                    m,
                    points,
                    false,
                    |_| (at - 0.04, at + 0.04),
                    [lift, lift],
                    |k| (crossing(k) == here).then_some(rgb(RAIL)),
                );
            }
        }
    }
    // A level crossing: a St Andrew's cross on each side of the road.
    for k in 1..n {
        if on_road[k] == on_road[k - 1] {
            continue;
        }
        let (outside, inside) = if on_road[k] { (k - 1, k) } else { (k, k - 1) };
        let out = (points[outside] - points[inside])
            .with_y(0.0)
            .normalize_or(Vec3::X);
        let foot = points[outside] + out * 2.0 + across[outside] * (half + 1.2);
        let foot = Vec3::new(foot.x, g.height(foot.x, foot.z), foot.z);
        warning(m, foot, out);
    }
}

/// A sleeper every 0.65 m along a track `middle` metres to the side of the
/// line, where it is near the route's road (`near`), but on the road.
fn sleepers(
    m: &mut FlatMesh,
    points: &[Vec3],
    across: &[Vec3],
    middle: f32,
    on_road: &[bool],
    near: &[bool],
) {
    let sleeper = rgb(SLEEPER);
    let mut walked = 0.0;
    for k in 0..points.len() - 1 {
        let (a, b) = (points[k], points[k + 1]);
        let length = a.distance(b);
        if on_road[k] || on_road[k + 1] || !(near[k] || near[k + 1]) {
            walked += length;
            continue;
        }
        let along = (b - a) / length.max(1e-4);
        let mut s = (0.65 - walked % 0.65) % 0.65;
        while s < length {
            let t = s / length;
            let side = across[k].lerp(across[k + 1], t).normalize_or(Vec3::X);
            let c = a.lerp(b, t) + side * middle + Vec3::Y * 0.1;
            let (w, d) = (side * 1.3, along * 0.13);
            m.quad_facing(c - w - d, c + w - d, c + w + d, c - w + d, Vec3::Y, sleeper);
            s += 0.65;
        }
        walked += length;
    }
}

#[allow(clippy::too_many_arguments)]
/// The masts of an electrified line, every `MASTS_M` on one side of it,
/// each with its arm over the tracks; and the contact wire of each track,
/// from arm to arm, all along the line (over its bridges as on the
/// ground).
fn masts(
    m: &mut FlatMesh,
    points: &[Vec3],
    across: &[Vec3],
    half: f32,
    tracks: u8,
    on_road: &[bool],
    seed: u32,
    clear: &dyn Fn(Vec3) -> bool,
) {
    let side = if chance(seed, 61) < 0.5 { 1.0 } else { -1.0 };
    let every = (MASTS_M / PIECE_M).round() as usize;
    let mut arms: Vec<Vec<Vec3>> = vec![Vec::new(); usize::from(tracks)];
    for k in (0..points.len()).step_by(every.max(1)) {
        if on_road[k] {
            continue;
        }
        let p = points[k];
        let foot = p + across[k] * side * (half + 0.6);
        if !clear(foot) {
            continue;
        }
        let top = foot + Vec3::Y * (WIRE_UP_M + 1.2);
        m.beam(foot - Vec3::Y * 0.5, top, 0.28, rgb(MAST));
        let reach =
            p - across[k] * side * (f32::from(tracks - 1) / 2.0 * Railway::TRACKS_APART_M + 0.8);
        m.beam(
            top - Vec3::Y * 0.4,
            reach.with_y(top.y - 0.4),
            0.12,
            rgb(MAST),
        );
        for (track, arm) in arms.iter_mut().enumerate() {
            let middle = (track as f32 - f32::from(tracks - 1) / 2.0) * Railway::TRACKS_APART_M;
            arm.push(p + across[k] * middle + Vec3::Y * WIRE_UP_M);
        }
    }
    for arm in &arms {
        for pair in arm.windows(2) {
            m.beam(pair[0], pair[1], 0.035, rgb(WIRE));
        }
    }
}

/// A St Andrew's cross on its post at `foot`, facing `out` (the way a car
/// comes to the crossing from).
fn warning(m: &mut FlatMesh, foot: Vec3, out: Vec3) {
    let post = rgb(0x9a9a9a);
    m.beam(foot, foot + Vec3::Y * 2.3, 0.09, post);
    let centre = foot + Vec3::Y * 2.0 + out * 0.06;
    let side = Vec3::new(-out.z, 0.0, out.x);
    for (a, b) in [
        (side + Vec3::Y, -side - Vec3::Y),
        (side - Vec3::Y, -side + Vec3::Y),
    ] {
        let (from, to) = (centre + a * 0.42, centre + b * 0.42);
        m.beam(from, to, 0.16, rgb(0xc8302c));
        m.beam(from + out * 0.03, to + out * 0.03, 0.1, rgb(0xf2f0ea));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::tests::{made_up, village};

    #[test]
    fn railways_have_their_ballast_rails_sleepers_and_wires() {
        let route = village();
        let drawn = railways(&route);
        let faces: Vec<_> = drawn.faces().collect();
        let count = |color: u32| faces.iter().filter(|(_, c)| *c == rgb(color)).count();
        assert!(count(BALLAST) > 100);
        assert!(count(RAIL) > 100);
        // The village's railways are all near the road: sleepers everywhere.
        assert!(count(SLEEPER) > 2 * 1000, "{}", count(SLEEPER));
        // The main line is electrified: masts and wires above it, none over
        // the single track.
        let wires: Vec<Vec3> = faces
            .iter()
            .filter(|(_, c)| *c == rgb(WIRE))
            .flat_map(|(corners, _)| corners.to_vec())
            .collect();
        assert!(!wires.is_empty());
        assert!(
            wires.iter().all(|p| (p.z + 200.0).abs() < 4.0),
            "a wire away from the main line"
        );
        // No railway in a route that has none.
        assert_eq!(railways(&made_up()).triangle_count(), 0);
    }

    #[test]
    fn the_wires_go_on_over_a_bridge() {
        // The village's main line is three pieces along z = -200, the
        // middle one on a bridge from x = -226 to -174: each track's wire
        // runs on from one piece to the next, over the bridge, all along.
        let route = village();
        let drawn = railways(&route);
        let wires: Vec<Vec<Vec3>> = drawn
            .faces()
            .filter(|(_, c)| *c == rgb(WIRE))
            .map(|(corners, _)| corners.to_vec())
            .collect();
        for z in [-202.0f32, -198.0] {
            for x in (-450..=440).step_by(2) {
                let x = x as f32;
                assert!(
                    wires.iter().any(|corners| {
                        let (low, high) = corners
                            .iter()
                            .fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.x), h.max(p.x)));
                        corners.iter().all(|p| (p.z - z).abs() < 0.2) && low <= x && x <= high
                    }),
                    "no wire over the track at z = {z}, x = {x}"
                );
            }
        }
        // The masts stand on one side of the line all along it, as on one
        // line (their arms reach over it).
        let poles: Vec<f32> = drawn
            .faces()
            .filter(|(corners, c)| {
                *c == rgb(MAST)
                    && corners
                        .iter()
                        .all(|p| (4.0..8.0).contains(&(p.z + 200.0).abs()))
            })
            .map(|(corners, _)| corners[0].z + 200.0)
            .collect();
        assert!(!poles.is_empty());
        assert!(
            poles.iter().all(|z| *z > 0.0) || poles.iter().all(|z| *z < 0.0),
            "masts on both sides of the line"
        );
    }

    #[test]
    fn a_railway_crosses_the_road_on_the_level() {
        // The single track crosses the road near x = 322: its line there is
        // the road's height, no ballast lies on the asphalt, the rails cross
        // it, and a St Andrew's cross stands on each side.
        let route = village();
        let branch = route.railways.iter().find(|rail| rail.tracks == 1).unwrap();
        let points = rail_line(&route, branch);
        let line = Line::of(&route);
        let crossing = points
            .iter()
            .min_by(|a, b| {
                let d = |p: &Vec3| line.off(p.x, p.z).map_or(f32::MAX, |(d, ..)| d);
                d(a).total_cmp(&d(b))
            })
            .unwrap();
        let (_, k, _) = line.off(crossing.x, crossing.z).unwrap();
        assert!(
            (crossing.y - route.line[k][2]).abs() < 0.1,
            "{} against {}",
            crossing.y,
            route.line[k][2]
        );
        let drawn = railways(&route);
        let within = |p: &Vec3, r: f32| Vec2::new(p.x - crossing.x, p.z - crossing.z).length() < r;
        assert!(
            !drawn
                .faces()
                .any(|(corners, c)| c == rgb(BALLAST) && corners.iter().all(|p| within(p, 2.5)))
        );
        assert!(
            drawn
                .faces()
                .any(|(corners, c)| c == rgb(RAIL) && corners.iter().all(|p| within(p, 4.5)))
        );
        let crosses = drawn
            .faces()
            .filter(|(corners, c)| {
                *c == rgb(0xc8302c) && corners.iter().all(|p| p.distance(*crossing) < 15.0)
            })
            .count();
        assert!(crosses >= 2 * 2 * 12, "{crosses}");
    }

    #[test]
    fn a_railway_bridge_stands_over_the_ravine() {
        let route = village();
        let bridge = route
            .railways
            .iter()
            .find(|rail| rail.heights.is_some())
            .unwrap();
        let points = rail_line(&route, bridge);
        let middle = points
            .iter()
            .min_by(|a, b| (a.x + 200.0).abs().total_cmp(&(b.x + 200.0).abs()))
            .unwrap();
        assert!(middle.y - route.grid.height(middle.x, middle.z) > 3.0);
    }
}
