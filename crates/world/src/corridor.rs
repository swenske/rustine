//! A road made for a session (`rustine_workout::road`), in the mountains
//! of Listenbourg, the country on no map: its grade every few metres as
//! the session's profile says, laid along a valley that winds northwards
//! and never turns back (its heading within 60° of north: it never comes
//! near itself), the valley's sides rising from the road, meadows at their
//! foot, a forest of conifers, then scrub and rock. The ground at a
//! latitude stands as high as the road where it got there, and comes to
//! the road near it as the Col du Lurenberg's does (`listenbourg.rs`, whose
//! pieces it shares: the col itself is not changed, its file pinned by a
//! test). The same profile makes the same file every time ([`VERSION`]
//! says when what is made changes). A file that says `session` is ridden
//! alone: no board, no climb timed, no stars. A land says what the
//! valley is made of ([`Land`]): the session's ([`VALLEY`]), or the
//! Firnenhorn's ([`FIRN`]: the Col du Firn, a route of Listenbourg's, its
//! glacier, its lake, snow above in summer), larches among the firs, a
//! lake of a glacier's (turquoise) now and then.

use base64::Engine;
use serde_json::{Value, json};

use crate::listenbourg::{
    BENCH_M, CELL, METRES_A_DEGREE, NEAR_M, Nearest, STEP, TREES_M, TREES_OFF_M, UNDER_M, carve,
    dice, noise, smoothstep,
};
use crate::{Building, LISTENBOURG, Tree};

/// Changed whenever what is made changes.
pub const VERSION: u32 = 1;
/// The distance between the points of the line, metres: the profile's.
pub const STEP_M: f32 = STEP;
/// How far the road turns from north at most, radians.
const TURN: f32 = 1.05;
/// How far the terrain goes beyond the road.
const MARGIN: f32 = 600.0;
/// How wide the valley's floor is, from the road.
const FLOOR_M: f32 = 45.0;
/// A lake of a glacier's: how far from the road its middle is, and half
/// its sizes along the road and across.
const LAKE_FROM_M: f32 = 125.0;
const LAKE_ALONG_M: f32 = 190.0;
const LAKE_ACROSS_M: f32 = 70.0;
/// How far under the road beside it it lies, and how far its banks
/// slope to it.
const LAKE_UNDER_M: f32 = 6.0;
const BANK_M: f32 = 35.0;
/// Ice no nearer the road than this, and on ground no steeper.
const ICE_OFF_M: f32 = 140.0;
const ICE_STEEPEST: f32 = 0.7;
/// The species of the conifers, as a file says them
/// (`crate::Species::of`).
const FIR: u8 = 6;
const LARCH: u8 = 9;
/// The covers and tints a file says (`crate::Cover`): a glacier's lake, ice.
const WATER: u8 = 4;
const ROCK: u8 = 13;
const SAND: u8 = 14;
const GLACIAL: u8 = 2;
const ICE: u8 = 1;
/// The desert's tints: a sand's dune and reg, a rock's red sandstone.
const DUNE: u8 = 1;
const REG: u8 = 2;
/// The side of a dune the sand slides down, in its shade.
const DUNE_LEE: u8 = 3;
const SANDSTONE: u8 = 2;
const SANDSTONE_DARK: u8 = 3;
/// The desert's dunes: how far apart their crests are, how high they rise
/// at most, which way the wind blows them (radians from east).
const DUNE_APART_M: f32 = 230.0;
const DUNE_HIGH_M: f32 = 34.0;
const WIND: f32 = 0.38;
/// How steep a table's sides are.
const MESA_SIDE: f32 = 1.6;
/// An oasis' pool: half its sizes, how far from the road, how far under it.
const POOL_ALONG_M: f32 = 32.0;
const POOL_ACROSS_M: f32 = 18.0;
const POOL_FROM_M: f32 = 42.0;
const POOL_UNDER_M: f32 = 1.4;
/// An oasis' green, round it, metres.
const OASIS_M: f32 = 110.0;
/// A tree's kind a game that knows no palm draws a palm as, and its
/// species (`crate::Species::of`).
const PALM_KIND: u8 = 5;
const DATE_PALM: u8 = 15;
/// A house of earth with its roof terrace (`crate::Style`): walls, roof,
/// floors, year, rise.
const EARTH_HOUSE: [i32; 5] = [77, 44, 1, 1900, -1];
const FLAT_ROOF: i32 = 0;

/// What a land of Listenbourg's mountains is made of.
#[derive(Debug, Clone, Copy)]
pub struct Land {
    /// How high the valley's floor is at the start, metres above the sea.
    pub foot_m: f32,
    /// How steep its sides rise, and how rough they are.
    pub side: f32,
    pub rough: f32,
    /// Snow lies above this in summer, metres above the sea.
    pub snowline: Option<f32>,
    /// Ice above this, away from the road on gentle ground.
    pub glacier_m: Option<f32>,
    /// The share of larches among the conifers (the rest are firs).
    pub larches: f32,
    /// A lake of a glacier's every so far along the road, metres, from
    /// half that.
    pub lakes_every_m: Option<f32>,
    /// What it is: mountains, a desert, a volcano's.
    pub terrain: Terrain,
}

/// What a land of Listenbourg's is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terrain {
    /// Mountains: a valley, its sides, meadows, woods, rock, ice.
    Alps,
    /// Dunes, tables of sandstone, oases.
    Desert,
    /// A volcano: its flank as the road climbs it, cones of cinders, ash,
    /// old flows of lava and a new one, a lava lake in its crater.
    Volcano,
    /// A city on the flat: avenues along the road and streets across it,
    /// towers of glass, parks, the road in the sky above it all.
    City,
}

/// Lumenstadt's.
pub const CITY: Land = Land {
    foot_m: 12.0,
    side: 0.0,
    rough: 0.0,
    snowline: None,
    glacier_m: None,
    larches: 0.0,
    lakes_every_m: None,
    terrain: Terrain::City,
};

/// The city's frame: its avenues so far beside the road, its streets
/// across so far apart, as far out as it goes; where it starts and stops
/// along the road.
const AVENUES_M: [f32; 2] = [150.0, 330.0];
const STREETS_APART_M: f32 = 300.0;
const CITY_OUT_M: f32 = 520.0;
const CITY_FROM_M: f32 = 600.0;
/// Towers keep so far from the road and from the streets.
const TOWER_OFF_ROAD_M: f32 = 42.0;
const TOWER_OFF_STREET_M: f32 = 16.0;
/// A garden's tint: paved, a city's square.
const PLAZA: u8 = 1;
/// How many looks a tower may have (`crates/game`'s `tower.rs`), and the
/// Tour Lumen's own.
const LOOKS: u32 = 6;
const LUMEN_LOOK: f32 = 9.0;
/// The broadleaves of the parks: oaks, beeches, poplars
/// (`crate::Species::of`).
const PARK_TREES: [u8; 3] = [1, 2, 4];
/// How warm and how wet Lumenstadt is, month by month.
const LUMEN_NORMALS: [(f32, f32); 12] = [
    (5.5, 12.0),
    (6.0, 10.0),
    (8.5, 11.0),
    (11.0, 10.0),
    (14.5, 10.0),
    (17.5, 9.0),
    (19.5, 8.0),
    (19.5, 8.0),
    (16.5, 9.0),
    (12.5, 11.0),
    (8.5, 12.0),
    (6.0, 12.0),
];

/// The valleys a session's road is made in.
pub const VALLEY: Land = Land {
    foot_m: 900.0,
    side: 0.32,
    rough: 1.0,
    snowline: Some(2600.0),
    glacier_m: None,
    larches: 0.35,
    lakes_every_m: Some(14_000.0),
    terrain: Terrain::Alps,
};

/// The Firnenhorn's, the col's side.
pub const FIRN: Land = Land {
    foot_m: 1300.0,
    side: 0.45,
    rough: 1.4,
    snowline: Some(2550.0),
    glacier_m: Some(2250.0),
    larches: 0.55,
    lakes_every_m: None,
    terrain: Terrain::Alps,
};

/// The Grand Erg's: a sea of dunes, the Tables de Rotfels, the oasis of
/// Palmenau.
pub const ERG: Land = Land {
    foot_m: 420.0,
    side: 0.03,
    rough: 0.0,
    snowline: None,
    glacier_m: None,
    larches: 0.0,
    lakes_every_m: None,
    terrain: Terrain::Desert,
};

/// The Monts Brûlés': the Glutberg's flank.
pub const VOLCANO: Land = Land {
    foot_m: 260.0,
    side: 0.0,
    rough: 0.45,
    snowline: None,
    glacier_m: None,
    larches: 0.0,
    lakes_every_m: None,
    terrain: Terrain::Volcano,
};

/// The volcano's tints, whatever the climate (`route.rs`'
/// `volcanic_ground`): a rock's basalt, its lava (which glows), its old
/// rough flows; a sand's ash and cinders.
const BASALT: u8 = 4;
const LAVA: u8 = 5;
const OLD_FLOW: u8 = 6;
const ASH: u8 = 4;
const CINDER: u8 = 5;
/// A cone of cinders: how steep its sides, how deep its crater for its
/// radius, how much of it is its floor.
const CONE_SIDE: f32 = 0.62;
const CRATER_DEEP: f32 = 0.42;
const CRATER_FLOOR: f32 = 0.25;
/// The Glutberg's crater: how far the road's end goes into it on a spur,
/// how deep its floor lies (shallow: seen from its rim), and how much of
/// it its lava lake fills.
const SPUR_M: f32 = 60.0;
const SUMMIT_DEEP_M: f32 = 26.0;
/// How far under the road's end its rim lies, and how far out the flank
/// comes down to it: the end a viewpoint over the crater.
const SUMMIT_BELOW_M: f32 = 6.0;
const LIP_M: f32 = 120.0;
const LAKE_SHARE: f32 = 0.68;
/// A flow of lava: how long, its glowing middle and its crust, metres.
const FLOW_LONG_M: f32 = 900.0;
const FLOW_LAVA_M: f32 = 7.0;
const FLOW_CRUST_M: f32 = 22.0;
/// The village at the volcano's foot, how far along.
const VOLCANO_VILLAGE_M: f32 = 1800.0;
/// Houses of basalt under roofs of tiles (`crate::Style`), the trees by
/// the road maritime pines (`crate::Species::of`).
const BASALT_HOUSE: [i32; 5] = [88, 11, 2, 1890, -1];
const ALONG_ROOF: i32 = 1;
const TERRACOTTA: u32 = 0xa65a3c;
const PINE: u8 = 14;
/// How warm and how wet the Monts Brûlés are, month by month.
const GLUT_NORMALS: [(f32, f32); 12] = [
    (13.5, 6.0),
    (14.0, 5.0),
    (15.5, 5.0),
    (17.0, 3.5),
    (19.5, 2.0),
    (23.0, 0.8),
    (26.0, 0.3),
    (26.0, 0.6),
    (23.5, 2.0),
    (20.0, 4.0),
    (16.5, 5.0),
    (14.0, 6.0),
];

/// A volcano's cone: its crater's middle and radius, its rim's height,
/// how deep its floor, how steep its sides fall, and whether a lava lake
/// lies in its crater.
#[derive(Debug, Clone, Copy)]
struct Cone {
    middle: [f32; 2],
    crater: f32,
    rim: f32,
    deep: f32,
    side: f32,
    lava: bool,
}

impl Cone {
    fn distance(&self, x: f32, z: f32) -> f32 {
        (x - self.middle[0]).hypot(z - self.middle[1]) + 6.0 * noise(x, z, 70.0, 37)
    }

    /// Whether a place is in its crater.
    fn inside(&self, x: f32, z: f32) -> bool {
        self.distance(x, z) < self.crater
    }

    /// Its ground there: its crater's floor (its lava lake, level), its
    /// walls rising to its rim, its sides falling outside.
    fn height(&self, x: f32, z: f32) -> f32 {
        let d = self.distance(x, z);
        if d < self.crater {
            let floor = if self.lava { LAKE_SHARE } else { CRATER_FLOOR };
            self.rim - self.deep * (1.0 - smoothstep(floor, 1.0, d / self.crater))
        } else {
            self.rim - self.side * (d - self.crater)
        }
    }

    /// Whether a place lies in its lava lake.
    fn in_lava(&self, x: f32, z: f32) -> bool {
        self.lava && self.distance(x, z) < self.crater * LAKE_SHARE
    }
}

/// The point of a road's line nearest to a place, and how far: from the
/// point as far north as the place (the line goes ever north), down the
/// slope of the distance.
fn foot(line: &[[f32; 3]], x: f32, z: f32) -> (usize, f32) {
    let last = line.len() - 1;
    let d = |k: usize| (line[k][0] - x).hypot(line[k][1] - z);
    let mut k = line.partition_point(|p| p[1] > z).min(last);
    for step in [64usize, 16, 4, 1] {
        loop {
            let (up, down) = ((k + step).min(last), k.saturating_sub(step));
            if d(up) < d(k) {
                k = up;
            } else if d(down) < d(k) {
                k = down;
            } else {
                break;
            }
        }
    }
    (k, d(k))
}

/// How far a point is from a line.
fn off_line(line: &[[f32; 2]], x: f32, z: f32) -> f32 {
    line.windows(2)
        .map(|w| {
            let ([ax, az], [bx, bz]) = (w[0], w[1]);
            let (dx, dz) = (bx - ax, bz - az);
            let t =
                (((x - ax) * dx + (z - az) * dz) / (dx * dx + dz * dz).max(1e-6)).clamp(0.0, 1.0);
            (x - ax - dx * t).hypot(z - az - dz * t)
        })
        .fold(f32::MAX, f32::min)
}

/// How warm and how wet the Grand Erg is, month by month: its normals as
/// a file says them (`crate::Normals`), °C and days of rain.
const ERG_NORMALS: [(f32, f32); 12] = [
    (14.0, 2.0),
    (16.0, 2.0),
    (19.0, 1.5),
    (23.0, 1.0),
    (27.0, 0.5),
    (31.0, 0.2),
    (33.5, 0.1),
    (33.0, 0.1),
    (30.0, 0.3),
    (25.0, 1.0),
    (19.0, 1.5),
    (15.0, 2.0),
];

/// Where it is said to be: north of the Col du Lurenberg.
const ORIGIN: (f64, f64) = (41.12, -11.46);

/// The road's line, a point every [`STEP_M`] metres: north is -z.
fn road(grades: &[f32], seed: u32) -> Vec<[f32; 3]> {
    let mut line = Vec::with_capacity(grades.len() + 1);
    let (mut x, mut z, mut y) = (0.0f32, 0.0f32, 0.0f32);
    line.push([x, z, y]);
    for (k, grade) in grades.iter().enumerate() {
        let s = k as f32 * STEP;
        // Winding gently, now one way, now the other.
        let wind = 0.62 * noise(s, 0.0, 900.0, seed) + 0.38 * noise(s, 0.0, 2600.0, seed + 1);
        let heading = std::f32::consts::FRAC_PI_2 + (1.6 * wind).clamp(-TURN, TURN);
        x += STEP * heading.cos();
        z -= STEP * heading.sin();
        y += STEP * grade;
        line.push([x, z, y]);
    }
    line
}

/// The road's height and its place across, by how far north it got: the
/// line goes ever north.
struct Valley {
    north: Vec<(f32, f32, f32)>,
    land: Land,
    /// The tables of sandstone: their middle, radius and top.
    mesas: Vec<([f32; 2], f32, f32)>,
    /// A volcano's cones of cinders, its crater at the road's end, its
    /// flows of lava (their lines).
    cones: Vec<Cone>,
    crater: Option<Cone>,
    flows: Vec<Vec<[f32; 2]>>,
    /// The volcano's flank: how high, by how far from its crater's middle
    /// (the road's own heights, as far from it).
    flank: Vec<(f32, f32)>,
}

impl Valley {
    fn new(
        line: &[[f32; 3]],
        land: Land,
        mesas: Vec<([f32; 2], f32, f32)>,
        cones: Vec<Cone>,
        crater: Option<Cone>,
    ) -> Self {
        let mut north: Vec<(f32, f32, f32)> = line.iter().map(|p| (-p[1], p[0], p[2])).collect();
        north.dedup_by(|b, a| b.0 <= a.0);
        // The flank falls ever further from the crater.
        let mut flank: Vec<(f32, f32)> = crater
            .map(|c| {
                line.iter()
                    .map(|p| ((p[0] - c.middle[0]).hypot(p[1] - c.middle[1]), p[2]))
                    .collect()
            })
            .unwrap_or_default();
        flank.sort_by(|a, b| a.0.total_cmp(&b.0));
        for k in 1..flank.len() {
            flank[k].1 = flank[k].1.min(flank[k - 1].1);
        }
        let flows = Vec::new();
        Self {
            north,
            land,
            mesas,
            cones,
            crater,
            flows,
            flank,
        }
    }

    /// The flank's height so far from the crater's middle; beyond the
    /// road's start, falling gently on.
    fn flank_at(&self, d: f32) -> f32 {
        let after = self.flank.partition_point(|(m, _)| *m <= d);
        match (
            after.checked_sub(1).map(|k| self.flank[k]),
            self.flank.get(after),
        ) {
            (Some((d0, y0)), Some((d1, y1))) if *d1 > d0 => y0 + (y1 - y0) * (d - d0) / (d1 - d0),
            (Some((d0, y0)), None) => y0 - 0.02 * (d - d0),
            (_, Some((_, y))) => *y,
            (None, None) => 0.0,
        }
    }

    /// The flows of lava: from the foot of the cones `from`, downhill,
    /// away from the road.
    fn pour(&mut self, from: &[(usize, [f32; 2])]) {
        for (cone, away) in from {
            let Some(c) = self.cones.get(*cone) else {
                continue;
            };
            let foot =
                c.crater + (c.rim - self.ground(c.middle[0], c.middle[1])).max(0.0) / c.side * 0.7;
            let mut at = [c.middle[0] + away[0] * foot, c.middle[1] + away[1] * foot];
            let mut line = vec![at];
            let heading = away[1].atan2(away[0]);
            for k in 1..=(FLOW_LONG_M / 20.0) as usize {
                let turn = heading + 0.5 * noise(k as f32 * 20.0, *cone as f32 * 97.0, 300.0, 38);
                at = [at[0] + 20.0 * turn.cos(), at[1] + 20.0 * turn.sin()];
                line.push(at);
            }
            self.flows.push(line);
        }
    }

    /// Whether a place is in a crater.
    fn in_crater(&self, x: f32, z: f32) -> bool {
        self.crater
            .iter()
            .chain(&self.cones)
            .any(|c| c.inside(x, z))
    }

    /// Whether a place lies in lava: a crater's lake, a flow's middle.
    fn in_lava(&self, x: f32, z: f32) -> bool {
        self.crater.is_some_and(|c| c.in_lava(x, z))
            || self.flows.iter().any(|f| off_line(f, x, z) < FLOW_LAVA_M)
    }

    /// Whether a place lies on a flow's fresh crust.
    fn crusted(&self, x: f32, z: f32) -> bool {
        self.flows.iter().any(|f| off_line(f, x, z) < FLOW_CRUST_M)
    }

    /// Whether a place at `h` is on a cone of cinders.
    fn on_cone(&self, x: f32, z: f32, h: f32) -> bool {
        self.cones
            .iter()
            .any(|c| c.inside(x, z) || c.height(x, z) > h - 1.5)
    }

    /// The ground's own height there, under what the road does to it: the
    /// road's along the valley, the volcano's flank around its crater.
    fn floor(&self, x: f32, z: f32) -> f32 {
        match self.crater {
            Some(c) if self.land.terrain == Terrain::Volcano => {
                self.flank_at((x - c.middle[0]).hypot(z - c.middle[1]))
            }
            _ => self.at(-z).1,
        }
    }

    /// The volcano's ground without its craters and flows.
    fn ground(&self, x: f32, z: f32) -> f32 {
        let (road_x, _) = self.at(-z);
        let across = (x - road_x).abs();
        let rough = 30.0 * noise(x, z, 800.0, 11)
            + 12.0 * noise(x, z, 300.0, 12)
            + 4.0 * noise(x, z, 110.0, 13);
        self.floor(x, z) + self.land.rough * rough * smoothstep(FLOOR_M, 400.0, across)
    }

    /// Where across a dune a place is, from 0 (the foot the wind comes
    /// from) to 1 (the foot of its steep side).
    fn dune_at(&self, x: f32, z: f32) -> f32 {
        let along = x * WIND.cos() + z * WIND.sin();
        (along / DUNE_APART_M + 0.35 * noise(x, z, 700.0, 31)).rem_euclid(1.0)
    }

    /// The dunes' height there, from 0 to their highest.
    fn dune(&self, x: f32, z: f32) -> f32 {
        let d = self.dune_at(x, z);
        // Gentle on the side the wind comes from, steep where the sand
        // slides down.
        let profile = if d < 0.8 {
            smoothstep(0.0, 0.8, d)
        } else {
            1.0 - smoothstep(0.8, 1.0, d)
        };
        DUNE_HIGH_M * (0.55 + 0.45 * noise(x, z, 1100.0, 32)) * profile
    }

    /// Whether a place is on a table's top.
    fn on_top(&self, x: f32, z: f32) -> bool {
        self.mesas.iter().any(|(middle, radius, _)| {
            let d = ((x - middle[0]).powi(2) + (z - middle[1]).powi(2)).sqrt();
            d + 25.0 * noise(x, z, 160.0, 33) < *radius
        })
    }

    /// The tables' ground there, if one stands there.
    fn mesa(&self, x: f32, z: f32) -> Option<f32> {
        self.mesas
            .iter()
            .filter_map(|(middle, radius, top)| {
                let d = ((x - middle[0]).powi(2) + (z - middle[1]).powi(2)).sqrt();
                let edge = d + 25.0 * noise(x, z, 160.0, 33);
                (edge < radius + 400.0).then(|| top - (edge - radius).max(0.0) * MESA_SIDE)
            })
            .reduce(f32::max)
    }

    /// The road's place across and its height where it got `n` north.
    fn at(&self, n: f32) -> (f32, f32) {
        let after = self.north.partition_point(|(m, ..)| *m <= n);
        match (
            after.checked_sub(1).map(|k| self.north[k]),
            self.north.get(after).copied(),
        ) {
            (Some((n0, x0, y0)), Some((n1, x1, y1))) if n1 > n0 => {
                let t = (n - n0) / (n1 - n0);
                (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t)
            }
            (Some((_, x, y)), _) | (None, Some((_, x, y))) => (x, y),
            (None, None) => (0.0, 0.0),
        }
    }

    /// The valley's ground, the road left out.
    fn height(&self, x: f32, z: f32) -> f32 {
        let (road_x, road_y) = self.at(-z);
        let across = (x - road_x).abs();
        if self.land.terrain == Terrain::City {
            // Flat, as level as its start.
            return 0.3 * noise(x, z, 400.0, 39);
        }
        if self.land.terrain == Terrain::Volcano {
            // A crater keeps its own ground; the cones stand on the flank.
            if let Some(c) = self
                .crater
                .iter()
                .chain(&self.cones)
                .find(|c| c.inside(x, z))
            {
                return c.height(x, z);
            }
            // The flank comes down to the crater's rim.
            let mut ground = self.ground(x, z);
            if let Some(c) = self.crater {
                let t = smoothstep(c.crater, c.crater + LIP_M, c.distance(x, z));
                ground = c.rim + (ground - c.rim) * t;
            }
            return self
                .cones
                .iter()
                .map(|c| c.height(x, z))
                .fold(ground, f32::max);
        }
        if self.land.terrain == Terrain::Desert {
            // The reg along the road, the dunes beyond, the tables.
            let rise = self.land.side * (across - FLOOR_M).clamp(0.0, 400.0);
            let sand = road_y + rise + self.dune(x, z) * smoothstep(30.0, 220.0, across);
            return match self.mesa(x, z) {
                // A table's top is its own, whatever the sand around.
                Some(mesa) if self.on_top(x, z) => mesa + 1.5 * noise(x, z, 90.0, 35),
                Some(mesa) => sand.max(mesa),
                None => sand,
            };
        }
        let side = self.land.side * (across - FLOOR_M).max(0.0);
        let rough = 30.0 * noise(x, z, 800.0, 11)
            + 12.0 * noise(x, z, 300.0, 12)
            + 4.0 * noise(x, z, 110.0, 13);
        road_y + side + self.land.rough * rough * smoothstep(FLOOR_M, 400.0, across)
    }
}

/// A lake of a glacier's beside the road, or an oasis' pool: its middle,
/// which way along, half its sizes, its level and its water's tint.
struct Lake {
    middle: [f32; 2],
    forward: [f32; 2],
    along: f32,
    across: f32,
    level: f32,
    tint: u8,
}

impl Lake {
    /// How far outside it a point is, metres (below 0: inside).
    fn outside(&self, x: f32, z: f32) -> f32 {
        let (dx, dz) = (x - self.middle[0], z - self.middle[1]);
        let along = dx * self.forward[0] + dz * self.forward[1];
        let across = dx * self.forward[1] - dz * self.forward[0];
        let q = ((along / self.along).powi(2) + (across / self.across).powi(2)).sqrt();
        (q - 1.0) * self.across
    }
}

/// What stands by a made road beyond its ground.
struct Extras<'a> {
    /// A village at the start (its name on a sign), else a hamlet.
    village: Option<&'a str>,
    /// A col at the end, its name on its sign, and a refuge by it.
    col: Option<(&'a str, &'a str)>,
    /// Lakes, by where along the road and which side (1 left, -1 right).
    lakes: Vec<(f32, f32)>,
    /// An oasis, by where along the road: its pool, its palms, its houses
    /// of earth.
    oasis: Option<f32>,
    /// Tables of sandstone: where along the road, how far to the left
    /// (negative: right), their radius and how high they stand above the
    /// road there.
    mesas: Vec<(f32, f32, f32, f32)>,
    /// Cones of cinders, the same way: where, how far to the left, their
    /// crater's radius and how high their rim stands above the road; and
    /// which of them pour a flow of lava, away from the road.
    cones: Vec<(f32, f32, f32, f32)>,
    flows: Vec<usize>,
    /// A crater at the road's end, its radius, a lava lake in it.
    crater: Option<f32>,
    /// A city round the road, which runs on a skyway from so far along to
    /// its end, onto the top of a tower.
    city: Option<f32>,
    session: bool,
}

/// A road as a file the game reads: `name`d, the grade of each step of
/// [`STEP_M`] metres along it, winding as `seed` says, in `land`.
fn made(name: &str, grades: &[f32], seed: u32, land: Land, extras: Extras<'_>) -> String {
    let line = road(grades, seed);
    let near = Nearest::new(&line);
    let (mut low_x, mut high_x, mut low_z, mut high_z) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
    let (mut low_y, mut climb) = (0.0f32, 0.0f32);
    for (k, p) in line.iter().enumerate() {
        low_x = low_x.min(p[0]);
        high_x = high_x.max(p[0]);
        low_z = low_z.min(p[1]);
        high_z = high_z.max(p[1]);
        low_y = low_y.min(p[2]);
        if k > 0 {
            climb += (p[2] - line[k - 1][2]).max(0.0);
        }
    }
    let base = land.foot_m - low_y.min(0.0);
    let length = (line.len() - 1) as f32 * STEP;
    // What stands by the road, `left` of it (negative: right), at `s`.
    let beside = |s: f32, left: f32| -> ([f32; 2], [f32; 2]) {
        let k = ((s / STEP) as usize).min(line.len() - 2);
        let (a, b) = (line[k], line[k + 1]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let run = (dx * dx + dz * dz).sqrt().max(1e-3);
        let forward = [dx / run, dz / run];
        let normal = [forward[1], -forward[0]];
        ([a[0] + normal[0] * left, a[1] + normal[1] * left], forward)
    };
    let road_y = |s: f32| line[((s / STEP) as usize).min(line.len() - 1)][2];
    // A city: where the road runs on its skyway; where a place is in the
    // city's frame (the point of the road it is nearest, how far to the
    // left of it, negative to the right); whether its block is a park.
    let skyway = extras.city.map(|from| (from / STEP) as usize);
    let bridged = |k: usize| skyway.is_some_and(|from| k >= from);
    let frame = |x: f32, z: f32| -> Option<(usize, f32)> {
        let (k, d) = foot(&line, x, z);
        if d > CITY_OUT_M + 60.0 {
            return None;
        }
        let k1 = (k + 1).min(line.len() - 1);
        let (a, b) = (line[k1 - 1], line[k1]);
        let cross = (b[0] - a[0]) * (z - a[1]) - (b[1] - a[1]) * (x - a[0]);
        Some((k, if cross < 0.0 { d } else { -d }))
    };
    let park = |k: usize, left: f32| {
        let block = (k as f32 * STEP / STREETS_APART_M) as i32;
        let band = AVENUES_M.iter().filter(|a| left.abs() > **a).count() as i32;
        dice(block, band * 2 + i32::from(left > 0.0), 41) < 0.16
    };
    let mut lakes: Vec<Lake> = extras
        .lakes
        .iter()
        .filter(|(s, _)| *s > 200.0 && *s < length - 200.0)
        .map(|(s, side)| {
            let (middle, forward) = beside(*s, side * LAKE_FROM_M);
            Lake {
                middle,
                forward,
                along: LAKE_ALONG_M,
                across: LAKE_ACROSS_M,
                level: road_y(*s) - LAKE_UNDER_M,
                tint: GLACIAL,
            }
        })
        .collect();
    let oasis = extras.oasis.map(|s| {
        let (middle, forward) = beside(s, POOL_FROM_M);
        lakes.push(Lake {
            middle,
            forward,
            along: POOL_ALONG_M,
            across: POOL_ACROSS_M,
            level: road_y(s) - POOL_UNDER_M,
            tint: 0,
        });
        (beside(s, POOL_FROM_M * 0.6).0, s)
    });
    let mesas: Vec<([f32; 2], f32, f32)> = extras
        .mesas
        .iter()
        .map(|(s, left, radius, high)| (beside(*s, *left).0, *radius, road_y(*s) + high))
        .collect();
    let cones: Vec<Cone> = extras
        .cones
        .iter()
        .map(|(s, left, crater, high)| Cone {
            middle: beside(*s, *left).0,
            crater: *crater,
            rim: road_y(*s) + high,
            deep: crater * CRATER_DEEP,
            side: CONE_SIDE,
            lava: false,
        })
        .collect();
    let crater = extras.crater.map(|radius| {
        let (end, forward) = beside(length, 0.0);
        let on = radius - SPUR_M;
        Cone {
            middle: [end[0] + forward[0] * on, end[1] + forward[1] * on],
            crater: radius,
            rim: road_y(length) - SUMMIT_BELOW_M,
            deep: SUMMIT_DEEP_M,
            side: 0.0,
            lava: true,
        }
    });
    let margin = if land.terrain == Terrain::Alps {
        MARGIN
    } else {
        MARGIN * 2.0
    };
    // The ground goes so far beyond the road, and beyond the tables.
    let (mut min_x, mut max_x) = (low_x - margin, high_x + margin);
    let (mut min_z, mut max_z) = (low_z - margin, high_z + margin);
    let reaches = mesas
        .iter()
        .map(|(middle, radius, _)| (*middle, radius + 300.0));
    let craters = crater.iter().map(|c| (c.middle, c.crater + 1500.0));
    for (middle, reach) in reaches.chain(craters) {
        min_x = min_x.min(middle[0] - reach);
        max_x = max_x.max(middle[0] + reach);
        min_z = min_z.min(middle[1] - reach);
        max_z = max_z.max(middle[1] + reach);
    }
    let mut valley = Valley::new(&line, land, mesas, cones, crater);
    let flows: Vec<(usize, [f32; 2])> = extras
        .flows
        .iter()
        .filter_map(|n| {
            let (s, left, ..) = extras.cones.get(*n)?;
            let (_, forward) = beside(*s, 0.0);
            let side = left.signum();
            Some((*n, [forward[1] * side, -forward[0] * side]))
        })
        .collect();
    valley.pour(&flows);
    let x0 = (min_x / CELL).floor() * CELL;
    let z0 = (min_z / CELL).floor() * CELL;
    let nx = ((max_x - x0) / CELL).ceil() as usize;
    let nz = ((max_z - z0) / CELL).ceil() as usize;
    // The nearest point of the road to each node, within NEAR_M.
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
    // The ground: the valley, brought to the road near it, level across
    // it and a little under it; a lake level, its banks sloping to it.
    // To the decimetre.
    let mut node_h = Vec::with_capacity((nx + 1) * (nz + 1));
    for j in 0..=nz {
        for i in 0..=nx {
            let (x, z) = (x0 + i as f32 * CELL, z0 + j as f32 * CELL);
            let side_h = valley.height(x, z);
            let mut h = match nearest[j * (nx + 1) + i] {
                // Under a skyway the ground is the city's.
                Some((k, d)) if !bridged(k) => {
                    let w = 1.0 - smoothstep(BENCH_M, NEAR_M, d);
                    side_h + (line[k][2] - UNDER_M - side_h) * w
                }
                _ => side_h,
            };
            // A crater keeps its own ground, but under the road on its
            // spur.
            let on_spur = nearest[j * (nx + 1) + i].is_some_and(|(_, d)| d < BENCH_M);
            if valley.in_crater(x, z) && !on_spur {
                h = side_h;
            }
            for lake in &lakes {
                let out = lake.outside(x, z);
                if out <= 0.0 {
                    h = lake.level;
                } else if out < BANK_M {
                    let bank = lake.level + 1.0;
                    h = bank + (h - bank) * smoothstep(0.0, BANK_M, out);
                }
            }
            node_h.push((h * 10.0).round() / 10.0);
        }
    }
    carve(&mut node_h, &line, (x0, z0, nx, nz));
    let mut heights = Vec::with_capacity(node_h.len() * 2);
    for h in &node_h {
        heights.extend_from_slice(&((h * 10.0).round() as i16).to_le_bytes());
    }
    // What grows, by how high above the valley's floor it is; ice up
    // high, the lakes' water.
    let mut cover = Vec::with_capacity(nx * nz);
    let mut detail = Vec::with_capacity(nx * nz);
    let mut trees: Vec<Value> = Vec::new();
    let mut species: Vec<u8> = Vec::new();
    for j in 0..nz {
        for i in 0..nx {
            let (x, z) = (x0 + (i as f32 + 0.5) * CELL, z0 + (j as f32 + 0.5) * CELL);
            let corner = |di: usize, dj: usize| node_h[(j + dj) * (nx + 1) + i + di];
            let h = corner(0, 0);
            let road_x = valley.at(-z).0;
            let above = h - valley.floor(x, z);
            let wild = noise(x, z, 260.0, 15);
            let treeline = 170.0 + 50.0 * noise(x, z, 500.0, 16);
            let lake = lakes.iter().find(|lake| {
                [(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|(di, dj)| {
                    lake.outside(x0 + (i + di) as f32 * CELL, z0 + (j + dj) as f32 * CELL) <= 0.0
                })
            });
            let steep = {
                let across =
                    (corner(1, 0) - corner(0, 0) + corner(1, 1) - corner(0, 1)) / (2.0 * CELL);
                let down =
                    (corner(0, 1) - corner(0, 0) + corner(1, 1) - corner(1, 0)) / (2.0 * CELL);
                across.hypot(down)
            };
            let icy = land.glacier_m.is_some_and(|from| {
                base + h > from + 40.0 * noise(x, z, 350.0, 21)
                    && (x - road_x).abs() > ICE_OFF_M
                    && steep < ICE_STEEPEST
            });
            let green = oasis.is_some_and(|(middle, _)| {
                ((x - middle[0]).powi(2) + (z - middle[1]).powi(2)).sqrt()
                    < OASIS_M * (0.8 + 0.3 * noise(x, z, 60.0, 34))
            });
            let (code, tint) = if let Some(lake) = lake {
                (WATER, lake.tint)
            } else if land.terrain == Terrain::Desert {
                // The oasis' green; the tables' red sandstone where it
                // stands steep; the dunes' sand, the reg's.
                if green {
                    (if wild > 0.2 { 5 } else { 0 }, 0)
                } else if steep > 1.0 {
                    (ROCK, SANDSTONE_DARK)
                } else if steep > 0.45 {
                    (ROCK, SANDSTONE)
                } else if valley.on_top(x, z) {
                    // A table's top: sand blown onto it, the rock between.
                    if noise(x, z, 70.0, 36) > -0.15 {
                        (SAND, REG)
                    } else {
                        (ROCK, SANDSTONE)
                    }
                } else if above > 3.0 {
                    (
                        SAND,
                        if valley.dune_at(x, z) > 0.8 {
                            DUNE_LEE
                        } else {
                            DUNE
                        },
                    )
                } else {
                    (SAND, REG)
                }
            } else if land.terrain == Terrain::City {
                // Paved squares, the parks' grass and trees; meadows round
                // the city.
                match frame(x, z) {
                    Some((k, left))
                        if k as f32 * STEP > CITY_FROM_M - 150.0 && left.abs() < CITY_OUT_M =>
                    {
                        if !park(k, left) {
                            (5, PLAZA)
                        } else if wild < -0.1 {
                            (3, 0)
                        } else {
                            (0, 0)
                        }
                    }
                    _ if wild > 0.35 => (3, 0),
                    _ => (2, 0),
                }
            } else if land.terrain == Terrain::Volcano {
                // Lava where it is out, its crust round it; the cones'
                // cinders; vines in the ash by the village; old flows,
                // pines and scrub on the flank, ash between.
                if valley.in_lava(x, z) {
                    (ROCK, LAVA)
                } else if valley.crusted(x, z) || steep > 1.0 {
                    (ROCK, BASALT)
                } else if valley.on_cone(x, z, h) {
                    (SAND, CINDER)
                } else if -z < VOLCANO_VILLAGE_M && above.abs() < 25.0 {
                    if wild > 0.1 { (11, 0) } else { (10, 0) }
                } else if wild > 0.25 {
                    (ROCK, OLD_FLOW)
                } else if -z > length * 0.7 {
                    // Up the cone: ash and cinders, nothing grows.
                    if wild < -0.3 {
                        (SAND, CINDER)
                    } else {
                        (SAND, ASH)
                    }
                } else if wild < -0.3 && above < 120.0 && -z < length * 0.55 {
                    (3, 0)
                } else if wild < -0.05 && -z < length * 0.55 {
                    (10, 0)
                } else {
                    (SAND, ASH)
                }
            } else if icy {
                (ROCK, ICE)
            } else if above < 12.0 {
                // Meadows and grass.
                (if wild > 0.35 { 0 } else { 2 }, 0)
            } else if above < treeline {
                if wild > 0.55 { (2, 0) } else { (3, 2) }
            } else if above < treeline + 90.0 {
                if wild > 0.1 { (10, 0) } else { (2, 0) }
            } else if wild > -0.2 {
                (ROCK, 0)
            } else {
                (2, 0)
            };
            cover.push(code);
            let shade = (dice(i as i32, j as i32, 18) * 15.0) as u8;
            detail.push(tint | (shade << 4));
            let close = nearest[j * (nx + 1) + i].is_some_and(|(_, d)| d < TREES_M + CELL);
            if code == 3 && close {
                for n in 0..2u32 {
                    if n == 1 && dice(i as i32, j as i32, 19) < 0.5 {
                        continue;
                    }
                    // A volcano's pines stand apart.
                    if land.terrain == Terrain::Volcano
                        && (n == 1 || dice(i as i32, j as i32, 22) < 0.55)
                    {
                        continue;
                    }
                    let tx = x + (dice(i as i32, j as i32, 20 + n) - 0.5) * CELL * 0.9;
                    let tz = z + (dice(i as i32, j as i32, 30 + n) - 0.5) * CELL * 0.9;
                    let Some((_, d)) = near.of(tx, tz, TREES_M) else {
                        continue;
                    };
                    if d < TREES_OFF_M {
                        continue;
                    }
                    let tall = 12.0 + 13.0 * dice(i as i32, j as i32, 40 + n);
                    let round = |v: f32| (v * 10.0).round() / 10.0;
                    let broadleaf = land.terrain == Terrain::City;
                    let kind = if broadleaf {
                        Tree::BROADLEAF
                    } else {
                        Tree::CONIFER
                    };
                    trees.push(json!([round(tx), round(tz), round(tall), kind]));
                    // Larches the higher up, firs the lower.
                    let higher = smoothstep(0.0, 150.0, above);
                    let larch =
                        dice(i as i32, j as i32, 50 + n) < land.larches * (0.6 + 0.8 * higher);
                    species.push(if broadleaf {
                        PARK_TREES[(dice(i as i32, j as i32, 23) * 3.0) as usize % 3]
                    } else if land.terrain == Terrain::Volcano {
                        PINE
                    } else if larch {
                        LARCH
                    } else {
                        FIR
                    });
                }
            }
        }
    }
    // The oasis' palms: round its pool and along the road through it.
    if let Some((middle, s)) = oasis {
        let mut k = 0;
        while trees.len() < 4000 && k < 400 {
            k += 1;
            let a = dice(k, 1, 60) * std::f32::consts::TAU;
            let r = OASIS_M * dice(k, 2, 61).sqrt();
            let (tx, tz) = (middle[0] + a.cos() * r, middle[1] + a.sin() * r);
            let by_a_house = |d: f32| {
                [90.0f32, 125.0, 160.0, 330.0, 365.0, 400.0, 440.0, 480.0]
                    .iter()
                    .enumerate()
                    .any(|(n, s)| {
                        let left = if n % 2 == 0 { 13.0 } else { -13.0 };
                        let (house, _) = beside(*s, left);
                        (house[0] - tx).hypot(house[1] - tz) < d
                    })
            };
            if near.of(tx, tz, 9.0).is_some()
                || lakes.iter().any(|lake| lake.outside(tx, tz) < 2.0)
                || by_a_house(11.0)
            {
                continue;
            }
            if dice(k, 3, 62) > 0.45 {
                continue;
            }
            let tall = 9.0 + 8.0 * dice(k, 4, 63);
            let round = |v: f32| (v * 10.0).round() / 10.0;
            trees.push(json!([round(tx), round(tz), round(tall), PALM_KIND]));
            species.push(DATE_PALM);
        }
        let _ = s;
    }
    let engine = base64::engine::general_purpose::STANDARD;
    let round2 = |p: [f32; 2]| [(p[0] * 10.0).round() / 10.0, (p[1] * 10.0).round() / 10.0];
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
    let at = |s: f32, left: f32| round2(beside(s, left).0);
    // A village or a hamlet at the start, a refuge at the end.
    let mut buildings: Vec<Value> = Vec::new();
    let houses: &[f32] = if land.terrain == Terrain::City {
        &[]
    } else if land.terrain == Terrain::Desert {
        &[90.0, 125.0, 160.0, 330.0, 365.0, 400.0, 440.0, 480.0]
    } else if extras.village.is_some() {
        &[60.0, 105.0, 150.0, 200.0, 245.0, 290.0, 340.0]
    } else {
        &[40.0, 90.0, 140.0, 190.0]
    };
    for (n, s) in houses.iter().enumerate() {
        let left = if n % 2 == 0 { 13.0 } else { -13.0 };
        let (middle, forward) = beside(*s, left);
        buildings.push(json!([
            Building::HOUSE,
            6.0 + (n % 3) as f32,
            rectangle(middle, forward, 11.0, 8.0)
        ]));
    }
    let mut landmarks: Vec<Value> = Vec::new();
    if extras.village.is_some() && land.terrain != Terrain::Desert {
        let (chapel, forward) = beside(180.0, 30.0);
        buildings.push(json!([
            Building::CHAPEL,
            7.0,
            rectangle(chapel, forward, 14.0, 8.0)
        ]));
        landmarks.push(json!({ "kind": "steeple", "x": round2(chapel)[0], "z": round2(chapel)[1], "height": 18.0 }));
    }
    let city = land.terrain == Terrain::City;
    if !city {
        let (refuge, forward) = beside(length - 40.0, 17.0);
        buildings.push(json!([
            Building::HOUSE,
            5.0,
            rectangle(refuge, forward, 14.0, 9.0)
        ]));
    }
    let mut pois: Vec<Value> =
        vec![json!({ "kind": "water", "x": at(120.0, -8.0)[0], "z": at(120.0, -8.0)[1] })];
    if !city {
        pois.push(json!({ "kind": "bench", "x": at(length - 60.0, -9.0)[0], "z": at(length - 60.0, -9.0)[1] }));
    }
    let top = base + line.last().map_or(0.0, |p| p[2]);
    if let Some((col, refuge_name)) = extras.col {
        let front = at(length - 40.0, 11.5);
        pois.push(json!({ "kind": "cafe", "x": front[0], "z": front[1], "name": refuge_name }));
        let sign = at(length - 8.0, -6.0);
        pois.push(json!({ "kind": "col", "x": sign[0], "z": sign[1], "name": col, "number": top.round() as u32 }));
    }
    let mut km = 1;
    while !city && (km as f32) * 1000.0 < length - 50.0 {
        let p = at(km as f32 * 1000.0, -5.5);
        pois.push(json!({ "kind": "marker", "x": p[0], "z": p[1], "name": "L 12", "number": km }));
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
    let signs: Vec<Value> = extras
        .village
        .map(|village| json!({ "at": 30.0, "name": village }))
        .into_iter()
        .collect();
    let mut file = json!({
        "format": crate::FORMAT,
        "name": name,
        "country": LISTENBOURG,
        "closed": false,
        "length": length,
        "climb": (climb * 10.0).round() / 10.0,
        "base": base,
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
        "tree_species": species,
        "landmarks": landmarks,
        "signs": signs,
        "pois": pois,
    });
    if extras.session {
        file["session"] = json!(true);
    }
    if let Some(line) = land.snowline {
        file["snowline"] = json!(line);
    }
    if land.terrain == Terrain::Volcano {
        // Its weather, houses of basalt under roofs of tiles, and where
        // the fumaroles smoke: in the crater and on the cones' rims.
        file["climate"] = json!("mediterranean");
        file["normals"] = json!({
            "station": "Aschenbach",
            "temperature": GLUT_NORMALS.map(|(t, _)| t),
            "rain_days": GLUT_NORMALS.map(|(_, r)| r),
            "low": GLUT_NORMALS.map(|(t, _)| t - 5.0),
            "high": GLUT_NORMALS.map(|(t, _)| t + 5.0),
        });
        let count = file["buildings"].as_array().map_or(0, Vec::len);
        file["styles"] = json!(vec![BASALT_HOUSE; count]);
        file["roof_shapes"] = json!(vec![ALONG_ROOF; count]);
        file["roofs"] = json!(vec![TERRACOTTA; count]);
        let mut vents: Vec<[f32; 2]> = Vec::new();
        if let Some(c) = valley.crater {
            // On the far side of the crater, not in the eyes of whoever
            // stands on its rim at the road's end.
            let end = line[line.len() - 1];
            let far = (c.middle[1] - end[1]).atan2(c.middle[0] - end[0]);
            for a in [-0.9f32, -0.3, 0.35, 1.0] {
                let (a, r) = (far + a, c.crater * 0.85);
                vents.push(round2([
                    c.middle[0] + a.cos() * r,
                    c.middle[1] + a.sin() * r,
                ]));
            }
        }
        for c in valley.cones.iter().step_by(2) {
            vents.push(round2([c.middle[0] + c.crater * 0.9, c.middle[1]]));
        }
        file["vents"] = json!(vents);
    }
    if let Some(from) = skyway {
        // The city: its avenues and streets, its towers, the skyway over
        // it all, the Tour Lumen at its end, its weather.
        let (roads, towers) = city_of(&line, &near, length, &beside, &park, road_y);
        file["roads"] = json!(roads);
        file["towers"] = json!(towers);
        file["bridges"] = json!([{
            "from": from,
            "to": line.len() - 1,
            "style": "skyway",
            "name": name,
        }]);
        file["widths"] = json!([[0, 7.0]]);
        file["hour"] = json!(LUMEN_HOUR);
        file["normals"] = json!({
            "station": "Lumenstadt",
            "temperature": LUMEN_NORMALS.map(|(t, _)| t),
            "rain_days": LUMEN_NORMALS.map(|(_, r)| r),
            "low": LUMEN_NORMALS.map(|(t, _)| t - 4.0),
            "high": LUMEN_NORMALS.map(|(t, _)| t + 4.0),
        });
    }
    if land.terrain == Terrain::Desert {
        // Its weather, and houses of earth under roof terraces.
        file["climate"] = json!("desert");
        file["normals"] = json!({
            "station": "Palmenau",
            "temperature": ERG_NORMALS.map(|(t, _)| t),
            "rain_days": ERG_NORMALS.map(|(_, r)| r),
            "low": ERG_NORMALS.map(|(t, _)| t - 9.0),
            "high": ERG_NORMALS.map(|(t, _)| t + 9.0),
        });
        let count = file["buildings"].as_array().map_or(0, Vec::len);
        file["styles"] = json!(vec![EARTH_HOUSE; count]);
        file["roof_shapes"] = json!(vec![FLAT_ROOF; count]);
        file["roofs"] = json!(vec![0xb98a62; count]);
    }
    file.to_string()
}

/// A city's avenues along its road and streets across it (ways, as a file
/// says them), and its towers of glass on the blocks between, none on a
/// street nor near the road, taller further on; the tower named `top` at
/// the road's end, its roof as high as the road there.
fn city_of(
    line: &[[f32; 3]],
    near: &Nearest<'_>,
    length: f32,
    beside: &dyn Fn(f32, f32) -> ([f32; 2], [f32; 2]),
    park: &dyn Fn(usize, f32) -> bool,
    road_y: impl Fn(f32) -> f32,
) -> (Vec<Value>, Vec<Value>) {
    let round = |v: f32| (v * 10.0).round() / 10.0;
    let at = |s: f32, left: f32| beside(s, left).0.map(round);
    let last = length - 120.0;
    let mut roads = Vec::new();
    for off in AVENUES_M {
        for side in [-1.0f32, 1.0] {
            let mut s = CITY_FROM_M - 150.0;
            let mut points = Vec::new();
            while s <= last {
                points.push(at(s, side * off));
                s += 40.0;
            }
            roads.push(json!({ "kind": 0, "width": 12.0, "lanes": 2, "street": true, "speed": 40.0, "points": points }));
        }
    }
    let first = (CITY_FROM_M / STREETS_APART_M).ceil() as i32;
    let mut block = first;
    while (block as f32) * STREETS_APART_M <= last {
        let s = block as f32 * STREETS_APART_M;
        let points = [at(s, -CITY_OUT_M), at(s, 0.0), at(s, CITY_OUT_M)];
        roads.push(json!({ "kind": 0, "width": 9.0, "lanes": 2, "street": true, "speed": 30.0, "points": points }));
        block += 1;
    }
    // The towers, block by block, side by side, band by band.
    let bands = [
        (TOWER_OFF_ROAD_M, AVENUES_M[0] - TOWER_OFF_STREET_M),
        (
            AVENUES_M[0] + TOWER_OFF_STREET_M,
            AVENUES_M[1] - TOWER_OFF_STREET_M,
        ),
        (AVENUES_M[1] + TOWER_OFF_STREET_M, CITY_OUT_M),
    ];
    let mut placed: Vec<([f32; 2], f32)> = Vec::new();
    let mut towers = Vec::new();
    for block in first..((last / STREETS_APART_M) as i32) {
        let s0 = block as f32 * STREETS_APART_M;
        for (n, (low, high)) in bands.iter().enumerate() {
            for side in [-1.0f32, 1.0] {
                let seed = block * 8 + n as i32 * 2 + i32::from(side > 0.0);
                let k = (((s0 + STREETS_APART_M / 2.0) / STEP) as usize).min(line.len() - 1);
                if park(k, side * (low + high) / 2.0) {
                    continue;
                }
                for t in 0..(1 + (dice(seed, 0, 42) * 2.6) as i32) {
                    let (w, d) = (
                        24.0 + 20.0 * dice(seed, t, 45),
                        24.0 + 20.0 * dice(seed, t, 46),
                    );
                    let reach = w.max(d) * 0.72;
                    let margin = TOWER_OFF_STREET_M + reach;
                    let s =
                        s0 + margin + dice(seed, t, 43) * (STREETS_APART_M - 2.0 * margin).max(0.0);
                    let off = low + reach + dice(seed, t, 44) * (high - low - 2.0 * reach).max(0.0);
                    let (middle, forward) = beside(s, side * off);
                    if near
                        .of(middle[0], middle[1], TOWER_OFF_ROAD_M + reach)
                        .is_some()
                        || placed.iter().any(|(p, r)| {
                            (p[0] - middle[0]).hypot(p[1] - middle[1]) < r + reach + 6.0
                        })
                    {
                        continue;
                    }
                    // Taller towards the end, a few far taller.
                    let on = s / length;
                    let tall = 35.0 + (60.0 + 110.0 * on) * dice(seed, t, 47).powi(2);
                    let look = (dice(seed, t, 48) * LOOKS as f32).floor();
                    let turn = forward[1].atan2(forward[0]);
                    placed.push((middle, reach));
                    towers.push(json!([
                        round(middle[0]),
                        round(middle[1]),
                        round(w),
                        round(d),
                        round(tall),
                        (turn * 1000.0).round() / 1000.0,
                        look
                    ]));
                }
            }
        }
    }
    // The Tour Lumen, the road's end on its roof.
    let (end, forward) = beside(length, 0.0);
    let middle = [end[0] + forward[0] * 31.0, end[1] + forward[1] * 31.0];
    towers.push(json!([
        round(middle[0]),
        round(middle[1]),
        60.0,
        60.0,
        round(road_y(length) - 0.4),
        (forward[1].atan2(forward[0]) * 1000.0).round() / 1000.0,
        LUMEN_LOOK
    ]));
    (roads, towers)
}

/// The lands a session's road may be made in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Landscape {
    /// The valleys of the mountains ([`VALLEY`]).
    #[default]
    Mountains,
    /// The Grand Erg's dunes and tables ([`ERG`]).
    Desert,
    /// The Monts Brûlés' flanks and cones ([`VOLCANO`]).
    Volcano,
    /// Over Lumenstadt, on a skyway ([`CITY`]).
    City,
}

impl Landscape {
    pub const ALL: [Landscape; 4] = [Self::Mountains, Self::Desert, Self::Volcano, Self::City];

    /// What names it in a file's name.
    pub fn tag(self) -> &'static str {
        match self {
            Self::Mountains => "mountains",
            Self::Desert => "desert",
            Self::Volcano => "volcano",
            Self::City => "city",
        }
    }
}

/// The road of a session as a file the game reads: `name`d, the grade of
/// each step of [`STEP_M`] metres along it, winding as `seed` says, in
/// the land chosen.
pub fn session_road(name: &str, grades: &[f32], seed: u32, land: Landscape) -> String {
    let length = grades.len() as f32 * STEP;
    // So many things, every so far along it, from half that, on one side
    // then the other.
    let every = |apart: f32| -> Vec<(f32, f32)> {
        let mut at = Vec::new();
        let (mut s, mut side) = (apart / 2.0, if seed.is_multiple_of(2) { 1.0 } else { -1.0 });
        while s < length - 300.0 {
            at.push((s, side));
            side = -side;
            s += apart;
        }
        at
    };
    let extras = |lakes, mesas, cones, flows, city| Extras {
        village: None,
        col: None,
        lakes,
        oasis: None,
        mesas,
        cones,
        flows,
        crater: None,
        city,
        session: true,
    };
    match land {
        Landscape::Mountains => {
            // A lake where the road runs flat along it.
            let flat_at = |s: f32| {
                let from = ((s - LAKE_ALONG_M) / STEP).max(0.0) as usize;
                let to = (((s + LAKE_ALONG_M) / STEP) as usize).min(grades.len());
                from < to && grades[from..to].iter().all(|g| g.abs() < 0.012)
            };
            let lakes = VALLEY
                .lakes_every_m
                .map(|apart| {
                    every(apart)
                        .into_iter()
                        .filter_map(|(s, side)| {
                            (0..40)
                                .map(|k| s + k as f32 * 100.0)
                                .find(|s| *s < length && flat_at(*s))
                                .map(|flat| (flat, side))
                        })
                        .collect()
                })
                .unwrap_or_default();
            made(
                name,
                grades,
                seed,
                VALLEY,
                extras(lakes, Vec::new(), Vec::new(), Vec::new(), None),
            )
        }
        Landscape::Desert => {
            // A table of sandstone every few kilometres, off the road.
            let mesas = every(3_500.0)
                .into_iter()
                .map(|(s, side)| (s, side * 620.0, 260.0, 120.0))
                .collect();
            made(
                name,
                grades,
                seed,
                ERG,
                extras(Vec::new(), mesas, Vec::new(), Vec::new(), None),
            )
        }
        Landscape::Volcano => {
            // A cone of cinders every few kilometres, every other one
            // pouring its lava.
            let cones: Vec<(f32, f32, f32, f32)> = every(3_000.0)
                .into_iter()
                .map(|(s, side)| (s, side * 560.0, 75.0, 125.0))
                .collect();
            let flows = (0..cones.len()).step_by(2).collect();
            made(
                name,
                grades,
                seed,
                VOLCANO,
                extras(Vec::new(), Vec::new(), cones, flows, None),
            )
        }
        Landscape::City => made(
            name,
            grades,
            seed,
            CITY,
            extras(
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Some(SKYWAY_FROM_M),
            ),
        ),
    }
}

/// The Col du Firn, the col under the Firnenhorn and its glacier, from
/// the village of Lärchenwald: a route of Listenbourg's, the same file
/// every time.
pub const FIRN_NAME: &str = "Col du Firn";
pub const FIRN_VILLAGE: &str = "Lärchenwald";
pub const FIRN_REFUGE: &str = "Refuge du Firnenhorn";
/// Changed whenever what the Col du Firn's file holds changes.
pub const FIRN_VERSION: u32 = 1;
/// Its grade kilometre by kilometre after the village's.
const FIRN_GRADES: [f32; 15] = [
    0.065, 0.072, 0.08, 0.075, 0.068, 0.055, 0.015, 0.07, 0.078, 0.085, 0.09, 0.082, 0.075, 0.07,
    0.065,
];
/// The village's grade and length, and the col's flat at the top.
const FIRN_VILLAGE_M: f32 = 600.0;
const FIRN_TOP_M: f32 = 300.0;

/// Its grade every [`STEP_M`] metres.
fn firn_grades() -> Vec<f32> {
    let mut grades: Vec<f32> = Vec::new();
    grades.extend(std::iter::repeat_n(0.015, (FIRN_VILLAGE_M / STEP) as usize));
    for g in FIRN_GRADES {
        grades.extend(std::iter::repeat_n(g, (1000.0 / STEP) as usize));
    }
    grades.extend(std::iter::repeat_n(0.005, (FIRN_TOP_M / STEP) as usize));
    // From one grade to the next over some thirty metres.
    for k in 1..grades.len() {
        let prev = grades[k - 1];
        grades[k] = grades[k].clamp(prev - 0.002, prev + 0.002);
    }
    grades
}

pub fn col_du_firn() -> String {
    let grades = firn_grades();
    made(
        FIRN_NAME,
        &grades,
        31,
        FIRN,
        Extras {
            village: Some(FIRN_VILLAGE),
            col: Some((FIRN_NAME, FIRN_REFUGE)),
            // By the seventh kilometre's flat.
            lakes: vec![(FIRN_VILLAGE_M + 6500.0, 1.0)],
            oasis: None,
            mesas: Vec::new(),
            cones: Vec::new(),
            flows: Vec::new(),
            crater: None,
            city: None,
            session: false,
        },
    )
}

/// The Grand Erg: from the oasis of Palmenau across the dunes to the
/// Tables de Rotfels, onto the top of the last: a route of Listenbourg's,
/// the same file every time.
pub const ERG_NAME: &str = "Le Grand Erg";
pub const ERG_VILLAGE: &str = "Palmenau";
pub const ERG_TOP: &str = "Tables de Rotfels";
pub const ERG_BELVEDERE: &str = "Belvédère de Rotfels";
/// Changed whenever what the Grand Erg's file holds changes.
pub const ERG_VERSION: u32 = 1;
/// Its lengths: across the erg, then up the table.
const ERG_ACROSS_M: f32 = 25_000.0;
const ERG_CLIMB_M: f32 = 3_000.0;
const ERG_TOP_M: f32 = 300.0;

/// Its grade every [`STEP_M`] metres.
fn erg_grades() -> Vec<f32> {
    let mut grades: Vec<f32> = Vec::new();
    // Rolling across the erg, from dune to dune, a little up on the whole.
    let across = (ERG_ACROSS_M / STEP) as usize;
    for k in 0..across {
        let s = k as f32 * STEP;
        let calm = smoothstep(0.0, 600.0, s);
        grades.push(
            calm * (0.022 * (std::f32::consts::TAU * s / 1500.0).sin()
                + 0.012 * (std::f32::consts::TAU * s / 4100.0).sin()
                + 0.004),
        );
    }
    // Up the side of the last table, then on its top.
    grades.extend(std::iter::repeat_n(0.062, (ERG_CLIMB_M / STEP) as usize));
    grades.extend(std::iter::repeat_n(0.004, (ERG_TOP_M / STEP) as usize));
    for k in 1..grades.len() {
        let prev = grades[k - 1];
        grades[k] = grades[k].clamp(prev - 0.002, prev + 0.002);
    }
    grades
}

pub fn grand_erg() -> String {
    let grades = erg_grades();
    // The last table stands as high as the road's top: the road climbs
    // into it up a valley of its own.
    let length = grades.len() as f32 * STEP;
    let heights: Vec<f32> = grades
        .iter()
        .scan(0.0f32, |y, g| {
            *y += g * STEP;
            Some(*y)
        })
        .collect();
    let last_s = length - 700.0;
    let last_high = heights[heights.len() - 1] - heights[(last_s / STEP) as usize] - 1.0;
    made(
        ERG_NAME,
        &grades,
        57,
        ERG,
        Extras {
            village: Some(ERG_VILLAGE),
            col: Some((ERG_TOP, ERG_BELVEDERE)),
            lakes: Vec::new(),
            oasis: Some(250.0),
            mesas: vec![
                (3_000.0, 520.0, 260.0, 140.0),
                (6_500.0, -480.0, 320.0, 120.0),
                (10_000.0, 560.0, 300.0, 160.0),
                (13_500.0, -520.0, 280.0, 130.0),
                (17_000.0, 500.0, 340.0, 150.0),
                (20_500.0, -560.0, 260.0, 120.0),
                (23_500.0, 540.0, 300.0, 140.0),
                // The last: the road comes onto its top.
                (last_s, 0.0, 1100.0, last_high),
            ],
            cones: Vec::new(),
            flows: Vec::new(),
            crater: None,
            city: None,
            session: false,
        },
    )
}

/// The Glutberg: from Aschenbach among its vines up the volcano's flank,
/// past cones of cinders and a flow of lava, to the rim of its crater and
/// its lava lake: a route of the Monts Brûlés, the same file every time.
pub const GLUT_NAME: &str = "Le Glutberg";
pub const GLUT_VILLAGE: &str = "Aschenbach";
pub const GLUT_TOP: &str = "Cratère du Glutberg";
pub const GLUT_REFUGE: &str = "Refuge du Glutberg";
/// Changed whenever what the Glutberg's file holds changes.
pub const GLUT_VERSION: u32 = 1;

/// Its grade every [`STEP_M`] metres.
fn glut_grades() -> Vec<f32> {
    // Gently through the vines, then up the flank, rolling, steeper up
    // the cone, and level along the rim.
    let mut grades: Vec<f32> = Vec::new();
    let mut add = |metres: f32, grade: &dyn Fn(f32) -> f32| {
        for k in 0..(metres / STEP) as usize {
            grades.push(grade(k as f32 * STEP));
        }
    };
    add(2_500.0, &|_| 0.02);
    add(11_500.0, &|s| {
        0.052 + 0.016 * (std::f32::consts::TAU * s / 2300.0).sin()
    });
    add(5_500.0, &|_| 0.08);
    add(300.0, &|_| 0.008);
    for k in 1..grades.len() {
        let prev = grades[k - 1];
        grades[k] = grades[k].clamp(prev - 0.002, prev + 0.002);
    }
    grades
}

pub fn le_glutberg() -> String {
    let grades = glut_grades();
    made(
        GLUT_NAME,
        &grades,
        73,
        VOLCANO,
        Extras {
            village: Some(GLUT_VILLAGE),
            col: Some((GLUT_TOP, GLUT_REFUGE)),
            lakes: Vec::new(),
            oasis: None,
            mesas: Vec::new(),
            cones: vec![
                (3_600.0, 520.0, 70.0, 110.0),
                (6_400.0, -580.0, 95.0, 150.0),
                (9_100.0, 560.0, 60.0, 95.0),
                (11_600.0, -520.0, 80.0, 125.0),
                (14_200.0, 600.0, 70.0, 120.0),
            ],
            flows: vec![1, 3],
            crater: Some(230.0),
            city: None,
            session: false,
        },
    )
}

/// La Voie céleste: a road in the sky across Lumenstadt, from its south
/// up onto the roof of the Tour Lumen: a route of Listenbourg's, the same
/// file every time.
pub const LUMEN_NAME: &str = "La Voie céleste";
pub const LUMEN_CITY: &str = "Lumenstadt";
/// Changed whenever what the Voie céleste's file holds changes.
pub const LUMEN_VERSION: u32 = 2;
/// The hour a ride over Lumenstadt starts at: at night, its neon lit.
const LUMEN_HOUR: f32 = 21.5;
/// Where the skyway leaves the ground, metres along.
const SKYWAY_FROM_M: f32 = 240.0;

/// Its grade every [`STEP_M`] metres.
fn lumen_grades() -> Vec<f32> {
    // Up onto the skyway, rolling over the city, then up to the tower.
    let mut grades: Vec<f32> = Vec::new();
    let mut add = |metres: f32, grade: &dyn Fn(f32) -> f32| {
        for k in 0..(metres / STEP) as usize {
            grades.push(grade(k as f32 * STEP));
        }
    };
    add(560.0, &|_| 0.06);
    add(18_940.0, &|s| {
        0.003
            + 0.016 * (std::f32::consts::TAU * s / 2600.0).sin()
            + 0.007 * (std::f32::consts::TAU * s / 950.0).sin()
    });
    add(2_300.0, &|_| 0.048);
    add(200.0, &|_| 0.0);
    for k in 1..grades.len() {
        let prev = grades[k - 1];
        grades[k] = grades[k].clamp(prev - 0.002, prev + 0.002);
    }
    grades
}

pub fn la_voie_celeste() -> String {
    let grades = lumen_grades();
    made(
        LUMEN_NAME,
        &grades,
        91,
        CITY,
        Extras {
            village: Some(LUMEN_CITY),
            col: None,
            lakes: Vec::new(),
            oasis: None,
            mesas: Vec::new(),
            cones: Vec::new(),
            flows: Vec::new(),
            crater: None,
            city: Some(SKYWAY_FROM_M),
            session: false,
        },
    )
}

/// Listenbourg's roads made here, by name and length, metres: what names
/// their rooms (`rustine_net::ride::route_room`) without making them.
pub fn roads() -> [(&'static str, f32); 4] {
    let long = |grades: Vec<f32>| grades.len() as f32 * STEP;
    [
        (FIRN_NAME, long(firn_grades())),
        (ERG_NAME, long(erg_grades())),
        (GLUT_NAME, long(glut_grades())),
        (LUMEN_NAME, long(lumen_grades())),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Route;

    /// Ten minutes flat, a climb of three kilometres at 6 %, its descent,
    /// and the flat again.
    fn grades() -> Vec<f32> {
        let mut g = vec![0.0; 1500];
        g.extend(vec![0.06; 750]);
        g.extend(vec![-0.04; 750]);
        g.extend(vec![0.0; 1000]);
        g
    }

    #[test]
    fn a_session_s_road_is_made_in_every_land() {
        for land in [Landscape::Desert, Landscape::Volcano, Landscape::City] {
            let made = session_road("Route de la séance", &grades(), 7, land);
            let route = Route::parse(&made).unwrap();
            assert!(route.session, "{land:?}");
            assert!((route.length - 4000.0 * STEP).abs() < 1.0, "{land:?}");
            let climate = route.climate;
            match land {
                Landscape::Desert => assert_eq!(climate, crate::Climate::Desert),
                Landscape::Volcano => assert!(!route.vents.is_empty()),
                Landscape::City => {
                    assert_eq!(route.bridges.len(), 1);
                    assert!(!route.towers.is_empty());
                }
                Landscape::Mountains => {}
            }
            // Nowhere does the ground stand above the road.
            for p in route.line.iter().step_by(5) {
                assert!(route.grid.height(p[0], p[1]) <= p[2] - 0.05, "{land:?}");
            }
        }
    }

    #[test]
    fn the_road_climbs_and_falls_as_its_profile_says() {
        let made = session_road("Route de la séance", &grades(), 7, Landscape::Mountains);
        let route = Route::parse(&made).unwrap();
        assert!(route.session);
        assert!(!route.closed);
        assert_eq!(route.country.as_deref(), Some(LISTENBOURG));
        assert!((route.length - 4000.0 * STEP).abs() < 1.0);
        // The grade where the profile says, the ends of its pieces left out.
        for (s, want) in [
            (3000.0, 0.0),
            (7500.0, 0.06),
            (10_500.0, -0.04),
            (14_000.0, 0.0),
        ] {
            let grade = route.along(s).grade;
            assert!((grade - want).abs() < 0.004, "{grade} at {s} m");
        }
        assert!((route.climb - 180.0).abs() < 2.0, "{}", route.climb);
        // It never turns back: ever north.
        assert!(route.line.windows(2).all(|w| w[1][1] < w[0][1]));
        // Nowhere does the ground stand above the road.
        for (k, p) in route.line.iter().enumerate().step_by(3) {
            let ground = route.grid.height(p[0], p[1]);
            assert!(ground <= p[2] - 0.05, "{ground} over {} at point {k}", p[2]);
        }
        assert!(!route.trees.is_empty());
        // The same every time; another seed, another valley.
        assert_eq!(
            session_road("Route de la séance", &grades(), 7, Landscape::Mountains),
            made
        );
        assert_ne!(
            session_road("Route de la séance", &grades(), 8, Landscape::Mountains),
            made
        );
        // Larches among the firs; snow up high in summer.
        assert_eq!(route.species.len(), route.trees.len());
        assert!(route.species.contains(&crate::Species::Larch));
        assert_eq!(route.snowline, VALLEY.snowline);
    }

    #[test]
    fn the_col_du_firn_climbs_to_its_glacier() {
        let made = col_du_firn();
        let route = Route::parse(&made).unwrap();
        assert_eq!(route.name, FIRN_NAME);
        assert!(!route.session && !route.closed);
        assert!(
            (15_900.0..15_950.0).contains(&route.length),
            "{}",
            route.length
        );
        // Some 1 070 m up, to some 2 370 m.
        assert!((1040.0..1100.0).contains(&route.climb), "{}", route.climb);
        let top = route.base + route.line.last().unwrap()[2];
        assert!((2340.0..2400.0).contains(&top), "{top}");
        // It never goes down.
        let mut s = 20.0;
        while s < f64::from(route.length) - 20.0 {
            assert!(route.along(s).grade >= 0.0, "down at {s} m");
            s += 25.0;
        }
        // Its lake, level; its glacier.
        let g = &route.grid;
        let (mut water, mut ice) = (Vec::new(), 0);
        for j in 0..g.nz {
            for i in 0..g.nx {
                match g.cover(i, j) {
                    (crate::Cover::Water, tint, _) => {
                        assert_eq!(tint, GLACIAL);
                        water.push(g.node(i, j));
                    }
                    (crate::Cover::Rock, ICE, _) => ice += 1,
                    _ => {}
                }
            }
        }
        assert!(water.len() > 50, "{}", water.len());
        assert!(water.iter().all(|h| (h - water[0]).abs() < 0.05));
        assert!(ice > 500, "{ice}");
        // Nowhere does the ground stand above the road.
        for (k, p) in route.line.iter().enumerate().step_by(3) {
            let ground = route.grid.height(p[0], p[1]);
            assert!(ground <= p[2] - 0.05, "{ground} over {} at point {k}", p[2]);
        }
        assert!(
            route
                .pois
                .iter()
                .any(|p| p.name.as_deref() == Some(FIRN_REFUGE))
        );
        assert_eq!(col_du_firn(), made);
    }

    #[test]
    fn the_grand_erg_crosses_the_dunes_to_its_table() {
        let made = grand_erg();
        let route = Route::parse(&made).unwrap();
        assert_eq!(route.name, ERG_NAME);
        assert_eq!(route.climate, crate::Climate::Desert);
        assert!(route.normals.is_some() && route.snowline.is_none());
        assert!(
            (28_200.0..28_400.0).contains(&route.length),
            "{}",
            route.length
        );
        // Its last kilometres up the table, then flat on its top.
        let climb = route.along(f64::from(route.length) - 1500.0).grade;
        assert!((climb - 0.062).abs() < 0.003, "{climb}");
        // Palms at the oasis, its pool, the dunes' sand, the tables' rock.
        let palms = route
            .species
            .iter()
            .filter(|s| **s == crate::Species::DatePalm)
            .count();
        assert!(palms > 30, "{palms}");
        let g = &route.grid;
        let (mut pool, mut dunes, mut rock) = (0, 0, 0);
        for j in 0..g.nz {
            for i in 0..g.nx {
                match g.cover(i, j) {
                    (crate::Cover::Water, 0, _) => pool += 1,
                    (crate::Cover::Sand, DUNE, _) => dunes += 1,
                    (crate::Cover::Rock, SANDSTONE | SANDSTONE_DARK, _) => rock += 1,
                    _ => {}
                }
            }
        }
        assert!(
            pool > 5 && dunes > 10_000 && rock > 2_000,
            "{pool} {dunes} {rock}"
        );
        // Its houses of earth, under roof terraces.
        assert!(route.buildings.len() >= 8);
        // Nowhere does the ground stand above the road.
        for (k, p) in route.line.iter().enumerate().step_by(3) {
            let ground = route.grid.height(p[0], p[1]);
            assert!(ground <= p[2] - 0.05, "{ground} over {} at point {k}", p[2]);
        }
        assert_eq!(grand_erg(), made);
    }

    #[test]
    fn the_glutberg_climbs_its_flank_to_the_crater() {
        let made = le_glutberg();
        let route = Route::parse(&made).unwrap();
        assert_eq!(route.name, GLUT_NAME);
        assert!(
            (19_700.0..19_900.0).contains(&route.length),
            "{}",
            route.length
        );
        assert!((950.0..1_150.0).contains(&route.climb), "{}", route.climb);
        assert!(route.vents.len() >= 6, "{:?}", route.vents);
        // Lava in its crater and its flows, cinders, ash, basalt.
        let g = &route.grid;
        let (mut lava, mut cinders, mut ash) = (0, 0, 0);
        for j in 0..g.nz {
            for i in 0..g.nx {
                match g.cover(i, j) {
                    (crate::Cover::Rock, LAVA, _) => lava += 1,
                    (crate::Cover::Sand, CINDER, _) => cinders += 1,
                    (crate::Cover::Sand, ASH, _) => ash += 1,
                    _ => {}
                }
            }
        }
        assert!(
            lava > 150 && cinders > 1_000 && ash > 10_000,
            "{lava} {cinders} {ash}"
        );
        // The road's end on the rim: the crater falls away beyond it.
        let end = route.line[route.line.len() - 1];
        let (dx, dz) = (
            end[0] - route.line[route.line.len() - 20][0],
            end[1] - route.line[route.line.len() - 20][1],
        );
        let run = dx.hypot(dz);
        let inside = route
            .grid
            .height(end[0] + dx / run * 200.0, end[1] + dz / run * 200.0);
        assert!(inside < end[2] - 20.0, "{inside} under {}", end[2]);
        // Beside the road on the flank, the ground is as high as the road.
        let mid = route.line[route.line.len() / 2];
        let beside = route.grid.height(mid[0] + 300.0, mid[1]);
        assert!((beside - mid[2]).abs() < 60.0, "{beside} beside {}", mid[2]);
        // Nowhere does the ground stand above the road.
        for (k, p) in route.line.iter().enumerate().step_by(3) {
            let ground = route.grid.height(p[0], p[1]);
            assert!(ground <= p[2] - 0.05, "{ground} over {} at point {k}", p[2]);
        }
        assert_eq!(le_glutberg(), made);
    }

    #[test]
    fn the_voie_celeste_runs_in_the_sky_over_its_city() {
        let made = la_voie_celeste();
        let route = Route::parse(&made).unwrap();
        assert_eq!(route.name, LUMEN_NAME);
        assert!(
            (21_900.0..22_100.0).contains(&route.length),
            "{}",
            route.length
        );
        assert_eq!(route.bridges.len(), 1);
        assert_eq!(route.bridges[0].style, crate::BridgeStyle::Skyway);
        assert!(route.towers.len() > 200, "{}", route.towers.len());
        assert!(route.ways.len() > 50, "{}", route.ways.len());
        // High over the city all along, no tower on the road.
        for p in route.line.iter().skip(600).step_by(50) {
            let ground = route.grid.height(p[0], p[1]);
            assert!(p[2] - ground > 20.0, "{} over {ground}", p[2]);
        }
        let near = Nearest::new(&route.line);
        for t in &route.towers[..route.towers.len() - 1] {
            assert!(near.of(t.at[0], t.at[1], 35.0).is_none(), "{:?}", t.at);
        }
        // The Tour Lumen's roof as high as the road's end.
        let (end, lumen) = (
            route.line[route.line.len() - 1],
            route.towers[route.towers.len() - 1],
        );
        let roof = route.grid.height(lumen.at[0], lumen.at[1]) + lumen.height;
        assert!((roof - end[2]).abs() < 1.0, "{roof} {}", end[2]);
        assert_eq!(la_voie_celeste(), made);
    }

    #[test]
    fn the_roads_are_as_long_as_their_files_say() {
        for ((name, length), made) in
            roads()
                .iter()
                .zip([col_du_firn(), grand_erg(), le_glutberg(), la_voie_celeste()])
        {
            let route = Route::summary(&made).unwrap();
            assert_eq!(route.name, *name);
            assert_eq!(route.length, *length, "{name}");
        }
    }
}
