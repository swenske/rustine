//! Where the other ways of a route meet its road.
//!
//! A file gives the ways as lines and says nothing of how they join the
//! road: one ends on its middle, another a few metres short of it (cut by
//! an import where it stopped running along the road), a third crosses
//! it. Reading a route works out each place where a way opens onto the
//! road, its mouth: the shoulder stops there and the way is joined to
//! the asphalt, nobody parks nor strolls across it, and cars turn inside
//! it.
//!
//! Files made before the importer did it itself are put right on the
//! way: a stretch of the road's own that was written as another road is
//! dropped, and a side road that stops short is carried on to the road.
//! So are the ways that meet at a corner of the route a few metres off
//! its line (which cuts the corner the data turn sharply): they all
//! start there, and nothing joins them to the road.

use crate::near::{Line, Near};
use crate::{Route, Way};

/// Where a way opens onto the road.
#[derive(Debug, Clone, PartialEq)]
pub struct Mouth {
    /// Which of the route's ways.
    pub way: usize,
    /// The point of the road's line it is at, and the side of the road
    /// it is on: 1 to the right of the way the road goes, -1 to the left.
    pub index: usize,
    pub side: f32,
    /// Where the middle of the way crosses the edge of the road.
    pub at: [f32; 2],
    /// The way it goes from there, away from the road: a unit vector.
    pub away: [f32; 2],
    /// Where its own band ends, on its middle: beyond the shoulder. The
    /// ground between there and the road is the mouth's.
    pub throat: [f32; 2],
    /// Half its width.
    pub half: f32,
    /// The points of the road's line the mouth opens between, first and
    /// last: the shoulder and the edge line stop over that stretch.
    pub points: (usize, usize),
    /// The mouth on the other side of the road, when the way crosses it.
    pub across: Option<usize>,
}

/// How far from the middle of the road a way is still the road itself,
/// as the importer has it: where a way runs closer than this all along,
/// it is a stretch of the route's road.
const UNDER_M: f32 = 6.5;
/// A side way that ends within this of the road, heading for it, was
/// meant to reach it.
const SHORT_M: f32 = 12.0;
/// No mouth opens more of the road's edge than this, metres.
const WIDEST_M: f32 = 24.0;
/// A side way that ends within this of the road's middle, heading for it
/// but not straight at it, joins it the shortest way.
const NEAR_M: f32 = 8.0;

/// The ways that can open onto the road: roads, tracks and paths that lie
/// on the ground. A bridge passes over, a stream under.
fn joins(way: &Way) -> bool {
    matches!(way.kind, Way::ROAD | Way::TRACK | Way::PATH)
        && way.heights.is_none()
        && way.points.len() >= 2
}

/// How far the mouth of a way flares on each side of it, along the road.
fn flare(way: &Way) -> f32 {
    match way.kind {
        Way::ROAD => 2.0,
        Way::TRACK => 0.6,
        _ => 0.3,
    }
}

fn length(v: [f32; 2]) -> f32 {
    (v[0] * v[0] + v[1] * v[1]).sqrt()
}

fn unit(v: [f32; 2]) -> Option<[f32; 2]> {
    let l = length(v);
    (l > 1e-4).then(|| [v[0] / l, v[1] / l])
}

/// Puts right what older files say of the ways near the road.
pub(crate) fn tidy(route: &mut Route) {
    let line = Line::of(route);
    let off = |p: [f32; 2]| line.off(p[0], p[1]);
    // The ends of every way, to tell an end that joins another way from
    // one that stops in the middle of nowhere: which way, whether it is
    // its last point, and where.
    let mut ends: Near<(usize, bool, [f32; 2])> = Near::new();
    for (n, way) in route.ways.iter().enumerate() {
        for (last, end) in [(false, way.points.first()), (true, way.points.last())] {
            if let Some(end) = end {
                ends.add(end[0], end[1], (n, last, *end));
            }
        }
    }
    let mut kept = Vec::with_capacity(route.ways.len());
    for (n, way) in route.ways.iter().enumerate() {
        let mut way = way.clone();
        if !joins(&way) {
            kept.push(way);
            continue;
        }
        // A stretch of the route's own road: it is drawn already.
        let all_under = densely(&way.points, 4.0)
            .iter()
            .all(|p| off(*p).is_some_and(|(d, ..)| d < UNDER_M));
        if all_under {
            continue;
        }
        for last in [false, true] {
            let count = way.points.len();
            let (end, before) = if last {
                (way.points[count - 1], way.points[count - 2])
            } else {
                (way.points[0], way.points[1])
            };
            let Some((d, k, away)) = off(end) else {
                continue;
            };
            // A way that ends under a bridge does not climb onto it.
            if route.on_bridge(k) {
                continue;
            }
            let edge = route.half_width_at(k);
            let Some(ahead) = unit([end[0] - before[0], end[1] - before[1]]) else {
                continue;
            };
            // Short of the road, heading for it, and joined to nothing;
            // or ending on its shoulder or its pavement, whatever it is
            // joined to (where two streets meet the route's, the data's
            // crossing is a step off the middle of its road, as the route
            // has it).
            let heading_in = -(ahead[0] * away[0] + ahead[1] * away[1]);
            let others: Vec<(usize, bool)> = ends
                .around(end[0], end[1])
                .filter(|(other, _, at)| {
                    *other != n && length([at[0] - end[0], at[1] - end[1]]) < 3.0
                })
                .map(|(other, last, _)| (other, last))
                .collect();
            let joined = !others.is_empty();
            let on_the_side = d <= edge + route.shoulder_at(k) + 0.5;
            // A corner of the route: every way that ends here goes away
            // from the road, and none of them reaches it.
            let corner = joined
                && d < NEAR_M
                && goes(route, &line, &way.points, last, d) == Goes::Away
                && others.iter().all(|(other, last)| {
                    goes(route, &line, &route.ways[*other].points, *last, d) == Goes::Away
                });
            let shortest = on_the_side || corner;
            if d <= edge || d >= SHORT_M || (!shortest && (heading_in < 0.25 || joined)) {
                continue;
            }
            // Straight on, until it is well on the asphalt; else, near
            // enough, the shortest way to the middle of the road.
            let mut more = Vec::new();
            let mut reached = false;
            for step in 1..=if shortest { 0 } else { 15 } {
                let p = [
                    end[0] + ahead[0] * 2.0 * step as f32,
                    end[1] + ahead[1] * 2.0 * step as f32,
                ];
                more.push(p);
                if off(p).is_some_and(|(d, k, _)| d < route.half_width_at(k) - 0.5) {
                    reached = true;
                    break;
                }
            }
            if !reached {
                if d >= NEAR_M {
                    continue;
                }
                more = vec![[end[0] - away[0] * d, end[1] - away[1] * d]];
            }
            if last {
                way.points.extend(more);
            } else {
                more.reverse();
                more.extend(std::mem::take(&mut way.points));
                way.points = more;
            }
        }
        kept.push(way);
    }
    drop(line);
    route.ways = kept;
}

/// How a way goes on from one of its ends, `d` metres from the middle of
/// the road, over its next twenty metres.
#[derive(Debug, PartialEq)]
enum Goes {
    /// Further from the road, and never nearer.
    Away,
    /// Onto the road.
    Onto,
    /// Neither: beside it, or back towards it.
    Along,
}

fn goes(route: &Route, line: &Line, points: &[[f32; 2]], from_last: bool, d: f32) -> Goes {
    let mut points = points.to_vec();
    if from_last {
        points.reverse();
    }
    let (mut nearest, mut reached) = (f32::MAX, d);
    for p in densely(&points, 2.0).iter().skip(1).take(10) {
        let Some((off, k, _)) = line.off(p[0], p[1]) else {
            // Far from any road.
            reached = f32::MAX;
            break;
        };
        if off < route.half_width_at(k) {
            return Goes::Onto;
        }
        nearest = nearest.min(off);
        reached = off;
    }
    if nearest >= d - 1.0 && reached >= d + 3.0 {
        Goes::Away
    } else {
        Goes::Along
    }
}

/// The points of a line and as many between them as it takes for none to
/// be further than `step` from the next.
fn densely(points: &[[f32; 2]], step: f32) -> Vec<[f32; 2]> {
    let mut dense = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let pieces = (length([b[0] - a[0], b[1] - a[1]]) / step).ceil().max(1.0) as usize;
        for piece in 0..pieces {
            let t = piece as f32 / pieces as f32;
            dense.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    dense.extend(points.last());
    dense
}

/// The mouths of a route's ways.
pub(crate) fn mouths(route: &Route) -> Vec<Mouth> {
    let line = Line::of(route);
    let last = route.line.len() - 1;
    let step = route.step();
    // The way the road goes at one of its points.
    let heading = |k: usize| {
        let (a, b) = (
            route.line[k.saturating_sub(1)],
            route.line[(k + 1).min(last)],
        );
        unit([b[0] - a[0], b[1] - a[1]]).unwrap_or([1.0, 0.0])
    };
    // How far inside the edge of the road a point is: negative outside,
    // and well outside far from any road.
    let inside = |p: [f32; 2]| {
        line.off(p[0], p[1])
            .map_or(-1e3, |(d, k, _)| route.half_width_at(k) - d)
    };
    let mut found: Vec<Mouth> = Vec::new();
    for (n, way) in route.ways.iter().enumerate() {
        if !joins(way) {
            continue;
        }
        let dense = densely(&way.points, 2.0);
        let within: Vec<bool> = dense.iter().map(|p| inside(*p) > 0.0).collect();
        // Each stretch of the way that is on the road: it comes onto it
        // (unless it starts there) and leaves it (unless it ends there).
        let mut i = 0;
        while i < dense.len() {
            if !within[i] {
                i += 1;
                continue;
            }
            let mut j = i;
            while j + 1 < dense.len() && within[j + 1] {
                j += 1;
            }
            let mut pair = Vec::new();
            if i > 0 {
                pair.extend(mouth(
                    route,
                    &line,
                    &heading,
                    &inside,
                    n,
                    dense[i],
                    dense[i - 1],
                ));
            }
            if j + 1 < dense.len() {
                pair.extend(mouth(
                    route,
                    &line,
                    &heading,
                    &inside,
                    n,
                    dense[j],
                    dense[j + 1],
                ));
            }
            match pair.len() {
                // On and off on the same side: it only brushes the road.
                2 if pair[0].side == pair[1].side => {}
                2 => {
                    let first = found.len();
                    pair[0].across = Some(first + 1);
                    pair[1].across = Some(first);
                    found.extend(pair);
                }
                _ => found.extend(pair),
            }
            i = j + 1;
        }
    }
    // The stretch of edge each opens, in points of the line.
    for mouth in &mut found {
        let way = &route.ways[mouth.way];
        let along = heading(mouth.index);
        let sine = (mouth.away[0] * along[1] - mouth.away[1] * along[0])
            .abs()
            .max(0.3);
        let reach = (mouth.half / sine + flare(way)).min(WIDEST_M / 2.0);
        // Where along the line the middle of the way comes in.
        let at = route.line[mouth.index];
        let offset = (mouth.at[0] - at[0]) * along[0] + (mouth.at[1] - at[1]) * along[1];
        let middle = mouth.index as f32 * step + offset;
        let from = ((middle - reach) / step).floor().max(0.0) as usize;
        let to = (((middle + reach) / step).ceil() as usize).min(last);
        mouth.points = (from.min(mouth.index), to.max(mouth.index));
        // Its own band stops beyond the shoulder, a step further for a
        // road, whose mouth is made of the road's asphalt.
        let beyond = route.shoulder_at(mouth.index) + if way.kind == Way::ROAD { 0.6 } else { 0.0 };
        let out = (beyond / sine).min(8.0);
        mouth.throat = [
            mouth.at[0] + mouth.away[0] * out,
            mouth.at[1] + mouth.away[1] * out,
        ];
    }
    found
}

/// The mouth of way `n` between a point of it that is on the road and the
/// next one that is not, if the road is on the ground there.
fn mouth(
    route: &Route,
    line: &Line,
    heading: &dyn Fn(usize) -> [f32; 2],
    inside: &dyn Fn([f32; 2]) -> f32,
    n: usize,
    on: [f32; 2],
    off: [f32; 2],
) -> Option<Mouth> {
    // The edge of the road is between the two: halve the way to it.
    let (mut a, mut b) = (on, off);
    for _ in 0..12 {
        let middle = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        if inside(middle) > 0.0 {
            a = middle;
        } else {
            b = middle;
        }
    }
    let at = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let (_, index, from_road) = line.off(at[0], at[1])?;
    let away = unit([off[0] - on[0], off[1] - on[1]])?;
    // A road on a bridge or in a cutting meets nothing there.
    let road = route.line[index];
    if route.on_bridge(index) || (road[2] - route.grid.height(at[0], at[1])).abs() > 1.5 {
        return None;
    }
    let along = heading(index);
    let side = if from_road[0] * -along[1] + from_road[1] * along[0] >= 0.0 {
        1.0
    } else {
        -1.0
    };
    Some(Mouth {
        way: n,
        index,
        side,
        at,
        away,
        throat: at,
        half: route.ways[n].width / 2.0,
        points: (index, index),
        across: None,
    })
}
