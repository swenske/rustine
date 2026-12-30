//! The ground near the road, finer than the grid (the file's `grid.fine`):
//! the cells of the grid within some fifty metres of the road, each cut
//! into squares of 2.5 m (within some twenty-five) or of 5 m, at the
//! heights the LiDAR's ground has there (where there is none, as in
//! Spain, in squares of 5 m at the relief's). A cell that is not cut is the
//! grid's, and the nodes on its sides are the grid's in the cells beside
//! it too (as are the middles of a side shared by a cell cut in squares
//! of 2.5 m and one cut in squares of 5 m): the ground has no cracks.
//!
//! In the file, the cells cut (their numbers, `j * nx + i`, as u32), how
//! many squares each is cut in each way (u8), and for each node of each,
//! row by row from its north-west one, how far it is from the grid's
//! ground there (i16, centimetres). A file without it is drawn as it
//! always was, and a game that does not know it reads the grid alone.
//!
//! Reading a route puts right what is under the road and its strips
//! ([`carve`]): no ground stands there above the road. So it does where
//! a road opens onto the route from higher ground ([`ramps`]): it comes
//! down to the route over its last metres, in a cutting.

use crate::near::Line;
use crate::{Grid, Mouth, Route, Surface, Way};

/// No fine ground in a cell.
const NONE: u32 = u32::MAX;

/// The fine ground of a grid's cells, read and ready.
#[derive(Debug, Clone, Default)]
pub struct Fine {
    /// For each cell of the grid, where its nodes start in `heights`, or
    /// `NONE`.
    at: Vec<u32>,
    /// For each cell cut, in how many squares each way.
    steps: Vec<u8>,
    /// Where each cut cell's nodes are in `heights`, by the order of the
    /// file.
    heights: Vec<f32>,
    /// For each cell, its order in the file (to its `steps`).
    slot: Vec<u32>,
}

#[derive(Debug, serde::Deserialize)]
pub(crate) struct FineFile {
    cells: String,
    steps: String,
    offsets: String,
}

impl Fine {
    /// Reads what the file says of the grid `grid` (its heights read,
    /// its fine ground not yet).
    pub(crate) fn read(file: &FineFile, grid: &Grid) -> Result<Self, String> {
        let bad = || "the fine ground does not have the size it says".to_string();
        let cells: Vec<u32> = crate::bytes("fine cells", &file.cells)?
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes(*b))
            .collect();
        let steps = crate::bytes("fine steps", &file.steps)?;
        let offsets: Vec<f32> = crate::bytes("fine offsets", &file.offsets)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 100.0)
            .collect();
        if cells.len() != steps.len() || steps.iter().any(|s| !(1..=8).contains(s)) {
            return Err(bad());
        }
        let count = grid.nx * grid.nz;
        let mut fine = Self {
            at: vec![NONE; count],
            steps,
            heights: Vec::with_capacity(offsets.len()),
            slot: vec![NONE; count],
        };
        let mut next = 0usize;
        for (n, &cell) in cells.iter().enumerate() {
            let cell = cell as usize;
            if cell >= count || fine.at[cell] != NONE {
                return Err(bad());
            }
            let (i, j) = (cell % grid.nx, cell / grid.nx);
            let s = usize::from(fine.steps[n]);
            let nodes = (s + 1) * (s + 1);
            let offsets = offsets.get(next..next + nodes).ok_or_else(bad)?;
            fine.at[cell] = fine.heights.len() as u32;
            fine.slot[cell] = n as u32;
            for b in 0..=s {
                for a in 0..=s {
                    let (x, z) = position(grid, i, j, s, a, b);
                    fine.heights
                        .push(grid.coarse(x, z) + offsets[b * (s + 1) + a]);
                }
            }
            next += nodes;
        }
        if next != offsets.len() {
            return Err(bad());
        }
        fine.seal(grid);
        Ok(fine)
    }

    /// Puts the nodes of a side shared with a coarser cell on that cell's
    /// side, where the file's centimetres left them a hair off it: on the
    /// grid's where the cell beside is not cut, between the ends of the
    /// coarser cell's squares otherwise.
    fn seal(&mut self, grid: &Grid) {
        for cell in 0..self.at.len() {
            let n = self.slot[cell];
            if n == NONE {
                continue;
            }
            let (i, j) = (cell % grid.nx, cell / grid.nx);
            let s = usize::from(self.steps[n as usize]);
            // Each side: the cell across it, and the nodes along it.
            for (side, (di, dj)) in [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().enumerate() {
                let node = |t: usize| along(side, s, t);
                let (ci, cj) = (i as isize + di, j as isize + dj);
                let theirs = if ci < 0 || cj < 0 {
                    0
                } else {
                    self.steps(grid, ci as usize, cj as usize)
                };
                if theirs >= s {
                    continue;
                }
                let base = self.at[cell] as usize;
                let index = |t: usize| {
                    let (a, b) = node(t);
                    base + b * (s + 1) + a
                };
                if theirs == 0 || s % theirs != 0 {
                    for t in 0..=s {
                        let (a, b) = node(t);
                        let (x, z) = position(grid, i, j, s, a, b);
                        self.heights[index(t)] = grid.coarse(x, z);
                    }
                    continue;
                }
                let every = s / theirs;
                for t in (0..=s).filter(|t| t % every != 0) {
                    let (from, to) = (t / every * every, (t / every + 1) * every);
                    let w = (t - from) as f32 / every as f32;
                    self.heights[index(t)] =
                        self.heights[index(from)] * (1.0 - w) + self.heights[index(to)] * w;
                }
            }
        }
    }

    /// In how many squares each way cell `(i, j)` is cut; 0 if it is not.
    pub fn steps(&self, grid: &Grid, i: usize, j: usize) -> usize {
        if i >= grid.nx || j >= grid.nz {
            return 0;
        }
        match self.slot[j * grid.nx + i] {
            NONE => 0,
            n => usize::from(self.steps[n as usize]),
        }
    }

    /// The height of node `(a, b)` of cell `(i, j)` (cut in `s` squares).
    fn node(&self, grid: &Grid, i: usize, j: usize, s: usize, a: usize, b: usize) -> f32 {
        self.heights[self.at[j * grid.nx + i] as usize + b * (s + 1) + a]
    }
}

/// Node `t` of side `side` (north, east, south, west) of a cell cut in `s`
/// squares.
fn along(side: usize, s: usize, t: usize) -> (usize, usize) {
    match side {
        0 => (t, 0),
        1 => (s, t),
        2 => (t, s),
        _ => (0, t),
    }
}

/// Where node `(a, b)` of cell `(i, j)`, cut in `s` squares, is.
fn position(grid: &Grid, i: usize, j: usize, s: usize, a: usize, b: usize) -> (f32, f32) {
    let side = grid.cell / s as f32;
    (
        grid.x0 + i as f32 * grid.cell + a as f32 * side,
        grid.z0 + j as f32 * grid.cell + b as f32 * side,
    )
}

impl Grid {
    /// In how many squares each way cell `(i, j)` is cut near the road; 0
    /// where it is the grid's.
    pub fn steps(&self, i: usize, j: usize) -> usize {
        self.fine.as_ref().map_or(0, |fine| fine.steps(self, i, j))
    }

    /// The height of node `(a, b)` of cell `(i, j)` cut in `steps(i, j)`
    /// squares, counted from its north-west corner.
    pub fn fine_node(&self, i: usize, j: usize, a: usize, b: usize) -> f32 {
        match &self.fine {
            Some(fine) if fine.steps(self, i, j) > 0 => {
                let s = fine.steps(self, i, j);
                fine.node(self, i, j, s, a.min(s), b.min(s))
            }
            _ => {
                let s = self.steps(i, j).max(1);
                let (x, z) = position(self, i, j, s, a, b);
                self.coarse(x, z)
            }
        }
    }

    /// Where node `(a, b)` of cell `(i, j)` is, cut in `steps(i, j)`.
    pub fn fine_position(&self, i: usize, j: usize, a: usize, b: usize) -> (f32, f32) {
        position(self, i, j, self.steps(i, j).max(1), a, b)
    }

    /// The height of the ground in a cut cell, on the two triangles each
    /// of its squares is drawn with, split as the grid's cells are.
    pub(crate) fn fine_height(&self, i: usize, j: usize, tx: f32, tz: f32) -> Option<f32> {
        let fine = self.fine.as_ref()?;
        let s = fine.steps(self, i, j);
        if s == 0 {
            return None;
        }
        let (u, v) = (tx * s as f32, tz * s as f32);
        let (a, b) = ((u as usize).min(s - 1), (v as usize).min(s - 1));
        let (tu, tv) = (u - a as f32, v - b as f32);
        let node = |a, b| fine.node(self, i, j, s, a, b);
        let (nw, ne, sw, se) = (
            node(a, b),
            node(a + 1, b),
            node(a, b + 1),
            node(a + 1, b + 1),
        );
        Some(if tu >= tv {
            nw + (ne - nw) * tu + (se - ne) * tv
        } else {
            nw + (sw - nw) * tv + (se - sw) * tu
        })
    }
}

/// Whether node `(a, b)` of cell `(i, j)`, cut in `s` squares, is the same
/// node in every cell it is in: no cell beside it is the grid's, nor cut
/// otherwise. A node that is not stays as the file has it.
fn free(grid: &Grid, fine: &Fine, i: usize, j: usize, s: usize, a: usize, b: usize) -> bool {
    let range = |n: usize, at: usize| -> Vec<isize> {
        if at == 0 {
            vec![n as isize - 1, n as isize]
        } else if at == s {
            vec![n as isize, n as isize + 1]
        } else {
            vec![n as isize]
        }
    };
    range(i, a).into_iter().all(|ci| {
        range(j, b)
            .into_iter()
            .all(|cj| ci >= 0 && cj >= 0 && fine.steps(grid, ci as usize, cj as usize) == s)
    })
}

/// In how few squares the cells node `(a, b)` of cell `(i, j)` is in are
/// cut (`s` in this one); None where one of them is the grid's.
fn fewest(
    grid: &Grid,
    fine: &Fine,
    i: usize,
    j: usize,
    s: usize,
    a: usize,
    b: usize,
) -> Option<usize> {
    let range = |n: usize, at: usize| {
        let n = n as isize;
        if at == 0 {
            n - 1..=n
        } else if at == s {
            n..=n + 1
        } else {
            n..=n
        }
    };
    range(i, a)
        .flat_map(|ci| range(j, b).map(move |cj| (ci, cj)))
        .map(|(ci, cj)| {
            if ci < 0 || cj < 0 {
                0
            } else {
                fine.steps(grid, ci as usize, cj as usize)
            }
        })
        .min()
        .filter(|least| *least > 0)
}

/// The height of the road's surface at the foot of `(x, z)` on the line,
/// near point `k`.
fn road_at(route: &Route, k: usize, x: f32, z: f32) -> f32 {
    let line = &route.line;
    let last = line.len() - 1;
    let mut best = (f32::MAX, line[k][2]);
    let pairs = [
        (k.checked_sub(1).or(route.closed.then_some(last)), Some(k)),
        (
            Some(k),
            if k < last {
                Some(k + 1)
            } else {
                route.closed.then_some(0)
            },
        ),
    ];
    for (a, b) in pairs {
        let (Some(a), Some(b)) = (a, b) else {
            continue;
        };
        let (p, q) = (line[a], line[b]);
        let (dx, dz) = (q[0] - p[0], q[1] - p[1]);
        let t =
            (((x - p[0]) * dx + (z - p[1]) * dz) / (dx * dx + dz * dz).max(1e-9)).clamp(0.0, 1.0);
        let d = (x - p[0] - dx * t).hypot(z - p[1] - dz * t);
        if d < best.0 {
            best = (d, p[2] + (q[2] - p[2]) * t);
        }
    }
    best.1
}

/// How far from the middle of the road at point `k` all that lies beside
/// it reaches: its edge and shoulder, where people walk, and where cars
/// park if any may there (`parks`).
pub fn taken(route: &Route, k: usize, parks: bool) -> f32 {
    let beside = route.beside(k);
    let park = beside.park.filter(|_| parks).map_or(0.0, |park| park.1);
    (beside.edge + route.shoulder_at(k))
        .max(beside.pass)
        .max(beside.walk.1)
        .max(park)
}

/// Where cars may be parked beside the road: in front of a house within
/// 30 m of it (as the game parks them), a few points either way. Out in
/// the country, a bank may rise from the verge.
fn parking(route: &Route, line: &Line) -> Vec<bool> {
    let mut parks = vec![false; route.line.len()];
    for building in route
        .buildings
        .iter()
        .filter(|b| b.0 == crate::Building::HOUSE)
    {
        let ring = &building.2;
        if ring.is_empty() {
            continue;
        }
        let (x, z) = ring
            .iter()
            .fold((0.0, 0.0), |(x, z), p| (x + p[0], z + p[1]));
        let n = ring.len() as f32;
        if let Some((d, k, _)) = line.off(x / n, z / n)
            && d <= 30.0
        {
            for at in k.saturating_sub(3)..=(k + 3).min(parks.len() - 1) {
                parks[at] = true;
            }
        }
    }
    parks
}

/// How far under the road its ground stays.
pub const UNDER_ROAD_M: f32 = 0.12;

/// Puts the fine ground under the road and all beside it under the road,
/// as the grid's is: what the game draws there stands on it. Under a
/// bridge, the ground stays as it is but where it would rise through its
/// deck, at its ends.
pub(crate) fn carve(route: &mut Route) {
    let Some(mut fine) = route.grid.fine.take() else {
        return;
    };
    {
        let grid = &route.grid;
        let line = Line::of(route);
        let parks = parking(route, &line);
        let taken = |k: usize| taken(route, k, parks[k]);
        let half = grid.cell * std::f32::consts::FRAC_1_SQRT_2;
        for cell in 0..fine.at.len() {
            let n = fine.slot[cell];
            if n == NONE {
                continue;
            }
            let (i, j) = (cell % grid.nx, cell / grid.nx);
            let s = usize::from(fine.steps[n as usize]);
            let middle = (
                grid.x0 + (i as f32 + 0.5) * grid.cell,
                grid.z0 + (j as f32 + 0.5) * grid.cell,
            );
            // Quickly: a cell far from the road keeps its ground.
            match line.off(middle.0, middle.1) {
                Some((d, k, _)) if d <= taken(k) + half + 4.0 => {}
                _ => continue,
            }
            for b in 0..=s {
                for a in 0..=s {
                    if !free(grid, &fine, i, j, s, a, b) {
                        continue;
                    }
                    let (x, z) = position(grid, i, j, s, a, b);
                    let Some((d, k, _)) = line.off(x, z) else {
                        continue;
                    };
                    // Under a bridge, only what stands above its deck (its
                    // banks, where it meets them): the water under it stays.
                    if d > taken(k) + 0.3 {
                        continue;
                    }
                    let top = road_at(route, k, x, z) - UNDER_ROAD_M;
                    let at = fine.at[cell] as usize + b * (s + 1) + a;
                    fine.heights[at] = fine.heights[at].min(top);
                }
            }
        }
        seal_the_band(route, grid, &line, &parks, &mut fine);
    }
    route.grid.fine = Some(fine);
}

/// Over how far a way comes to the height of the road it opens onto,
/// from two metres beyond where its middle meets the road's edge.
pub const MEETS_M: f32 = 25.0;

/// How much of its own height a way keeps `d` metres from where its
/// middle meets the road's edge, the rest the road's: none for two
/// metres, all from `MEETS_M` further on, smoothly between.
pub fn meeting(d: f32) -> f32 {
    let off = ((d - 2.0).max(0.0) / MEETS_M).min(1.0);
    off * off * (3.0 - 2.0 * off)
}

/// How far beyond its asphalt a way's cutting is level: a pavement or a
/// verge.
const CUT_BESIDE_M: f32 = 1.5;
/// How deep a way's cutting goes under the ground, at most.
const CUT_DEEPEST_M: f32 = 4.0;

/// A road that opens onto the route from higher ground, on its last
/// metres: the line of its middle from where it meets the road's edge,
/// a point a metre, how high the ground may stand under it at each, and
/// how much lower that is than the ground was.
struct Ramp {
    line: Vec<[f32; 2]>,
    tops: Vec<f32>,
    cuts: Vec<f32>,
    half: f32,
}

impl Ramp {
    /// The ramp of a way's mouth, where the ground at its band stands
    /// above the height it comes down to the road by (the game's profile
    /// of it): none where the way comes up to the road, nor for a way
    /// laid on the ground (a track, a path) or with its own heights.
    fn of(route: &Route, mouth: &Mouth) -> Option<Self> {
        let way = &route.ways[mouth.way];
        let profiled = matches!(way.kind, Way::ROAD | Way::MOTORWAY)
            && way.surface() == Surface::Paved
            && way.heights.is_none();
        if !profiled {
            return None;
        }
        let g = &route.grid;
        let (at, away) = (mouth.at, mouth.away);
        let outward = |p: [f32; 2]| (p[0] - at[0]) * away[0] + (p[1] - at[1]) * away[1];
        // Its middle from the road's edge outwards, out to where it keeps
        // all its own height.
        let dense = crate::junction::densely(&way.points, 1.0);
        let nearest = (0..dense.len()).min_by(|&a, &b| {
            let d = |k: usize| (dense[k][0] - at[0]).hypot(dense[k][1] - at[1]);
            d(a).total_cmp(&d(b))
        })?;
        let forward = dense
            .get(nearest + 1)
            .is_some_and(|p| outward(*p) > outward(dense[nearest]));
        let order: Box<dyn Iterator<Item = usize>> = if forward {
            Box::new(nearest..dense.len())
        } else {
            Box::new((0..=nearest).rev())
        };
        let mut line = vec![at];
        for k in order {
            let p = dense[k];
            if outward(p) <= 0.0 || (p[0] - at[0]).hypot(p[1] - at[1]) < 0.5 {
                continue;
            }
            line.push(p);
            if (p[0] - at[0]).hypot(p[1] - at[1]) > MEETS_M + 2.0 {
                break;
            }
        }
        if line.len() < 3 {
            return None;
        }
        let road = route.line[mouth.index][2];
        let half = way.width / 2.0;
        let (mut tops, mut cuts) = (Vec::new(), Vec::new());
        for (n, p) in line.iter().enumerate() {
            let (a, b) = (line[n.saturating_sub(1)], line[(n + 1).min(line.len() - 1)]);
            let runs = [b[0] - a[0], b[1] - a[1]];
            let length = runs[0].hypot(runs[1]).max(1e-4);
            let across = [-runs[1] / length * half, runs[0] / length * half];
            let ground = [-1.0f32, -0.5, 0.0, 0.5, 1.0]
                .iter()
                .map(|t| g.height(p[0] + across[0] * t, p[1] + across[1] * t))
                .fold(f32::MIN, f32::max);
            let keep = meeting((p[0] - at[0]).hypot(p[1] - at[1]));
            let ramp = road + (ground - road) * keep;
            let top = (ramp - UNDER_ROAD_M * (4.0 * (1.0 - keep)).min(1.0))
                .max(g.height(p[0], p[1]) - CUT_DEEPEST_M);
            tops.push(top);
            cuts.push((ground - top).max(0.0));
        }
        cuts.iter().any(|c| *c > 0.05).then_some(Self {
            line,
            tops,
            cuts,
            half,
        })
    }

    /// How high the ground at `(x, z)` may stand, where it was `was` high,
    /// on squares of `side` metres: under the way, the ramp's; beside it,
    /// as it was but as deep as the cutting there, no lower than the ramp
    /// out to a square beyond its pavements (the ground between two
    /// nodes rises across a square: not over them), its banks rising a
    /// metre a metre beyond. None where it is not the ramp's.
    fn top(&self, x: f32, z: f32, was: f32, side: f32) -> Option<f32> {
        let mut best: Option<(f32, usize, f32)> = None;
        for (n, pair) in self.line.windows(2).enumerate() {
            let (dx, dz) = (pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]);
            let t = ((x - pair[0][0]) * dx + (z - pair[0][1]) * dz) / (dx * dx + dz * dz).max(1e-9);
            // Not on the road's side of where it begins, nor beyond its end.
            let last = n + 2 == self.line.len();
            if (n == 0 && t < 0.0) || (last && t > 1.0) {
                continue;
            }
            let t = t.clamp(0.0, 1.0);
            let d = (x - pair[0][0] - dx * t).hypot(z - pair[0][1] - dz * t);
            if best.is_none_or(|(best, _, _)| d < best) {
                best = Some((d, n, t));
            }
        }
        let (d, n, t) = best?;
        let top = self.tops[n] + (self.tops[n + 1] - self.tops[n]) * t;
        let cut = self.cuts[n] + (self.cuts[n + 1] - self.cuts[n]) * t;
        let beside = self.half + CUT_BESIDE_M + side;
        if d <= self.half {
            Some(top)
        } else if d <= beside + cut {
            let bank = top + (d - beside).max(0.0);
            Some(bank.max(was - cut))
        } else {
            None
        }
    }

    /// How far from its start its cutting may reach.
    fn reach(&self) -> f32 {
        let start = self.line[0];
        let far = self
            .line
            .iter()
            .map(|p| (p[0] - start[0]).hypot(p[1] - start[1]))
            .fold(0.0, f32::max);
        far + self.half + CUT_BESIDE_M + CUT_DEEPEST_M
    }
}

/// Where a road opens onto the route from higher ground, its last metres
/// come down to the road, smoothly: the fine ground under it is lowered
/// to the height the game's profile of it comes down by (`MEETS_M`,
/// `meeting`), and beside it as deep, its banks rising beyond its
/// pavements. The ground never stood under a way, which rested on the
/// highest of it: such a road stayed up and fell at its last metres, the
/// ground through its asphalt, its kerbs standing up as walls.
pub(crate) fn ramps(route: &mut Route) {
    let ramps: Vec<Ramp> = route
        .mouths
        .iter()
        .filter_map(|mouth| Ramp::of(route, mouth))
        .collect();
    if ramps.is_empty() {
        return;
    }
    let Some(mut fine) = route.grid.fine.take() else {
        return;
    };
    let grid = &route.grid;
    let was = fine.heights.clone();
    let mut heights = fine.heights.clone();
    for ramp in &ramps {
        let (start, reach) = (ramp.line[0], ramp.reach() + grid.cell);
        let (i0, i1) = (
            ((start[0] - reach - grid.x0) / grid.cell).floor().max(0.0) as usize,
            (((start[0] + reach - grid.x0) / grid.cell).ceil().max(0.0) as usize).min(grid.nx),
        );
        let (j0, j1) = (
            ((start[1] - reach - grid.z0) / grid.cell).floor().max(0.0) as usize,
            (((start[1] + reach - grid.z0) / grid.cell).ceil().max(0.0) as usize).min(grid.nz),
        );
        for j in j0..j1 {
            for i in i0..i1 {
                let cell = j * grid.nx + i;
                let n = fine.slot[cell];
                if n == NONE {
                    continue;
                }
                let s = usize::from(fine.steps[n as usize]);
                let side = grid.cell / s as f32;
                for b in 0..=s {
                    for a in 0..=s {
                        if !free(grid, &fine, i, j, s, a, b) {
                            continue;
                        }
                        let at = fine.at[cell] as usize + b * (s + 1) + a;
                        let (x, z) = position(grid, i, j, s, a, b);
                        if let Some(top) = ramp.top(x, z, was[at], side) {
                            heights[at] = heights[at].min(top);
                        }
                    }
                }
            }
        }
    }
    fine.heights = heights;
    route.grid.fine = Some(fine);
}

/// Raises the ground of a grid within `area` (`[x0, z0, x1, z1]`) to
/// `floor` where that says a height over it: its nodes, and those of its
/// cells cut finer.
pub(crate) fn raise(grid: &mut Grid, area: [f32; 4], floor: &dyn Fn(f32, f32) -> Option<f32>) {
    let mut fine = grid.fine.take();
    let cells = |from: f32, to: f32, corner: f32, count: usize| {
        let at = |v: f32| ((v - corner) / grid.cell).floor().clamp(0.0, count as f32);
        at(from) as usize..at(to) as usize + 1
    };
    let (across, down) = (
        cells(area[0], area[2], grid.x0, grid.nx),
        cells(area[1], area[3], grid.z0, grid.nz),
    );
    if let Some(fine) = &mut fine {
        for j in down.clone().filter(|j| *j < grid.nz) {
            for i in across.clone().filter(|i| *i < grid.nx) {
                let s = fine.steps(grid, i, j);
                for b in 0..=s {
                    for a in 0..=s {
                        if s == 0 {
                            continue;
                        }
                        let (x, z) = position(grid, i, j, s, a, b);
                        if let Some(level) = floor(x, z) {
                            let at = fine.at[j * grid.nx + i] as usize + b * (s + 1) + a;
                            fine.heights[at] = fine.heights[at].max(level);
                        }
                    }
                }
            }
        }
    }
    for j in down.filter(|j| *j <= grid.nz) {
        for i in across.clone().filter(|i| *i <= grid.nx) {
            let (x, z) = (
                grid.x0 + i as f32 * grid.cell,
                grid.z0 + j as f32 * grid.cell,
            );
            if let Some(level) = floor(x, z) {
                let at = j * (grid.nx + 1) + i;
                grid.heights[at] = grid.heights[at].max(level);
            }
        }
    }
    if let Some(fine) = &mut fine {
        fine.seal(grid);
    }
    grid.fine = fine;
}

/// Even ground: its height at a point, `x` east and `z` south. It may
/// slope, as a whole: it has no bump nor hollow.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plane {
    middle: [f32; 2],
    height: f32,
    slope: [f32; 2],
}

/// How steep a car park is at most: a trolley stays where it is left.
const STEEPEST: f32 = 0.09;
/// How far under a car park's surface its ground lies.
const UNDER_PARK_M: f32 = 0.05;
/// How near the road a car park's edge is to be at the road's height.
const LEVEL_WITH_ROAD_M: f32 = 3.4;

impl Plane {
    fn at(&self, x: f32, z: f32) -> f32 {
        self.height + (x - self.middle[0]) * self.slope[0] + (z - self.middle[1]) * self.slope[1]
    }

    /// The plane nearest to these points (`[x, z, height, weight]`), those
    /// far off a first one left out: a wall's foot, a planted mound.
    fn through(points: &[[f32; 4]]) -> Option<Self> {
        let fit = |points: &[[f32; 4]]| -> Option<Self> {
            let sum = |of: &dyn Fn(&[f32; 4]) -> f32| -> f64 {
                points.iter().map(|p| f64::from(of(p) * p[3])).sum()
            };
            let all = sum(&|_| 1.0);
            if points.len() < 3 || all <= 0.0 {
                return None;
            }
            let mean = |of: &dyn Fn(&[f32; 4]) -> f32| (sum(of) / all) as f32;
            let (x, z, y) = (mean(&|p| p[0]), mean(&|p| p[1]), mean(&|p| p[2]));
            let (xx, zz, xz) = (
                sum(&|p| (p[0] - x) * (p[0] - x)),
                sum(&|p| (p[1] - z) * (p[1] - z)),
                sum(&|p| (p[0] - x) * (p[1] - z)),
            );
            let (xy, zy) = (
                sum(&|p| (p[0] - x) * (p[2] - y)),
                sum(&|p| (p[1] - z) * (p[2] - y)),
            );
            let det = xx * zz - xz * xz;
            let slope = if det > 1e-3 {
                [
                    ((xy * zz - zy * xz) / det) as f32,
                    ((zy * xx - xy * xz) / det) as f32,
                ]
            } else {
                [0.0; 2]
            };
            let steep = slope[0].hypot(slope[1]);
            let keep = if steep > STEEPEST {
                STEEPEST / steep
            } else {
                1.0
            };
            Some(Self {
                middle: [x, z],
                height: y,
                slope: slope.map(|s| s * keep),
            })
        };
        let first = fit(points)?;
        let off = |p: &[f32; 4]| (first.at(p[0], p[1]) - p[2]).abs();
        let mean = points.iter().map(off).sum::<f32>() / points.len() as f32;
        let near: Vec<[f32; 4]> = points
            .iter()
            .filter(|p| off(p) <= (2.0 * mean).max(0.2))
            .copied()
            .collect();
        fit(&near).or(Some(first))
    }
}

/// A stretch of the road by a car park: its ends (`[x, z, height]`), and
/// how far from its middle all that is the road's goes.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Stretch {
    from: [f32; 3],
    to: [f32; 3],
    band: f32,
}

/// The surface of a car park: a plane, and the road it is level with,
/// which it meets at the road's own height all along, under its asphalt.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    plane: Plane,
    road: std::sync::Arc<[Stretch]>,
    /// The road goes through it, not only by it.
    through: bool,
}

/// Over how far a car park goes from the road's height to its plane's.
const MEETS_ROAD_M: f32 = 8.0;
/// How far under the road's surface a car park's lies where the road is.
const UNDER_ASPHALT_M: f32 = 0.04;
/// How steep a car park is across the road that goes through it.
const STEEPEST_ACROSS: f32 = 0.05;

impl Level {
    /// How far a point is from the road's band (negative in it), and the
    /// road's height there.
    fn road_by(&self, x: f32, z: f32) -> Option<(f32, f32)> {
        self.road
            .iter()
            .map(|s| {
                let (dx, dz) = (s.to[0] - s.from[0], s.to[1] - s.from[1]);
                let t = (((x - s.from[0]) * dx + (z - s.from[1]) * dz)
                    / (dx * dx + dz * dz).max(1e-6))
                .clamp(0.0, 1.0);
                let d = (x - s.from[0] - dx * t).hypot(z - s.from[1] - dz * t);
                (d - s.band, s.from[2] + (s.to[2] - s.from[2]) * t)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    pub fn at(&self, x: f32, z: f32) -> f32 {
        let even = self.plane.at(x, z);
        let Some((off, road)) = self.road_by(x, z) else {
            return even;
        };
        let smooth = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let lift = road - UNDER_ASPHALT_M - even;
        let mut share = 1.0 - smooth(off / MEETS_ROAD_M);
        if !self.through {
            // Where the road beside it climbs away from it, it stays.
            share *= 1.0 - smooth((lift.abs() - 0.8) / 0.6);
        }
        even + lift * share
    }

    /// Whether no road is near it: a plane and nothing more.
    #[cfg(test)]
    pub(crate) fn plane_only(&self) -> bool {
        self.road.is_empty()
    }

    /// Whether the road is near enough for the surface to bend towards it.
    pub fn bends_at(&self, x: f32, z: f32) -> bool {
        self.road_by(x, z)
            .is_some_and(|(off, _)| off < MEETS_ROAD_M + 1.5)
    }
}

/// The plane of a car park level with the road: through the road's points
/// (`road`, `[x, z, height]`), along it as the road goes, and across it as
/// the ground there does (`ground`), gently.
fn level_with(road: &[[f32; 3]], ground: Option<Plane>, most: f32) -> Option<Plane> {
    let n = road.len() as f32;
    if road.is_empty() {
        return None;
    }
    let mean = |k: usize| road.iter().map(|p| p[k]).sum::<f32>() / n;
    let (x, z, y) = (mean(0), mean(1), mean(2));
    let sum = |of: &dyn Fn(f32, f32, f32) -> f32| {
        road.iter()
            .map(|p| of(p[0] - x, p[1] - z, p[2] - y))
            .sum::<f32>()
            / n
    };
    let (xx, zz, xz) = (
        sum(&|a, _, _| a * a),
        sum(&|_, b, _| b * b),
        sum(&|a, b, _| a * b),
    );
    // The way the road goes there.
    let turn = 0.5 * (2.0 * xz).atan2(xx - zz);
    let (ux, uz) = (turn.cos(), turn.sin());
    let long = sum(&|a, b, _| (a * ux + b * uz).powi(2));
    let wide = sum(&|a, b, _| (b * ux - a * uz).powi(2));
    // Round a corner of it, the road says how it slopes both ways.
    let along = if long > 4.0 {
        sum(&|a, b, c| (a * ux + b * uz) * c) / long
    } else {
        0.0
    };
    let across = if wide > 25.0 {
        sum(&|a, b, c| (b * ux - a * uz) * c) / wide
    } else {
        ground.map_or(0.0, |g| {
            (g.slope[1] * ux - g.slope[0] * uz).clamp(-most, most)
        })
    };
    let slope = [along * ux - across * uz, along * uz + across * ux];
    let steep = slope[0].hypot(slope[1]);
    let keep = if steep > STEEPEST {
        STEEPEST / steep
    } else {
        1.0
    };
    Some(Plane {
        middle: [x, z],
        height: y - UNDER_ASPHALT_M,
        slope: slope.map(|s| s * keep),
    })
}

/// Makes the ground of the car parks even: a plane under each, as near as
/// can be to the ground that was there and level with the road beside it;
/// beyond its edge the ground is as it was, but for what stood over the
/// car park. None where the ground is not cut fine all over it: its nodes
/// are too far apart to make an edge.
pub(crate) fn level(route: &mut Route) {
    route.levels = vec![None; route.car_parks.len()];
    let Some(mut fine) = route.grid.fine.take() else {
        return;
    };
    route.grid.fine = Some(fine.clone());
    let line = Line::of(route);
    let mut levels = Vec::with_capacity(route.car_parks.len());
    for ring in &route.car_parks {
        let grid = &route.grid;
        let (low, high) = ring
            .iter()
            .fold(([f32::MAX; 2], [f32::MIN; 2]), |(low, high), p| {
                (
                    [low[0].min(p[0]), low[1].min(p[1])],
                    [high[0].max(p[0]), high[1].max(p[1])],
                )
            });
        let within = |p: [f32; 2], reach: f32| crate::near::within_outline(ring, p, reach);
        let side = ((high[0] - low[0]).max(high[1] - low[1]) / 40.0).max(1.5);
        let mut points = Vec::new();
        let mut cut = true;
        let steps = |k: usize| ((high[k] - low[k]) / side).ceil() as usize;
        for a in 0..=steps(0) {
            for b in 0..=steps(1) {
                let p = [low[0] + a as f32 * side, low[1] + b as f32 * side];
                if !within(p, 0.0) {
                    continue;
                }
                cut &= grid
                    .cell_at(p[0], p[1])
                    .is_some_and(|(i, j)| grid.steps(i, j) > 0);
                // Under the road and its strips, the ground is the road's.
                if line
                    .off(p[0], p[1])
                    .is_none_or(|(d, k, _)| d > route.half_width_at(k) + route.shoulder_at(k))
                {
                    points.push([p[0], p[1], grid.height(p[0], p[1]), 1.0]);
                }
            }
        }
        // Its edge beside the road, and the road that goes through it, at
        // the road's height: the road says how high it is.
        let through =
            route.line.iter().enumerate().any(|(k, p)| {
                within([p[0], p[1]], 0.0) && !route.on_bridge(k) && !route.in_tunnel(k)
            });
        let mut level_with_it: Vec<[f32; 3]> = Vec::new();
        if through {
            level_with_it.extend(
                route
                    .line
                    .iter()
                    .filter(|p| within([p[0], p[1]], 0.0))
                    .copied(),
            );
        }
        for k in 0..ring.len() {
            let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
            let pieces = ((b[0] - a[0]).hypot(b[1] - a[1]) / side).ceil().max(1.0) as usize;
            for j in 0..pieces {
                let t = j as f32 / pieces as f32;
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                if let Some((d, k, _)) = line.off(p[0], p[1])
                    && d < route.half_width_at(k) + route.shoulder_at(k) + LEVEL_WITH_ROAD_M
                    && !route.on_bridge(k)
                    && !route.in_tunnel(k)
                {
                    let road = road_at(route, k, p[0], p[1]);
                    if through || (road - grid.height(p[0], p[1])).abs() < 1.2 {
                        level_with_it.push([p[0], p[1], road]);
                    }
                }
            }
        }
        let ground = Plane::through(&points);
        let most = if through { STEEPEST_ACROSS } else { STEEPEST };
        let plane = level_with(&level_with_it, ground, most).or(ground);
        let road: Vec<Stretch> = if level_with_it.is_empty() {
            Vec::new()
        } else {
            let last = route.line.len() - 1;
            let segments = if route.closed { last + 1 } else { last };
            (0..segments)
                .filter(|k| {
                    let p = route.line[*k];
                    within([p[0], p[1]], MEETS_ROAD_M + 14.0)
                        && !route.on_bridge(*k)
                        && !route.in_tunnel(*k)
                })
                .map(|k| Stretch {
                    from: route.line[k],
                    to: route.line[(k + 1) % (last + 1)],
                    band: route.half_width_at(k) + route.shoulder_at(k),
                })
                .collect()
        };
        levels.push(plane.filter(|_| cut).map(|plane| Level {
            plane,
            road: road.into(),
            through,
        }));
    }
    // The nodes under each, and those whose squares reach into it.
    let bands: Vec<f32> = (0..route.line.len())
        .map(|k| route.half_width_at(k) + route.shoulder_at(k))
        .collect();
    let mut ground = route.grid.heights.clone();
    let grid = &route.grid;
    let was = fine.heights.clone();
    let band = |x: f32, z: f32| line.off(x, z).is_some_and(|(d, k, _)| d <= bands[k]);
    // Under every slab first, then nothing over any of them: of two car
    // parks side by side, the ground of the higher stays under the lower.
    for under in [true, false] {
        for (ring, plane) in route.car_parks.iter().zip(&levels) {
            let Some(plane) = plane else {
                continue;
            };
            // Where a node goes. The road hides its own ground, which may
            // sink under it so far.
            let moved = |p: [f32; 2], reach: f32, now: f32, was: f32| {
                let even = plane.at(p[0], p[1]) - UNDER_PARK_M;
                if under {
                    if crate::near::within_outline(ring, p, 0.0) && !band(p[0], p[1]) {
                        even
                    } else {
                        now
                    }
                } else if now > even && crate::near::within_outline(ring, p, reach) {
                    let least = if band(p[0], p[1]) {
                        was - SUNK_M
                    } else {
                        f32::MIN
                    };
                    even.max(least).min(now)
                } else {
                    now
                }
            };
            let (low, high) = ring
                .iter()
                .fold(([f32::MAX; 2], [f32::MIN; 2]), |(low, high), p| {
                    (
                        [low[0].min(p[0]), low[1].min(p[1])],
                        [high[0].max(p[0]), high[1].max(p[1])],
                    )
                });
            let cells = |low: f32, high: f32, from: f32, most: usize| {
                let first = ((low - from) / grid.cell - 1.5).floor().max(0.0) as usize;
                let last = ((high - from) / grid.cell + 1.5).ceil().max(0.0) as usize;
                first.min(most)..last.min(most)
            };
            for j in cells(low[1], high[1], grid.z0, grid.nz) {
                for i in cells(low[0], high[0], grid.x0, grid.nx) {
                    let cell = j * grid.nx + i;
                    let n = fine.slot[cell];
                    if n == NONE {
                        // The grid's own nodes: a cell cut beside this one
                        // has them on the side they share.
                        for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            let p = [
                                grid.x0 + (i + a) as f32 * grid.cell,
                                grid.z0 + (j + b) as f32 * grid.cell,
                            ];
                            let node = (j + b) * (grid.nx + 1) + i + a;
                            ground[node] =
                                moved(p, grid.cell * 1.45, ground[node], grid.heights[node]);
                        }
                        continue;
                    }
                    let s = usize::from(fine.steps[n as usize]);
                    for b in 0..=s {
                        for a in 0..=s {
                            // As far as the largest of the squares around
                            // it: the same for every cell it is in.
                            let Some(least) = fewest(grid, &fine, i, j, s, a, b) else {
                                continue;
                            };
                            let (x, z) = position(grid, i, j, s, a, b);
                            let at = fine.at[cell] as usize + b * (s + 1) + a;
                            let reach = grid.cell / least as f32 * 1.5;
                            fine.heights[at] = moved([x, z], reach, fine.heights[at], was[at]);
                        }
                    }
                }
            }
        }
    }
    // A corner of a cut cell that only touches one that is not is the
    // grid's too, and moved with it (`seal` sees to the sides).
    for cell in 0..fine.at.len() {
        if fine.slot[cell] == NONE {
            continue;
        }
        let (i, j) = (cell % grid.nx, cell / grid.nx);
        let s = fine.steps(grid, i, j);
        for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let node = (j + b) * (grid.nx + 1) + i + a;
            if ground[node] != grid.heights[node]
                && fewest(grid, &fine, i, j, s, a * s, b * s).is_none()
            {
                fine.heights[fine.at[cell] as usize + b * s * (s + 1) + a * s] = ground[node];
            }
        }
    }
    route.grid.heights = ground;
    fine.seal(&route.grid);
    route.grid.fine = Some(fine);
    route.levels = levels;
}

/// How low each node near the road may come, by its place on the finest
/// lattice: its floor, and whether it is under the road; None where it
/// may not move.
type Floors = std::collections::HashMap<(usize, usize, usize), Option<(f32, bool)>>;

/// How deep under the road's asphalt and shoulder a node may sink, metres,
/// for a bank beside to rise without crossing them.
const SUNK_M: f32 = 1.0;
/// How far apart the ground is looked at along the road and across it.
const LOOKED_ALONG_M: f32 = 0.5;
const LOOKED_ACROSS_M: f32 = 0.6;

/// Every copy of node `(a, b)` of cell `(i, j)` (cut in `s` squares) in
/// the cells it is in: its place in the heights.
fn copies(
    grid: &Grid,
    fine: &Fine,
    i: usize,
    j: usize,
    s: usize,
    a: usize,
    b: usize,
) -> Vec<usize> {
    let around = |n: usize, at: usize| -> Vec<(isize, usize)> {
        if at == 0 {
            vec![(n as isize, 0), (n as isize - 1, s)]
        } else if at == s {
            vec![(n as isize, s), (n as isize + 1, 0)]
        } else {
            vec![(n as isize, at)]
        }
    };
    let mut out = Vec::new();
    for (ci, ca) in around(i, a) {
        for (cj, cb) in around(j, b) {
            if ci < 0 || cj < 0 || fine.steps(grid, ci as usize, cj as usize) != s {
                continue;
            }
            let cell = cj as usize * grid.nx + ci as usize;
            out.push(fine.at[cell] as usize + cb * (s + 1) + ca);
        }
    }
    out
}

/// Between its nodes, the ground under the road and its strips stays under
/// them too: a square's triangle from a node under the road to one up a
/// bank beside it would rise across them. Along the road every half metre,
/// across all it takes, where the ground stands above the road the nodes
/// of the triangle there come down: those under the asphalt and the
/// shoulder first, no deeper than `SUNK_M` (the road hides them), then
/// those beyond, no lower than the road (the foot of the bank goes back).
/// A node shared with a cell cut otherwise, or not cut, stays.
fn seal_the_band(route: &Route, grid: &Grid, line: &Line, parks: &[bool], fine: &mut Fine) {
    let points = &route.line;
    let segments = if route.closed {
        points.len()
    } else {
        points.len() - 1
    };
    // How low each node may come: (floor, under the road or not); None
    // where it may not move.
    let mut floors: Floors = std::collections::HashMap::new();
    for _ in 0..8 {
        let mut lowered = false;
        for k in 0..segments {
            // Into a tunnel, the ground is over it. (On a bridge, only what
            // would rise through its deck is lowered: none of the ground
            // under it stands above the road.)
            if route.in_tunnel(k) || route.in_tunnel((k + 1) % points.len()) {
                continue;
            }
            let (p, q) = (points[k], points[(k + 1) % points.len()]);
            let (dx, dz) = (q[0] - p[0], q[1] - p[1]);
            let length = dx.hypot(dz);
            if length < 1e-3 {
                continue;
            }
            let (ux, uz) = (-dz / length, dx / length);
            let taken = taken(route, k, parks[k]);
            let across = (taken / LOOKED_ACROSS_M).ceil() as i32;
            let along = (length / LOOKED_ALONG_M).ceil() as usize;
            for step in 0..along {
                let t = step as f32 / along as f32;
                let (fx, fz, road) = (p[0] + dx * t, p[1] + dz * t, p[2] + (q[2] - p[2]) * t);
                let top = road - UNDER_ROAD_M;
                for o in -across..=across {
                    let o = (o as f32 * LOOKED_ACROSS_M).clamp(-taken, taken);
                    let (x, z) = (fx + ux * o, fz + uz * o);
                    lowered |= lower_under(route, grid, line, fine, &mut floors, x, z, top);
                }
            }
        }
        if !lowered {
            break;
        }
    }
}

/// Brings the ground at `(x, z)` down to `top` if it stands above it, by
/// the nodes of the triangle it is on; whether any came down.
#[allow(clippy::too_many_arguments)]
fn lower_under(
    route: &Route,
    grid: &Grid,
    line: &Line,
    fine: &mut Fine,
    floors: &mut Floors,
    x: f32,
    z: f32,
    top: f32,
) -> bool {
    let (i, j, tx, tz) = grid.within(x, z);
    let s = fine.steps(grid, i, j);
    if s == 0 {
        return false;
    }
    let (u, v) = (tx * s as f32, tz * s as f32);
    let (a, b) = ((u as usize).min(s - 1), (v as usize).min(s - 1));
    let (tu, tv) = (u - a as f32, v - b as f32);
    // The triangle's nodes and their weights, as `Grid::height` reads it.
    let nodes = if tu >= tv {
        [
            ((a, b), 1.0 - tu),
            ((a + 1, b), tu - tv),
            ((a + 1, b + 1), tv),
        ]
    } else {
        [
            ((a, b), 1.0 - tv),
            ((a, b + 1), tv - tu),
            ((a + 1, b + 1), tu),
        ]
    };
    let height = |fine: &Fine| {
        nodes
            .iter()
            .map(|((na, nb), w)| fine.node(grid, i, j, s, *na, *nb) * w)
            .sum::<f32>()
    };
    let mut excess = height(fine) - top;
    if excess <= 0.005 {
        return false;
    }
    let mut floor_of = |na: usize, nb: usize| {
        *floors
            .entry((i * s + na, j * s + nb, s))
            .or_insert_with(|| {
                if !free(grid, fine, i, j, s, na, nb) {
                    return None;
                }
                let (nx, nz) = position(grid, i, j, s, na, nb);
                let (d, k, _) = line.off(nx, nz)?;
                let top = road_at(route, k, nx, nz) - UNDER_ROAD_M;
                let ribbon = route.half_width_at(k) + route.shoulder_at(k);
                Some(if d <= ribbon {
                    (top - SUNK_M, true)
                } else {
                    (top, false)
                })
            })
    };
    let floors_here: Vec<Option<(f32, bool)>> = nodes
        .iter()
        .map(|((na, nb), _)| floor_of(*na, *nb))
        .collect();
    let mut lowered = false;
    for under in [true, false] {
        let movable: Vec<usize> = (0..3)
            .filter(|&n| nodes[n].1 > 1e-4 && floors_here[n].is_some_and(|(_, u)| u == under))
            .collect();
        let weight: f32 = movable.iter().map(|&n| nodes[n].1).sum();
        if weight <= 1e-4 || excess <= 0.005 {
            continue;
        }
        for &n in &movable {
            let ((na, nb), _) = nodes[n];
            let (floor, _) = floors_here[n].unwrap_or((f32::MIN, false));
            let now = fine.node(grid, i, j, s, na, nb);
            let down = (excess / weight).min(now - floor).max(0.0);
            if down > 0.0 {
                for at in copies(grid, fine, i, j, s, na, nb) {
                    fine.heights[at] = now - down;
                }
                lowered = true;
            }
        }
        excess = height(fine) - top;
    }
    lowered
}

#[cfg(test)]
mod tests {
    use base64::Engine;

    use super::*;

    /// Three cells of 10 m by three, flat at 0, the middle one cut in
    /// squares of 2.5 m whose nodes inside it stand `up` metres higher;
    /// the road along `road_z`, at 0.5.
    fn cut(up: f32, road_z: f32, offsets: Option<Vec<i16>>) -> Result<Route, String> {
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let heights: Vec<u8> = (0..16).flat_map(|_| 0i16.to_le_bytes()).collect();
        let offsets = offsets.unwrap_or_else(|| {
            (0..5)
                .flat_map(|b| (0..5).map(move |a| (a, b)))
                .map(|(a, b)| {
                    let inside = (1..4).contains(&a) && (1..4).contains(&b);
                    if inside { (up * 100.0) as i16 } else { 0 }
                })
                .collect()
        });
        let offsets: Vec<u8> = offsets.iter().flat_map(|o| o.to_le_bytes()).collect();
        let line: Vec<String> = (0..=15)
            .map(|k| format!("[{},{road_z},0.5]", k as f32 * 2.0))
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Fin","closed":false,"length":30,"base":100,
               "line":[{}],
               "grid":{{"x0":0,"z0":0,"cell":10,"nx":3,"nz":3,"heights":"{}","cover":"{}","detail":"{}",
                        "fine":{{"cells":"{}","steps":"{}","offsets":"{}"}}}}}}"#,
            line.join(","),
            encode(&heights),
            encode(&[0u8; 9]),
            encode(&[0u8; 9]),
            encode(&4u32.to_le_bytes()),
            encode(&[4u8]),
            encode(&offsets),
        );
        Route::parse(&json)
    }

    #[test]
    fn a_cell_cut_finer_has_its_own_ground_and_no_crack() {
        let route = cut(1.0, 2.0, None).unwrap();
        let g = &route.grid;
        assert_eq!((g.steps(1, 1), g.steps(0, 1)), (4, 0));
        assert_eq!(g.height(15.0, 15.0), 1.0);
        assert!((g.height(11.25, 11.25) - 0.5).abs() < 1e-4);
        // Its sides are the grid's, as are the cells beside it.
        for t in [0.0, 2.5, 3.7, 7.5, 10.0] {
            assert_eq!(g.height(10.0, 10.0 + t), 0.0);
            assert!(g.height(10.0 + t, 20.0 - 1e-4).abs() < 1e-3);
        }
        assert_eq!(g.height(25.0, 15.0), 0.0);
        assert_eq!(g.fine_node(1, 1, 2, 2), 1.0);
        assert_eq!(g.fine_position(1, 1, 1, 3), (12.5, 17.5));
    }

    #[test]
    fn no_ground_stands_above_the_road_nor_beside_it() {
        // The road through the middle of the cut cell: its ground comes
        // down under it, and under its shoulders.
        let route = cut(1.0, 15.0, None).unwrap();
        let g = &route.grid;
        assert!((g.height(15.0, 15.0) - (0.5 - UNDER_ROAD_M)).abs() < 1e-4);
        assert!(g.height(15.0, 12.5) <= 0.5 - UNDER_ROAD_M + 1e-4);
        // The road beside it: the cell keeps its own ground.
        assert_eq!(cut(1.0, 2.0, None).unwrap().grid.height(15.0, 15.0), 1.0);
    }

    /// Three cells by three, all cut in squares of 5 m, flat at 0 but for
    /// a bank `high` metres high from z = 20 on; the road along z = 15.
    fn banked(high: f32) -> Route {
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let heights: Vec<u8> = (0..16).flat_map(|_| 0i16.to_le_bytes()).collect();
        let (mut cells, mut offsets) = (Vec::new(), Vec::new());
        for cell in 0..9u32 {
            cells.extend(cell.to_le_bytes());
            let j = cell / 3;
            for b in 0..3 {
                let z = j as f32 * 10.0 + b as f32 * 5.0;
                let up = if z >= 20.0 { (high * 100.0) as i16 } else { 0 };
                for _a in 0..3 {
                    offsets.extend(up.to_le_bytes());
                }
            }
        }
        let line: Vec<String> = (0..=15)
            .map(|k| format!("[{},15,0.5]", k as f32 * 2.0))
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Talus","closed":false,"length":30,"base":100,
               "line":[{}],
               "grid":{{"x0":0,"z0":0,"cell":10,"nx":3,"nz":3,"heights":"{}","cover":"{}","detail":"{}",
                        "fine":{{"cells":"{}","steps":"{}","offsets":"{}"}}}}}}"#,
            line.join(","),
            encode(&heights),
            encode(&[0u8; 9]),
            encode(&[0u8; 9]),
            encode(&cells),
            encode(&[2u8; 9]),
            encode(&offsets),
        );
        Route::parse(&json).unwrap()
    }

    #[test]
    fn a_bank_beside_the_road_does_not_cross_it() {
        let route = banked(3.0);
        let g = &route.grid;
        let taken = taken(&route, 7, false);
        // Nowhere on the road nor beside it, between the nodes too.
        for x in (1..29).map(|x| x as f32 + 0.37) {
            for across in -20..=20 {
                let d = across as f32 / 20.0 * taken;
                let h = g.height(x, 15.0 + d);
                assert!(
                    h <= 0.5 - UNDER_ROAD_M + 0.01,
                    "{h} at {x}, {d} from the road"
                );
            }
        }
        // The bank is still there, its foot gone back a little.
        assert_eq!(g.height(12.0, 25.0), 3.0);
        assert!(g.height(12.0, 22.5) > 1.5);
        assert!(g.height(12.0, 20.0) < 1.0);
        // And what sank under the road sank no deeper than it may.
        assert!(g.height(12.0, 15.0) >= 0.5 - UNDER_ROAD_M - SUNK_M - 1e-3);
        // No crack where the cells meet.
        for x in [10.0f32, 20.0] {
            for z in [12.5f32, 17.5, 20.0] {
                assert!((g.height(x - 1e-3, z) - g.height(x + 1e-3, z)).abs() < 0.01);
            }
        }
    }

    /// Eight cells of 10 m by eight, all cut in squares of 2.5 m, flat at
    /// 0 south of z = 25 and `high` metres high from there on (a
    /// terrace); the road along z = 15, at 0.5, and a street from it north
    /// along x = 40, up onto the terrace.
    pub(crate) fn terrace(high: f32) -> String {
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let heights: Vec<u8> = (0..81).flat_map(|_| 0i16.to_le_bytes()).collect();
        let (mut cells, mut offsets) = (Vec::new(), Vec::new());
        for cell in 0..64u32 {
            cells.extend(cell.to_le_bytes());
            for b in 0..5 {
                let z = (cell / 8) as f32 * 10.0 + b as f32 * 2.5;
                let up = if z >= 25.0 { (high * 100.0) as i16 } else { 0 };
                for _a in 0..5 {
                    offsets.extend(up.to_le_bytes());
                }
            }
        }
        let line: Vec<String> = (0..=40)
            .map(|k| format!("[{},15,0.5]", k as f32 * 2.0))
            .collect();
        format!(
            r#"{{"format":1,"name":"Terrasse","closed":false,"length":80,"base":100,
               "line":[{}],
               "roads":[{{"kind":0,"width":3,"street":true,"points":[[40,15],[40,75]]}}],
               "grid":{{"x0":0,"z0":0,"cell":10,"nx":8,"nz":8,"heights":"{}","cover":"{}","detail":"{}",
                        "fine":{{"cells":"{}","steps":"{}","offsets":"{}"}}}}}}"#,
            line.join(","),
            encode(&heights),
            encode(&[0u8; 64]),
            encode(&[0u8; 64]),
            encode(&cells),
            encode(&[4u8; 64]),
            encode(&offsets),
        )
    }

    #[test]
    fn a_street_from_higher_ground_comes_down_to_the_road_in_a_cutting() {
        let route = Route::parse(&terrace(2.0)).unwrap();
        let g = &route.grid;
        let mouth = route.mouths.iter().find(|m| m.way == 0).unwrap();
        let start = mouth.at[1];
        // Along its middle, from the road's edge up onto the terrace: no
        // step (the terrace's edge rose 2 m over 2.5 m, 80 %), and
        // nowhere above the height it comes down to the road by.
        let mut z = start;
        while z < start + 35.0 {
            let (here, next) = (g.height(40.0, z), g.height(40.0, z + 0.5));
            assert!((next - here).abs() <= 0.15, "{here} to {next} at z = {z}");
            let ramp = 0.5 + (2.0 - 0.5) * meeting(z - start);
            assert!(here <= ramp + 1e-3, "{here} over {ramp} at z = {z}");
            z += 0.5;
        }
        // Level across its asphalt and pavements, which nothing buries;
        // its banks beyond, and the terrace as it was further.
        for z in [22.0f32, 27.5, 33.0, 38.0] {
            let middle = g.height(40.0, z);
            for x in [37.0f32, 38.5, 41.5, 43.0] {
                assert!(g.height(x, z) <= middle + 0.15, "{x}, {z}");
            }
        }
        assert_eq!(g.height(48.0, 30.0), 2.0);
        assert_eq!(g.height(10.0, 40.0), 2.0);
        assert_eq!(g.height(40.0, 60.0), 2.0);
        // A street that comes up to the road: the ground is left as it is.
        let route = Route::parse(&terrace(0.0)).unwrap();
        assert_eq!(route.grid.height(40.0, 30.0), 0.0);
    }

    #[test]
    fn a_fine_ground_that_says_more_or_less_than_it_has_is_not_read() {
        assert!(cut(0.0, 2.0, Some(vec![0; 24])).is_err());
        assert!(cut(0.0, 2.0, Some(vec![0; 26])).is_err());
    }
}
