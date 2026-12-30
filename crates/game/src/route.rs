//! Riding a route: a real road, with its relief and its landscape
//! (`rustine_world`), drawn the way the rest of the game is: flat faces,
//! one colour each, a handful of meshes.
//!
//! Routes are files in the `routes` directory next to the game's
//! configuration; `--route FILE` rides one straight away.
//!
//! Here: what a route's world is built of, as meshes, and how routes are
//! found and named. Riding one, in whatever draws the game, is the
//! shell's (`crates/godot`'s `course.rs`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::{Quat, Vec2, Vec3};
use rustine_world::{
    Building, Climate, Cover, Grid, KERB_M, Line, MarkingKind, Mouth, Near, PAVEMENT_UP_M, Profile,
    ROAD_HALF_WIDTH, Rails, RoofShape, Route, SHOULDER_M, Species, Style, Surface, Tree, Way, Ways,
};
use tracing::{info, warn};

use crate::daylight::{EVENING, LATE};
use crate::geometry::{FlatMesh, mix, rgb, shining};
use crate::night::Nightscape;
use crate::prepare::Step;
use crate::season::{Look, Season};
use crate::shop::Hole;
use crate::solids::Solids;

/// Where a rider starts across the road, metres from its left edge: at
/// its right edge, where one stops, as close to it as one may ride.
pub const START_LINE_M: f32 = 2.0 * ROAD_HALF_WIDTH - EDGE_M;
/// How close to the edges a rider may go.
pub const EDGE_M: f32 = 0.5;
/// The lines a rider may keep to across the road `distance` metres from
/// its start, in metres from the left edge of a paved road: from the left
/// of what the road is there to its right. A track is narrower than a
/// road, and a path narrower still.
pub fn lines(route: &Route, distance: f64) -> (f32, f32) {
    let half = route.half_width(distance);
    let edge = EDGE_M.min(half * 0.4);
    (ROAD_HALF_WIDTH - half + edge, ROAD_HALF_WIDTH + half - edge)
}
/// How far the corners of a house drawn as a box may stand from its real
/// outline.
pub const BOX_SLACK_M: f32 = 0.9;
/// How far inside its wall the ridge a slope rises to has to be, metres.
const RIDGE_IN_M: f32 = 0.2;
// A rider starts on the road, right of its middle.
const _: () =
    assert!(START_LINE_M > ROAD_HALF_WIDTH && START_LINE_M <= 2.0 * ROAD_HALF_WIDTH - EDGE_M);
/// The side of the squares the world is drawn in: what stands on those
/// out of sight is left out.
pub const TILE_M: f32 = 320.0;
/// How far from the road's middle what stands is kept for the cameras to
/// keep out of (`solids.rs`), metres: as far as they go from a rider.
const CAMERAS_REACH_M: f32 = 20.0;
/// The parts of a world that stand, which a camera keeps out of; not the
/// trees, which it goes through as through leaves, nor what lives, nor
/// what is no higher than the ground.
const STANDING: [&str; 13] = [
    "bridges",
    "tunnels",
    "railways",
    "cemeteries",
    "campsites",
    "walls",
    "waterworks",
    "fences",
    "roundabouts",
    "buildings",
    "towers",
    "boulders and trunks",
    "landmarks",
];
/// The terrain keeps its detail this close to the road, metres.
pub const NEAR_M: f32 = 420.0;
/// Trees get their full shape this close to the road.
pub const TREES_NEAR_M: f32 = 140.0;
/// How near the road a tree's trunk is in pieces, which bend in the wind
/// (further off it leans as one stick, which nobody tells apart), metres;
/// and how long a piece is.
const SUPPLE_M: f32 = 70.0;
const TRUNK_PIECE_M: f32 = 1.6;

/// The haze over a route, metres: clear up to the first, gone into the
/// sky's colour at the second.
pub const ROAD_HAZE_M: (f32, f32) = (350.0, 4200.0);

/// A route found on this computer.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub name: String,
    pub length_m: f32,
    pub climb_m: f32,
    /// The code of the country it is in, when its file says.
    pub country: Option<String>,
    /// How much of it is off the asphalt, from 0 to 1, when its file was
    /// read (a server's route says it once its overview is read).
    pub unpaved: Option<f32>,
    /// The member of the server whose track it was made of, as others see
    /// their name: a community route.
    pub author: Option<String>,
}

/// Where route files go: the `routes` directory next to the game's
/// configuration.
pub fn routes_dir() -> Option<PathBuf> {
    crate::folders::config().map(|dir| dir.join("routes"))
}

pub fn read(path: &Path) -> Result<Route, String> {
    let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    Route::parse(&json)
}

/// The file `--route` names: itself when it is one, else the route of the
/// routes directory called so, by its file (with or without what ends
/// it) or by its own name.
pub fn named(asked: &Path, found: &[Found]) -> PathBuf {
    if asked.is_file() {
        return asked.to_path_buf();
    }
    // A file's name, without what ends a route's.
    let short = |name: &str| {
        name.trim_end_matches(".json")
            .trim_end_matches(".route")
            .to_string()
    };
    let wanted = asked.to_string_lossy().to_lowercase();
    let is_it = |route: &&Found| {
        let file = route
            .path
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        short(&wanted) == short(&file) || wanted == route.name.to_lowercase()
    };
    // What names nothing is left as it is: reading it will say so.
    found
        .iter()
        .find(is_it)
        .map_or_else(|| asked.to_path_buf(), |route| route.path.clone())
}

/// The routes of a directory, sorted by file: only what a list shows of
/// each (the rest is read when it is ridden).
pub fn find(dir: &Path) -> Vec<Found> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    let started = std::time::Instant::now();
    let mut found = Vec::new();
    for path in files {
        let summary = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|json| Route::summary(&json));
        match summary {
            Ok(route) => found.push(Found {
                path,
                unpaved: Some(route.unpaved()),
                name: route.name,
                length_m: route.length,
                climb_m: route.climb,
                country: route.country,
                author: None,
            }),
            Err(e) => warn!("route {}: {e}", path.display()),
        }
    }
    info!(
        "{} route(s) in {}, listed in {} ms",
        found.len(),
        dir.display(),
        started.elapsed().as_millis()
    );
    found
}

/// A number between 0 and 1 from two integers: the same every time.
pub fn chance(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca6b) ^ 0x5275_7374;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

pub fn brighten(color: [f32; 4], by: f32) -> [f32; 4] {
    [color[0] * by, color[1] * by, color[2] * by, color[3]]
}

/// How far a point is from the road, roughly: to the nearest of a few of
/// its points.
pub struct Nearness(Vec<Vec2>);

impl Nearness {
    pub(crate) fn of(route: &Route) -> Self {
        Self(
            route
                .line
                .iter()
                .step_by(8)
                .map(|p| Vec2::new(p[0], p[1]))
                .collect(),
        )
    }

    pub(crate) fn within(&self, x: f32, z: f32, metres: f32) -> bool {
        let here = Vec2::new(x, z);
        self.0
            .iter()
            .any(|p| p.distance_squared(here) < metres * metres)
    }
}

/// The road's middle line, to tell exactly how far from it a point is:
/// for what stands close to the road.
pub struct Corridor {
    points: Vec<Vec2>,
    /// The height of the road at each point.
    heights: Vec<f32>,
    closed: bool,
    /// The segments that pass through each square of ground.
    squares: HashMap<(i32, i32), Vec<u32>>,
}

impl Corridor {
    /// The side of a square; also how far the distance is known.
    const SQUARE_M: f32 = 16.0;

    fn square(p: Vec2) -> (i32, i32) {
        (
            (p.x / Self::SQUARE_M).floor() as i32,
            (p.y / Self::SQUARE_M).floor() as i32,
        )
    }

    pub fn of(route: &Route) -> Self {
        let points: Vec<Vec2> = route.line.iter().map(|p| Vec2::new(p[0], p[1])).collect();
        let mut corridor = Self {
            points,
            heights: route.line.iter().map(|p| p[2]).collect(),
            closed: route.closed,
            squares: HashMap::new(),
        };
        for k in 0..corridor.segments() {
            let (a, b) = corridor.segment(k);
            let (from, to) = (Self::square(a.min(b)), Self::square(a.max(b)));
            for i in from.0..=to.0 {
                for j in from.1..=to.1 {
                    corridor.squares.entry((i, j)).or_default().push(k as u32);
                }
            }
        }
        corridor
    }

    fn segments(&self) -> usize {
        if self.closed {
            self.points.len()
        } else {
            self.points.len().saturating_sub(1)
        }
    }

    fn segment(&self, k: usize) -> (Vec2, Vec2) {
        (self.points[k], self.points[(k + 1) % self.points.len()])
    }

    /// The distance from `p` to the road's middle line; `f32::MAX`
    /// further away than a square.
    pub(crate) fn distance(&self, p: Vec2) -> f32 {
        let (i, j) = Self::square(p);
        let mut nearest = f32::MAX;
        for di in -1..=1 {
            for dj in -1..=1 {
                for k in self.squares.get(&(i + di, j + dj)).into_iter().flatten() {
                    let (a, b) = self.segment(*k as usize);
                    nearest = nearest.min(to_segment(p, a, b));
                }
            }
        }
        nearest
    }

    /// How high the road's middle line is where it is nearest to `p`,
    /// when that is no further than `reach`.
    fn height_near(&self, p: Vec2, reach: f32) -> Option<f32> {
        let (i, j) = Self::square(p);
        let mut nearest: Option<(f32, f32)> = None;
        for di in -1..=1 {
            for dj in -1..=1 {
                for k in self.squares.get(&(i + di, j + dj)).into_iter().flatten() {
                    let k = *k as usize;
                    let (a, b) = self.segment(k);
                    let along = b - a;
                    let t = ((p - a).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0);
                    let away = p.distance(a + along * t);
                    if away <= reach && nearest.is_none_or(|(d, _)| away < d) {
                        let (ha, hb) =
                            (self.heights[k], self.heights[(k + 1) % self.heights.len()]);
                        nearest = Some((away, ha + (hb - ha) * t));
                    }
                }
            }
        }
        nearest.map(|(_, height)| height)
    }

    /// Whether `p` is on the road or its shoulders, or within `margin`
    /// of them.
    pub(crate) fn covers(&self, p: Vec2, margin: f32) -> bool {
        self.distance(p) < ROAD_HALF_WIDTH + SHOULDER_M + margin
    }

    /// The same for a wall from `a` to `b`, a metre at a time.
    fn covers_wall(&self, a: Vec2, b: Vec2, margin: f32) -> bool {
        let pieces = a.distance(b).ceil().max(1.0) as usize;
        (0..=pieces).any(|k| self.covers(a.lerp(b, k as f32 / pieces as f32), margin))
    }
}

/// The distance from `p` to the segment from `a` to `b`.
pub fn to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let along = b - a;
    let t = ((p - a).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + along * t)
}

/// The distance from `p` to an outline.
pub fn to_outline(outline: &[Vec2], p: Vec2) -> f32 {
    (0..outline.len())
        .map(|k| to_segment(p, outline[k], outline[(k + 1) % outline.len()]))
        .fold(f32::MAX, f32::min)
}

/// Twice the area of an outline, above zero when it turns against the
/// clock. Summed from its first corner: a route's points lie kilometres
/// from its origin, where the products of their coordinates are tens of
/// millions, which a `f32` keeps to a few units: summed from the origin,
/// a small house's area was off by square metres.
pub fn twice_area(outline: &[Vec2]) -> f32 {
    let Some(&origin) = outline.first() else {
        return 0.0;
    };
    (0..outline.len())
        .map(|k| (outline[k] - origin).perp_dot(outline[(k + 1) % outline.len()] - origin))
        .sum()
}

/// The middle of an outline: of its area.
pub fn middle_of(outline: &[Vec2]) -> Vec2 {
    // From its first corner: sums of small numbers.
    let origin = outline[0];
    let (mut sum, mut area) = (Vec2::ZERO, 0.0);
    for k in 0..outline.len() {
        let (a, c) = (
            outline[k] - origin,
            outline[(k + 1) % outline.len()] - origin,
        );
        let cross = a.perp_dot(c);
        sum += (a + c) * cross;
        area += cross;
    }
    if area.abs() < 1e-3 {
        outline.iter().sum::<Vec2>() / outline.len() as f32
    } else {
        origin + sum / (3.0 * area)
    }
}

/// The colour of a cell of ground, in summer.
pub fn ground_color(
    cover: Cover,
    tint: u8,
    shade: u8,
    i: usize,
    j: usize,
    climate: Climate,
) -> [f32; 4] {
    ground_color_in(cover, tint, shade, i, j, climate, Look::default())
}

/// The colour of a cell of ground, as the season has it: what grows, what
/// is ploughed, and in winter the snow when it lies.
pub fn ground_color_in(
    cover: Cover,
    tint: u8,
    shade: u8,
    i: usize,
    j: usize,
    climate: Climate,
    look: Look,
) -> [f32; 4] {
    let summer = summer_ground(cover, tint, climate);
    let base = if look.snow && !matches!(cover, Cover::Water | Cover::Rock | Cover::Sand) {
        // Snow, a little grey under the trees.
        if cover == Cover::Forest {
            0xdfe3e6
        } else {
            0xf0f2f4
        }
    } else if climate == Climate::Desert {
        // The same all year.
        summer
    } else if climate == Climate::Mediterranean {
        // Green in the wet months, straw in summer.
        let green = match look.season {
            Season::Summer => 0.0,
            Season::Autumn => 0.35,
            Season::Winter => 0.6,
            Season::Spring => 0.75,
        };
        let temperate =
            seasoned_ground(cover, tint, Season::Spring).unwrap_or(temperate_ground(cover, tint));
        to_hex(mix(rgb(summer), rgb(temperate), green))
    } else {
        seasoned_ground(cover, tint, look.season).unwrap_or(summer)
    };
    // A parcel has its own shade, and no two cells are quite the same.
    let parcel = 0.93 + f32::from(shade) / 15.0 * 0.14;
    let grain = 0.975 + chance(i as u32, j as u32) * 0.05;
    brighten(rgb(base), parcel * grain)
}

/// A water's tint that says a lake of a glacier's (`corridor.rs`), and a
/// rock's that says ice; their colours.
const GLACIAL: u8 = 2;
const ICE: u8 = 1;
const TURQUOISE: u32 = 0x3fa9b4;
const ICE_COLOUR: u32 = 0xd3e4ea;

/// How much lower than in summer the snow lies, metres, in each season.
fn snow_lower_m(season: Season) -> f32 {
    match season {
        Season::Summer => 0.0,
        Season::Autumn => 250.0,
        Season::Spring => 450.0,
        Season::Winter => 900.0,
    }
}

/// The colour a cell of a route's ground is drawn in, as the season has
/// it: what covers it (`ground_color_in`), under snow above the route's
/// snowline (lower out of summer, its edge ragged), but where it is as
/// steep as a cliff, bare rock, which neither grass nor snow holds to.
pub fn cell_color(route: &Route, look: Look, i: usize, j: usize) -> [f32; 4] {
    let g = &route.grid;
    let (cover, tint, shade) = g.cover(i, j);
    // A volcano's ground, a city's squares, as they are all year.
    if let Some(color) = crate::lava::ground(cover, tint).or(crate::tower::ground(cover, tint)) {
        return brighten(rgb(color), 0.93 + f32::from(shade) / 15.0 * 0.14);
    }
    let (nw, ne) = (g.node(i, j), g.node(i + 1, j));
    let (sw, se) = (g.node(i, j + 1), g.node(i + 1, j + 1));
    let high = route.snowline.is_some_and(|line| {
        let altitude = route.base + (nw + ne + sw + se) / 4.0;
        let ragged = (chance(i as u32 ^ 0x1ce, j as u32) - 0.5) * 80.0;
        altitude + ragged > line - snow_lower_m(look.season)
    });
    let covered = high && cover != Cover::Water && !(cover == Cover::Rock && tint == ICE);
    let look = if covered {
        Look { snow: true, ..look }
    } else {
        look
    };
    let cover = if covered && cover == Cover::Rock {
        // Snow lies on the rock that is not a cliff.
        Cover::Scrub
    } else {
        cover
    };
    let color = ground_color_in(cover, tint, shade, i, j, route.climate, look);
    if matches!(cover, Cover::Water | Cover::Sand) {
        return color;
    }
    let across = ((ne - nw) + (se - sw)) / (2.0 * g.cell);
    let down = ((sw - nw) + (se - ne)) / (2.0 * g.cell);
    let rocky = ((across.hypot(down) - CLIFF_FROM) / (CLIFF_TO - CLIFF_FROM)).clamp(0.0, 1.0);
    if rocky <= 0.0 {
        return color;
    }
    let rock = rgb(match route.climate {
        Climate::Desert => 0xa95a3c,
        Climate::Mediterranean => 0xbdb29c,
        Climate::Temperate => 0xaaa69c,
    });
    let grain = 0.94 + chance(i as u32 ^ 0x5bd1, j as u32) * 0.12;
    mix(color, brighten(rock, grain), rocky)
}

/// How steep the ground is (metres up a metre across, over a cell) where
/// it starts to show its rock, and where it is all rock: from some 42°
/// to 52°.
const CLIFF_FROM: f32 = 0.9;
const CLIFF_TO: f32 = 1.3;

/// A colour as the hexadecimal it came from: to mix colours of tables.
fn to_hex(color: [f32; 4]) -> u32 {
    let channel = |v: f32| -> u32 {
        let srgb = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (srgb.clamp(0.0, 1.0) * 255.0).round() as u32
    };
    (channel(color[0]) << 16) | (channel(color[1]) << 8) | channel(color[2])
}

/// The ground of a green country out of summer: none where summer's
/// holds (what does not change with the season).
fn seasoned_ground(cover: Cover, tint: u8, season: Season) -> Option<u32> {
    let color = match (season, cover) {
        (Season::Summer, _) => return None,
        // Spring: young crops, rapeseed in flower, fresh grass.
        (Season::Spring, Cover::Crop) => match tint {
            0 | 1 => 0x8fbf55,
            2 => 0xf0d53a,
            3 | 4 => 0x9c7d58,
            5 => 0xa48a5e,
            6 => 0x8fbf6a,
            _ => 0x92bd5a,
        },
        (Season::Spring, Cover::Meadow) => 0x86c058,
        (Season::Spring, Cover::Grass) => 0x92bf55,
        (Season::Spring, Cover::Orchard) => 0xb9c98e,
        (Season::Spring, Cover::Forest) => 0x4f7a3a,
        // Autumn: stubble and ploughed earth, ripe maize, a duller green.
        (Season::Autumn, Cover::Crop) => match tint {
            0 | 1 => 0xb8a06a,
            2 => 0x7f9e4a,
            3 => 0xc7a75a,
            4 => 0x6f8f45,
            5 => 0x7a6b4a,
            _ => 0x8b6e4e,
        },
        (Season::Autumn, Cover::Meadow) => 0x8ba352,
        (Season::Autumn, Cover::Grass) => 0x8fa452,
        (Season::Autumn, Cover::Forest) => 0x7a6a3c,
        (Season::Autumn, Cover::Vineyard) => 0xb39a46,
        (Season::Autumn, Cover::Orchard) => 0x9a9a52,
        // Winter: ploughed earth and a thin green, pale grass.
        (Season::Winter, Cover::Crop) => match tint {
            0 | 2 => 0x8a9a5e,
            _ => 0x7d6a52,
        },
        (Season::Winter, Cover::Meadow) => 0x8e9a62,
        (Season::Winter, Cover::Grass) => 0x96a067,
        (Season::Winter, Cover::Forest) => 0x6a5e46,
        (Season::Winter, Cover::Vineyard) => 0x8a7a5e,
        (Season::Winter, Cover::Orchard | Cover::Garden) => 0x8a8f66,
        _ => return None,
    };
    Some(color)
}

/// The desert's ground (`corridor.rs`'s Grand Erg): the dunes' sand, the
/// reg's paler gravel, the red sandstone of the tables, an oasis' green;
/// the same all year.
fn desert_ground(cover: Cover, tint: u8) -> u32 {
    match cover {
        Cover::Sand if tint == DUNE => 0xe2b36c,
        Cover::Sand if tint == DUNE_LEE => 0xc28f52,
        Cover::Sand if tint == REG => 0xd6c19a,
        Cover::Sand => 0xdcc48f,
        Cover::Rock if tint == SANDSTONE => 0xa65f42,
        Cover::Rock if tint == SANDSTONE_DARK => 0x8c4c35,
        Cover::Rock => 0xb99a7a,
        Cover::Water => 0x3f8fa8,
        Cover::Grass | Cover::Meadow | Cover::Garden => 0x6f9a4a,
        Cover::Orchard | Cover::Forest => 0x4f7a3c,
        Cover::Scrub => 0xb7a06a,
        _ => 0xd2b98c,
    }
}

/// A sand's tints that say a dune and the reg, a rock's the tables' red
/// sandstone (`corridor.rs`).
const DUNE: u8 = 1;
const REG: u8 = 2;
const DUNE_LEE: u8 = 3;
const SANDSTONE: u8 = 2;
const SANDSTONE_DARK: u8 = 3;

/// The ground in summer, as the game always had it.
fn summer_ground(cover: Cover, tint: u8, climate: Climate) -> u32 {
    if climate == Climate::Desert {
        return desert_ground(cover, tint);
    }
    if climate == Climate::Mediterranean {
        // In summer, when one rides there: what is not watered is straw.
        match cover {
            Cover::Grass if tint == 1 => 0x9a9a5c,
            Cover::Grass => 0xa9a763,
            Cover::Crop => match tint {
                0 => 0xd4c07a, // stubble
                4 => 0x7fa24a, // a watered garden
                _ => 0xc4b26b,
            },
            Cover::Meadow => 0xb5ad68,
            Cover::Forest => match tint {
                2 => 0x3f5f3a,
                1 => 0x4a6a3c,
                _ => 0x55733d,
            },
            Cover::Water if tint == GLACIAL => TURQUOISE,
            Cover::Water => 0x3f86b6,
            Cover::Garden => 0xcabf9f,
            Cover::Orchard => 0x9ea45c,
            Cover::Fallow => 0xb39d6a,
            Cover::Sport => 0x7fae52,
            Cover::Cemetery => 0xb5ad96,
            Cover::Scrub if tint == 1 => 0x7f8c52,
            Cover::Scrub => 0x8c9160,
            Cover::Vineyard => 0x8f9a50,
            Cover::Olives => 0xb3a672,
            Cover::Rock if tint == ICE => ICE_COLOUR,
            Cover::Rock => 0xb8ad98,
            Cover::Sand if tint == 1 => 0xcbbf9b,
            Cover::Sand => 0xe6d5a6,
        }
    } else {
        temperate_ground(cover, tint)
    }
}

/// The colours of a green country.
pub fn temperate_ground(cover: Cover, tint: u8) -> u32 {
    match cover {
        Cover::Grass if tint == 1 => 0x8f9a56,
        Cover::Grass => 0x8db250,
        Cover::Crop => match tint {
            0 => 0xa9b955, // wheat, still green
            1 => 0xcdbf63, // barley, turning
            2 => 0xe6c92c, // rapeseed in flower
            3 => 0xa98a5d, // maize, just up: mostly earth
            4 => 0x6d9a45, // beet
            5 => 0x8faa48, // sunflower
            6 => 0x8fb3c7, // flax in flower
            7 => 0x86aa4b, // peas and beans
            8 => 0x6a9b58, // alfalfa
            _ => 0xa6ae5d,
        },
        Cover::Meadow => 0x7fb04e,
        Cover::Forest => match tint {
            2 => 0x34583a,
            1 => 0x3f6539,
            _ => 0x4a7038,
        },
        Cover::Water if tint == GLACIAL => TURQUOISE,
        Cover::Water => 0x5b90b4,
        Cover::Garden => 0x93ad5c,
        Cover::Orchard => 0x86ad52,
        Cover::Fallow => 0x9c9d60,
        Cover::Sport => 0x6fb44c,
        Cover::Cemetery => 0xaaa790,
        Cover::Scrub => 0x7f9456,
        Cover::Vineyard => 0x86a04a,
        Cover::Olives => 0x9aa15f,
        Cover::Rock if tint == ICE => ICE_COLOUR,
        Cover::Rock => 0xa9a393,
        Cover::Sand => 0xdccb9a,
    }
}

/// The ground: every cell near the road, blocks of them further away.
///
/// What covers the ground is known cell by cell, and is drawn where the
/// file has it: a cell is two triangles of its own colour. Where the
/// edge of a field turns a corner, that corner of the cell goes to its
/// neighbours (`Grid::cut_corner`): the edge runs at an angle instead of
/// in steps.
///
/// Far from the road, a block of cells is one slab between its four
/// corners, where `slabs` allows. Where a slab lies against cells drawn
/// one by one, its side follows theirs, node by node: no gap is left
/// between the two, through which the underside of the country would
/// show.
///
/// Not where rays are traced: on triangles tens of metres wide, what the
/// engine works out of the light goes wrong, patches of a far hillside
/// turn black from one frame to the next, and what cleans the picture
/// drags them about. The whole country is then drawn cell by cell.
pub fn terrain(route: &Route, slabs: bool) -> FlatMesh {
    terrain_in(route, slabs, Look::default())
}

/// The ground as the season has it (`look`), its water in it.
pub fn terrain_in(route: &Route, slabs: bool, look: Look) -> FlatMesh {
    let (mut ground, water) = terrain_parts(route, slabs, look);
    ground.append(water);
    ground
}

/// The ground as the season has it (`look`), and apart its water (lakes,
/// rivers, the sea), which the game shell draws as water: shining, its
/// surface rippling.
pub fn terrain_parts(route: &Route, slabs: bool, look: Look) -> (FlatMesh, FlatMesh) {
    const BLOCK: usize = 4;
    let g = &route.grid;
    let near = Nearness::of(route);
    let (mut m, mut w) = (FlatMesh::new(), FlatMesh::new());
    let wet = |i: usize, j: usize| g.cover(i, j).0 == Cover::Water;
    // The blocks, and which are drawn as slabs.
    let (across, down) = (g.nx.div_ceil(BLOCK), g.nz.div_ceil(BLOCK));
    let slab: Vec<bool> = (0..across * down)
        .map(|k| {
            let (bi, bj) = (k % across * BLOCK, k / across * BLOCK);
            let (ei, ej) = ((bi + BLOCK).min(g.nx), (bj + BLOCK).min(g.nz));
            let (ci, cj) = ((bi + ei) / 2, (bj + ej) / 2);
            let (x, z) = (g.x0 + ci as f32 * g.cell, g.z0 + cj as f32 * g.cell);
            slabs && !near.within(x, z, NEAR_M)
        })
        .collect();
    // Whether the block next to one (so many blocks east, so many south)
    // is drawn cell by cell.
    let detailed = |bi: usize, bj: usize, east: isize, south: isize| {
        let (i, j) = ((bi / BLOCK) as isize + east, (bj / BLOCK) as isize + south);
        i >= 0
            && j >= 0
            && (i as usize) < across
            && (j as usize) < down
            && !slab[j as usize * across + i as usize]
    };
    let node = |i: usize, j: usize| {
        Vec3::new(
            g.x0 + i as f32 * g.cell,
            g.node(i, j),
            g.z0 + j as f32 * g.cell,
        )
    };
    let on_ground = |p: Vec3| Vec3::new(p.x, g.height(p.x, p.z), p.z);
    let color = |i: usize, j: usize| cell_color(route, look, i, j);
    let patch = |m: &mut FlatMesh, i0: usize, j0: usize, i1: usize, j1: usize, color: [f32; 4]| {
        let (nw, ne, se, sw) = (node(i0, j0), node(i1, j0), node(i1, j1), node(i0, j1));
        // Split the way `Grid::height` reads it.
        m.tri_facing(nw, ne, se, Vec3::Y, color);
        m.tri_facing(nw, se, sw, Vec3::Y, brighten(color, 0.985));
    };
    for bj in (0..g.nz).step_by(BLOCK) {
        for bi in (0..g.nx).step_by(BLOCK) {
            let (ei, ej) = ((bi + BLOCK).min(g.nx), (bj + BLOCK).min(g.nz));
            if slab[bj / BLOCK * across + bi / BLOCK] {
                let (ci, cj) = ((bi + ei) / 2, (bj + ej) / 2);
                let own = color(ci, cj);
                let m = if wet(ci, cj) { &mut w } else { &mut m };
                // Its sides, clockwise from the north one: which lie
                // against cells drawn one by one.
                let sides = [
                    detailed(bi, bj, 0, -1),
                    detailed(bi, bj, 1, 0),
                    detailed(bi, bj, 0, 1),
                    detailed(bi, bj, -1, 0),
                ];
                if sides.iter().all(|side| !side) {
                    patch(m, bi, bj, ei, ej, own);
                    continue;
                }
                // A fan from its middle to its rim: every node of the
                // sides that have neighbours in detail, the two ends of
                // the others.
                let mut rim: Vec<Vec3> = Vec::new();
                let corners = [(bi, bj), (ei, bj), (ei, ej), (bi, ej)];
                for (side, follows) in sides.into_iter().enumerate() {
                    let (from, to) = (corners[side], corners[(side + 1) % 4]);
                    let steps = if follows {
                        from.0.abs_diff(to.0).max(from.1.abs_diff(to.1))
                    } else {
                        1
                    };
                    for step in 0..steps {
                        let at = |a: usize, b: usize| {
                            if b >= a {
                                a + (b - a) * step / steps
                            } else {
                                a - (a - b) * step / steps
                            }
                        };
                        rim.push(node(at(from.0, to.0), at(from.1, to.1)));
                    }
                }
                let middle = node(ci, cj);
                for k in 0..rim.len() {
                    let shade = if k % 2 == 0 { 1.0 } else { 0.985 };
                    m.tri_facing(
                        middle,
                        rim[k],
                        rim[(k + 1) % rim.len()],
                        Vec3::Y,
                        brighten(own, shade),
                    );
                }
                continue;
            }
            for j in bj..ej {
                for i in bi..ei {
                    let own = color(i, j);
                    let cuts: [Option<(usize, usize)>; 4] =
                        std::array::from_fn(|corner| g.cut_corner(i, j, corner));
                    if g.steps(i, j) > 0 {
                        let theirs =
                            cuts.map(|cut| cut.map(|(oi, oj)| (color(oi, oj), wet(oi, oj))));
                        fine_cell([&mut m, &mut w], g, i, j, (own, wet(i, j)), theirs);
                        continue;
                    }
                    if cuts.iter().all(Option::is_none) {
                        patch(
                            if wet(i, j) { &mut w } else { &mut m },
                            i,
                            j,
                            i + 1,
                            j + 1,
                            own,
                        );
                        continue;
                    }
                    // The corners, clockwise from the north-west; the
                    // middle of the side that leaves each, and of the cell.
                    let corners =
                        [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(i, j)| node(i, j));
                    let middles: [Vec3; 4] = std::array::from_fn(|k| {
                        on_ground((corners[k] + corners[(k + 1) % 4]) / 2.0)
                    });
                    let middle = on_ground((corners[0] + corners[2]) / 2.0);
                    for k in 0..4 {
                        let (after, before) = (middles[k], middles[(k + 3) % 4]);
                        let mine = if wet(i, j) { &mut w } else { &mut m };
                        let Some((oi, oj)) = cuts[k] else {
                            mine.quad_facing(corners[k], after, middle, before, Vec3::Y, own);
                            continue;
                        };
                        let theirs = color(oi, oj);
                        if k % 2 == 0 {
                            // The cell's crease runs through this corner:
                            // both sides of the cut bend on it.
                            let on_crease = on_ground((after + before) / 2.0);
                            mine.tri_facing(after, middle, on_crease, Vec3::Y, own);
                            mine.tri_facing(on_crease, middle, before, Vec3::Y, own);
                            let other = if wet(oi, oj) { &mut w } else { &mut m };
                            other.tri_facing(corners[k], after, on_crease, Vec3::Y, theirs);
                            other.tri_facing(corners[k], on_crease, before, Vec3::Y, theirs);
                        } else {
                            mine.tri_facing(after, middle, before, Vec3::Y, own);
                            let other = if wet(oi, oj) { &mut w } else { &mut m };
                            other.tri_facing(corners[k], after, before, Vec3::Y, theirs);
                        }
                    }
                }
            }
        }
    }
    w.append(sea_beyond(route, look));
    // At a tunnel's mouth, the ground opens where its portal stands.
    crate::tunnel::open_the_ground(route, &mut m);
    crate::tunnel::open_the_ground(route, &mut w);
    (m, w)
}

/// How far beyond the edge of a route's world its sea goes on, metres:
/// past where the haze hides all.
pub const SEA_BEYOND_M: f32 = 6_000.0;
/// How many cells of a side of the world the sea meets, at least, for it
/// to go on beyond that side.
const SEA_SIDE_CELLS: usize = 10;

/// The sea beyond the edge of the world: where a cell on its edge is the
/// sea (water at the sea's level), the sea goes on out to the horizon,
/// from the nodes of that edge, in its colour.
pub fn sea_beyond(route: &Route, look: Look) -> FlatMesh {
    let g = &route.grid;
    let mut m = FlatMesh::new();
    if g.nx == 0 || g.nz == 0 {
        return m;
    }
    let sea = |i: usize, j: usize| {
        g.cover(i, j).0 == Cover::Water
            && g.node(i, j).min(g.node(i + 1, j + 1)) + route.base <= 1.5
    };
    let node = |i: usize, j: usize| {
        Vec3::new(
            g.x0 + i as f32 * g.cell,
            g.node(i, j),
            g.z0 + j as f32 * g.cell,
        )
    };
    let color = |i: usize, j: usize| {
        let (cover, tint, shade) = g.cover(i, j);
        ground_color_in(cover, tint, shade, i, j, route.climate, look)
    };
    let far = SEA_BEYOND_M;
    let (nx, nz) = (g.nx, g.nz);
    // A side the sea meets along SEA_SIDE_CELLS at least: not a pond nor a
    // lagoon at its edge.
    let sides = [
        (0..nx).filter(|&i| sea(i, 0)).count(),
        (0..nz).filter(|&j| sea(nx - 1, j)).count(),
        (0..nx).filter(|&i| sea(i, nz - 1)).count(),
        (0..nz).filter(|&j| sea(0, j)).count(),
    ]
    .map(|n| n >= SEA_SIDE_CELLS);
    let sea = |i: usize, j: usize| {
        sea(i, j)
            && ((j == 0 && sides[0])
                || (i == nx - 1 && sides[1])
                || (j == nz - 1 && sides[2])
                || (i == 0 && sides[3]))
    };
    // Each side: the cells along it, the nodes of each's outer side, and
    // which way is out.
    let mut out = |a: Vec3, b: Vec3, away: Vec3, color: [f32; 4]| {
        let (fa, fb) = (a + away * far, b + away * far);
        m.quad_facing(
            a,
            b,
            Vec3::new(fb.x, b.y, fb.z),
            Vec3::new(fa.x, a.y, fa.z),
            Vec3::Y,
            color,
        );
    };
    for i in 0..nx {
        if sea(i, 0) {
            out(node(i, 0), node(i + 1, 0), Vec3::NEG_Z, color(i, 0));
        }
        if sea(i, nz - 1) {
            out(node(i, nz), node(i + 1, nz), Vec3::Z, color(i, nz - 1));
        }
    }
    for j in 0..nz {
        if sea(0, j) {
            out(node(0, j), node(0, j + 1), Vec3::NEG_X, color(0, j));
        }
        if sea(nx - 1, j) {
            out(node(nx, j), node(nx, j + 1), Vec3::X, color(nx - 1, j));
        }
    }
    // And its corners, where the sea goes on along both sides.
    for (i, j, ni, nj, away, both) in [
        (0, 0, 0, 0, Vec3::new(-1.0, 0.0, -1.0), sides[3] && sides[0]),
        (
            nx - 1,
            0,
            nx,
            0,
            Vec3::new(1.0, 0.0, -1.0),
            sides[0] && sides[1],
        ),
        (
            nx - 1,
            nz - 1,
            nx,
            nz,
            Vec3::new(1.0, 0.0, 1.0),
            sides[1] && sides[2],
        ),
        (
            0,
            nz - 1,
            0,
            nz,
            Vec3::new(-1.0, 0.0, 1.0),
            sides[2] && sides[3],
        ),
    ] {
        if both && sea(i, j) {
            let corner = node(ni, nj);
            let (x, z) = (Vec3::new(away.x, 0.0, 0.0), Vec3::new(0.0, 0.0, away.z));
            m.quad_facing(
                corner,
                corner + x * far,
                corner + (x + z) * far,
                corner + z * far,
                Vec3::Y,
                color(i, j),
            );
        }
    }
    m
}

/// A cell of the ground cut finer near the road (`Grid::steps`): each of
/// its squares as two triangles, split as `Grid::height` reads them; a
/// corner that a cell beside it takes (`Grid::cut_corner`, `theirs` its
/// colour), cut off along the same line as in a cell of the grid's.
fn fine_cell(
    [ground, water]: [&mut FlatMesh; 2],
    g: &Grid,
    i: usize,
    j: usize,
    (own, own_wet): ([f32; 4], bool),
    theirs: [Option<([f32; 4], bool)>; 4],
) {
    let s = g.steps(i, j);
    let node = |a: usize, b: usize| {
        let (x, z) = g.fine_position(i, j, a, b);
        Vec3::new(x, g.fine_node(i, j, a, b), z)
    };
    let (west, north) = (g.x0 + i as f32 * g.cell, g.z0 + j as f32 * g.cell);
    // How far a point is out of the triangle a corner gives away: under
    // 0 inside it.
    let out_of = |corner: usize, p: Vec3| {
        let (u, v) = ((p.x - west) / g.cell, (p.z - north) / g.cell);
        let (du, dv) = match corner {
            0 => (u, v),
            1 => (1.0 - u, v),
            2 => (1.0 - u, 1.0 - v),
            _ => (u, 1.0 - v),
        };
        du + dv - 0.5
    };
    for b in 0..s {
        for a in 0..s {
            let (nw, ne, se, sw) = (
                node(a, b),
                node(a + 1, b),
                node(a + 1, b + 1),
                node(a, b + 1),
            );
            for (triangle, shade) in [(vec![nw, ne, se], 1.0), (vec![nw, se, sw], 0.985)] {
                let mut rest = triangle;
                for (corner, color) in theirs.iter().enumerate() {
                    let Some((color, wet)) = color else {
                        continue;
                    };
                    if rest.iter().all(|p| out_of(corner, *p) >= 0.0) {
                        continue;
                    }
                    let (inside, outside) = split(&rest, |p| out_of(corner, p));
                    let into = if *wet { &mut *water } else { &mut *ground };
                    fan(into, &inside, brighten(*color, shade));
                    rest = outside;
                }
                let into = if own_wet { &mut *water } else { &mut *ground };
                fan(into, &rest, brighten(own, shade));
            }
        }
    }
}

/// A flat polygon cut in two along where `side` changes sign: what is
/// under 0, and the rest.
fn split(polygon: &[Vec3], side: impl Fn(Vec3) -> f32) -> (Vec<Vec3>, Vec<Vec3>) {
    let (mut under, mut over) = (Vec::new(), Vec::new());
    for k in 0..polygon.len() {
        let (p, q) = (polygon[k], polygon[(k + 1) % polygon.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp < 0.0 {
            under.push(p);
        } else {
            over.push(p);
        }
        if (sp < 0.0) != (sq < 0.0) {
            let cut = p + (q - p) * (sp / (sp - sq));
            under.push(cut);
            over.push(cut);
        }
    }
    (under, over)
}

/// A flat convex polygon facing up, as triangles from its first corner.
fn fan(m: &mut FlatMesh, polygon: &[Vec3], color: [f32; 4]) {
    for k in 1..polygon.len().saturating_sub(1) {
        let (a, b, c) = (polygon[0], polygon[k], polygon[k + 1]);
        if (b - a).cross(c - a).length_squared() > 1e-10 {
            m.tri_facing(a, b, c, Vec3::Y, color);
        }
    }
}

/// A band along a line of points: from `from` to `to` metres to the right
/// of it (negative: to the left), `lift` above each point.
pub fn band(
    m: &mut FlatMesh,
    points: &[Vec3],
    closed: bool,
    from: f32,
    to: f32,
    lift: [f32; 2],
    color: impl Fn(usize) -> Option<[f32; 4]>,
) {
    band_by(m, points, closed, |_| (from, to), lift, color);
}

/// The same, as wide at each point as `across` says: from so far to so
/// far to the right of the line.
pub fn band_by(
    m: &mut FlatMesh,
    points: &[Vec3],
    closed: bool,
    across: impl Fn(usize) -> (f32, f32),
    lift: [f32; 2],
    color: impl Fn(usize) -> Option<[f32; 4]>,
) {
    let n = points.len();
    if n < 2 {
        return;
    }
    let edges = band_edges(points, closed, across, lift);
    let last = if closed { n } else { n - 1 };
    for k in 0..last {
        let Some(color) = color(k) else {
            continue;
        };
        let (a, b) = (edges[k], edges[(k + 1) % n]);
        m.quad_facing(a.0, a.1, b.1, b.0, Vec3::Y, color);
    }
}

/// The edges of a band at each point of its line: from so far to so far
/// to the right of it, at so much above it.
fn band_edges(
    points: &[Vec3],
    closed: bool,
    across: impl Fn(usize) -> (f32, f32),
    lift: [f32; 2],
) -> Vec<(Vec3, Vec3)> {
    let n = points.len();
    let side = |k: usize| {
        let before = if k == 0 {
            if closed { n - 1 } else { 0 }
        } else {
            k - 1
        };
        let after = if k + 1 == n {
            if closed { 0 } else { n - 1 }
        } else {
            k + 1
        };
        let along = (points[after] - points[before])
            .with_y(0.0)
            .normalize_or(Vec3::X);
        Vec3::new(-along.z, 0.0, along.x)
    };
    let mut edges: Vec<(Vec3, Vec3)> = (0..n)
        .map(|k| {
            let (right, (from, to)) = (side(k), across(k));
            (
                points[k] + right * from + Vec3::Y * lift[0],
                points[k] + right * to + Vec3::Y * lift[1],
            )
        })
        .collect();
    // Round a bend tighter than the band is far from the line, its inner
    // edge would go back on itself and the band fold over (two kerbs, two
    // pavements on each other): an edge that would go back stays where it
    // was until the bend is past.
    let held = |before: Vec3, here: Vec3, ahead: Vec3| {
        if (here - before).with_y(0.0).dot(ahead) < 0.0 {
            Vec3::new(before.x, here.y, before.z)
        } else {
            here
        }
    };
    for k in 1..n {
        let ahead = (points[k] - points[k - 1]).with_y(0.0);
        edges[k].0 = held(edges[k - 1].0, edges[k].0, ahead);
        edges[k].1 = held(edges[k - 1].1, edges[k].1, ahead);
    }
    edges
}

/// Where the route turns off a road whose lines go on along another way
/// (a road of two lanes that opens there), or comes onto one from a way
/// of its own (a path, a track, round a corner or alongside): there the
/// lines are that road's, going straight on, and the route's own stop
/// where its line leaves the road's (or start where it has come onto it)
/// rather than follow it round onto its track or path, or across the
/// road; and nobody gives way across the mouth of the road that goes on,
/// which has the right of way. True at the points of the route's line
/// left unpainted.
pub fn turning_off(route: &Route) -> Vec<bool> {
    // How far from the road's middle line the route's still is on it; and
    // within some ten degrees of a way, going along it.
    const ON_IT_M: f32 = 0.75;
    const STRAIGHT: f32 = 0.985;
    let n = route.line.len();
    let mut off = vec![false; n];
    if n < 4 {
        return off;
    }
    let step = route.step().max(0.5);
    let near = ((20.0 / step).round() as usize).max(1);
    let reach = ((30.0 / step).round() as usize).max(1);
    let lined = |k: usize| {
        let k = k.min(n - 1);
        route.surfaces[k.min(route.surfaces.len() - 1)] == Surface::Paved
            && route.profiles[k.min(route.profiles.len() - 1)] == Profile::Lined
    };
    // The way the route goes from `a` to `b`, on the ground.
    let going = |a: usize, b: usize| {
        let (p, q) = (route.line[a.min(n - 1)], route.line[b.min(n - 1)]);
        Vec2::new(q[0] - p[0], q[1] - p[1]).normalize_or_zero()
    };
    for mouth in &route.mouths {
        let way = &route.ways[mouth.way];
        let painted =
            way.kind == Way::ROAD && way.lanes.is_some_and(|lanes| lanes >= 2) && way.width >= 5.0;
        if !painted || way.heights.is_some() {
            continue;
        }
        let away = Vec2::from(mouth.away);
        let throat = Vec2::from(mouth.throat);
        // How far a point of the route is from the road's middle line,
        // carried on straight through the mouth.
        let aside = |k: usize| {
            let p = route.line[k];
            (Vec2::new(p[0], p[1]) - throat).perp_dot(away).abs()
        };
        let (a, b) = mouth.points;
        let before = going(a.saturating_sub(near), a);
        let after = going(b, b + near);
        // The road goes on ahead along the way, and the route leaves it:
        // round a corner, or onto what is no road of two lanes.
        let leaves = (a..(b + reach).min(n)).any(|k| !lined(k));
        if away.dot(before) > 0.8 && (leaves || away.dot(before) > after.dot(before) + 0.1) {
            // Up to its track or path; onto another road, through the
            // turn.
            off[a..=b.min(n - 1)].fill(true);
            let turning = |k: usize| leaves || k <= b || heading(route, k).dot(after) < STRAIGHT;
            for k in (a..(b + reach).min(n)).take_while(|k| lined(*k) && turning(*k)) {
                off[k] = true;
            }
            for k in (a.saturating_sub(reach)..a)
                .rev()
                .take_while(|k| lined(*k) && aside(*k) > ON_IT_M)
            {
                off[k] = true;
            }
        }
        // The road came along the way from behind, and the route comes
        // onto it there.
        let comes = (a.saturating_sub(reach)..=b.min(n - 1)).any(|k| !lined(k));
        if (-away).dot(after) > 0.8 && (comes || (-away).dot(after) > before.dot(after) + 0.1) {
            off[a..=b.min(n - 1)].fill(true);
            let turning = |k: usize| comes || k >= a || heading(route, k).dot(before) < STRAIGHT;
            for k in (a.saturating_sub(reach)..=b.min(n - 1))
                .rev()
                .take_while(|k| lined(*k) && turning(*k))
            {
                off[k] = true;
            }
            for k in (b + 1..(b + reach).min(n)).take_while(|k| lined(*k) && aside(*k) > ON_IT_M) {
                off[k] = true;
            }
        }
    }
    off
}

/// Where an asphalt road crosses the route's track or its stones, or the
/// route comes onto one from them (or leaves it for them), the road is
/// not cut by the route's band: its asphalt goes on across it, and from
/// it up to the route's own asphalt when that is near. A road that only
/// ends at a track leaves the track whole. For the segments of the
/// route's line this changes, which of their pieces (a metre or so long
/// each) are asphalt.
pub fn paved_across(route: &Route) -> HashMap<usize, Vec<bool>> {
    // Short of the route's own asphalt by no more than this, the band is
    // asphalt up to it.
    const FILL_M: f32 = 12.0;
    let mut found: HashMap<usize, Vec<bool>> = HashMap::new();
    let n = route.line.len();
    let segments = if route.closed { n } else { n.saturating_sub(1) };
    if segments == 0 || route.surfaces.is_empty() {
        return found;
    }
    let step = route.step().max(0.5);
    let pieces = step.ceil().max(1.0) as usize;
    let piece_m = step / pieces as f32;
    let paved = |k: usize| route.surfaces[k.min(route.surfaces.len() - 1)] == Surface::Paved;
    let reach = (FILL_M / step).ceil() as usize + 1;
    let asphalt_mouth = |mouth: &Mouth| {
        let way = &route.ways[mouth.way];
        way.kind == Way::ROAD && way.surface() == Surface::Paved && way.heights.is_none()
    };
    for mouth in route.mouths.iter().filter(|mouth| asphalt_mouth(mouth)) {
        let (a, b) = mouth.points;
        if (a.saturating_sub(1)..=(b + 1).min(segments - 1)).all(paved) {
            continue;
        }
        let way = &route.ways[mouth.way];
        let middle: Vec<Vec2> = way.points.iter().map(|p| Vec2::from(*p)).collect();
        let half = way.width / 2.0 + 0.3;
        let under = |p: Vec2| {
            middle
                .windows(2)
                .any(|pair| to_segment(p, pair[0], pair[1]) <= half)
        };
        // Each piece of the band around the mouth, in order along the
        // line: its segment, which piece of it, whether the route is
        // asphalt there already, and whether the road covers it.
        let mut marks: Vec<(usize, usize, bool, bool)> = Vec::new();
        for k in a.saturating_sub(reach)..=(b + reach).min(segments - 1) {
            let (p, q) = (route.line[k], route.line[(k + 1) % n]);
            let (p, q) = (Vec2::new(p[0], p[1]), Vec2::new(q[0], q[1]));
            for piece in 0..pieces {
                let t = (piece as f32 + 0.5) / pieces as f32;
                marks.push((k, piece, paved(k), !paved(k) && under(p.lerp(q, t))));
            }
        }
        let mut asphalt: Vec<bool> = marks.iter().map(|mark| mark.3).collect();
        let (Some(first), Some(last)) = (
            asphalt.iter().position(|under| *under),
            asphalt.iter().rposition(|under| *under),
        ) else {
            continue;
        };
        let mut turning = false;
        if let Some(next) = (last + 1..marks.len()).find(|i| marks[*i].2)
            && (next - last - 1) as f32 * piece_m <= FILL_M
        {
            asphalt[last + 1..next].fill(true);
            turning = true;
        }
        if let Some(before) = (0..first).rev().find(|i| marks[*i].2)
            && (first - before - 1) as f32 * piece_m <= FILL_M
        {
            asphalt[before + 1..first].fill(true);
            turning = true;
        }
        let crossing = mouth.across.is_some()
            || route.mouths.iter().any(|other| {
                other.side == -mouth.side
                    && asphalt_mouth(other)
                    && other.points.0 <= b + 1
                    && a <= other.points.1 + 1
            });
        if !turning && !crossing {
            continue;
        }
        for (mark, asphalt) in marks.iter().zip(asphalt) {
            if asphalt && !mark.2 {
                found.entry(mark.0).or_insert_with(|| vec![false; pieces])[mark.1] = true;
            }
        }
    }
    found
}

/// A band as `band_by` draws it, some of its segments in pieces of their
/// own colour (`pieces`: for those segments, a flag for each piece, which
/// `color` is given; `None` for a whole segment).
fn band_in_pieces(
    m: &mut FlatMesh,
    points: &[Vec3],
    closed: bool,
    across: impl Fn(usize) -> (f32, f32),
    lift: [f32; 2],
    pieces: &HashMap<usize, Vec<bool>>,
    color: impl Fn(usize, Option<bool>) -> Option<[f32; 4]>,
) {
    band_in_pieces_shaded(m, points, closed, across, lift, pieces, |k, flag| {
        color(k, flag).map(|c| [c; 4])
    });
}

/// The same, a colour at each corner of a segment (`Shade`), which a piece
/// of it takes as far along it as it is.
fn band_in_pieces_shaded(
    m: &mut FlatMesh,
    points: &[Vec3],
    closed: bool,
    across: impl Fn(usize) -> (f32, f32),
    lift: [f32; 2],
    pieces: &HashMap<usize, Vec<bool>>,
    color: impl Fn(usize, Option<bool>) -> Option<Shade>,
) {
    let n = points.len();
    if n < 2 {
        return;
    }
    let edges = band_edges(points, closed, across, lift);
    let last = if closed { n } else { n - 1 };
    for k in 0..last {
        let (a, b) = (edges[k], edges[(k + 1) % n]);
        let Some(flags) = pieces.get(&k) else {
            if let Some(shade) = color(k, None) {
                quad_shaded(m, [a.0, a.1, b.1, b.0], shade);
            }
            continue;
        };
        let count = flags.len() as f32;
        for (piece, flag) in flags.iter().enumerate() {
            let Some(shade) = color(k, Some(*flag)) else {
                continue;
            };
            let (from, to) = (piece as f32 / count, (piece + 1) as f32 / count);
            let (p, q) = (
                along_segment(a, b, shade, from),
                along_segment(a, b, shade, to),
            );
            quad_shaded(
                m,
                [p.0.0, p.1.0, q.1.0, q.0.0],
                [p.0.1, p.1.1, q.1.1, q.0.1],
            );
        }
    }
}

/// The colours at the four corners of a segment of a band: where it
/// starts, at its first edge then its second, then where it ends, at its
/// second edge then its first (the order its corners go round in).
type Shade = [[f32; 4]; 4];

/// The point of each edge of a band's segment `t` of the way along it,
/// from `a` to `b`, with its colour there.
#[allow(clippy::type_complexity)]
fn along_segment(
    a: (Vec3, Vec3),
    b: (Vec3, Vec3),
    shade: Shade,
    t: f32,
) -> ((Vec3, [f32; 4]), (Vec3, [f32; 4])) {
    (
        (a.0.lerp(b.0, t), mix(shade[0], shade[3], t)),
        (a.1.lerp(b.1, t), mix(shade[1], shade[2], t)),
    )
}

/// A quad facing up, a colour at each corner, split as `quad_facing`
/// splits it.
fn quad_shaded(m: &mut FlatMesh, corners: [Vec3; 4], shade: Shade) {
    let [a, b, c, d] = corners;
    m.tri_shaded([(a, shade[0]), (b, shade[1]), (c, shade[2])], Vec3::Y);
    m.tri_shaded([(a, shade[0]), (c, shade[2]), (d, shade[3])], Vec3::Y);
}

/// How far apart along the route's line two of its points are at least
/// for one to be on another stretch of its road, where the road comes by
/// again: back along the same street, onto it from another, across it.
const APART_M: f32 = 25.0;

/// The route's road where it comes by again. What lies beside one
/// stretch of it keeps off the carriageway of another: no kerb, pavement,
/// verge, bank nor line of one runs across the other's asphalt.
pub struct Again<'a> {
    route: &'a Route,
    points: Near<usize>,
    apart: usize,
    /// For each point of the line, whether another stretch passes near.
    near: Vec<bool>,
}

impl<'a> Again<'a> {
    pub fn of(route: &'a Route) -> Self {
        let mut points = Near::new();
        for (k, p) in route.line.iter().enumerate() {
            points.add(p[0], p[1], k);
        }
        let apart = (APART_M / route.step().max(0.5)).ceil() as usize;
        let mut again = Self {
            route,
            points,
            apart,
            near: Vec::new(),
        };
        again.near = (0..route.line.len())
            .map(|k| {
                let p = route.line[k];
                again.points.around(p[0], p[1]).any(|j| {
                    let q = route.line[j];
                    again.gap(k, j) > apart && (q[0] - p[0]).hypot(q[1] - p[1]) < 24.0
                })
            })
            .collect();
        again
    }

    /// How far apart two points of the line are, in points, the short way
    /// round a loop.
    fn gap(&self, k: usize, j: usize) -> usize {
        let d = k.abs_diff(j);
        if self.route.closed {
            d.min(self.route.line.len() - d)
        } else {
            d
        }
    }

    /// How far `p`, beside the road at point `k` of its line, is out of
    /// the carriageway of every other stretch of it about as high:
    /// negative within one.
    pub fn clear(&self, k: usize, p: Vec3) -> f32 {
        self.out_of(k, p, false)
    }

    /// The same for what lies on the road at point `k` (its lines): a
    /// stretch that runs along this one there is the same road, not
    /// another.
    pub fn clear_across(&self, k: usize, p: Vec3) -> f32 {
        self.out_of(k, p, true)
    }

    fn out_of(&self, k: usize, p: Vec3, across: bool) -> f32 {
        if !self.near.get(k).copied().unwrap_or(false) {
            return f32::INFINITY;
        }
        let route = self.route;
        let n = route.line.len();
        let mut clear = f32::INFINITY;
        for j in self.points.around(p.x, p.z) {
            let l = if j + 1 < n {
                j + 1
            } else if route.closed {
                0
            } else {
                continue;
            };
            if self.gap(k, j) <= self.apart || self.gap(k, l) <= self.apart {
                continue;
            }
            let (a, b) = (route.line[j], route.line[l]);
            let along = Vec2::new(b[0] - a[0], b[1] - a[1]);
            if across {
                let here = Vec2::new(route.line[k][0], route.line[k][1]);
                let (a, b) = (Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1]));
                let runs = along.normalize_or_zero().dot(heading(route, k)).abs();
                if runs > 0.95 && to_segment(here, a, b) < 1.0 {
                    continue;
                }
            }
            let from_a = Vec2::new(p.x - a[0], p.z - a[1]);
            let t = (from_a.dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0);
            // Not where one passes over the other.
            if (p.y - (a[2] + (b[2] - a[2]) * t)).abs() > 2.0 {
                continue;
            }
            let (from, to) = (route.half_width_at(j), route.half_width_at(l));
            clear = clear.min(from_a.distance(along * t) - (from + (to - from) * t));
        }
        clear
    }
}

/// A flat polygon facing up, but for what of it `clear` says lies where
/// it may not (negative there): that is cut away, and where `face` says
/// so, a face goes down from the cut by so much, in its colour.
fn fan_clear(
    m: &mut FlatMesh,
    polygon: &[Vec3],
    clear: &dyn Fn(Vec3) -> f32,
    color: [f32; 4],
    face: Option<(f32, [f32; 4])>,
) {
    let shaded: Vec<(Vec3, [f32; 4])> = polygon.iter().map(|p| (*p, color)).collect();
    fan_clear_shaded(m, &shaded, clear, face);
}

/// The same, a colour at each corner, blended across.
fn fan_clear_shaded(
    m: &mut FlatMesh,
    polygon: &[(Vec3, [f32; 4])],
    clear: &dyn Fn(Vec3) -> f32,
    face: Option<(f32, [f32; 4])>,
) {
    let sides: Vec<f32> = polygon.iter().map(|(p, _)| clear(*p)).collect();
    if sides.iter().all(|side| *side >= 0.0) {
        fan_shaded(m, polygon);
        return;
    }
    let (mut kept, mut cuts, mut gone) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..polygon.len() {
        let l = (k + 1) % polygon.len();
        let ((p, pc), (q, qc), sp, sq) = (polygon[k], polygon[l], sides[k], sides[l]);
        if sp >= 0.0 {
            kept.push((p, pc));
        } else {
            gone.push(p);
        }
        if (sp < 0.0) != (sq < 0.0) {
            let t = sp / (sp - sq);
            let cut = p + (q - p) * t;
            kept.push((cut, mix(pc, qc, t)));
            cuts.push(cut);
        }
    }
    if kept.len() < 3 {
        return;
    }
    fan_shaded(m, &kept);
    if let (Some((down, color)), [a, b]) = (face, cuts.as_slice()) {
        let away = gone.iter().copied().sum::<Vec3>() / gone.len().max(1) as f32 - (*a + *b) / 2.0;
        let down = Vec3::Y * down;
        m.quad_facing(*a, *b, *b - down, *a - down, away.with_y(0.0), color);
    }
}

/// A flat convex polygon facing up, a colour at each corner, as
/// triangles from its first corner (as `fan` cuts it).
fn fan_shaded(m: &mut FlatMesh, polygon: &[(Vec3, [f32; 4])]) {
    for k in 1..polygon.len().saturating_sub(1) {
        let (a, b, c) = (polygon[0], polygon[k], polygon[k + 1]);
        if (b.0 - a.0).cross(c.0 - a.0).length_squared() > 1e-10 {
            m.tri_shaded([a, b, c], Vec3::Y);
        }
    }
}

/// A band as `band_by` draws it, but for what of it lies on another
/// stretch of the route's road (`clear` at a point of the line and a
/// point of the band, `Again`), cut away along its edge; where
/// the band stands above the road (`face`: by how much, and its colour),
/// a face goes down from the cut.
#[allow(clippy::too_many_arguments)]
fn band_clear(
    m: &mut FlatMesh,
    points: &[Vec3],
    closed: bool,
    across: impl Fn(usize) -> (f32, f32),
    lift: [f32; 2],
    clear: impl Fn(usize, Vec3) -> f32,
    face: Option<(f32, [f32; 4])>,
    color: impl Fn(usize) -> Option<[f32; 4]>,
) {
    band_clear_shaded(m, points, closed, across, lift, clear, face, |k| {
        color(k).map(|c| [c; 4])
    });
}

/// The same, a colour at each corner of a segment (`Shade`), blended
/// across it.
#[allow(clippy::too_many_arguments)]
fn band_clear_shaded(
    m: &mut FlatMesh,
    points: &[Vec3],
    closed: bool,
    across: impl Fn(usize) -> (f32, f32),
    lift: [f32; 2],
    clear: impl Fn(usize, Vec3) -> f32,
    face: Option<(f32, [f32; 4])>,
    color: impl Fn(usize) -> Option<Shade>,
) {
    let n = points.len();
    if n < 2 {
        return;
    }
    let edges = band_edges(points, closed, across, lift);
    let last = if closed { n } else { n - 1 };
    // Pieces of a segment cut along the line, where it is cut at all, and
    // across it as many as keep each some forty centimetres wide: a kerb
    // that goes round is cut along its arc.
    const PIECES: usize = 8;
    for k in 0..last {
        let Some(shade) = color(k) else {
            continue;
        };
        let (a, b) = (edges[k], edges[(k + 1) % n]);
        let corners = [a.0, a.1, b.1, b.0];
        let clear = |p: Vec3| clear(k, p);
        if corners.iter().all(|c| clear(*c) > 0.5) {
            quad_shaded(m, corners, shade);
            continue;
        }
        let wide = a.0.distance(a.1).max(b.0.distance(b.1));
        let rows = ((wide / 0.4).ceil() as usize).clamp(1, 4);
        let at = |edge: ((Vec3, [f32; 4]), (Vec3, [f32; 4])), s: f32| {
            (edge.0.0.lerp(edge.1.0, s), mix(edge.0.1, edge.1.1, s))
        };
        for piece in 0..PIECES {
            let (p, q) = (
                along_segment(a, b, shade, piece as f32 / PIECES as f32),
                along_segment(a, b, shade, (piece + 1) as f32 / PIECES as f32),
            );
            for row in 0..rows {
                let (s, t) = (row as f32 / rows as f32, (row + 1) as f32 / rows as f32);
                fan_clear_shaded(m, &[at(p, s), at(p, t), at(q, t), at(q, s)], &clear, face);
            }
        }
    }
}

/// The road of the route, in summer.
pub fn road(route: &Route) -> FlatMesh {
    road_in(route, Look::default())
}

/// The road of the route, as wide as what it is and what it is made of.
/// Asphalt: two lanes between their lines and their shoulders; a single
/// lane, without a line; a street, between kerbs and pavements. Or
/// stones, or the earth of a track with grass in its middle, whose edges
/// fade into the ground beside it as the season has it (`look`).
pub fn road_in(route: &Route, look: Look) -> FlatMesh {
    let mut m = FlatMesh::new();
    let points: Vec<Vec3> = route
        .line
        .iter()
        .map(|p| Vec3::new(p[0], p[2], p[1]))
        .collect();
    // What the road is made of shines when wet, each as it does.
    let (asphalt, stones, earth) = (asphalt(), stones(), earth());
    let (verge, paint) = (rgb(VERGE), shining(rgb(0xe8e2d2), PAINT_SHINES));
    let (kerb, pavement) = (paving(KERB), paving(PAVEMENT));
    let grass = rgb(grass_of(route.climate));
    let half = |k: usize| route.half_width_at(k);
    let surface = |k: usize| route.surfaces[k.min(route.surfaces.len() - 1)];
    let kind = |k: usize| route.profiles[k.min(route.profiles.len() - 1)];
    let street = |k: usize| route.street_at(k);
    // A street has a kerb and a pavement, a bridge a kerb and a footway
    // up to its parapet (`bridge::deck`), and a tunnel a kerb and a
    // walkway up to its wall (`tunnel::tunnels`).
    let walkway = |k: usize| street(k) || route.on_bridge(k) || route.in_tunnel(k);
    // Where another road opens onto this one, from a point of the line
    // to the next: its mouth takes the place of what lies beside the
    // road and of the edge line (`ways` draws it). So does a track's or
    // a path's where the route is no asphalt.
    let open = |k: usize, side: f32| {
        // On a loop, a mouth up to its last point opens the way back to
        // its first.
        route
            .mouths
            .iter()
            .any(|mouth| mouth.side == side && opens(route, mouth) && opens_at(route, mouth, k))
    };
    // Where a road of asphalt comes into the route's street, the street's
    // kerb and pavement go on past its mouth, cut where its band comes
    // in, and go round into its edges (`Rounded`); the corners they leave
    // are asphalt.
    let paved = Past::of(route);
    let rounded: Vec<(&Mouth, Vec<Rounded>, Vec<Vec2>)> = paved
        .mouths
        .iter()
        .map(|(mouth, corners)| {
            let way = route.ways[mouth.way]
                .points
                .iter()
                .map(|p| Vec2::from(*p))
                .collect();
            (*mouth, corners.clone(), way)
        })
        .collect();
    let past = |k: usize, side: f32| paved.at(route, k, side);
    let cut = |p: Vec3| {
        let p = Vec2::new(p.x, p.z);
        let mut clear = f32::INFINITY;
        for (mouth, corners, way) in &rounded {
            let at = Vec2::from(mouth.at);
            if at.distance(p) > 20.0 {
                continue;
            }
            // Its band cuts the kerb on its own side of the road only: its
            // line goes on to the road's middle (`junction.rs`), and in a
            // bend would reach the far side's.
            if (p - at).dot(Vec2::from(mouth.away)) < -1.0 {
                continue;
            }
            for pair in way.windows(2) {
                clear = clear.min(to_segment(p, pair[0], pair[1]) - mouth.half);
            }
            for corner in corners {
                clear = clear.min(corner.clear(p));
            }
        }
        for square in &paved.squares {
            clear = clear.min(square.clear(p));
        }
        clear
    };
    for (_, corners, _) in &rounded {
        for corner in corners {
            rounded_corner(&mut m, route, corner, asphalt);
        }
    }
    for square in &paved.squares {
        let at = |p: Vec2| Vec3::new(p.x, height_beside(route, square.index, p) + 0.04, p.y);
        let middle = square.corners.iter().copied().sum::<Vec2>() / square.corners.len() as f32;
        let n = square.corners.len();
        for k in 0..n {
            let (a, b) = (square.corners[k], square.corners[(k + 1) % n]);
            m.tri_facing(at(middle), at(a), at(b), Vec3::Y, asphalt);
            skirt(&mut m, route, [at(a), at(b)], at(middle), asphalt);
        }
    }
    // Where a street comes in, its pavement on from the route's up to
    // where its own band starts, beyond the mouth (`dress` draws it on
    // from there), its kerb along its edge.
    for (mouth, corners, way) in &rounded {
        if !paved_beside(&route.ways[mouth.way]) {
            continue;
        }
        // Within the street's own pavement, as its line goes (its last
        // metres are moved to meet the road square).
        let strip = |p: Vec3| {
            let p = Vec2::new(p.x, p.z);
            let d = way
                .windows(2)
                .map(|pair| to_segment(p, pair[0], pair[1]))
                .fold(f32::INFINITY, f32::min);
            (d - mouth.half).min(mouth.half + WAY_PAVEMENT_M - d)
        };
        let (at, away) = (Vec2::from(mouth.at), Vec2::from(mouth.away));
        let throat = (Vec2::from(mouth.throat) - at).dot(away) + 0.4;
        for corner in corners {
            let ends = (corner.corner - at).dot(away);
            if throat <= ends {
                continue;
            }
            let back = corner.on_road - corner.corner;
            let back = (back - away * back.dot(away)).normalize_or_zero();
            let (start, end) = (corner.on_way, corner.corner + away * (throat - ends));
            let up = |p: Vec2| {
                Vec3::new(
                    p.x,
                    height_beside(route, corner.index, p) + PAVEMENT_UP_M,
                    p.y,
                )
            };
            const ALONG: usize = 8;
            const ACROSS: usize = 3;
            // From where the two roads' edges cross, beyond the route's
            // kerb and off the asphalt of the corner: where they make an
            // open angle, the wedge between the two pavements too.
            let from = corner.corner;
            let route_out = {
                let run = (corner.on_road - from).normalize_or(heading(route, corner.index));
                let out = Vec2::new(-run.y, run.x);
                if out.dot(away) >= 0.0 { out } else { -out }
            };
            let off_the_corner = |p: Vec3| {
                let p = Vec2::new(p.x, p.z);
                corner.clear(p).min((p - from).dot(route_out) - KERB_M)
            };
            let within = |p: Vec3| strip(p).min(off_the_corner(p));
            // Its outer edge, cut from a strip a little wider, down to the
            // ground beside it.
            let wide = WAY_PAVEMENT_M + 0.1;
            let down_to = [start, end, (start + end) / 2.0]
                .iter()
                .map(|p| {
                    let out = up(*p + back * wide);
                    out.y - route.grid.height(out.x, out.z) + 0.1
                })
                .fold(PAVEMENT_UP_M, f32::max);
            for i in 0..ALONG {
                for j in 0..ACROSS {
                    let at = |i: usize, j: usize| {
                        let s = from.lerp(end, i as f32 / ALONG as f32);
                        up(s + back * wide * j as f32 / ACROSS as f32)
                    };
                    let piece = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                    let middle = piece.iter().copied().sum::<Vec3>() / 4.0;
                    let face = if off_the_corner(middle) < strip(middle) {
                        (PAVEMENT_UP_M, kerb)
                    } else {
                        (down_to, brighten(pavement, 0.9))
                    };
                    fan_clear(&mut m, &piece, &within, pavement, Some(face));
                }
            }
            let down = Vec3::Y * PAVEMENT_UP_M;
            let toward = Vec3::new(-back.x, 0.0, -back.y);
            m.quad_facing(
                up(start),
                up(end),
                up(end) - down,
                up(start) - down,
                toward,
                kerb,
            );
        }
    }
    // A corner too open to go round (a street that leaves the route's
    // almost straight on): its pavement goes straight from one to the
    // other.
    for (mouth, corners, way) in &rounded {
        let throat_at = Vec2::from(mouth.throat);
        if !paved_beside(&route.ways[mouth.way])
            || paved
                .squares
                .iter()
                .any(|square| square.clear(throat_at) < 0.2)
        {
            continue;
        }
        let (at, away) = (Vec2::from(mouth.at), Vec2::from(mouth.away));
        let along = heading(route, mouth.index);
        let off_the_band = |p: Vec3| {
            let p = Vec2::new(p.x, p.z);
            way.windows(2)
                .map(|pair| to_segment(p, pair[0], pair[1]))
                .fold(f32::INFINITY, f32::min)
                - mouth.half
        };
        for (corner, back, run) in Rounded::edges(route, mouth).into_iter().flatten() {
            let throat = (throat_at - at).dot(away) + 0.4 - (corner - at).dot(away);
            if corners.iter().any(|c| c.back == back) || throat <= 0.0 {
                continue;
            }
            let across = Vec2::new(-away.y, away.x);
            let across = across
                * if across.dot(along) * back >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
            let out = Vec2::new(-run.y, run.x) * mouth.side;
            let up = |p: Vec2| {
                let y = height_beside(route, mouth.index, p) + PAVEMENT_UP_M;
                Vec3::new(p.x, y, p.y)
            };
            let band = corner + away * throat;
            let polygon = [
                corner,
                corner + out * route.shoulder_at(mouth.index),
                band + across * WAY_PAVEMENT_M,
                band,
            ]
            .map(up);
            fan_clear(&mut m, &polygon, &off_the_band, pavement, None);
            let deep = polygon[1..3]
                .iter()
                .map(|p| p.y - route.grid.height(p.x, p.z) + 0.1)
                .fold(PAVEMENT_UP_M, f32::max);
            for (a, b, deep, color) in [
                (polygon[1], polygon[2], deep, brighten(pavement, 0.9)),
                (polygon[0], polygon[3], PAVEMENT_UP_M, kerb),
            ] {
                let middle = polygon.iter().copied().sum::<Vec3>() / 4.0;
                let toward = ((a + b) / 2.0 - middle).with_y(0.0);
                let down = Vec3::Y * deep;
                m.quad_facing(a, b, b - down, a - down, toward, color);
            }
        }
    }
    // Where an asphalt road crosses the route's track, or the route
    // turns onto it from a track, its asphalt across the band.
    let paved_over = paved_across(route);
    let drawn = |k: usize| match paved_over.get(&k) {
        Some(pieces) if pieces.iter().filter(|paved| **paved).count() * 2 >= pieces.len() => {
            Surface::Paved
        }
        _ => surface(k),
    };
    // The shoulders: gravel beside asphalt, and grass in it beside a
    // single lane, which is mown less often than it is driven on; beside
    // a track, what the track is made of, a little darker, down to the
    // ground.
    let shoulder = |k: usize| route.shoulder_at(k);
    let beside = |k: usize| match drawn(k) {
        Surface::Paved if kind(k) == Profile::Single => mix(verge, grass, 0.45),
        surface => verge_of(surface, route.climate),
    };
    // What the road is made of at a point, as its band is drawn there.
    let made_of = |k: usize, surface: Surface| {
        let made_of = match surface {
            Surface::Paved => asphalt,
            Surface::Gravel => stones,
            Surface::Track | Surface::Path => earth,
        };
        brighten(made_of, 0.97 + chance(k as u32, 7) * 0.06)
    };
    // Beside stones or earth, no verge of its own: the shoulder goes from
    // what the road is made of to halfway to the ground beyond it, and its
    // edge fades on into the ground (`fade_into_the_ground`).
    let count = points.len();
    let fading = |k: usize| !walkway(k) && drawn(k) != Surface::Paved;
    let shoulder_ends = |k: usize, side: f32, surface: Surface| {
        let k = k % count;
        let h = heading(route, k);
        let out = Vec2::new(-h.y, h.x) * side;
        let edge = Vec2::new(points[k].x, points[k].z) + out * (half(k) + shoulder(k));
        let inner = made_of(k, surface);
        (inner, mix(inner, ground_at(route, look, edge), 0.5))
    };
    // Where the road comes by again, what lies beside one stretch of it
    // stops at the other's asphalt.
    let again = Again::of(route);
    for side in [-1.0f32, 1.0] {
        // From so far to so far beyond the edge of the road, on that
        // side, and as high at the near end and at the far one.
        let beyond = |k: usize, near: f32, far: f32| {
            if side > 0.0 {
                (half(k) + near, half(k) + far)
            } else {
                (-half(k) - far, -half(k) - near)
            }
        };
        let lifts = |near: f32, far: f32| if side > 0.0 { [near, far] } else { [far, near] };
        band_clear_shaded(
            &mut m,
            &points,
            route.closed,
            |k| beyond(k, 0.0, shoulder(k)),
            lifts(0.03, -0.1),
            |k, p| again.clear(k, p),
            None,
            |k| {
                if walkway(k) || open(k, side) {
                    return None;
                }
                if !fading(k) {
                    return Some([beside(k); 4]);
                }
                let ((near_k, far_k), (near_l, far_l)) = (
                    shoulder_ends(k, side, drawn(k)),
                    shoulder_ends(k + 1, side, drawn(k)),
                );
                // The corners go round from the band's first edge: the
                // road's on the right, the far one on the left.
                Some(if side > 0.0 {
                    [near_k, far_k, far_l, near_l]
                } else {
                    [far_k, near_k, near_l, far_l]
                })
            },
        );
        // A street: its kerb, its pavement up to where the houses may
        // stand, and the side of it, down to the ground. A bridge: its kerb
        // and its footway.
        let here = |k: usize| walkway(k) && (!open(k, side) || past(k, side));
        // Down to the road where people cross (`pavement.rs`), but where
        // another stretch of it comes by, or a street comes in.
        let lowered = crate::pavement::dropped(route, side, |k, p| {
            here(k) && again.clear(k, p).min(cut(p)) > 0.0
        });
        for dropped in &lowered {
            dropped.draw(&mut m, route);
        }
        let clear = |k: usize, p: Vec3| {
            let flat = Vec2::new(p.x, p.z);
            lowered
                .iter()
                .map(|dropped| dropped.clear(flat))
                .fold(again.clear(k, p).min(cut(p)), f32::min)
        };
        band_clear(
            &mut m,
            &points,
            route.closed,
            |k| beyond(k, 0.0, KERB_M),
            lifts(0.04, PAVEMENT_UP_M),
            clear,
            None,
            |k| here(k).then_some(kerb),
        );
        // Cut where another stretch of the road comes by, or another road
        // comes in, a pavement ends in a kerb down to its asphalt.
        band_clear(
            &mut m,
            &points,
            route.closed,
            |k| beyond(k, KERB_M, shoulder(k)),
            lifts(PAVEMENT_UP_M, PAVEMENT_UP_M),
            clear,
            Some((PAVEMENT_UP_M, kerb)),
            |k| here(k).then_some(pavement),
        );
        band_clear(
            &mut m,
            &points,
            route.closed,
            |k| beyond(k, shoulder(k), shoulder(k) + 0.1),
            lifts(PAVEMENT_UP_M, -0.1),
            clear,
            None,
            |k| {
                (here(k) && !route.on_bridge(k) && !route.in_tunnel(k))
                    .then_some(brighten(pavement, 0.9))
            },
        );
    }
    // Beyond the shoulders of stones or earth, the road's colour fades on
    // into the ground, painted on it (`drape`): from the middle of the
    // shoulder, further here and less there, ragged as worn ground is.
    // Not across a mouth, nor over the band of a way that comes in beside
    // it (aslant, a corner of its pavement), nor on another stretch of the
    // road, nor on the water.
    let g = &route.grid;
    let segments = if route.closed { count } else { count - 1 };
    for side in [-1.0f32, 1.0] {
        let salt = if side > 0.0 { 0x5a11 } else { 0x5b22 };
        for k in 0..segments {
            let l = (k + 1) % count;
            if !fading(k) || !fading(l) || open(k, side) || route.on_bridge(k) {
                continue;
            }
            // Where the road stands above the ground, its bank goes down
            // to it, from the colour of its shoulder to the ground's.
            let stands_above = |j: usize| {
                let h = heading(route, j);
                let out = Vec3::new(-h.y, 0.0, h.x) * side;
                let top = points[j] + out * (half(j) + shoulder(j)) + Vec3::Y * -0.1;
                top.y - g.height(top.x, top.z) >= 0.12
            };
            if stands_above(k) || stands_above(l) {
                continue;
            }
            let surface = drawn(k);
            let reach = if surface == Surface::Track { 1.1 } else { 0.8 };
            // Where the fading starts at a point, its colour there, and
            // which way is out.
            let start = |j: usize| {
                let h = heading(route, j);
                let out = Vec2::new(-h.y, h.x) * side;
                let at = Vec2::new(points[j].x, points[j].z) + out * (half(j) + 0.6 * shoulder(j));
                let (near, far) = shoulder_ends(j, side, surface);
                (at, mix(near, far, 0.6), out)
            };
            let ((a, ca, out_a), (b, cb, out_b)) = (start(k), start(l));
            let pieces = (a.distance(b) / PAINT_STEP_M).ceil().clamp(1.0, 8.0) as usize;
            let clear = |p: Vec2| {
                let y = g.height(p.x, p.y);
                again.clear(k, Vec3::new(p.x, y, p.y)) > 0.3
                    && g.cover_at(p.x, p.y) != Some(Cover::Water)
            };
            let coming = coming_in(route, k);
            let off_ways = |p: Vec2| off_bands(&coming, p) > 0.0;
            let ground = |p: Vec2| (p, ground_at(route, look, p));
            let row = |piece: usize| {
                let t = piece as f32 / pieces as f32;
                let (at, out) = (a.lerp(b, t), out_a.lerp(out_b, t).normalize_or_zero());
                (at, mix(ca, cb, t), out)
            };
            // How far it fades at each row, the same from either segment
            // a row ends: drawn from where along the road it is.
            let far = |piece: usize, odd: u32| {
                let row = if piece == pieces {
                    l * 8
                } else {
                    k * 8 + piece
                };
                let n = (row as u32).wrapping_mul(2).wrapping_add(odd);
                reach * (0.3 + 0.7 * chance(n, salt))
            };
            for piece in 0..pieces {
                let ((p, cp, out_p), (q, cq, out_q)) = (row(piece), row(piece + 1));
                let tip = |at: Vec2, out: Vec2, piece: usize| ground(at + out * far(piece, 0));
                let (op, oq) = (tip(p, out_p, piece), tip(q, out_q, piece + 1));
                let tooth = ground(
                    (p + q) / 2.0 + (out_p + out_q).normalize_or_zero() * far(piece, 1) * 1.15,
                );
                for triangle in [
                    [(p, cp), (q, cq), tooth],
                    [(p, cp), tooth, op],
                    [(q, cq), oq, tooth],
                ] {
                    let middle = (triangle[0].0 + triangle[1].0 + triangle[2].0) / 3.0;
                    if clear(middle) && triangle.iter().all(|(p, _)| off_ways(*p)) {
                        crate::drape::triangle(&mut m, g, triangle, FADE_LIFT_M);
                    }
                }
            }
        }
    }
    // Where the road stands above the ground beside it (on a bank, near
    // a bridge, over a dip), a bank down to the ground: nothing is seen
    // under its edge. Not on a bridge, nor where a bridge's wall goes on
    // along it (`bridge::approaches`), nor across a mouth, nor over the
    // band of a way that comes in beside it.
    let walled: std::collections::HashSet<(usize, i8)> = crate::bridge::approaches(route)
        .into_iter()
        .flat_map(|approach| {
            let side = approach.side as i8;
            approach.points.into_iter().map(move |k| (k, side))
        })
        .collect();
    let count = points.len();
    let car_parks = crate::car_park::Paved::of(route);
    for side in [-1.0f32, 1.0] {
        let edge = |k: usize| {
            let k = k % count;
            let h = heading(route, k);
            let out = Vec3::new(-h.y, 0.0, h.x) * side;
            let reach = half(k) + shoulder(k) + if street(k) { 0.1 } else { 0.0 };
            let top = points[k] + out * reach + Vec3::Y * -0.1;
            let above = top.y - route.grid.height(top.x, top.z);
            (top, out, above)
        };
        let segments = if route.closed { count } else { count - 1 };
        for k in 0..segments {
            let l = (k + 1) % count;
            let banked = |k: usize| {
                !route.on_bridge(k)
                    && !route.in_tunnel(k)
                    && !walled.contains(&(k, side as i8))
                    && (!open(k, side) || past(k, side))
            };
            if !banked(k) || !banked(l) {
                continue;
            }
            let ((a, out_a, up_a), (b, out_b, up_b)) = (edge(k), edge(l));
            if up_a.max(up_b) < 0.12 {
                continue;
            }
            // Down at a slope of two to three, onto the ground.
            let foot = |top: Vec3, out: Vec3, up: f32| {
                let at = top + out * (0.3 + up.max(0.0) * 1.5).min(6.0);
                at.with_y(route.grid.height(at.x, at.z) - 0.05)
            };
            // Grown over as the ground at its foot is, down from the colour
            // of what lies at its top.
            let (foot_a, foot_b) = (foot(a, out_a, up_a), foot(b, out_b, up_b));
            // Into a car park, its asphalt goes up to the pavement.
            let into_a_car_park = [(foot_a, out_a), (foot_b, out_b)].iter().any(|(p, out)| {
                [0.0, 1.5].iter().any(|more| {
                    car_parks.hold(Vec2::new(p.x, p.z) + Vec2::new(out.x, out.z) * *more)
                })
            });
            // Straight down to it: a kerb, not a bank over its bays.
            let (foot_a, foot_b) = if into_a_car_park {
                let down = |top: Vec3, out: Vec3| {
                    let at = top + out * 0.04;
                    at.with_y(route.grid.height(at.x, at.z) - 0.3)
                };
                (down(a, out_a), down(b, out_b))
            } else {
                (foot_a, foot_b)
            };
            let ground = |p: Vec3| {
                if into_a_car_park {
                    brighten(pavement, 0.8)
                } else {
                    ground_at(route, look, Vec2::new(p.x, p.z))
                }
            };
            let top = |p: Vec3, foot: Vec3, j: usize| {
                let beside = if fading(j) {
                    shoulder_ends(j, side, drawn(k)).1
                } else {
                    beside(j)
                };
                let share = if into_a_car_park { 1.0 } else { 0.6 };
                (p, mix(beside, ground(foot), share))
            };
            // Not over the band of a way that comes in beside it.
            let coming = coming_in(route, k);
            fan_clear_shaded(
                &mut m,
                &[
                    top(a, foot_a, k),
                    top(b, foot_b, l),
                    (foot_b, ground(foot_b)),
                    (foot_a, ground(foot_a)),
                ],
                &|p| {
                    again
                        .clear(k, p)
                        .min(off_bands(&coming, Vec2::new(p.x, p.z)))
                },
                None,
            );
        }
    }
    band_in_pieces(
        &mut m,
        &points,
        route.closed,
        |k| (-half(k), half(k)),
        [0.04, 0.04],
        &paved_over,
        |k, paved| {
            let made_of = match surface(k) {
                _ if paved == Some(true) => asphalt,
                Surface::Paved => asphalt,
                Surface::Gravel => stones,
                Surface::Track | Surface::Path => earth,
            };
            Some(brighten(made_of, 0.97 + chance(k as u32, 7) * 0.06))
        },
    );
    // Lines on a road of two lanes, where it has its width: one along
    // each edge, and dashes in its middle if two cars pass each other on
    // it without a thought. A single lane has none, and a street leaves
    // its edges to its kerbs, with a darker gutter along them.
    let unpainted = turning_off(route);
    let lined = |k: usize| {
        surface(k) == Surface::Paved
            && kind(k) == Profile::Lined
            && kind(k + 1) == Profile::Lined
            && route.settled(k)
            && route.settled(k + 1)
            && !unpainted[k]
            && !unpainted[(k + 1) % unpainted.len()]
    };
    for side in [-1.0f32, 1.0] {
        // From so far to so far inside the edge of the road.
        let inside = |k: usize, far: f32, near: f32| {
            if side > 0.0 {
                (half(k) - far, half(k) - near)
            } else {
                (-half(k) + near, -half(k) + far)
            }
        };
        band_clear(
            &mut m,
            &points,
            route.closed,
            |k| inside(k, 0.42, 0.30),
            [0.055, 0.055],
            |k, p| again.clear_across(k, p),
            None,
            |k| (lined(k) && !open(k, side)).then_some(paint),
        );
        band_clear(
            &mut m,
            &points,
            route.closed,
            |k| inside(k, 0.3, 0.0),
            [0.045, 0.045],
            |k, p| again.clear_across(k, p),
            None,
            |k| (street(k) && street(k + 1)).then_some(brighten(asphalt, 0.84)),
        );
        // Across the mouth of a side road, dashes: whoever comes out of
        // it gives way. Not where the route goes onto a roundabout's ring,
        // whose traffic goes first.
        let ring_mouth = |k: usize| {
            route.mouths.iter().any(|mouth| {
                mouth.side == side
                    && mouth.points.0 <= k
                    && k < mouth.points.1
                    && route
                        .roundabouts
                        .iter()
                        .any(|ring| crate::roundabout::on_a_ring(ring, &route.ways[mouth.way]))
            })
        };
        let asphalt_at = |k: &usize| {
            surface(*k) == Surface::Paved && open(*k, side) && !unpainted[*k] && !ring_mouth(*k)
        };
        for k in (0..points.len() - 1).filter(asphalt_at) {
            let dash = [points[k], points[k].lerp(points[k + 1], 0.5)];
            let (from, to) = inside(k, 0.42, 0.30);
            band(&mut m, &dash, false, from, to, [0.055, 0.055], |_| {
                Some(paint)
            });
        }
    }
    // A dash every three points; none round a roundabout, whose ring
    // goes one way.
    let ringed = |k: usize| {
        // Round a loop, its last point's next is its first.
        let p = route.line[k % route.line.len()];
        let p = Vec2::new(p[0], p[1]);
        route.roundabouts.iter().any(|ring| {
            (p.distance(Vec2::from(ring.middle)) - ring.radius).abs() < ring.width / 2.0 + 1.0
        })
    };
    let two_lanes =
        |k: usize| half(k) > 2.5 - 0.02 && half(k + 1) > 2.5 - 0.02 && !ringed(k) && !ringed(k + 1);
    band(
        &mut m,
        &points,
        route.closed,
        -0.06,
        0.06,
        [0.055, 0.055],
        |k| (lined(k) && two_lanes(k) && k % 3 == 0).then_some(paint),
    );
    crate::pavement::covers(&mut m, route);
    markings(&mut m, route, paint);
    // Between the wheels of a track, grass, its edges fading into the
    // earth; down the middle of a path, darker earth where it is worn.
    let middle = |k: usize, paved: Option<bool>| match surface(k) {
        _ if paved == Some(true) => None,
        Surface::Track => Some((brighten(grass, 0.95), 0.15, 0.45)),
        Surface::Path => Some((brighten(earth, 0.84), 0.06, 0.28)),
        _ => None,
    };
    band_in_pieces(
        &mut m,
        &points,
        route.closed,
        |k| {
            let inner = middle(k, None).map_or(0.15, |(_, inner, _)| inner);
            (-inner, inner)
        },
        [0.055, 0.055],
        &paved_over,
        |k, paved| middle(k, paved).map(|(color, _, _)| color),
    );
    for side in [-1.0f32, 1.0] {
        band_in_pieces_shaded(
            &mut m,
            &points,
            route.closed,
            |k| {
                let (inner, outer) = middle(k, None).map_or((0.15, 0.45), |(_, i, o)| (i, o));
                if side > 0.0 {
                    (inner, outer)
                } else {
                    (-outer, -inner)
                }
            },
            [0.055, 0.055],
            &paved_over,
            |k, paved| {
                let (worn, _, _) = middle(k, paved)?;
                let next = (k + 1) % count;
                let (road_k, road_l) = (made_of(k, surface(k)), made_of(next, surface(k)));
                Some(if side > 0.0 {
                    [worn, road_k, road_l, worn]
                } else {
                    [road_k, worn, worn, road_l]
                })
            },
        );
    }
    m
}

/// Narrower than this, what the data call a street is no street: a cycle
/// lane beside one, an alley, on which no car drives.
const LANE_M: f32 = 2.5;

/// Whether a way is a street with its kerbs and its pavements: not one for
/// people on foot, nor a lane (`LANE_M`), which are asphalt and no more.
pub fn paved_beside(way: &Way) -> bool {
    way.kind == Way::ROAD && way.street && !way.foot && way.width >= LANE_M
}

/// Whether a way is a lane, too narrow for a car, among streets.
fn is_lane(way: &Way) -> bool {
    way.kind == Way::ROAD && way.street && way.width < LANE_M && !way.parking
}

/// Whether the route's road opens what lies beside it to a way that
/// meets it (`open_mouth` fills the gap): to a road always, but to a lane
/// that comes to its street's pavement; to a track or a path where the
/// route is no asphalt, which they then join with nothing between.
pub fn opens(route: &Route, mouth: &Mouth) -> bool {
    let way = &route.ways[mouth.way];
    match way.kind {
        Way::ROAD => !(is_lane(way) && route.street_at(mouth.index)),
        Way::TRACK | Way::PATH => {
            route.surfaces[mouth.index.min(route.surfaces.len() - 1)] != Surface::Paved
        }
        _ => false,
    }
}

/// Whether a mouth opens the stretch of the route's edge from point `k`
/// to the next: on a loop, a mouth up to its last point opens the way
/// back to its first.
fn opens_at(route: &Route, mouth: &Mouth, k: usize) -> bool {
    let last = route.line.len() - 1;
    mouth.points.0 <= k
        && (k < mouth.points.1 || (route.closed && k == last && mouth.points.1 == last))
}

/// Whether the route's kerb and pavement go on past what opens its edge
/// from point `k` on that side (`Past`).
fn paved_past(route: &Route, k: usize, side: f32) -> bool {
    Past::of(route).at(route, k, side)
}

/// The mouths the route's kerb and pavement go on past, cut where their
/// roads come in and rounded into their edges: a road of asphalt that
/// comes in alone, whose corners round (`Rounded`); or several that come
/// in together on the same side (their stretches of the edge overlap),
/// all roads of asphalt that meet the route's edge across it: the ground
/// from the edge to where each one's band starts is all asphalt, a small
/// square (`Square`), and only its two outer corners round.
struct Past<'a> {
    /// Each mouth, and the corners its kerb goes round.
    mouths: Vec<(&'a Mouth, Vec<Rounded>)>,
    squares: Vec<Square>,
}

/// The asphalt where several roads come in together on the same side of
/// the route's street: the smallest convex shape that holds where each
/// one's edges meet the route's and where its band starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Square {
    /// Its corners, round it the way the angles go positive.
    pub corners: Vec<Vec2>,
    /// The point of the route's line it is beside.
    pub index: usize,
}

impl Square {
    /// The smallest convex shape that holds `points`, or None where they
    /// hold no ground.
    fn round(mut points: Vec<Vec2>, index: usize) -> Option<Self> {
        points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        points.dedup_by(|a, b| a.distance(*b) < 1e-3);
        if points.len() < 3 {
            return None;
        }
        let turn = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
        let mut hull: Vec<Vec2> = Vec::new();
        for pass in 0..2 {
            let start = hull.len();
            let ordered: Vec<Vec2> = if pass == 0 {
                points.clone()
            } else {
                points.iter().rev().copied().collect()
            };
            for p in ordered {
                while hull.len() >= start + 2
                    && turn(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0
                {
                    hull.pop();
                }
                hull.push(p);
            }
            hull.pop();
        }
        (hull.len() >= 3).then_some(Self {
            corners: hull,
            index,
        })
    }

    /// How far a point is outside it: negative inside.
    pub fn clear(&self, p: Vec2) -> f32 {
        let n = self.corners.len();
        (0..n)
            .map(|k| {
                let (a, b) = (self.corners[k], self.corners[(k + 1) % n]);
                let out = Vec2::new(b.y - a.y, a.x - b.x).normalize_or_zero();
                (p - a).dot(out)
            })
            .fold(f32::MIN, f32::max)
    }
}

impl<'a> Past<'a> {
    fn of(route: &'a Route) -> Self {
        let mut past = Self {
            mouths: Vec::new(),
            squares: Vec::new(),
        };
        for side in [-1.0f32, 1.0] {
            let mut opening: Vec<&Mouth> = route
                .mouths
                .iter()
                .filter(|mouth| mouth.side == side && opens(route, mouth))
                .collect();
            opening.sort_by_key(|mouth| (mouth.points.0, mouth.points.1));
            // Those whose stretches of the edge overlap, together.
            let mut groups: Vec<Vec<&Mouth>> = Vec::new();
            for mouth in opening {
                match groups.last_mut() {
                    Some(group)
                        if group.iter().any(|other| {
                            other.points.0 <= mouth.points.1 && mouth.points.0 <= other.points.1
                        }) =>
                    {
                        group.push(mouth)
                    }
                    _ => groups.push(vec![mouth]),
                }
            }
            for group in groups {
                if let [mouth] = group.as_slice() {
                    let corners = Rounded::of(route, mouth);
                    if !corners.is_empty() {
                        past.mouths.push((mouth, corners));
                    }
                    continue;
                }
                // All of them roads that meet the edge across it, or none.
                let Some(edges) = group
                    .iter()
                    .map(|mouth| Rounded::edges(route, mouth))
                    .collect::<Option<Vec<_>>>()
                else {
                    continue;
                };
                let index = group[0].index;
                let mut points = Vec::new();
                for (mouth, edges) in group.iter().zip(&edges) {
                    let away = Vec2::from(mouth.away);
                    let across = Vec2::new(-away.y, away.x) * mouth.half;
                    let throat = Vec2::from(mouth.throat);
                    points.extend([edges[0].0, edges[1].0, throat + across, throat - across]);
                }
                let Some(square) = Square::round(points, index) else {
                    continue;
                };
                // Its two outer corners round: the first's towards the
                // route's start, the last's towards its end.
                let along = heading(route, index);
                let at = |mouth: &Mouth| Vec2::from(mouth.at).dot(along);
                let first = group.iter().min_by(|a, b| at(a).total_cmp(&at(b)));
                let last = group.iter().max_by(|a, b| at(a).total_cmp(&at(b)));
                for mouth in &group {
                    let outer: Vec<Rounded> = Rounded::of(route, mouth)
                        .into_iter()
                        .filter(|corner| {
                            (corner.back < 0.0 && first.is_some_and(|m| std::ptr::eq(*m, *mouth)))
                                || (corner.back > 0.0
                                    && last.is_some_and(|m| std::ptr::eq(*m, *mouth)))
                        })
                        .filter(|corner| square.clear(corner.middle) > 0.0)
                        .collect();
                    past.mouths.push((mouth, outer));
                }
                past.squares.push(square);
            }
        }
        past
    }

    /// Whether the pavement goes on past what opens the edge from point
    /// `k` on that side: one of ours does (and then all that does is, as
    /// a group is ours whole or not at all).
    fn at(&self, route: &Route, k: usize, side: f32) -> bool {
        self.mouths
            .iter()
            .any(|(mouth, _)| mouth.side == side && opens_at(route, mouth, k))
    }
}

/// How round the route's kerb goes into a road that comes into its
/// street, at most, metres: no further from its edge than its pavement
/// is wide.
const CORNER_RADIUS_M: f32 = 3.0;

/// Where the kerb of the route's street goes round into a road of
/// asphalt that comes in: the corner the edges of the two roads make,
/// and the arc that takes its place, round `middle`, from `on_road` on
/// the route's edge to `on_way` on the other road's; between them and
/// the corner, asphalt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rounded {
    pub corner: Vec2,
    pub middle: Vec2,
    pub radius: f32,
    pub on_road: Vec2,
    pub on_way: Vec2,
    /// The point of the route's line it is beside.
    pub index: usize,
    /// Which corner of its mouth: -1 towards the route's start, 1 its end.
    pub back: f32,
}

impl Rounded {
    /// Where the two edges of a road that comes into the route's street
    /// meet the route's edge, towards the route's start and towards its
    /// end, with `back` for each and the way the route's edge runs there:
    /// none where the route is not a street there, what comes in no road
    /// of asphalt on the ground, or it comes in along the route's road.
    /// Each meets the edge as it is drawn, point by point (`mouth_edge`):
    /// where a road comes into a bend, on one side before the bend and on
    /// the other after it, and the corner turns with the edge there.
    fn edges(route: &Route, mouth: &Mouth) -> Option<[(Vec2, f32, Vec2); 2]> {
        let (k, way) = (mouth.index, &route.ways[mouth.way]);
        if !route.street_at(k)
            || route.on_bridge(k)
            || route.in_tunnel(k)
            || way.kind != Way::ROAD
            || way.foot
            || way.heights.is_some()
            || way.surface() != Surface::Paved
        {
            return None;
        }
        let along = heading(route, k);
        let (at, away) = (Vec2::from(mouth.at), Vec2::from(mouth.away));
        let turn = away.perp_dot(along);
        if turn.abs() < 0.35 {
            return None;
        }
        let edge = mouth_edge(route, mouth);
        let corner = |back: f32| {
            let across = Vec2::new(-away.y, away.x);
            let across = if across.dot(along) * back >= 0.0 {
                across
            } else {
                -across
            };
            let start = at + across * mouth.half;
            // Where the way's edge crosses the route's, nearest its mouth;
            // as a straight edge through the mouth where it crosses none.
            let met = edge
                .windows(2)
                .filter_map(|pair| {
                    let (a, b) = (pair[0], pair[1]);
                    let run = b - a;
                    let cross = away.perp_dot(run);
                    if cross.abs() < 1e-4 {
                        return None;
                    }
                    // start + away * t = a + run * s
                    let s = -(start - a).perp_dot(away) / cross;
                    let t = -(start - a).perp_dot(run) / cross;
                    ((-0.01..=1.01).contains(&s) && t.abs() < 3.0 * mouth.half + 4.0)
                        .then(|| (t.abs(), a + run * s, run.normalize_or(along)))
                })
                .min_by(|p, q| p.0.total_cmp(&q.0));
            match met {
                Some((_, point, run)) if away.perp_dot(run).abs() >= 0.35 => (point, back, run),
                _ => (
                    start + away * (at - start).perp_dot(along) / turn,
                    back,
                    along,
                ),
            }
        };
        Some([corner(-1.0), corner(1.0)])
    }

    /// The two corners of a mouth (`edges`); none where they would be too
    /// small to tell, or the road comes in aslant by more than some 60°
    /// (its mouth wider than its band).
    pub fn of(route: &Route, mouth: &Mouth) -> Vec<Self> {
        let k = mouth.index;
        let Some(edges) = Self::edges(route, mouth) else {
            return Vec::new();
        };
        let along = heading(route, k);
        let away = Vec2::from(mouth.away);
        if away.dot(along).abs() > 0.87 {
            return Vec::new();
        }
        let pavement = route.shoulder_at(k);
        let mut found = Vec::new();
        for (corner, back, run) in edges {
            let (u1, u2) = (run * back, away);
            let angle = u1.angle_to(u2).abs();
            if !(0.35..=2.8).contains(&angle) {
                continue;
            }
            // As round as keeps the arc within the pavement's width.
            let half = angle / 2.0;
            let radius = CORNER_RADIUS_M.min(pavement / (2.0 * half.cos().powi(2)));
            if radius < 0.4 {
                continue;
            }
            let reach = radius / half.tan();
            found.push(Self {
                corner,
                middle: corner + (u1 + u2).normalize() * (radius / half.sin()),
                radius,
                on_road: corner + u1 * reach,
                on_way: corner + u2 * reach,
                index: k,
                back,
            });
        }
        found
    }

    /// How far a point is from the asphalt the arc leaves in the corner:
    /// negative in it, within the arc's radius of its middle on the
    /// corner's side; elsewhere, how far the nearer end of the arc is.
    pub fn clear(&self, p: Vec2) -> f32 {
        let (a, b, d) = (
            self.on_road - self.middle,
            self.on_way - self.middle,
            p - self.middle,
        );
        let turn = a.perp_dot(b);
        let toward = self.corner - self.middle;
        let reach = toward.length();
        let between = a.perp_dot(d) * turn >= 0.0 && d.perp_dot(b) * turn >= 0.0;
        if between && d.dot(toward) / reach <= reach + 0.5 {
            self.radius - d.length()
        } else {
            p.distance(self.on_road).min(p.distance(self.on_way))
        }
    }

    /// The points of its arc, from the route's edge to the other road's.
    pub fn arc(&self) -> Vec<Vec2> {
        const STEPS: usize = 8;
        let (a, b) = (self.on_road - self.middle, self.on_way - self.middle);
        let sweep = a.angle_to(b);
        (0..=STEPS)
            .map(|i| self.middle + Vec2::from_angle(sweep * i as f32 / STEPS as f32).rotate(a))
            .collect()
    }
}

/// The route's edge on the side a way opens onto it, as it is drawn
/// point by point, over the stretch the mouth opens and a few points on
/// each side (round the start of a loop).
fn mouth_edge(route: &Route, mouth: &Mouth) -> Vec<Vec2> {
    let n = route.line.len() as isize;
    let (from, to) = (mouth.points.0 as isize - 4, mouth.points.1 as isize + 4);
    let mut to = to;
    if mouth.points.1 < mouth.points.0 {
        // Round the start of a loop.
        to += n;
    }
    (from..=to)
        .filter_map(|j| {
            let k = if route.closed {
                j.rem_euclid(n)
            } else if (0..n).contains(&j) {
                j
            } else {
                return None;
            } as usize;
            let p = route.line[k];
            let h = heading(route, k);
            Some(Vec2::new(p[0], p[1]) + Vec2::new(-h.y, h.x) * mouth.side * route.half_width_at(k))
        })
        .collect()
}

/// The asphalt a rounded kerb leaves in the corner of two roads: from the
/// corner to its arc, at the height of the route's road beside it.
fn rounded_corner(m: &mut FlatMesh, route: &Route, corner: &Rounded, color: [f32; 4]) {
    let at = |p: Vec2| Vec3::new(p.x, height_beside(route, corner.index, p) + 0.04, p.y);
    let arc = corner.arc();
    for pair in arc.windows(2) {
        m.tri_facing(at(corner.corner), at(pair[0]), at(pair[1]), Vec3::Y, color);
    }
}

/// The height of the route's road beside a point near its point `index`.
fn height_beside(route: &Route, index: usize, p: Vec2) -> f32 {
    let last = route.line.len() - 1;
    let (from, to) = (index.saturating_sub(3), (index + 3).min(last));
    (from..to)
        .map(|k| {
            let (a, b) = (route.line[k], route.line[k + 1]);
            let (a2, b2) = (Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1]));
            let length = (b2 - a2).length_squared().max(1e-6);
            let t = ((p - a2).dot(b2 - a2) / length).clamp(0.0, 1.0);
            (to_segment(p, a2, b2), a[2] + (b[2] - a[2]) * t)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(route.line[index.min(last)][2], |(_, y)| y)
}

/// What lies beside a road made of `surface`: gravel beside asphalt,
/// its stones a little darker beside stones, earth and grass beside a
/// track or a path.
fn verge_of(surface: Surface, climate: Climate) -> [f32; 4] {
    match surface {
        Surface::Paved => rgb(VERGE),
        Surface::Gravel => brighten(rgb(STONES), 0.88),
        Surface::Track | Surface::Path => mix(rgb(EARTH), rgb(grass_of(climate)), 0.5),
    }
}

/// The bank down to the ground of a way that stands above it: as the
/// route's road's, beside the same; a car park's aisle's, paved as the car
/// park round it is (level across, it stands above it where it slopes).
pub fn way_bank(way: &Way, climate: Climate) -> [f32; 4] {
    if way.parking {
        return way_color(way);
    }
    mix(
        verge_of(way.surface(), climate),
        rgb(grass_of(climate)),
        0.6,
    )
}

/// The grass in the middle of a track, and beside a single lane.
pub(crate) fn grass_of(climate: Climate) -> u32 {
    if climate.south() { 0xa9a763 } else { 0x86a651 }
}

/// What a way is drawn in: what the route's road is drawn in where it is
/// made of the same, so that where they meet one is the other.
pub fn way_color(way: &Way) -> [f32; 4] {
    match way.kind {
        Way::ROAD | Way::TRACK | Way::PATH => match way.surface() {
            Surface::Paved => asphalt(),
            Surface::Gravel => stones(),
            Surface::Track | Surface::Path => earth(),
        },
        Way::MOTORWAY => shining(rgb(0x6c6b6e), ASPHALT_SHINES),
        _ => rgb(0x5b90b4),
    }
}

/// How much each surface shines when it is wet (`geometry::shining`):
/// asphalt as a mirror in its puddles, a road's paint and a pavement's
/// slabs less, stones and earth hardly: they darken.
pub const ASPHALT_SHINES: f32 = 1.0;
pub const PAINT_SHINES: f32 = 0.7;
pub const PAVING_SHINES: f32 = 0.55;
pub const STONES_SHINES: f32 = 0.3;
pub const EARTH_SHINES: f32 = 0.2;

/// What a road is made of, as it is drawn: its colour, and how much it
/// shines when wet.
pub fn asphalt() -> [f32; 4] {
    shining(rgb(ASPHALT), ASPHALT_SHINES)
}

pub fn stones() -> [f32; 4] {
    shining(rgb(STONES), STONES_SHINES)
}

pub fn earth() -> [f32; 4] {
    shining(rgb(EARTH), EARTH_SHINES)
}

/// A street's kerb or pavement (`KERB`, `PAVEMENT`).
pub fn paving(hex: u32) -> [f32; 4] {
    shining(rgb(hex), PAVING_SHINES)
}

/// How high above the ground each kind of way lies. No two alike: where
/// two kinds meet, neither shimmers through the other.
pub fn lift_of(kind: u8) -> f32 {
    match kind {
        Way::STREAM => 0.05,
        Way::PATH => 0.06,
        Way::TRACK => 0.08,
        Way::ROAD => 0.10,
        _ => 0.12,
    }
}

/// The asphalt of the route's road, and the gravel of its shoulders; the
/// kerbs and the pavements of a street.
pub const ASPHALT: u32 = 0x6a6661;
/// The stones of a stony road, and the earth of a track or a path.
pub const STONES: u32 = 0xb3a88f;
pub const EARTH: u32 = 0xa08a66;
pub const VERGE: u32 = 0xa39a7c;
/// How finely a street's pavement goes up to another road's edge, metres.
const CORNER_STEP_M: f32 = 0.8;
/// How finely it goes round into another road's edge, metres.
const ROUND_STEP_M: f32 = 0.25;

pub const KERB: u32 = 0xd2ccbe;
pub const PAVEMENT: u32 = 0xb9b1a2;

/// Which way the route's road goes at one of its points, on the ground.
pub fn heading(route: &Route, k: usize) -> Vec2 {
    let n = route.line.len();
    let (before, after) = if route.closed {
        ((k + n - 1) % n, (k + 1) % n)
    } else {
        (k.saturating_sub(1), (k + 1).min(n - 1))
    };
    let (a, b) = (route.line[before], route.line[after]);
    Vec2::new(b[0] - a[0], b[1] - a[1]).normalize_or(Vec2::X)
}

/// The ends of the ways that are roads, tracks and paths, by squares: where
/// a road's edge lines stop, for the way that comes in there.
struct WayEnds(HashMap<(i32, i32), Vec<(Vec2, usize)>>);

impl WayEnds {
    const SQUARE_M: f32 = 20.0;

    fn of(route: &Route) -> Self {
        let mut squares: HashMap<(i32, i32), Vec<(Vec2, usize)>> = HashMap::new();
        for (n, way) in route.ways.iter().enumerate() {
            if !matches!(way.kind, Way::ROAD | Way::TRACK | Way::PATH) {
                continue;
            }
            for end in [way.points.first(), way.points.last()]
                .into_iter()
                .flatten()
            {
                let p = Vec2::from(*end);
                let square = (
                    (p.x / Self::SQUARE_M).floor() as i32,
                    (p.y / Self::SQUARE_M).floor() as i32,
                );
                squares.entry(square).or_default().push((p, n));
            }
        }
        Self(squares)
    }

    /// Whether another way than `n` ends within `reach` of `p`.
    fn near(&self, p: Vec2, reach: f32, n: usize) -> bool {
        let (i, j) = (
            (p.x / Self::SQUARE_M).floor() as i32,
            (p.y / Self::SQUARE_M).floor() as i32,
        );
        (j - 1..=j + 1).any(|j| {
            (i - 1..=i + 1).any(|i| {
                self.0.get(&(i, j)).is_some_and(|ends| {
                    ends.iter()
                        .any(|(end, other)| *other != n && end.distance(p) < reach)
                })
            })
        })
    }
}

/// The outer edge of a road's shoulder at `at`, beyond the edge of its
/// asphalt `edge`: a little lower, and never under the ground.
fn shoulder_edge(g: &Grid, edge: Vec3, at: Vec2) -> Vec3 {
    Vec3::new(at.x, (edge.y - 0.06).max(g.height(at.x, at.y) + 0.02), at.y)
}

/// What a road of asphalt near the route has, as the route's own road:
/// between the edges of a piece of it (`pair`, left then right, with the
/// way out at each end), its shoulders `shoulder` wide each side (a street
/// none, but a darker gutter along each edge), and, on a road of two lanes
/// as wide as they take, a line along each edge, which stops where
/// another way comes in. `stops`: whether its band stops at each end of
/// the piece, where its pavements then end in a kerb.
#[allow(clippy::too_many_arguments)]
fn dress(
    m: &mut FlatMesh,
    route: &Route,
    look: Look,
    way: &Way,
    n: usize,
    ends: &WayEnds,
    pair: &[(Vec3, Vec3)],
    outward: [Vec2; 2],
    stops: [bool; 2],
    shoulder: f32,
    asphalt: [f32; 4],
    clear: &dyn Fn(Vec2) -> bool,
    near: &dyn Fn(Vec2, Vec2) -> f32,
) {
    let g = &route.grid;
    let flat = |p: Vec3| Vec2::new(p.x, p.z);
    let ground = |p: Vec3| ground_at(route, look, flat(p));
    let verge = verge_of(Surface::Paved, route.climate);
    let lined = way.lanes.is_some_and(|lanes| lanes >= 2)
        && way.width >= 5.0
        && !way.street
        && !way.foot
        && !route
            .roundabouts
            .iter()
            .any(|ring| crate::roundabout::on_a_ring(ring, way));
    for (side, a, b) in [(-1.0f32, pair[0].0, pair[1].0), (1.0, pair[0].1, pair[1].1)] {
        let (oa, ob) = (
            shoulder_edge(g, a, flat(a) + outward[0] * side * shoulder),
            shoulder_edge(g, b, flat(b) + outward[1] * side * shoulder),
        );
        // A street's kerb and pavement, up to where houses may stand,
        // and its side down to the ground; not across another road. Where
        // a piece would go across one (a street that comes in, the one it
        // comes into), metre by metre up to its edge: the pavements of two
        // streets meet at their corner.
        if paved_beside(way) && shoulder > 0.0 {
            // Clear at its start, its middle and its end.
            let clear_between = |a: Vec3, b: Vec3, out: Vec2| {
                [flat(a), (flat(a) + flat(b)) / 2.0, flat(b)]
                    .iter()
                    .all(|at| {
                        [0.3, shoulder / 2.0, shoulder]
                            .iter()
                            .all(|t| clear(*at + out * side * *t))
                    })
            };
            let out_of = |t: f32| outward[0].lerp(outward[1], t).normalize_or(outward[0]);
            // Near the edge of another road that comes across, its kerb
            // goes round into it: an arc as round as the pavement is wide,
            // the corner between asphalt (how far in from the edge, of a
            // point of it, `inset`).
            let runs = (flat(b) - flat(a)).normalize_or(Vec2::X);
            let inset = |p: Vec3| {
                let d = near(flat(p), runs).max(0.0);
                if d >= shoulder {
                    0.0
                } else {
                    shoulder
                        - (shoulder * shoulder - (shoulder - d).powi(2))
                            .max(0.0)
                            .sqrt()
                }
            };
            let rounding = [a, a.lerp(b, 0.5), b]
                .iter()
                .any(|p| near(flat(*p), runs) < shoulder + 0.5);
            let length = flat(a).distance(flat(b));
            let pieces = if rounding {
                (length / ROUND_STEP_M).ceil().max(1.0) as usize
            } else if clear_between(a, b, (outward[0] + outward[1]) / 2.0) {
                1
            } else {
                (length / CORNER_STEP_M).ceil().max(1.0) as usize
            };
            let drawn: Vec<bool> = (0..pieces)
                .map(|piece| {
                    let (t0, t1) = (
                        piece as f32 / pieces as f32,
                        (piece + 1) as f32 / pieces as f32,
                    );
                    pieces == 1
                        || clear_between(a.lerp(b, t0), a.lerp(b, t1), out_of((t0 + t1) / 2.0))
                })
                .collect();
            let up = Vec3::Y * PAVEMENT_UP_M;
            let (kerb, pavement) = (paving(KERB), paving(PAVEMENT));
            let out = Vec3::new(outward[0].x, 0.0, outward[0].y) * side;
            let top = |p: Vec3, o: Vec3| Vec3::new(o.x, p.y + PAVEMENT_UP_M, o.z);
            let kerb_top = |p: Vec3| p + out * KERB_M + up;
            for piece in (0..pieces).filter(|piece| drawn[*piece]) {
                let (t0, t1) = (
                    piece as f32 / pieces as f32,
                    (piece + 1) as f32 / pieces as f32,
                );
                let (a, b, oa, ob) = (
                    a.lerp(b, t0),
                    a.lerp(b, t1),
                    oa.lerp(ob, t0),
                    oa.lerp(ob, t1),
                );
                // Round a corner: asphalt from the edge to the kerb, and
                // the kerb that far in; none where nothing is left of it.
                let (ka, kb) = (inset(a), inset(b));
                if ka > 0.0 || kb > 0.0 {
                    let (fa, fb) = (a + out * ka.min(shoulder), b + out * kb.min(shoulder));
                    m.quad_facing(a, b, fb, fa, Vec3::Y, asphalt);
                }
                let room = shoulder - KERB_M - 0.03;
                if ka >= room && kb >= room {
                    continue;
                }
                let (a, b) = (a + out * ka.min(room), b + out * kb.min(room));
                m.quad_facing(a, b, b + up, a + up, -out, kerb);
                let (ta, tb) = (top(a, oa), top(b, ob));
                m.quad_facing(a + up, b + up, kerb_top(b), kerb_top(a), Vec3::Y, kerb);
                m.quad_facing(kerb_top(a), kerb_top(b), tb, ta, Vec3::Y, pavement);
                if ta.y - oa.y > 0.03 || tb.y - ob.y > 0.03 {
                    m.quad_facing(ta, tb, ob, oa, out, brighten(pavement, 0.9));
                }
                // Where it stops short of another road, its end down to
                // the road: no hollow to look into.
                let along = (b - a).normalize_or(Vec3::X);
                for (edge, outer, toward, open) in [
                    (
                        a,
                        oa,
                        -along,
                        if piece > 0 {
                            !drawn[piece - 1]
                        } else {
                            stops[0]
                        },
                    ),
                    (
                        b,
                        ob,
                        along,
                        if piece + 1 < pieces {
                            !drawn[piece + 1]
                        } else {
                            stops[1]
                        },
                    ),
                ] {
                    if open {
                        // Into the ground, whatever lies before it.
                        let foot = Vec3::new(outer.x, edge.y, outer.z);
                        let under = Vec3::Y * 0.4;
                        m.quad_facing(
                            edge - under,
                            edge + up,
                            top(edge, outer),
                            foot - under,
                            toward,
                            kerb,
                        );
                    }
                }
            }
        } else if shoulder > 0.0 {
            // Its shoulder: from the asphalt's edge, the verge's colour
            // fading to the ground's.
            let (near, far) = (mix(verge, ground(oa), 0.2), mix(verge, ground(ob), 0.5));
            let (lift_a, lift_b) = (a + Vec3::Y * 0.005, b + Vec3::Y * 0.005);
            quad_shaded(m, [lift_a, lift_b, ob, oa], [near, near, far, far]);
        }
        // Inside its edge: a line, or a street's gutter.
        let inside = |p: Vec3, other: Vec3, from: f32, to: f32, up: f32| {
            let towards = (other - p).normalize_or_zero();
            (
                p + towards * from + Vec3::Y * up,
                p + towards * to + Vec3::Y * up,
            )
        };
        let (other_a, other_b) = if side < 0.0 {
            (pair[0].1, pair[1].1)
        } else {
            (pair[0].0, pair[1].0)
        };
        let strip = if paved_beside(way) {
            Some((0.0, 0.3, 0.008, brighten(asphalt, 0.84)))
        } else if lined && !ends.near((flat(a) + flat(b)) / 2.0, way.width / 2.0 + 3.0, n) {
            Some((0.25, 0.37, 0.015, rgb(0xe8e2d2)))
        } else {
            None
        };
        if let Some((from, to, up, color)) = strip {
            let (a0, a1) = inside(a, other_a, from, to, up);
            let (b0, b1) = inside(b, other_b, from, to, up);
            m.quad_facing(a0, b0, b1, a1, Vec3::Y, color);
        }
    }
}

/// A way every few metres (two for a stream, five for the rest), at the
/// height its band is drawn and driven: a bridge at its own heights, a
/// stream on the ground, and what is painted on it too (a track, a path,
/// a road of stones or earth: `paint_way`); a road of asphalt as a road
/// is made: level across, its profile the ground's smoothed over some
/// fifteen metres each way, and never under the ground anywhere across
/// its width. It goes over a dip rather than into it, and up a rise.
/// Where it meets the route's road (a mouth), it comes to the road's
/// height over the last twenty-five metres, as far as the ground lets it:
/// two roads meet on the level; so it does where it ends at the end of
/// another road's bridge, to its deck. A road the data cut in pieces (one
/// street, piece after piece, where nothing else comes in) has one
/// profile along them all: no step where one piece meets the next.
pub fn way_line(route: &Route, way: &Way) -> Vec<Vec3> {
    way_line_in(route, way, &mut None)
}

/// The same, where the ways end (`Ends`) made once and kept in `ends`
/// for the next: what goes through all the ways of a town asks for it.
pub fn way_line_in(route: &Route, way: &Way, ends: &mut Option<Ends>) -> Vec<Vec3> {
    let g = &route.grid;
    let stream = way.kind == Way::STREAM;
    let (flat, own) = subdivided(way);
    let n = flat.len();
    if stream || painted(way) || own.iter().any(Option::is_some) || n < 2 {
        return flat
            .iter()
            .zip(&own)
            .map(|(p, y)| Vec3::new(p.x, y.unwrap_or_else(|| g.height(p.x, p.y)), p.y))
            .collect();
    }
    let Some(index) = route.ways.iter().position(|other| std::ptr::eq(other, way)) else {
        let heights = profile(route, &flat, &vec![way.width / 2.0; n], &[]);
        return flat
            .iter()
            .zip(heights)
            .map(|(p, y)| Vec3::new(p.x, y, p.y))
            .collect();
    };
    // The whole street, in its order: each piece's points (backwards
    // where it runs so), the point where two meet once.
    let ends = ends.get_or_insert_with(|| Ends::of(route));
    let chain = chain_in(route, ends, index);
    let (mut all, mut halves) = (Vec::<Vec2>::new(), Vec::<f32>::new());
    let mut mine = (0, 0, false);
    for &(m, back) in &chain {
        let (mut points, _) = subdivided(&route.ways[m]);
        if back {
            points.reverse();
        }
        let start = all.len().saturating_sub(1);
        let skip = usize::from(!all.is_empty());
        if m == index {
            mine = (start, start + points.len(), back);
        }
        halves.extend(std::iter::repeat_n(
            route.ways[m].width / 2.0,
            points.len() - skip,
        ));
        all.extend(points.into_iter().skip(skip));
    }
    let members: Vec<usize> = chain.iter().map(|(m, _)| *m).collect();
    let mut heights = profile(route, &all, &halves, &members);
    onto_decks(route, ends, &all, &mut heights);
    let mut heights = heights[mine.0..mine.1].to_vec();
    if mine.2 {
        heights.reverse();
    }
    flat.iter()
        .zip(heights)
        .map(|(p, y)| Vec3::new(p.x, y, p.y))
        .collect()
}

/// A way's points every few metres (two for a stream, five for the rest),
/// and its own height at each where it says them (a bridge).
fn subdivided(way: &Way) -> (Vec<Vec2>, Vec<Option<f32>>) {
    let piece = if way.kind == Way::STREAM { 2.0 } else { 5.0 };
    let mut flat: Vec<Vec2> = Vec::new();
    let mut own: Vec<Option<f32>> = Vec::new();
    for (k, pair) in way.points.windows(2).enumerate() {
        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
        let pieces = (a.distance(b) / piece).ceil().max(1.0) as usize;
        for piece in 0..pieces + usize::from(k + 2 == way.points.len()) {
            let t = piece as f32 / pieces as f32;
            flat.push(a.lerp(b, t));
            own.push(match &way.heights {
                Some(heights) if heights.len() == way.points.len() => {
                    Some(heights[k] + (heights[k + 1] - heights[k]) * t)
                }
                _ => None,
            });
        }
    }
    (flat, own)
}

/// How near one piece of road's end is to the next's for the two to be
/// one road, metres.
const JOINED_M: f32 = 0.5;
/// The squares the ways' ends are kept by (no less than [`JOINED_M`]).
const ENDS_CELL_M: f32 = 1.0;

/// Where the ways end, by squares of [`ENDS_CELL_M`]: the pieces of a
/// street found without looking at all the ways of a town for each (the
/// roads of a large one took seconds).
pub struct Ends(HashMap<(i32, i32), Vec<usize>>);

impl Ends {
    pub fn of(route: &Route) -> Self {
        let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (m, way) in route.ways.iter().enumerate() {
            let (Some(first), Some(last)) = (way.points.first(), way.points.last()) else {
                continue;
            };
            for p in [first, last] {
                let ways = cells.entry(Self::cell(Vec2::from(*p))).or_default();
                if ways.last() != Some(&m) {
                    ways.push(m);
                }
            }
        }
        Self(cells)
    }

    fn cell(p: Vec2) -> (i32, i32) {
        (
            (p.x / ENDS_CELL_M).floor() as i32,
            (p.y / ENDS_CELL_M).floor() as i32,
        )
    }

    /// The ways that may end within [`JOINED_M`] of `p`, in their order.
    fn near(&self, p: Vec2) -> Vec<usize> {
        let (i, j) = Self::cell(p);
        let mut found: Vec<usize> = (-1..=1)
            .flat_map(|di| (-1..=1).map(move |dj| (i + di, j + dj)))
            .filter_map(|cell| self.0.get(&cell))
            .flatten()
            .copied()
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// The pieces of road (of asphalt, on a profile of its own) way `n` goes
/// on into where nothing else meets it: each with whether it runs
/// backwards, in the order of the road, `n` among them.
#[cfg(test)]
fn chain_of(route: &Route, n: usize) -> Vec<(usize, bool)> {
    chain_in(route, &Ends::of(route), n)
}

/// The same, where the ways end known.
fn chain_in(route: &Route, ends: &Ends, n: usize) -> Vec<(usize, bool)> {
    let joins = |m: usize| {
        let way = &route.ways[m];
        way.kind != Way::STREAM && !painted(way) && way.heights.is_none() && way.points.len() >= 2
    };
    let first = |m: usize| Vec2::from(route.ways[m].points[0]);
    let last = |m: usize| Vec2::from(*route.ways[m].points.last().unwrap());
    // The other pieces that end at `p` (and whether at their last point),
    // when no more than one does.
    let alone_at = |p: Vec2, not: usize| -> Option<(usize, bool)> {
        let mut found = None;
        for m in ends.near(p) {
            let way = &route.ways[m];
            if m == not || way.points.len() < 2 || !joins(m) {
                continue;
            }
            let at = if first(m).distance(p) < JOINED_M {
                false
            } else if last(m).distance(p) < JOINED_M {
                true
            } else {
                continue;
            };
            if found.is_some() {
                return None;
            }
            found = Some((m, at));
        }
        found
    };
    let mut chain = std::collections::VecDeque::from([(n, false)]);
    let mut seen = std::collections::HashSet::from([n]);
    // On from its last point: a piece that starts there runs forwards,
    // one that ends there backwards.
    let (mut at, mut back) = (n, false);
    while chain.len() < 64 {
        let end = if back { first(at) } else { last(at) };
        let Some((m, at_last)) = alone_at(end, at) else {
            break;
        };
        if !seen.insert(m) {
            break;
        }
        chain.push_back((m, at_last));
        (at, back) = (m, at_last);
    }
    // And back from its first point: a piece that ends there runs
    // forwards before it, one that starts there backwards.
    let (mut at, mut back) = (n, false);
    while chain.len() < 64 {
        let start = if back { last(at) } else { first(at) };
        let Some((m, at_last)) = alone_at(start, at) else {
            break;
        };
        if !seen.insert(m) {
            break;
        }
        chain.push_front((m, !at_last));
        (at, back) = (m, !at_last);
    }
    chain.into()
}

/// The profile of a road of asphalt along `flat` (half its width at each
/// point, `halves`): level across, never under the ground anywhere across
/// it, the ground's smoothed over some fifteen metres each way, a dip
/// between two rises narrower than twenty metres filled (the edge of its
/// band brushing a bank now and then makes no bumps), and down, or up, to
/// the route's road where one of `members` opens onto it.
fn profile(route: &Route, flat: &[Vec2], halves: &[f32], members: &[usize]) -> Vec<f32> {
    let g = &route.grid;
    let piece = 5.0;
    let n = flat.len();
    // The highest ground under the band around each point: across all its
    // width, and halfway to the next points.
    let high: Vec<f32> = (0..n)
        .map(|k| {
            let before = (flat[k] - flat[k.saturating_sub(1)]).normalize_or_zero();
            let after = (flat[(k + 1).min(n - 1)] - flat[k]).normalize_or_zero();
            let along = (before + after).normalize_or(Vec2::X);
            let across = along.perp() * halves[k];
            let mut high = f32::MIN;
            for ahead in [-piece / 2.0, 0.0, piece / 2.0] {
                for side in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let p = flat[k] + along * ahead + across * side;
                    high = high.max(g.height(p.x, p.y));
                }
            }
            high
        })
        .collect();
    // Its dips between rises filled: the most around each point, then the
    // least of that around it.
    let around = |heights: &[f32], k: usize, most: bool| {
        let (from, to) = (k.saturating_sub(FILLED), (k + FILLED).min(n - 1));
        let values = heights[from..=to].iter().copied();
        if most {
            values.fold(f32::MIN, f32::max)
        } else {
            values.fold(f32::MAX, f32::min)
        }
    };
    let most: Vec<f32> = (0..n).map(|k| around(&high, k, true)).collect();
    let filled: Vec<f32> = (0..n).map(|k| around(&most, k, false)).collect();
    let smooth = |heights: &[f32]| -> Vec<f32> {
        (0..n)
            .map(|k| {
                let (from, to) = (k.saturating_sub(3), (k + 3).min(n - 1));
                let even = heights[from..=to].iter().sum::<f32>() / (to - from + 1) as f32;
                even.max(filled[k])
            })
            .collect()
    };
    let mut heights = smooth(&smooth(&filled));
    // Down, or up, to the road it opens onto.
    for mouth in route
        .mouths
        .iter()
        .filter(|mouth| members.contains(&mouth.way))
    {
        let (at, road) = (Vec2::from(mouth.at), route.line[mouth.index][2]);
        for (k, p) in flat.iter().enumerate() {
            // As the ground was cut for it, where it comes from higher
            // ground (`rustine_world::fine::ramps`).
            let keep = rustine_world::fine::meeting(p.distance(at));
            if keep >= 1.0 {
                continue;
            }
            let level = road + (heights[k] - road) * keep;
            heights[k] = level.max(g.height(p.x, p.y));
        }
    }
    heights
}

/// Where a road ends at the end of another road's bridge (a way with
/// heights), it comes to the deck's height over its last `MEETS_M`, as
/// far as the ground lets it: no step up onto a deck that stands over the
/// ground at its end.
fn onto_decks(route: &Route, ends: &Ends, flat: &[Vec2], heights: &mut [f32]) {
    let g = &route.grid;
    let (Some(&first), Some(&last)) = (flat.first(), flat.last()) else {
        return;
    };
    for end in [first, last] {
        let deck = ends.near(end).into_iter().find_map(|m| {
            let way = &route.ways[m];
            let own = way.heights.as_ref()?;
            if own.len() != way.points.len() {
                return None;
            }
            let (a, b) = (Vec2::from(way.points[0]), Vec2::from(*way.points.last()?));
            if a.distance(end) < JOINED_M {
                own.first().copied()
            } else if b.distance(end) < JOINED_M {
                own.last().copied()
            } else {
                None
            }
        });
        let Some(deck) = deck else {
            continue;
        };
        for (k, p) in flat.iter().enumerate() {
            let off = p.distance(end) / MEETS_M;
            if off >= 1.0 {
                continue;
            }
            let keep = off * off * (3.0 - 2.0 * off);
            let level = deck + (heights[k] - deck) * keep;
            heights[k] = level.max(g.height(p.x, p.y));
        }
    }
}

/// How many points of the line either way of a mouth what lies beside the
/// road (its shoulder's fading, its bank) keeps off the band of the way
/// that comes in there.
const COMING_POINTS: usize = 12;

/// The ways that open onto the road within `COMING_POINTS` of point `k`.
fn coming_in(route: &Route, k: usize) -> Vec<&Way> {
    route
        .mouths
        .iter()
        .filter(|mouth| mouth.index.abs_diff(k) <= COMING_POINTS)
        .map(|mouth| &route.ways[mouth.way])
        .collect()
}

/// How far a point is outside the bands of `ways` (their asphalt and
/// their pavements or verges): negative inside one.
fn off_bands(ways: &[&Way], p: Vec2) -> f32 {
    ways.iter()
        .map(|way| {
            let beside = if paved_beside(way) {
                WAY_PAVEMENT_M
            } else if way.street {
                0.0
            } else {
                WAY_SHOULDER_M
            };
            way.points
                .windows(2)
                .map(|pair| to_segment(p, Vec2::from(pair[0]), Vec2::from(pair[1])))
                .fold(f32::INFINITY, f32::min)
                - (way.width / 2.0 + beside)
        })
        .fold(f32::INFINITY, f32::min)
}

/// How many points of a way's profile each way a dip is filled within.
const FILLED: usize = 2;

/// Over how far a way comes to the height of the road it opens onto.
const MEETS_M: f32 = rustine_world::fine::MEETS_M;

/// Whether a way is painted on the ground (`paint_way`) rather than made
/// on a profile of its own: a track, a path, a road of stones or earth;
/// not on a bridge.
pub fn painted(way: &Way) -> bool {
    way.heights.is_none()
        && match way.kind {
            Way::TRACK | Way::PATH => true,
            Way::ROAD => way.surface() != Surface::Paved,
            _ => false,
        }
}

/// How far from the route's road a track or a path is painted in full:
/// its edges fading into the ground, a row across it every two metres
/// and a half (and nearer still, `PAINTED_CLOSE_M`, the line down its
/// middle). Further away, where it is only seen from afar, a plain band.
const PAINTED_NEAR_M: f32 = 150.0;
const PAINTED_CLOSE_M: f32 = DRESSED_M;
/// How near the route's road the other roads are built as it is: their
/// shoulders, their edge lines, a street's gutters (and a track's or a
/// path's middle, `PAINTED_CLOSE_M`).
const DRESSED_M: f32 = 100.0;
/// How wide a road's shoulder is, beyond its asphalt, metres.
pub const WAY_SHOULDER_M: f32 = 0.6;
/// How wide a street's pavements are, beyond its kerbs, metres.
pub const WAY_PAVEMENT_M: f32 = 1.4;

/// How much of a track or a path is painted (`paint_way`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Detail {
    /// A plain band.
    Plain,
    /// Its edges fading into the ground.
    Edges,
    /// And the line down its middle.
    Middle,
}
/// Every how far along a track or a path near the road it is painted.
const PAINT_STEP_M: f32 = 2.5;
/// How high above the ground the route's road of stones or earth fades
/// into it: under every way's band.
const FADE_LIFT_M: f32 = 0.025;

/// How far a track, a path or a road of stones far from the route's road
/// may stray from the ground it is painted on, metres: less than the
/// lowest of them lies above it (`lift_of`).
const FAR_STRAY_M: f32 = 0.04;
const _: () = assert!(FAR_STRAY_M < 0.06);

/// How far into the ground beside it a track's or a path's edge fades, at
/// most, metres, and how high above the ground that is drawn: under every
/// way's own band (`lift_of`), so that where ways meet, their bands cover
/// the fading edges.
fn fringe_of(kind: u8) -> (f32, f32) {
    match kind {
        Way::ROAD => (1.0, 0.05),
        Way::TRACK => (1.0, 0.04),
        _ => (0.65, 0.03),
    }
}

/// How much higher one way's fading edges lie than another's of the same
/// kind, at most, metres: where two meet, one is drawn over the other,
/// never both at once.
const FRINGES_APART_M: f32 = 0.008;

/// The colour of the ground at a point as it is drawn there (its cell's,
/// or the one that took that corner of it), as the season has it: what a
/// path's edge fades into.
pub fn ground_at(route: &Route, look: Look, p: Vec2) -> [f32; 4] {
    let g = &route.grid;
    let (i, j) = g.shown_at(p.x, p.y).unwrap_or_else(|| {
        let i = ((p.x - g.x0) / g.cell).clamp(0.0, g.nx as f32 - 1.0) as usize;
        let j = ((p.y - g.z0) / g.cell).clamp(0.0, g.nz as f32 - 1.0) as usize;
        (i, j)
    });
    cell_color(route, look, i, j)
}

/// A wave along a line, 0 to 1, as smooth as `chance` is rough: a value
/// drawn at every whole `s`, eased from one to the next.
fn wave(s: f32, seed: u32) -> f32 {
    let (whole, t) = (s.floor(), s - s.floor());
    let (a, b) = (
        chance(whole as i32 as u32, seed),
        chance((whole as i32).wrapping_add(1) as u32, seed),
    );
    a + (b - a) * t * t * (3.0 - 2.0 * t)
}

/// Whether a point is within so far of the route's road, at a glance:
/// squares of 25 m, those some part of which is that close.
pub struct Within(std::collections::HashSet<(i32, i32)>);

impl Within {
    /// The side of its squares, metres.
    pub const SQUARE_M: f32 = 25.0;

    pub fn of(route: &Route, metres: f32) -> Self {
        let side = Self::SQUARE_M;
        let reach = (metres / side).ceil() as i32 + 1;
        let mut squares = std::collections::HashSet::new();
        for p in route.line.iter().step_by(4) {
            let (i, j) = ((p[0] / side).floor() as i32, (p[1] / side).floor() as i32);
            for dj in -reach..=reach {
                for di in -reach..=reach {
                    let (x, z) = ((i + di) as f32 * side, (j + dj) as f32 * side);
                    let dx = (x - p[0]).max(p[0] - x - side).max(0.0);
                    let dz = (z - p[1]).max(p[1] - z - side).max(0.0);
                    if dx.hypot(dz) <= metres {
                        squares.insert((i + di, j + dj));
                    }
                }
            }
        }
        Self(squares)
    }

    pub fn has(&self, x: f32, z: f32) -> bool {
        let side = Self::SQUARE_M;
        self.0
            .contains(&((x / side).floor() as i32, (z / side).floor() as i32))
    }

    /// Its squares, west to east then north to south: each once.
    pub fn squares(&self) -> Vec<(i32, i32)> {
        let mut squares: Vec<(i32, i32)> = self.0.iter().copied().collect();
        squares.sort_by_key(|(i, j)| (*j, *i));
        squares
    }
}

/// A track or a path painted on the ground (`drape`), from the edges of
/// its band at each point of a stretch of it (`edges`, as `ways` cut them
/// against the roads): its earth, or its stones, from edge to edge, a
/// little lighter here and darker there (`from` metres along it, where
/// these edges start). Near the route's road (`detail`), a row across it
/// every two metres and a half: its edges a little uneven along it and
/// fading into the ground beside it as worn ground does, over a hand's
/// breadth here and a metre there, nothing of that where `off_limits`
/// says (a road, the water); nearer, a track keeps grass between its
/// wheels, a path a darker line down its middle where feet and wheels
/// wear it. Nothing of it stands above the ground: it is the ground, worn.
#[allow(clippy::too_many_arguments)]
fn paint_way(
    m: &mut FlatMesh,
    route: &Route,
    look: Look,
    way: &Way,
    seed: u32,
    edges: &[(Vec3, Vec3)],
    from: f32,
    detail: Detail,
    off_limits: &dyn Fn(Vec2) -> bool,
) {
    let detailed = detail > Detail::Plain;
    let g = &route.grid;
    let flat = |p: Vec3| Vec2::new(p.x, p.z);
    let lift = lift_of(way.kind);
    let color = way_color(way);
    // The rows across it, and how far along it each is.
    let mut rows: Vec<(Vec2, Vec2, f32)> = Vec::new();
    let mut along = from;
    for pair in edges.windows(2) {
        let (a0, b0) = (flat(pair[0].0), flat(pair[0].1));
        let (a1, b1) = (flat(pair[1].0), flat(pair[1].1));
        let length = ((a0 + b0) / 2.0).distance((a1 + b1) / 2.0);
        let pieces = if detailed {
            (length / PAINT_STEP_M).ceil().max(1.0) as usize
        } else {
            1
        };
        for piece in 0..pieces {
            let t = piece as f32 / pieces as f32;
            rows.push((a0.lerp(a1, t), b0.lerp(b1, t), along + length * t));
        }
        along += length;
    }
    if let Some(last) = edges.last() {
        rows.push((flat(last.0), flat(last.1), along));
    }
    if rows.len() < 2 {
        return;
    }
    let total = along;
    // Each row's two edges, uneven along it but at its ends, where it
    // meets a road square or is painted otherwise; and its colour there.
    let shaped: Vec<(Vec2, Vec2, [f32; 4])> = rows
        .iter()
        .map(|&(a, b, s)| {
            let middle = (a + b) / 2.0;
            let ends = ((s - from).min(total - s) / 2.0).min(1.0);
            let uneven = |salt: u32| {
                if detailed {
                    1.0 + 0.12 * (2.0 * wave(s / 4.0, seed ^ salt) - 1.0) * ends
                } else {
                    1.0
                }
            };
            let shade = 0.95 + 0.1 * wave(s / 6.0, seed ^ 0x51);
            (
                middle + (a - middle) * uneven(0xa1),
                middle + (b - middle) * uneven(0xb2),
                brighten(color, shade),
            )
        })
        .collect();
    // Seen from afar, it may stray from the ground by a few centimetres,
    // less than it lies above it: fewer pieces where the ground is rough.
    let stray = if detailed {
        crate::drape::STRAY_M
    } else {
        FAR_STRAY_M
    };
    for pair in shaped.windows(2) {
        let ((a0, b0, c0), (a1, b1, c1)) = (pair[0], pair[1]);
        let corners = [(a0, c0), (b0, c0), (b1, c1), (a1, c1)];
        crate::drape::quad_within(m, g, corners, lift, stray);
    }
    if !detailed {
        return;
    }
    // Its edges fading into the ground beside it, further here and less
    // there: from each row's edge out to a point of the ground's colour,
    // and between two rows out to another, so that the edge is ragged.
    let (fringe, fringe_lift) = fringe_of(way.kind);
    let fringe_lift = fringe_lift + (seed % 5) as f32 / 4.0 * FRINGES_APART_M;
    for (side, salt) in [(0usize, 0x7a11u32), (1, 0x7b22)] {
        let edge = |r: usize| {
            if side == 0 { shaped[r].0 } else { shaped[r].1 }
        };
        let out = |r: usize| {
            let (a, b, _) = shaped[r];
            if side == 0 { a - b } else { b - a }.normalize_or_zero()
        };
        // Drawn from where along it a row is: the same from either
        // stretch a row ends.
        let reach = |r: usize, k: u32| {
            let n = (rows[r].2 / PAINT_STEP_M * 2.0).round() as u32;
            fringe * (0.3 + 0.7 * chance(seed ^ salt, n.wrapping_add(k)))
        };
        let ground = |p: Vec2| (p, ground_at(route, look, p));
        for r in 0..shaped.len() - 1 {
            let (e0, e1) = ((edge(r), shaped[r].2), (edge(r + 1), shaped[r + 1].2));
            let o0 = ground(e0.0 + out(r) * reach(r, 0));
            let o1 = ground(e1.0 + out(r + 1) * reach(r + 1, 0));
            let tooth = ground(
                (e0.0 + e1.0) / 2.0
                    + (out(r) + out(r + 1)).normalize_or_zero() * reach(r, 1) * 1.15,
            );
            for triangle in [[e0, e1, tooth], [e0, tooth, o0], [e1, o1, tooth]] {
                let middle = (triangle[0].0 + triangle[1].0 + triangle[2].0) / 3.0;
                let away = |p: Vec2| (p - middle).normalize_or_zero() * 0.02;
                // Its corners on the band's edge stand on the line where
                // a road's ground begins: looked at just inside.
                if !off_limits(middle) && triangle.iter().all(|(p, _)| !off_limits(*p - away(*p))) {
                    crate::drape::triangle(m, g, triangle, fringe_lift);
                }
            }
        }
    }
    // Between the wheels of a track, grass, as on the route's; down the
    // middle of a path, darker earth where it is worn, wandering a little
    // from side to side.
    let strip = match (way.kind, way.surface()) {
        (Way::TRACK, Surface::Track) => {
            Some((brighten(rgb(grass_of(route.climate)), 0.95), 0.5, 0.0))
        }
        (Way::PATH, Surface::Track | Surface::Path) if way.width >= 1.2 => {
            Some((brighten(color, 0.84), 0.3, way.width / 2.0 - 0.3))
        }
        _ => None,
    };
    if let Some((worn, outer, wander)) = strip.filter(|_| detail == Detail::Middle) {
        let across: Vec<[(Vec2, [f32; 4]); 3]> = shaped
            .iter()
            .zip(&rows)
            .map(|(&(a, b, core), &(_, _, s))| {
                let unit = (b - a).normalize_or_zero();
                let middle = (a + b) / 2.0
                    + unit * wander.max(0.0) * (2.0 * wave(s / 9.0, seed ^ 0x77) - 1.0) * 0.5;
                [
                    (middle - unit * outer, core),
                    (middle, worn),
                    (middle + unit * outer, core),
                ]
            })
            .collect();
        for pair in across.windows(2) {
            let (here, next) = (pair[0], pair[1]);
            for k in 0..2 {
                crate::drape::quad(
                    m,
                    g,
                    [here[k], here[k + 1], next[k + 1], next[k]],
                    lift + 0.012,
                );
            }
        }
    }
}

/// What the side of a railway's bed that stands above the ground is: a
/// bank of earth and grass down to it.
pub(crate) const BANK: u32 = 0x7d8150;

/// The other roads, the tracks, the paths and the streams, laid on the
/// ground, in summer.
pub fn ways(route: &Route) -> FlatMesh {
    ways_in(route, Look::default())
}

/// The other roads, the tracks, the paths and the streams, laid on the
/// ground, the tracks' and the paths' edges fading into the ground as the
/// season has it (`look`).
///
/// None is drawn on the route's road: a road, a track or a path stops at
/// the road's shoulder and goes on beyond it if it crosses; a stream goes
/// under. A road that opens onto the route's gets a mouth: the route's
/// asphalt, from the end of the side road's own band to the edge of the
/// road, at the height of the road.
pub fn ways_in(route: &Route, look: Look) -> FlatMesh {
    let g = &route.grid;
    let (near, close) = (
        Within::of(route, PAINTED_NEAR_M),
        Within::of(route, PAINTED_CLOSE_M),
    );
    let road = Corridor::of(route);
    let line = Line::of(route);
    // The other roads on the ground: a track or a path stops at their
    // edge as at the route's road's, and goes on beyond them.
    let roads = Ways::of(route);
    let on_a_road = |p: Vec2| {
        roads.within(p.x, p.y, |other| {
            (matches!(other.kind, Way::ROAD | Way::MOTORWAY) && other.heights.is_none())
                .then_some(other.width / 2.0 + 0.2)
        })
    };
    let last = route.line.len() - 1;
    let mut m = FlatMesh::new();
    // How far inside what the road keeps to itself a point is: its
    // asphalt and its shoulder, and `more` beyond them. Negative outside.
    // Beyond the two ends of a road that has ends, nothing is the road's:
    // what goes on from there is drawn up to it.
    // Nor is anything well under its bridge: a way goes on under it.
    let kept = |p: Vec2, y: f32, more: f32| {
        let Some((d, k, _)) = line.off(p.x, p.y) else {
            return -1e3;
        };
        if route.on_bridge(k) && y < route.line[k][2] - 2.0 {
            return -1e3;
        }
        if !route.closed && (k == 0 || k == last) {
            let ahead = (p - Vec2::new(route.line[k][0], route.line[k][1])).dot(heading(route, k));
            if (k == 0 && ahead < 0.0) || (k == last && ahead > 0.0) {
                return -1e3;
            }
        }
        route.half_width_at(k) + route.shoulder_at(k) + more - d
    };
    let on_ground = |p: Vec2, lift: f32| Vec3::new(p.x, g.height(p.x, p.y) + lift, p.y);
    // Near the route, roads are built as its own is.
    let dressed = Within::of(route, DRESSED_M);
    let way_ends = WayEnds::of(route);
    // A track that goes through a car park is its asphalt there.
    let car_parks = crate::car_park::Paved::of(route);
    // How high each way's ends are drawn, for the patches where they meet.
    let mut ends: HashMap<(usize, bool), f32> = HashMap::new();
    let mut joined = None;
    for (n, way) in route.ways.iter().enumerate() {
        let stream = way.kind == Way::STREAM;
        let lift = lift_of(way.kind);
        // As the route's road made of the same: where they join, one road.
        let (color, bank) = (way_color(way), way_bank(way, route.climate));
        // Every few metres, at the height it is made at.
        let points = way_line_in(route, way, &mut joined);
        if let (Some(first), Some(last)) = (points.first(), points.last()) {
            ends.insert((n, false), first.y);
            ends.insert((n, true), last.y);
        }
        let half = way.width / 2.0;
        if way.heights.is_some() {
            band(&mut m, &points, false, -half, half, [lift, lift], |_| {
                Some(color)
            });
            crate::bridge::side_deck(&mut m, route, &line, &points, half, lift);
            continue;
        }
        // What of it is to be drawn, stretch by stretch, and whether each
        // end of a stretch is one the road cut.
        let flat: Vec<Vec2> = points.iter().map(|p| Vec2::new(p.x, p.z)).collect();
        let mut stretches: Vec<(Vec<Vec3>, [bool; 2])> = Vec::new();
        // Another road keeps a step further back: its mouth starts there.
        // A track or a path keeps off the other roads too.
        let path_like = matches!(way.kind, Way::TRACK | Way::PATH);
        let more = if way.kind == Way::ROAD && !is_lane(way) {
            0.6
        } else {
            0.0
        };
        let into = |p: Vec2, y: f32| {
            kept(p, y, more) > 0.0 || (path_like && (on_a_road(p) || car_parks.hold(p)))
        };
        if stream {
            stretches.push((points.clone(), [false; 2]));
        } else {
            let inside: Vec<bool> = flat
                .iter()
                .zip(&points)
                .map(|(p, at)| into(*p, at.y))
                .collect();
            // The point between two of the way where the road's own
            // ground begins.
            let cut = |on: usize, off: usize| {
                let (mut a, mut b) = (0.0, 1.0);
                for _ in 0..12 {
                    let middle = (a + b) / 2.0;
                    let y = points[on].y + (points[off].y - points[on].y) * middle;
                    if into(flat[on].lerp(flat[off], middle), y) {
                        a = middle;
                    } else {
                        b = middle;
                    }
                }
                points[on].lerp(points[off], b)
            };
            let mut current: Option<(Vec<Vec3>, [bool; 2])> = None;
            for k in 0..flat.len() {
                if inside[k] {
                    if let Some((mut stretch, mut ends)) = current.take() {
                        stretch.push(cut(k, k - 1));
                        ends[1] = true;
                        stretches.push((stretch, ends));
                    }
                    continue;
                }
                let (stretch, _) = current.get_or_insert_with(|| {
                    if k > 0 {
                        (vec![cut(k - 1, k)], [true, false])
                    } else {
                        (Vec::new(), [false; 2])
                    }
                });
                stretch.push(points[k]);
            }
            stretches.extend(current);
        }
        let ground_of = |p: Vec3| Vec2::new(p.x, p.z);
        for (stretch, cuts) in &stretches {
            let count = stretch.len();
            if count < 2 {
                continue;
            }
            // Level across, at the height of its profile; a stream on the
            // ground at each of its banks. Round a bend it is as wide as
            // on the straight, within reason.
            let mut edges = Vec::with_capacity(count);
            let mut outward = Vec::with_capacity(count);
            for k in 0..count {
                let here = ground_of(stretch[k]);
                let before = (here - ground_of(stretch[k.saturating_sub(1)])).normalize_or_zero();
                let after = (ground_of(stretch[(k + 1).min(count - 1)]) - here).normalize_or_zero();
                let along = (before + after).normalize_or(Vec2::X);
                let wider = if before == Vec2::ZERO || after == Vec2::ZERO {
                    1.0
                } else {
                    (1.0 / ((1.0 + before.dot(after)) / 2.0).max(1e-3).sqrt()).min(1.3)
                };
                let right = Vec2::new(-along.y, along.x) * half * wider;
                outward.push(right.normalize_or_zero());
                edges.push(if stream {
                    (on_ground(here - right, lift), on_ground(here + right, lift))
                } else {
                    let y = stretch[k].y + lift;
                    let (l, r) = (here - right, here + right);
                    (Vec3::new(l.x, y, l.y), Vec3::new(r.x, y, r.y))
                });
            }
            // A track or a path stops at the road's edge, square to the
            // edge rather than to itself: each side of it goes on, or back,
            // to where the road begins, and nothing of it lies on the road.
            // So does a road where its mouth begins, which then fills what
            // lies between, whatever way it comes in.
            if (path_like || way.kind == Way::ROAD) && count >= 2 {
                let to_the_edge = |from: Vec3, to: Vec3| {
                    let along = to - from;
                    let flat_of = |p: Vec3| Vec2::new(p.x, p.z);
                    if into(flat_of(from), from.y - lift) {
                        return to;
                    }
                    let reach = 1.0 + (2.0 * half + 0.5) / along.length().max(0.1);
                    if !into(flat_of(from + along * reach), from.y - lift) {
                        return to;
                    }
                    let (mut a, mut b) = (0.0, reach);
                    for _ in 0..14 {
                        let middle = (a + b) / 2.0;
                        if into(flat_of(from + along * middle), from.y - lift) {
                            b = middle;
                        } else {
                            a = middle;
                        }
                    }
                    from + along * a
                };
                for (end, inner) in [(0, 1), (count - 1, count - 2)] {
                    if cuts[usize::from(end != 0)] {
                        let (l, r) = edges[end];
                        let (il, ir) = edges[inner];
                        edges[end] = (to_the_edge(il, l), to_the_edge(ir, r));
                    }
                }
            }
            // A track, a path or a road of stones or earth is painted on
            // the ground, its edges fading into it: not where a road is,
            // nor on the water.
            if painted(way) {
                let off_limits = |p: Vec2| {
                    into(p, g.height(p.x, p.y)) || g.cover_at(p.x, p.y) == Some(Cover::Water)
                };
                let seed = (n as u32).wrapping_mul(0x9e37) ^ (count as u32);
                // In detail as near the route's road as it comes, from one
                // piece of it to the next.
                let detail_at = |k: usize| {
                    let p = stretch[k];
                    if close.has(p.x, p.z) {
                        Detail::Middle
                    } else if near.has(p.x, p.z) {
                        Detail::Edges
                    } else {
                        Detail::Plain
                    }
                };
                let pieces: Vec<Detail> = (0..count - 1)
                    .map(|k| detail_at(k).max(detail_at(k + 1)))
                    .collect();
                let (mut start, mut from) = (0, 0.0);
                for k in 1..=pieces.len() {
                    if k < pieces.len() && pieces[k] == pieces[start] {
                        continue;
                    }
                    paint_way(
                        &mut m,
                        route,
                        look,
                        way,
                        seed,
                        &edges[start..=k],
                        from,
                        pieces[start],
                        &off_limits,
                    );
                    from += (start..k)
                        .map(|j| ground_of(stretch[j]).distance(ground_of(stretch[j + 1])))
                        .sum::<f32>();
                    start = k;
                }
            }
            for (k, pair) in edges.windows(2).enumerate() {
                if painted(way) {
                    break;
                }
                // A stream goes under the road, never over it; under a
                // bridge, it is seen.
                let middle = (ground_of(stretch[k]) + ground_of(stretch[k + 1])) / 2.0;
                let bridged = line
                    .off(middle.x, middle.y)
                    .is_some_and(|(_, k, _)| route.on_bridge(k));
                if stream && !bridged && road.covers(middle, half) {
                    continue;
                }
                // A river wide enough to be water is drawn as water: its
                // line on the map is not drawn over it.
                if stream && g.cover_at(middle.x, middle.y) == Some(Cover::Water) {
                    continue;
                }
                // Near the route, a road of asphalt is built as its own:
                // its asphalt laid in pieces of a slightly different shade,
                // a shoulder each side (a street has its gutters instead),
                // lines along its edges where it has two lanes. A car
                // park's aisle is its asphalt, nothing beside it.
                let built = way.kind == Way::ROAD
                    && way.surface() == Surface::Paved
                    && !way.parking
                    && dressed.has(middle.x, middle.y);
                let shade = if built {
                    brighten(color, 0.97 + chance(n as u32 ^ k as u32, 7) * 0.06)
                } else {
                    color
                };
                m.quad_facing(pair[0].0, pair[0].1, pair[1].1, pair[1].0, Vec3::Y, shade);
                if stream {
                    continue;
                }
                let pavements = built && paved_beside(way);
                let shoulder = match (built, way.street) {
                    (true, false) => WAY_SHOULDER_M,
                    _ if pavements => WAY_PAVEMENT_M,
                    _ => 0.0,
                };
                if built {
                    // A pavement keeps off the route's road and the other
                    // roads.
                    let clear = |p: Vec2| {
                        kept(p, g.height(p.x, p.y), 0.0) <= 0.0
                            && !roads.within(p.x, p.y, |other| {
                                (matches!(other.kind, Way::ROAD | Way::MOTORWAY)
                                    && !std::ptr::eq(other, way))
                                .then_some(other.width / 2.0)
                            })
                    };
                    // How far the edge of another road that comes across
                    // (not one that runs along it: the same street on) is,
                    // beside it (not beyond its end: a street that comes
                    // in ends in the middle of the one it comes into).
                    let near = |p: Vec2, runs: Vec2| {
                        const REACH: f32 = 3.0;
                        roads
                            .intrusion(p.x, p.y, |other| {
                                (matches!(other.kind, Way::ROAD | Way::MOTORWAY)
                                    && !std::ptr::eq(other, way))
                                .then_some(other.width / 2.0 + REACH)
                            })
                            .filter(|(_, out, along)| {
                                let along = Vec2::from(*along);
                                along.dot(runs).abs() < 0.7
                                    && along.dot(Vec2::from(*out)).abs() < 0.3
                            })
                            .map_or(f32::INFINITY, |(depth, _, _)| REACH - depth)
                    };
                    dress(
                        &mut m,
                        route,
                        look,
                        way,
                        n,
                        &way_ends,
                        pair,
                        [outward[k], outward[k + 1]],
                        [k == 0 && cuts[0], k + 2 == count && cuts[1]],
                        shoulder,
                        color,
                        &clear,
                        &near,
                    );
                }
                // Where it stands well above the ground, a bank down to it
                // (from its shoulder's edge): a gap of a hand's breadth does
                // not show.
                let shows = if way.kind == Way::PATH { 0.25 } else { 0.15 };
                for (side, a, b) in [(-1.0, pair[0].0, pair[1].0), (1.0, pair[0].1, pair[1].1)] {
                    let above = |p: Vec3| p.y - lift - g.height(p.x, p.z);
                    if above(a) < shows && above(b) < shows {
                        continue;
                    }
                    let (a, b) = if shoulder > 0.0 {
                        let out = |p: Vec3, out: Vec2| {
                            let at = Vec2::new(p.x, p.z) + out * side * shoulder;
                            shoulder_edge(g, p, at)
                        };
                        (out(a, outward[k]), out(b, outward[k + 1]))
                    } else {
                        (a, b)
                    };
                    let foot = |p: Vec3, out: Vec2| {
                        let at = Vec2::new(p.x, p.z) + out * side * 1.2;
                        on_ground(at, -0.02)
                    };
                    // Grown over as the ground at its foot is; in a car
                    // park, its asphalt.
                    let (foot_a, foot_b) = (foot(a, outward[k]), foot(b, outward[k + 1]));
                    let bank_of_asphalt = if way.parking { bank } else { color };
                    let ground = |p: Vec3| {
                        if way.parking || car_parks.hold(Vec2::new(p.x, p.z)) {
                            bank_of_asphalt
                        } else {
                            ground_at(route, look, Vec2::new(p.x, p.z))
                        }
                    };
                    quad_shaded(
                        &mut m,
                        [a, b, foot_b, foot_a],
                        [
                            mix(bank, ground(foot_a), 0.5),
                            mix(bank, ground(foot_b), 0.5),
                            ground(foot_b),
                            ground(foot_a),
                        ],
                    );
                }
            }
            if way.kind != Way::ROAD && !path_like {
                continue;
            }
            // Dashes in the middle of a road that has two lanes and the
            // width for them; not round a roundabout, whose ring goes one
            // way, nor along a car park's aisle.
            if way.kind == Way::ROAD
                && way.surface() == Surface::Paved
                && !way.parking
                && way.lanes.is_some_and(|lanes| lanes >= 2)
                && way.width >= 5.0
                && !route
                    .roundabouts
                    .iter()
                    .any(|ring| crate::roundabout::on_a_ring(ring, way))
            {
                for k in (0..count - 1).step_by(3) {
                    let (a, b) = (ground_of(stretch[k]), ground_of(stretch[k + 1]));
                    let (ya, yb) = (stretch[k].y, stretch[k + 1].y);
                    let across = (b - a).perp().normalize_or_zero() * 0.06;
                    let corner = |p: Vec2| {
                        let t = (p - a).dot(b - a) / (b - a).length_squared().max(1e-6);
                        Vec3::new(p.x, ya + (yb - ya) * t + lift + 0.015, p.y)
                    };
                    m.quad_facing(
                        corner(a - across),
                        corner(a + across),
                        corner(b + across),
                        corner(b - across),
                        Vec3::Y,
                        rgb(0xe8e2d2),
                    );
                }
            }
            // Where the road cut another road, its mouth; a track's or a
            // path's where the route is no asphalt.
            for (end, cut) in [(0, cuts[0]), (count - 1, cuts[1])] {
                let throat =
                    |mouth: &&Mouth| Vec2::from(mouth.throat).distance(ground_of(stretch[end]));
                let nearest = route
                    .mouths
                    .iter()
                    .filter(|mouth| mouth.way == n)
                    .min_by(|a, b| throat(a).total_cmp(&throat(b)));
                if let Some(mouth) =
                    nearest.filter(|mouth| cut && throat(mouth) < 4.0 && opens(route, mouth))
                {
                    open_mouth(&mut m, route, mouth, edges[end], color);
                }
            }
        }
    }
    patches(&mut m, route, &ends);
    m
}

/// Where an edge of asphalt stands over the ground beside it, a face down
/// from it, away from `inside`: nothing to look under.
fn skirt(m: &mut FlatMesh, route: &Route, [a, b]: [Vec3; 2], inside: Vec3, color: [f32; 4]) {
    let foot = |p: Vec3| p.with_y(route.grid.height(p.x, p.z).min(p.y) - 0.05);
    if (a.y - foot(a).y).max(b.y - foot(b).y) < 0.12 || a.distance_squared(b) < 1e-4 {
        return;
    }
    let toward = ((a + b) / 2.0 - inside).with_y(0.0);
    m.quad_facing(a, b, foot(b), foot(a), toward, brighten(color, 0.8));
}

/// The mouth of a side road: the ground between the end of its band and
/// the edge of the route's road, over the stretch of that edge it opens.
/// It is made of the road's asphalt where the road has some, at the
/// height of the road along its edge, and comes down to the side road's
/// own. On each side of it, the end of the shoulder it interrupts.
pub fn open_mouth(
    m: &mut FlatMesh,
    route: &Route,
    mouth: &Mouth,
    end: (Vec3, Vec3),
    own: [f32; 4],
) {
    // The points of the edge it opens: on a loop, on from the line's last
    // to its first where the mouth goes on beyond them.
    let last_point = route.line.len() - 1;
    let goes_on = |at: usize| {
        route.mouths.iter().find(|other| {
            route.closed
                && other.way == mouth.way
                && other.side == mouth.side
                && !std::ptr::eq(*other, mouth)
                && if at == 0 {
                    other.points.1 == last_point
                } else {
                    other.points.0 == 0
                }
        })
    };
    let mut points: Vec<usize> = (mouth.points.0..=mouth.points.1).collect();
    if mouth.points.0 == 0
        && let Some(other) = goes_on(0)
    {
        points.splice(0..0, other.points.0..=last_point);
    }
    if mouth.points.1 == last_point
        && let Some(other) = goes_on(last_point)
    {
        points.extend(0..=other.points.1);
    }
    let (Some(&from), Some(&to)) = (points.first(), points.last()) else {
        return;
    };
    // A point of the road's edge, or `out` metres beyond it.
    let edge = |k: usize, out: f32, lift: f32| {
        let p = route.line[k];
        let along = heading(route, k);
        let right = Vec2::new(-along.y, along.x) * mouth.side;
        let at = Vec2::new(p[0], p[1]) + right * (route.half_width_at(k) + out);
        Vec3::new(at.x, p[2] + lift, at.y)
    };
    let paved = route.surfaces[mouth.index.min(route.surfaces.len() - 1)] == Surface::Paved;
    let color = if paved { asphalt() } else { own };
    let edges: Vec<Vec3> = points.iter().map(|k| edge(*k, 0.0, 0.04)).collect();
    let (Some(first), Some(last)) = (edges.first().copied(), edges.last().copied()) else {
        return;
    };
    // The two corners of the band's end: the one by the first point of
    // the stretch (the one further back along the road), and the other.
    let along = heading(route, mouth.index);
    let (near, far) = if Vec2::new(end.0.x - end.1.x, end.0.z - end.1.z).dot(along) <= 0.0 {
        end
    } else {
        (end.1, end.0)
    };
    let middle = (near + far) / 2.0;
    for pair in edges.windows(2) {
        m.tri_facing(middle, pair[0], pair[1], Vec3::Y, color);
    }
    m.tri_facing(middle, near, first, Vec3::Y, color);
    m.tri_facing(middle, last, far, Vec3::Y, color);
    skirt(m, route, [near, first], middle, color);
    skirt(m, route, [last, far], middle, color);
    if paved {
        // The end of the shoulder, or of the pavement, on each side;
        // not where another mouth opens the edge on beyond it (two ways
        // that come in together).
        // Of two that end at the same point, the end is the one's that
        // leans that way; on a loop, the edge goes on from its last point
        // to its first.
        let last_point = route.line.len() - 1;
        let open_on = |k: usize, after: bool| {
            route.mouths.iter().any(|other| {
                !std::ptr::eq(other, mouth)
                    && other.side == mouth.side
                    && opens(route, other)
                    && if after {
                        (other.points.0 <= k && k < other.points.1)
                            || (other.points.1 == k && leans(route, other) > leans(route, mouth))
                            || (route.closed && k == last_point && other.points.0 == 0)
                    } else {
                        (other.points.0 < k && k <= other.points.1)
                            || (other.points.0 == k && leans(route, other) < leans(route, mouth))
                            || (route.closed && k == 0 && other.points.1 == last_point)
                    }
            })
        };
        // Nor where the route's pavement goes on past the mouth, rounded
        // into its edges (`paved_past`).
        let opened = |k: usize| {
            if k == to {
                if k == 0 { last_point } else { k - 1 }
            } else {
                k
            }
        };
        let ends = [(first, from, near), (last, to, far)]
            .into_iter()
            .filter(|(_, k, _)| !open_on(*k, *k == to))
            .filter(|(_, k, _)| !paved_past(route, opened(*k), mouth.side));
        // Nor on the road, nor on a road that comes in there, its own
        // included.
        let line = Line::of(route);
        let others: Vec<&Way> = route
            .mouths
            .iter()
            .filter(|other| {
                other.side == mouth.side
                    && route.ways[other.way].kind == Way::ROAD
                    && other.points.0 <= to
                    && from <= other.points.1
            })
            .map(|other| &route.ways[other.way])
            .collect();
        let clear = |p: Vec3| {
            let road = line
                .off(p.x, p.z)
                .map_or(f32::INFINITY, |(d, k, _)| d - route.half_width_at(k));
            others.iter().fold(road, |clear, way| {
                way.points.windows(2).fold(clear, |clear, pair| {
                    let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
                    clear.min(to_segment(Vec2::new(p.x, p.z), a, b) - way.width / 2.0)
                })
            })
        };
        for (corner, k, band) in ends {
            let (lift, color) = if route.street_at(k) {
                (PAVEMENT_UP_M, rgb(PAVEMENT))
            } else {
                (-0.1, rgb(VERGE))
            };
            let outer = edge(k, route.shoulder_at(k), lift);
            fan_clear(m, &[corner, outer, band], &clear, color, None);
        }
    }
}

/// How far a side road leans along the route's road, forwards (up to 1)
/// or back, as it goes off: towards where it is some eight metres out,
/// whatever its last metres do (carried to the road the shortest way).
fn leans(route: &Route, mouth: &Mouth) -> f32 {
    let at = Vec2::from(mouth.at);
    let along = heading(route, mouth.index);
    let middle = route.line[mouth.index];
    let right = Vec2::new(-along.y, along.x) * mouth.side;
    let out = route.ways[mouth.way]
        .points
        .iter()
        .map(|p| Vec2::from(*p))
        .filter(|p| {
            (4.0..=15.0).contains(&p.distance(at))
                && (*p - Vec2::new(middle[0], middle[1])).dot(right) > 0.0
        })
        .min_by(|a, b| {
            (a.distance(at) - 8.0)
                .abs()
                .total_cmp(&(b.distance(at) - 8.0).abs())
        });
    out.map_or(Vec2::from(mouth.away), |p| (p - at).normalize_or_zero())
        .dot(along)
}

/// Where ways end together, a patch of ground fills the corner their
/// square ends leave open: as wide as the widest of them, and made of it,
/// level at the height the widest ends at (`ends`: each way's first and
/// last point, `true` for the last). Not where they end together on the
/// route's road, whose mouths join them to it.
pub fn patches(m: &mut FlatMesh, route: &Route, ends_at: &HashMap<(usize, bool), f32>) {
    let g = &route.grid;
    let line = Line::of(route);
    let car_parks = crate::car_park::Paved::of(route);
    let joins = |way: &Way| way.kind != Way::STREAM && way.heights.is_none();
    let mut ends: Near<(usize, [f32; 2])> = Near::new();
    for (n, way) in route.ways.iter().enumerate().filter(|(_, way)| joins(way)) {
        for end in [way.points.first(), way.points.last()]
            .into_iter()
            .flatten()
        {
            ends.add(end[0], end[1], (n, *end));
        }
    }
    for (n, way) in route.ways.iter().enumerate().filter(|(_, way)| joins(way)) {
        for (last, end) in [(false, way.points.first()), (true, way.points.last())] {
            let Some(end) = end else {
                continue;
            };
            let here = Vec2::from(*end);
            // The others that end here; the widest of all makes the patch,
            // and the first of them draws it.
            let others: Vec<usize> = ends
                .around(end[0], end[1])
                .filter(|(other, at)| *other != n && Vec2::from(*at).distance(here) < 1.5)
                .map(|(other, _)| other)
                .collect();
            let wider = |a: usize, b: usize| {
                let (wa, wb) = (route.ways[a].width, route.ways[b].width);
                wa > wb || (wa == wb && a < b)
            };
            if others.is_empty() || others.iter().any(|other| wider(*other, n)) {
                continue;
            }
            // Ends that meet on the route's road (carried onto it,
            // `junction.rs`) are its mouths' to join: a patch there would
            // spill over its far side.
            if line
                .off(here.x, here.y)
                .is_some_and(|(d, k, _)| d < route.half_width_at(k) + 1.0)
            {
                continue;
            }
            let (radius, lift) = (way.width / 2.0, lift_of(way.kind));
            let color = way_color(way);
            if painted(way) {
                // In a car park, its asphalt.
                if car_parks.hold(here) {
                    continue;
                }
                // Painted on the ground, as they are.
                let around = |k: usize| {
                    let turn = k as f32 / 8.0 * std::f32::consts::TAU;
                    (here + Vec2::new(turn.cos(), turn.sin()) * radius, color)
                };
                for k in 0..8 {
                    crate::drape::triangle(
                        m,
                        g,
                        [(here, color), around(k), around((k + 1) % 8)],
                        lift,
                    );
                }
                continue;
            }
            let y = ends_at
                .get(&(n, last))
                .copied()
                .unwrap_or_else(|| g.height(here.x, here.y))
                + lift;
            let around: Vec<Vec3> = (0..8)
                .map(|k| {
                    let turn = k as f32 / 8.0 * std::f32::consts::TAU;
                    let at = here + Vec2::new(turn.cos(), turn.sin()) * radius;
                    Vec3::new(at.x, y, at.y)
                })
                .collect();
            let centre = Vec3::new(here.x, y, here.y);
            for k in 0..8 {
                m.tri_facing(centre, around[k], around[(k + 1) % 8], Vec3::Y, color);
            }
        }
    }
}

/// How far a street lamp's post stands from the edge of another road's
/// asphalt, at least, metres; and from the carriageway of its own road
/// where the route comes by again (along the same street, the kerbs of
/// the two rides of it are one).
const LAMP_CLEARS_M: f32 = 0.3;
const LAMP_CLEARS_AGAIN_M: f32 = 0.05;

/// The street lamps of the villages: every thirty metres along a street,
/// on one side then the other, at the kerb, their arm over the road five
/// metres up. The posts, and apart the lamps, which glow at night.
/// None stands on asphalt: not on the route's road where it comes by
/// again (`Again`: a crossing it rides twice), nor on another road's
/// (one that comes in, beyond the mouth the kerb stops at).
/// The lamps along the streets: their posts, their heads, and where their
/// light comes from.
pub fn street_lamps(route: &Route) -> (FlatMesh, FlatMesh, Vec<Vec3>) {
    let (mut posts, mut heads, mut lights) = (FlatMesh::new(), FlatMesh::new(), Vec::new());
    let every = (30.0 / route.step().max(0.5)).round().max(1.0) as usize;
    let (grey, last) = (rgb(0x5a5e64), route.line.len() - 1);
    let (again, ways) = (Again::of(route), Ways::of(route));
    let on_asphalt = |k: usize, foot: Vec3| {
        again.clear(k, foot) < LAMP_CLEARS_AGAIN_M
            || ways.within(foot.x, foot.z, |way| {
                (way.kind == Way::ROAD && way.surface() == Surface::Paved)
                    .then_some(way.width / 2.0 + LAMP_CLEARS_M)
            })
    };
    for (n, k) in (0..route.line.len()).step_by(every).enumerate() {
        let side = if n % 2 == 0 { 1.0 } else { -1.0 };
        // Beside a crossing, not where its kerb is dropped.
        let k = if crate::pavement::by_a_crossing(route, k as f32 * route.step(), 2.6) {
            (k + (4.0 / route.step()).ceil() as usize).min(last)
        } else {
            k
        };
        if !route.street_at(k)
            || route.in_tunnel(k)
            || (k.saturating_sub(2)..=k + 2).any(|at| route.in_mouth(at, side))
        {
            continue;
        }
        let (a, b) = (
            route.line[k.saturating_sub(1)],
            route.line[(k + 1).min(last)],
        );
        let ahead = Vec3::new(b[0] - a[0], 0.0, b[1] - a[1]).normalize_or(Vec3::X);
        let out = Vec3::new(-ahead.z, 0.0, ahead.x) * side;
        let beside = route.beside(k);
        let p = route.line[k];
        // On the kerb, between the road and where people walk.
        let foot = Vec3::new(p[0], p[2] + beside.raised, p[1]) + out * (beside.edge + 0.12);
        if on_asphalt(k, foot) {
            continue;
        }
        let top = foot + Vec3::Y * 5.2;
        let over = top - out * 1.1;
        posts.beam(foot, top, 0.12, grey);
        posts.beam(top, over + out * 0.1, 0.08, grey);
        let turn = Quat::from_rotation_arc(Vec3::X, out);
        posts.cuboid(
            over - Vec3::Y * 0.06,
            Vec3::new(0.32, 0.07, 0.16),
            turn,
            grey,
        );
        heads.cuboid(
            over - Vec3::Y * 0.14,
            Vec3::new(0.28, 0.025, 0.13),
            turn,
            [1.0; 4],
        );
        lights.push(over - Vec3::Y * 0.25);
    }
    (posts, heads, lights)
}

/// Where the light of lit windows falls: a little in front of each side
/// of a house that has some, one for the windows a few metres apart.
pub fn lights_of(windows: &FlatMesh) -> Vec<Vec3> {
    let mut sides: std::collections::BTreeMap<(i32, i32, i32), (Vec3, Vec3, f32)> =
        std::collections::BTreeMap::new();
    for (middle, facing) in windows.quad_middles() {
        let key = (
            (middle.x / 6.0).floor() as i32,
            (middle.z / 6.0).floor() as i32,
            (facing.z.atan2(facing.x) / std::f32::consts::FRAC_PI_2).round() as i32,
        );
        let side = sides.entry(key).or_insert((Vec3::ZERO, Vec3::ZERO, 0.0));
        side.0 += middle;
        side.1 += facing;
        side.2 += 1.0;
    }
    sides
        .into_values()
        .map(|(sum, facing, n)| sum / n + facing.normalize_or_zero() * 1.6)
        .collect()
}

/// A few clouds over the country, flat underneath.
pub fn clouds(route: &Route) -> FlatMesh {
    let g = &route.grid;
    let centre = Vec3::new(
        g.x0 + g.nx as f32 * g.cell / 2.0,
        0.0,
        g.z0 + g.nz as f32 * g.cell / 2.0,
    );
    let (white, shade) = (rgb(0xfbf8f1), rgb(0xd9d6d2));
    let mut m = FlatMesh::new();
    for n in 0..34u32 {
        let turn = chance(n, 21) * std::f32::consts::TAU;
        let away = 600.0 + chance(n, 22).sqrt() * 4200.0;
        let at = centre
            + Vec3::new(
                turn.cos() * away,
                330.0 + chance(n, 23) * 260.0,
                turn.sin() * away,
            );
        let size = 70.0 + chance(n, 24) * 110.0;
        for puff in 0..4u32 {
            let aside = Vec3::new(
                (chance(n, 30 + puff) - 0.5) * size * 2.2,
                chance(n, 40 + puff) * size * 0.18,
                (chance(n, 50 + puff) - 0.5) * size * 1.1,
            );
            let radius = size * (0.55 + chance(n, 60 + puff) * 0.5);
            m.icosahedron(
                at + aside,
                Vec3::new(radius, radius * 0.38, radius * 0.8),
                shade,
                white,
            );
        }
    }
    m
}

/// The clouds the weather adds to a fine day's.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    /// As many again, and more.
    More,
    /// A low grey sheet over all of the sky.
    Sheet,
}

pub fn more_clouds(route: &Route, layer: Layer) -> FlatMesh {
    let g = &route.grid;
    let centre = Vec3::new(
        g.x0 + g.nx as f32 * g.cell / 2.0,
        0.0,
        g.z0 + g.nz as f32 * g.cell / 2.0,
    );
    let (count, low, high, white, shade) = match layer {
        Layer::More => (90u32, 330.0, 280.0, rgb(0xf4f2ee), rgb(0xc9c8c8)),
        Layer::Sheet => (230, 250.0, 120.0, rgb(0xc4c6ca), rgb(0x9a9ea5)),
    };
    let first = if layer == Layer::More { 1000 } else { 2000 };
    let mut m = FlatMesh::new();
    for n in first..first + count {
        let turn = chance(n, 21) * std::f32::consts::TAU;
        let away = chance(n, 22).sqrt() * 4800.0;
        let at = centre
            + Vec3::new(
                turn.cos() * away,
                low + chance(n, 23) * high,
                turn.sin() * away,
            );
        let size = match layer {
            Layer::More => 70.0 + chance(n, 24) * 120.0,
            Layer::Sheet => 220.0 + chance(n, 24) * 160.0,
        };
        for puff in 0..3u32 {
            let aside = Vec3::new(
                (chance(n, 30 + puff) - 0.5) * size * 2.0,
                chance(n, 40 + puff) * size * 0.12,
                (chance(n, 50 + puff) - 0.5) * size * 1.2,
            );
            let radius = size * (0.6 + chance(n, 60 + puff) * 0.45);
            m.icosahedron(
                at + aside,
                Vec3::new(radius, radius * 0.3, radius * 0.85),
                shade,
                white,
            );
        }
    }
    m
}

/// A flat face of four corners, seen from outside `inside`.
pub fn face(m: &mut FlatMesh, a: Vec3, b: Vec3, c: Vec3, d: Vec3, inside: Vec3, color: [f32; 4]) {
    m.tri_outward(a, b, c, inside, color);
    m.tri_outward(a, c, d, inside, color);
}

/// The colour of a window's glass: what a lit window is told by.
pub const GLASS: u32 = 0x3f4c5a;
/// The glass of a church's windows, as deep as the old masters' pot
/// metal: cobalt, ruby, gold, emerald, violet, azure, and the pale glass
/// of faces and hands.
const COBALT: u32 = 0x1b3a94;
const RUBY: u32 = 0x9c0f26;
const GOLD: u32 = 0xd89a16;
const EMERALD: u32 = 0x13703a;
const VIOLET: u32 = 0x4a1f80;
const AZURE: u32 = 0x2468c0;
const FLESH: u32 = 0xe6caa0;
/// The colours of a church's stained glass: what lit stained glass is
/// told by.
pub const STAINED: [u32; 7] = [COBALT, RUBY, GOLD, EMERALD, VIOLET, AZURE, FLESH];
/// The lead between the pieces of stained glass, and how wide it shows,
/// metres, at most.
const LEAD: u32 = 0x2a2724;
const LEAD_M: f32 = 0.018;
/// How far in front of the one before each layer of a window's figure
/// is, metres: its lead, then its glass halfway.
const LAYER_M: f32 = 0.005;
/// How many of the lancets show a cyclist rather than a saint.
const CYCLISTS: f32 = 0.18;

/// The colour stained glass or a clock's face glows in at night, lit
/// from behind: the glass its own, deep; a face a warm white, not as
/// bright as its paint by day.
pub fn lit_from_behind(color: [f32; 4]) -> [f32; 4] {
    if color == rgb(crate::steeple::DIAL) {
        rgb(crate::steeple::DIAL_LIT)
    } else {
        color
    }
}

/// A piece of glass as it shows in its lead: a convex outline drawn in
/// by the lead's width, or less on a small piece.
fn in_its_lead(corners: &[Vec2]) -> Vec<Vec2> {
    let n = corners.len();
    let area = twice_area(corners);
    let perimeter: f32 = (0..n)
        .map(|k| corners[k].distance(corners[(k + 1) % n]))
        .sum();
    if n < 3 || perimeter <= 0.0 {
        return corners.to_vec();
    }
    // As wide as the lead, but no more than a third of the piece's
    // narrowest (twice its area over its perimeter, for a round one).
    let lead = LEAD_M.min(area.abs() / perimeter * 0.35);
    let turn = area.signum();
    let side = |k: usize| {
        let (a, b) = (corners[k], corners[(k + 1) % n]);
        let along = (b - a).normalize_or_zero();
        (a + Vec2::new(-along.y, along.x) * turn * lead, along)
    };
    (0..n)
        .map(|k| {
            let ((p, d), (q, e)) = (side((k + n - 1) % n), side(k));
            let across = d.perp_dot(e);
            if across.abs() < 1e-4 {
                return q;
            }
            p + d * (q - p).perp_dot(e) / across
        })
        .collect()
}
/// How long a church's wall is at least to have a lancet: a bay between
/// two buttresses.
const LANCET_BAY_M: f32 = 1.8;

/// The windows, shutters and door of a wall from `from` to `to` (at the
/// foot of the wall), `tall` high, seen from the side `out` points to.
pub fn openings(m: &mut FlatMesh, from: Vec3, to: Vec3, tall: f32, out: Vec3, kind: u8, n: u32) {
    openings_in(m, from, to, tall, out, kind, n, &Facade::UNKNOWN, None);
}

/// How high the ground is at a point `(x, z)`.
pub type Ground<'a> = &'a dyn Fn(f32, f32) -> f32;

/// How far above the ground in front of it a window's sill has to be:
/// lower, it would be in the ground.
const ABOVE_GROUND_M: f32 = 0.25;
/// How far a door's foot may be under the ground in front of it: a step
/// down.
const DOOR_UNDER_M: f32 = 0.3;
/// How far from the road's middle line the street in front of a house is
/// the road's height, its pavement's.
const STREET_M: f32 = 7.0;

/// The same, as a house's `Facade` has them. A house on a slope stands on
/// the lowest of its ground (`ground`, when it is known): on its uphill
/// side, what would be in the ground is not there, as on a house whose
/// ground floor is half in the slope.
#[allow(clippy::too_many_arguments)]
pub fn openings_in(
    m: &mut FlatMesh,
    from: Vec3,
    to: Vec3,
    tall: f32,
    out: Vec3,
    kind: u8,
    n: u32,
    facade: &Facade,
    ground: Option<Ground<'_>>,
) {
    openings_beside(m, from, to, tall, out, kind, n, facade, ground, &[]);
}

/// The same, but for what the fronts of its shops take of the wall
/// (`holes`, `shop.rs`).
#[allow(clippy::too_many_arguments)]
fn openings_beside(
    m: &mut FlatMesh,
    from: Vec3,
    to: Vec3,
    tall: f32,
    out: Vec3,
    kind: u8,
    n: u32,
    facade: &Facade,
    ground: Option<Ground<'_>>,
    holes: &[Hole],
) {
    let fronts = on_the_wall(holes, Vec2::new(from.x, from.z), Vec2::new(to.x, to.z));
    // Whether a front is where an opening `width` wide would be, its foot
    // `foot` over the wall's.
    let by_a_shop = |centre: f32, foot: f32, width: f32| {
        fronts.iter().any(|(s0, s1, hole)| {
            centre + width / 2.0 + 0.3 > *s0
                && centre - width / 2.0 - 0.3 < *s1
                && from.y + foot - 0.15 < hole.sign
        })
    };
    let length = from.distance(to);
    let along = (to - from) / length.max(1e-3);
    let (glass, door) = (rgb(GLASS), rgb(0x6b4a34));
    let shutters = [0x7f97aa, 0x6b8c6d, 0x8c4d3c, 0xd9d2c0, 0x5d7186].map(rgb);
    let shutter = shutters[(chance(n, 11) * shutters.len() as f32) as usize % shutters.len()];
    let pane =
        |m: &mut FlatMesh, centre: f32, foot: f32, width: f32, height: f32, color: [f32; 4]| {
            let a = from + along * (centre - width / 2.0) + Vec3::Y * foot + out * 0.05;
            let b = a + along * width;
            m.quad_facing(a, b, b + Vec3::Y * height, a + Vec3::Y * height, out, color);
        };
    // Whether the ground in front of an opening `width` wide, `centre`
    // along the wall, rises above `line` (over the wall's foot).
    let above = |centre: f32, line: f32, width: f32| {
        ground.is_some_and(|ground| {
            [-0.5, 0.0, 0.5].iter().any(|k| {
                let at = from + along * (centre + k * width) + out * 0.6;
                ground(at.x, at.z) > from.y + line
            })
        })
    };
    let church = matches!(kind, Building::CHURCH | Building::CHAPEL);
    let (spacing, width, height, storey) = if church {
        (5.0, 0.9, (tall * 0.5).min(4.5), tall)
    } else {
        match facade.era {
            Era::Old => (3.0, 0.85, 1.4, 2.8),
            Era::Recent => (3.6, 1.25, 1.2, 2.7),
            _ => (3.3, 1.0, 1.25, 2.8),
        }
    };
    // A church has a lancet in every bay between its buttresses, and on
    // every side of its apse.
    let columns = if church && length >= LANCET_BAY_M {
        ((length / spacing).floor() as u32).max(1)
    } else {
        // One where a pane and its shutters fit: a front that curves is
        // made of walls of two or three metres.
        ((length / spacing).floor() as u32).max(u32::from(length >= width + 0.9))
    };
    let mut storeys = ((tall - 0.6) / storey).floor().clamp(1.0, 4.0) as u32;
    let mut storey = storey;
    // As many rows as the house has floors, if they fit.
    if let Some(floors) = facade.floors.filter(|_| !church) {
        let fit = ((tall - 0.4) / 2.3).floor().max(1.0) as u32;
        // No fewer than its height makes likely: the registry counts one
        // floor of some houses 7 m high, whose walls were bare above it.
        let likely = ((tall - 0.6) / 3.5).floor().max(1.0) as u32;
        storeys = floors.max(likely).clamp(1, fit).min(8);
        storey = ((tall - 0.4) / storeys as f32).clamp(2.3, 3.4);
    }
    // Shutters on an old house, and on one nothing is known of; on half of
    // those of the middle years; on a recent one, the box of a roller
    // shutter above each window.
    let (side_shutters, roller) = match facade.era {
        Era::Old | Era::Unknown => (true, false),
        Era::Middle => (chance(n, 14) < 0.6, false),
        Era::Recent => (false, true),
    };
    if columns == 0 || tall < 1.9 {
        return;
    }
    // A low house, of one floor under its gutter: its windows lower and
    // shorter, and its door no higher than its walls.
    let low = !church && tall < 2.8;
    let (sill, height) = if low {
        (0.75, height.min(tall - 1.0))
    } else {
        (0.95, height)
    };
    let door_high = 2.1f32.min(tall - 0.15);
    // One door per house, on a wall chosen by the house itself.
    let door_at = (!church && length >= spacing && chance(n, 12) < 0.55)
        .then(|| (chance(n, 13) * columns as f32) as u32 % columns);
    for column in 0..columns {
        let centre = (column as f32 + 0.5) / columns as f32 * length;
        for level in 0..storeys {
            let foot = 0.4
                + if church {
                    tall * 0.3
                } else {
                    sill + level as f32 * storey
                };
            if foot + height > tall + 0.3 || height < 0.6 {
                continue;
            }
            // A door the ground in front of it would bury is a window.
            if level == 0 && door_at == Some(column) && !above(centre, 0.4 + DOOR_UNDER_M, 1.0) {
                if by_a_shop(centre, 0.4, 1.0) {
                    continue;
                }
                pane(m, centre, 0.4, 1.0, door_high, door);
                // Its letter box, on the wall beside it.
                if ground.is_some() && length > 3.0 {
                    let at = from + along * (centre + 0.82) + out * 0.08 + Vec3::Y * 1.6;
                    let turn = Quat::from_rotation_y((-along.z).atan2(along.x));
                    let colors = [0x3f5a4a, 0xd8d5cf, 0x6e2f35, 0x4a5560];
                    let paint = colors[(chance(n, 93) * 4.0) as usize % 4];
                    m.cuboid(at, Vec3::new(0.15, 0.17, 0.07), turn, rgb(paint));
                }
                continue;
            }
            if above(centre, foot - ABOVE_GROUND_M, width) || by_a_shop(centre, foot, width + 0.8) {
                continue;
            }
            if let Some(frame) = facade.dressing.filter(|_| !church) {
                let a = from
                    + along * (centre - width / 2.0 - 0.15)
                    + Vec3::Y * (foot - 0.15)
                    + out * 0.03;
                let b = a + along * (width + 0.3);
                let up = Vec3::Y * (height + 0.3);
                m.quad_facing(a, b, b + up, a + up, out, frame);
            }
            if church {
                stained_glass(
                    m,
                    from + along * centre + Vec3::Y * foot,
                    along,
                    out,
                    width,
                    height,
                    n + column,
                );
                continue;
            }
            pane(m, centre, foot, width, height, glass);
            if roller && !church {
                pane(m, centre, foot + height, width + 0.1, 0.22, rgb(0xe9e6df));
            }
            if !church && side_shutters {
                for side in [-1.0, 1.0] {
                    pane(
                        m,
                        centre + side * (width / 2.0 + 0.2),
                        foot,
                        0.36,
                        height,
                        shutter,
                    );
                }
            }
        }
    }
}

/// The roof of a house with wings that slopes up from every wall: the
/// outline drawn in, turned the way `triangles_of` turns it (against the
/// clock), and how high the roof rises to it. As far in as the roof's
/// slope `rise` over half the house's width `half` makes it rise, within
/// reason; less where the house is narrow; none where nothing fits.
pub fn hipped(outline: &[Vec2], rise: f32, half: f32) -> Option<(Vec<Vec2>, f32)> {
    let slope = (rise / half.max(1.0)).clamp(0.45, 1.2);
    let wanted = (rise / slope).clamp(1.0, 3.5);
    [1.0, 0.7, 0.5, 0.35]
        .iter()
        .map(|share| wanted * share)
        .filter(|d| *d >= 0.8)
        .find_map(|d| drawn_in(outline, d).map(|inner| (inner, d * slope)))
}

/// An outline with each wall moved `d` inwards, parallel to itself:
/// against the clock, and none where that would turn it inside out or
/// cross itself.
pub fn drawn_in(outline: &[Vec2], d: f32) -> Option<Vec<Vec2>> {
    let ring: Vec<Vec2> = if twice_area(outline) < 0.0 {
        outline.iter().rev().copied().collect()
    } else {
        outline.to_vec()
    };
    let n = ring.len();
    if n < 3 {
        return None;
    }
    let inward = |k: usize| {
        let e = ring[(k + 1) % n] - ring[k];
        Vec2::new(-e.y, e.x).normalize_or_zero()
    };
    let inner: Vec<Vec2> = (0..n)
        .map(|k| {
            let (before, after) = (inward((k + n - 1) % n), inward(k));
            let bisector = before + after;
            let cos = (1.0 + before.dot(after)) / 2.0;
            if cos < 0.05 || bisector.length_squared() < 1e-6 {
                return ring[k] + after * d;
            }
            ring[k] + bisector.normalize() * d / cos.sqrt()
        })
        .collect();
    // Each wall keeps its way, and no two cross.
    for k in 0..n {
        let (old, new) = (ring[(k + 1) % n] - ring[k], inner[(k + 1) % n] - inner[k]);
        if new.dot(old) <= 0.0 || new.length() < 0.15 {
            return None;
        }
    }
    let crosses = |a: Vec2, b: Vec2, c: Vec2, e: Vec2| {
        let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).perp_dot(r - p);
        side(a, b, c) * side(a, b, e) < 0.0 && side(c, e, a) * side(c, e, b) < 0.0
    };
    for i in 0..n {
        for j in i + 2..n {
            if (j + 1) % n == i {
                continue;
            }
            if crosses(inner[i], inner[(i + 1) % n], inner[j], inner[(j + 1) % n]) {
                return None;
            }
        }
    }
    // Still turned the same way, and nothing of it near the walls.
    if twice_area(&inner) <= 0.0 || inner.iter().any(|p| to_outline(&ring, *p) < d * 0.5) {
        return None;
    }
    Some(inner)
}

/// A church's window: a lancet of stained glass in a frame of stone, its
/// point above; `foot` the middle of its sill on the wall, `along` the
/// wall, `out` the way it faces. Its glass is in pieces held by lead, as
/// in the old windows: down each side a border, gold between pieces of
/// its colour; between them a ground of small pieces; on it a saint, a
/// halo round the head and a book in hand, or now and then, in a
/// medallion of sky, a cyclist (with a halo too: the riders' own saint).
pub fn stained_glass(
    m: &mut FlatMesh,
    foot: Vec3,
    along: Vec3,
    out: Vec3,
    width: f32,
    height: f32,
    n: u32,
) {
    let (stone, lead) = (rgb(0xcbbf9f), rgb(LEAD));
    let v = Vec2::new;
    let at = |p: Vec2, off: f32| foot + along * p.x + Vec3::Y * p.y + out * off;
    // A piece `off` in front of the wall: a convex outline, flat.
    let piece = |m: &mut FlatMesh, corners: &[Vec2], off: f32, color: [f32; 4]| {
        for k in 1..corners.len().saturating_sub(1) {
            m.tri_facing(
                at(corners[0], off),
                at(corners[k], off),
                at(corners[k + 1], off),
                out,
                color,
            );
        }
    };
    // A piece of glass on the lead behind it, which shows round it.
    let glass = |m: &mut FlatMesh, corners: &[Vec2], off: f32, color: u32| {
        piece(m, &in_its_lead(corners), off, rgb(color));
    };
    // One laid over others, in its own lead: on the figure's `layer`.
    let back = 0.065;
    let over = |m: &mut FlatMesh, corners: &[Vec2], layer: u32, color: u32| {
        let off = back + (layer + 1) as f32 * LAYER_M;
        piece(m, corners, off, lead);
        piece(m, &in_its_lead(corners), off + LAYER_M / 2.0, rgb(color));
    };
    let round = |middle: Vec2, r: f32, sides: u32| -> Vec<Vec2> {
        (0..sides)
            .map(|k| {
                let a = (k as f32 + 0.5) / sides as f32 * std::f32::consts::TAU;
                middle + v(a.cos(), a.sin()) * r
            })
            .collect()
    };
    let half = width / 2.0;
    let point = width * 0.6;
    // The stone round it, and the lead behind the pieces.
    let arch = |wider: f32, below: f32, above: f32| {
        [
            v(-half - wider, -below),
            v(half + wider, -below),
            v(half + wider, height),
            v(0.0, height + point + above),
            v(-half - wider, height),
        ]
    };
    let rim = 0.12;
    piece(m, &arch(rim, rim, rim * 1.6), 0.04, stone);
    piece(m, &arch(0.0, 0.0, 0.0), 0.055, lead);
    // A ground of cobalt in a border of ruby, or the other way round, a
    // lighter piece here and there.
    let (ground, border, lighter) = if chance(n, 41) < 0.35 {
        (RUBY, COBALT, VIOLET)
    } else {
        (COBALT, RUBY, AZURE)
    };
    let side = (width * 0.14).clamp(0.07, 0.16);
    let rows = ((height / 0.3).round() as u32).max(2);
    let high = height / rows as f32;
    for j in 0..rows {
        let (y0, y1) = (j as f32 * high, (j + 1) as f32 * high);
        let color = if j % 2 == 0 { border } else { GOLD };
        for (x0, x1) in [(-half, -half + side), (half - side, half)] {
            glass(
                m,
                &[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)],
                back,
                color,
            );
        }
    }
    let (left, field) = (-half + side, width - 2.0 * side);
    let rows = ((height / 0.26).round() as u32).max(2);
    let high = height / rows as f32;
    for j in 0..rows {
        for i in 0..2u32 {
            let (x0, x1) = (
                left + field * i as f32 / 2.0,
                left + field * (i + 1) as f32 / 2.0,
            );
            let (y0, y1) = (j as f32 * high, (j + 1) as f32 * high);
            let color = if chance(n + i * 7 + j * 13, 17) < 0.2 {
                lighter
            } else {
                ground
            };
            glass(
                m,
                &[v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)],
                back,
                color,
            );
        }
    }
    // Its point: a piece of the border's colour each side, gold above.
    let (top, tip) = (height, height + point);
    glass(
        m,
        &[v(-half, top), v(0.0, top), v(0.0, top + point * 0.5)],
        back,
        border,
    );
    glass(
        m,
        &[v(0.0, top), v(half, top), v(0.0, top + point * 0.5)],
        back,
        border,
    );
    glass(
        m,
        &[
            v(-half * 0.45, top + point * 0.55),
            v(half * 0.45, top + point * 0.55),
            v(0.0, tip),
        ],
        back,
        GOLD,
    );
    // The figure, turned one way or the other.
    let facing = if chance(n, 46) < 0.5 { 1.0 } else { -1.0 };
    if chance(n, 43) >= CYCLISTS {
        // A saint standing on a mound: a robe, a mantle over it, a book.
        let tall = (height * 0.62).min(field * 2.6);
        let base = (height - tall) * 0.4;
        let s = |x: f32, y: f32| v(x * tall * facing, base + y * tall);
        let pick = |salt: u32, not: &[u32]| {
            let options: Vec<u32> = [RUBY, EMERALD, VIOLET, COBALT, AZURE]
                .into_iter()
                .filter(|c| !not.contains(c))
                .collect();
            options[(chance(n, salt) * options.len() as f32) as usize % options.len()]
        };
        let robe = pick(44, &[ground, lighter]);
        let mantle = pick(45, &[ground, lighter, robe]);
        let mound = if robe == EMERALD { GOLD } else { EMERALD };
        over(
            m,
            &[s(-0.19, -0.05), s(0.19, -0.05), s(0.19, 0.0), s(-0.19, 0.0)],
            0,
            mound,
        );
        over(m, &round(s(0.0, 0.815), 0.1 * tall, 10), 0, GOLD);
        // Under a gable of gold.
        over(m, &[s(-0.22, 0.95), s(0.22, 0.95), s(0.0, 1.12)], 0, GOLD);
        over(
            m,
            &[s(-0.12, 0.975), s(0.12, 0.975), s(0.0, 1.07)],
            1,
            border,
        );
        over(
            m,
            &[s(-0.17, 0.0), s(0.17, 0.0), s(0.085, 0.72), s(-0.085, 0.72)],
            1,
            robe,
        );
        over(
            m,
            &[s(-0.17, 0.0), s(-0.03, 0.0), s(0.07, 0.55), s(-0.085, 0.7)],
            2,
            mantle,
        );
        over(
            m,
            &[s(0.0, 0.42), s(0.12, 0.45), s(0.11, 0.54), s(-0.01, 0.51)],
            3,
            GOLD,
        );
        over(m, &round(s(0.0, 0.8), 0.062 * tall, 8), 3, FLESH);
    } else {
        // In a medallion of sky, a cyclist in the yellow jersey.
        let r = (field * 0.5).min(height * 0.3);
        let middle = v(0.0, height * 0.45);
        let c = |x: f32, y: f32| middle + v(x * facing, y) * r;
        let bar = |a: Vec2, b: Vec2, wide: f32| {
            let along = (b - a).normalize_or_zero();
            let across = v(-along.y, along.x) * wide * r / 2.0;
            [a - across, b - across, b + across, a + across]
        };
        over(m, &round(middle, r, 14), 0, GOLD);
        over(m, &round(middle, r * 0.84, 14), 1, AZURE);
        // Its wheels: a tyre of lead round the sky.
        for x in [-0.42, 0.42] {
            let hub = c(x, -0.3);
            piece(m, &round(hub, 0.28 * r, 12), back + 3.0 * LAYER_M, lead);
            glass(m, &round(hub, 0.22 * r, 12), back + 3.5 * LAYER_M, AZURE);
        }
        let (rear, bracket, saddle, stem, front) = (
            c(-0.42, -0.3),
            c(0.0, -0.3),
            c(-0.12, 0.12),
            c(0.33, 0.1),
            c(0.42, -0.3),
        );
        for (a, b) in [
            (rear, bracket),
            (rear, saddle),
            (bracket, saddle),
            (saddle, stem),
            (bracket, stem),
            (stem, front),
        ] {
            over(m, &bar(a, b, 0.09), 3, RUBY);
        }
        let (hip, knee, pedal, shoulder, hands) = (
            c(-0.1, 0.16),
            c(0.12, -0.02),
            c(0.02, -0.32),
            c(0.2, 0.42),
            c(0.36, 0.14),
        );
        over(m, &bar(knee, pedal, 0.09), 4, FLESH);
        over(m, &bar(hip, knee, 0.13), 5, COBALT);
        over(m, &round(c(0.3, 0.58), 0.15 * r, 10), 5, GOLD);
        over(m, &bar(hip, shoulder, 0.17), 6, GOLD);
        over(m, &bar(shoulder, hands, 0.07), 7, FLESH);
        over(m, &round(c(0.3, 0.56), 0.09 * r, 8), 7, FLESH);
        let helmet: Vec<Vec2> = (0..=6)
            .map(|k| {
                let a = k as f32 / 6.0 * std::f32::consts::PI;
                c(0.3 + 0.1 * a.cos(), 0.58 + 0.1 * a.sin())
            })
            .collect();
        over(m, &helmet, 8, EMERALD);
    }
}

/// Cuts a simple outline into triangles: ears off, one at a time. A
/// corner on a straight wall (or the tip of a spike that goes out and
/// back) cuts nothing off and is let go; where an outline touches or
/// crosses itself and no ear is left, the most pointed corner is cut off
/// all the same, so that a roof is never left with a hole.
pub fn triangles_of(outline: &[Vec2]) -> Vec<[Vec2; 3]> {
    let turn = |a: Vec2, b: Vec2, c: Vec2| (b - a).perp_dot(c - a);
    let mut ring: Vec<Vec2> = outline.to_vec();
    if twice_area(&ring) < 0.0 {
        ring.reverse();
    }
    let mut out = Vec::new();
    while ring.len() > 3 {
        let count = ring.len();
        let corner = |k: usize| {
            (
                ring[(k + count - 1) % count],
                ring[k],
                ring[(k + 1) % count],
            )
        };
        // How sharply the outline turns at a corner: the sine of its turn.
        let sine = |k: usize| {
            let (a, b, c) = corner(k);
            turn(a, b, c) / ((b - a).length() * (c - b).length()).max(1e-6)
        };
        if let Some(k) = (0..count).find(|&k| sine(k).abs() < 1e-4) {
            ring.remove(k);
            continue;
        }
        // Nothing of the outline in the ear, on its edges either; or, once
        // no such ear is left, nothing well inside it.
        let ear = |k: usize, margin: f32| {
            let (a, b, c) = corner(k);
            turn(a, b, c) > 1e-4
                && !ring.iter().any(|&p| {
                    p != a
                        && p != b
                        && p != c
                        && turn(a, b, p) >= margin
                        && turn(b, c, p) >= margin
                        && turn(c, a, p) >= margin
                })
        };
        let k = (0..count)
            .find(|&k| ear(k, 0.0))
            .or_else(|| (0..count).find(|&k| ear(k, 1e-3)))
            .or_else(|| {
                (0..count)
                    .filter(|&k| sine(k) > 0.0)
                    .max_by(|&i, &j| sine(i).total_cmp(&sine(j)))
            });
        let Some(k) = k else { break };
        let (a, b, c) = corner(k);
        out.push([a, b, c]);
        ring.remove(k);
    }
    if ring.len() == 3 {
        out.push([ring[0], ring[1], ring[2]]);
    }
    out
}

/// The ground in front of a house's walls: the land's, and in a street the
/// road's and its pavement's, when they are higher.
fn ground_of<'a>(g: &'a Grid, road: &'a Corridor) -> impl Fn(f32, f32) -> f32 + 'a {
    move |x, z| {
        let land = g.height(x, z);
        match road.height_near(Vec2::new(x, z), STREET_M) {
            Some(street) => land.max(street + PAVEMENT_UP_M),
            None => land,
        }
    }
}

/// How much of its height a house on a slope shows on its uphill side, at
/// least.
const SHOWN_UPHILL: f32 = 0.8;

/// The frame a building is built in: the way of its longest wall
/// (`axis`) and across it, how far its outline goes along each, its area
/// and which way its outline turns.
struct Frame {
    axis: Vec2,
    across: Vec2,
    u: [f32; 2],
    v: [f32; 2],
    area: f32,
    clockwise: bool,
}

impl Frame {
    fn of(outline: &[Vec2]) -> Self {
        let count = outline.len();
        let (mut axis, mut longest) = (Vec2::X, 0.0f32);
        for k in 0..count {
            let (a, c) = (outline[k], outline[(k + 1) % count]);
            if a.distance(c) > longest {
                longest = a.distance(c);
                axis = (c - a) / longest.max(1e-3);
            }
        }
        let area = twice_area(outline);
        let across = Vec2::new(-axis.y, axis.x);
        let (mut u, mut v) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
        for p in outline {
            u = [u[0].min(p.dot(axis)), u[1].max(p.dot(axis))];
            v = [v[0].min(p.dot(across)), v[1].max(p.dot(across))];
        }
        Self {
            axis,
            across,
            u,
            v,
            area: area.abs() / 2.0,
            clockwise: area < 0.0,
        }
    }
}

/// Whether a house is drawn as a box under two slopes (`corners`): its
/// outline is one, or nearly (`filled` of the box), and the box keeps
/// off the road.
fn boxed(outline: &[Vec2], corners: &[Vec2; 4], filled: f32, road: &Corridor) -> bool {
    filled >= 0.72
        && corners
            .iter()
            .all(|corner| to_outline(outline, *corner) < BOX_SLACK_M)
        && !(0..4).any(|k| road.covers_wall(corners[k], corners[(k + 1) % 4], 0.2))
}

/// Where a building's walls stand as `building` draws them, and how high.
pub struct Walls {
    /// Its walls, a corner after the other: the box under two slopes a
    /// house whose outline is one is drawn as, else its outline.
    pub ring: Vec<Vec2>,
    /// Its eaves, and the top of its roof (as high as it rises, else a
    /// likely rise).
    pub eaves: f32,
    pub top: f32,
}

/// The walls of a building as they are drawn (`building`): None for one
/// that is not drawn.
pub fn walls_of(g: &Grid, road: &Corridor, b: &Building) -> Option<Walls> {
    let outline: Vec<Vec2> = b.2.iter().map(|p| Vec2::from(*p)).collect();
    if outline.len() < 3 {
        return None;
    }
    let Frame {
        axis,
        across,
        u,
        v,
        area,
        ..
    } = Frame::of(&outline);
    let (hu, hv) = ((u[1] - u[0]) / 2.0, (v[1] - v[0]) / 2.0);
    if hu < 0.8 || hv < 0.8 {
        return None;
    }
    let tall = if matches!(b.0, Building::CHURCH | Building::CHAPEL) {
        b.1.min(10.5)
    } else {
        b.1
    };
    let heights = outline.iter().map(|c| g.height(c.x, c.y));
    let lowest = heights.clone().fold(f32::MAX, f32::min);
    let middle = middle_of(&outline);
    let highest = heights
        .chain(std::iter::once(g.height(middle.x, middle.y)))
        .fold(f32::MIN, f32::max);
    let (_, _, eaves) = standing(lowest, highest, tall);
    let centre = axis * (u[0] + u[1]) / 2.0 + across * (v[0] + v[1]) / 2.0;
    let corners = [
        centre - axis * hu - across * hv,
        centre + axis * hu - across * hv,
        centre + axis * hu + across * hv,
        centre - axis * hu + across * hv,
    ];
    let filled = area / (4.0 * hu * hv);
    let ring = if !matches!(b.0, Building::SILO | Building::BUNKER)
        && boxed(&outline, &corners, filled, road)
    {
        corners.to_vec()
    } else {
        outline
    };
    let rise = match b.3.rise {
        _ if b.3.shape == Some(RoofShape::Flat) => 0.0,
        Some(rise) => rise.max(0.0),
        None => (hu.min(hv) * 1.15).min(6.0),
    };
    Some(Walls {
        ring,
        eaves,
        top: eaves + rise,
    })
}

/// How a house `tall` metres to its eaves stands on ground from `lowest`
/// to `highest`: where its walls start (under the lowest of its ground),
/// how much higher its floors start (on a slope, where its downhill side
/// shows a basement), and its eaves. It stands on the lowest of its
/// ground, and on its uphill side shows `SHOWN_UPHILL` of its height at
/// least: a low house on a slope is not half under the ground.
fn standing(lowest: f32, highest: f32, tall: f32) -> (f32, f32, f32) {
    let lift = (highest + SHOWN_UPHILL * tall - (lowest + tall)).max(0.0);
    (lowest - 0.4, lift, lowest + lift + tall)
}

/// A building. One whose outline is close to a rectangle is a house of
/// cards: a box turned like its longest wall, under a roof with two
/// slopes. One with wings or a yard keeps its outline, under a flat roof.
/// Close to the road, walls have their windows. Returns the top of its
/// chimney, if it has one (`smoke.rs`).
pub fn building(
    m: &mut FlatMesh,
    g: &Grid,
    road: &Corridor,
    b: &Building,
    n: u32,
    close: bool,
    climate: Climate,
) -> Option<Vec3> {
    building_with(m, g, road, b, n, close, climate, &[])
}

/// The fronts on a wall from `a` to `b`: how far along it each starts and
/// ends, in order.
fn on_the_wall(holes: &[Hole], a: Vec2, b: Vec2) -> Vec<(f32, f32, Hole)> {
    let along = (b - a).normalize_or(Vec2::X);
    let mut on: Vec<(f32, f32, Hole)> = holes
        .iter()
        .filter(|hole| to_segment(hole.a, a, b) < 0.1 && to_segment(hole.b, a, b) < 0.1)
        .map(|hole| {
            let (s0, s1) = ((hole.a - a).dot(along), (hole.b - a).dot(along));
            (s0.min(s1), s0.max(s1), *hole)
        })
        .collect();
    on.sort_by(|x, y| x.0.total_cmp(&y.0));
    on
}

/// A wall from `a` to `b`, between two heights, open where a shop's front
/// is.
fn wall_beside(
    m: &mut FlatMesh,
    [a, b]: [Vec2; 2],
    [low, high]: [f32; 2],
    out: Vec3,
    color: [f32; 4],
    holes: &[Hole],
) {
    let along = (b - a).normalize_or(Vec2::X);
    let length = a.distance(b);
    let mut piece = |s0: f32, s1: f32, y0: f32, y1: f32| {
        if s1 - s0 < 1e-3 || y1 - y0 < 1e-3 {
            return;
        }
        let at = |s: f32, y: f32| {
            let p = a + along * s;
            Vec3::new(p.x, y, p.y)
        };
        m.quad_facing(at(s0, y0), at(s1, y0), at(s1, y1), at(s0, y1), out, color);
    };
    let mut from = 0.0;
    for (s0, s1, hole) in on_the_wall(holes, a, b) {
        if !hole.open {
            continue;
        }
        piece(from, s0, low, high);
        piece(s0, s1, low, hole.bottom.min(high));
        piece(s0, s1, hole.top.max(low), high);
        from = s1;
    }
    piece(from, length, low, high);
}

/// The same building, the fronts of its shops in its walls (`holes`).
#[allow(clippy::too_many_arguments)]
fn building_with(
    m: &mut FlatMesh,
    g: &Grid,
    road: &Corridor,
    b: &Building,
    n: u32,
    close: bool,
    climate: Climate,
    holes: &[Hole],
) -> Option<Vec3> {
    let outline: Vec<Vec2> = b.2.iter().map(|p| Vec2::from(*p)).collect();
    if outline.len() < 3 {
        return None;
    }
    if b.0 == Building::SILO {
        silo(m, g, &outline, b.1);
        return None;
    }
    if b.0 == Building::BUNKER {
        bunker(m, g, &outline, b.1, n);
        return None;
    }
    let count = outline.len();
    let Frame {
        axis,
        across,
        u,
        v,
        area,
        clockwise,
    } = Frame::of(&outline);
    let (hu, hv) = ((u[1] - u[0]) / 2.0, (v[1] - v[0]) / 2.0);
    if hu < 0.8 || hv < 0.8 {
        return None;
    }
    let flat = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
    let pick = |colors: &[u32], salt: u32| {
        rgb(colors[(chance(n, salt) * colors.len() as f32) as usize % colors.len()])
    };
    let south = climate.south();
    let (walls, roof, pitch) = match b.0 {
        // In the south: stone under round tiles, and whitewashed houses
        // under roofs that slope little.
        Building::CHURCH | Building::CHAPEL if south => (rgb(0xd9c9a3), rgb(0xb0623f), 0.6),
        Building::HOUSE if south => (
            pick(&[0xf4f0e6, 0xf7f3ea, 0xeee6d6, 0xf2ece0, 0xe6d3ae], 1),
            pick(&[0xb8623f, 0xa9573a, 0xc06c45, 0x9c5236], 2),
            0.42,
        ),
        Building::CHURCH | Building::CHAPEL => (rgb(0xdccfb0), rgb(0x5f6672), 1.15),
        Building::CASTLE => (rgb(0xe8dcc0), rgb(0x596070), 0.9),
        Building::TOWER => (rgb(0xd5c8a8), rgb(0x6b5a4c), 1.4),
        // Glass that the sky shows in, under a roof of glass that slopes
        // little.
        Building::GREENHOUSE => (rgb(0xdbe6e1), rgb(0xc6d5cf), 0.35),
        Building::BARN => (
            pick(&[0xcfc7b2, 0xb9b3a4, 0xa58a68, 0xd8cdb4], 1),
            pick(&[0x8e9499, 0x6f8a6c, 0x9a6b4c, 0x7d8388], 2),
            0.28,
        ),
        Building::SHED => (
            pick(&[0xb39672, 0xcfc4ac, 0x9f8463], 1),
            pick(&[0x8a8f93, 0x8a5a44, 0x6f7578], 2),
            0.3,
        ),
        _ => (
            pick(&[0xeadfc6, 0xdccdae, 0xf1e9da, 0xe3c9a0, 0xd9cdb8], 1),
            pick(&[0xa95e41, 0x9b5239, 0x8b5a45, 0xb0694a, 0x5d6470], 2),
            0.75,
        ),
    };
    // What the land registry says of a house, a barn or a shed: what its
    // walls and its roof are made of, how high its roof rises. A building
    // it says nothing of is drawn as it always was.
    let style = b.3;
    let styled =
        style.known() && matches!(b.0, Building::HOUSE | Building::BARN | Building::SHED) && !south;
    // In the south, the land registry says how many floors a house has and
    // when it was built: its windows, and the bare stone of many an old one.
    let dated = style.known() && b.0 == Building::HOUSE && south;
    let (walls, roof) = if styled {
        (
            material_of(style.walls[0], 31, n).unwrap_or(walls),
            // The colour the orthophotos show, else its material's.
            style
                .roof_color
                .map(rgb)
                .or_else(|| roof_of(style.roof, n))
                .unwrap_or(roof),
        )
    } else if south && b.0 == Building::HOUSE {
        // The colour of its roof as it was seen, and the bare stone of
        // many an old house.
        let roof = style.roof_color.map(rgb).unwrap_or(roof);
        if dated && (1..1940).contains(&style.year) && chance(n, 35) < 0.55 {
            (
                pick(&[0xc9a77c, 0xbf9b6f, 0xd2b48a, 0xb89470, 0xc2a580], 36),
                roof,
            )
        } else {
            (walls, roof)
        }
    } else {
        (walls, roof)
    };
    let (walls, roof) = in_matter(b.0, style, south, walls, roof);
    let dressing = styled
        .then(|| match style.walls {
            [_, second] if second != 0 => material_of(second, 33, n),
            // Millstone has brick round its windows.
            [Style::MILLSTONE, _] => material_of(Style::BRICK, 33, n),
            _ => None,
        })
        .flatten();
    // A church's height is its steeple's, which stands on its own.
    let tall = if matches!(b.0, Building::CHURCH | Building::CHAPEL) {
        b.1.min(10.5)
    } else {
        b.1
    };
    let windows = close && !matches!(b.0, Building::BARN | Building::SHED | Building::GREENHOUSE);
    // A barn's or a shed's walls near the road, for what is in them.
    let mut blind: Option<Vec<crate::outbuilding::Wall>> =
        (close && holes.is_empty() && matches!(b.0, Building::BARN | Building::SHED))
            .then(Vec::new);
    let heights = outline.iter().map(|c| g.height(c.x, c.y));
    let lowest = heights.clone().fold(f32::MAX, f32::min);
    let middle = middle_of(&outline);
    let highest = heights
        .chain(std::iter::once(g.height(middle.x, middle.y)))
        .fold(f32::MIN, f32::max);
    let (ground, lift, eaves) = standing(lowest, highest, tall);
    let filled = area / (4.0 * hu * hv);
    let centre = axis * (u[0] + u[1]) / 2.0 + across * (v[0] + v[1]) / 2.0;
    // The ridge runs the long way, or across where the LiDAR saw it so.
    let across_ridge = style.shape == Some(RoofShape::Across);
    let (along, side, ha, hs) = if (hu >= hv) != across_ridge {
        (axis, across, hu, hv)
    } else {
        (across, axis, hv, hu)
    };
    let corners = [
        centre - along * ha - side * hs,
        centre + along * ha - side * hs,
        centre + along * ha + side * hs,
        centre - along * ha + side * hs,
    ];
    let rise = match style.rise {
        // Flat where the LiDAR saw it flat.
        _ if style.shape == Some(RoofShape::Flat) => 0.0,
        // As high as it is, within reason; a roof that rises less than
        // half a metre is flat, and a roof terrace is.
        Some(rise) if styled => {
            if rise < 0.5 || style.roof == Style::TERRACE {
                0.0
            } else {
                rise.clamp(0.8, (hs * 1.8).max(1.0))
            }
        }
        _ if styled && style.roof == Style::TERRACE => 0.0,
        _ if b.0 == Building::HOUSE => (hs * pitch).min(4.2),
        _ => hs * pitch,
    };
    let facade = Facade::of(style, styled || dated, dressing);
    // A box under two slopes stands for a house whose outline is one, or
    // nearly, as long as the box keeps off the road. Any other house has
    // its walls where they really are.
    let compact = filled >= 0.72;
    let boxed = boxed(&outline, &corners, filled, road);
    if !boxed {
        for k in 0..count {
            let (a, c) = (outline[k], outline[(k + 1) % count]);
            let edge = c - a;
            // A short wall too, or the corner would be open.
            if edge.length() < 0.01 {
                continue;
            }
            let side = if clockwise { -1.0 } else { 1.0 };
            let out = Vec3::new(edge.y, 0.0, -edge.x).normalize_or(Vec3::X) * side;
            let wall = brighten(
                walls,
                0.92 + 0.08 * out.dot(Vec3::new(-0.6, 0.0, 0.5)).abs(),
            );
            wall_beside(m, [a, c], [ground, eaves], out, wall, holes);
            if let Some(blind) = &mut blind {
                let (from, to) = (flat(a, ground + lift), flat(c, ground + lift));
                blind.push(crate::outbuilding::Wall {
                    from,
                    to,
                    out,
                    road_m: crate::outbuilding::from_road(|p| road.distance(p), from, to, out),
                });
            }
            if windows {
                openings_beside(
                    m,
                    flat(a, ground + lift),
                    flat(c, ground + lift),
                    tall,
                    out,
                    b.0,
                    n + k as u32,
                    &facade,
                    Some(&ground_of(g, road)),
                    holes,
                );
            }
        }
        if let Some(blind) = &blind {
            let on = ground_of(g, road);
            crate::outbuilding::openings(m, blind, b, eaves, area, n, &on);
        }
        // Not quite a box: a slope above each wall, up to a ridge that
        // runs the long way through the middle of the house; as long as
        // each slope rises inwards from its wall. Where the outline has a
        // notch, one would rise outwards, over the street, and leave a
        // hole in the roof beside it: the house's roof is then drawn in
        // from its walls, as a house with wings is.
        let reach = (ha - hs).max(0.0) * 0.9;
        let ridge_of = |p: Vec2| middle + along * (p - middle).dot(along).clamp(-reach, reach);
        let ridged = compact
            && (0..count).all(|k| {
                let (a, c) = (outline[k], outline[(k + 1) % count]);
                let edge = c - a;
                let inward = Vec2::new(-edge.y, edge.x).normalize_or_zero()
                    * if clockwise { -1.0 } else { 1.0 };
                edge.length() < 0.01
                    || [a, c]
                        .iter()
                        .all(|p| (ridge_of(*p) - *p).dot(inward) > RIDGE_IN_M)
            });
        if ridged {
            let on_ridge = |p: Vec2| flat(ridge_of(p), eaves + rise);
            for k in 0..count {
                let (a, c) = (outline[k], outline[(k + 1) % count]);
                let shade = if ((a + c) / 2.0 - middle).dot(side) < 0.0 {
                    0.9
                } else {
                    1.0
                };
                m.quad_facing(
                    flat(a, eaves),
                    flat(c, eaves),
                    on_ridge(c),
                    on_ridge(a),
                    Vec3::Y,
                    brighten(roof, shade),
                );
            }
        } else if let Some((inner, up)) = ((styled || compact) && rise > 0.0)
            .then(|| hipped(&outline, rise, hs))
            .flatten()
        {
            // Wings whose roof the registry says slopes: a slope up from
            // every wall to the outline drawn in, and flat between.
            let ring: Vec<Vec2> = if clockwise {
                outline.iter().rev().copied().collect()
            } else {
                outline.clone()
            };
            let top = eaves + up;
            let count = ring.len();
            for k in 0..count {
                let l = (k + 1) % count;
                let edge = ring[l] - ring[k];
                let out = Vec3::new(edge.y, 0.0, -edge.x).normalize_or(Vec3::X);
                let shade = 0.9 + 0.1 * out.dot(Vec3::new(-0.6, 0.0, 0.5)).abs();
                m.quad_facing(
                    flat(ring[k], eaves),
                    flat(ring[l], eaves),
                    flat(inner[l], top),
                    flat(inner[k], top),
                    out + Vec3::Y,
                    brighten(roof, shade),
                );
            }
            for [a, c, d] in triangles_of(&inner) {
                m.tri_facing(flat(a, top), flat(c, top), flat(d, top), Vec3::Y, roof);
            }
        } else {
            // Wings, a yard: a flat roof over the outline as it is.
            for [a, c, d] in triangles_of(&outline) {
                m.tri_facing(
                    flat(a, eaves),
                    flat(c, eaves),
                    flat(d, eaves),
                    Vec3::Y,
                    roof,
                );
            }
        }
        return None;
    }
    let inside = flat(centre, ground + tall / 2.0);
    let low: Vec<Vec3> = corners.iter().map(|c| flat(*c, ground)).collect();
    let high: Vec<Vec3> = corners.iter().map(|c| flat(*c, eaves)).collect();
    for k in 0..4 {
        let l = (k + 1) % 4;
        // A wall in the shade of its own house is a little darker.
        let wall = brighten(walls, if k % 2 == 0 { 1.0 } else { 0.93 });
        let out = ((low[k] + low[l]) / 2.0 - inside)
            .with_y(0.0)
            .normalize_or(Vec3::X);
        wall_beside(
            m,
            [corners[k], corners[l]],
            [ground, eaves],
            out,
            wall,
            holes,
        );
        if let Some(blind) = &mut blind {
            let (from, to) = (low[k] + Vec3::Y * lift, low[l] + Vec3::Y * lift);
            blind.push(crate::outbuilding::Wall {
                from,
                to,
                out,
                road_m: crate::outbuilding::from_road(|p| road.distance(p), from, to, out),
            });
        }
        if windows {
            openings_beside(
                m,
                low[k] + Vec3::Y * lift,
                low[l] + Vec3::Y * lift,
                tall,
                out,
                b.0,
                n + k as u32,
                &facade,
                Some(&ground_of(g, road)),
                holes,
            );
        }
    }
    if let Some(blind) = &blind {
        let on = ground_of(g, road);
        crate::outbuilding::openings(m, blind, b, eaves, area, n, &on);
    }
    if styled && rise == 0.0 {
        // A flat roof, a little below the top of its walls' parapet.
        for k in 0..4 {
            let l = (k + 1) % 4;
            let up = Vec3::Y * 0.35;
            face(
                m,
                high[k],
                high[l],
                high[l] + up,
                high[k] + up,
                inside,
                walls,
            );
        }
        let lid: Vec<Vec3> = high.iter().map(|p| *p + Vec3::Y * 0.15).collect();
        m.quad_facing(lid[0], lid[1], lid[2], lid[3], Vec3::Y, roof);
        return None;
    }
    // A hipped roof on many a house built since the fifties: its ridge
    // stops short of the ends, which slope too.
    // Or as the LiDAR saw it.
    let hipped = match style.shape {
        Some(shape) => shape == RoofShape::Hipped,
        None => styled && b.0 == Building::HOUSE && style.year >= 1950 && chance(n, 21) < 0.5,
    };
    let reach = if hipped { (ha - hs).max(0.0) } else { ha };
    let ridge = [
        flat(centre - along * reach, eaves + rise),
        flat(centre + along * reach, eaves + rise),
    ];
    face(m, high[0], high[1], ridge[1], ridge[0], inside, roof);
    face(
        m,
        high[3],
        high[2],
        ridge[1],
        ridge[0],
        inside,
        brighten(roof, 0.9),
    );
    if hipped {
        m.tri_outward(high[0], high[3], ridge[0], inside, brighten(roof, 0.95));
        m.tri_outward(high[1], high[2], ridge[1], inside, brighten(roof, 0.95));
    } else {
        m.tri_outward(high[0], high[3], ridge[0], inside, walls);
        m.tri_outward(high[1], high[2], ridge[1], inside, walls);
    }
    if windows && b.0 == Building::HOUSE && holes.is_empty() {
        crate::fittings::fit(m, g, road, &corners, eaves, n);
    }
    // A chimney on an older house near the road.
    if windows && styled && b.0 == Building::HOUSE && style.year > 0 && style.year < 1975 {
        let at = centre + along * reach * (chance(n, 22) - 0.5) * 1.2;
        let stack = crate::geometry::made_of(
            material_of(Style::BRICK, 34, n).unwrap_or(walls),
            crate::geometry::Matter::Brick,
        );
        m.cuboid(
            flat(at, eaves + rise + 0.25),
            Vec3::new(0.3, 0.75, 0.35),
            Quat::from_rotation_y((-along.y).atan2(along.x)),
            stack,
        );
        return Some(flat(at, eaves + rise + 1.0));
    }
    None
}

/// A silo: a cylinder of concrete as wide as its outline, under a cone.
fn silo(m: &mut FlatMesh, g: &Grid, outline: &[Vec2], height: f32) {
    let middle = middle_of(outline);
    let radius = (outline.iter().map(|p| p.distance(middle)).sum::<f32>() / outline.len() as f32)
        .clamp(1.5, 8.0);
    let ground = outline
        .iter()
        .map(|p| g.height(p.x, p.y))
        .fold(f32::MAX, f32::min)
        - 0.3;
    let concrete = rgb(0xcfcac0);
    let foot = Vec3::new(middle.x, ground, middle.y);
    let tall = height.max(8.0) + 0.3;
    column(m, foot, [radius, radius], tall, 12, concrete);
    m.cone(
        foot + Vec3::Y * tall,
        radius * 1.04,
        radius * 0.45,
        12,
        0.0,
        brighten(concrete, 0.85),
    );
}

/// How long a crossing's stripes are along the road, and how wide each
/// and the gaps between them, metres.
const ZEBRA_M: (f32, f32) = (2.5, 0.5);
/// How far apart a speed table's two rows of teeth are, metres.
const TABLE_M: f32 = 6.0;

/// What is painted across the road (`Route::markings`): a crossing's
/// stripes along it, from edge to edge; a speed table's teeth where its
/// ramps rise, pointing at whoever comes up them; a hump's, both ways.
fn markings(m: &mut FlatMesh, route: &Route, paint: [f32; 4]) {
    let lift = 0.06;
    let spot = |d: f32| {
        let here = route.along(f64::from(d));
        let p = Vec3::from(here.position) + Vec3::Y * lift;
        let forward = Vec3::new(here.forward[0], 0.0, here.forward[1]);
        let right = Vec3::new(-forward.z, 0.0, forward.x);
        (p, forward, right, route.half_width(f64::from(d)))
    };
    // A row of teeth across the road at `d`, pointing back along it
    // (`way` -1) or on (1).
    let teeth = |m: &mut FlatMesh, d: f32, way: f32| {
        let (p, forward, right, half) = spot(d);
        let count = ((2.0 * half - 0.4) / 0.6).floor().max(1.0) as usize;
        let from = -(count as f32 * 0.6) / 2.0;
        for k in 0..count {
            let base = p + right * (from + k as f32 * 0.6 + 0.05);
            let tip = base + right * 0.25 + forward * way * 0.55;
            m.quad_facing(base, base + right * 0.5, tip, tip, Vec3::Y, paint);
        }
    };
    for marking in &route.markings {
        match marking.kind {
            MarkingKind::Crossing => {
                let (along, wide) = ZEBRA_M;
                let ends = [
                    marking.at - along / 2.0,
                    marking.at,
                    marking.at + along / 2.0,
                ];
                let points: Vec<Vec3> = ends.iter().map(|d| spot(*d).0 - Vec3::Y * lift).collect();
                let half = spot(marking.at).3 - 0.3;
                let stripes = ((2.0 * half + wide) / (2.0 * wide)).floor().max(1.0) as usize;
                let from = -(stripes as f32 * 2.0 * wide - wide) / 2.0;
                for k in 0..stripes {
                    let at = from + k as f32 * 2.0 * wide;
                    band(m, &points, false, at, at + wide, [lift, lift], |_| {
                        Some(paint)
                    });
                }
            }
            MarkingKind::Table => {
                teeth(m, marking.at - TABLE_M / 2.0, -1.0);
                teeth(m, marking.at + TABLE_M / 2.0, 1.0);
            }
            MarkingKind::Bump => {
                teeth(m, marking.at - 0.3, -1.0);
                teeth(m, marking.at + 0.3, 1.0);
            }
            MarkingKind::Other => {}
        }
    }
}

/// A fort, a blockhouse, a casemate: a block of weathered concrete on its
/// outline's longest side, low, half sunk where the ground slopes, under
/// a thick slab, a dark embrasure along its longest wall.
fn bunker(m: &mut FlatMesh, g: &Grid, outline: &[Vec2], height: f32, n: u32) {
    let count = outline.len();
    let (mut axis, mut longest) = (Vec2::X, 0.0f32);
    for k in 0..count {
        let (a, c) = (outline[k], outline[(k + 1) % count]);
        if a.distance(c) > longest {
            longest = a.distance(c);
            axis = (c - a) / longest.max(1e-3);
        }
    }
    let across = Vec2::new(-axis.y, axis.x);
    let (mut u, mut v) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN]);
    for p in outline {
        u = [u[0].min(p.dot(axis)), u[1].max(p.dot(axis))];
        v = [v[0].min(p.dot(across)), v[1].max(p.dot(across))];
    }
    let (hu, hv) = ((u[1] - u[0]) / 2.0, (v[1] - v[0]) / 2.0);
    if hu < 0.8 || hv < 0.8 {
        return;
    }
    let centre = axis * (u[0] + u[1]) / 2.0 + across * (v[0] + v[1]) / 2.0;
    let heights: Vec<f32> = outline.iter().map(|p| g.height(p.x, p.y)).collect();
    let low = heights.iter().copied().fold(f32::MAX, f32::min);
    let high = heights.iter().copied().fold(f32::MIN, f32::max);
    let tall = if height > 0.5 { height } else { 2.6 }.clamp(1.6, 6.0);
    let concrete = brighten(rgb(0xa9a79e), 0.9 + 0.2 * chance(n, 41));
    let turn = Quat::from_rotation_y(-axis.y.atan2(axis.x));
    let foot = low - 0.3;
    let top = high.max(low + tall);
    let middle = Vec3::new(centre.x, (foot + top) / 2.0, centre.y);
    m.cuboid(
        middle,
        Vec3::new(hu, (top - foot) / 2.0, hv),
        turn,
        concrete,
    );
    // The slab, overhanging a little.
    m.cuboid(
        Vec3::new(centre.x, top + 0.25, centre.y),
        Vec3::new(hu + 0.35, 0.25, hv + 0.35),
        turn,
        brighten(concrete, 0.92),
    );
    // The embrasure: a dark slit along its longest wall, under the slab.
    let side = Vec3::new(across.x, 0.0, across.y) * (hv + 0.01);
    m.cuboid(
        Vec3::new(centre.x, top - 0.45, centre.y) + side,
        Vec3::new(hu * 0.55, 0.18, 0.05),
        turn,
        rgb(0x2b2d30),
    );
}

/// A house's walls and roof, with what each is made of.
fn in_matter(
    kind: u8,
    style: Style,
    south: bool,
    walls: [f32; 4],
    roof: [f32; 4],
) -> ([f32; 4], [f32; 4]) {
    use crate::geometry::{Matter, made_of};
    let wall = match (kind, style.walls[0]) {
        (Building::GREENHOUSE, _) => return (walls, roof),
        (Building::CHURCH | Building::CHAPEL | Building::CASTLE | Building::TOWER, _) => {
            Matter::Ashlar
        }
        (_, Style::STONE | Style::MILLSTONE | Style::BASALT) => Matter::Rubble,
        (_, Style::BRICK) => Matter::Brick,
        (_, Style::WOOD) => Matter::Wood,
        _ => Matter::Render,
    };
    let red = roof[0] > roof[2] * 1.5;
    let cover = match style.roof {
        Style::METAL | Style::TERRACE => None,
        Style::SLATE => Some(Matter::Slate),
        Style::TILES => Some(Matter::Tiles),
        _ if south || red => Some(Matter::Tiles),
        _ if matches!(kind, Building::BARN | Building::SHED) => None,
        _ => Some(Matter::Slate),
    };
    (
        made_of(walls, wall),
        cover.map_or(roof, |cover| made_of(roof, cover)),
    )
}

/// The colour of a wall of this material (`Style`), one of a few, picked
/// by the house; None for a material nothing is known of.
fn material_of(material: u8, salt: u32, n: u32) -> Option<[f32; 4]> {
    let colors: &[u32] = match material {
        // The pale limestone of the Vexin and the Paris basin.
        Style::STONE => &[0xd8ccb0, 0xd0c3a5, 0xcfc6b2, 0xe0d4b8],
        // Millstone: rough, ochre to rust.
        Style::MILLSTONE => &[0xb88d5e, 0xa97f55, 0xc29a6a, 0xae8a62],
        Style::CONCRETE => &[0xe4e1da, 0xd9d6cf, 0xcfcac0, 0xe8e2d4],
        Style::BRICK => &[0xa6563c, 0x9a4e37, 0xb0623f, 0x8f4a35],
        // Blocks are rendered: the colours of render.
        Style::BLOCKS => &[0xeadfc6, 0xf1e9da, 0xe3d3b5, 0xeee4cf, 0xe0cfb0],
        Style::WOOD => &[0x8a6a4a, 0x7a5c40, 0xa0826a],
        // Raw earth, ochre to pink.
        Style::EARTH => &[0xc9976a, 0xbf8b5e, 0xd2a77c, 0xc28f6a],
        // A volcano's black stone.
        Style::BASALT => &[0x4a4746, 0x55514e, 0x433f3d, 0x5b5653],
        _ => return None,
    };
    Some(rgb(colors[(chance(n, salt) * colors.len() as f32)
        as usize
        % colors.len()]))
}

/// The colour of a roof of this material (`Style`); None for one nothing
/// is known of.
fn roof_of(material: u8, n: u32) -> Option<[f32; 4]> {
    let colors: &[u32] = match material {
        Style::TILES => &[0xa95e41, 0x9b5239, 0x8b5a45, 0xb0694a, 0x93573f],
        Style::SLATE => &[0x4f5663, 0x555c69, 0x48505c],
        Style::METAL => &[0x8d9398, 0x9aa0a4, 0x80878c],
        Style::TERRACE => &[0x9a968f, 0x8f8b85],
        _ => return None,
    };
    Some(rgb(
        colors[(chance(n, 32) * colors.len() as f32) as usize % colors.len()]
    ))
}

/// What a house's windows look like, from what is known of it: as many
/// rows as it has floors, small with shutters on an old house, wide with
/// a roller shutter's box on a recent one, framed in another material
/// where its walls have one. Nothing known: as they always were.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Facade {
    pub floors: Option<u32>,
    pub era: Era,
    pub dressing: Option<[f32; 4]>,
}

/// When a house was built, as its windows tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Era {
    Unknown,
    /// Before the First World War.
    Old,
    /// Up to the seventies.
    Middle,
    Recent,
}

impl Facade {
    pub const UNKNOWN: Facade = Facade {
        floors: None,
        era: Era::Unknown,
        dressing: None,
    };

    fn of(style: Style, styled: bool, dressing: Option<[f32; 4]>) -> Self {
        if !styled {
            return Self::UNKNOWN;
        }
        Self {
            floors: (style.floors > 0).then_some(u32::from(style.floors)),
            era: match style.year {
                0 => Era::Unknown,
                1..1915 => Era::Old,
                1915..1975 => Era::Middle,
                _ => Era::Recent,
            },
            dressing,
        }
    }
}

pub fn buildings(route: &Route) -> FlatMesh {
    houses(route).0
}

/// The buildings, and the tops of their chimneys.
pub fn houses(route: &Route) -> (FlatMesh, Vec<Vec3>) {
    let near = Nearness::of(route);
    let road = Corridor::of(route);
    let mut m = FlatMesh::new();
    let mut chimneys = Vec::new();
    // The fronts of the shops, by house.
    let mut holes: HashMap<usize, Vec<Hole>> = HashMap::new();
    for front in crate::shop::fronts(route) {
        holes.entry(front.house).or_default().push(front.hole());
    }
    for (n, b) in route.buildings.iter().enumerate() {
        let close = b.2.first().is_some_and(|p| near.within(p[0], p[1], 130.0));
        chimneys.extend(building_with(
            &mut m,
            &route.grid,
            &road,
            b,
            n as u32 * 7,
            close,
            route.climate,
            holes.get(&n).map_or(&[], Vec::as_slice),
        ));
    }
    (m, chimneys)
}

/// A lump with twelve faces: the crown of a tree seen from afar.
pub fn lump(
    m: &mut FlatMesh,
    centre: Vec3,
    radius: f32,
    height: f32,
    color: [f32; 4],
    top: [f32; 4],
) {
    const SIDES: usize = 6;
    let ring: [Vec3; SIDES] = std::array::from_fn(|k| {
        let a = k as f32 / SIDES as f32 * std::f32::consts::TAU;
        centre + Vec3::new(a.cos() * radius, 0.0, a.sin() * radius)
    });
    let (up, down) = (
        centre + Vec3::Y * height * 0.8,
        centre - Vec3::Y * height * 0.55,
    );
    for k in 0..SIDES {
        let (a, b) = (ring[k], ring[(k + 1) % SIDES]);
        m.tri_outward(a, b, up, centre, if k % 3 == 0 { top } else { color });
        m.tri_outward(a, b, down, centre, brighten(color, 0.82));
    }
}

pub fn trees(route: &Route) -> FlatMesh {
    trees_in(route, Look::default())
}

/// What the leaves of the trees are in a season: the broadleaves' and the
/// orchards' (one of five each), the hedges', and the light on them. In
/// winter the broadleaves are bare: a crown of grey twigs.
pub fn leaves_of(season: Season) -> ([u32; 5], u32, u32) {
    match season {
        Season::Spring => (
            [0x7fae4a, 0x8cbf52, 0x6f9e45, 0x9ccc5e, 0x79a84a],
            0x5f8f42,
            0xc8e07a,
        ),
        Season::Summer => (
            [0x4f7a3a, 0x5f8f3e, 0x3f6b3a, 0x76a144, 0x658f3c],
            0x4d7a3c,
            0xb5d36b,
        ),
        Season::Autumn => (
            [0xc9842c, 0xd9a83a, 0xa8502c, 0xb86b2a, 0x8a8f3a],
            0x8a7a3a,
            0xe8c070,
        ),
        Season::Winter => (
            [0x8a7b70, 0x7d6f66, 0x93857a, 0x857565, 0x8c7f74],
            0x7a6a4f,
            0xa89a90,
        ),
    }
}

/// A colour under snow.
fn snowy(color: [f32; 4]) -> [f32; 4] {
    mix(color, rgb(0xf4f6f8), 0.45)
}

/// How many of the broadleaves have lost their leaves: a few in autumn,
/// most in winter (some oaks keep their dead ones).
fn leafless_share(season: Season) -> f32 {
    match season {
        Season::Autumn => 0.25,
        Season::Winter => 0.85,
        _ => 0.0,
    }
}

/// How near the road a tree without its leaves has its twigs drawn, and
/// its branches: further, a mass of twigs.
const TWIGS_M: f32 = 45.0;
const BRANCHES_M: f32 = 100.0;

/// A tree without its leaves, near the road: its trunk, its branches up
/// and out as far as its crown would be (`radius`), and, nearer, their
/// twigs.
#[allow(clippy::too_many_arguments)]
fn leafless(
    m: &mut FlatMesh,
    base: Vec3,
    height: f32,
    radius: f32,
    n: u32,
    bark: [f32; 4],
    twigs: bool,
    pieces: u32,
) {
    use std::f32::consts::TAU;
    let trunk = height * 0.03 + 0.2;
    let fork = base + Vec3::Y * height * (0.4 + 0.12 * chance(n, 11));
    // Its trunk, in so many pieces: it bends in the wind.
    let top = fork + Vec3::Y * height * 0.08;
    let pieces = pieces.max(1);
    for piece in 0..pieces {
        let (low, high) = (
            piece as f32 / pieces as f32,
            (piece + 1) as f32 / pieces as f32,
        );
        let thick = |along: f32| trunk * (1.0 - 0.4 * along);
        m.limb(
            base.lerp(top, low),
            base.lerp(top, high),
            thick(low),
            thick(high),
            0.0,
            bark,
        );
    }
    let turn = chance(n, 12) * TAU;
    const BRANCHES: u32 = 5;
    for b in 0..BRANCHES {
        let a = turn + b as f32 / BRANCHES as f32 * TAU + (chance(n, 20 + b) - 0.5) * 0.8;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let reach = radius * (0.7 + 0.35 * chance(n, 30 + b));
        let rise = (height - (fork.y - base.y)) * (0.7 + 0.3 * chance(n, 40 + b));
        let tip = fork + out * reach + Vec3::Y * rise;
        m.limb(fork, tip, trunk * 0.5, trunk * 0.1, a, bark);
        if !twigs {
            continue;
        }
        // Two twigs from further along it, one to each side.
        let joint = fork.lerp(tip, 0.55 + 0.15 * chance(n, 50 + b));
        for (t, side) in [(0, 1.0f32), (1, -1.0)] {
            let a2 = a + side * (0.5 + 0.5 * chance(n, 60 + 2 * b + t));
            let twig = joint
                + Vec3::new(a2.cos(), 0.0, a2.sin()) * reach * 0.45
                + Vec3::Y * rise * (0.25 + 0.2 * chance(n, 70 + 2 * b + t));
            m.limb(joint, twig, trunk * 0.16, 0.02, a2, bark);
        }
    }
}

/// A date palm: its ringed trunk leaning a little, and its fronds, a
/// crown of long leaves drooping from its top, dates under them; far off,
/// a tuft on a pole.
fn palm(m: &mut FlatMesh, base: Vec3, height: f32, n: u32, close: bool) {
    use std::f32::consts::TAU;
    let lean = chance(n, 5) * TAU;
    let side = Vec3::new(lean.cos(), 0.0, lean.sin());
    let top = base + Vec3::Y * height + side * height * 0.08;
    let trunk = rgb(0x8a6e4e);
    let frond = rgb(0x4f7d3a);
    let light = rgb(0x6f9a4a);
    if !close {
        m.beam(base, top, 0.25, trunk);
        m.icosahedron(top, Vec3::new(3.0, 1.2, 3.0), frond, light);
        return;
    }
    // Its trunk in rings.
    const RINGS: u32 = 6;
    for k in 0..RINGS {
        let (a, b) = (k as f32 / RINGS as f32, (k + 1) as f32 / RINGS as f32);
        let shade = if k % 2 == 0 { 1.0 } else { 0.9 };
        m.beam(
            base.lerp(top, a),
            base.lerp(top, b),
            0.28 - 0.06 * a,
            brighten(trunk, shade),
        );
    }
    // Its fronds: each a long leaf from the top, out and down.
    const FRONDS: u32 = 9;
    let turn = chance(n, 6) * TAU;
    for f in 0..FRONDS {
        let a = turn + f as f32 / FRONDS as f32 * TAU + (chance(n, 70 + f) - 0.5) * 0.3;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let across = Vec3::new(-a.sin(), 0.0, a.cos());
        let reach = 3.2 + 1.4 * chance(n, 80 + f);
        let lift = 0.6 + 0.6 * chance(n, 90 + f);
        let middle = top + out * reach * 0.5 + Vec3::Y * lift;
        let tip = top + out * reach - Vec3::Y * (1.2 + 1.0 * chance(n, 100 + f));
        let wide = 0.55;
        let shade = brighten(frond, 0.9 + 0.2 * chance(n, 110 + f));
        // Both faces: seen from below as from above.
        for (a, b, c) in [
            (top, middle + across * wide, middle - across * wide),
            (middle + across * wide, tip, middle - across * wide),
        ] {
            m.tri_facing(a, b, c, Vec3::Y, shade);
            m.tri_facing(a, c, b, -Vec3::Y, mix(shade, light, 0.2));
        }
    }
    // Its dates, under the fronds.
    m.icosahedron(
        top - Vec3::Y * 0.6 + side * 0.4,
        Vec3::new(0.45, 0.6, 0.45),
        rgb(0xc9822f),
        rgb(0xdb9a46),
    );
}

/// How a conifer of a species grows: the colour of its needles, its
/// widest tier's radius against its height (and the least and most), its
/// tiers (each its radius against the widest, its height and how high it
/// starts, against the tree's).
struct Needles {
    color: u32,
    of_height: f32,
    least: f32,
    most: f32,
    tiers: &'static [(f32, f32, f32)],
}

/// The tiers of a slender conifer, a Douglas fir or a spruce.
const SLENDER: [(f32, f32, f32); 4] = [
    (1.0, 0.45, 0.15),
    (0.78, 0.42, 0.36),
    (0.55, 0.38, 0.55),
    (0.32, 0.3, 0.72),
];

/// The conifers drawn in tiers of needles, as the season has them (a
/// larch turns gold, then loses them).
fn needles_of(species: Species, season: Season) -> Option<Needles> {
    let (color, of_height, least, most, tiers): (u32, f32, f32, f32, &'static [_]) = match species {
        Species::Douglas => (0x284a31, 0.17, 1.5, 4.0, &SLENDER),
        Species::Fir => (0x1d3a2b, 0.15, 1.3, 3.5, &SLENDER),
        Species::Larch => (
            match season {
                Season::Spring => 0x9cc25c,
                Season::Summer => 0x7ea452,
                Season::Autumn => 0xcf9a30,
                Season::Winter => 0x8d7f6c,
            },
            0.18,
            1.5,
            4.0,
            &[(1.0, 0.5, 0.18), (0.75, 0.45, 0.42), (0.5, 0.4, 0.62)],
        ),
        _ => return None,
    };
    Some(Needles {
        color,
        of_height,
        least,
        most,
        tiers,
    })
}

/// How a pine of a species grows: the colour of its needles, its crown's
/// radius against its height (and the least and most), how flat it is,
/// how much its trunk leans, whether a second, lower tuft hangs beside
/// it, and the colour of its trunk's upper part where it is not its
/// foot's.
struct Pine {
    color: u32,
    of_height: f32,
    least: f32,
    most: f32,
    flat: f32,
    lean: f32,
    tufts: u32,
    upper: Option<u32>,
}

/// The pines drawn as such (the umbrella pine is the `PINE` every game
/// knows).
fn pine_of(species: Species) -> Option<Pine> {
    let pine = |color, of_height, least, most, flat, lean, tufts, upper| Pine {
        color,
        of_height,
        least,
        most,
        flat,
        lean,
        tufts,
        upper,
    };
    match species {
        // Its crown high on a trunk that turns orange.
        Species::ScotsPine => Some(pine(
            0x3e5d48,
            0.17,
            1.5,
            3.6,
            0.75,
            0.03,
            3,
            Some(0x9a6650),
        )),
        // Dark and dense.
        Species::BlackPine => Some(pine(0x223b29, 0.25, 2.0, 5.0, 0.75, 0.0, 1, None)),
        Species::MaritimePine => Some(pine(
            0x3a5833,
            0.24,
            2.0,
            5.0,
            0.55,
            0.05,
            2,
            Some(0x7a4a30),
        )),
        // Light, open, its trunk leaning.
        Species::AleppoPine => Some(pine(0x6b8550, 0.38, 2.0, 5.0, 0.42, 0.12, 2, None)),
        _ => None,
    }
}

/// How a broadleaf grows: its crown's radius against its height (and the
/// least and most), how tall the crown is against that radius (and the
/// lump that stands for it further), how far its middle is under the
/// tree's top, and its bark (none: the trunk's colour of every tree).
struct Crown {
    of_height: f32,
    least: f32,
    most: f32,
    tall: f32,
    lumpy: f32,
    under: f32,
    bark: Option<u32>,
}

fn crown_of(species: Species) -> Crown {
    let crown = |of_height, least, most, tall: f32, bark| Crown {
        of_height,
        least,
        most,
        tall,
        lumpy: tall * 1.02,
        under: tall * 0.966,
        bark: Some(bark),
    };
    match species {
        // Wide and low.
        Species::Oak => crown(0.38, 2.5, 7.5, 0.72, 0x6a5240),
        // Its smooth grey bark.
        Species::Beech => crown(0.28, 2.0, 6.0, 1.05, 0x8e8c82),
        Species::Chestnut => crown(0.34, 2.2, 6.5, 0.82, 0x6b4a34),
        // Tall and narrow.
        Species::Poplar => crown(0.13, 1.4, 3.2, 2.4, 0xa9a698),
        Species::CorkOak => crown(0.42, 2.4, 6.0, 0.6, 0x5c4a3a),
        Species::HolmOak => crown(0.36, 2.0, 5.0, 0.8, 0x5a5048),
        // As every broadleaf has always been.
        _ => Crown {
            of_height: 0.3,
            least: 2.0,
            most: 6.5,
            tall: 0.88,
            lumpy: 0.9,
            under: 0.85,
            bark: None,
        },
    }
}

/// The leaves of a broadleaf of a species, as the season has them, where
/// they are not every broadleaf's.
fn leaves_of_species(species: Species, season: Season) -> Option<[u32; 3]> {
    match (species, season) {
        (Species::CorkOak, _) => Some([0x4a5e34, 0x435632, 0x51663a]),
        (Species::HolmOak, _) => Some([0x3d4c2e, 0x37452a, 0x44532f]),
        (Species::Beech, Season::Spring) => Some([0x9ccf5a, 0xa8d866, 0x8fc450]),
        (Species::Beech, Season::Autumn) => Some([0xb5622a, 0xc27a34, 0x9c5426]),
        (Species::Beech, Season::Winter) => Some([0xa86a3a, 0x9a5e30, 0xb47a46]),
        (Species::Chestnut, Season::Summer) => Some([0x3f6a32, 0x4a7536, 0x456f30]),
        (Species::Chestnut, Season::Autumn) => Some([0xb08a34, 0xa07a2c, 0xc29a40]),
        (Species::Poplar, Season::Spring) => Some([0xa8cc66, 0x9cc25a, 0xb4d470]),
        (Species::Poplar, Season::Summer) => Some([0x6f9a46, 0x7aa84c, 0x82ad52]),
        (Species::Poplar, Season::Autumn) => Some([0xe0c040, 0xd4b236, 0xe6cc58]),
        _ => None,
    }
}

/// How many of the broadleaves of a species have lost their leaves in a
/// season (`otherwise`, those whose species is not said): none of the
/// evergreen oaks, fewer oaks, which keep their dead ones, every poplar
/// in winter.
fn shed_of(species: Species, season: Season, otherwise: f32) -> f32 {
    if species.evergreen() {
        return 0.0;
    }
    match (species, season) {
        (Species::Oak, Season::Autumn) => 0.15,
        (Species::Oak, Season::Winter) => 0.65,
        (Species::Poplar, Season::Autumn) => 0.45,
        (Species::Poplar, Season::Winter) => 1.0,
        (Species::Chestnut, Season::Autumn) => 0.3,
        (Species::Chestnut, Season::Winter) => 0.9,
        _ => otherwise,
    }
}

/// The trees as the season has them: their leaves' colours, some
/// broadleaves without their leaves in autumn and most in winter (their
/// branches near the road, a mass of twigs further), the others smaller
/// in winter, and snow on them when it lies.
pub fn trees_in(route: &Route, look: Look) -> FlatMesh {
    let g = &route.grid;
    let near = Nearness::of(route);
    let mut m = FlatMesh::new();
    let trunk = rgb(0x7d5638);
    let (leaves, hedge, light) = leaves_of(look.season);
    let white = |color: [f32; 4]| if look.snow { snowy(color) } else { color };
    let leaves = leaves.map(|leaf| white(rgb(leaf)));
    let (hedge, light) = (white(rgb(hedge)), rgb(light));
    let (pine, umbrella, olive) = (
        white(rgb(0x2f5d3a)),
        white(rgb(0x41693a)),
        white(rgb(0x86956a)),
    );
    let bare = if look.season == Season::Winter {
        0.8
    } else {
        1.0
    };
    let (twigs, _, _) = leaves_of(Season::Winter);
    let twigs = twigs.map(|twig| white(rgb(twig)));
    // In winter, those that keep their leaves keep dead ones (oaks do).
    let leaves = if look.season == Season::Winter {
        [0x9a6a3a, 0x8c5e34, 0xa47648, 0x7f5a3a, 0x94704c].map(|leaf| white(rgb(leaf)))
    } else {
        leaves
    };
    let bark = if look.snow {
        mix(rgb(0x6b4c36), rgb(0xe8ecef), 0.3)
    } else {
        rgb(0x6b4c36)
    };
    let shed = leafless_share(look.season);
    let evergreen = rgb(leaves_of(Season::Summer).2);
    // Each tree sways in the wind, from its foot to its top: where its
    // corners start, its foot and how tall it is.
    let mut swaying: Vec<(usize, f32, f32)> = Vec::new();
    for (n, &Tree(x, z, height, kind)) in route.trees.iter().enumerate() {
        let species = route.species_of(n);
        // What keeps its leaves catches the light as in summer.
        let light = if species.evergreen() {
            evergreen
        } else {
            light
        };
        let n = n as u32;
        let base = Vec3::new(x, g.height(x, z) - 0.25, z);
        swaying.push((m.corner_count(), base.y, height));
        let close = near.within(x, z, TREES_NEAR_M);
        // Near the road a trunk is in pieces, and bends in the wind.
        let supple = near.within(x, z, SUPPLE_M);
        let pieces = |from: Vec3, to: Vec3| {
            if supple {
                ((from.distance(to) / TRUNK_PIECE_M).ceil() as u32).clamp(2, 5)
            } else {
                1
            }
        };
        let turn = chance(n, 3) * 3.0;
        if species == Species::DatePalm {
            palm(&mut m, base, height, n, close);
            continue;
        }
        if let Some(needles) = needles_of(species, look.season) {
            // A conifer of a species: its tiers of needles, as dark as it
            // is.
            let color = white(rgb(needles.color));
            let radius = (height * needles.of_height).clamp(needles.least, needles.most);
            if close {
                let top = base + Vec3::Y * height * 0.25;
                m.stem(base, top, height * 0.035 + 0.15, pieces(base, top), trunk);
                for (k, &(r, h, lift)) in needles.tiers.iter().enumerate() {
                    m.cone(
                        base + Vec3::Y * height * lift,
                        radius * r,
                        height * h,
                        6,
                        turn + k as f32,
                        mix(color, light, 0.07 * k as f32),
                    );
                }
            } else {
                m.cone(
                    base + Vec3::Y * height * 0.12,
                    radius,
                    height * 0.9,
                    5,
                    turn,
                    color,
                );
            }
            continue;
        }
        if let Some(pine) = pine_of(species) {
            // A pine of a species: its crown on a bare trunk, leaning as it
            // grows, a lower tuft beside it.
            let radius = (height * pine.of_height).clamp(pine.least, pine.most);
            let side = Vec3::new(turn.cos(), 0.0, turn.sin());
            let crown =
                base + Vec3::Y * (height - radius * pine.flat * 0.8) + side * height * pine.lean;
            let color = white(brighten(rgb(pine.color), 0.9 + chance(n, 4) * 0.2));
            if close {
                let thick = height * 0.02 + 0.15;
                match pine.upper {
                    Some(upper) => {
                        let middle = base.lerp(crown, 0.45);
                        m.stem(base, middle, thick, pieces(base, middle), trunk);
                        m.stem(
                            middle,
                            crown,
                            thick * 0.8,
                            pieces(middle, crown),
                            rgb(upper),
                        );
                    }
                    None => m.stem(base, crown, thick, pieces(base, crown), trunk),
                }
                m.icosahedron(
                    crown,
                    Vec3::new(radius, radius * pine.flat, radius),
                    color,
                    mix(color, light, 0.3),
                );
                // Its lower tufts, on one side then the other.
                for tuft in 1..pine.tufts {
                    let away = if tuft % 2 == 1 { -side } else { side };
                    let at = crown + away * radius * 0.55
                        - Vec3::Y * radius * pine.flat * (0.9 + 0.7 * (tuft - 1) as f32)
                        + side.cross(Vec3::Y) * radius * 0.3;
                    m.icosahedron(
                        at,
                        Vec3::new(radius * 0.6, radius * pine.flat * 0.7, radius * 0.6),
                        brighten(color, 0.92),
                        mix(color, light, 0.25),
                    );
                }
            } else {
                lump(
                    &mut m,
                    crown,
                    radius,
                    radius * pine.flat * 1.05,
                    color,
                    mix(color, light, 0.25),
                );
            }
            continue;
        }
        match kind {
            Tree::CONIFER => {
                let radius = (height * 0.2).clamp(1.6, 4.5);
                if close {
                    let top = base + Vec3::Y * height * 0.25;
                    m.stem(base, top, height * 0.035 + 0.15, pieces(base, top), trunk);
                    for (k, (r, h, lift)) in
                        [(1.0, 0.5, 0.18), (0.75, 0.45, 0.42), (0.5, 0.4, 0.62)]
                            .into_iter()
                            .enumerate()
                    {
                        m.cone(
                            base + Vec3::Y * height * lift,
                            radius * r,
                            height * h,
                            6,
                            turn + k as f32,
                            mix(pine, light, 0.07 * k as f32),
                        );
                    }
                } else {
                    m.cone(
                        base + Vec3::Y * height * 0.12,
                        radius,
                        height * 0.9,
                        5,
                        turn,
                        pine,
                    );
                }
            }
            Tree::PINE => {
                // A bare trunk and a wide, flat crown.
                let radius = (height * 0.42).clamp(2.2, 5.5);
                let crown = base + Vec3::Y * (height - radius * 0.3);
                let color = brighten(umbrella, 0.9 + chance(n, 4) * 0.2);
                if close {
                    m.stem(
                        base,
                        crown,
                        height * 0.03 + 0.18,
                        pieces(base, crown),
                        trunk,
                    );
                    m.icosahedron(
                        crown,
                        Vec3::new(radius, radius * 0.42, radius),
                        color,
                        mix(color, light, 0.3),
                    );
                } else {
                    lump(
                        &mut m,
                        crown,
                        radius,
                        radius * 0.45,
                        color,
                        mix(color, light, 0.25),
                    );
                }
            }
            Tree::OLIVE => {
                // Low, round and grey-green.
                let color = brighten(olive, 0.9 + chance(n, 4) * 0.2);
                let crown = base + Vec3::Y * height * 0.62;
                if close {
                    m.stem(base, crown, 0.32, pieces(base, crown), trunk);
                }
                lump(
                    &mut m,
                    crown,
                    height * 0.5,
                    height * 0.42,
                    color,
                    mix(color, light, 0.25),
                );
            }
            Tree::HEDGE => {
                let color = brighten(hedge, 0.9 + chance(n, 4) * 0.2);
                // Down to the ground: a bush has no trunk to stand on.
                let radius = (height * 0.45).clamp(1.2, 3.2);
                lump(
                    &mut m,
                    base + Vec3::Y * (0.25 + height * 0.36),
                    radius,
                    height * 0.66,
                    color,
                    mix(color, light, 0.3),
                );
            }
            _ => {
                let shape = crown_of(species);
                // Orchards keep theirs till winter.
                let shed = if kind == Tree::ORCHARD && look.season != Season::Winter {
                    0.0
                } else {
                    shed_of(species, look.season, shed)
                };
                let without = chance(n, 9) < shed;
                let own = leaves_of_species(species, look.season).filter(|_| !without);
                let color = match own {
                    Some(own) => white(rgb(own[(chance(n, 5) * 3.0) as usize % 3])),
                    None => {
                        let palette = if without { &twigs } else { &leaves };
                        palette[(chance(n, 5) * palette.len() as f32) as usize % palette.len()]
                    }
                };
                // An evergreen oak is no smaller in winter.
                let bare = if species.evergreen() { 1.0 } else { bare };
                let (height, radius) = if kind == Tree::ORCHARD {
                    (height, 1.7 * bare)
                } else {
                    (
                        height,
                        (height * shape.of_height).clamp(shape.least, shape.most) * bare,
                    )
                };
                let (trunk, bark) = match shape.bark {
                    Some(own) if look.snow => (rgb(own), mix(rgb(own), rgb(0xe8ecef), 0.3)),
                    Some(own) => (rgb(own), rgb(own)),
                    None => (trunk, bark),
                };
                if without && near.within(x, z, BRANCHES_M) {
                    let twigs = near.within(x, z, TWIGS_M);
                    let pieces = if supple { 3 } else { 1 };
                    leafless(&mut m, base, height, radius, n, bark, twigs, pieces);
                    continue;
                }
                let crown = base + Vec3::Y * (height - radius * shape.under);
                if close {
                    if species == Species::CorkOak {
                        // Its foot stripped of its cork, red.
                        let stripped = base + Vec3::Y * 1.8;
                        m.stem(base, stripped, height * 0.03 + 0.24, 1, rgb(0x8e3b23));
                        m.stem(
                            stripped,
                            crown,
                            height * 0.03 + 0.2,
                            pieces(stripped, crown),
                            trunk,
                        );
                    } else {
                        m.stem(base, crown, height * 0.03 + 0.2, pieces(base, crown), trunk);
                    }
                    m.icosahedron(
                        crown,
                        Vec3::new(radius, radius * shape.tall, radius),
                        color,
                        mix(color, light, 0.45),
                    );
                } else {
                    lump(
                        &mut m,
                        crown,
                        radius,
                        radius * shape.lumpy,
                        color,
                        mix(color, light, 0.35),
                    );
                }
            }
        }
    }
    for (k, &(from, foot, height)) in swaying.iter().enumerate() {
        let to = swaying.get(k + 1).map_or(m.corner_count(), |next| next.0);
        m.sways(from..to, foot, height);
    }
    m
}

/// How far from a broadleaf its leaves fall, metres.
const FALL_M: f32 = 9.0;
/// How many fallen leaves a route has at most (two triangles each).
const FALLEN_MAX: usize = 60_000;
/// How far from the route's road the other ways have theirs.
const FALLEN_WAYS_M: f32 = 160.0;

/// In autumn, leaves fallen on the tracks and the paths under the
/// broadleaves: on the route's road where it is not asphalt, and on the
/// tracks and paths around it. Nothing in another season.
pub fn fallen_leaves(route: &Route, look: Look) -> FlatMesh {
    use std::f32::consts::TAU;
    let mut m = FlatMesh::new();
    if look.season != Season::Autumn {
        return m;
    }
    let mut broadleaves = rustine_world::Near::new();
    for (n, tree) in route.trees.iter().enumerate() {
        if matches!(tree.3, Tree::BROADLEAF | Tree::ORCHARD) && !route.species_of(n).evergreen() {
            broadleaves.add(tree.0, tree.1, n);
        }
    }
    let under = |p: Vec2| {
        broadleaves.around(p.x, p.y).any(|n: usize| {
            let tree = &route.trees[n];
            (tree.0 - p.x).hypot(tree.1 - p.y) < FALL_M
        })
    };
    let palette = [0xb5651d, 0xc98b2c, 0x8b4513, 0xd2a23c, 0x9c6b30, 0xa0522d].map(rgb);
    // A leaf, or a few stuck together, flat on the ground at `at`.
    let lay = |m: &mut FlatMesh, at: Vec3, seed: u32| {
        let size = 0.18 + 0.24 * chance(seed, 1);
        let a = chance(seed, 2) * TAU;
        let u = Vec3::new(a.cos(), 0.0, a.sin()) * size;
        let v = Vec3::new(-a.sin(), 0.0, a.cos()) * size * 0.7;
        let color = palette[(chance(seed, 3) * palette.len() as f32) as usize % palette.len()];
        m.quad_facing(
            at - u - v,
            at + u - v * 0.6,
            at + u * 0.8 + v,
            at - u * 0.7 + v * 0.9,
            Vec3::Y,
            color,
        );
    };
    // The route's road, where it is a track or a path.
    let last = route.line.len() - 1;
    for k in 0..route.line.len() {
        if route.surfaces[k] == Surface::Paved
            || route.on_bridge(k)
            || route.in_tunnel(k)
            || m.triangle_count() >= 2 * FALLEN_MAX
        {
            continue;
        }
        let p = route.line[k];
        let middle = Vec2::new(p[0], p[1]);
        if !under(middle) {
            continue;
        }
        let along = heading(route, k);
        let across = Vec2::new(-along.y, along.x);
        let next = route.line[(k + 1).min(last)];
        let rise = if k < last {
            (next[2] - p[2]) / route.step()
        } else {
            0.0
        };
        let half = route.half_width_at(k);
        for j in 0..7 {
            let seed = (k as u32).wrapping_mul(7).wrapping_add(j);
            let ahead = (chance(seed, 4) - 0.5) * route.step();
            let side = (chance(seed, 5) * 2.0 - 1.0) * half * 0.95;
            let at = middle + along * ahead + across * side;
            // Over the road's surface and what is painted on it.
            lay(
                &mut m,
                Vec3::new(at.x, p[2] + rise * ahead + 0.065, at.y),
                seed,
            );
        }
    }
    // The tracks and the paths around it.
    let line = Line::of(route);
    for (n, way) in route.ways.iter().enumerate() {
        if !matches!(way.kind, Way::TRACK | Way::PATH) || way.heights.is_some() {
            continue;
        }
        let lift = lift_of(way.kind) + 0.02;
        let points = way_line(route, way);
        let g = &route.grid;
        for (j, pair) in points.windows(2).enumerate() {
            if m.triangle_count() >= 2 * FALLEN_MAX {
                break;
            }
            let (a, b) = (pair[0], pair[1]);
            let flat = Vec2::new(a.x, a.z);
            if !under(flat) || line.off(a.x, a.z).is_none_or(|(d, ..)| d > FALLEN_WAYS_M) {
                continue;
            }
            let along = Vec2::new(b.x - a.x, b.z - a.z).normalize_or_zero();
            let across = Vec3::new(-along.y, 0.0, along.x);
            let pieces = (a.distance(b) / 0.8).ceil() as u32;
            for piece in 0..pieces {
                let seed = (n as u32)
                    .wrapping_mul(7919)
                    .wrapping_add((j as u32) << 8)
                    .wrapping_add(piece);
                let at = a.lerp(b, (piece as f32 + chance(seed, 6)) / pieces as f32)
                    + across * (chance(seed, 7) * 2.0 - 1.0) * way.width * 0.5;
                // On the ground, as the way is painted on it.
                let at = at.with_y(g.height(at.x, at.z));
                lay(&mut m, at + Vec3::Y * lift, seed);
            }
        }
    }
    m
}

/// A column with `sides` faces, from one radius at its foot to another at
/// its top, closed above.
pub fn column(
    m: &mut FlatMesh,
    foot: Vec3,
    radii: [f32; 2],
    height: f32,
    sides: u32,
    color: [f32; 4],
) {
    let at = |k: u32, radius: f32, y: f32| {
        let a = k as f32 / sides as f32 * std::f32::consts::TAU;
        foot + Vec3::new(a.cos() * radius, y, a.sin() * radius)
    };
    let inside = foot + Vec3::Y * height / 2.0;
    let top = foot + Vec3::Y * height;
    for k in 0..sides {
        let shade = brighten(
            color,
            0.88 + 0.12
                * (k as f32 / sides as f32 * std::f32::consts::TAU)
                    .cos()
                    .abs(),
        );
        face(
            m,
            at(k, radii[0], 0.0),
            at(k + 1, radii[0], 0.0),
            at(k + 1, radii[1], height),
            at(k, radii[1], height),
            inside,
            shade,
        );
        m.tri_outward(
            at(k, radii[1], height),
            at(k + 1, radii[1], height),
            top,
            inside,
            color,
        );
    }
}

/// What stands out above the fields: pylons and their lines, water
/// towers, steeples, crosses.
/// The arms of a power line's pylon, as high up it (shares of its
/// height) and as long on each side, metres.
const ARMS: [(f32, f32); 3] = [(0.72, 5.0), (0.86, 7.0), (1.0, 5.0)];
/// A pylon the data leaves out where a line turns, metres.
const PYLON_M: f32 = 27.0;

/// How high a pylon of a line of `kv` stands where the data say not, and
/// how wide it is against one whose voltage is not known (`PYLON_M`, its
/// legs `PYLON_LEGS_M` apart, its `ARMS`): a line of 63 kV on slim
/// pylons, one of 400 kV on tall and wide ones.
fn pylon_size(kv: u16) -> (f32, f32) {
    match kv {
        0 => (PYLON_M, 1.0),
        1..=70 => (21.0, 0.7),
        71..=120 => (25.0, 0.85),
        121..=180 => (30.0, 1.0),
        181..=300 => (36.0, 1.2),
        _ => (45.0, 1.5),
    }
}
/// The least a wire hangs above the ground, metres.
const WIRE_CLEARS_M: f32 = 8.0;

/// A pylon: four legs leaning in, and its arms across the line it carries
/// (`across`, level).
/// How far a pylon's legs stand from its middle, along and across.
const PYLON_LEGS_M: f32 = 3.2;

/// Where a pylon of the data stands: where the data put it, unless its
/// legs would stand on the rider's road or its shoulder, in which case it
/// is moved back from the road until they clear it.
fn pylon_spot(route: &Route, line: &Line, x: f32, z: f32, wide: f32) -> Vec2 {
    let at = Vec2::new(x, z);
    let Some((d, k, away)) = line.off(x, z) else {
        return at;
    };
    // The legs, a diagonal from the middle, whichever way it is turned.
    let reach = PYLON_LEGS_M * wide * std::f32::consts::SQRT_2 + 0.4;
    let clear = route.half_width_at(k) + route.shoulder_at(k) + 0.3 + reach;
    if d >= clear || route.on_bridge(k) {
        return at;
    }
    let away = if d > 1e-3 { Vec2::from(away) } else { Vec2::X };
    at + away * (clear - d)
}

fn pylon(m: &mut FlatMesh, foot: Vec3, h: f32, across: Vec3, wide: f32, steel: [f32; 4]) {
    let along = Vec3::new(across.z, 0.0, -across.x);
    let top = foot + Vec3::Y * h;
    for (dx, dz) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        m.beam(
            foot + (across * dx + along * dz) * PYLON_LEGS_M * wide,
            top + (across * dx + along * dz) * 0.5 * wide,
            0.35,
            steel,
        );
    }
    for (level, arm) in ARMS {
        let at = top.with_y(foot.y + h * level);
        m.beam(
            at - across * arm * wide,
            at + across * arm * wide,
            0.3,
            steel,
        );
    }
}

/// Where a pylon's wires hang from: the end of each arm, a little under it.
fn arm_ends(foot: Vec3, h: f32, across: Vec3, wide: f32) -> [Vec3; 6] {
    let mut ends = [Vec3::ZERO; 6];
    for (k, (level, arm)) in ARMS.into_iter().enumerate() {
        let at = foot + Vec3::Y * (h * level - 0.6);
        ends[2 * k] = at - across * arm * wide;
        ends[2 * k + 1] = at + across * arm * wide;
    }
    ends
}

/// A pylon of a power line.
#[derive(Debug, Clone, Copy)]
struct Tower {
    foot: Vec3,
    height: f32,
    /// The way its arms point: across the line, level.
    across: Vec3,
    /// How wide it is, by its line's voltage (`pylon_size`).
    wide: f32,
    /// The landmark it is, when the data has it.
    mark: Option<usize>,
}

/// The power lines of a route, pylon by pylon: each line cut where it
/// leaves the world (lines run on for kilometres beyond it), each of its
/// points a pylon (the data's, or one of `PYLON_M` where it has none). A
/// pylon the data has not is never set on a road, a track or a path, nor
/// by the rider's road: the line goes on over that point.
fn power_lines(route: &Route, on_ground: &dyn Fn(f32, f32) -> Vec3) -> Vec<Vec<Tower>> {
    let g = &route.grid;
    let (line, ways, rails) = (Line::of(route), Ways::of(route), Rails::of(route));
    let room = |at: Vec2| {
        let off_the_road = line
            .off(at.x, at.y)
            .is_none_or(|(d, k, _)| d > route.half_width_at(k) + route.shoulder_at(k) + 5.0);
        let on_a_way = ways.within(at.x, at.y, |way| {
            (way.kind != Way::STREAM).then_some(way.width / 2.0 + 4.0)
        });
        off_the_road && !on_a_way && !rails.near(at.x, at.y, 4.0)
    };
    let pylons: Vec<(usize, Vec3, f32)> = route
        .landmarks
        .iter()
        .enumerate()
        .filter(|(_, mark)| mark.kind == "pylon")
        .map(|(n, mark)| {
            let at = pylon_spot(route, &line, mark.x, mark.z, 1.0);
            (n, on_ground(at.x, at.y), mark.height.max(2.0))
        })
        .collect();
    let mut lines = Vec::new();
    for (n, wire) in route.wires.iter().enumerate() {
        let (height, wide) = pylon_size(route.kv_of(n));
        let mut stretches: Vec<Vec<Vec2>> = vec![Vec::new()];
        for p in wire {
            if g.cell_at(p[0], p[1]).is_some() {
                stretches.last_mut().unwrap().push(Vec2::from(*p));
            } else if !stretches.last().unwrap().is_empty() {
                stretches.push(Vec::new());
            }
        }
        for stretch in stretches.into_iter().filter(|stretch| stretch.len() >= 2) {
            let n = stretch.len();
            let towers = (0..n)
                .filter_map(|k| {
                    let (a, b) = (stretch[k.saturating_sub(1)], stretch[(k + 1).min(n - 1)]);
                    let along = (b - a).normalize_or(Vec2::X);
                    let across = Vec3::new(-along.y, 0.0, along.x);
                    let at = stretch[k];
                    let near = pylons
                        .iter()
                        .filter(|(_, foot, _)| Vec2::new(foot.x, foot.z).distance(at) < 30.0)
                        .min_by(|p, q| {
                            let d = |foot: &Vec3| Vec2::new(foot.x, foot.z).distance(at);
                            d(&p.1).total_cmp(&d(&q.1))
                        });
                    match near {
                        Some(&(mark, _, data_height)) => Some(Tower {
                            foot: {
                                let (x, z) = (route.landmarks[mark].x, route.landmarks[mark].z);
                                let at = pylon_spot(route, &line, x, z, wide);
                                on_ground(at.x, at.y)
                            },
                            height: data_height,
                            across,
                            wide,
                            mark: Some(mark),
                        }),
                        None => room(at).then(|| Tower {
                            foot: on_ground(at.x, at.y),
                            height,
                            across,
                            wide,
                            mark: None,
                        }),
                    }
                })
                .collect();
            lines.push(towers);
        }
    }
    lines
}

pub fn landmarks(route: &Route) -> FlatMesh {
    let g = &route.grid;
    let mut m = FlatMesh::new();
    let on_ground = |x: f32, z: f32| Vec3::new(x, g.height(x, z) - 0.2, z);
    let (steel, concrete, stone, slate) =
        (rgb(0x8d949b), rgb(0xd3ccbf), rgb(0xdccfb0), rgb(0x5f6672));
    let lines = power_lines(route, &on_ground);
    // Which way the arms of the data's pylons point (across their line),
    // and how wide they are (by its voltage).
    let across_of: HashMap<usize, (Vec3, f32)> = lines
        .iter()
        .flatten()
        .filter_map(|tower| tower.mark.map(|mark| (mark, (tower.across, tower.wide))))
        .collect();
    let line = Line::of(route);
    for (n, mark) in route.landmarks.iter().enumerate() {
        let foot = on_ground(mark.x, mark.z);
        let h = mark.height.max(2.0);
        match mark.kind.as_str() {
            "pylon" => {
                let (across, wide) = across_of.get(&n).copied().unwrap_or((Vec3::X, 1.0));
                let at = pylon_spot(route, &line, mark.x, mark.z, wide);
                pylon(&mut m, on_ground(at.x, at.y), h, across, wide, steel);
            }
            "water_tower" => {
                column(&mut m, foot, [3.0, 2.6], h * 0.68, 8, concrete);
                column(
                    &mut m,
                    foot + Vec3::Y * h * 0.68,
                    [3.2, 7.0],
                    h * 0.2,
                    8,
                    concrete,
                );
                column(
                    &mut m,
                    foot + Vec3::Y * h * 0.88,
                    [7.0, 6.4],
                    h * 0.12,
                    8,
                    brighten(concrete, 0.95),
                );
            }
            crate::steeple::KIND => crate::steeple::steeple(&mut m, foot, h, stone, slate),
            "cross" => {
                let stone = rgb(0xc9c2b2);
                m.cuboid(
                    foot + Vec3::Y * 0.4,
                    Vec3::new(0.6, 0.4, 0.6),
                    Quat::IDENTITY,
                    stone,
                );
                m.beam(
                    foot + Vec3::Y * 0.8,
                    foot + Vec3::Y * (h + 0.8),
                    0.22,
                    stone,
                );
                m.beam(
                    foot + Vec3::new(-0.7, h * 0.72 + 0.8, 0.0),
                    foot + Vec3::new(0.7, h * 0.72 + 0.8, 0.0),
                    0.2,
                    stone,
                );
            }
            "chimney" => column(&mut m, foot, [1.3, 0.9], h, 6, rgb(0xa5694c)),
            // Its rotor turns, apart (`turbines.rs`).
            crate::turbines::KIND => crate::turbines::tower(&mut m, foot, h),
            "lighthouse" => {
                // A white tower, a gallery, and the lantern under its cap.
                let (white, dark) = (rgb(0xf3efe4), rgb(0x3d4650));
                column(&mut m, foot, [2.4, 1.7], h * 0.78, 8, white);
                column(&mut m, foot + Vec3::Y * h * 0.78, [2.3, 2.3], 0.35, 8, dark);
                column(
                    &mut m,
                    foot + Vec3::Y * (h * 0.78 + 0.35),
                    [1.3, 1.3],
                    h * 0.14,
                    8,
                    rgb(0xcfe3ea),
                );
                m.cone(
                    foot + Vec3::Y * (h * 0.92 + 0.35),
                    1.7,
                    h * 0.08,
                    8,
                    0.0,
                    dark,
                );
            }
            _ => {
                m.beam(foot, foot + Vec3::Y * h, 0.35, steel);
            }
        }
    }
    // The lines: the pylons the data leaves out, then from pylon to pylon
    // a wire from the end of each arm to the same on the next, hanging.
    let wire = rgb(0x4a4d52);
    for towers in &lines {
        for tower in towers.iter().filter(|tower| tower.mark.is_none()) {
            pylon(
                &mut m,
                tower.foot,
                tower.height,
                tower.across,
                tower.wide,
                steel,
            );
        }
        for pair in towers.windows(2) {
            let ends = |t: &Tower| arm_ends(t.foot, t.height, t.across, t.wide);
            let (a, b) = (ends(&pair[0]), ends(&pair[1]));
            for (from, to) in a.into_iter().zip(b) {
                for piece in hanging(from, to, &|x, z| g.height(x, z)).windows(2) {
                    m.beam(piece[0], piece[1], 0.12, wire);
                }
            }
        }
    }
    m
}

/// A wire from `from` to `to`, in pieces: it sags as a wire does (a
/// thirtieth of its span in the middle), less where that would bring it
/// nearer the ground than `WIRE_CLEARS_M`.
fn hanging(from: Vec3, to: Vec3, ground: &dyn Fn(f32, f32) -> f32) -> Vec<Vec3> {
    const PIECES: usize = 10;
    let span = from.with_y(0.0).distance(to.with_y(0.0));
    let at = |t: f32| from.lerp(to, t);
    // The most it may sag, from what clearance each piece has.
    let mut sag = span / 30.0;
    for k in 1..PIECES {
        let t = k as f32 / PIECES as f32;
        let p = at(t);
        let room = p.y - ground(p.x, p.z) - WIRE_CLEARS_M;
        sag = sag.min((room / (4.0 * t * (1.0 - t))).max(0.0));
    }
    (0..=PIECES)
        .map(|k| {
            let t = k as f32 / PIECES as f32;
            at(t) - Vec3::Y * 4.0 * sag * t * (1.0 - t)
        })
        .collect()
}

/// What a route's world is made of, ready for a game shell to draw.
pub struct World {
    /// All that neither moves nor glows, in one mesh for each square of
    /// ground (`TILE_M`): one thing to draw, or to leave out, for each.
    pub tiles: Vec<FlatMesh>,
    /// Its trees and what grows small at their feet, by squares too:
    /// they sway in the wind (`geometry::FlatMesh::sways`), and are drawn
    /// as what does.
    pub swaying: Vec<FlatMesh>,
    /// Its water (lakes, rivers, the sea and the sea beyond), by squares
    /// too: drawn as water.
    pub water: Vec<FlatMesh>,
    /// What glows in the dark, by squares too: the windows lit from the
    /// evening, those lit later, and the street lamps' heads, each with
    /// the darkness it lights up from (`daylight::Lamp`).
    pub glowing: Vec<(FlatMesh, f32)>,
    /// The churches' stained glass and the steeples' clock faces, by
    /// squares: lit as all else by day.
    pub stained: Vec<FlatMesh>,
    /// The same squares, in the colours they glow in from the evening,
    /// lit from behind (`lit_from_behind`): drawn instead.
    pub stained_lit: Vec<FlatMesh>,
    /// The panes of the shops, by squares: clear, what is behind them seen
    /// through a little of the sky.
    pub panes: Vec<FlatMesh>,
    /// Where the night's lights go (`night.rs`).
    pub nightscape: Nightscape,
    /// The tops of the chimneys, which smoke now and then (`smoke.rs`).
    pub chimneys: Vec<Vec3>,
    /// A volcano's fumaroles, which smoke day and night.
    pub vents: Vec<Vec3>,
    /// Its lava, glowing day and night (`lava.rs`).
    pub lava: FlatMesh,
    /// A city's neon (its towers', its skyway's), glowing day and night.
    pub neon: FlatMesh,
    /// The clouds of every day; brighter than a palette goes, and casting
    /// no shadow.
    pub clouds: FlatMesh,
    /// The clouds more weather shows, from how much of the sky it covers
    /// (`weather::Conditions::cover`): more of them, then a sheet.
    pub more_clouds: Vec<(FlatMesh, f32)>,
    /// How many triangles each part has, for the log.
    pub shares: Vec<(&'static str, usize)>,
    pub triangles: usize,
    /// What a camera keeps out of near the road (`solids.rs`).
    pub solids: Solids,
}

impl World {
    /// The world of a route; `slabs`: the ground far from the road in
    /// large slabs (not where rays are traced, `terrain`).
    pub fn build(route: &Route, slabs: bool) -> Self {
        Self::build_in(route, slabs, Look::default())
    }

    /// The same, as the season has it (`look`).
    pub fn build_in(route: &Route, slabs: bool, look: Look) -> Self {
        Self::build_saying(route, slabs, look, &mut |_| {})
    }

    /// The same, saying what it makes as it goes (the loading screen's
    /// steps).
    pub fn build_saying(
        route: &Route,
        slabs: bool,
        look: Look,
        said: &mut dyn FnMut(Step),
    ) -> Self {
        said(Step::Houses);
        let (mut houses, chimneys) = houses(route);
        // Behind a window in five a lamp is lit from the evening, behind
        // one more in three at night: which, by where it is.
        let behind = |corner: Vec3| {
            chance(
                (corner.x * 7.0) as i32 as u32,
                (corner.z * 7.0 + corner.y * 31.0) as i32 as u32,
            )
        };
        let lit = houses.faces_of(rgb(GLASS), |corner| behind(corner) < 0.2);
        said(Step::Landmarks);
        let mut landmarks = landmarks(route);
        // Stained glass and clock faces, drawn apart: as all else by day,
        // lit from behind at night (rather than a copy in front of them,
        // which hid their lead and the hours' marks).
        let mut stained = houses.take_upright(&STAINED.map(rgb));
        stained.append(landmarks.take_upright(&[rgb(crate::steeple::DIAL)]));
        let mut stained_lit = stained.repainted(lit_from_behind);
        // The shops' rooms, the same way: by day, and lit from the evening.
        let shops = crate::shop::rooms(route);
        stained.append(shops.rooms);
        stained_lit.append(shops.rooms_lit);
        let late = houses.faces_of(rgb(GLASS), |corner| (0.2..0.55).contains(&behind(corner)));
        said(Step::StreetLamps);
        let (lamp_posts, lamp_heads, mut lamp_lights) = street_lamps(route);
        // Where their light falls, at night.
        let mut window_lights = Vec::new();
        for (windows, from) in [(&lit, EVENING), (&late, LATE)] {
            window_lights.extend(lights_of(windows).into_iter().map(|at| (at, from)));
        }
        window_lights.extend(shops.lights.into_iter().map(|at| (at, EVENING)));
        said(Step::Ground);
        let (ground, mut water) = terrain_parts(route, slabs, look);
        // A canal on its bridge: its water is water too.
        let aqueducts = crate::aqueduct::aqueducts(route);
        water.append(aqueducts.water);
        let water_triangles = water.triangle_count();
        let lava = crate::lava::lava(route);
        let towers = crate::tower::towers(route);
        let (mut neon, skyway_lights) = crate::bridge::neon(route);
        neon.append(towers.neon);
        lamp_lights.extend(skyway_lights);
        said(Step::Undergrowth);
        let undergrowth = crate::undergrowth::undergrowth(route, look);
        said(Step::Tunnels);
        let tunnels = crate::tunnel::tunnels(route);
        lamp_lights.extend(&tunnels.lights);
        let [boulders, fallen, _, flowers, ferns, mushrooms] = undergrowth.counts;
        info!(
            "by the road: {boulders} boulders, {fallen} fallen trunks and stumps, \
             {flowers} clumps of flowers, {ferns} ferns, {mushrooms} rings of mushrooms"
        );
        // Each part made in turn, said as it starts.
        let mut part = |step: Step, make: &dyn Fn() -> FlatMesh| {
            said(step);
            make()
        };
        // Dry in a tunnel, whatever the weather.
        let road = part(Step::Road, &|| {
            crate::tunnel::dried(route, road_in(route, look))
        });
        let ways = part(Step::Ways, &|| {
            crate::tunnel::dried(route, ways_in(route, look))
        });
        let mut bridges = part(Step::Bridges, &|| crate::bridge::bridges(route));
        bridges.append(aqueducts.stone);
        let railways = part(Step::Railways, &|| crate::railway::railways(route));
        let cemeteries = part(Step::Cemeteries, &|| crate::cemetery::cemeteries(route));
        let car_parks = part(Step::CarParks, &|| crate::car_park::car_parks(route));
        let campsites = part(Step::Campsites, &|| {
            crate::camping::campsites(route, look.season)
        });
        let walls = part(Step::Walls, &|| crate::wall::walls(route));
        let waterworks = part(Step::Waterworks, &|| crate::waterworks::waterworks(route));
        let fences = part(Step::Fences, &|| crate::wall::fences(route));
        let pools = part(Step::Pools, &|| crate::pool::pools(route));
        let pitches = crate::pitch::pitches(route);
        let roundabouts = part(Step::Roundabouts, &|| crate::roundabout::roundabouts(route));
        let vines = part(Step::Vines, &|| crate::vines::vines(route, look));
        let trees = part(Step::Trees, &|| trees_in(route, look));
        let leaves = fallen_leaves(route, look);
        let power = part(Step::PowerLines, &|| crate::power::network(route));
        let still = part(Step::Herds, &|| crate::life::still(route));
        let signs = part(Step::Signs, &|| crate::poi::place(route).still);
        let parts = [
            ("ground", ground),
            ("road", road),
            ("ways", ways),
            ("bridges", bridges),
            ("tunnels", tunnels.stone),
            ("railways", railways),
            ("cemeteries", cemeteries),
            ("car parks", car_parks),
            ("campsites", campsites),
            ("walls", walls),
            ("waterworks", waterworks),
            ("fences", fences),
            ("pools", pools),
            ("pitches", pitches),
            ("roundabouts", roundabouts),
            ("vines", vines),
            ("buildings", houses),
            ("towers", towers.glass),
            ("trees", trees),
            ("fallen leaves", leaves),
            ("boulders and trunks", undergrowth.large),
            ("undergrowth", undergrowth.small),
            ("landmarks", landmarks),
            ("power lines", power),
            ("lamps", lamp_posts),
            ("life", still),
            ("points of interest", signs),
        ];
        // What a camera keeps out of, near the road: what stands, as it
        // is drawn, and the lap board over it.
        let near = Within::of(route, CAMERAS_REACH_M);
        let mut solids = Solids::new();
        for (name, part) in &parts {
            if STANDING.contains(name) {
                solids.add(part, |x, z| near.has(x, z));
            }
        }
        if let Some(board) = crate::lap_board::LapBoard::of_route(route) {
            solids.add_all(&board.mesh());
        }
        info!("cameras keep out of {} triangles", solids.len());
        let (mut whole, mut shares) = (
            FlatMesh::new(),
            vec![
                ("water", water_triangles),
                ("stained glass", stained.triangle_count()),
                ("lava", lava.mesh.triangle_count()),
                ("neon", neon.triangle_count()),
            ],
        );
        // What sways in the wind is drawn apart.
        let mut swaying = FlatMesh::new();
        for (name, part) in parts {
            shares.push((name, part.triangle_count()));
            if name == "trees" || name == "undergrowth" {
                swaying.append(part);
            } else {
                whole.append(part);
            }
        }
        let triangles = whole.triangle_count()
            + swaying.triangle_count()
            + water_triangles
            + stained.triangle_count()
            + lava.mesh.triangle_count()
            + neon.triangle_count();
        let mut glowing = Vec::new();
        // A tunnel's lamps are lit day and night.
        for (lights, from) in [
            (lit, EVENING),
            (late, LATE),
            (towers.evening, EVENING),
            (towers.late, LATE),
            (lamp_heads, EVENING),
            (tunnels.lamps, 0.0),
        ] {
            glowing.extend(lights.tiles(TILE_M).into_iter().map(|tile| (tile, from)));
        }
        said(Step::Squares);
        let tiles = whole.tiles(TILE_M);
        let swaying = swaying.tiles(TILE_M);
        let water = water.tiles(TILE_M);
        let (stained, stained_lit) = (stained.tiles(TILE_M), stained_lit.tiles(TILE_M));
        said(Step::Clouds);
        Self {
            tiles,
            swaying,
            water,
            glowing,
            stained,
            stained_lit,
            panes: shops.panes.tiles(TILE_M),
            nightscape: Nightscape {
                lamps: lamp_lights,
                windows: window_lights,
                fires: lava.lights,
            },
            chimneys,
            vents: route
                .vents
                .iter()
                .map(|[x, z]| Vec3::new(*x, route.grid.height(*x, *z), *z))
                .collect(),
            lava: lava.mesh,
            neon,
            clouds: clouds(route),
            more_clouds: [(Layer::More, 0.3), (Layer::Sheet, 0.7)]
                .into_iter()
                .map(|(layer, from)| (more_clouds(route, layer), from))
                .collect(),
            shares,
            triangles,
            solids,
        }
    }
}

/// Routes for tests: the importer's village and small made-up ones; open
/// to the game shells' tests through the `testing` feature.
#[cfg(any(test, feature = "testing"))]
#[allow(dead_code)]
pub mod tests {
    use super::*;

    #[test]
    fn a_band_round_a_tight_zigzag_never_folds_over() {
        // Two right angles four metres apart, and a band from 2 to 6 m on
        // the inside of the first.
        let points: Vec<Vec3> = [
            (0.0, 0.0),
            (4.0, 0.0),
            (8.0, 0.0),
            (8.0, 4.0),
            (12.0, 4.0),
            (16.0, 4.0),
        ]
        .iter()
        .map(|(x, z)| Vec3::new(*x, 0.0, *z))
        .collect();
        for (from, to) in [(2.0, 6.0), (-6.0, -2.0)] {
            let edges = band_edges(&points, false, |_| (from, to), [0.0, 0.0]);
            // Neither edge goes back on itself: the band never folds.
            for k in 1..points.len() {
                let ahead = points[k] - points[k - 1];
                for (before, here) in [(edges[k - 1].0, edges[k].0), (edges[k - 1].1, edges[k].1)] {
                    assert!((here - before).dot(ahead) >= -1e-4, "{k}: {before} {here}");
                }
            }
        }
    }

    #[test]
    fn a_house_with_wings_has_its_roof_drawn_in_from_every_wall() {
        // An L, eight metres wide in each wing.
        let l = [
            Vec2::new(0.0, 0.0),
            Vec2::new(20.0, 0.0),
            Vec2::new(20.0, 8.0),
            Vec2::new(8.0, 8.0),
            Vec2::new(8.0, 18.0),
            Vec2::new(0.0, 18.0),
        ];
        let (inner, rise) = hipped(&l, 3.0, 4.0).expect("a roof");
        assert_eq!(inner.len(), l.len());
        assert!(rise > 0.5 && rise < 3.5, "{rise}");
        // Inside the walls, the same way round, the walls' ways kept.
        for p in &inner {
            assert!(p.x > 0.5 && p.y > 0.5 && p.x < 19.5 && p.y < 17.5, "{p}");
        }
        // Turned the other way, the same.
        let reversed: Vec<Vec2> = l.iter().rev().copied().collect();
        assert!(hipped(&reversed, 3.0, 4.0).is_some());
        // Too narrow to draw in: none.
        let thin = [
            Vec2::new(0.0, 0.0),
            Vec2::new(30.0, 0.0),
            Vec2::new(30.0, 1.2),
            Vec2::new(0.0, 1.2),
        ];
        assert!(drawn_in(&thin, 1.0).is_none());
    }

    #[test]
    fn a_lane_among_streets_has_no_pavement_and_opens_no_kerb() {
        // The village's side street, then the same as a cycle lane 2 m
        // wide: the route's pavement goes on past it.
        let street = village();
        let (n, mouth) = street
            .mouths
            .iter()
            .enumerate()
            .find(|(_, mouth)| {
                paved_beside(&street.ways[mouth.way]) && street.street_at(mouth.index)
            })
            .expect("a street that comes into the village's");
        assert!(opens(&street, mouth));
        let mut lane = street.clone();
        lane.ways[mouth.way].width = 2.0;
        assert!(!paved_beside(&lane.ways[mouth.way]));
        assert!(!opens(&lane, &lane.mouths[n]));
    }

    #[test]
    fn a_curved_front_has_windows_on_each_floor_whatever_the_registry_counts() {
        // A wall of 2.4 m, one of a curve, of a house 7.6 m high said to
        // have one floor: a window on each of two, no door.
        let facade = Facade {
            floors: Some(1),
            ..Facade::UNKNOWN
        };
        let mut m = FlatMesh::new();
        openings_in(
            &mut m,
            Vec3::ZERO,
            Vec3::new(2.4, 0.0, 0.0),
            7.6,
            Vec3::NEG_Z,
            Building::HOUSE,
            3,
            &facade,
            None,
        );
        let panes = m.faces().filter(|(_, c)| *c == rgb(GLASS)).count();
        assert_eq!(panes, 2 * 2);
    }

    #[test]
    fn a_low_house_has_its_windows_and_a_church_its_stained_glass() {
        let (from, to, out) = (
            Vec3::new(0.0, -0.4, 0.0),
            Vec3::new(20.0, -0.4, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        );
        let facade = Facade::of(Style::default(), false, None);
        // A house of a floor, 2.2 m to its gutter.
        let mut low = FlatMesh::default();
        openings_in(
            &mut low,
            from,
            to,
            2.2,
            out,
            Building::HOUSE,
            7,
            &facade,
            None,
        );
        let glass = low.faces_of(rgb(GLASS), |_| true);
        assert!(
            glass.triangle_count() >= 2 * 4,
            "{}",
            glass.triangle_count()
        );
        // Every window within the wall.
        assert!(glass.corners().all(|c| c.y < -0.4 + 2.2 + 0.4));
        // A church: coloured pieces, no plain glass.
        let mut church = FlatMesh::default();
        openings_in(
            &mut church,
            from,
            to,
            10.0,
            out,
            Building::CHURCH,
            7,
            &facade,
            None,
        );
        assert_eq!(church.faces_of(rgb(GLASS), |_| true).triangle_count(), 0);
        assert!(church.triangle_count() > 3 * 40);
    }

    #[test]
    fn no_window_is_in_the_ground_of_a_house_on_a_slope() {
        // A wall 20 m long, two floors high, its foot where the house
        // stands (0.4 m under its lowest ground), looking south.
        let (from, to, out) = (
            Vec3::new(0.0, -0.4, 0.0),
            Vec3::new(20.0, -0.4, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        );
        let glass = rgb(GLASS);
        let panes = |ground: Option<Ground<'_>>| {
            let mut m = FlatMesh::default();
            openings_in(
                &mut m,
                from,
                to,
                6.5,
                out,
                Building::HOUSE,
                5,
                &Facade::UNKNOWN,
                ground,
            );
            m.faces_of(glass, |_| true)
        };
        // On level ground, the windows of old, and the door.
        let level = panes(Some(&|_, _| 0.0));
        assert_eq!(
            level.triangle_count(),
            panes(None).triangle_count(),
            "level ground changes nothing"
        );
        // Doors stay where they were on level ground, as many as before.
        let doors = |ground: Option<Ground<'_>>, n: u32| {
            let mut m = FlatMesh::default();
            openings_in(
                &mut m,
                from,
                to,
                6.5,
                out,
                Building::HOUSE,
                n,
                &Facade::UNKNOWN,
                ground,
            );
            m.faces_of(rgb(0x6b4a34), |_| true).triangle_count()
        };
        let with_a_door = (0..20).filter(|n| doors(None, *n) > 0).count();
        assert!(with_a_door > 5, "{with_a_door} walls with a door");
        for n in 0..20 {
            assert_eq!(doors(Some(&|_, _| 0.0), n), doors(None, n), "wall {n}");
        }
        // The ground rises 3 m along the wall: the ground floor's windows
        // where the slope is above them are not there, the others are.
        let slope = |x: f32, _: f32| x * 0.15;
        let sloped = panes(Some(&slope));
        assert!(sloped.triangle_count() < level.triangle_count());
        assert!(sloped.triangle_count() > level.triangle_count() / 2);
        // Every pane's foot is above the ground in front of it.
        for (corners, _) in sloped.faces() {
            let foot = corners.iter().map(|c| c.y).fold(f32::MAX, f32::min);
            let x = corners.iter().map(|c| c.x).sum::<f32>() / 3.0;
            assert!(foot > slope(x, 0.0), "a pane under the ground at x {x}");
        }
    }

    #[test]
    fn an_outline_is_cut_into_triangles_that_cover_it() {
        let area = |t: &[Vec2; 3]| ((t[1] - t[0]).perp_dot(t[2] - t[0]) / 2.0).abs();
        // An L: 3 x 3 with a 2 x 2 corner taken out, either way round.
        let mut l = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(3.0, 0.0),
            Vec2::new(3.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 3.0),
            Vec2::new(0.0, 3.0),
        ];
        for _ in 0..2 {
            let cut = triangles_of(&l);
            assert_eq!(cut.len(), 4);
            assert!((cut.iter().map(area).sum::<f32>() - 5.0).abs() < 1e-3);
            l.reverse();
        }
        assert_eq!(triangles_of(&l[..3]).len(), 1);
    }

    /// The village the route importer is tried on (`scripts/tests`): a
    /// road that runs east along z = 0 between x = -200 and 200, houses on
    /// both sides, a side street that comes onto it from the north at
    /// x = -40, a path that ends on it from the south at x = 60, a track
    /// that crosses it at x = -250.
    pub fn village() -> Route {
        Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap()
    }

    /// The same village, but for a ridge fifteen metres high across its
    /// east end, which its single lane goes through in a tunnel of some
    /// sixty metres from x = 300 (`scripts/tests`, `build(tunnel=True)`).
    pub fn through_a_ridge() -> Route {
        Route::parse(include_str!(
            "../../../scripts/tests/village-tunnel.route.json"
        ))
        .unwrap()
    }

    /// A small made-up route: a straight road climbing east across a
    /// field and a wood, with one of everything on it.
    pub fn made_up() -> Route {
        made_up_with("")
    }

    /// The same, with something more said in the file.
    fn made_up_with(more: &str) -> Route {
        // A patchwork: no two cells alike.
        let cover: Vec<u8> = (0..MADE_UP.0 * MADE_UP.1)
            .map(|k| [0u8, 1, 1, 3, 4, 5, 2][k % 7])
            .collect();
        let detail: Vec<u8> = (0..MADE_UP.0 * MADE_UP.1)
            .map(|k| (((k % 16) << 4) | (k % 9)) as u8)
            .collect();
        made_up_on(more, &cover, &detail)
    }

    /// The cells of the made-up route's ground, east-west and north-south.
    pub const MADE_UP: (usize, usize) = (12, 8);

    /// The same again, on a ground covered as said, cell by cell.
    fn made_up_on(more: &str, cover: &[u8], detail: &[u8]) -> Route {
        made_up_ground(more, cover, detail, 10, &|i, j| (i * 12 + j * 3) as i16)
    }

    /// And again, on cells of `cell` metres whose nodes are as high as
    /// `height` says, in decimetres.
    pub fn made_up_ground(
        more: &str,
        cover: &[u8],
        detail: &[u8],
        cell: u32,
        height: &dyn Fn(usize, usize) -> i16,
    ) -> Route {
        made_up_sized(more, MADE_UP, cover, detail, cell, height)
    }

    /// And again, on a ground of `cells` (east-west, north-south).
    pub fn made_up_sized(
        more: &str,
        (nx, nz): (usize, usize),
        cover: &[u8],
        detail: &[u8],
        cell: u32,
        height: &dyn Fn(usize, usize) -> i16,
    ) -> Route {
        use base64::Engine;
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let mut heights = Vec::new();
        for j in 0..=nz {
            for i in 0..=nx {
                heights.extend_from_slice(&height(i, j).to_le_bytes());
            }
        }
        let line: Vec<String> = (0..25)
            .map(|k| format!("[{},{},{}]", 10 + k * 4, 40, (10 + k * 4) as f32 * 0.12))
            .collect();
        // Its ways, unless `more` says others.
        let roads = if more.contains(r#""roads":"#) {
            ""
        } else {
            r#""roads":[{"kind":2,"width":3,"points":[[5,70],[60,75],[115,60]]},
                        {"kind":0,"width":5,"points":[[60,5],[60,30]],"heights":[9,10]},
                        {"kind":4,"width":2,"points":[[0,20],[40,25]]}],"#
        };
        let json = format!(
            r#"{{"format":1,"name":"Essai",{more}"closed":false,"length":96,"climb":11,"base":50,
               "line":[{}],
               "grid":{{"x0":0,"z0":0,"cell":{cell},"nx":{nx},"nz":{nz},"heights":"{}","cover":"{}","detail":"{}"}},
               "buildings":[[0,6,[[20,10],[30,10],[30,17],[20,17]]],
                            [2,18,[[50,55],[70,55],[70,65],[50,65]]],
                            [1,5,[[80,10],[100,10],[100,14],[86,14],[86,30],[80,30]]]],
               "trees":[[15,60,12,0],[25,62,14,1],[35,64,4,2],[45,66,4,3],[110,70,18,0]],
               {roads}
               "landmarks":[{{"kind":"pylon","x":100,"z":60,"height":27}},{{"kind":"water_tower","x":10,"z":10,"height":30}},
                            {{"kind":"steeple","x":48,"z":60,"height":22}},{{"kind":"cross","x":70,"z":36,"height":3}},
                            {{"kind":"chimney","x":90,"z":40,"height":12}},{{"kind":"antenna","x":5,"z":5,"height":20}}],
               "wires":[[[100,60],[20,70]]],
               "signs":[{{"at":40,"name":"Le Bourg"}}]}}"#,
            line.join(","),
            encode(&heights),
            encode(cover),
            encode(detail),
        );
        Route::parse(&json).unwrap()
    }

    #[test]
    fn a_route_is_named_by_its_file_or_by_its_name() {
        let route = |path: &str, name: &str| Found {
            path: PathBuf::from(path),
            name: name.to_string(),
            length_m: 1000.0,
            climb_m: 10.0,
            country: None,
            unpaved: None,
            author: None,
        };
        let found = [
            route("/routes/tour-du-lac.route.json", "Tour du lac"),
            route("/routes/col.json", "Le col"),
        ];
        for asked in [
            "tour-du-lac",
            "tour-du-lac.route",
            "Tour-du-Lac.route.json",
            "tour du lac",
        ] {
            assert_eq!(named(Path::new(asked), &found), found[0].path, "{asked}");
        }
        assert_eq!(named(Path::new("col"), &found), found[1].path);
        assert_eq!(named(Path::new("le col"), &found), found[1].path);
        assert_eq!(
            named(Path::new("elsewhere.json"), &found),
            PathBuf::from("elsewhere.json")
        );
    }

    #[test]
    fn the_distance_to_the_road_is_exact_close_to_it() {
        // The made-up road runs east along z = 40, from x = 10 to x = 106.
        let road = Corridor::of(&made_up());
        assert!((road.distance(Vec2::new(51.3, 43.5)) - 3.5).abs() < 1e-3);
        assert!((road.distance(Vec2::new(60.0, 31.0)) - 9.0).abs() < 1e-3);
        // Past its end, the distance to its last point.
        assert!((road.distance(Vec2::new(109.0, 44.0)) - 5.0).abs() < 1e-3);
        assert_eq!(road.distance(Vec2::new(60.0, 400.0)), f32::MAX);
        assert!(
            road.covers(Vec2::new(30.0, 43.6), 0.0) && !road.covers(Vec2::new(30.0, 43.7), 0.0)
        );
        assert!(road.covers_wall(Vec2::new(30.0, 60.0), Vec2::new(30.5, 43.0), 0.0));
        assert!(!road.covers_wall(Vec2::new(30.0, 60.0), Vec2::new(60.0, 44.0), 0.0));
    }

    #[test]
    fn a_house_is_never_drawn_on_the_road() {
        let mut route = made_up();
        // Two houses whose outlines keep off the road, but not the box
        // around them: one at an angle to the road, whose box would reach
        // across it, and one end-on, a little askew, whose box would
        // stand on the shoulder.
        route.buildings = vec![
            Building(
                Building::HOUSE,
                6.0,
                vec![[30.0, 44.2], [40.0, 44.2], [62.0, 60.0], [52.0, 60.0]],
                Style::default(),
            ),
            Building(
                Building::HOUSE,
                6.0,
                vec![[70.0, 43.9], [76.0, 43.9], [76.8, 56.0], [70.8, 56.0]],
                Style::default(),
            ),
        ];
        let houses = buildings(&route);
        assert!(houses.triangle_count() > 30, "{}", houses.triangle_count());
        let closest = houses
            .corners()
            .map(|p| (p.z - 40.0).abs())
            .fold(f32::MAX, f32::min);
        assert!(closest >= ROAD_HALF_WIDTH + SHOULDER_M, "{closest}");
        // Their roofs rise above their walls all the same.
        let top = houses.corners().map(|p| p.y).fold(f32::MIN, f32::max);
        let ground = route.grid.height(35.0, 44.2);
        assert!(top > ground + 6.5, "{top} over {ground}");
        // Further from the road, a square house is a box under two
        // slopes: four walls, two slopes and two gables.
        route.buildings = vec![Building(
            Building::BARN,
            5.0,
            vec![[40.0, 60.0], [52.0, 60.0], [52.0, 68.0], [40.0, 68.0]],
            Style::default(),
        )];
        route.line.iter_mut().for_each(|p| p[1] -= 400.0);
        assert_eq!(buildings(&route).triangle_count(), 4 * 2 + 2 * 2 + 2);
    }

    #[test]
    fn a_road_near_the_route_is_built_as_the_routes_own() {
        // A road of two lanes, 35 m from the route: its edge lines, and
        // its shoulders beyond its asphalt.
        let road = |more: &str| {
            let route = made_up_with(&format!(
                r#""roads":[{{"kind":0,"width":6,"points":[[10,75],[110,75]],"lanes":2{more}}}],"#
            ));
            ways(&route)
        };
        let paint = rgb(0xe8e2d2);
        let lines = |drawn: &FlatMesh| {
            drawn
                .faces()
                .filter(|(corners, color)| {
                    same(*color, paint) && corners.iter().all(|c| (c.z - 75.0).abs() > 2.5)
                })
                .count()
        };
        // Corners as far out as its shoulders' edges (and its banks' feet,
        // further, where it stands above the ground).
        let shouldered = |drawn: &FlatMesh| {
            drawn
                .faces()
                .flat_map(|(corners, _)| corners)
                .filter(|c| ((c.z - 75.0).abs() - (3.0 + WAY_SHOULDER_M)).abs() < 0.05)
                .count()
        };
        let lined = road("");
        assert!(lines(&lined) > 20, "{}", lines(&lined));
        assert!(shouldered(&lined) > 20);
        // A street: no lines along its edges, its gutters, its kerbs and
        // its pavements beyond them.
        let street = road(r#","street":true"#);
        assert_eq!(lines(&street), 0);
        let gutter = brighten(rgb(ASPHALT), 0.84);
        assert!(street.faces().any(|(_, color)| same(color, gutter)));
        let pavements = street
            .faces()
            .filter(|(corners, color)| {
                same(*color, rgb(PAVEMENT))
                    && corners
                        .iter()
                        .all(|c| ((c.z - 75.0).abs() - 3.0).abs() <= WAY_PAVEMENT_M + 0.05)
            })
            .count();
        assert!(pavements > 20, "{pavements}");
        // A street for people on foot: one surface, no kerb.
        let foot = road(r#","street":true,"foot":true"#);
        assert!(!foot.faces().any(|(_, color)| same(color, rgb(PAVEMENT))));
        // A car park's aisle: its asphalt, no line on it, and its bank, where
        // it stands above the car park, paved as the car park is.
        let aisle = road(r#","parking":true"#);
        assert!(!aisle.faces().any(|(_, color)| same(color, paint)));
        assert!(aisle.faces().any(|(_, color)| same(color, rgb(ASPHALT))));
        let route = made_up_with(
            r#""roads":[{"kind":0,"width":6,"points":[[10,75],[110,75]],"lanes":2,"parking":true}],"#,
        );
        assert_eq!(
            way_bank(&route.ways[0], route.climate),
            way_color(&route.ways[0])
        );
    }

    #[test]
    fn a_river_wide_enough_to_be_water_is_not_drawn_over_it() {
        let (nx, nz) = MADE_UP;
        let streams = |cover: u8| {
            let mut route = made_up_on("", &vec![cover; nx * nz], &vec![0u8; nx * nz]);
            route.ways.retain(|way| way.kind == Way::STREAM);
            ways(&route).triangle_count()
        };
        // Over grass its line is drawn; over water (4) it is the water.
        assert!(streams(0) > 10);
        assert_eq!(streams(4), 0);
    }

    #[test]
    fn a_stream_stops_at_the_road() {
        let mut route = made_up();
        let streams = |route: &Route| {
            let mut only = route.clone();
            only.ways.retain(|way| way.kind == Way::STREAM);
            ways(&only)
        };
        // The made-up stream comes from the north-west and ends at
        // (40, 25): far from the road, all of it is drawn.
        let whole = streams(&route).triangle_count();
        assert!(whole > 10);
        // Carried across the road, it is cut where the road is.
        for way in &mut route.ways {
            if way.kind == Way::STREAM {
                way.points = vec![[40.0, 20.0], [40.0, 60.0]];
            }
        }
        let cut = streams(&route);
        assert!(cut.triangle_count() > 10);
        let closest = cut
            .corners()
            .filter(|p| (p.x - 40.0).abs() < 0.1)
            .map(|p| (p.z - 40.0).abs())
            .fold(f32::MAX, f32::min);
        assert!(closest >= ROAD_HALF_WIDTH + SHOULDER_M, "{closest}");
    }

    /// The point of a route's line nearest to where `x` is along a road
    /// that runs east.
    fn at_x(route: &Route, x: f32) -> usize {
        (0..route.line.len())
            .min_by(|a, b| {
                (route.line[*a][0] - x)
                    .abs()
                    .total_cmp(&(route.line[*b][0] - x).abs())
            })
            .unwrap()
    }

    /// How high the village's road is where `x` is along it: it climbs,
    /// from one point of its line to the next.
    pub fn road_y(route: &Route, x: f32) -> f32 {
        let k = at_x(route, x);
        let other = if route.line[k][0] <= x { k + 1 } else { k - 1 }.min(route.line.len() - 1);
        let (a, b) = (route.line[k], route.line[other]);
        let t = if a[0] == b[0] {
            0.0
        } else {
            (x - a[0]) / (b[0] - a[0])
        };
        a[2] + (b[2] - a[2]) * t
    }

    fn same(a: [f32; 4], b: [f32; 4]) -> bool {
        (0..3).all(|c| (a[c] - b[c]).abs() < 1e-4)
    }

    /// Whether a way of `kind` paints a face `lifted` above the ground:
    /// its band, the line down its middle, its edges.
    fn painted_at(kind: u8, lifted: f32) -> bool {
        let fringe = fringe_of(kind).1;
        [lift_of(kind), lift_of(kind) + 0.012]
            .iter()
            .any(|l| (lifted - l).abs() < 1e-3)
            || (fringe - 1e-3..=fringe + FRINGES_APART_M + 1e-3).contains(&lifted)
    }

    /// The corners of the faces painted on the ground (`drape`) as a way
    /// of `kind` is: its band, the line down its middle and its edges, by
    /// how high above the ground every corner of each lies.
    fn painted_corners(route: &Route, m: &FlatMesh, kind: u8) -> Vec<Vec3> {
        let above = |p: Vec3| p.y - route.grid.height(p.x, p.z);
        m.faces()
            .filter(|(corners, _)| {
                let lifted = above(corners[0]);
                painted_at(kind, lifted)
                    && corners.iter().all(|c| (above(*c) - lifted).abs() < 1e-3)
            })
            .flat_map(|(corners, _)| corners)
            .collect()
    }

    /// The same, of its band alone.
    fn band_corners(route: &Route, m: &FlatMesh, kind: u8) -> Vec<Vec3> {
        let above = |p: Vec3| p.y - route.grid.height(p.x, p.z);
        m.faces()
            .filter(|(corners, _)| {
                corners
                    .iter()
                    .all(|c| (above(*c) - lift_of(kind)).abs() < 1e-3)
            })
            .flat_map(|(corners, _)| corners)
            .collect()
    }

    #[test]
    fn the_pavement_and_the_kerb_stop_at_a_mouth() {
        // Where the side street comes in, on the north side of the
        // village's street: no kerb nor pavement across it (they go round
        // into its edges, `the_kerbs_go_round_into_a_street_that_comes_in`),
        // and dashes where it meets the carriageway. The south side has its
        // kerb and its pavement, and no paint: a street has no edge lines.
        let route = village();
        let street = route
            .mouths
            .iter()
            .find(|mouth| (mouth.at[0] + 40.0).abs() < 1.0)
            .expect("the side street's mouth");
        assert_eq!(
            (street.side, route.ways[street.way].kind),
            (-1.0, Way::ROAD)
        );
        assert!(route.street_at(street.index));
        let (west, east) = (
            route.line[street.points.0][0],
            route.line[street.points.1][0],
        );
        assert!(
            west < -43.0 && east > -37.0 && east - west < 16.0,
            "{west} {east}"
        );
        let drawn = road(&route);
        // The faces of a colour that lie wholly within the stretch, north
        // or south of the road's middle and off its middle.
        let within = |color: u32, north: bool| {
            drawn
                .faces()
                .filter(|(corners, face)| {
                    same(*face, rgb(color))
                        && corners.iter().all(|p| {
                            p.x > west - 0.01
                                && p.x < east + 0.01
                                && p.z.abs() > 1.0
                                && (p.z < 0.0) == north
                        })
                })
                .count()
        };
        let half = route.ways[street.way].width / 2.0;
        let across = |color: u32| {
            drawn
                .faces()
                .filter(|(corners, face)| {
                    let middle = corners.iter().copied().sum::<Vec3>() / 3.0;
                    same(*face, rgb(color))
                        && (middle.x + 40.0).abs() < half - 0.1
                        && middle.z < -1.0
                        && middle.z > -8.0
                })
                .count()
        };
        for color in [KERB, PAVEMENT] {
            assert_eq!(across(color), 0);
            assert!(within(color, false) >= 4);
        }
        assert_eq!(within(VERGE, true) + within(VERGE, false), 0);
        assert!(within(0xe8e2d2, true) >= 4);
        assert_eq!(within(0xe8e2d2, false), 0);
    }

    /// A street the route rides twice, east then back west: it comes
    /// onto it from the north-west at x = 40, leaves it north-east at
    /// x = 120, goes round a block and comes back onto it from the
    /// south-east, rides it back and leaves it south-west. Both forks have
    /// an island between their arms. With these ways too.
    fn ridden_twice(roads: &str) -> Route {
        use base64::Engine;
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let corners: [(f32, f32); 12] = [
            (10.0, 20.0),
            (40.0, 60.0),
            (120.0, 60.0),
            (150.0, 20.0),
            (182.0, 20.0),
            (190.0, 28.0),
            (190.0, 92.0),
            (182.0, 100.0),
            (150.0, 100.0),
            (120.0, 60.0),
            (40.0, 60.0),
            (10.0, 100.0),
        ];
        let mut line = Vec::new();
        let mut left = 0.0;
        for pair in corners.windows(2) {
            let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
            let length = a.distance(b);
            let mut d = left;
            while d < length {
                let p = a.lerp(b, d / length);
                line.push(format!("[{},{},5]", p.x, p.y));
                d += 4.0;
            }
            left = d - length;
        }
        let length = 4.0 * (line.len() - 1) as f32;
        let (nx, nz) = (20usize, 12usize);
        let heights: Vec<u8> = (0..(nx + 1) * (nz + 1))
            .flat_map(|_| 50i16.to_le_bytes())
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Deux fois","closed":false,"length":{length},"climb":0,"base":5,
               "line":[{}],
               "grid":{{"x0":0,"z0":0,"cell":10,"nx":{nx},"nz":{nz},"heights":"{}","cover":"{}","detail":"{}"}},
               "buildings":[],"trees":[],"roads":[{roads}],"landmarks":[],"wires":[],"signs":[],
               "profiles":[[0,2]]}}"#,
            line.join(","),
            encode(&heights),
            encode(&vec![0u8; nx * nz]),
            encode(&vec![0u8; nx * nz]),
        );
        Route::parse(&json).unwrap()
    }

    /// The faces of the route's road and its mouths of these colours
    /// whose middle lies on the carriageway of a stretch of it (what lies
    /// beside one stretch is never on its own), or within `reach` of the
    /// middle of a way, beside the road.
    fn beside_on_a_road(route: &Route, colors: &[u32], way: Option<(usize, f32)>) -> Vec<Vec3> {
        let mut drawn = road(route);
        drawn.append(ways(route));
        drawn
            .faces()
            .filter(|(_, face)| colors.iter().any(|color| same(*face, rgb(*color))))
            .map(|(corners, _)| (corners[0] + corners[1] + corners[2]) / 3.0)
            .filter(|middle| {
                let p = Vec2::new(middle.x, middle.z);
                let line = |k: usize| Vec2::new(route.line[k][0], route.line[k][1]);
                let on_the_road = (0..route.line.len() - 1)
                    .any(|j| to_segment(p, line(j), line(j + 1)) < route.half_width_at(j) - 0.3);
                let on_the_way = way.is_some_and(|(n, reach)| {
                    let points = &route.ways[n].points;
                    points.windows(2).any(|pair| {
                        let (a, b) = (Vec2::from(pair[0]), Vec2::from(pair[1]));
                        to_segment(p, a, b) < reach
                            && Line::of(route)
                                .off(p.x, p.y)
                                .is_some_and(|(d, k, _)| d > route.half_width_at(k))
                    })
                });
                on_the_road || on_the_way
            })
            .collect()
    }

    #[test]
    fn where_the_route_comes_by_again_nothing_beside_it_crosses_its_road() {
        // At each fork the arms' kerbs, pavements and gutters stop at the
        // other's asphalt, which goes on: none lies on the carriageway of
        // the other stretch. Where the two run together, each has its
        // pavements, on each other.
        let route = ridden_twice("");
        let crossing = beside_on_a_road(&route, &[KERB, PAVEMENT, VERGE], None);
        assert!(crossing.is_empty(), "{crossing:?}");
        let drawn = road(&route);
        let pavement_at = |x: f32, z: f32| {
            drawn.faces().any(|(corners, face)| {
                same(face, rgb(PAVEMENT))
                    && corners
                        .iter()
                        .all(|c| (c.x - x).abs() < 3.0 && (c.z - z).abs() < 4.0)
            })
        };
        let out = route.half_width_at(30) + 1.0;
        assert!(pavement_at(80.0, 60.0 - out) && pavement_at(80.0, 60.0 + out));
    }

    #[test]
    fn a_low_house_on_a_slope_is_not_half_under_the_ground() {
        // On level ground, as it always stood: its eaves its height up.
        assert_eq!(standing(50.0, 50.0, 6.0), (49.6, 0.0, 56.0));
        // A tall house on a gentle slope too.
        assert_eq!(standing(50.0, 51.0, 8.0).1, 0.0);
        // A low house on ground a metre and a half higher uphill (Les
        // Andelys, a house of 2.6 m of 1983): four fifths of it show there,
        // its floors start higher, and its downhill side shows more.
        let (ground, lift, eaves) = standing(51.0, 52.5, 2.6);
        assert!((eaves - 52.5 - 0.8 * 2.6).abs() < 1e-4, "{eaves}");
        assert!((lift - (eaves - 51.0 - 2.6)).abs() < 1e-4 && lift > 0.0);
        assert!(ground < 51.0);
    }

    #[test]
    fn a_wide_street_that_comes_in_leaves_the_far_side_whole() {
        // A street 8 m wide and a path come down from the north and end
        // together on the middle of the street the route rides, at x = 80:
        // nothing of them reaches over its far (south) side, whose kerb
        // and pavement go on unbroken.
        let route = ridden_twice(
            r#"{"kind":0,"width":8,"points":[[80,20],[80,60]]},{"kind":3,"width":1.2,"points":[[60,20],[80,60]]}"#,
        );
        let far = 60.0 + route.half_width_at(30);
        let spilt: Vec<Vec3> = ways_in(&route, Look::default())
            .faces()
            .filter(|(_, face)| same(*face, way_color(&route.ways[0])))
            .flat_map(|(c, _)| c)
            .filter(|p| p.z > far + 0.3 && (p.x - 80.0).abs() < 6.0)
            .collect();
        assert!(spilt.is_empty(), "{spilt:?}");
        let drawn = road_in(&route, Look::default());
        let pavement_at = |p: Vec2| {
            drawn.faces().any(|(c, face)| {
                same(face, rgb(PAVEMENT)) && {
                    let [a, b, c] = c.map(|q| Vec2::new(q.x, q.z));
                    let (d1, d2, d3) = (
                        (b - a).perp_dot(p - a),
                        (c - b).perp_dot(p - b),
                        (a - c).perp_dot(p - c),
                    );
                    (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0)
                }
            })
        };
        let walk = route.beside(30).walk;
        for x in [77.0, 80.0, 83.0] {
            let p = Vec2::new(x, 60.0 + (walk.0 + walk.1) / 2.0);
            assert!(pavement_at(p), "no pavement at {p}");
        }
    }

    #[test]
    fn no_street_lamp_stands_on_asphalt() {
        // Along a street the route rides twice, with a street that comes
        // in: no post stands on the carriageway of either ride of it, nor
        // on the other street, at the forks as elsewhere.
        let route = ridden_twice(r#"{"kind":0,"width":5,"points":[[80,20],[80,60]]}"#);
        let (posts, _, lights) = street_lamps(&route);
        assert!(lights.len() > 10, "{}", lights.len());
        let line = |k: usize| Vec2::new(route.line[k][0], route.line[k][1]);
        let street = &route.ways[0].points;
        for (corners, _) in posts.faces() {
            // The posts' feet: what of them is near the ground.
            if corners.iter().any(|c| c.y > 6.0) {
                continue;
            }
            let p = (corners[0] + corners[1] + corners[2]) / 3.0;
            let p = Vec2::new(p.x, p.z);
            for j in 0..route.line.len() - 1 {
                let d = to_segment(p, line(j), line(j + 1));
                assert!(d > route.half_width_at(j), "{p} on the road at {j}: {d}");
            }
            let d = to_segment(p, Vec2::from(street[0]), Vec2::from(street[1]));
            assert!(d > 2.5, "{p} on the street: {d}");
        }
    }

    #[test]
    fn a_street_off_one_the_route_rides_twice_opens_onto_both() {
        // A street comes down from the north to the middle of the one the
        // route rides twice, at x = 80: it opens onto both rides of it,
        // on the north side of each, and no kerb nor pavement of either
        // lies across it.
        let route = ridden_twice(r#"{"kind":0,"width":5,"points":[[80,20],[80,60]]}"#);
        let line = Line::of(&route);
        let n = route.line.len();
        let nearest = |ks: std::ops::Range<usize>| {
            ks.min_by(|a, b| {
                let d = |k: &usize| Vec2::new(route.line[*k][0] - 80.0, route.line[*k][1] - 60.0);
                d(a).length().total_cmp(&d(b).length())
            })
            .unwrap()
        };
        let rides = [nearest(0..n / 2), nearest(n / 2..n)];
        for k in rides {
            let north = Vec2::new(80.0, 50.0);
            let side = if line.off(north.x, north.y).is_some()
                && (north - Vec2::new(route.line[k][0], route.line[k][1]))
                    .perp_dot(heading(&route, k))
                    < 0.0
            {
                1.0
            } else {
                -1.0
            };
            assert!(route.in_mouth(k, side), "{k} {:?}", route.mouths);
        }
        let across = beside_on_a_road(&route, &[KERB, PAVEMENT], Some((0, 2.2)));
        assert!(across.is_empty(), "{across:?}");
    }

    #[test]
    fn a_house_looks_as_the_registry_says() {
        use crate::geometry::Matter;
        // Five of the village's houses are known to the land registry
        // (`scripts/tests/village.py`, LOOKS): each is drawn as it says.
        let route = village();
        let road = Corridor::of(&route);
        // Their roofs as their material has them; the colour the
        // orthophotos show is looked at last.
        let unseen = |n: usize| {
            let mut b = route.buildings[n].clone();
            b.3.roof_color = None;
            b
        };
        let draw = |n: usize| {
            let mut m = FlatMesh::new();
            let b = unseen(n);
            building(
                &mut m,
                &route.grid,
                &road,
                &b,
                n as u32 * 7,
                true,
                route.climate,
            );
            m
        };
        // Their colours, whatever they say they are made of.
        let colors = |m: &FlatMesh| -> Vec<[f32; 4]> {
            m.faces().map(|(_, [r, g, b, _])| [r, g, b, 1.0]).collect()
        };
        let any_of = |m: &FlatMesh, palette: &[u32]| {
            colors(m)
                .iter()
                .any(|c| palette.iter().any(|p| *c == rgb(*p)))
        };
        let of = |m: &FlatMesh, matter: Matter| {
            let said = crate::geometry::made_of(rgb(0), matter)[3];
            m.faces().any(|(_, c)| c[3] == said)
        };
        let stone = [0xd8ccb0, 0xd0c3a5, 0xcfc6b2, 0xe0d4b8];
        let tiles = [0xa95e41, 0x9b5239, 0x8b5a45, 0xb0694a, 0x93573f];
        let slate = [0x4f5663, 0x555c69, 0x48505c];
        let brick = [0xa6563c, 0x9a4e37, 0xb0623f, 0x8f4a35];
        let shutters = [0x7f97aa, 0x6b8c6d, 0x8c4d3c, 0xd9d2c0, 0x5d7186];
        // Stone under tiles, from 1850: shutters, and a chimney of brick.
        let old = draw(0);
        assert!(any_of(&old, &stone) && any_of(&old, &tiles) && any_of(&old, &shutters));
        assert!(any_of(&old, &brick), "no chimney");
        assert!(of(&old, Matter::Rubble) && of(&old, Matter::Tiles));
        assert!(of(&old, Matter::Brick) && !of(&old, Matter::Slate));
        // Millstone and brick under slate: its windows framed in brick.
        let millstone = draw(2);
        assert!(any_of(&millstone, &slate) && any_of(&millstone, &brick));
        assert!(of(&millstone, Matter::Rubble) && of(&millstone, Matter::Slate));
        // Concrete under a roof terrace: nothing rises above its parapet.
        let (b, ground) = (&route.buildings[4], |p: &[f32; 2]| {
            route.grid.height(p[0], p[1])
        });
        let low = b.2.iter().map(ground).fold(f32::MAX, f32::min);
        let top = draw(4).corners().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!(top <= low + b.1 + 0.36, "{top} above {low} + {}", b.1);
        // Blocks under tiles, from 1995: a roller shutter's box over each
        // window, no shutters.
        let recent = draw(6);
        assert!(any_of(&recent, &[0xe9e6df]) && !any_of(&recent, &shutters));
        // A house the registry says nothing of is as it always was: its
        // style unknown, it is drawn the same with a style of nothing.
        let mut plain = unseen(1);
        plain.3 = Style::default();
        let mut m = FlatMesh::new();
        building(&mut m, &route.grid, &road, &plain, 7, true, route.climate);
        assert_eq!(m.positions(), draw(1).positions());
        // A roof the orthophotos show is their colour, whatever it is made
        // of; walls and windows are as the registry says all the same.
        for n in [0, 2, 6] {
            let seen = route.buildings[n].3.roof_color.expect("a roof seen");
            let mut m = FlatMesh::new();
            let b = &route.buildings[n];
            building(
                &mut m,
                &route.grid,
                &road,
                b,
                n as u32 * 7,
                true,
                route.climate,
            );
            assert!(colors(&m).contains(&rgb(seen)), "house {n}");
            assert!(!any_of(&m, &tiles) && !any_of(&m, &slate), "house {n}");
        }
    }

    #[test]
    fn a_single_lane_has_no_lines_and_a_street_has_kerbs() {
        // The village's road, from west to east: two lanes six metres
        // wide in the country (before the ravine), the street, then a
        // single lane of 3.5 m.
        let route = village();
        let drawn = road(&route);
        let line = Line::of(&route);
        // What is drawn in a colour between two places along the road:
        // how many faces, and how far from the road's middle at most.
        let between = |color: u32, from: f32, to: f32| {
            let faces: Vec<_> = drawn
                .faces()
                .filter(|(corners, face)| {
                    same(*face, rgb(color)) && corners.iter().all(|p| p.x > from && p.x < to)
                })
                .collect();
            let widest = faces
                .iter()
                .flat_map(|(corners, _)| {
                    corners
                        .iter()
                        .map(|p| line.off(p.x, p.z).map_or(f32::MAX, |(d, ..)| d))
                })
                .fold(0.0f32, f32::max);
            (faces.len(), widest)
        };
        let paint = 0xe8e2d2;
        // Two lanes: edge lines and dashes in the middle, shoulders, no
        // kerb. No wider than the country was cleared for.
        let country = (-300.0, -260.0);
        assert!(between(paint, country.0, country.1).0 >= 2 * 2 * 9 + 2 * 3);
        assert!(
            (between(VERGE, country.0, country.1).1 - (ROAD_HALF_WIDTH + SHOULDER_M)).abs() < 0.02
        );
        assert_eq!(between(KERB, country.0, country.1).0, 0);
        // The street, away from the side street's mouth: kerbs, pavements
        // up to where the walls may stand, raised; no paint, no gravel.
        let village_street = (0.0, 80.0);
        assert!(between(KERB, village_street.0, village_street.1).0 >= 2 * 2 * 18);
        let (pavements, widest) = between(PAVEMENT, village_street.0, village_street.1);
        assert!(
            pavements >= 2 * 2 * 18 && (widest - rustine_world::WALLS_M).abs() < 0.02,
            "{widest}"
        );
        assert_eq!(between(paint, village_street.0, village_street.1).0, 0);
        assert_eq!(between(VERGE, village_street.0, village_street.1).0, 0);
        let highest = drawn
            .faces()
            .filter(|(corners, _)| corners.iter().all(|p| (p.x - 40.0).abs() < 6.0))
            .flat_map(|(corners, _)| corners.into_iter().map(|p| p.y - road_y(&route, p.x)))
            .fold(f32::MIN, f32::max);
        assert!((highest - PAVEMENT_UP_M).abs() < 0.01, "{highest}");
        // The single lane: no paint at all, and 3.5 m of asphalt.
        let lane = (125.0, 170.0);
        assert_eq!(between(paint, lane.0, lane.1).0, 0);
        assert_eq!(between(KERB, lane.0, lane.1).0, 0);
        let half = route.half_width_at(at_x(&route, 150.0));
        assert!((half - 1.75).abs() < 1e-3, "{half}");
    }

    #[test]
    fn what_a_road_is_made_of_shines_when_wet_and_nothing_else_does() {
        use crate::geometry::shine_of;
        let shines =
            |m: &FlatMesh| -> Vec<f32> { m.colors().iter().map(|c| shine_of(*c)).collect() };
        let most = |m: &FlatMesh| shines(m).into_iter().fold(0.0, f32::max);
        let has = |m: &FlatMesh, shine: f32| shines(m).iter().any(|s| (s - shine).abs() < 1e-6);
        // Asphalt, a mirror in its puddles, and its paint less: nothing
        // shines more than asphalt.
        let paved = road(&made_up());
        assert_eq!(most(&paved), ASPHALT_SHINES);
        assert!(has(&paved, ASPHALT_SHINES) && has(&paved, PAINT_SHINES));
        // Its shoulders of gravel not at all.
        assert!(has(&paved, 0.0));
        // A road of stones hardly: it darkens.
        let stony = road(&made_up_with(r#""surfaces":[[0,1]],"#));
        assert_eq!(most(&stony), STONES_SHINES);
        // A track that comes down to it, as its earth does.
        let track = made_up_with(
            r#""surfaces":[[0,1]],"roads":[{"kind":2,"width":3,"points":[[50,5],[50,40]]}],"#,
        );
        assert!(has(&ways(&track), EARTH_SHINES));
        // The ground, the water and what grows not at all.
        let route = made_up();
        let (ground, water) = terrain_parts(&route, true, Look::default());
        assert_eq!((most(&ground), most(&water)), (0.0, 0.0));
        // Houses keep there what they are made of, which the shader
        // never lets shine.
        assert!(most(&houses(&route).0) <= 7.5 * crate::geometry::MATTER_STEP);
    }

    #[test]
    fn a_file_that_says_nothing_of_its_road_is_drawn_as_before() {
        // Two lanes of 5.5 m with their lines and their shoulders, all
        // along: every route made before a file could say otherwise.
        let route = made_up();
        let drawn = road(&route);
        assert_eq!(drawn.triangle_count(), ROAD_AS_BEFORE);
        let widest = drawn
            .corners()
            .map(|p| (p.z - 40.0).abs())
            .fold(0.0f32, f32::max);
        assert!((widest - (ROAD_HALF_WIDTH + SHOULDER_M)).abs() < 1e-3);
        for color in [KERB, PAVEMENT] {
            assert_eq!(
                drawn
                    .faces()
                    .filter(|(_, face)| same(*face, rgb(color)))
                    .count(),
                0
            );
        }
    }

    /// The triangles of the made-up road: 24 stretches of two shoulders,
    /// asphalt and two edge lines (two triangles each), and a dash in
    /// the middle of every third.
    const ROAD_AS_BEFORE: usize = 24 * 5 * 2 + 8 * 2;

    #[test]
    fn the_seasons_colour_the_ground_and_the_trees() {
        let summer = Look::default();
        let look = |season| Look {
            season,
            snow: false,
        };
        for cover in [Cover::Crop, Cover::Meadow, Cover::Forest, Cover::Water] {
            for climate in [Climate::Temperate, Climate::Mediterranean] {
                // Summer is the ground as it always was.
                assert_eq!(
                    ground_color_in(cover, 0, 8, 3, 4, climate, summer),
                    ground_color(cover, 0, 8, 3, 4, climate)
                );
            }
        }
        let at = |cover, climate, look| ground_color_in(cover, 0, 8, 3, 4, climate, look);
        // Stubble in autumn where wheat stood green.
        assert_ne!(
            at(Cover::Crop, Climate::Temperate, look(Season::Autumn)),
            at(Cover::Crop, Climate::Temperate, summer)
        );
        // The south greener in spring than in summer.
        let green = |c: [f32; 4]| c[1] - (c[0] + c[2]) / 2.0;
        assert!(
            green(at(
                Cover::Meadow,
                Climate::Mediterranean,
                look(Season::Spring)
            )) > green(at(Cover::Meadow, Climate::Mediterranean, summer))
        );
        // Snow is white, but not on the water.
        let snow = Look {
            season: Season::Winter,
            snow: true,
        };
        assert!(
            at(Cover::Meadow, Climate::Temperate, snow)
                .iter()
                .take(3)
                .all(|v| *v > 0.75)
        );
        assert_eq!(
            at(Cover::Water, Climate::Temperate, snow),
            at(Cover::Water, Climate::Temperate, summer)
        );
        // The trees whose species is not said: summer's leaves as before,
        // autumn's of their own.
        let mut route = village();
        route.species.clear();
        assert_eq!(
            trees_in(&route, summer).triangle_count(),
            trees(&route).triangle_count()
        );
        let autumn = trees_in(&route, look(Season::Autumn));
        let (fallen, _, _) = leaves_of(Season::Autumn);
        assert!(
            autumn
                .faces()
                .any(|(_, color)| fallen.iter().any(|leaf| same(color, rgb(*leaf))))
        );
    }

    #[test]
    fn a_pylon_of_the_data_keeps_its_legs_off_the_road() {
        // The made-up road runs along x at z = 40: a pylon the data put six
        // metres from its middle has a leg on its shoulder, and is moved
        // back; one twenty metres off stays where it is.
        let route = made_up();
        let line = Line::of(&route);
        let near = pylon_spot(&route, &line, 50.0, 46.0, 1.0);
        assert!((near.x - 50.0).abs() < 1e-3 && near.y > 46.0, "{near}");
        let (d, k, _) = line.off(near.x, near.y).unwrap();
        let edge = route.half_width_at(k) + route.shoulder_at(k);
        assert!(d - PYLON_LEGS_M * std::f32::consts::SQRT_2 > edge, "{d}");
        assert_eq!(
            pylon_spot(&route, &line, 50.0, 60.0, 1.0),
            Vec2::new(50.0, 60.0)
        );
    }

    #[test]
    fn a_path_stops_at_a_road_it_crosses_and_at_the_edge_of_the_route() {
        let mut route = made_up();
        let way = |kind: u8, width: f32, points: Vec<[f32; 2]>| Way {
            kind,
            width,
            points,
            heights: None,
            lanes: None,
            oneway: 0,
            street: false,
            foot: false,
            surface: None,
            speed: None,
            parking: false,
        };
        // A road along z = 62, a path across it; a track that comes onto
        // the route's road (along x, at z = 40) at a slant.
        route.ways = vec![
            way(Way::ROAD, 5.0, vec![[0.0, 62.0], [120.0, 62.0]]),
            way(Way::PATH, 1.2, vec![[60.0, 50.0], [60.0, 75.0]]),
            way(Way::TRACK, 3.0, vec![[20.0, 15.0], [45.0, 40.0]]),
        ];
        let m = ways(&route);
        // Nothing of the path on the road, its edges fading into the
        // ground included.
        let path = painted_corners(&route, &m, Way::PATH);
        assert!(path.iter().any(|p| p.z < 59.0) && path.iter().any(|p| p.z > 65.0));
        for p in &path {
            assert!((p.z - 62.0).abs() >= 2.7, "the path on the road at {p}");
        }
        // Nothing of the track on the route's road or its shoulder: it
        // stops square to their edge.
        let line = Line::of(&route);
        let track = painted_corners(&route, &m, Way::TRACK);
        assert!(!track.is_empty());
        for p in &track {
            let (d, k, _) = line.off(p.x, p.z).unwrap();
            let edge = route.half_width_at(k) + route.shoulder_at(k);
            assert!(
                d >= edge - 0.05,
                "the track {d} m from the road's middle at {p}"
            );
        }
        // And its band reaches that edge on both its sides.
        let nearest = band_corners(&route, &m, Way::TRACK)
            .iter()
            .map(|p| line.off(p.x, p.z).unwrap().0)
            .fold(f32::MAX, f32::min);
        assert!(nearest < route.half_width_at(6) + route.shoulder_at(6) + 0.3);
    }

    #[test]
    fn a_power_line_hangs_from_pylons_and_ends_with_the_world() {
        let mut route = made_up();
        // The data's pylon at one end, none at the other, and the line on
        // for kilometres beyond the world.
        route.wires = vec![vec![
            [100.0, 60.0],
            [20.0, 55.0],
            [-500.0, 900.0],
            [-900.0, 1500.0],
        ]];
        // A point of the line on the rider's road: no pylon there.
        let mut over = route.clone();
        over.wires = vec![vec![[100.0, 60.0], [60.0, 41.0], [20.0, 55.0]]];
        let towers = &power_lines(&over, &|x, z| Vec3::new(x, over.grid.height(x, z), z))[0];
        assert_eq!(towers.len(), 2, "no pylon on the road");
        let lines = power_lines(&route, &|x, z| Vec3::new(x, route.grid.height(x, z), z));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].len(), 2, "cut where it leaves the world");
        assert!(lines[0][0].mark.is_some() && lines[0][1].mark.is_none());
        // The arms are across the line: square to it.
        let along = Vec3::new(-80.0, 0.0, -5.0).normalize();
        for tower in &lines[0] {
            assert!(tower.across.dot(along).abs() < 1e-3);
        }
        let drawn = landmarks(&route);
        let wire = rgb(0x4a4d52);
        let mut wires = 0;
        for (corners, color) in drawn.faces() {
            if !same(color, wire) {
                continue;
            }
            wires += 1;
            for c in corners {
                assert!(
                    (-10.0..130.0).contains(&c.x) && (-10.0..90.0).contains(&c.z),
                    "{c}"
                );
            }
        }
        assert!(wires > 0);
        // A wire sags, and keeps clear of the ground.
        let (from, to) = (Vec3::new(0.0, 20.0, 0.0), Vec3::new(300.0, 20.0, 0.0));
        let hung = hanging(from, to, &|_, _| 0.0);
        let low = hung.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert!((WIRE_CLEARS_M - 1e-3..15.0).contains(&low), "{low}");
        let hilly = hanging(from, to, &|_, _| 11.0);
        assert!(hilly.iter().all(|p| p.y >= 11.0 + WIRE_CLEARS_M - 1e-3));
    }

    #[test]
    fn the_pieces_of_one_street_meet_at_one_height() {
        // Level ground to the west, rising at 30 % to the east: a street in
        // two pieces end to end at x = 60 (the second given backwards),
        // and another road from (5, 20) to (115, 20) in one.
        let (nx, nz) = MADE_UP;
        let grass = vec![0u8; nx * nz];
        let rising = |i: usize, _: usize| (i.saturating_sub(6) * 30) as i16;
        let route = made_up_ground(
            r#""roads":[{"kind":0,"width":4,"points":[[5,70],[35,70],[60,70]]},
                        {"kind":0,"width":4,"points":[[115,70],[90,70],[60,70]]},
                        {"kind":0,"width":4,"points":[[5,20],[115,20]]}],"#,
            &grass,
            &grass,
            10,
            &rising,
        );
        // The same street from either piece, the other way round.
        assert_eq!(chain_of(&route, 0), vec![(0, false), (1, true)]);
        assert_eq!(chain_of(&route, 1), vec![(1, false), (0, true)]);
        assert_eq!(chain_of(&route, 2), vec![(2, false)]);
        let (west, east) = (
            way_line(&route, &route.ways[0]),
            way_line(&route, &route.ways[1]),
        );
        let (joint_west, joint_east) = (*west.last().unwrap(), *east.last().unwrap());
        assert!(
            joint_west.distance(joint_east) < 0.01,
            "{joint_west} {joint_east}"
        );
        // And it climbs as the one road in one piece does, there.
        let whole = way_line(&route, &route.ways[2]);
        let at_60 = whole.iter().find(|p| (p.x - 60.0).abs() < 0.5).unwrap();
        assert!(
            (at_60.y - joint_west.y).abs() < 0.05,
            "{at_60} {joint_west}"
        );
    }

    #[test]
    fn a_street_comes_up_onto_the_deck_it_ends_at() {
        // Level ground, a street from the west to x = 60 and there
        // another road's bridge, its deck three metres up at its end: the
        // street rises to it over its last metres, and is on the ground
        // further back.
        let (nx, nz) = MADE_UP;
        let grass = vec![0u8; nx * nz];
        let level = |_: usize, _: usize| 0i16;
        let route = made_up_ground(
            r#""roads":[{"kind":0,"width":4,"points":[[5,70],[35,70],[60,70]]},
                        {"kind":0,"width":4,"points":[[60,70],[80,70],[100,70]],"heights":[3,4,3]}],"#,
            &grass,
            &grass,
            10,
            &level,
        );
        assert_eq!(route.ways[1].heights.as_deref(), Some(&[3.0, 4.0, 3.0][..]));
        let street = way_line(&route, &route.ways[0]);
        let (end, ground) = (*street.last().unwrap(), route.grid.height(60.0, 70.0));
        assert!((end.y - (ground + 3.0)).abs() < 0.05, "{end}");
        let back = street.iter().find(|p| (p.x - 25.0).abs() < 0.5).unwrap();
        assert!(
            (back.y - route.grid.height(back.x, back.z)).abs() < 0.3,
            "{back}"
        );
        // Up all the way, never down.
        assert!(street.windows(2).all(|w| w[1].y >= w[0].y - 0.01));
    }

    #[test]
    fn a_street_from_higher_ground_comes_down_to_the_road_smoothly() {
        // Ground flat at 0 south of z = 25 and 2 m high from there on (a
        // terrace), finely; the road along z = 15, at 0.5; a street from
        // it north along x = 40, up onto the terrace.
        use base64::Engine;
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let heights: Vec<u8> = (0..81).flat_map(|_| 0i16.to_le_bytes()).collect();
        let (mut cells, mut offsets) = (Vec::new(), Vec::new());
        for cell in 0..64u32 {
            cells.extend(cell.to_le_bytes());
            for b in 0..5 {
                let z = (cell / 8) as f32 * 10.0 + b as f32 * 2.5;
                let up: i16 = if z >= 25.0 { 200 } else { 0 };
                for _a in 0..5 {
                    offsets.extend(up.to_le_bytes());
                }
            }
        }
        let line: Vec<String> = (0..=40)
            .map(|k| format!("[{},15,0.5]", k as f32 * 2.0))
            .collect();
        let json = format!(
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
        );
        let route = Route::parse(&json).unwrap();
        let g = &route.grid;
        let street = way_line(&route, &route.ways[0]);
        let start = route.mouths[0].at[1];
        let ramp: Vec<Vec3> = street
            .iter()
            .copied()
            .filter(|p| p.z >= start && p.z <= start + 40.0)
            .collect();
        // Up from the road to the terrace, a little at a time, never down;
        // and the ground never through its asphalt (lifted over its line),
        // between its points either.
        let lift = lift_of(Way::ROAD) / 2.0;
        assert!((ramp[0].y - 0.5).abs() < 0.05, "{}", ramp[0]);
        assert!(ramp.last().unwrap().y > 1.9, "{}", ramp.last().unwrap());
        for pair in ramp.windows(2) {
            let rise = pair[1].y - pair[0].y;
            let run = pair[0].distance(pair[1]);
            assert!(
                (-0.01..=0.12 * run).contains(&rise),
                "{} to {}",
                pair[0],
                pair[1]
            );
            for t in 0..=10 {
                let p = pair[0].lerp(pair[1], t as f32 / 10.0);
                let ground = g.height(p.x, p.z);
                assert!(ground <= p.y + lift, "the ground at {ground} over {p}");
            }
        }
        // On the ground where it comes down to the road in a cutting.
        let mid = ramp.iter().find(|p| (p.z - 30.0).abs() < 2.6).unwrap();
        assert!(mid.y - g.height(mid.x, mid.z) < 0.3, "{mid}");
    }

    #[test]
    fn a_bank_at_the_edge_of_a_side_road_makes_no_bumps() {
        // Level ground, but for mounds now and then just north of a road
        // along z = 70: its edge brushes them, and its profile goes over
        // them without dipping between.
        let (nx, nz) = MADE_UP;
        let grass = vec![0u8; nx * nz];
        let mounds = |i: usize, j: usize| if j == 8 && i.is_multiple_of(2) { 40 } else { 0 };
        let route = made_up_ground(
            r#""roads":[{"kind":0,"width":6,"points":[[5,70],[115,70]]}],"#,
            &grass,
            &grass,
            10,
            &mounds,
        );
        let line = way_line(&route, &route.ways[0]);
        let ys: Vec<f32> = line.iter().map(|p| p.y).collect();
        for k in 1..ys.len() - 1 {
            let before = ys[k.saturating_sub(4)..k]
                .iter()
                .copied()
                .fold(f32::MIN, f32::max);
            let after = ys[k + 1..(k + 5).min(ys.len())]
                .iter()
                .copied()
                .fold(f32::MIN, f32::max);
            assert!(
                ys[k] > before.min(after) - 0.05,
                "a dip at {}: {ys:?}",
                line[k]
            );
        }
    }

    #[test]
    fn a_side_road_is_level_across_even_along_and_never_under_the_ground() {
        // Bumpy ground: up to a metre and a half from one node of ten
        // metres to the next, and a road across it.
        let (nx, nz) = MADE_UP;
        let grass = vec![0u8; nx * nz];
        let bumpy = |i: usize, j: usize| ((i * 7 + j * 3) % 5 * 4) as i16;
        let route = made_up_ground(
            r#""roads":[{"kind":0,"width":4,"points":[[5,70],[60,75],[115,60]]}],"#,
            &grass,
            &grass,
            10,
            &bumpy,
        );
        let road = &route.ways[0];
        let line = way_line(&route, road);
        assert!(line.len() > 20);
        let half = road.width / 2.0;
        for pair in line.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let along = Vec2::new(b.x - a.x, b.z - a.z);
            // No step from one point to the next: a road, not stairs.
            assert!((b.y - a.y).abs() / along.length() < 0.25, "{a} to {b}");
            // Nowhere across it, nor halfway, is the ground above it.
            let across = along.perp().normalize() * half;
            for t in [0.0, 0.5] {
                let middle = Vec2::new(a.x, a.z).lerp(Vec2::new(b.x, b.z), t);
                let y = a.y + (b.y - a.y) * t;
                for side in [-1.0, 0.0, 1.0] {
                    let p = middle + across * side;
                    assert!(
                        route.grid.height(p.x, p.y) <= y + 1e-3,
                        "under ground at {p}"
                    );
                }
            }
        }
        // The band is drawn level across, at those heights, with banks
        // where it stands above the ground, grown over as the ground at
        // their foot is.
        let drawn = ways(&route);
        let asphalt = rgb(ASPHALT);
        // In pieces of slightly different shades, near the route.
        let shade_of = |color: [f32; 4]| (0..3).all(|i| (color[i] / asphalt[i] - 1.0).abs() < 0.04);
        let mut level = 0;
        for (corners, color) in drawn.faces() {
            if shade_of(color) {
                level += 1;
                assert!(
                    corners
                        .iter()
                        .all(|c| route.grid.height(c.x, c.z) <= c.y + 1e-3)
                );
            }
        }
        assert!(level > 0);
        let ground = ground_at(&route, Look::default(), Vec2::new(60.0, 75.0));
        let feet = drawn
            .faces()
            .filter(|(corners, color)| {
                same(*color, mix(way_bank(road, route.climate), ground, 0.5))
                    || corners
                        .iter()
                        .any(|c| (c.y - route.grid.height(c.x, c.z) + 0.02).abs() < 1e-3)
            })
            .count();
        assert!(feet > 0);
    }

    #[test]
    fn a_cliff_is_bare_rock_whatever_grows_above_and_below_it() {
        // Meadow on ground that rises gently, then 14 m a cell (54°).
        let (nx, nz) = MADE_UP;
        let meadow = vec![2u8; nx * nz];
        let rising = |i: usize, _: usize| (if i < 6 { i * 5 } else { 30 + (i - 6) * 140 }) as i16;
        let route = made_up_ground("", &meadow, &meadow, 10, &rising);
        let look = Look::default();
        let (cover, tint, shade) = route.grid.cover(2, 3);
        assert!(same(
            cell_color(&route, look, 2, 3),
            ground_color_in(cover, tint, shade, 2, 3, route.climate, look)
        ));
        let cliff = cell_color(&route, look, 8, 3);
        let grass = ground_color_in(cover, tint, shade, 8, 3, route.climate, look);
        // Grey: as much red as green in it, where grass has more green.
        assert!(
            cliff[1] / cliff[0] < 1.1 && grass[1] / grass[0] > 1.3,
            "{cliff:?}"
        );
        // Snow lies on the meadow, not on the cliff.
        let snowy = Look {
            season: Season::Winter,
            snow: true,
        };
        assert!(same(cell_color(&route, snowy, 8, 3), cliff));
        assert!(cell_color(&route, snowy, 2, 3)[2] > 0.8);
    }

    #[test]
    fn a_track_is_painted_on_the_ground_its_edges_fading_into_it() {
        // The same bumpy ground, and a track across it.
        let (nx, nz) = MADE_UP;
        let grass = vec![0u8; nx * nz];
        let bumpy = |i: usize, j: usize| ((i * 7 + j * 3) % 5 * 4) as i16;
        let route = made_up_ground("", &grass, &grass, 10, &bumpy);
        let track = route
            .ways
            .iter()
            .find(|way| way.kind == Way::TRACK)
            .unwrap();
        assert!(painted(track));
        // Its line is the ground's: what walks and rides on it does so on
        // the ground.
        for p in way_line(&route, track) {
            assert!((p.y - route.grid.height(p.x, p.z)).abs() < 1e-3, "{p}");
        }
        // Every piece of it lies on the ground, a few centimetres above,
        // wherever the ground rises or falls: nothing stands above it, no
        // bank goes down from it.
        let drawn = ways(&route);
        let (lift, (_, fade)) = (lift_of(Way::TRACK), fringe_of(Way::TRACK));
        let above = |p: Vec3| p.y - route.grid.height(p.x, p.z);
        let (mut band, mut edges) = (0, 0);
        let ground = |p: Vec3| ground_at(&route, Look::default(), Vec2::new(p.x, p.z));
        // Its faces: those near it (not the bridge nor the stream).
        let near_it = |p: Vec3| {
            track.points.windows(2).any(|pair| {
                to_segment(
                    Vec2::new(p.x, p.z),
                    Vec2::from(pair[0]),
                    Vec2::from(pair[1]),
                ) < track.width / 2.0 + 1.5
            })
        };
        for (corners, _) in drawn.faces() {
            let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
            if !near_it(middle) {
                continue;
            }
            let lifted = above(corners[0]);
            assert!(painted_at(Way::TRACK, lifted), "{middle} {lifted}");
            for c in corners {
                assert!((above(c) - lifted).abs() < 1e-3, "{c}");
            }
            let stray = crate::drape::STRAY_M + 1e-3;
            assert!((above(middle) - lifted).abs() < stray, "{middle}");
            if (lifted - lift).abs() < 1e-3 {
                band += 1;
            } else if (fade - 1e-3..=fade + FRINGES_APART_M + 1e-3).contains(&lifted) {
                edges += 1;
            }
        }
        assert!(band > 20 && edges > 20, "{band} {edges}");
        // Its edges go from its earth to the ground's own colour.
        let in_ground = drawn
            .positions()
            .iter()
            .zip(drawn.colors())
            .filter(|(p, color)| {
                let p = Vec3::from_array(**p);
                (fade - 1e-3..=fade + FRINGES_APART_M + 1e-3).contains(&above(p))
                    && same(**color, ground(p))
            })
            .count();
        assert!(in_ground > 20, "{in_ground}");
        // Far from the road, a plain band.
        let mut far = route.clone();
        for p in &mut far.line {
            p[1] += 2_000.0;
        }
        let plain = ways(&far);
        assert!(plain.triangle_count() < drawn.triangle_count() / 2);
    }

    #[test]
    fn a_side_road_meets_the_asphalt_at_its_height() {
        let route = village();
        let drawn = ways(&route);
        // Nothing of another road, a track or a path is drawn on the
        // road, however wide it is there: along the straight of the
        // village, where it is z = 0.
        let stream = rgb(0x5b90b4);
        for (corners, color) in drawn.faces() {
            if same(color, stream) {
                continue;
            }
            for corner in corners {
                if corner.x > -190.0 && corner.x < 140.0 {
                    let edge = route.half_width_at(at_x(&route, corner.x));
                    assert!(corner.z.abs() >= edge - 0.05, "{corner} is on the road");
                }
            }
        }
        // The side street's mouth is the road's asphalt, and its edge is
        // the road's own: on it, and at its height.
        let street = route
            .mouths
            .iter()
            .find(|mouth| (mouth.at[0] + 40.0).abs() < 1.0)
            .unwrap();
        let edge = route.half_width_at(street.index);
        let throat = edge + route.shoulder_at(street.index) + 0.6;
        let mouth: Vec<_> = drawn
            .faces()
            .filter(|(corners, color)| {
                same(*color, rgb(ASPHALT))
                    && corners
                        .iter()
                        .all(|p| (p.x + 40.0).abs() < 12.0 && -p.z < throat + 0.05)
            })
            .collect();
        assert!(mouth.len() >= 4, "{}", mouth.len());
        let along: Vec<Vec3> = mouth
            .iter()
            .flat_map(|(corners, _)| corners.iter().copied())
            .filter(|p| (p.z + edge).abs() < 1e-3)
            .collect();
        assert!(along.len() >= 6);
        for p in &along {
            let k = at_x(&route, p.x);
            assert!((p.y - route.line[k][2] - 0.04).abs() < 1e-3, "{p}");
        }
        // And it reaches the street's own band, beyond the pavement.
        let furthest = mouth
            .iter()
            .flat_map(|(corners, _)| corners.iter().map(|p| -p.z))
            .fold(0.0, f32::max);
        assert!((furthest - throat).abs() < 0.05, "{furthest}");
    }

    #[test]
    fn a_path_stops_at_the_shoulder() {
        // The village's path comes up from the south and ends on the
        // street, at x = 60: it is drawn to the outer edge of the
        // pavement, which goes on across it; the track that crosses the
        // country road at x = -250 is drawn up to its shoulder on both
        // sides, and not between.
        let route = village();
        let drawn = ways(&route);
        let closest = |kind: u8, x: f32| {
            band_corners(&route, &drawn, kind)
                .into_iter()
                .filter(|p| (p.x - x).abs() < 3.0)
                .map(|p| p.z)
                .fold((f32::MAX, f32::MAX), |(north, south), z| {
                    if z < 0.0 {
                        (north.min(-z), south)
                    } else {
                        (north, south.min(z))
                    }
                })
        };
        let kept = |x: f32| {
            let k = at_x(&route, x);
            route.half_width_at(k) + route.shoulder_at(k)
        };
        let (north, south) = closest(Way::PATH, 60.0);
        assert_eq!(north, f32::MAX);
        assert!((south - kept(60.0)).abs() < 0.05, "{south}");
        assert!((kept(60.0) - rustine_world::WALLS_M).abs() < 0.02);
        let bend = route.line[at_x(&route, -250.0)][1];
        let (north, south) = closest(Way::TRACK, -250.0);
        assert!((north + bend - kept(-250.0)).abs() < 0.3, "{north}");
        assert!((south - bend - kept(-250.0)).abs() < 0.3, "{south}");
    }

    #[test]
    fn the_pavements_of_two_streets_meet_at_their_corner() {
        // A street comes into the village's side street from the west,
        // 50 m from the route: the pavement along its north side goes on
        // up to the side street's edge (x = -42), not a piece short of it.
        let mut route = village();
        route.ways.push(Way {
            kind: Way::ROAD,
            width: 4.0,
            points: vec![[-80.0, -50.0], [-40.0, -50.0]],
            heights: None,
            lanes: None,
            oneway: 0,
            street: true,
            foot: false,
            surface: None,
            speed: None,
            parking: false,
        });
        let m = ways_in(&route, Look::default());
        let pavement = paving(PAVEMENT);
        let tops: Vec<Vec3> = m
            .faces()
            .filter(|(_, color)| *color == pavement)
            .flat_map(|(corners, _)| corners)
            .collect();
        let reach = tops
            .iter()
            .filter(|p| p.z < -52.0 && p.z > -53.6 && p.x < -38.0 && p.x > -60.0)
            .map(|p| p.x)
            .fold(f32::MIN, f32::max);
        assert!(reach > -43.0 && reach <= -41.9, "{reach}");
        // Neither goes across the other's road: none on the side
        // street's asphalt, none of the side street's across the mouth.
        let across = |p: &&Vec3| {
            (p.x > -41.8 && p.x < -38.2 && p.z > -53.0 && p.z < -47.0)
                || (p.x < -42.0 && p.x > -43.5 && p.z > -51.8 && p.z < -48.2)
        };
        assert!(
            !tops.iter().any(|p| across(&p)),
            "{:?}",
            tops.iter().filter(across).collect::<Vec<_>>()
        );
        // Its kerb goes round into the side street's edge: in the corner,
        // 20 cm from both edges, asphalt; within the arc, pavement.
        let on = |color: [f32; 4], p: Vec2| {
            m.faces().any(|(c, face)| {
                face == color && {
                    let [a, b, c] = c.map(|q| Vec2::new(q.x, q.z));
                    let (d1, d2, d3) = (
                        (b - a).perp_dot(p - a),
                        (c - b).perp_dot(p - b),
                        (a - c).perp_dot(p - c),
                    );
                    (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0)
                }
            })
        };
        let corner = Vec2::new(-42.2, -52.2);
        let asphalt = way_color(route.ways.last().unwrap());
        assert!(on(asphalt, corner) && !on(pavement, corner));
        assert!(on(pavement, Vec2::new(-42.7, -53.1)));
    }

    #[test]
    fn two_streets_that_come_in_together_open_onto_a_small_square() {
        // Another street comes into the village's street from the north
        // at x = -46.5, beside the side street at x = -40: the ground
        // between them by the road is asphalt, a small square, and the
        // pavement goes on beyond its two outer corners.
        let mut file: serde_json::Value =
            serde_json::from_str(include_str!("../../../scripts/tests/village.route.json"))
                .unwrap();
        file["roads"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "kind": 0, "width": 4.0, "points": [[-46.5, -60.0], [-46.5, 0.0]], "street": true
            }));
        let route = Route::parse(&file.to_string()).unwrap();
        let past = Past::of(&route);
        assert_eq!(past.squares.len(), 1, "{:?}", route.mouths);
        let m = road_in(&route, Look::default());
        let on = |color: [f32; 4], p: Vec2| {
            m.faces().any(|(c, face)| {
                face == color && {
                    let [a, b, c] = c.map(|q| Vec2::new(q.x, q.z));
                    let (d1, d2, d3) = (
                        (b - a).perp_dot(p - a),
                        (c - b).perp_dot(p - b),
                        (a - c).perp_dot(p - c),
                    );
                    (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0)
                }
            })
        };
        let (asphalt, pavement) = (asphalt(), paving(PAVEMENT));
        let between = Vec2::new(-43.25, -3.3);
        assert!(on(asphalt, between) && !on(pavement, between));
        assert!(on(pavement, Vec2::new(-56.0, -3.3)) && on(pavement, Vec2::new(-30.0, -3.3)));
        // Only its two outer corners round.
        let corners: usize = past.mouths.iter().map(|(_, found)| found.len()).sum();
        assert!(corners <= 2, "{corners}");
    }

    #[test]
    fn the_kerbs_go_round_into_a_street_that_comes_in() {
        // The village's side street comes into its street from the north
        // at x = -40: the route's kerb goes round into its two edges.
        let route = village();
        let mouth = route
            .mouths
            .iter()
            .find(|mouth| {
                route.ways[mouth.way].street && mouth.at[0] > -45.0 && mouth.at[0] < -35.0
            })
            .expect("the side street's mouth");
        let corners = Rounded::of(&route, mouth);
        assert_eq!(corners.len(), 2, "{corners:?}");
        let m = road_in(&route, Look::default());
        let on = |color: [f32; 4], p: Vec2| {
            m.faces().any(|(c, face)| {
                face == color && {
                    let [a, b, c] = c.map(|q| Vec2::new(q.x, q.z));
                    let (d1, d2, d3) = (
                        (b - a).perp_dot(p - a),
                        (c - b).perp_dot(p - b),
                        (a - c).perp_dot(p - c),
                    );
                    (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0)
                }
            })
        };
        let (asphalt, pavement) = (asphalt(), paving(PAVEMENT));
        for corner in &corners {
            assert!(
                corner.radius > 0.8 && corner.radius <= CORNER_RADIUS_M,
                "{corner:?}"
            );
            // In the corner, asphalt and no pavement.
            let inside = corner.corner + (corner.middle - corner.corner) * 0.2;
            assert!(on(asphalt, inside) && !on(pavement, inside), "{corner:?}");
            // Within the arc, and on along the route's edge, pavement.
            let within = corner.middle + (corner.corner - corner.middle) * 0.5;
            let along = corner.on_road
                + (corner.on_road - corner.corner).normalize() * 0.8
                + (corner.middle - corner.on_road).normalize() * 0.6;
            assert!(on(pavement, within) && on(pavement, along), "{corner:?}");
        }
        // None across the street that comes in.
        let middle = Vec2::from(mouth.at) + Vec2::from(mouth.away) * 0.7;
        assert!(!on(pavement, middle));
    }

    #[test]
    fn a_tree_is_drawn_as_its_species_grows() {
        use rustine_world::Species;
        let mut route = made_up();
        let at = |route: &Route, n: usize| {
            let tree = &route.trees[n];
            (tree.0, tree.1, route.grid.height(tree.0, tree.1))
        };
        // Four trees 20 m high, near the road and far apart.
        route.trees = vec![
            Tree(30.0, 30.0, 20.0, Tree::BROADLEAF),
            Tree(80.0, 30.0, 20.0, Tree::BROADLEAF),
            Tree(130.0, 30.0, 20.0, Tree::CONIFER),
            Tree(180.0, 30.0, 20.0, Tree::BROADLEAF),
        ];
        // What a file says of none is drawn as ever, and so is a species
        // not said.
        let before = trees_in(&route, Look::default());
        route.species = vec![Species::Unknown; 4];
        assert_eq!(
            trees_in(&route, Look::default()).positions(),
            before.positions()
        );
        route.species = vec![
            Species::Poplar,
            Species::Oak,
            Species::ScotsPine,
            Species::HolmOak,
        ];
        let drawn = trees_in(&route, Look::default());
        // How wide and how high each crown goes.
        let span = |n: usize| {
            let (x, z, _) = at(&route, n);
            let mine: Vec<Vec3> = drawn
                .corners()
                .filter(|p| (p.x - x).abs() < 12.0 && (p.z - z).abs() < 12.0)
                .collect();
            let wide = mine
                .iter()
                .map(|p| (p.x - x).hypot(p.z - z))
                .fold(0.0, f32::max);
            let low = mine.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            (wide, low)
        };
        let ((poplar, _), (oak, _)) = (span(0), span(1));
        // A poplar tall and narrow, an oak wide.
        assert!(poplar < 3.6 && oak > 6.5, "{poplar} {oak}");
        // A Scots pine's trunk turns orange, and its crown is high on it.
        let orange = rgb(0x9a6650);
        assert!(drawn.colors().iter().any(|color| same(*color, orange)));
        // In winter, the holm oak keeps its leaves, as green as in summer
        // and as wide; the poplar has lost its own.
        let winter = Look {
            season: Season::Winter,
            ..Look::default()
        };
        let cold = trees_in(&route, winter);
        let of = |m: &FlatMesh, n: usize| -> Vec<([f32; 3], [f32; 4])> {
            let (x, z, _) = at(&route, n);
            m.positions()
                .iter()
                .zip(m.colors())
                .filter(|(p, _)| (p[0] - x).abs() < 12.0 && (p[2] - z).abs() < 12.0)
                .map(|(p, c)| (*p, *c))
                .collect()
        };
        assert_eq!(of(&cold, 3), of(&drawn, 3));
        assert_ne!(of(&cold, 0), of(&drawn, 0));
        // An evergreen's leaves do not fall on the tracks in autumn.
        assert!(Species::HolmOak.evergreen() && !Species::Oak.evergreen());
    }

    #[test]
    fn the_south_has_its_own_colours_trees_and_houses() {
        let mut route = made_up();
        let green = terrain(&route, true);
        route.climate = Climate::Mediterranean;
        // The same ground, in other colours: as many triangles.
        assert_eq!(
            terrain(&route, true).triangle_count(),
            green.triangle_count()
        );
        for cover in [Cover::Grass, Cover::Crop, Cover::Meadow, Cover::Garden] {
            let north = ground_color(cover, 0, 8, 3, 4, Climate::Temperate);
            let south = ground_color(cover, 0, 8, 3, 4, Climate::Mediterranean);
            // Drier: more red in it for as much green.
            assert!(south[0] / south[1] > north[0] / north[1], "{cover:?}");
        }
        // Olive trees, pines and bushes are drawn, near the road and far.
        route.trees = vec![
            Tree(30.0, 46.0, 4.0, Tree::OLIVE),
            Tree(40.0, 47.0, 8.0, Tree::PINE),
            Tree(40.0, 400.0, 4.0, Tree::OLIVE),
            Tree(50.0, 400.0, 8.0, Tree::PINE),
        ];
        let drawn = trees(&route);
        assert!(
            drawn.triangle_count() >= 4 * 12,
            "{}",
            drawn.triangle_count()
        );
        let tallest = drawn.corners().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!(tallest > route.grid.height(40.0, 47.0) + 7.0);
        // A lighthouse is a tower, not a pole.
        route.landmarks = vec![rustine_world::Landmark {
            kind: "lighthouse".to_string(),
            x: 20.0,
            z: 20.0,
            height: 15.0,
        }];
        assert!(landmarks(&route).triangle_count() > 40);
    }

    #[test]
    fn a_track_is_narrower_than_a_road_and_has_no_lines() {
        let mut route = made_up();
        let paved = road(&route);
        let widest = |mesh: &FlatMesh| {
            mesh.corners()
                .map(|p| (p.z - 40.0).abs())
                .fold(0.0f32, f32::max)
        };
        assert!((widest(&paved) - (ROAD_HALF_WIDTH + SHOULDER_M)).abs() < 1e-3);
        // The same road as a path all the way: narrow, its edges fading
        // into the ground beside it over a metre at most.
        let narrow = made_up_with(r#""surfaces":[[0,3]],"#);
        let drawn = road(&narrow);
        let on_the_ground = |corners: &[Vec3; 3]| {
            corners
                .iter()
                .all(|c| (c.y - narrow.grid.height(c.x, c.z) - FADE_LIFT_M).abs() < 1e-3)
        };
        let mut band = FlatMesh::new();
        let mut fading = 0;
        for (corners, color) in drawn.faces() {
            if on_the_ground(&corners) {
                fading += 1;
            } else {
                band.tri(corners[0], corners[1], corners[2], color);
            }
        }
        assert!(widest(&band) < 1.2, "{}", widest(&band));
        assert!(fading > 20, "{fading}");
        assert!(widest(&drawn) > 1.2 && widest(&drawn) < 1.2 + 0.8 * 1.2);
        // No lines, no dashes.
        let paint = |m: &FlatMesh| m.faces().any(|(_, c)| same(c, rgb(0xe8e2d2)));
        assert!(paint(&paved) && !paint(&drawn));
        // A rider keeps to it: from one edge of the path to the other,
        // where a road leaves metres.
        let (low, high) = lines(&narrow, 40.0);
        assert!(low < ROAD_HALF_WIDTH && high > ROAD_HALF_WIDTH && high - low < 1.0);
        let (low, high) = lines(&route, 40.0);
        assert!((low - EDGE_M).abs() < 1e-3 && (high - START_LINE_M).abs() < 1e-3);
        // Half way, the road turns into a track: grass in its middle.
        route = made_up_with(r#""surfaces":[[12,2]],"#);
        let mixed = road(&route);
        let grass = brighten(rgb(grass_of(route.climate)), 0.95);
        let grassy = |m: &FlatMesh| m.faces().any(|(_, c)| same(c, grass));
        assert!(grassy(&mixed) && !grassy(&drawn));
        assert_eq!(route.surface(20.0), Surface::Paved);
        assert_eq!(route.surface(80.0), Surface::Track);
    }

    #[test]
    fn an_asphalt_road_is_not_cut_by_a_track() {
        // The made-up road is of stones all along, and a road of asphalt
        // crosses it at x = 50: its five metres of the band are asphalt,
        // and not much more.
        let asphalt_at = |route: &Route| {
            let mut at: Vec<f32> = paved_across(route)
                .into_iter()
                .flat_map(|(k, pieces)| {
                    let count = pieces.len() as f32;
                    pieces
                        .into_iter()
                        .enumerate()
                        .filter(|(_, paved)| *paved)
                        .map(move |(piece, _)| {
                            route.line[k][0] + (piece as f32 + 0.5) / count * route.step()
                        })
                })
                .collect();
            at.sort_by(f32::total_cmp);
            at
        };
        let crossed = made_up_with(
            r#""surfaces":[[0,1]],"roads":[{"kind":0,"width":5,"points":[[50,5],[50,75]]}],"#,
        );
        assert_eq!(crossed.mouths.len(), 2);
        assert_eq!(asphalt_at(&crossed), [47.5, 48.5, 49.5, 50.5, 51.5, 52.5]);
        // One that ends at the stones leaves them whole.
        let ending = made_up_with(
            r#""surfaces":[[0,1]],"roads":[{"kind":0,"width":5,"points":[[50,5],[50,40]]}],"#,
        );
        assert_eq!(ending.mouths.len(), 1);
        assert!(asphalt_at(&ending).is_empty());
        // Unless the route goes on along it: the route's own asphalt
        // starts eight metres after it, as the data have it, and the band
        // is asphalt from the road on.
        let turning = made_up_with(
            r#""surfaces":[[0,1],[12,0]],"roads":[{"kind":0,"width":5,"points":[[50,5],[50,40]]}],"#,
        );
        let at = asphalt_at(&turning);
        assert_eq!((at.len(), at[0], at[at.len() - 1]), (11, 47.5, 57.5));
        // And the band is drawn so: asphalt across it, and only there.
        let asphalt_across = |route: &Route| -> Vec<f32> {
            road(route)
                .faces()
                .filter(|(_, color)| {
                    (0..3)
                        .all(|c| (color[c] - rgb(ASPHALT)[c]).abs() < 0.03 * rgb(ASPHALT)[c] + 1e-3)
                })
                .map(|(corners, _)| (corners[0].x + corners[1].x + corners[2].x) / 3.0)
                .collect()
        };
        let across = asphalt_across(&crossed);
        assert!(
            !across.is_empty() && across.iter().all(|x| (47.0..=53.0).contains(x)),
            "{across:?}"
        );
        assert!(asphalt_across(&made_up_with(r#""surfaces":[[0,1]],"#)).is_empty());
    }

    #[test]
    fn nothing_beside_the_road_lies_over_a_street_that_comes_in() {
        // The made-up road, of stones, and a street that comes into it
        // from the south-west, nearly along it: the stones' colour fades
        // into the ground beside the road, never over the street's band.
        let route = made_up_with(
            r#""surfaces":[[0,1]],"roads":[{"kind":0,"width":4,"street":true,"points":[[14,30],[50,39]]}],"#,
        );
        assert_eq!(route.mouths.len(), 1);
        let (a, b) = (Vec2::new(14.0, 30.0), Vec2::new(50.0, 39.0));
        let band = 2.0 + WAY_PAVEMENT_M;
        let k = route.mouths[0].index;
        let edge = route.half_width_at(k) + route.shoulder_at(k) + 0.05;
        let drawn = road(&route);
        let beyond: Vec<Vec3> = drawn
            .corners()
            .filter(|p| (p.z - 40.0).abs() > edge)
            .collect();
        assert!(!beyond.is_empty(), "no fading beside the road");
        for p in beyond {
            let d = to_segment(Vec2::new(p.x, p.z), a, b);
            assert!(d > band - 0.01, "the road's fading over the street at {p}");
        }
        // Nor its bank, where it stands above the ground (paved, here,
        // a metre up).
        let (nx, nz) = MADE_UP;
        let grass = vec![0u8; nx * nz];
        let raised = made_up_ground(
            r#""roads":[{"kind":0,"width":4,"street":true,"points":[[14,30],[50,39]]}],"#,
            &grass,
            &grass,
            10,
            &|i, _| (i * 12) as i16 - 10,
        );
        assert_eq!(raised.mouths.len(), 1);
        let k = raised.mouths[0].index;
        let edge = raised.half_width_at(k) + raised.shoulder_at(k) + 0.05;
        let beyond: Vec<Vec3> = road(&raised)
            .corners()
            .filter(|p| (p.z - 40.0).abs() > edge)
            .collect();
        assert!(!beyond.is_empty(), "no bank beside the road");
        for p in beyond {
            let d = to_segment(Vec2::new(p.x, p.z), a, b);
            assert!(d > band - 0.01, "the road's bank over the street at {p}");
        }
    }

    #[test]
    fn a_track_joins_a_route_of_stones_with_nothing_between() {
        // A track comes down to the made-up road, of stones here, and
        // ends on its middle at x = 50: no shoulder of the road across its
        // mouth, and its earth up to the edge of the road's stones.
        let route = made_up_with(
            r#""surfaces":[[0,1]],"roads":[{"kind":2,"width":3,"points":[[50,5],[50,40]]}],"#,
        );
        let [mouth] = &route.mouths[..] else {
            panic!("{:?}", route.mouths)
        };
        assert!(opens(&route, mouth));
        let shoulder = brighten(rgb(STONES), 0.88);
        let middle = |corners: [Vec3; 3]| (corners[0] + corners[1] + corners[2]) / 3.0;
        let across: Vec<Vec3> = road(&route)
            .faces()
            .filter(|(_, color)| same(*color, shoulder))
            .map(|(corners, _)| middle(corners))
            .filter(|p| p.z < 40.0 && (p.x - 50.0).abs() < 3.0)
            .collect();
        assert!(across.is_empty(), "{across:?}");
        let edge = route.half_width_at(mouth.index);
        let nearest = ways(&route)
            .faces()
            .filter(|(_, color)| same(*color, rgb(EARTH)))
            .flat_map(|(corners, _)| corners)
            .filter(|p| (p.x - 50.0).abs() < 1.0)
            .map(|p| 40.0 - p.z)
            .fold(f32::MAX, f32::min);
        assert!((nearest - edge).abs() < 0.05, "{nearest}");
        // On asphalt, the shoulder is the road's, and the track stops
        // beyond it.
        let paved = made_up_with(r#""roads":[{"kind":2,"width":3,"points":[[50,5],[50,40]]}],"#);
        assert!(!opens(&paved, &paved.mouths[0]));
    }

    #[test]
    fn every_part_of_a_route_is_built() {
        let route = made_up();
        let ground = terrain(&route, true);
        // Two triangles a cell.
        assert_eq!(ground.triangle_count(), 2 * MADE_UP.0 * MADE_UP.1);
        assert!(road(&route).triangle_count() > 24 * 2 * 3);
        assert!(ways(&route).triangle_count() > 20);
        // A house, a church and a barn with a wing, close enough to the
        // road for their windows.
        assert!(buildings(&route).triangle_count() > 3 * 14 + 20);
        assert!(trees(&route).triangle_count() >= 5 * 12);
        // The trees sway in the wind: each from its foot, which does not,
        // to its top; and the world keeps them in squares of their own,
        // all of them and nothing else.
        let swaying = trees(&route);
        let sways: Vec<f32> = swaying
            .colors()
            .iter()
            .map(|c| crate::geometry::sway_of(*c))
            .collect();
        assert!(sways.contains(&0.0) && sways.iter().any(|by| *by > 0.05));
        assert!(sways.iter().all(|by| (0.0..=1.0).contains(by)));
        let world = World::build(&route, true);
        let apart: usize = world.swaying.iter().map(FlatMesh::triangle_count).sum();
        let small = crate::undergrowth::undergrowth(&route, Look::default()).small;
        assert_eq!(apart, swaying.triangle_count() + small.triangle_count());
        let land: usize = world.tiles.iter().map(FlatMesh::triangle_count).sum();
        let lit: usize = world
            .shares
            .iter()
            .filter(|(name, _)| !["water", "stained glass", "lava", "neon"].contains(name))
            .map(|(_, count)| count)
            .sum();
        assert_eq!(land + apart, lit);
        assert!(landmarks(&route).triangle_count() > 100);
        assert!(clouds(&route).triangle_count() > 500);
        // Far from any road, the same ground takes fewer triangles.
        let mut away = route.clone();
        for point in &mut away.line {
            point[1] += 5000.0;
        }
        assert!(terrain(&away, true).triangle_count() < ground.triangle_count());
        // Unless rays are traced: they want small triangles everywhere.
        assert_eq!(
            terrain(&away, false).triangle_count(),
            ground.triangle_count()
        );
    }

    #[test]
    fn the_ground_is_drawn_where_its_cover_is() {
        // In the grass: a pond three cells by two, a wood shaped like an
        // L, a field of one cell. Each is drawn on the cells the file
        // gives it, not half a cell away, with its corners cut.
        let (nx, nz) = MADE_UP;
        let mut cover = vec![0u8; nx * nz];
        for (i, j, kind) in [
            (2, 1, 4),
            (3, 1, 4),
            (4, 1, 4),
            (2, 2, 4),
            (3, 2, 4),
            (4, 2, 4),
            (7, 5, 3),
            (8, 5, 3),
            (7, 6, 3),
            (10, 2, 1),
        ] {
            cover[j * nx + i] = kind;
        }
        let route = made_up_on("", &cover, &vec![0u8; nx * nz]);
        let (g, ground) = (&route.grid, terrain(&route, true));
        let faces: Vec<_> = ground.faces().collect();
        assert!(faces.len() > 2 * nx * nz, "no corner was cut");
        for (corners, _) in &faces {
            for corner in corners {
                let on = g.height(corner.x, corner.z);
                assert!(
                    (corner.y - on).abs() < 2e-3,
                    "{corner} is not on the ground"
                );
            }
        }
        // The middle of the pond, the middle of one of its sides, and its
        // north-west corner, which the grass takes.
        assert_eq!(g.cover_at(35.0, 20.0), Some(Cover::Water));
        assert_eq!(g.cover_at(21.0, 20.0), Some(Cover::Water));
        assert_eq!(g.cover_at(19.0, 20.0), Some(Cover::Grass));
        assert_eq!(g.cover_at(21.5, 11.5), Some(Cover::Grass));
        // And everywhere, what is drawn is what is there.
        let side =
            |a: Vec3, b: Vec3, x: f32, z: f32| (b.x - a.x) * (z - a.z) - (b.z - a.z) * (x - a.x);
        let holds = |corners: &[Vec3; 3], x: f32, z: f32| {
            let signs = [0, 1, 2].map(|k| side(corners[k], corners[(k + 1) % 3], x, z));
            signs.iter().all(|s| *s >= 0.0) || signs.iter().all(|s| *s <= 0.0)
        };
        let same = |a: [f32; 4], b: [f32; 4]| (0..3).all(|c| (a[c] - b[c]).abs() < 1e-4);
        let mut seen = 0;
        for row in 0..46 {
            for column in 0..70 {
                let (x, z) = (0.83 + column as f32 * 1.7, 0.91 + row as f32 * 1.71);
                let (i, j) = g.shown_at(x, z).unwrap();
                let (kind, tint, shade) = g.cover(i, j);
                let want = ground_color(kind, tint, shade, i, j, route.climate);
                let (_, drawn) = faces
                    .iter()
                    .find(|(corners, _)| holds(corners, x, z))
                    .unwrap_or_else(|| panic!("no ground at {x}, {z}"));
                assert!(
                    same(*drawn, want) || same(*drawn, brighten(want, 0.985)),
                    "at {x}, {z}: {kind:?} is not what is drawn"
                );
                seen += usize::from(kind != Cover::Grass);
            }
        }
        assert!(seen > 250, "{seen}");
    }

    #[test]
    fn the_ground_near_the_road_is_drawn_finer_on_the_ground_it_says() {
        let route = village();
        let g = &route.grid;
        let cut: Vec<(usize, usize)> = (0..g.nz)
            .flat_map(|j| (0..g.nx).map(move |i| (i, j)))
            .filter(|&(i, j)| g.steps(i, j) > 0)
            .collect();
        assert!(cut.len() > 300, "{}", cut.len());
        let ground = terrain(&route, true);
        let faces: Vec<_> = ground.faces().collect();
        for (corners, _) in &faces {
            for corner in corners {
                let on = g.height(corner.x, corner.z);
                assert!(
                    (corner.y - on).abs() < 2e-3,
                    "{corner} is not on the ground ({on})"
                );
            }
        }
        // What is drawn there is what covers it, the corners other fields
        // take included.
        let side =
            |a: Vec3, b: Vec3, x: f32, z: f32| (b.x - a.x) * (z - a.z) - (b.z - a.z) * (x - a.x);
        let holds = |corners: &[Vec3; 3], x: f32, z: f32| {
            let signs = [0, 1, 2].map(|k| side(corners[k], corners[(k + 1) % 3], x, z));
            signs.iter().all(|s| *s >= 0.0) || signs.iter().all(|s| *s <= 0.0)
        };
        let same = |a: [f32; 4], b: [f32; 4]| (0..3).all(|c| (a[c] - b[c]).abs() < 1e-4);
        let mut corners_seen = 0;
        for &(i, j) in cut.iter().step_by(3) {
            for (u, v) in [
                (0.13, 0.21),
                (0.52, 0.47),
                (0.87, 0.11),
                (0.31, 0.83),
                (0.93, 0.92),
            ] {
                let (x, z) = (
                    g.x0 + (i as f32 + u) * g.cell,
                    g.z0 + (j as f32 + v) * g.cell,
                );
                let (si, sj) = g.shown_at(x, z).unwrap();
                corners_seen += usize::from((si, sj) != (i, j));
                let (kind, tint, shade) = g.cover(si, sj);
                let want = ground_color(kind, tint, shade, si, sj, route.climate);
                let (_, drawn) = faces
                    .iter()
                    .find(|(corners, _)| holds(corners, x, z))
                    .unwrap_or_else(|| panic!("no ground at {x}, {z}"));
                assert!(
                    same(*drawn, want) || same(*drawn, brighten(want, 0.985)),
                    "at {x}, {z}: {kind:?} is not what is drawn"
                );
            }
        }
        assert!(corners_seen > 0);
    }

    #[test]
    fn the_far_ground_leaves_no_gap_against_the_near() {
        // The made-up road on cells of a hundred metres: a country of
        // 1200 m by 800, hilly, of which only the corner the road is in
        // is drawn cell by cell. The rest is slabs of four cells by four,
        // and where a slab lies against cells its side has their nodes:
        // every side of every triangle is the side of another, but on
        // the rim of the country.
        let (nx, nz) = MADE_UP;
        let grass = vec![0u8; nx * nz];
        let hilly = |i: usize, j: usize| ((i * 7 + j * 13) % 5 * 90) as i16;
        let route = made_up_ground("", &grass, &grass, 100, &hilly);
        let ground = terrain(&route, true);
        // Some of it in detail (two triangles a cell), some of it not.
        assert!(ground.triangle_count() > 2 * 16 && ground.triangle_count() < 2 * nx * nz);
        let key = |p: Vec3| {
            (
                (p.x * 10.0).round() as i64,
                (p.y * 100.0).round() as i64,
                (p.z * 10.0).round() as i64,
            )
        };
        let mut sides: HashMap<_, u32> = HashMap::new();
        for (corners, _) in ground.faces() {
            for k in 0..3 {
                let (a, b) = (key(corners[k]), key(corners[(k + 1) % 3]));
                *sides.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let (east, south) = ((nx * 100 * 10) as i64, (nz * 100 * 10) as i64);
        for ((a, b), count) in sides {
            let on_the_rim = (a.0 == b.0 && (a.0 == 0 || a.0 == east))
                || (a.2 == b.2 && (a.2 == 0 || a.2 == south));
            assert_eq!(
                count,
                if on_the_rim { 1 } else { 2 },
                "the side from {a:?} to {b:?}"
            );
        }
    }

    #[test]
    fn a_lancet_shows_a_saint_or_a_cyclist_in_deep_glass() {
        let (width, height) = (0.9, 4.0);
        let tip = height + width * 0.6;
        let glass = STAINED.map(rgb);
        let mut seen = [false; 2];
        for n in 0..60 {
            let mut m = FlatMesh::new();
            stained_glass(&mut m, Vec3::ZERO, Vec3::X, Vec3::Z, width, height, n);
            let faces: Vec<([Vec3; 3], [f32; 4])> = m.faces().collect();
            // A face of pale glass in a halo of gold, on a ground of deep
            // pieces in their lead.
            for color in [FLESH, GOLD, RUBY, COBALT] {
                assert!(
                    faces.iter().any(|(_, c)| *c == rgb(color)),
                    "{n}: {color:x}"
                );
            }
            for ([a, b, c], color) in &faces {
                if !glass.contains(color) {
                    continue;
                }
                // Within its window, facing out, in front of the lead.
                for p in [a, b, c] {
                    assert!(p.x.abs() <= width / 2.0 + 1e-4, "{n}: {p}");
                    assert!((-1e-4..=tip + 1e-4).contains(&p.y), "{n}: {p}");
                    assert!(p.z > 0.06 && p.z < 0.12, "{n}: {p}");
                }
                assert!((*b - *a).cross(*c - *a).z > 0.0);
            }
            assert!(m.triangle_count() < 400, "{}", m.triangle_count());
            seen[usize::from(chance(n, 43) < CYCLISTS)] = true;
        }
        // Saints, and a cyclist now and then.
        assert_eq!(seen, [true, true]);
    }

    #[test]
    fn stained_glass_is_drawn_apart_and_glows_in_its_colours() {
        let world = World::build(&village(), true);
        let glass = STAINED.map(rgb);
        let colors = |tiles: &[FlatMesh]| -> Vec<[f32; 4]> {
            tiles.iter().flat_map(|t| t.colors().to_vec()).collect()
        };
        // None of it is left in the world's meshes, under it.
        assert!(!colors(&world.tiles).iter().any(|c| glass.contains(c)));
        let day = colors(&world.stained);
        assert!(
            day.iter().any(|c| glass.contains(c)),
            "the church's windows"
        );
        // At night the same pieces: the glass in its own colours, a
        // clock's face a warm white, not as bright as by day.
        assert_eq!(world.stained.len(), world.stained_lit.len());
        let night = colors(&world.stained_lit);
        assert_eq!(day.len(), night.len());
        // (The shops' rooms are drawn the same way, under lamps of their
        // own.)
        let dial = rgb(crate::steeple::DIAL);
        for (by_day, at_night) in day.iter().zip(&night) {
            if glass.contains(by_day) || *by_day == dial {
                assert_eq!(*at_night, lit_from_behind(*by_day));
            }
        }
        let (dial, lit) = (rgb(crate::steeple::DIAL), rgb(crate::steeple::DIAL_LIT));
        assert_eq!(lit_from_behind(dial), lit);
        let light = |c: [f32; 4]| c[0] + c[1] + c[2];
        assert!(lit[0] > lit[2] * 1.8 && light(lit) < light(dial));
    }

    #[test]
    fn an_outline_with_corners_twice_is_cut_whole() {
        // A house of the Catastro as it comes, three of its corners twice:
        // its roof was cut short, half of it left open.
        let outline: Vec<Vec2> = [
            (0.0, 0.0),
            (-2.3, -2.0),
            (-2.1, -2.2),
            (-2.1, -2.2),
            (-1.2, -3.3),
            (0.2, -4.9),
            (0.2, -4.9),
            (5.8, -0.1),
            (6.1, 0.2),
            (4.7, 1.8),
            (4.7, 1.8),
            (4.6, 1.8),
            (1.2, -1.3),
        ]
        .map(|(x, z)| Vec2::new(x, z))
        .to_vec();
        // Where it is, kilometres from the route's origin, and there.
        for origin in [Vec2::ZERO, Vec2::new(-5328.1, 4999.4)] {
            let placed: Vec<Vec2> = outline.iter().map(|p| *p + origin).collect();
            let area = twice_area(&placed) / 2.0;
            assert!((area - 21.97).abs() < 0.05, "{area}");
            let cut: f32 = triangles_of(&placed)
                .iter()
                .map(|[a, c, d]| (*c - *a).perp_dot(*d - *a) / 2.0)
                .sum();
            assert!((cut - area).abs() < 0.05, "{cut} of {area} m²");
        }
    }

    /// The nearest face a ray from `origin` meets: how far, and whether it
    /// is its front (what is drawn of it).
    fn first_face(m: &FlatMesh, origin: Vec3, dir: Vec3) -> Option<(f32, bool)> {
        let mut best: Option<(f32, bool)> = None;
        for t in m.positions().chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|p| Vec3::from(p) - origin);
            let (e1, e2) = (b - a, c - a);
            let p = dir.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-9 {
                continue;
            }
            let u = -a.dot(p) / det;
            let q = (-a).cross(e1);
            let v = dir.dot(q) / det;
            let d = e2.dot(q) / det;
            if (-1e-4..=1.0001).contains(&u)
                && v >= -1e-4
                && u + v <= 1.0001
                && d > 1e-4
                && best.is_none_or(|(nearest, _)| d < nearest)
            {
                best = Some((d, e1.cross(e2).dot(dir) < 0.0));
            }
        }
        best
    }

    #[test]
    fn a_house_is_closed_seen_from_outside() {
        let route = village();
        let road = Corridor::of(&route);
        let at = Vec2::from(route.buildings[1].2[0]);
        let shape = |corners: &[(f32, f32)]| -> Vec<[f32; 2]> {
            corners.iter().map(|(x, z)| [at.x + x, at.y + z]).collect()
        };
        let outlines = [
            // A notch in its side: its slope rose outwards, over the street,
            // and left a hole in its roof (Annecy).
            shape(&[
                (0.0, 0.0),
                (-10.6, -4.4),
                (-3.0, -22.3),
                (7.7, -17.3),
                (3.3, -7.4),
                (7.3, -5.5),
                (4.9, 0.7),
                (0.5, -1.2),
            ]),
            // A wall of 10 cm where its front steps back: it was left out.
            shape(&[
                (0.0, 0.0),
                (9.0, 0.0),
                (9.0, 0.1),
                (12.0, 0.1),
                (12.0, 8.0),
                (0.0, 8.0),
            ]),
            // Wings.
            shape(&[
                (0.0, 0.0),
                (16.0, 0.0),
                (16.0, 6.0),
                (6.0, 6.0),
                (6.0, 14.0),
                (0.0, 14.0),
            ]),
            // A corner cut off.
            shape(&[
                (0.0, 0.0),
                (11.0, 0.0),
                (13.0, 2.5),
                (13.0, 9.0),
                (0.0, 9.0),
            ]),
        ];
        let styles = [
            Style::default(),
            Style {
                walls: [Style::STONE, 0],
                roof: Style::TILES,
                floors: 2,
                year: 1890,
                rise: Some(3.0),
                ..Style::default()
            },
        ];
        for (k, outline) in outlines.iter().enumerate() {
            for style in styles {
                let b = Building(Building::HOUSE, 6.0, outline.clone(), style);
                let mut m = FlatMesh::new();
                building(&mut m, &route.grid, &road, &b, 7, false, route.climate);
                let corners: Vec<Vec2> = outline.iter().map(|p| Vec2::from(*p)).collect();
                let top = m.corners().map(|p| p.y).fold(f32::MIN, f32::max);
                let foot = m.corners().map(|p| p.y).fold(f32::MAX, f32::min);
                // From above, its roof all over.
                let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
                for p in &corners {
                    lo = lo.min(*p);
                    hi = hi.max(*p);
                }
                for i in 0..40 {
                    for j in 0..40 {
                        let p = lo + (hi - lo) * Vec2::new(i as f32 + 0.5, j as f32 + 0.5) / 40.0;
                        let within = (0..corners.len()).fold(false, |within, e| {
                            let (a, c) = (corners[e], corners[(e + 1) % corners.len()]);
                            within
                                ^ ((a.y > p.y) != (c.y > p.y)
                                    && p.x < a.x + (p.y - a.y) / (c.y - a.y) * (c.x - a.x))
                        });
                        if !within || to_outline(&corners, p) < 0.1 {
                            continue;
                        }
                        let seen = first_face(&m, Vec3::new(p.x, top + 5.0, p.y), Vec3::NEG_Y);
                        assert!(
                            matches!(seen, Some((_, true))),
                            "outline {k}, {style:?}: the roof at {p} is open ({seen:?})"
                        );
                    }
                }
                // From the street, every wall, the short ones too.
                let turn = if twice_area(&corners) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                for e in 0..corners.len() {
                    let (a, c) = (corners[e], corners[(e + 1) % corners.len()]);
                    let middle = (a + c) / 2.0;
                    let out = Vec2::new(c.y - a.y, a.x - c.x).normalize() * turn;
                    for up in [0.6, 3.0] {
                        let from = middle + out * 50.0;
                        let seen = first_face(
                            &m,
                            Vec3::new(from.x, foot + up, from.y),
                            Vec3::new(-out.x, 0.0, -out.y),
                        );
                        assert!(
                            matches!(seen, Some((_, true))),
                            "outline {k}, {style:?}: wall {e} is open at {up} m ({seen:?})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn chances_are_the_same_every_time_and_spread() {
        assert_eq!(chance(3, 4), chance(3, 4));
        let all: Vec<f32> = (0..200).map(|n| chance(n, 1)).collect();
        assert!(all.iter().all(|c| (0.0..=1.0).contains(c)));
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        assert!((0.4..0.6).contains(&mean), "{mean}");
    }
}
