//! A canal over a valley, on its own bridge.
//!
//! The data have the towpaths of such a canal as two bridges side by side
//! and say nothing of what goes between them; the relief, which leaves
//! bridges out, has the canal run down one side of the valley and up the
//! other. Reading a route tells it by that: two decks along each other,
//! the canal on their axis beyond both ends, well above the ground
//! between them. The canal is then held at its level up to the valley
//! (its bed raised, its banks an embankment, but by a road, where it is
//! grass), and the two decks and the water between them are one bridge
//! ([`Aqueduct`]), which the game draws.

use crate::near::{Line, Ways};
use crate::{Cover, Grid, Route, Way};

/// A canal's bridge: the water from `from` to `to` (`[x, z]`, and the
/// water's level), its trough so far each side of that line, and beyond
/// it the towpaths, left and right of the way from one to the other.
#[derive(Debug, Clone, PartialEq)]
pub struct Aqueduct {
    pub from: [f32; 2],
    pub to: [f32; 2],
    pub levels: [f32; 2],
    pub trough: f32,
    pub paths: [Path; 2],
}

/// A towpath on a canal's bridge: how wide, and what it is made of (as a
/// way's `surface` and kind say).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Path {
    pub width: f32,
    pub kind: u8,
    pub surface: Option<u8>,
}

impl Aqueduct {
    /// How far its towpaths stand above the water, metres.
    pub const PATHS_UP_M: f32 = 0.6;

    /// How far each side of its line it goes, its towpaths included.
    pub fn half_width(&self) -> f32 {
        self.trough + self.paths[0].width.max(self.paths[1].width)
    }
}

/// How far apart the middles of the two towpaths may be, how long their
/// decks, and how far beyond their ends the canal is looked for, metres.
const APART_M: (f32, f32) = (6.0, 25.0);
const LONG_M: (f32, f32) = (15.0, 150.0);
const BEYOND_M: f32 = 80.0;
/// How far above the ground between its ends the canal is, at least.
const OVER_M: f32 = 3.0;
/// The code of grass (`Cover::from_code`).
const GRASS: u8 = 0;
/// How steep the banks of the canal's embankment are.
const BANK: f32 = 0.7;

/// The line of a canal between two decks: its middle, the way it goes,
/// how far from the middle each deck's end is, and how far each side of
/// it the middles of the decks are.
#[derive(Clone, Copy)]
struct Axis {
    middle: [f32; 2],
    along: [f32; 2],
    ends: [f32; 2],
    half: f32,
}

impl Axis {
    /// The axis of two decks along each other, as canals' towpaths are,
    /// and whether the second is on the right of the first.
    fn of(a: &Way, b: &Way) -> Option<(Self, bool)> {
        let ends = |way: &Way| Some((*way.points.first()?, *way.points.last()?));
        let ((a0, a1), (mut b0, mut b1)) = (ends(a)?, ends(b)?);
        let sub = |p: [f32; 2], q: [f32; 2]| [p[0] - q[0], p[1] - q[1]];
        let dot = |p: [f32; 2], q: [f32; 2]| p[0] * q[0] + p[1] * q[1];
        let (da, mut db) = (sub(a1, a0), sub(b1, b0));
        if dot(da, db) < 0.0 {
            (b0, b1, db) = (b1, b0, [-db[0], -db[1]]);
        }
        let (la, lb) = (da[0].hypot(da[1]), db[0].hypot(db[1]));
        if [la, lb].iter().any(|l| !(LONG_M.0..=LONG_M.1).contains(l))
            || dot(da, db) < 0.97 * la * lb
        {
            return None;
        }
        let along = [da[0] / la + db[0] / lb, da[1] / la + db[1] / lb];
        let l = along[0].hypot(along[1]);
        let along = [along[0] / l, along[1] / l];
        let right = [-along[1], along[0]];
        let corners = [a0, a1, b0, b1];
        let middle = [0, 1].map(|k| corners.iter().map(|p| p[k]).sum::<f32>() / 4.0);
        let s = corners.map(|p| dot(sub(p, middle), along));
        let gap = dot(sub(b0, a0), right) / 2.0 + dot(sub(b1, a1), right) / 2.0;
        let shared = s[1].min(s[3]) - s[0].max(s[2]);
        if !(APART_M.0..=APART_M.1).contains(&gap.abs()) || shared < 0.6 * la.min(lb) {
            return None;
        }
        Some((
            Self {
                middle,
                along,
                ends: [s[0].min(s[2]), s[1].max(s[3])],
                half: gap.abs() / 2.0,
            },
            gap > 0.0,
        ))
    }

    fn at(&self, s: f32) -> [f32; 2] {
        [0, 1].map(|k| self.middle[k] + self.along[k] * s)
    }

    /// How far along it a point is, and how far to its side.
    fn off(&self, p: [f32; 2]) -> (f32, f32) {
        let d = [p[0] - self.middle[0], p[1] - self.middle[1]];
        (
            d[0] * self.along[0] + d[1] * self.along[1],
            (d[1] * self.along[0] - d[0] * self.along[1]).abs(),
        )
    }

    /// The level of the canal beyond each end, where it goes on there,
    /// well above the ground between them.
    fn levels(&self, grid: &Grid) -> Option<[f32; 2]> {
        let level = |end: f32, way: f32| {
            let mut wet: Vec<f32> = (0..=(BEYOND_M / 2.0) as usize)
                .map(|k| self.at(end + way * 2.0 * k as f32))
                .filter(|p| grid.cover_at(p[0], p[1]) == Some(Cover::Water))
                .map(|p| grid.height(p[0], p[1]))
                .collect();
            wet.sort_by(f32::total_cmp);
            // Its first metres run down into the valley: the level is
            // that of most of the rest.
            (wet.len() >= 10).then(|| wet[wet.len() * 3 / 4])
        };
        let levels = [level(self.ends[0], -1.0)?, level(self.ends[1], 1.0)?];
        let ground = (0..=10)
            .map(|k| self.ends[0] + (self.ends[1] - self.ends[0]) * k as f32 / 10.0)
            .map(|s| self.at(s))
            .map(|p| grid.height(p[0], p[1]))
            .fold(f32::MAX, f32::min);
        (levels[0].min(levels[1]) - ground > OVER_M && (levels[0] - levels[1]).abs() < 2.0)
            .then_some(levels)
    }
}

/// Finds the canals on bridges, and makes each one: its two decks are no
/// longer ways of their own, its canal comes to it at its level, and no
/// tree stands in it.
pub(crate) fn aqueducts(route: &mut Route) {
    let decks: Vec<usize> = (0..route.ways.len())
        .filter(|&n| {
            let way = &route.ways[n];
            way.heights.is_some() && matches!(way.kind, Way::ROAD | Way::TRACK | Way::PATH)
        })
        .collect();
    let mut gone: Vec<usize> = Vec::new();
    for (i, &a) in decks.iter().enumerate() {
        for &b in &decks[i + 1..] {
            if gone.contains(&a) || gone.contains(&b) {
                continue;
            }
            let Some((axis, on_the_right)) = Axis::of(&route.ways[a], &route.ways[b]) else {
                continue;
            };
            let Some(levels) = axis.levels(&route.grid) else {
                continue;
            };
            let path = |n: usize| {
                let way = &route.ways[n];
                Path {
                    width: way.width.max(1.5),
                    kind: way.kind,
                    surface: way.surface,
                }
            };
            let paths = if on_the_right {
                [path(a), path(b)]
            } else {
                [path(b), path(a)]
            };
            let trough = axis.half - paths[0].width.max(paths[1].width) / 2.0;
            if trough < 1.5 {
                continue;
            }
            let Some([from, to]) = hold_up(route, &axis, levels) else {
                continue;
            };
            gone.extend([a, b]);
            route.aqueducts.push(Aqueduct {
                from: axis.at(from),
                to: axis.at(to),
                levels,
                trough,
                paths,
            });
            let clear = trough + paths[0].width.max(paths[1].width) + 2.0;
            let stands: Vec<bool> = route
                .trees
                .iter()
                .map(|tree| {
                    let (s, d) = axis.off([tree.0, tree.1]);
                    d > clear || s < from - 6.0 || s > to + 6.0
                })
                .collect();
            let mut keep = stands.iter();
            route.trees.retain(|_| *keep.next().unwrap_or(&true));
            let mut keep = stands.iter();
            route.species.retain(|_| *keep.next().unwrap_or(&true));
        }
    }
    let mut n = 0;
    route.ways.retain(|_| {
        n += 1;
        !gone.contains(&(n - 1))
    });
}

/// Holds the canal up at its level beyond each end of its bridge, on an
/// embankment, and says where along the axis its bridge then starts and
/// ends: a little into the canal.
fn hold_up(route: &mut Route, axis: &Axis, levels: [f32; 2]) -> Option<[f32; 2]> {
    let reach = axis.half + 14.0;
    let g = &route.grid;
    let (mut raised, mut dry): (Vec<(usize, usize, usize)>, Vec<usize>) = Default::default();
    {
        let (line, ways) = (Line::of(route), Ways::of(route));
        let by_a_road = |p: [f32; 2]| {
            let more = g.cell / 2.0 + 6.0;
            line.off(p[0], p[1])
                .is_some_and(|(d, k, _)| d < route.half_width_at(k) + more)
                || ways.within(p[0], p[1], |way| {
                    (matches!(way.kind, Way::ROAD | Way::MOTORWAY) && way.heights.is_none())
                        .then_some(way.width / 2.0 + more)
                })
        };
        let far = axis.ends[1].max(-axis.ends[0]) + BEYOND_M + reach;
        let cells = |middle: f32, corner: f32, count: usize| {
            let at = |v: f32| {
                ((v - corner) / g.cell)
                    .floor()
                    .clamp(0.0, count as f32 - 1.0)
            };
            at(middle - far) as usize..=at(middle + far) as usize
        };
        for j in cells(axis.middle[1], g.z0, g.nz) {
            for i in cells(axis.middle[0], g.x0, g.nx) {
                let p = [
                    g.x0 + (i as f32 + 0.5) * g.cell,
                    g.z0 + (j as f32 + 0.5) * g.cell,
                ];
                let (s, d) = axis.off(p);
                let end = usize::from(s > 0.0);
                let beyond = if end == 0 {
                    axis.ends[0] - s
                } else {
                    s - axis.ends[1]
                };
                if g.cover(i, j).0 != Cover::Water
                    || d > reach
                    || !(-10.0..=BEYOND_M).contains(&beyond)
                {
                    continue;
                }
                let low = (0..4).any(|k| g.node(i + k % 2, j + k / 2) < levels[end] - 0.05);
                if by_a_road(p) {
                    dry.push(j * g.nx + i);
                } else if low {
                    raised.push((i, j, end));
                }
            }
        }
    }
    for cell in dry {
        route.grid.cover[cell] = GRASS;
        route.grid.detail[cell] = 0;
    }
    if !raised.is_empty() {
        let g = &route.grid;
        let (x0, z0, side) = (g.x0, g.z0, g.cell);
        // As high as the canal over its cells, less the further from them.
        let floor = |x: f32, z: f32| {
            raised
                .iter()
                .map(|&(i, j, end)| {
                    let (u, v) = ((x - x0) / side - i as f32, (z - z0) / side - j as f32);
                    let out = |t: f32| (-t).max(t - 1.0).max(0.0) * side;
                    levels[end] - BANK * out(u).hypot(out(v))
                })
                .fold(f32::MIN, f32::max)
        };
        // Not up to the roads: they stay where they are.
        let held: Vec<([f32; 2], [f32; 2], f32)> = {
            let mut held = Vec::new();
            let near = |p: [f32; 2]| {
                let (s, d) = axis.off(p);
                d < 80.0 && s > axis.ends[0] - 140.0 && s < axis.ends[1] + 140.0
            };
            for (k, pair) in route.line.windows(2).enumerate() {
                let (a, b) = ([pair[0][0], pair[0][1]], [pair[1][0], pair[1][1]]);
                if near(a) {
                    held.push((a, b, route.half_width_at(k) + route.shoulder_at(k) + 1.0));
                }
            }
            for way in &route.ways {
                if way.heights.is_none() && matches!(way.kind, Way::ROAD | Way::MOTORWAY) {
                    for pair in way.points.windows(2) {
                        if near(pair[0]) || near(pair[1]) {
                            held.push((pair[0], pair[1], way.width / 2.0 + 1.6));
                        }
                    }
                }
            }
            held
        };
        let floor = |x: f32, z: f32| {
            let beside = held
                .iter()
                .map(|(a, b, half)| crate::to_segment(x, z, *a, *b).0 - half)
                .fold(f32::MAX, f32::min);
            (beside > 0.0).then(|| {
                let up = floor(x, z);
                // Beside one, no higher than its bank goes.
                if beside < 10.0 {
                    let foot = route.grid.height(x, z);
                    up.min(foot + (up - foot).max(0.0) * beside / 10.0)
                } else {
                    up
                }
            })
        };
        let around = side + 25.0;
        let mut area = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for &(i, j, _) in &raised {
            let (x, z) = (x0 + i as f32 * side, z0 + j as f32 * side);
            area = [
                area[0].min(x - around),
                area[1].min(z - around),
                area[2].max(x + side + around),
                area[3].max(z + side + around),
            ];
        }
        let mut grid = route.grid.clone();
        crate::fine::raise(&mut grid, area, &floor);
        route.grid = grid;
    }
    // Where it is at its level, a few metres in.
    let start = |end: usize| {
        let way = if end == 0 { -1.0 } else { 1.0 };
        (0..=(BEYOND_M as usize + 10))
            .map(|k| axis.ends[end] + way * (k as f32 - 10.0))
            .find(|&s| {
                let p = axis.at(s);
                route.grid.cover_at(p[0], p[1]) == Some(Cover::Water)
                    && route.grid.height(p[0], p[1]) > levels[end] - 0.3
            })
            .map(|s| s + way * 3.0)
    };
    Some([start(0)?, start(1)?])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valley 60 m wide and 10 m deep across flat ground, a canal 20 m
    /// wide along z = 200 whose water the relief lets down into it, and a
    /// bridge for each of its towpaths; the route's road at its bottom.
    fn canal() -> Route {
        use base64::Engine;
        let encode = |bytes: Vec<u8>| base64::engine::general_purpose::STANDARD.encode(bytes);
        let valley = |x: f32| (200.0 - x).abs() < 45.0;
        let (n, cell) = (40usize, 10.0f32);
        let mut heights = Vec::new();
        for _ in 0..=n {
            for i in 0..=n {
                let h: f32 = if valley(i as f32 * cell) { 0.0 } else { 10.0 };
                heights.extend(((h * 10.0) as i16).to_le_bytes());
            }
        }
        let mut cover = vec![0u8; n * n];
        for j in 19..21 {
            for i in 0..n {
                if !(17..23).contains(&i) {
                    cover[j * n + i] = 4;
                }
            }
        }
        let json = format!(
            r#"{{"format":1,"name":"Canal","length":400,"climb":0,"closed":false,"base":0,
                "line":[[200,0,0],[200,100,0],[200,200,0],[200,300,0],[200,400,0]],
                "grid":{{"x0":0,"z0":0,"cell":10,"nx":40,"nz":40,"heights":"{}","cover":"{}","detail":"{}"}},
                "buildings":[],"trees":[[200,200,8,0]],
                "roads":[{{"kind":2,"width":3,"points":[[150,188],[250,188]],"heights":[7,8]}},
                         {{"kind":2,"width":3,"points":[[248,212],[152,212]],"heights":[6,9]}}]}}"#,
            encode(heights),
            encode(cover),
            encode(vec![0; n * n]),
        );
        Route::parse(&json).unwrap()
    }

    #[test]
    fn a_canal_between_two_decks_goes_over_the_valley_at_its_level() {
        let route = canal();
        assert_eq!(route.aqueducts.len(), 1);
        let bridge = &route.aqueducts[0];
        // The two decks are its towpaths: ways of their own no longer.
        assert!(route.ways.iter().all(|way| way.heights.is_none()));
        assert!((bridge.trough - 10.5).abs() < 0.1, "{}", bridge.trough);
        // At the canal's level from one side to the other, over the road.
        assert!(bridge.levels.iter().all(|y| (y - 10.0).abs() < 0.1));
        for end in [bridge.from, bridge.to] {
            assert_eq!(route.grid.cover_at(end[0], end[1]), Some(Cover::Water));
            assert!(route.grid.height(end[0], end[1]) > 9.6, "{end:?}");
        }
        assert!((bridge.from[0] - 200.0).abs() > 20.0 && (bridge.to[0] - 200.0).abs() > 20.0);
        // The road's ground stays where it is, and no tree stands in it.
        assert!(route.grid.height(200.0, 200.0).abs() < 0.1);
        assert!(route.trees.is_empty());
    }

    #[test]
    fn two_bridges_over_a_river_are_two_bridges() {
        // The same, with no water beyond their ends: a road's two ways.
        let mut route = canal();
        let bridge = route.aqueducts.remove(0);
        let deck = |z: f32| Way {
            kind: Way::ROAD,
            width: 4.0,
            points: vec![[150.0, z], [250.0, z]],
            heights: Some(vec![10.0, 10.0]),
            lanes: None,
            oneway: 0,
            street: false,
            foot: false,
            surface: None,
            parking: false,
            speed: None,
        };
        route.ways = vec![deck(188.0), deck(212.0)];
        route.grid.cover.fill(GRASS);
        aqueducts(&mut route);
        assert!(route.aqueducts.is_empty() && route.ways.len() == 2);
        assert!(bridge.half_width() > bridge.trough);
    }
}
