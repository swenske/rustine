//! The Col du Lurenberg: a climb of Listenbourg, the country on no map
//! the velodrome is in, made by the game rather than from a track and
//! public data. A road that only climbs, at a steady 5 % but for the
//! village at its foot, up a mountainside in long traverses and wide
//! hairpins: a place to hold an effort, for a test of one's FTP (the
//! game's `ftp_test.rs`) or as a climb like any other. Meadows and a lake
//! at its foot, a forest of conifers, then scrub and rock under the pass,
//! a refuge at the top, a kilometre marker every kilometre. The same file
//! every time: [`VERSION`] says when what is made changes.

use std::collections::HashMap;

use base64::Engine;
use serde_json::{Value, json};

use crate::{Building, LISTENBOURG, Tree};

pub const NAME: &str = "Col du Lurenberg";
/// The village at its foot.
pub const VILLAGE: &str = "Lurenbach";
/// Changes whenever what is made changes: a game then writes it again.
pub const VERSION: u32 = 1;
/// The climb's slope, and that of the village at its foot, as long as it
/// is.
pub const GRADE: f32 = 0.05;
pub const VILLAGE_GRADE: f32 = 0.015;
pub const VILLAGE_M: f32 = 400.0;
/// About how long it is, metres: the road stops at the first point past.
pub const LENGTH_M: f32 = 25_000.0;
/// How high its foot is, metres above the sea.
pub const FOOT_M: f32 = 380.0;

/// The distance between the points of the line, metres.
pub(crate) const STEP: f32 = 4.0;
/// How steep the mountainside is: the road crosses it at an angle to climb
/// at its grade, `asin(GRADE / SLOPE)` from level (the ground itself is
/// made to the road's heights).
const SLOPE: f32 = 0.25;
const HAIRPIN_R: f32 = 14.0;
/// How long each traverse is, in turn, metres.
const TRAVERSES: [f32; 12] = [
    1500.0, 1800.0, 1300.0, 1700.0, 1600.0, 1400.0, 1900.0, 1500.0, 1700.0, 1300.0, 1600.0, 1800.0,
];
/// How far a traverse swings from its line, radians, and over what.
const SWING: f32 = 0.2;
const SWING_M: f32 = 520.0;
pub(crate) const CELL: f32 = 10.0;
/// How far the terrain goes beyond the road.
const MARGIN: f32 = 700.0;
/// How far around the road its own ground is (level across: a cell of
/// the grid touching the road has all its corners on it), how far the
/// ground comes back to the mountainside's, and how far the trees, kept
/// off its edges.
pub(crate) const BENCH_M: f32 = 16.0;
pub(crate) const NEAR_M: f32 = 150.0;
pub(crate) const TREES_M: f32 = 70.0;
pub(crate) const TREES_OFF_M: f32 = 9.0;
/// Where it is said to be: north-east of the velodrome, out in the
/// Atlantic.
const ORIGIN: (f64, f64) = (40.97, -11.52);
pub(crate) const METRES_A_DEGREE: f64 = 111_320.0;

/// A number between 0 and 1 from three integers: the same every time.
pub(crate) fn dice(a: i32, b: i32, c: u32) -> f32 {
    let mut h = (a as u32).wrapping_mul(0x9e37_79b1)
        ^ (b as u32).wrapping_mul(0x85eb_ca6b)
        ^ c.wrapping_mul(0xc2b2_ae35)
        ^ 0x4c75_7265;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

/// Smooth noise from -1 to 1, over `wave` metres.
pub(crate) fn noise(x: f32, z: f32, wave: f32, seed: u32) -> f32 {
    let (fx, fz) = (x / wave, z / wave);
    let (i, j) = (fx.floor() as i32, fz.floor() as i32);
    let (tx, tz) = (fx - fx.floor(), fz - fz.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (ex, ez) = (ease(tx), ease(tz));
    let at = |di: i32, dj: i32| dice(i + di, j + dj, seed) * 2.0 - 1.0;
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * ex;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * ex;
    top + (bottom - top) * ez
}

pub(crate) fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The road: a point every [`STEP`] metres along it, `[x, z, y]`.
fn road() -> Vec<[f32; 3]> {
    // Its heading at each step, from east towards north, and its slope.
    let mut steps: Vec<(f32, f32)> = Vec::new();
    let level = (GRADE / SLOPE).asin();
    let village = (VILLAGE_M / STEP) as usize;
    steps.extend((0..village).map(|_| (0.0, VILLAGE_GRADE)));
    let mut heading = 0.0f32;
    let turn_to = |steps: &mut Vec<(f32, f32)>, heading: &mut f32, to: f32| {
        let count = ((to - *heading).abs() * HAIRPIN_R / STEP).ceil().max(1.0) as usize;
        let by = (to - *heading) / count as f32;
        for _ in 0..count {
            *heading += by;
            steps.push((*heading, GRADE));
        }
    };
    turn_to(&mut steps, &mut heading, level);
    let mut k = 0;
    while (steps.len() as f32) * STEP < LENGTH_M {
        let east = k % 2 == 0;
        let length = TRAVERSES[k % TRAVERSES.len()];
        let wave = SWING_M + 60.0 * (k % 3) as f32;
        let across = |u: f32| level + SWING * (std::f32::consts::TAU * u / wave).sin();
        let count = (length / STEP) as usize;
        for n in 0..count {
            let swing = across(n as f32 * STEP);
            heading = if east {
                swing
            } else {
                std::f32::consts::PI - swing
            };
            steps.push((heading, GRADE));
            if (steps.len() as f32) * STEP >= LENGTH_M {
                break;
            }
        }
        if (steps.len() as f32) * STEP >= LENGTH_M {
            break;
        }
        // A hairpin, through north, onto the next traverse.
        let next = if east {
            std::f32::consts::PI - level
        } else {
            level
        };
        turn_to(&mut steps, &mut heading, next);
        k += 1;
    }
    let mut line = Vec::with_capacity(steps.len() + 1);
    let (mut x, mut z, mut y) = (0.0f32, 0.0f32, 0.0f32);
    line.push([x, z, y]);
    for (heading, grade) in steps {
        // North is -z.
        x += STEP * heading.cos();
        z -= STEP * heading.sin();
        y += STEP * grade;
        line.push([x, z, y]);
    }
    line
}

/// The points of the road, by squares of the ground, to find the nearest.
pub(crate) struct Nearest<'a> {
    line: &'a [[f32; 3]],
    squares: HashMap<(i32, i32), Vec<usize>>,
}

const SQUARE: f32 = 40.0;

impl<'a> Nearest<'a> {
    pub(crate) fn new(line: &'a [[f32; 3]]) -> Self {
        let mut squares: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (k, p) in line.iter().enumerate() {
            let key = (
                (p[0] / SQUARE).floor() as i32,
                (p[1] / SQUARE).floor() as i32,
            );
            squares.entry(key).or_default().push(k);
        }
        Self { line, squares }
    }

    /// The nearest point of the road within `within` metres, and how far.
    pub(crate) fn of(&self, x: f32, z: f32, within: f32) -> Option<(usize, f32)> {
        let reach = (within / SQUARE).ceil() as i32;
        let (i, j) = ((x / SQUARE).floor() as i32, (z / SQUARE).floor() as i32);
        let mut best: Option<(usize, f32)> = None;
        for di in -reach..=reach {
            for dj in -reach..=reach {
                for &k in self.squares.get(&(i + di, j + dj)).into_iter().flatten() {
                    let p = self.line[k];
                    let d = ((p[0] - x).powi(2) + (p[1] - z).powi(2)).sqrt();
                    if d <= within && best.is_none_or(|(_, b)| d < b) {
                        best = Some((k, d));
                    }
                }
            }
        }
        best
    }
}

/// The lake at the foot: its middle and half its sizes.
const LAKE: ([f32; 2], [f32; 2]) = ([260.0, 230.0], [170.0, 70.0]);

fn in_lake(x: f32, z: f32) -> bool {
    let ([cx, cz], [rx, rz]) = LAKE;
    ((x - cx) / rx).powi(2) + ((z - cz) / rz).powi(2) <= 1.0
}

/// What the mountainside is, without the road: the valley's floor at the
/// foot, the slope up to the pass (higher to either side of it), and down
/// beyond. The road only ever goes north, or across: the ground at a
/// latitude is as high as the road where it got there, and the road lies
/// on it.
struct Side {
    /// How far north each point of the road is, and how high.
    climb: Vec<(f32, f32)>,
    /// How far north the pass is, and where east.
    pass_north: f32,
    pass_x: f32,
}

impl Side {
    /// How high the road was where it got this far north.
    fn road_at(&self, north: f32) -> f32 {
        let after = self.climb.partition_point(|(n, _)| *n <= north);
        match (
            after.checked_sub(1).map(|k| self.climb[k]),
            self.climb.get(after).copied(),
        ) {
            (Some((n0, y0)), Some((n1, y1))) if n1 > n0 => {
                y0 + (y1 - y0) * (north - n0) / (n1 - n0)
            }
            (Some((_, y)), _) | (None, Some((_, y))) => y,
            (None, None) => 0.0,
        }
    }

    fn height(&self, x: f32, z: f32) -> f32 {
        let north = -z;
        let up = self.road_at(north.min(self.pass_north));
        let beyond = 0.6 * SLOPE * (north - self.pass_north).max(0.0);
        // The pass is a saddle: the ground rises to either side of it.
        let near_top = smoothstep(self.pass_north - 1500.0, self.pass_north, north);
        let saddle = near_top * 0.18 * (x - self.pass_x).abs();
        let rough = 30.0 * noise(x, z, 800.0, 1)
            + 12.0 * noise(x, z, 300.0, 2)
            + 4.0 * noise(x, z, 110.0, 3);
        // The valley's floor, level but for a little.
        let floor = -2.0 + 1.5 * noise(x, z, 200.0, 4);
        (up - beyond + saddle + rough * smoothstep(0.0, 300.0, north)).max(floor)
    }
}

/// How far under the road its bench is.
pub(crate) const UNDER_M: f32 = 0.12;

/// Nowhere does the ground stand above the road nor its shoulders, as the
/// game draws the ground between the grid's nodes: where it would, the
/// four nodes of that cell come down, to the decimetre, until none does
/// (as the importer has it).
pub(crate) fn carve(
    heights: &mut [f32],
    line: &[[f32; 3]],
    (x0, z0, nx, nz): (f32, f32, usize, usize),
) {
    let node = |h: &[f32], i: usize, j: usize| h[j * (nx + 1) + i];
    // The game's triangles: split from the north-west to the south-east.
    let ground = |h: &[f32], x: f32, z: f32| -> (f32, usize, usize) {
        let fx = ((x - x0) / CELL).clamp(0.0, nx as f32 - 1e-3);
        let fz = ((z - z0) / CELL).clamp(0.0, nz as f32 - 1e-3);
        let (i, j) = (fx as usize, fz as usize);
        let (tx, tz) = (fx - i as f32, fz - j as f32);
        let (nw, ne) = (node(h, i, j), node(h, i + 1, j));
        let (sw, se) = (node(h, i, j + 1), node(h, i + 1, j + 1));
        let height = if tx >= tz {
            nw + (ne - nw) * tx + (se - ne) * tz
        } else {
            nw + (sw - nw) * tz + (se - sw) * tx
        };
        (height, i, j)
    };
    let edge = crate::ROAD_HALF_WIDTH + crate::SHOULDER_M;
    for _ in 0..8 {
        let mut again = false;
        for k in 0..line.len() {
            let (a, b) = (line[k.saturating_sub(1)], line[(k + 1).min(line.len() - 1)]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let run = (dx * dx + dz * dz).sqrt().max(1e-3);
            let p = line[k];
            for off in [
                -edge,
                -crate::ROAD_HALF_WIDTH,
                0.0,
                crate::ROAD_HALF_WIDTH,
                edge,
            ] {
                let (x, z) = (p[0] - dz / run * off, p[1] + dx / run * off);
                let (h, i, j) = ground(heights, x, z);
                let over = h - (p[2] - 0.1);
                if over > 1e-4 {
                    let drop = (over * 10.0).ceil() / 10.0;
                    for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        heights[(j + dj) * (nx + 1) + i + di] -= drop;
                    }
                    again = true;
                }
            }
        }
        if !again {
            break;
        }
    }
}

/// The route as a file the game reads.
pub fn col_du_lurenberg() -> String {
    let line = road();
    let near = Nearest::new(&line);
    let last = *line.last().expect("a road");
    let mut climb: Vec<(f32, f32)> = line.iter().map(|p| (-p[1], p[2])).collect();
    // North only ever grows along the road; where it stands still, the
    // first point of it.
    climb.dedup_by(|b, a| b.0 <= a.0);
    let side = Side {
        climb,
        pass_north: -last[1],
        pass_x: last[0],
    };
    let (mut low_x, mut high_x, mut low_z, mut high_z) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    for p in &line {
        low_x = low_x.min(p[0]);
        high_x = high_x.max(p[0]);
        low_z = low_z.min(p[1]);
        high_z = high_z.max(p[1]);
    }
    let x0 = ((low_x - MARGIN) / CELL).floor() * CELL;
    let z0 = ((low_z - MARGIN) / CELL).floor() * CELL;
    let nx = ((high_x + MARGIN - x0) / CELL).ceil() as usize;
    let nz = ((high_z + MARGIN - z0) / CELL).ceil() as usize;
    // The nearest point of the road to each node, within NEAR_M: each
    // point of the road marks the nodes round it.
    let mut nearest: Vec<Option<(usize, f32)>> = vec![None; (nx + 1) * (nz + 1)];
    let reach = (NEAR_M / CELL).ceil() as isize;
    for (k, p) in line.iter().enumerate() {
        let (ci, cj) = (
            ((p[0] - x0) / CELL).round() as isize,
            ((p[1] - z0) / CELL).round() as isize,
        );
        for j in (cj - reach).max(0)..=(cj + reach).min(nz as isize) {
            for i in (ci - reach).max(0)..=(ci + reach).min(nx as isize) {
                let (x, z) = (x0 + i as f32 * CELL, z0 + j as f32 * CELL);
                let d = ((p[0] - x).powi(2) + (p[1] - z).powi(2)).sqrt();
                let slot = &mut nearest[j as usize * (nx + 1) + i as usize];
                if d <= NEAR_M && slot.is_none_or(|(_, b)| d < b) {
                    *slot = Some((k, d));
                }
            }
        }
    }
    // The ground: the mountainside, brought to the road near it, level
    // across it and a little under it (as the importer has it); the lake
    // level, below the lowest of its banks. To the decimetre.
    let mut node_h = Vec::with_capacity((nx + 1) * (nz + 1));
    for j in 0..=nz {
        for i in 0..=nx {
            let (x, z) = (x0 + i as f32 * CELL, z0 + j as f32 * CELL);
            let h = if in_lake(x, z) {
                -4.0
            } else {
                let side_h = side.height(x, z);
                match nearest[j * (nx + 1) + i] {
                    Some((k, d)) => {
                        let w = 1.0 - smoothstep(BENCH_M, NEAR_M, d);
                        side_h + (line[k][2] - UNDER_M - side_h) * w
                    }
                    None => side_h,
                }
            };
            node_h.push((h * 10.0).round() / 10.0);
        }
    }
    carve(&mut node_h, &line, (x0, z0, nx, nz));
    let mut heights = Vec::with_capacity(node_h.len() * 2);
    for h in &node_h {
        heights.extend_from_slice(&((h * 10.0).round() as i16).to_le_bytes());
    }
    let top = line.last().map_or(0.0, |p| p[2]);
    let mut cover = Vec::with_capacity(nx * nz);
    let mut detail = Vec::with_capacity(nx * nz);
    let mut trees: Vec<Value> = Vec::new();
    let village_end = line[(VILLAGE_M / STEP) as usize];
    for j in 0..nz {
        for i in 0..nx {
            let (x, z) = (x0 + (i as f32 + 0.5) * CELL, z0 + (j as f32 + 0.5) * CELL);
            let h = node_h[j * (nx + 1) + i];
            let wild = noise(x, z, 260.0, 5);
            let from_village = ((x - village_end[0] / 2.0).powi(2) + z.powi(2)).sqrt();
            // Water where the four corners are the lake's: level.
            let lake = [(0, 0), (1, 0), (0, 1), (1, 1)]
                .iter()
                .all(|(di, dj)| in_lake(x0 + (i + di) as f32 * CELL, z0 + (j + dj) as f32 * CELL));
            let treeline = 0.7 * top + 60.0 * noise(x, z, 500.0, 6);
            let (code, tint) = if lake {
                (4u8, 0u8)
            } else if from_village < 260.0 {
                // Gardens round the houses, meadows round the village.
                (if from_village < 90.0 { 5 } else { 2 }, 0)
            } else if h < 25.0 {
                (
                    if wild > 0.3 { 1 } else { 2 },
                    (dice(i as i32, j as i32, 7) * 4.0) as u8,
                )
            } else if h < treeline {
                // Conifers, but for clearings.
                if wild > 0.55 { (2, 0) } else { (3, 2) }
            } else if h < treeline + 0.18 * top {
                if wild > 0.1 { (10, 0) } else { (2, 0) }
            } else if wild > -0.2 {
                (13, 0)
            } else {
                (2, 0)
            };
            cover.push(code);
            let shade = (dice(i as i32, j as i32, 8) * 15.0) as u8;
            detail.push(tint | (shade << 4));
            // The forest's trees near the road.
            let close = nearest[j * (nx + 1) + i].is_some_and(|(_, d)| d < TREES_M + CELL);
            if code == 3 && close {
                for n in 0..2u32 {
                    if n == 1 && dice(i as i32, j as i32, 9) < 0.5 {
                        continue;
                    }
                    let tx = x + (dice(i as i32, j as i32, 10 + n) - 0.5) * CELL * 0.9;
                    let tz = z + (dice(i as i32, j as i32, 20 + n) - 0.5) * CELL * 0.9;
                    let Some((_, d)) = near.of(tx, tz, TREES_M) else {
                        continue;
                    };
                    if d < TREES_OFF_M {
                        continue;
                    }
                    let tall = 12.0 + 13.0 * dice(i as i32, j as i32, 30 + n);
                    // Some broadleaves low down.
                    let kind = if h < 200.0 && dice(i as i32, j as i32, 40 + n) < 0.4 {
                        Tree::BROADLEAF
                    } else {
                        Tree::CONIFER
                    };
                    let round = |v: f32| (v * 10.0).round() / 10.0;
                    trees.push(json!([round(tx), round(tz), round(tall), kind]));
                }
            }
        }
    }
    let engine = base64::engine::general_purpose::STANDARD;
    // What stands by the road, `left` of it (negative: right), at `s`.
    let beside = |s: f32, left: f32| -> ([f32; 2], [f32; 2]) {
        let k = ((s / STEP) as usize).min(line.len() - 2);
        let (a, b) = (line[k], line[k + 1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let run = (dx * dx + dz * dz).sqrt().max(1e-3);
        let forward = [dx / run, dz / run];
        // Left of a rider going along +x (east) is north, -z.
        let normal = [forward[1], -forward[0]];
        ([a[0] + normal[0] * left, a[1] + normal[1] * left], forward)
    };
    let round2 = |p: [f32; 2]| [(p[0] * 10.0).round() / 10.0, (p[1] * 10.0).round() / 10.0];
    // A rectangle `long` by `wide` round a middle, along `forward`.
    let rectangle = |middle: [f32; 2], forward: [f32; 2], long: f32, wide: f32| {
        let side = [forward[1], -forward[0]];
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(a, b): (f32, f32)| {
                round2([
                    middle[0] + forward[0] * long / 2.0 * a + side[0] * wide / 2.0 * b,
                    middle[1] + forward[1] * long / 2.0 * a + side[1] * wide / 2.0 * b,
                ])
            })
            .to_vec()
    };
    let mut buildings: Vec<Value> = Vec::new();
    for (n, s) in [70.0, 115.0, 160.0, 210.0, 255.0, 300.0, 345.0]
        .iter()
        .enumerate()
    {
        let left = if n % 2 == 0 { 13.0 } else { -13.0 };
        let (middle, forward) = beside(*s, left);
        buildings.push(json!([
            Building::HOUSE,
            6.0 + (n % 3) as f32,
            rectangle(middle, forward, 11.0, 8.0)
        ]));
    }
    let (chapel, forward) = beside(190.0, 30.0);
    buildings.push(json!([
        Building::CHAPEL,
        7.0,
        rectangle(chapel, forward, 14.0, 8.0)
    ]));
    let length = (line.len() - 1) as f32 * STEP;
    let (refuge, forward) = beside(length - 30.0, 17.0);
    buildings.push(json!([
        Building::HOUSE,
        5.0,
        rectangle(refuge, forward, 14.0, 9.0)
    ]));
    let (front, _) = beside(length - 30.0, 11.5);
    let altitude = (FOOT_M + top).round() as u32;
    let mut pois: Vec<Value> = vec![
        json!({ "kind": "cafe", "x": round2(front)[0], "z": round2(front)[1], "name": "Refuge du Lurenberg" }),
        json!({ "kind": "col", "x": round2(beside(length - 8.0, -6.0).0)[0], "z": round2(beside(length - 8.0, -6.0).0)[1], "name": NAME, "number": altitude }),
        json!({ "kind": "bench", "x": round2(beside(length - 60.0, -9.0).0)[0], "z": round2(beside(length - 60.0, -9.0).0)[1] }),
        json!({ "kind": "water", "x": round2(beside(140.0, -8.0).0)[0], "z": round2(beside(140.0, -8.0).0)[1] }),
    ];
    let mut km = 1;
    while (km as f32) * 1000.0 < length - 50.0 {
        let (at, _) = beside(km as f32 * 1000.0, -5.5);
        pois.push(json!({ "kind": "marker", "x": round2(at)[0], "z": round2(at)[1], "name": "L 7", "number": km }));
        km += 1;
    }
    let geo: Vec<[f64; 2]> = line
        .iter()
        .map(|p| {
            let (north, east) = (-f64::from(p[1]), f64::from(p[0]));
            let lat = ORIGIN.0 + north / METRES_A_DEGREE;
            let lon = ORIGIN.1 + east / (METRES_A_DEGREE * ORIGIN.0.to_radians().cos());
            [(lat * 1e6).round() / 1e6, (lon * 1e6).round() / 1e6]
        })
        .collect();
    let rounded: Vec<[f32; 3]> = line
        .iter()
        .map(|p| p.map(|v| (v * 100.0).round() / 100.0))
        .collect();
    let (cross, _) = beside(length - 10.0, 40.0);
    json!({
        "format": crate::FORMAT,
        "name": NAME,
        "country": LISTENBOURG,
        "closed": false,
        "length": length,
        "climb": (top * 10.0).round() / 10.0,
        "base": FOOT_M,
        "line": rounded,
        "geo": geo,
        "widths": [[0, 5.5]],
        "grid": {
            "x0": x0,
            "z0": z0,
            "cell": CELL,
            "nx": nx,
            "nz": nz,
            "heights": engine.encode(&heights),
            "cover": engine.encode(&cover),
            "detail": engine.encode(&detail),
        },
        "buildings": buildings,
        "trees": trees,
        "landmarks": [
            { "kind": "steeple", "x": round2(chapel)[0], "z": round2(chapel)[1], "height": 18.0 },
            { "kind": "cross", "x": round2(cross)[0], "z": round2(cross)[1], "height": 4.0 },
        ],
        "signs": [{ "at": 30.0, "name": VILLAGE }],
        "pois": pois,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Route;

    #[test]
    fn a_steady_climb_that_never_goes_down() {
        let made = col_du_lurenberg();
        let route = Route::parse(&made).unwrap();
        assert_eq!(route.name, NAME);
        assert_eq!(route.country.as_deref(), Some(LISTENBOURG));
        assert!(!route.closed);
        assert!((LENGTH_M..LENGTH_M + 10.0).contains(&route.length));
        // The village climbs gently, then the climb at its grade all the
        // way, hairpins too.
        let mut s = 20.0;
        while s < f64::from(route.length) - 20.0 {
            let grade = route.along(s).grade;
            if s > f64::from(VILLAGE_M) + 40.0 {
                assert!((grade - GRADE).abs() < 0.003, "{grade} at {s} m");
            } else if s < f64::from(VILLAGE_M) - 40.0 {
                assert!((grade - VILLAGE_GRADE).abs() < 0.003, "{grade} at {s} m");
            }
            assert!(grade >= 0.0, "down at {s} m");
            s += 25.0;
        }
        // Some 1 230 m up: the pass above 1 600 m.
        let top = FOOT_M + route.climb;
        assert!((1550.0..1700.0).contains(&top), "{top}");
        // A kilometre marker each kilometre, the pass's sign, the refuge.
        let markers = route.pois.iter().filter(|p| p.number.is_some()).count();
        assert_eq!(markers, 24 + 1);
        assert!(!route.trees.is_empty() && route.buildings.len() == 9);
        // Nowhere does the ground stand above the road.
        for (k, p) in route.line.iter().enumerate().step_by(3) {
            let ground = route.grid.height(p[0], p[1]);
            assert!(ground <= p[2] - 0.05, "{ground} over {} at point {k}", p[2]);
        }
        // The same every time.
        assert_eq!(col_du_lurenberg(), made);
    }

    /// The col's file, to the byte, as it has been since `VERSION` 1:
    /// what else is made of its pieces (`corridor.rs`) leaves it be.
    #[test]
    fn the_col_is_made_as_it_always_was() {
        let made = col_du_lurenberg();
        let fnv = made.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
        assert_eq!((made.len(), fnv), (3_422_032, 12_609_535_677_384_839_815));
    }
}
