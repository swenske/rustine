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
//! ([`carve`]): no ground stands there above the road.

use crate::near::Line;
use crate::{Grid, Route};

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
/// it reaches: its edge and shoulder, where people walk, where cars park.
pub fn taken(route: &Route, k: usize) -> f32 {
    let beside = route.beside(k);
    (beside.edge + route.shoulder_at(k))
        .max(beside.pass)
        .max(beside.walk.1)
        .max(beside.park.map_or(0.0, |park| park.1))
}

/// How far under the road its ground stays.
pub const UNDER_ROAD_M: f32 = 0.12;

/// Puts the fine ground under the road and all beside it under the road,
/// as the grid's is: what the game draws there stands on it. Under a
/// bridge the ground stays as it is.
pub(crate) fn carve(route: &mut Route) {
    let Some(mut fine) = route.grid.fine.take() else {
        return;
    };
    {
        let grid = &route.grid;
        let line = Line::of(route);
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
                Some((d, k, _)) if d <= taken(route, k) + half + 4.0 => {}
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
                    if d > taken(route, k) + 0.3 || route.on_bridge(k) {
                        continue;
                    }
                    let top = road_at(route, k, x, z) - UNDER_ROAD_M;
                    let at = fine.at[cell] as usize + b * (s + 1) + a;
                    fine.heights[at] = fine.heights[at].min(top);
                }
            }
        }
    }
    route.grid.fine = Some(fine);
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

    #[test]
    fn a_fine_ground_that_says_more_or_less_than_it_has_is_not_read() {
        assert!(cut(0.0, 2.0, Some(vec![0; 24])).is_err());
        assert!(cut(0.0, 2.0, Some(vec![0; 26])).is_err());
    }
}
