//! Routes to ride: a road, the relief around it and what stands on it.
//!
//! A route is a file (JSON, [`FORMAT`]) made from a track and from public
//! data: the road's line with its heights, a grid of the terrain with what
//! covers each cell, buildings, trees, the other roads, landmarks, and the
//! names of the places on the way. Everything is in metres in the route's
//! own frame: `x` east, `z` south, `y` up from the route's lowest ground.
//!
//! No I/O and no engine here: the game reads the file, hands the text to
//! [`Route::parse`], and draws what it finds.

use base64::Engine;
use serde::Deserialize;

mod aqueduct;
pub mod corridor;
pub mod fine;
pub mod gpx;
mod junction;
pub mod listenbourg;
mod near;
mod rounded;
mod tidy;

pub use aqueduct::{Aqueduct, Path as AqueductPath};
pub use junction::Mouth;
pub use near::{Houses, Line, Near, Rails, Ways, to_segment};

/// The version of the file this crate reads.
pub const FORMAT: u32 = 1;

/// Half the width of the road a route is ridden on, metres.
pub const ROAD_HALF_WIDTH: f32 = 2.75;

/// How wide the shoulder of an asphalt road is, on each side of it.
pub const SHOULDER_M: f32 = 0.9;

/// A street has a kerb this wide on each side, then a pavement, this
/// high above the carriageway, as wide as there is room for between the
/// kerb and the walls: houses stand no closer to the middle of a road
/// than `WALLS_M` (the importer sees to it).
pub const KERB_M: f32 = 0.15;
pub const PAVEMENT_UP_M: f32 = 0.16;
pub const WALLS_M: f32 = 4.0;

/// A bridge's deck goes this far beyond the edge of the road on it: a
/// kerb and a footway (as high as a pavement), then a parapet this thick.
/// Nothing stands or grows any nearer to its road than the parapet's
/// outer face and `CLEAR_M` beyond it (the importer sees to it).
pub const FOOTWAY_M: f32 = 1.1;
pub const PARAPET_M: f32 = 0.3;
pub const CLEAR_M: f32 = 1.45;

/// A tunnel's bore: its walls this far beyond the edge of the road (a
/// walkway), its vault's crown this high over the road's middle, its
/// walls and vault this thick. The importer keeps the hill over it at
/// least `TUNNEL_OVER_M` above the road, up to `TUNNEL_BESIDE_M` from the
/// road's middle and a square of the ground beyond.
pub const TUNNEL_WALKWAY_M: f32 = 1.0;
pub const TUNNEL_CROWN_M: f32 = 5.6;
pub const TUNNEL_LINING_M: f32 = 0.6;
pub const TUNNEL_OVER_M: f32 = 6.8;
pub const TUNNEL_BESIDE_M: f32 = 5.5;

/// The code of the country the velodrome is in: Listenbourg, which is on
/// no map. Routes carry the code of theirs (`FR`, `ES`, `ES-CT`…).
pub const LISTENBOURG: &str = "XL";

/// What the road of a route is made of, stretch by stretch: how wide it is,
/// what it looks like and how well it rolls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Surface {
    /// Asphalt, with its lines.
    #[default]
    Paved,
    /// A stony road, wide enough for a car.
    Gravel,
    /// A farm or forest track: earth, with grass in its middle.
    Track,
    /// A path, one rider wide.
    Path,
}

impl Surface {
    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Gravel,
            2 => Self::Track,
            3 => Self::Path,
            _ => Self::Paved,
        }
    }

    /// Half the width of the road, metres.
    pub fn half_width(self) -> f32 {
        match self {
            Self::Paved => ROAD_HALF_WIDTH,
            Self::Gravel => 1.9,
            Self::Track => 1.5,
            Self::Path => 0.75,
        }
    }

    /// The rolling resistance coefficient of a bike on it: what was good
    /// asphalt becomes stones, then earth and grass.
    pub fn rolling(self) -> f32 {
        match self {
            Self::Paved => 0.004,
            Self::Gravel => 0.008,
            Self::Track => 0.012,
            Self::Path => 0.015,
        }
    }
}

/// What kind of road an asphalt road is, stretch by stretch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Profile {
    /// Two lanes, with a line between them and one along each edge; and
    /// what a file that says nothing, or something this build does not
    /// know, is taken for.
    #[default]
    Lined,
    /// A single lane: two cars do not pass each other on it.
    Single,
    /// A street, between houses.
    Street,
}

impl Profile {
    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Single,
            2 => Self::Street,
            _ => Self::Lined,
        }
    }

    /// Half the width of an asphalt road of this kind: half of what was
    /// measured, between a lane and what the country around the road was
    /// cleared for; else what such a road usually is. A road nothing is
    /// said of is as wide as roads were before any of this was said.
    pub fn half_width(self, measured: Option<f32>) -> f32 {
        match (measured, self) {
            (Some(width), _) => (width / 2.0).clamp(1.5, ROAD_HALF_WIDTH),
            (None, Self::Lined) => ROAD_HALF_WIDTH,
            (None, Self::Single) => 1.75,
            (None, Self::Street) => 2.5,
        }
    }
}

/// What covers a cell of the terrain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    Grass,
    /// A field; the cell's tint says which crop.
    Crop,
    Meadow,
    /// Tint 0 is broadleaf, 1 mixed, 2 conifers.
    Forest,
    Water,
    /// The ground between houses.
    Garden,
    Orchard,
    Fallow,
    Sport,
    Cemetery,
    /// Bushes and dry pasture; tint 1 where trees stand among them.
    Scrub,
    Vineyard,
    /// An olive grove.
    Olives,
    /// Bare ground: rock, waste land.
    Rock,
    /// A beach; tint 1 is the dry bed of a stream.
    Sand,
}

/// Where a route is: what its ground, its trees and its houses look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Climate {
    /// Dry summers: straw-coloured grass, white walls, tiled roofs.
    Mediterranean,
    /// Sand and rock under a hot haze, palms where there is water, houses
    /// of earth (`corridor.rs`'s Grand Erg). A game before 0.76 takes it
    /// for temperate.
    Desert,
    /// Green all year; and what a file that says nothing, or something
    /// this build does not know, is taken for.
    #[default]
    #[serde(other)]
    Temperate,
}

impl Climate {
    /// Whether it is of the south: dry stone, white walls, the south's
    /// plants (the Mediterranean, the desert).
    pub fn south(self) -> bool {
        matches!(self, Climate::Mediterranean | Climate::Desert)
    }
}

impl Cover {
    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Crop,
            2 => Self::Meadow,
            3 => Self::Forest,
            4 => Self::Water,
            5 => Self::Garden,
            6 => Self::Orchard,
            7 => Self::Fallow,
            8 => Self::Sport,
            9 => Self::Cemetery,
            10 => Self::Scrub,
            11 => Self::Vineyard,
            12 => Self::Olives,
            13 => Self::Rock,
            14 => Self::Sand,
            _ => Self::Grass,
        }
    }
}

/// The terrain: heights at the nodes of a square grid, and what covers
/// each cell between four nodes.
#[derive(Debug, Clone)]
pub struct Grid {
    /// The north-west corner.
    pub x0: f32,
    pub z0: f32,
    /// The side of a cell, metres.
    pub cell: f32,
    /// Cells east-west and north-south; nodes are one more each way.
    pub nx: usize,
    pub nz: usize,
    heights: Vec<f32>,
    cover: Vec<u8>,
    detail: Vec<u8>,
    /// The ground near the road, finer (`fine.rs`).
    fine: Option<fine::Fine>,
}

impl Grid {
    /// The height of node `(i, j)`.
    pub fn node(&self, i: usize, j: usize) -> f32 {
        self.heights[j.min(self.nz) * (self.nx + 1) + i.min(self.nx)]
    }

    /// What covers cell `(i, j)`, its tint within that cover (0 to 15) and
    /// the shade of its parcel (0 to 15).
    pub fn cover(&self, i: usize, j: usize) -> (Cover, u8, u8) {
        let k = j.min(self.nz - 1) * self.nx + i.min(self.nx - 1);
        let detail = self.detail[k];
        (Cover::from_code(self.cover[k]), detail & 15, detail >> 4)
    }

    /// The cell a point is in, if it is on the grid.
    pub fn cell_at(&self, x: f32, z: f32) -> Option<(usize, usize)> {
        let (fx, fz) = ((x - self.x0) / self.cell, (z - self.z0) / self.cell);
        (fx >= 0.0 && fz >= 0.0 && fx < self.nx as f32 && fz < self.nz as f32)
            .then_some((fx as usize, fz as usize))
    }

    /// The cell that takes a corner of cell `(i, j)` from it (corner 0 is
    /// the north-west one, then clockwise), if one does.
    ///
    /// The edge of a field is drawn along the sides of the cells, where
    /// the file has it, but not round their corners: a cell whose three
    /// neighbours around one of its corners are alike, and unlike it,
    /// leaves them that corner, the triangle between the corner and the
    /// middles of its two sides. An edge then runs at an angle where it
    /// would go in steps. The corner goes to the cell across it.
    pub fn cut_corner(&self, i: usize, j: usize, corner: usize) -> Option<(usize, usize)> {
        let east = matches!(corner, 1 | 2);
        let south = matches!(corner, 2 | 3);
        let ai = if east { i + 1 } else { i.checked_sub(1)? };
        let aj = if south { j + 1 } else { j.checked_sub(1)? };
        if i >= self.nx || j >= self.nz || ai >= self.nx || aj >= self.nz {
            return None;
        }
        let across = self.cover(ai, aj);
        (across != self.cover(i, j) && across == self.cover(ai, j) && across == self.cover(i, aj))
            .then_some((ai, aj))
    }

    /// The cell whose cover a point of the ground is drawn with: the one
    /// it is in, or the one that took the corner it is in.
    pub fn shown_at(&self, x: f32, z: f32) -> Option<(usize, usize)> {
        let (i, j) = self.cell_at(x, z)?;
        let tx = (x - self.x0) / self.cell - i as f32;
        let tz = (z - self.z0) / self.cell - j as f32;
        let corner = match (tx >= 0.5, tz >= 0.5) {
            (false, false) => 0,
            (true, false) => 1,
            (true, true) => 2,
            (false, true) => 3,
        };
        let from_corner = tx.min(1.0 - tx) + tz.min(1.0 - tz);
        Some(
            self.cut_corner(i, j, corner)
                .filter(|_| from_corner < 0.5)
                .unwrap_or((i, j)),
        )
    }

    /// What covers the ground at a point, as it is drawn.
    pub fn cover_at(&self, x: f32, z: f32) -> Option<Cover> {
        self.shown_at(x, z).map(|(i, j)| self.cover(i, j).0)
    }

    /// The height of the ground at a point: on the two triangles each cell
    /// is drawn with (split from its north-west to its south-east node),
    /// or each of its squares where it is cut finer near the road, so
    /// that what stands on the ground touches it. Beyond the grid, the
    /// height of its edge.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let (i, j, tx, tz) = self.within(x, z);
        self.fine_height(i, j, tx, tz)
            .unwrap_or_else(|| self.coarse_in(i, j, tx, tz))
    }

    /// The cell a point is drawn in (the edge's beyond the grid), and
    /// where in it, 0 to 1 each way.
    fn within(&self, x: f32, z: f32) -> (usize, usize, f32, f32) {
        let fx = ((x - self.x0) / self.cell).clamp(0.0, self.nx as f32 - 1e-3);
        let fz = ((z - self.z0) / self.cell).clamp(0.0, self.nz as f32 - 1e-3);
        let (i, j) = (fx as usize, fz as usize);
        (i, j, fx - i as f32, fz - j as f32)
    }

    /// The height of the grid's own ground, not cut finer.
    pub(crate) fn coarse(&self, x: f32, z: f32) -> f32 {
        let (i, j, tx, tz) = self.within(x, z);
        self.coarse_in(i, j, tx, tz)
    }

    fn coarse_in(&self, i: usize, j: usize, tx: f32, tz: f32) -> f32 {
        let (nw, ne) = (self.node(i, j), self.node(i + 1, j));
        let (sw, se) = (self.node(i, j + 1), self.node(i + 1, j + 1));
        if tx >= tz {
            // The triangle north-west, north-east, south-east.
            nw + (ne - nw) * tx + (se - ne) * tz
        } else {
            nw + (sw - nw) * tz + (se - sw) * tx
        }
    }
}

/// What lies beside the road at one of its points, strip after strip from
/// its edge outwards: where people walk, then where cars are parked. In
/// metres from the middle of the road. The strips share no ground, and
/// none is on the road, which is the rider's from edge to edge: whoever
/// puts something beside a road takes its place from here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beside {
    /// The edge of the road: half its width.
    pub edge: f32,
    /// Up to where a car may pull over to let somebody by: beside a
    /// single lane, a strip of verge that nobody walks on nor parks on;
    /// elsewhere, the edge of the road.
    pub pass: f32,
    /// Where people walk: from, to.
    pub walk: (f32, f32),
    /// How high above the road they walk: on a street's pavement, or a
    /// little lower than the road, on a shoulder that slopes away.
    pub raised: f32,
    /// Where a car may be parked, beside asphalt.
    pub park: Option<(f32, f32)>,
}

impl Beside {
    /// How wide the strip people walk on is, and the one cars are parked
    /// on, metres: a walker and a car fit theirs. And the one beside a
    /// single lane where a car pulls over: with two wheels on the road, a
    /// car fits it too.
    pub const WALK_M: f32 = 0.7;
    pub const PARK_M: f32 = 1.9;
    pub const PASS_M: f32 = 1.4;

    /// The middle of the strip people walk on.
    pub fn walked(&self) -> f32 {
        (self.walk.0 + self.walk.1) / 2.0
    }

    /// The middle of the strip cars are parked on, where there is one.
    pub fn parked(&self) -> Option<f32> {
        self.park.map(|(from, to)| (from + to) / 2.0)
    }
}

/// A building: what it is, how high its walls are (to the gutter), its
/// outline, and what is known of its looks (the file's `styles`).
#[derive(Debug, Clone, Deserialize)]
pub struct Building(pub u8, pub f32, pub Vec<[f32; 2]>, #[serde(skip)] pub Style);

/// What is known of a building's looks: in France, what the land
/// registry's files say, for about half the buildings. Nothing known is
/// `Style::default()`, and such a building is drawn as it always was.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Style {
    /// What its walls are made of: the main material, and another one
    /// (its quoins, the surrounds of its windows) or 0.
    pub walls: [u8; 2],
    /// What its roof is made of, 0 unknown.
    pub roof: u8,
    /// How many floors the registry counts, 0 unknown.
    pub floors: u8,
    /// The year it stood by, 0 unknown.
    pub year: u16,
    /// How high its roof rises above its gutter, metres.
    pub rise: Option<f32>,
    /// The colour of its roof as the orthophotos show it, put right:
    /// 0xRRGGBB.
    pub roof_color: Option<u32>,
    /// The shape of its roof as the LiDAR saw it.
    pub shape: Option<RoofShape>,
}

/// The shape of a roof, in the frame a house is built in: its longest
/// wall gives the way of its walls, and the long way is the longer of the
/// two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoofShape {
    Flat,
    /// Two slopes, the ridge the long way.
    Along,
    /// Two slopes, the ridge across.
    Across,
    /// Four slopes.
    Hipped,
}

impl RoofShape {
    /// As the file's `roof_shapes` says it: 0 to 3, anything else unknown.
    fn of(said: i32) -> Option<Self> {
        match said {
            0 => Some(Self::Flat),
            1 => Some(Self::Along),
            2 => Some(Self::Across),
            3 => Some(Self::Hipped),
            _ => None,
        }
    }
}

impl Style {
    pub const STONE: u8 = 1;
    pub const MILLSTONE: u8 = 2;
    pub const CONCRETE: u8 = 3;
    pub const BRICK: u8 = 4;
    pub const BLOCKS: u8 = 5;
    pub const WOOD: u8 = 6;
    /// Earth: the desert's houses, raw clay (a game before 0.76 knows
    /// nothing of it).
    pub const EARTH: u8 = 7;
    /// Basalt: a volcano's black stone (a game before 0.76 knows nothing
    /// of it).
    pub const BASALT: u8 = 8;
    pub const TILES: u8 = 1;
    pub const SLATE: u8 = 2;
    pub const METAL: u8 = 3;
    /// A roof terrace, flat.
    pub const TERRACE: u8 = 4;

    /// A style as the file writes it: [walls, roof, floors, year, rise],
    /// walls and roof the registry's two digits (a material each: "10" is
    /// stone alone, "14" stone and brick), rise in decimetres (-1: not
    /// known). Five numbers: games 0.30 read no more nor less, so what is
    /// known of a building later goes in a list of its own (`roofs`).
    fn of(said: &[i32]) -> Self {
        let at = |k: usize, unknown: i32| said.get(k).copied().unwrap_or(unknown);
        let digits = |code: i32| {
            let (a, b) = ((code / 10).clamp(0, 9) as u8, (code % 10).clamp(0, 9) as u8);
            if a == 0 {
                [b, 0]
            } else if b == a {
                [a, 0]
            } else {
                [a, b]
            }
        };
        Self {
            walls: digits(at(0, 0)),
            roof: digits(at(1, 0))[0],
            floors: at(2, 0).clamp(0, 30) as u8,
            year: at(3, 0).clamp(0, 2100) as u16,
            rise: (at(4, -1) >= 0).then(|| at(4, -1) as f32 / 10.0),
            roof_color: None,
            shape: None,
        }
    }

    /// Whether anything is known of it.
    pub fn known(&self) -> bool {
        *self != Self::default()
    }
}

impl Building {
    pub const HOUSE: u8 = 0;
    pub const BARN: u8 = 1;
    pub const CHURCH: u8 = 2;
    pub const CHAPEL: u8 = 3;
    pub const CASTLE: u8 = 4;
    pub const TOWER: u8 = 5;
    pub const SHED: u8 = 6;
    pub const GREENHOUSE: u8 = 7;
    pub const SILO: u8 = 8;
    /// A fort, a blockhouse, a casemate: of concrete, low and blind
    /// (older games draw it as a house).
    pub const BUNKER: u8 = 9;
}

/// A tree: where, how tall, and which kind.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Tree(pub f32, pub f32, pub f32, pub u8);

impl Tree {
    pub const BROADLEAF: u8 = 0;
    pub const CONIFER: u8 = 1;
    pub const HEDGE: u8 = 2;
    pub const ORCHARD: u8 = 3;
    pub const OLIVE: u8 = 4;
    /// A pine of the south, with a wide flat crown.
    pub const PINE: u8 = 5;
}

/// What species a tree is, where the forests' maps say (the BD Forêt in
/// France, the Mapa Forestal in Spain): a game draws each as it grows. A
/// tree's kind says whether it is a broadleaf, a conifer or a pine of the
/// south whatever its species, for the games that know no species.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Species {
    /// Not said: as its kind.
    #[default]
    Unknown,
    Oak,
    Beech,
    Chestnut,
    Poplar,
    Douglas,
    /// A fir or a spruce.
    Fir,
    ScotsPine,
    /// A black pine or a Corsican one.
    BlackPine,
    Larch,
    UmbrellaPine,
    AleppoPine,
    CorkOak,
    HolmOak,
    MaritimePine,
    /// The date palm of the desert's oases (its kind a pine's, for the
    /// games that know no palm).
    DatePalm,
}

impl Species {
    /// The species a file's number says (that of a species a game does
    /// not know yet: not said).
    pub fn of(said: u8) -> Self {
        use Species::*;
        const ALL: [Species; 16] = [
            Unknown,
            Oak,
            Beech,
            Chestnut,
            Poplar,
            Douglas,
            Fir,
            ScotsPine,
            BlackPine,
            Larch,
            UmbrellaPine,
            AleppoPine,
            CorkOak,
            HolmOak,
            MaritimePine,
            DatePalm,
        ];
        ALL.get(said as usize).copied().unwrap_or(Unknown)
    }

    /// Whether it keeps its leaves all winter (its needles, or the
    /// evergreen oaks of the south).
    pub fn evergreen(self) -> bool {
        !matches!(
            self,
            Species::Unknown
                | Species::Oak
                | Species::Beech
                | Species::Chestnut
                | Species::Poplar
                | Species::Larch
        )
    }
}

/// Another road than the route's, a path or a stream.
#[derive(Debug, Clone, Deserialize)]
pub struct Way {
    pub kind: u8,
    pub width: f32,
    pub points: Vec<[f32; 2]>,
    /// Its own heights, point by point, when it does not lie on the
    /// ground: a bridge.
    #[serde(default)]
    pub heights: Option<Vec<f32>>,
    /// How many lanes a road has, when the file says.
    #[serde(default)]
    pub lanes: Option<u8>,
    /// Which way a road is driven: 1 the way its points go, -1 against
    /// them, 0 both ways.
    #[serde(default)]
    pub oneway: i8,
    /// A street, between houses.
    #[serde(default)]
    pub street: bool,
    /// A street for people on foot: no cars.
    #[serde(default)]
    pub foot: bool,
    /// What it is made of, when the file says (`Surface`'s codes, as the
    /// route's): a track of stones, a path of asphalt. Unsaid, a road is
    /// asphalt, a track earth and a path a path.
    #[serde(default)]
    pub surface: Option<u8>,
    /// An aisle of a car park (`Route::car_parks`): drawn as its asphalt,
    /// with nothing beside it.
    #[serde(default)]
    pub parking: bool,
    /// How fast a car goes along it on average, km/h, when the file says.
    #[serde(default)]
    pub speed: Option<f32>,
}

impl Way {
    /// Whether it runs in a car park, or along its edge, over half its
    /// length and more: its aisle, where it is a road that serves it.
    pub fn runs_by(&self, outline: &[[f32; 2]]) -> bool {
        let reach = self.width / 2.0 + 1.0;
        let (mut all, mut by) = (0, 0);
        for pair in self.points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let pieces = (b[0] - a[0]).hypot(b[1] - a[1]).ceil().max(1.0) as usize;
            for k in 0..pieces {
                let t = (k as f32 + 0.5) / pieces as f32;
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                all += 1;
                by += usize::from(near::within_outline(outline, p, reach));
            }
        }
        all > 0 && by * 20 >= all * 11
    }

    /// What it is made of.
    pub fn surface(&self) -> Surface {
        match (self.surface, self.kind) {
            (Some(code), _) => Surface::from_code(code),
            (None, Way::TRACK) => Surface::Track,
            (None, Way::PATH) => Surface::Path,
            (None, _) => Surface::Paved,
        }
    }
}

/// A railway: its line, how many tracks it has, whether it is
/// electrified and whether its gauge is narrow; its own heights on a
/// bridge.
#[derive(Debug, Clone, Deserialize)]
pub struct Railway {
    pub points: Vec<[f32; 2]>,
    #[serde(default = "one")]
    pub tracks: u8,
    #[serde(default)]
    pub electric: bool,
    #[serde(default)]
    pub narrow: bool,
    #[serde(default)]
    pub heights: Option<Vec<f32>>,
}

fn one() -> u8 {
    1
}

impl Railway {
    /// How far apart the middles of two tracks are, metres.
    pub const TRACKS_APART_M: f32 = 4.0;

    /// Half the width of its ballast, where its sleepers lie: as the
    /// importer has it, which keeps trees this far and 1.5 m more away.
    pub fn half_width(&self) -> f32 {
        1.7 + f32::from(self.tracks.clamp(1, 4) - 1) * Self::TRACKS_APART_M / 2.0
    }

    /// How far apart the rails of a track are, metres.
    pub fn gauge(&self) -> f32 {
        if self.narrow { 1.0 } else { 1.435 }
    }
}

impl Way {
    pub const ROAD: u8 = 0;
    pub const MOTORWAY: u8 = 1;
    pub const TRACK: u8 = 2;
    pub const PATH: u8 = 3;
    pub const STREAM: u8 = 4;
}

/// A stretch of the route's road on a bridge, from a point of its line to
/// another, both on the deck: round the start of a loop when `to` comes
/// before `from`. What it is, where the file says: how it is built, its
/// name, how high its deck stands over the ground at most, metres.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Bridge {
    pub from: usize,
    pub to: usize,
    #[serde(default)]
    pub style: BridgeStyle,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub high: Option<f32>,
}

/// How a bridge is built: of concrete on piers, as a modern one is, or of
/// masonry arches, as an old one (an old railway's viaduct).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BridgeStyle {
    #[default]
    Plain,
    Arches,
    /// A road in the sky: slim piers, parapets of glass, neon along them
    /// (Lumenstadt's; a game before 0.76 draws it plain).
    Skyway,
    /// What a newer file says that this game does not know.
    #[serde(other)]
    Other,
}

impl Bridge {
    /// The points of a line of `count` that are on it, in order.
    pub fn points(&self, count: usize) -> impl Iterator<Item = usize> {
        stretch(self.from, self.to, count)
    }
}

/// A stretch of the route's road in a tunnel, from a point of its line to
/// another, both in it (its mouths): the ground over it is the hill's, and
/// nothing on the ground is near its road (`Line`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Tunnel {
    pub from: usize,
    pub to: usize,
}

impl Tunnel {
    /// The points of a line of `count` that are in it, in order.
    pub fn points(&self, count: usize) -> impl Iterator<Item = usize> {
        stretch(self.from, self.to, count)
    }
}

/// A stretch of the route's road on a greenway, a cycle path or a track
/// no car takes, from a point of its line to another: where cyclists ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Greenway {
    pub from: usize,
    pub to: usize,
}

impl Greenway {
    /// The points of a line of `count` that are on it, in order.
    pub fn points(&self, count: usize) -> impl Iterator<Item = usize> {
        stretch(self.from, self.to, count)
    }
}

/// The points from `from` to `to` of a line of `count`, round the start
/// of a loop when `to` comes before `from`.
fn stretch(from: usize, to: usize, count: usize) -> impl Iterator<Item = usize> {
    let length = if to >= from {
        to - from
    } else {
        to + count - from
    };
    (0..=length).map(move |k| (from + k) % count)
}

/// Something that stands out: `pylon`, `water_tower`, `steeple`, `cross`,
/// `chimney`, `antenna`, `lighthouse`, `wind_turbine` (its `height` its
/// hub's). A kind a game does not know is drawn as nothing.
#[derive(Debug, Clone, Deserialize)]
pub struct Landmark {
    pub kind: String,
    pub x: f32,
    pub z: f32,
    pub height: f32,
}

/// A tower of glass: its middle, its width and depth, metres, how high it
/// rises, how it is turned (radians) and its look (its glass and its
/// crown, `crates/game`'s `tower.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassTower {
    pub at: [f32; 2],
    pub width: f32,
    pub depth: f32,
    pub height: f32,
    pub turn: f32,
    pub look: u8,
}

/// What a point of interest by the road is (OpenStreetMap's, and what the
/// mapping agencies have of a village and of the road): what a newer file
/// says that this build does not know is `Other`, and drawn as nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoiKind {
    Bench,
    /// A picnic table.
    Picnic,
    /// Drinking water: a fountain.
    Water,
    Cafe,
    Restaurant,
    Bar,
    Bakery,
    Shop,
    /// A calvary: a cross of stone on steps.
    Calvary,
    /// A statue on its pedestal (of the Virgin, most often).
    Statue,
    /// A wash house.
    Lavoir,
    /// A war memorial.
    Memorial,
    /// The sign of a mountain pass: its name, its height (`number`).
    Col,
    /// A kilometre marker: the road's number (`name`), its own (`number`).
    Marker,
    /// The sign of a cycle route: its number (`name`, "V16").
    CycleRoute,
    /// The old tower of a transformer.
    Transformer,
    /// A town hall: its flags over its door.
    Townhall,
    /// Where the road comes into a town or a village (`name`), its sign;
    /// and where it leaves it, the same barred.
    Town,
    TownEnd,
    /// A bus stop: its pole and its name, a shelter where `number` is 1.
    BusStop,
    /// A fire hydrant, a red post.
    Hydrant,
    /// A post box, yellow, on its post.
    PostBox,
    /// A street's name (`name`) on a plate at its corner.
    Street,
    /// The name of a stream or a river (`name`) on its sign before the
    /// road crosses it.
    River,
    /// A regional or a national park (`name`), on its sign where the road
    /// comes into it.
    Park,
    /// A stud farm or a riding centre: nothing drawn, but the herds in the
    /// meadows around it are horses.
    Stables,
    /// A house dug into a cliff: its front at the foot of the rock.
    Troglodyte,
    #[serde(other)]
    Other,
}

/// A point of interest by the road: what it is, where, and the name of a
/// café, a restaurant, a bar or a shop, of a pass, a road or a cycle
/// route; and a pass's height or a marker's number.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Poi {
    pub kind: PoiKind,
    pub x: f32,
    pub z: f32,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub number: Option<u32>,
    /// What a shop sells, as its front shows it: `grocery`, `butcher`,
    /// `fashion`, `flowers`, `books`, `beauty`; `post`, `pharmacy`, `bank`
    /// (not shops, but with a front as they have); None, a shop like any.
    #[serde(default)]
    pub trade: Option<String>,
}

impl Poi {
    /// Whether it is somewhere people sit and eat or drink: a terrace.
    pub fn serves(&self) -> bool {
        matches!(
            self.kind,
            PoiKind::Cafe | PoiKind::Restaurant | PoiKind::Bar
        )
    }

    /// Whether it is in a building, behind a shop front.
    pub fn indoors(&self) -> bool {
        self.serves() || matches!(self.kind, PoiKind::Bakery | PoiKind::Shop)
    }

    /// Whether it is a sign for whoever rides the road, set on its verge.
    pub fn by_the_road(&self) -> bool {
        matches!(
            self.kind,
            PoiKind::Col
                | PoiKind::Marker
                | PoiKind::CycleRoute
                | PoiKind::Town
                | PoiKind::TownEnd
                | PoiKind::River
                | PoiKind::Park
        )
    }
}

/// What a pitch is for: what a newer file says that this build does not
/// know is `Other`, and drawn as nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PitchKind {
    Tennis,
    Football,
    #[serde(other)]
    Other,
}

/// A tennis court or a football pitch: its outline.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Pitch {
    pub kind: PitchKind,
    pub points: Vec<[f32; 2]>,
}

/// A roundabout near the road: the middle of its ring, the radius of the
/// ring's middle line and the ring's width, metres (the BD TOPO's
/// `Rond-point`, OpenStreetMap's `junction=roundabout`). Its ring is drawn
/// as its ways are; what stands in its middle and the roads that come into
/// it give way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Roundabout {
    pub middle: [f32; 2],
    pub radius: f32,
    pub width: f32,
}

/// What is painted on the route's road (OpenStreetMap's): a crossing's
/// stripes, a speed table's teeth, a hump's; what a newer file says that
/// this build does not know is `Other`, and painted as nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkingKind {
    Crossing,
    Table,
    Bump,
    #[serde(other)]
    Other,
}

/// Something painted across the route's road, `at` metres from its start.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Marking {
    pub kind: MarkingKind,
    pub at: f32,
}

/// A wall: its line, and whether it holds the ground up (a retaining
/// wall, as high as the step it holds and a little more).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Wall {
    pub points: Vec<[f32; 2]>,
    #[serde(default)]
    pub retaining: bool,
    /// The walls of a ruin: broken, low and high, with gaps.
    #[serde(default)]
    pub ruin: bool,
}

/// A fence near the road (OpenStreetMap's): its line, and what it is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Fence {
    pub points: Vec<[f32; 2]>,
    #[serde(default)]
    pub kind: FenceKind,
}

/// What a fence is: what a newer file says that this build does not know
/// is `Other`, and drawn as nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FenceKind {
    /// Wire or mesh on posts: what a fence is when nothing more is said.
    #[default]
    Wire,
    /// Wooden rails on posts.
    Rails,
    /// Pickets, or a palisade.
    Pickets,
    /// Metal railings.
    Railing,
    /// Solid boards or panels, higher than a man.
    Panel,
    #[serde(other)]
    Other,
}

/// A line of the distribution network near the road, medium or low
/// voltage (Enedis's in France, OpenStreetMap's minor lines in Spain), as
/// its supports in order: a pole at each of its points, but at those
/// `walls` names (their indices), where a low line is hooked to the wall
/// of a house.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PowerLine {
    pub kind: PowerKind,
    pub points: Vec<[f32; 2]>,
    #[serde(default)]
    pub walls: Vec<usize>,
}

impl PowerLine {
    /// Whether its support `k` is a hook on a wall, not a pole.
    pub fn on_wall(&self, k: usize) -> bool {
        self.walls.contains(&k)
    }
}

/// What a line of the distribution network is: what a newer file says
/// that this build does not know is `Other`, and drawn as nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerKind {
    /// Medium voltage (HTA, some 20 kV): three bare wires on a crossarm.
    Medium,
    /// Low voltage (BT): one twisted cable, black.
    Low,
    #[serde(other)]
    Other,
}

/// What is built at the water's edge or in it, near the road (the BD
/// TOPO's quays, pontoons, groynes, jetties, slipways and weirs;
/// OpenStreetMap's in Spain): its kind and its line.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Waterwork {
    pub kind: WaterworkKind,
    pub points: Vec<[f32; 2]>,
}

/// What a waterwork is: what a newer file says that this build does not
/// know is `Other`, and drawn as nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WaterworkKind {
    /// A quay's wall along the water.
    Quay,
    /// A pontoon or a landing stage: a deck of planks out over the water.
    Pontoon,
    /// A groyne down a beach into the sea: a row of wooden posts.
    Groyne,
    /// A jetty or a dyke: stone, wide, standing out of the water.
    Jetty,
    /// A slipway: a ramp of concrete down into the water.
    Slipway,
    /// A weir across a stream or a river, the water falling over it.
    Weir,
    #[serde(other)]
    Other,
}

impl WaterworkKind {
    /// How wide it is, metres.
    pub fn width(self) -> f32 {
        match self {
            WaterworkKind::Quay => 0.8,
            WaterworkKind::Pontoon => 2.0,
            WaterworkKind::Groyne => 0.3,
            WaterworkKind::Jetty => 4.0,
            WaterworkKind::Slipway => 4.0,
            WaterworkKind::Weir => 1.2,
            WaterworkKind::Other => 0.0,
        }
    }
}

/// An inhabited place around the route: its name, where, and how much of a
/// place it is (1 a town, 2 a village, more a hamlet, a locality).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Place {
    pub name: String,
    pub x: f32,
    pub z: f32,
    pub importance: u8,
}

/// A sign of the highway code by the route's road, or where another comes
/// into it (OpenStreetMap's): what it says, where, and a limit's speed
/// (`number`, km/h).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RoadSign {
    pub kind: RoadSignKind,
    pub x: f32,
    pub z: f32,
    #[serde(default)]
    pub number: Option<u32>,
}

/// What a road sign says: what a newer file says that this build does not
/// know is `Other`, and drawn as nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoadSignKind {
    Stop,
    GiveWay,
    /// Traffic lights.
    Lights,
    /// A speed limit that starts.
    Limit,
    School,
    #[serde(other)]
    Other,
}

/// A place the route enters: its name, and where along the route.
#[derive(Debug, Clone, Deserialize)]
pub struct Sign {
    pub at: f32,
    pub name: String,
}

#[derive(Deserialize)]
struct GridFile {
    x0: f32,
    z0: f32,
    cell: f32,
    nx: usize,
    nz: usize,
    heights: String,
    cover: String,
    detail: String,
    #[serde(default)]
    fine: Option<fine::FineFile>,
}

#[derive(Deserialize)]
struct File {
    format: u32,
    name: String,
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    climate: Climate,
    #[serde(default)]
    normals: Option<Normals>,
    #[serde(default)]
    country: Option<String>,
    /// A road made for a session (`corridor.rs`).
    #[serde(default)]
    session: bool,
    /// Where the snow lies in summer, metres above the sea.
    #[serde(default)]
    snowline: Option<f32>,
    /// A volcano's fumaroles, x and z.
    #[serde(default)]
    vents: Vec<[f32; 2]>,
    /// The hour a ride on it starts at, when it has one of its own.
    #[serde(default)]
    hour: Option<f32>,
    closed: bool,
    length: f32,
    #[serde(default)]
    climb: f32,
    base: f32,
    line: Vec<[f32; 3]>,
    /// The latitude and the longitude of each point of the line, degrees.
    #[serde(default)]
    geo: Option<Vec<[f64; 2]>>,
    /// From this point of the line on, this surface; paved where nothing
    /// is said.
    #[serde(default)]
    surfaces: Vec<(usize, u8)>,
    /// From this point of the line on, this kind of road (`Profile`); two
    /// lanes where nothing is said.
    #[serde(default)]
    profiles: Vec<(usize, u8)>,
    /// From this point of the line on, a carriageway this wide, metres; 0
    /// where nobody measured it.
    #[serde(default)]
    widths: Vec<(usize, f32)>,
    /// From this point of the line on, cars go this fast on average,
    /// km/h; 0 where nothing is said.
    #[serde(default)]
    speeds: Vec<(usize, f32)>,
    /// Where the road is on a bridge.
    #[serde(default)]
    bridges: Vec<Bridge>,
    /// Where it goes through a tunnel.
    #[serde(default)]
    tunnels: Vec<Tunnel>,
    /// Where it runs on a greenway.
    #[serde(default)]
    greenways: Vec<Greenway>,
    grid: GridFile,
    #[serde(default)]
    buildings: Vec<Building>,
    #[serde(default)]
    trees: Vec<Tree>,
    /// The species of each tree, in the order of `trees` (0: not said).
    #[serde(default)]
    tree_species: Vec<u8>,
    #[serde(default)]
    roads: Vec<Way>,
    #[serde(default)]
    landmarks: Vec<Landmark>,
    /// A city's towers of glass: x, z, width, depth, height, turn
    /// (radians), look.
    #[serde(default)]
    towers: Vec<[f32; 7]>,
    #[serde(default)]
    wires: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    wire_kv: Vec<u16>,
    #[serde(default)]
    power: Vec<PowerLine>,
    #[serde(default)]
    signs: Vec<Sign>,
    #[serde(default)]
    railways: Vec<Railway>,
    /// The outlines of the cemeteries.
    #[serde(default)]
    cemeteries: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    campsites: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    car_parks: Vec<Vec<[f32; 2]>>,
    /// What is known of each building's looks, building by building.
    #[serde(default)]
    styles: Vec<Vec<i32>>,
    /// The colour of each building's roof as the orthophotos show it,
    /// 0xRRGGBB (-1: not seen), building by building.
    #[serde(default)]
    roofs: Vec<i32>,
    /// The shape of each building's roof as the LiDAR saw it
    /// (`RoofShape::of`), building by building.
    #[serde(default)]
    roof_shapes: Vec<i32>,
    /// The points of interest by the road.
    #[serde(default)]
    pois: Vec<Poi>,
    /// The outlines of the outdoor pools.
    #[serde(default)]
    pools: Vec<Vec<[f32; 2]>>,
    #[serde(default)]
    walls: Vec<Wall>,
    #[serde(default)]
    waterworks: Vec<Waterwork>,
    #[serde(default)]
    places: Vec<Place>,
    #[serde(default)]
    road_signs: Vec<RoadSign>,
    #[serde(default)]
    fences: Vec<Fence>,
    #[serde(default)]
    pitches: Vec<Pitch>,
    #[serde(default)]
    markings: Vec<Marking>,
    /// The roundabouts: each its middle, radius and width.
    #[serde(default)]
    roundabouts: Vec<[f32; 4]>,
}

/// What a list of routes shows of one: read without the terrain, the trees
/// and the houses.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Summary {
    format: u32,
    pub name: String,
    #[serde(default)]
    pub country: Option<String>,
    pub closed: bool,
    /// Metres.
    pub length: f32,
    #[serde(default)]
    pub climb: f32,
    /// How many points its line has: counted, not kept.
    #[serde(default, rename = "line", deserialize_with = "counted")]
    points: usize,
    #[serde(default)]
    surfaces: Vec<(usize, u8)>,
}

impl Summary {
    /// How much of the road is off the asphalt, from 0 to 1.
    pub fn unpaved(&self) -> f32 {
        if self.points == 0 {
            return 0.0;
        }
        let unpaved = surfaces_along(self.points, &self.surfaces)
            .iter()
            .filter(|surface| **surface != Surface::Paved)
            .count();
        unpaved as f32 / self.points as f32
    }
}

/// How many things a list holds, read without keeping them.
fn counted<'de, D: serde::Deserializer<'de>>(list: D) -> Result<usize, D::Error> {
    struct Count;
    impl<'de> serde::de::Visitor<'de> for Count {
        type Value = usize;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a list")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<usize, A::Error> {
            let mut count = 0;
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
                count += 1;
            }
            Ok(count)
        }
    }
    list.deserialize_seq(Count)
}

/// What a route's file says of its road, and no more: read for a
/// route's overview, without its terrain, its trees or its houses.
#[derive(Deserialize)]
struct RoadFile {
    format: u32,
    #[serde(default)]
    normals: Option<Normals>,
    closed: bool,
    length: f32,
    #[serde(default)]
    climb: f32,
    base: f32,
    line: Vec<[f32; 3]>,
    #[serde(default)]
    surfaces: Vec<(usize, u8)>,
}

/// The road's surface at each point of its line, from what a file says.
fn surfaces_along(points: usize, said: &[(usize, u8)]) -> Vec<Surface> {
    let mut surfaces = vec![Surface::Paved; points];
    for (k, (from, code)) in said.iter().enumerate() {
        let to = said.get(k + 1).map_or(points, |next| next.0);
        for surface in surfaces.iter_mut().take(to).skip(*from) {
            *surface = Surface::from_code(*code);
        }
    }
    surfaces
}

/// How far the steepest climb is measured over, metres: the grade a rider
/// feels, not that of a few metres.
const STEEPEST_OVER_M: f32 = 100.0;

/// What a list of routes shows of one besides its name: its profile and
/// what it asks of the legs.
#[derive(Debug, Clone, PartialEq)]
pub struct Overview {
    /// Metres.
    pub length: f32,
    /// Metres climbed over the whole route.
    pub climb: f32,
    pub closed: bool,
    /// Points evenly along the road: metres from the start, altitude
    /// (metres above sea level), and the surface from there to the next.
    pub points: Vec<(f32, f32, Surface)>,
    /// Where each of them is, seen from above: `x` (east) and `z`
    /// (south), metres.
    pub plan: Vec<[f32; 2]>,
    /// The steepest climb over [`STEEPEST_OVER_M`] or so, rise over run.
    pub max_grade: f32,
    /// Metres off the asphalt.
    pub unpaved_m: f32,
    /// What the weather is like there month by month, when the file says.
    pub normals: Option<Normals>,
}

/// What the weather is like where a route is, month by month (January
/// first), as the nearest station of the national weather service says
/// over thirty years (in France, Météo-France's normals of 1991-2020; in
/// Catalonia, worked out from the daily readings of the Servei
/// Meteorològic de Catalunya over those years): the mean temperature at
/// the route's height, °C, the days with a millimetre of rain or more,
/// and, where the station says them, the means of the days' lowest and
/// highest temperatures (`low`, `high`, at the route's height too).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct Normals {
    #[serde(default)]
    pub station: String,
    pub temperature: Vec<f32>,
    pub rain_days: Vec<f32>,
    #[serde(default)]
    pub low: Vec<f32>,
    #[serde(default)]
    pub high: Vec<f32>,
}

impl Normals {
    /// Whether it says every month.
    fn whole(&self) -> bool {
        self.temperature.len() == 12 && self.rain_days.len() == 12
    }

    /// The same, its lows and highs let go unless it says all twelve of
    /// each.
    fn kept(mut self) -> Option<Self> {
        if self.low.len() != 12 || self.high.len() != 12 {
            self.low.clear();
            self.high.clear();
        }
        self.whole().then_some(self)
    }

    /// The mean temperature and the days of rain of a month, 1 to 12.
    pub fn month(&self, month: u32) -> Option<(f32, f32)> {
        let k = month.checked_sub(1)? as usize;
        Some((*self.temperature.get(k)?, *self.rain_days.get(k)?))
    }

    /// The means of the days' lowest and highest temperatures of a month,
    /// 1 to 12, where the file says them.
    pub fn range(&self, month: u32) -> Option<(f32, f32)> {
        let k = month.checked_sub(1)? as usize;
        Some((*self.low.get(k)?, *self.high.get(k)?))
    }
}

impl Overview {
    /// From a road's line (`x`, `z`, `y`, at an even spacing), with
    /// about `points` points.
    fn of_line(
        length: f32,
        climb: f32,
        closed: bool,
        base: f32,
        line: &[[f32; 3]],
        surfaces: &[Surface],
        points: usize,
    ) -> Self {
        let segments = if closed { line.len() } else { line.len() - 1 }.max(1);
        let step = length / segments as f32;
        let height = |k: usize| line[k.min(line.len() - 1)][2];
        let window = ((STEEPEST_OVER_M / step).round() as usize).clamp(1, line.len() - 1);
        let max_grade = (0..line.len().saturating_sub(window))
            .map(|k| (height(k + window) - height(k)) / (window as f32 * step))
            .fold(0.0, f32::max);
        let surface = |k: usize| surfaces.get(k).copied().unwrap_or_default();
        let unpaved_m = (0..segments)
            .filter(|k| surface(*k) != Surface::Paved)
            .count() as f32
            * step;
        let count = points.clamp(2, line.len());
        let taken: Vec<usize> = (0..count)
            .map(|i| i * (line.len() - 1) / (count - 1))
            .collect();
        let points = taken
            .iter()
            .map(|&k| (k as f32 * step, base + height(k), surface(k)))
            .collect();
        let plan = taken.iter().map(|&k| [line[k][0], line[k][1]]).collect();
        Self {
            length,
            climb,
            closed,
            points,
            plan,
            max_grade,
            unpaved_m,
            normals: None,
        }
    }

    /// A route's, with about `points` points.
    pub fn of(route: &Route, points: usize) -> Self {
        Self::of_line(
            route.length,
            route.climb,
            route.closed,
            route.base,
            &route.line,
            &route.surfaces,
            points,
        )
    }
}

/// Where a rider is on a route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Along {
    /// On the middle of the road.
    pub position: [f32; 3],
    /// The way the road goes, level: a unit vector on the ground plane.
    pub forward: [f32; 2],
    /// The slope: 0.05 climbs five metres in a hundred.
    pub grade: f32,
}

/// A route, ready to ride.
#[derive(Debug, Clone)]
pub struct Route {
    pub name: String,
    /// Whose data it is made of: to be shown with it.
    pub sources: Vec<String>,
    pub climate: Climate,
    /// What the weather is like there month by month, when the file says.
    pub normals: Option<Normals>,
    /// The code of the country it is in, when the file says.
    pub country: Option<String>,
    /// Where each point of the line is on Earth: latitude and longitude,
    /// degrees. None when the file does not say for every point.
    geo: Option<Vec<[f64; 2]>>,
    /// A road made for a session (`corridor.rs`): ridden alone, no board,
    /// no climb timed, no stars.
    pub session: bool,
    /// Above this height the ground lies under snow in summer, metres
    /// above the sea (lower the rest of the year): the mountains of
    /// Listenbourg's. None: as the season has it.
    pub snowline: Option<f32>,
    /// Where a volcano's fumaroles smoke, day and night, x and z.
    pub vents: Vec<[f32; 2]>,
    /// The hour a ride on it starts at, 0 to 24, when it has its own
    /// (Lumenstadt's, at night); the player may keep theirs.
    pub hour: Option<f32>,
    /// A loop: its end is its start, and laps add up.
    pub closed: bool,
    /// Metres.
    pub length: f32,
    /// Metres climbed over the whole route.
    pub climb: f32,
    /// The altitude of `y = 0`, metres above sea level.
    pub base: f32,
    /// The middle of the road, point after point at an even spacing:
    /// `x`, `z`, `y`.
    pub line: Vec<[f32; 3]>,
    /// What the road is made of from each point of the line to the next.
    pub surfaces: Vec<Surface>,
    /// What kind of road it is there, and how wide its carriageway was
    /// measured, metres (None: nobody did).
    pub profiles: Vec<Profile>,
    carriageways: Vec<Option<f32>>,
    /// How fast cars go at each point, km/h, where the file says.
    speeds: Vec<Option<f32>>,
    /// Half the width of the road at each point: the surface's, eased
    /// from one surface to the next.
    widths: Vec<f32>,
    /// Where the road is on a bridge: the stretches the file says that
    /// fit the line, and each point of the line, whether it is on one.
    pub bridges: Vec<Bridge>,
    decks: Vec<bool>,
    /// Where it goes through a tunnel, the same way.
    pub tunnels: Vec<Tunnel>,
    bores: Vec<bool>,
    /// Where it runs on a greenway, the same way.
    pub greenways: Vec<Greenway>,
    pub grid: Grid,
    pub buildings: Vec<Building>,
    pub trees: Vec<Tree>,
    /// The species of each tree where the file says it, in the order of
    /// `trees` (empty where it says none: see [`Route::species_of`]).
    pub species: Vec<Species>,
    pub ways: Vec<Way>,
    /// Where those ways open onto the road.
    pub mouths: Vec<Mouth>,
    pub landmarks: Vec<Landmark>,
    /// A city's towers of glass (Lumenstadt's).
    pub towers: Vec<GlassTower>,
    pub wires: Vec<Vec<[f32; 2]>>,
    /// The voltage of each of `wires`, kV, where the file says it (0
    /// where it does not): see [`Route::kv_of`].
    pub wire_kv: Vec<u16>,
    /// The distribution network's lines near the road (those this build
    /// knows).
    pub power: Vec<PowerLine>,
    pub signs: Vec<Sign>,
    pub railways: Vec<Railway>,
    /// The outlines of the cemeteries.
    pub cemeteries: Vec<Vec<[f32; 2]>>,
    /// The campsites near the road: their outlines, which the game fills
    /// with tents, caravans and mobile homes.
    pub campsites: Vec<Vec<[f32; 2]>>,
    /// The car parks near the road (the BD TOPO's, OpenStreetMap's in
    /// Spain): their outlines, which the game paves.
    pub car_parks: Vec<Vec<[f32; 2]>>,
    /// The points of interest by the road (those this build knows).
    pub pois: Vec<Poi>,
    /// The outlines of the outdoor pools.
    pub pools: Vec<Vec<[f32; 2]>>,
    pub walls: Vec<Wall>,
    /// The quays, pontoons, groynes, jetties, slipways and weirs (those
    /// this build knows).
    pub waterworks: Vec<Waterwork>,
    /// The inhabited places around, and the signs of the highway code
    /// OpenStreetMap knows by the road (those this build knows).
    pub places: Vec<Place>,
    pub road_signs: Vec<RoadSign>,
    /// The fences near the road (those this build knows).
    pub fences: Vec<Fence>,
    /// The tennis courts and the football pitches (those this build knows).
    pub pitches: Vec<Pitch>,
    /// What is painted across the road (those this build knows), along it.
    pub markings: Vec<Marking>,
    /// The roundabouts near the road.
    pub roundabouts: Vec<Roundabout>,
    /// The canals carried over a valley the route goes along or near
    /// (found as the route is read, `aqueduct.rs`).
    pub aqueducts: Vec<Aqueduct>,
    /// Each cell of the terrain, whether a railway on the ground runs
    /// through it or close by: no field, no animal there.
    railed: Vec<bool>,
    /// Each cell of the terrain, whether a waterwork stands in it or close
    /// by: no boat goes there.
    worked: Vec<bool>,
    /// The even ground of each car park, where it could be made
    /// (`fine::level`).
    levels: Vec<Option<fine::Level>>,
}

fn bytes(name: &str, text: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|e| format!("{name}: {e}"))
}

/// The cells of a route's terrain a railway on the ground runs through,
/// or within a couple of metres of.
fn railed(route: &Route) -> Vec<bool> {
    let lines = route
        .railways
        .iter()
        .filter(|rail| rail.heights.is_none())
        .map(|rail| (&rail.points[..], rail.half_width() + 2.0));
    cells_along(&route.grid, lines)
}

/// The cells of a route's terrain a waterwork stands in, or within a
/// couple of metres of.
fn worked(route: &Route) -> Vec<bool> {
    let lines = route
        .waterworks
        .iter()
        .map(|work| (&work.points[..], work.kind.width() / 2.0 + 2.0));
    cells_along(&route.grid, lines)
}

/// The cells of a grid that lines go through, or within their reach of.
fn cells_along<'a>(g: &Grid, lines: impl Iterator<Item = (&'a [[f32; 2]], f32)>) -> Vec<bool> {
    let mut marked = vec![false; g.nx * g.nz];
    for (points, reach) in lines {
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if length < 1e-3 {
                continue;
            }
            let (ux, uz) = ((b[0] - a[0]) / length, (b[1] - a[1]) / length);
            let steps = (length / 2.0).ceil() as usize;
            for s in 0..=steps {
                let t = length * s as f32 / steps as f32;
                for across in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let (x, z) = (
                        a[0] + ux * t - uz * across * reach,
                        a[1] + uz * t + ux * across * reach,
                    );
                    if let Some((i, j)) = g.cell_at(x, z) {
                        marked[j * g.nx + i] = true;
                    }
                }
            }
        }
    }
    marked
}

impl Route {
    /// Reads the few lines of a route file a list shows: megabytes of
    /// terrain are passed over, not built.
    pub fn summary(json: &str) -> Result<Summary, String> {
        let summary: Summary = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if summary.format != FORMAT {
            return Err(format!(
                "route format {}, this build reads {FORMAT}",
                summary.format
            ));
        }
        Ok(summary)
    }

    /// Reads what a route file says of its road, for an overview of
    /// about `points` points: megabytes of terrain are passed over.
    pub fn overview(json: &str, points: usize) -> Result<Overview, String> {
        let file: RoadFile = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if file.format != FORMAT {
            return Err(format!(
                "route format {}, this build reads {FORMAT}",
                file.format
            ));
        }
        if file.line.len() < 2 || file.length <= 0.0 {
            return Err("a route needs a line".to_string());
        }
        let surfaces = surfaces_along(file.line.len(), &file.surfaces);
        Ok(Overview {
            normals: file.normals.and_then(Normals::kept),
            ..Overview::of_line(
                file.length,
                file.climb,
                file.closed,
                file.base,
                &file.line,
                &surfaces,
                points,
            )
        })
    }

    /// Reads a route file.
    pub fn parse(json: &str) -> Result<Self, String> {
        let file: File = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if file.format != FORMAT {
            return Err(format!(
                "route format {}, this build reads {FORMAT}",
                file.format
            ));
        }
        if file.line.len() < 2 || file.length <= 0.0 {
            return Err("a route needs a line".to_string());
        }
        let g = file.grid;
        if g.nx == 0 || g.nz == 0 || g.cell <= 0.0 {
            return Err("a route needs a terrain".to_string());
        }
        let raw = bytes("heights", &g.heights)?;
        let (pairs, _) = raw.as_chunks::<2>();
        let heights: Vec<f32> = pairs
            .iter()
            .map(|pair| f32::from(i16::from_le_bytes(*pair)) / 10.0)
            .collect();
        let (cover, detail) = (bytes("cover", &g.cover)?, bytes("detail", &g.detail)?);
        if heights.len() != (g.nx + 1) * (g.nz + 1)
            || cover.len() != g.nx * g.nz
            || detail.len() != g.nx * g.nz
        {
            return Err("the terrain does not have the size it says".to_string());
        }
        let surfaces = surfaces_along(file.line.len(), &file.surfaces);
        // The same way for what kind of road it is, and how wide.
        let runs = |runs: &[(usize, f32)]| {
            let mut all = vec![0.0f32; file.line.len()];
            for (k, (from, value)) in runs.iter().enumerate() {
                let to = runs.get(k + 1).map_or(all.len(), |next| next.0);
                for slot in all.iter_mut().take(to).skip(*from) {
                    *slot = *value;
                }
            }
            all
        };
        let kinds: Vec<(usize, f32)> = file
            .profiles
            .iter()
            .map(|(from, code)| (*from, f32::from(*code)))
            .collect();
        let profiles: Vec<Profile> = runs(&kinds)
            .into_iter()
            .map(|code| Profile::from_code(code as u8))
            .collect();
        let carriageways: Vec<Option<f32>> = runs(&file.widths)
            .into_iter()
            .map(|width| (width > 0.0).then_some(width))
            .collect();
        let speeds: Vec<Option<f32>> = runs(&file.speeds)
            .into_iter()
            .map(|speed| (speed > 0.0).then_some(speed))
            .collect();
        // As wide as what it is made of, or as its kind of asphalt road;
        // and a road does not change width at a point: over a dozen
        // metres each way.
        let count = surfaces.len() as isize;
        let widths = (0..count)
            .map(|k| {
                let around = (-3..=3).map(|offset| {
                    let at = if file.closed {
                        (k + offset).rem_euclid(count)
                    } else {
                        (k + offset).clamp(0, count - 1)
                    } as usize;
                    match surfaces[at] {
                        Surface::Paved => profiles[at].half_width(carriageways[at]),
                        other => other.half_width(),
                    }
                });
                around.sum::<f32>() / 7.0
            })
            .collect();
        // A stretch on a bridge that does not fit the line is no stretch.
        let count = file.line.len();
        let bridges: Vec<Bridge> = file
            .bridges
            .into_iter()
            .filter(|b| b.from < count && b.to < count && (file.closed || b.from <= b.to))
            .collect();
        let mut decks = vec![false; count];
        for bridge in &bridges {
            for k in bridge.points(count) {
                decks[k] = true;
            }
        }
        let tunnels: Vec<Tunnel> = file
            .tunnels
            .into_iter()
            .filter(|t| t.from < count && t.to < count && (file.closed || t.from <= t.to))
            .filter(|t| t.points(count).all(|k| !decks[k]))
            .collect();
        let mut bores = vec![false; count];
        for tunnel in &tunnels {
            for k in tunnel.points(count) {
                bores[k] = true;
            }
        }
        let mut buildings = file.buildings;
        if file.styles.len() == buildings.len() {
            for (building, said) in buildings.iter_mut().zip(&file.styles) {
                building.3 = Style::of(said);
            }
        }
        if file.roofs.len() == buildings.len() {
            for (building, roof) in buildings.iter_mut().zip(&file.roofs) {
                building.3.roof_color = (0..=0xff_ffff).contains(roof).then_some(*roof as u32);
            }
        }
        if file.roof_shapes.len() == buildings.len() {
            for (building, shape) in buildings.iter_mut().zip(&file.roof_shapes) {
                building.3.shape = RoofShape::of(*shape);
            }
        }
        let mut route = Self {
            name: file.name,
            sources: file.sources,
            climate: file.climate,
            normals: file.normals.and_then(Normals::kept),
            country: file.country,
            geo: file.geo.filter(|geo| geo.len() == file.line.len()),
            session: file.session,
            snowline: file.snowline.filter(|h| h.is_finite()),
            hour: file.hour.filter(|h| (0.0..24.0).contains(h)),
            vents: file
                .vents
                .into_iter()
                .filter(|p| p.iter().all(|v| v.is_finite()))
                .collect(),
            closed: file.closed,
            length: file.length,
            climb: file.climb,
            base: file.base,
            line: file.line,
            surfaces,
            profiles,
            carriageways,
            speeds,
            widths,
            bridges,
            decks,
            tunnels,
            bores,
            greenways: file
                .greenways
                .into_iter()
                .filter(|g| g.from < count && g.to < count && (file.closed || g.from <= g.to))
                .collect(),
            grid: Grid {
                x0: g.x0,
                z0: g.z0,
                cell: g.cell,
                nx: g.nx,
                nz: g.nz,
                heights,
                cover,
                detail,
                fine: None,
            },
            buildings,
            species: if file.tree_species.len() == file.trees.len() {
                file.tree_species
                    .iter()
                    .map(|&said| Species::of(said))
                    .collect()
            } else {
                Vec::new()
            },
            trees: file.trees,
            ways: file.roads,
            mouths: Vec::new(),
            landmarks: file.landmarks,
            towers: file
                .towers
                .iter()
                .filter(|t| {
                    t.iter().all(|v| v.is_finite()) && t[2] > 1.0 && t[3] > 1.0 && t[4] > 1.0
                })
                .map(|t| GlassTower {
                    at: [t[0], t[1]],
                    width: t[2],
                    depth: t[3],
                    height: t[4],
                    turn: t[5],
                    look: t[6] as u8,
                })
                .collect(),
            wire_kv: file.wire_kv,
            power: file
                .power
                .into_iter()
                .filter(|line| line.kind != PowerKind::Other && line.points.len() >= 2)
                .collect(),
            wires: file.wires,
            signs: file.signs,
            railways: file
                .railways
                .into_iter()
                .filter(|rail| {
                    rail.points.len() >= 2
                        && rail
                            .heights
                            .as_ref()
                            .is_none_or(|h| h.len() == rail.points.len())
                })
                .collect(),
            cemeteries: file
                .cemeteries
                .into_iter()
                .filter(|ring| ring.len() >= 3)
                .collect(),
            campsites: file
                .campsites
                .into_iter()
                .filter(|ring| ring.len() >= 3)
                .collect(),
            car_parks: file
                .car_parks
                .into_iter()
                .filter(|ring| ring.len() >= 3)
                .collect(),
            pois: file
                .pois
                .into_iter()
                .filter(|poi| poi.kind != PoiKind::Other)
                .collect(),
            pools: file
                .pools
                .into_iter()
                .filter(|ring| ring.len() >= 3)
                .collect(),
            walls: file
                .walls
                .into_iter()
                .filter(|wall| wall.points.len() >= 2)
                .collect(),
            waterworks: file
                .waterworks
                .into_iter()
                .filter(|work| work.kind != WaterworkKind::Other && work.points.len() >= 2)
                .collect(),
            places: file.places,
            road_signs: file
                .road_signs
                .into_iter()
                .filter(|sign| sign.kind != RoadSignKind::Other)
                .collect(),
            fences: file
                .fences
                .into_iter()
                .filter(|fence| fence.kind != FenceKind::Other && fence.points.len() >= 2)
                .collect(),
            pitches: file
                .pitches
                .into_iter()
                .filter(|pitch| pitch.kind != PitchKind::Other && pitch.points.len() >= 3)
                .collect(),
            markings: file
                .markings
                .into_iter()
                .filter(|marking| marking.kind != MarkingKind::Other)
                .collect(),
            roundabouts: file
                .roundabouts
                .into_iter()
                .filter(|[_, _, radius, width]| {
                    *radius > 1.0 && *width > 0.0 && radius > &(width / 2.0)
                })
                .map(|[x, z, radius, width]| Roundabout {
                    middle: [x, z],
                    radius,
                    width,
                })
                .collect(),
            aqueducts: Vec::new(),
            railed: Vec::new(),
            worked: Vec::new(),
            levels: Vec::new(),
        };
        if let Some(fine) = &g.fine {
            route.grid.fine = Some(fine::Fine::read(fine, &route.grid)?);
            fine::carve(&mut route);
        }
        route.railed = railed(&route);
        route.worked = worked(&route);
        junction::tidy(&mut route);
        rounded::round(&mut route);
        tidy::decks(&mut route);
        aqueduct::aqueducts(&mut route);
        tidy::trees(&mut route);
        tidy::aisles(&mut route);
        route.mouths = junction::mouths(&route);
        fine::ramps(&mut route);
        fine::level(&mut route);
        Ok(route)
    }

    /// Makes the ground under its car parks even (`fine::level`): done as
    /// a route is read; again where its car parks are changed.
    pub fn level_car_parks(&mut self) {
        fine::level(self);
    }

    /// The even ground of car park `n`, where it could be made even.
    pub fn level_of(&self, n: usize) -> Option<&fine::Level> {
        self.levels.get(n)?.as_ref()
    }

    /// The distance between two points of the line.
    pub fn step(&self) -> f32 {
        let segments = if self.closed {
            self.line.len()
        } else {
            self.line.len() - 1
        };
        self.length / segments as f32
    }

    /// The point of the line after `index`, around the loop when closed.
    fn at(&self, index: usize) -> [f32; 3] {
        let last = self.line.len() - 1;
        if self.closed {
            self.line[index % self.line.len()]
        } else {
            self.line[index.min(last)]
        }
    }

    /// Where the road is `distance` metres from its start. A loop goes
    /// round; a route with two ends stops at its last point.
    pub fn along(&self, distance: f64) -> Along {
        let (index, t) = self.segment(distance);
        let (a, b) = (self.at(index), self.at(index + 1));
        let position = [
            a[0] + (b[0] - a[0]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[1] + (b[1] - a[1]) * t,
        ];
        // The direction and the slope: at each end of the segment, those of
        // the chord around that point; in between, a blend of the two. A
        // road turns and climbs smoothly, without a jolt at its points.
        let chord = |index: usize| {
            let before = self.at(if self.closed {
                index + self.line.len() - 1
            } else {
                index.saturating_sub(1)
            });
            let after = self.at(index + 1);
            let (dx, dz) = (after[0] - before[0], after[1] - before[1]);
            let run = (dx * dx + dz * dz).sqrt().max(1e-3);
            ([dx / run, dz / run], (after[2] - before[2]) / run)
        };
        let ((from, grade_from), (to, grade_to)) = (chord(index), chord(index + 1));
        let (fx, fz) = (
            from[0] + (to[0] - from[0]) * t,
            from[1] + (to[1] - from[1]) * t,
        );
        let norm = (fx * fx + fz * fz).sqrt().max(1e-3);
        Along {
            position,
            forward: [fx / norm, fz / norm],
            grade: grade_from + (grade_to - grade_from) * t,
        }
    }

    /// The segment of the line `distance` metres from the start is in, by
    /// its first point, and how far along it: from 0 to 1.
    fn segment(&self, distance: f64) -> (usize, f32) {
        let length = f64::from(self.length);
        let d = if self.closed {
            distance.rem_euclid(length)
        } else {
            distance.clamp(0.0, length)
        };
        let step = f64::from(self.step());
        let index = ((d / step) as usize).min(if self.closed {
            self.line.len() - 1
        } else {
            self.line.len() - 2
        });
        let t = ((d - index as f64 * step) / step).clamp(0.0, 1.0) as f32;
        (index, t)
    }

    /// What the road is made of `distance` metres from its start.
    pub fn surface(&self, distance: f64) -> Surface {
        self.surfaces[self.segment(distance).0]
    }

    /// Whether the road is a greenway `distance` metres from its start,
    /// where no car goes.
    pub fn greenway(&self, distance: f64) -> bool {
        self.on_greenway(self.segment(distance).0)
    }

    /// What kind of road it is `distance` metres from its start.
    pub fn profile(&self, distance: f64) -> Profile {
        self.profiles[self.segment(distance).0]
    }

    /// How fast cars go on average at a distance along the road, km/h,
    /// where the file says.
    pub fn speed_at(&self, distance: f64) -> Option<f32> {
        let index = self.segment(distance).0;
        self.speeds.get(index).copied().flatten()
    }

    /// How wide the carriageway was measured at a point of the line,
    /// metres, if somebody did.
    pub fn carriageway_at(&self, index: usize) -> Option<f32> {
        self.carriageways[index.min(self.carriageways.len() - 1)]
    }

    /// The voltage of power line `n` of `wires`, kV: 0 where the file does
    /// not say it.
    pub fn kv_of(&self, n: usize) -> u16 {
        self.wire_kv.get(n).copied().unwrap_or(0)
    }

    /// Half the width of the road at a point of the line.
    pub fn half_width_at(&self, index: usize) -> f32 {
        self.widths[if self.closed {
            index % self.widths.len()
        } else {
            index.min(self.widths.len() - 1)
        }]
    }

    /// Whether the road is a street at a point of the line: asphalt, with
    /// a kerb and a pavement on each side.
    pub fn street_at(&self, index: usize) -> bool {
        let index = index.min(self.profiles.len() - 1);
        self.profiles[index] == Profile::Street && self.surfaces[index] == Surface::Paved
    }

    /// Whether a railway on the ground runs through the cell of the
    /// terrain a point is in, or within a couple of metres of it.
    pub fn by_a_railway(&self, x: f32, z: f32) -> bool {
        self.grid
            .cell_at(x, z)
            .is_some_and(|(i, j)| self.railed.get(j * self.grid.nx + i) == Some(&true))
    }

    /// Whether a point is in a car park (`car_parks`).
    pub fn in_a_car_park(&self, x: f32, z: f32) -> bool {
        self.car_parks.iter().any(|ring| {
            let mut hit = false;
            for (k, a) in ring.iter().enumerate() {
                let b = ring[(k + 1) % ring.len()];
                if (a[1] <= z) != (b[1] <= z)
                    && x < a[0] + (z - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
                {
                    hit = !hit;
                }
            }
            hit
        })
    }

    /// The species of the `n`th tree (not said where the file says none).
    pub fn species_of(&self, n: usize) -> Species {
        self.species.get(n).copied().unwrap_or_default()
    }

    /// Whether a waterwork stands at a point, or within a couple of metres
    /// of it (as near as the cells of the terrain tell).
    pub fn by_the_works(&self, x: f32, z: f32) -> bool {
        self.grid
            .cell_at(x, z)
            .is_some_and(|(i, j)| self.worked.get(j * self.grid.nx + i) == Some(&true))
    }

    /// Whether a point of the line is on a bridge.
    pub fn on_bridge(&self, index: usize) -> bool {
        self.decks[if self.closed {
            index % self.decks.len()
        } else {
            index.min(self.decks.len() - 1)
        }]
    }

    /// Whether a point of the line is on one of its greenways, where no
    /// car goes (`greenways`).
    pub fn on_greenway(&self, index: usize) -> bool {
        let index = if self.closed {
            index % self.line.len().max(1)
        } else {
            index
        };
        self.greenways.iter().any(|g| {
            if g.from <= g.to {
                (g.from..=g.to).contains(&index)
            } else {
                index >= g.from || index <= g.to
            }
        })
    }

    /// Whether a point of the line is in a tunnel.
    pub fn in_tunnel(&self, index: usize) -> bool {
        self.bores[if self.closed {
            index % self.bores.len()
        } else {
            index.min(self.bores.len() - 1)
        }]
    }

    /// Half the width of a tunnel's bore at a point of the line, up to the
    /// face of its wall: the road and a walkway.
    pub fn bore_half_width_at(&self, index: usize) -> f32 {
        self.half_width_at(index) + TUNNEL_WALKWAY_M
    }

    /// Whether a point is where a tunnel's portal stands, or within
    /// `beyond` metres of it: at either of its mouths, as far along the
    /// road each way and across it as crates/game opens the ground there
    /// and stands the portal's block of stone and its apron
    /// (`tunnel::Mouth::block`, a square of the ground and a half each way
    /// of the face, the bore as wide as the importer keeps the hill over
    /// it, `TUNNEL_BESIDE_M`). The ground there is not where what stands on
    /// it would stand: a tree is never there (`tidy.rs`).
    pub fn at_a_portal(&self, x: f32, z: f32, beyond: f32) -> bool {
        let (count, g) = (self.line.len(), &self.grid);
        self.tunnels.iter().any(|tunnel| {
            let points: Vec<usize> = tunnel.points(count).collect();
            let [first, second, .., before, last] = points[..] else {
                return false;
            };
            [(first, second), (last, before)]
                .into_iter()
                .any(|(end, next)| {
                    let (p, q) = (self.line[end], self.line[next]);
                    let (ix, iz) = (q[0] - p[0], q[1] - p[1]);
                    let length = (ix * ix + iz * iz).sqrt();
                    if length < 1e-6 {
                        return false;
                    }
                    let (ix, iz) = (ix / length, iz / length);
                    let (dx, dz) = (x - p[0], z - p[1]);
                    let (along, across) = (dx * ix + dz * iz, dz * ix - dx * iz);
                    let square = g
                        .cell_at(p[0], p[1])
                        .map_or(g.cell, |(i, j)| g.cell / g.steps(i, j).max(1) as f32);
                    along.abs() <= 1.5 * square + 0.8 + beyond
                        && across.abs() <= TUNNEL_BESIDE_M + 0.75 * square + 1.25 + beyond
                })
        })
    }

    /// Half the width of a bridge's deck at a point of the line, up to the
    /// inner face of its parapet: the road, its kerb and its footway.
    pub fn deck_half_width_at(&self, index: usize) -> f32 {
        self.half_width_at(index) + FOOTWAY_M
    }

    /// How wide what lies between the road's edge and the country is at a
    /// point of the line. A shoulder: a third of half the road, no more
    /// than an asphalt road's. In a street, the kerb and the pavement; on
    /// a bridge, the kerb and the footway; in a tunnel, the kerb and the
    /// walkway up to the wall.
    pub fn shoulder_at(&self, index: usize) -> f32 {
        let half = self.half_width_at(index);
        if self.on_bridge(index) {
            FOOTWAY_M
        } else if self.in_tunnel(index) {
            TUNNEL_WALKWAY_M
        } else if self.street_at(index) {
            KERB_M + (WALLS_M - KERB_M - half).min(1.5)
        } else {
            (half * 0.33).clamp(0.3, SHOULDER_M)
        }
    }

    /// Whether the road is as wide, at a point of the line, as its kind
    /// there has it: not while it widens or narrows from one stretch to
    /// the next.
    pub fn settled(&self, index: usize) -> bool {
        let index = index.min(self.surfaces.len() - 1);
        (self.half_width_at(index) - self.nominal(index)).abs() < 0.02
    }

    /// Half the width the road has at a point of the line once it is
    /// what it is there: its surface's, or its kind of asphalt road's.
    fn nominal(&self, index: usize) -> f32 {
        match self.surfaces[index] {
            Surface::Paved => self.profiles[index].half_width(self.carriageways[index]),
            other => other.half_width(),
        }
    }

    /// Whether a way opens onto the road at a point of the line, on that
    /// side of it (1 on the right): no shoulder there, and no place to
    /// park or to stroll.
    pub fn in_mouth(&self, index: usize, side: f32) -> bool {
        self.mouths
            .iter()
            .any(|mouth| mouth.side == side && (mouth.points.0..=mouth.points.1).contains(&index))
    }

    /// What lies beside the road at a point of the line, on either side.
    /// On a bridge, its footway, and nowhere to park nor to pull over; in a
    /// tunnel, its walkway along the wall; on a greenway, nowhere to park
    /// (no car comes there).
    pub fn beside(&self, index: usize) -> Beside {
        let edge = self.half_width_at(index);
        if self.in_tunnel(index) {
            let walk = edge + (TUNNEL_WALKWAY_M - Beside::WALK_M) / 2.0;
            return Beside {
                edge,
                pass: edge,
                walk: (walk, walk + Beside::WALK_M),
                raised: 0.0,
                park: None,
            };
        }
        if self.on_bridge(index) {
            let walk = edge + KERB_M + 0.15;
            return Beside {
                edge,
                pass: edge,
                walk: (walk, walk + Beside::WALK_M),
                raised: PAVEMENT_UP_M,
                park: None,
            };
        }
        let at = index.min(self.surfaces.len() - 1);
        let paved = self.surfaces[at] == Surface::Paved;
        let street = self.street_at(index);
        // Beside a single lane, room first for a car that lets one by.
        let single = paved && self.profiles[at] == Profile::Single;
        let pass = edge + if single { Beside::PASS_M } else { 0.0 };
        let walk = (pass + 0.25, pass + 0.25 + Beside::WALK_M);
        // Cars beyond the walkers; in a street, beyond the pavement.
        let park =
            (walk.1 + 0.1).max(edge + self.shoulder_at(index) * f32::from(u8::from(street)) + 0.1);
        Beside {
            edge,
            pass,
            walk,
            raised: if street { PAVEMENT_UP_M } else { -0.05 },
            park: (paved && !self.on_greenway(index)).then_some((park, park + Beside::PARK_M)),
        }
    }

    /// Half the width of the road `distance` metres from its start.
    pub fn half_width(&self, distance: f64) -> f32 {
        let (index, t) = self.segment(distance);
        let (a, b) = (self.half_width_at(index), self.half_width_at(index + 1));
        a + (b - a) * t
    }

    /// The altitude of the road, metres above sea level.
    pub fn altitude(&self, distance: f64) -> f32 {
        self.base + self.along(distance).position[1]
    }

    /// The road's mean height above the sea, metres: that of its line's
    /// points, at an even spacing.
    pub fn mean_altitude(&self) -> f32 {
        let n = self.line.len().max(1) as f32;
        self.base + self.line.iter().map(|p| p[2]).sum::<f32>() / n
    }

    /// Where on Earth the road is `distance` metres from its start:
    /// latitude and longitude, degrees. None for a route that does not
    /// say where it is.
    pub fn position(&self, distance: f64) -> Option<(f64, f64)> {
        let geo = self.geo.as_ref()?;
        let (index, t) = self.segment(distance);
        let next = if self.closed {
            (index + 1) % geo.len()
        } else {
            (index + 1).min(geo.len() - 1)
        };
        let (a, b, t) = (geo[index], geo[next], f64::from(t));
        Some((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t))
    }

    /// The name of the place entered since `from`, if the stretch up to
    /// `to` (both in metres ridden, laps adding up) passes its sign.
    pub fn sign_between(&self, from: f64, to: f64) -> Option<&str> {
        let length = f64::from(self.length);
        self.signs.iter().find_map(|sign| {
            let at = f64::from(sign.at);
            let lap = if self.closed {
                ((from - at) / length).floor() + 1.0
            } else {
                0.0
            };
            let passed = at + lap * length;
            (passed > from && passed <= to).then_some(sign.name.as_str())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overview_says_the_profile_the_steepest_climb_and_the_stones() {
        // 400 m, a point every 4 m: flat for 200 m, then up 20 m over
        // 200 m (10 %), stones over the last 100 m.
        let line: Vec<String> = (0..=100)
            .map(|k| {
                let d = k as f32 * 4.0;
                format!("[{d},0,{}]", ((d - 200.0) / 10.0).max(0.0))
            })
            .collect();
        let json = format!(
            r#"{{"format":1,"name":"Côte","closed":false,"length":400,"climb":20,"base":100,
               "line":[{}],"surfaces":[[75,1]],"grid":{{}},"trees":[[1,2,3,4]]}}"#,
            line.join(",")
        );
        let o = Route::overview(&json, 11).unwrap();
        assert_eq!(o.points.len(), 11);
        assert_eq!(o.points[0], (0.0, 100.0, Surface::Paved));
        assert_eq!(o.points[10], (400.0, 120.0, Surface::Gravel));
        assert!((o.max_grade - 0.1).abs() < 1e-4, "{}", o.max_grade);
        assert_eq!(o.unpaved_m, 100.0);
        assert_eq!((o.length, o.climb, o.closed), (400.0, 20.0, false));
        // Seen from above: where each of those points is.
        assert_eq!(o.plan.len(), 11);
        assert_eq!((o.plan[0], o.plan[10]), ([0.0, 0.0], [400.0, 0.0]));
        // A list says how much of it is off the asphalt: 26 points of 101.
        let summary = Route::summary(&json).unwrap();
        assert!((summary.unpaved() - 26.0 / 101.0).abs() < 1e-6);
        // A file of another format is not one this build reads.
        assert!(Route::overview(&json.replace("\"format\":1", "\"format\":2"), 11).is_err());
    }

    /// A square loop of 400 m on a 100 m grid that climbs towards the
    /// east: 10 m every 100 m.
    fn square() -> Route {
        square_with("", "[[5.5,16,12.5,1]]")
    }

    /// The same with other trees, and something more said in the file. Its
    /// south-east cell, beyond the loop, is a pond.
    fn square_with(more: &str, trees: &str) -> Route {
        square_of(
            more,
            trees,
            r#"{"kind":2,"width":3,"points":[[0,0],[15,15]]},{"kind":0,"width":5,"points":[[0,0],[9,0]],"heights":[1,2]}"#,
            0.0,
        )
    }

    /// The square with its road on the ground (which is ten metres higher
    /// than the square's own line), and these ways: to see how they meet.
    fn crossroads(ways: &str) -> Route {
        square_of("", "[]", ways, 10.0)
    }

    /// The same again, with other ways than a track and a bridge, and its
    /// road `lift` metres higher.
    fn square_of(more: &str, trees: &str, ways: &str, lift: f32) -> Route {
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let (nx, nz) = (3usize, 3usize);
        let mut heights = Vec::new();
        for _j in 0..=nz {
            for i in 0..=nx {
                heights.extend_from_slice(&((i * 100) as i16).to_le_bytes());
            }
        }
        let mut line = Vec::new();
        for k in 0..100 {
            let d = k as f32 * 4.0;
            let (x, z) = match k / 25 {
                0 => (d, 0.0),
                1 => (100.0, d - 100.0),
                2 => (300.0 - d, 100.0),
                _ => (0.0, 400.0 - d),
            };
            line.push(format!("[{x},{z},{}]", x / 10.0 + lift));
        }
        let mut cover = vec![0u8; nx * nz];
        cover[4] = 1;
        cover[8] = 4;
        let mut detail = vec![0u8; nx * nz];
        detail[4] = (7 << 4) | 2;
        let json = format!(
            r#"{{"format":1,"name":"Carré",{more}"closed":true,"length":400,"climb":10,"base":50,
               "line":[{}],
               "grid":{{"x0":-100,"z0":-100,"cell":100,"nx":{nx},"nz":{nz},"heights":"{}","cover":"{}","detail":"{}"}},
               "buildings":[[2,9.5,[[0,0],[10,0],[10,6],[0,6]]]],
               "trees":{trees},
               "roads":[{ways}],
               "landmarks":[{{"kind":"pylon","x":1,"z":2,"height":27.5}}],
               "wires":[[[0,0],[100,0]]],
               "signs":[{{"at":120,"name":"Le Bourg"}}]}}"#,
            line.join(","),
            encode(&heights),
            encode(&cover),
            encode(&detail),
        );
        Route::parse(&json).unwrap()
    }

    #[test]
    fn the_ground_is_covered_where_the_file_says() {
        // The square's middle cell is a field in the grass, 100 m wide
        // from 0 to 100 each way: it is one where the file has it, not
        // half a cell away, and its corners are the grass's, but for the
        // one that points at the pond: grass on two sides and water
        // across is no reason to cut it.
        let grid = square().grid;
        assert_eq!(grid.cover_at(50.0, 50.0), Some(Cover::Crop));
        assert_eq!(grid.cover_at(2.0, 50.0), Some(Cover::Crop));
        assert_eq!(grid.cover_at(98.0, 50.0), Some(Cover::Crop));
        assert_eq!(grid.cover_at(-2.0, 50.0), Some(Cover::Grass));
        assert_eq!(grid.cover_at(102.0, 50.0), Some(Cover::Grass));
        for (x, z) in [(10.0, 10.0), (90.0, 10.0), (10.0, 90.0)] {
            assert_eq!(grid.cover_at(x, z), Some(Cover::Grass), "{x}, {z}");
        }
        assert_eq!(grid.cover_at(90.0, 90.0), Some(Cover::Crop));
        assert_eq!(grid.cover_at(150.0, 150.0), Some(Cover::Water));
        // The middles of its sides stay the field's, and nothing is cut
        // from the cells around: none has three neighbours alike that way.
        assert_eq!(grid.cover_at(50.0, 10.0), Some(Cover::Crop));
        assert_eq!(grid.shown_at(-10.0, 10.0), Some((0, 1)));
        assert_eq!(grid.cover_at(1000.0, 0.0), None);

        // A wood in the corner of a pond: the pond takes the corner that
        // points into it, and no other.
        let pond = Grid {
            x0: 0.0,
            z0: 0.0,
            cell: 10.0,
            nx: 2,
            nz: 2,
            heights: vec![0.0; 9],
            cover: vec![4, 4, 4, 3],
            detail: vec![0; 4],
            fine: None,
        };
        assert_eq!(pond.cut_corner(1, 1, 0), Some((0, 0)));
        assert_eq!(
            (1..4).find_map(|corner| pond.cut_corner(1, 1, corner)),
            None
        );
        assert_eq!(pond.cover_at(12.0, 12.0), Some(Cover::Water));
        assert_eq!(pond.cover_at(15.0, 15.0), Some(Cover::Forest));
        assert_eq!(pond.cover_at(18.0, 12.0), Some(Cover::Forest));
        // Two parcels of the same cover are two parcels.
        let mut parcels = pond.clone();
        parcels.cover = vec![1, 1, 1, 1];
        parcels.detail = vec![0x10, 0x10, 0x10, 0x20];
        assert_eq!(parcels.cut_corner(1, 1, 0), Some((0, 0)));
    }

    #[test]
    fn a_route_says_what_kind_of_road_it_is() {
        // Two lanes for forty points, a street for thirty, then a single
        // lane; measured six metres wide, then five, then not at all.
        let route = square_of(
            r#""profiles":[[0,0],[40,2],[70,1]],"widths":[[0,6.0],[40,5.0],[70,0]],"#,
            "[]",
            r#"{"kind":0,"width":5,"points":[[50,-40],[50,-20]],"lanes":1,"oneway":-1,"street":true},
               {"kind":0,"width":4,"points":[[70,-40],[70,-20]],"foot":true},
               {"kind":2,"width":3,"points":[[90,-40],[90,-20]]}"#,
            0.0,
        );
        assert_eq!(route.profiles[0], Profile::Lined);
        assert_eq!(route.profiles[39], Profile::Lined);
        assert_eq!(route.profiles[40], Profile::Street);
        assert_eq!(route.profiles[70], Profile::Single);
        assert_eq!(route.profiles[99], Profile::Single);
        assert_eq!(route.profile(100.0), Profile::Lined);
        assert_eq!(route.profile(200.0), Profile::Street);
        assert_eq!(route.profile(399.0), Profile::Single);
        assert_eq!(route.carriageway_at(0), Some(6.0));
        assert_eq!(route.carriageway_at(55), Some(5.0));
        assert_eq!(route.carriageway_at(80), None);
        // It is as wide as it was measured, though no wider than the
        // country was cleared for; a single lane nobody measured is 3.5 m;
        // and it widens and narrows over a few points.
        assert_eq!(route.half_width_at(20), ROAD_HALF_WIDTH);
        assert!((route.half_width_at(55) - 2.5).abs() < 1e-4);
        assert!((route.half_width_at(85) - 1.75).abs() < 1e-4);
        assert!(route.settled(20) && route.settled(55) && route.settled(85));
        let narrowing = route.half_width_at(70);
        assert!(narrowing < 2.5 && narrowing > 1.75 && !route.settled(70));
        // The street has its kerbs and pavements, up to where walls may
        // stand; people walk on them, and cars are parked beyond.
        assert!(route.street_at(55) && !route.street_at(20) && !route.street_at(85));
        assert!((route.shoulder_at(55) - (WALLS_M - 2.5)).abs() < 1e-4);
        assert_eq!(route.shoulder_at(20), SHOULDER_M);
        let (street, country) = (route.beside(55), route.beside(20));
        assert_eq!((street.raised, country.raised), (PAVEMENT_UP_M, -0.05));
        assert!(
            street.walk.0 > street.edge + KERB_M
                && street.walk.1 < street.edge + route.shoulder_at(55)
        );
        assert!(street.park.unwrap().0 > street.edge + route.shoulder_at(55));
        // Beside the single lane, a strip to pull over on comes first.
        let lane = route.beside(85);
        assert_eq!((street.pass, country.pass), (street.edge, country.edge));
        assert!((lane.pass - lane.edge - Beside::PASS_M).abs() < 1e-6 && lane.walk.0 > lane.pass);
        assert!((country.park.unwrap().0 - (country.walk.1 + 0.1)).abs() < 1e-6);
        // And of the other roads, what the file knows.
        let street = &route.ways[0];
        assert_eq!(
            (street.lanes, street.oneway, street.street, street.foot),
            (Some(1), -1, true, false)
        );
        assert!(route.ways[1].foot && !route.ways[1].street);
        let track = &route.ways[2];
        assert_eq!(
            (track.lanes, track.oneway, track.street, track.foot),
            (None, 0, false, false)
        );
    }

    #[test]
    fn a_file_says_its_lines_voltage_and_its_distribution_network() {
        // Said nothing: as before.
        let before = square();
        assert!(before.wire_kv.is_empty() && before.power.is_empty());
        assert_eq!(before.kv_of(0), 0);
        let route = square_with(
            r#""wire_kv":[63],"power":[{"kind":"medium","points":[[0,0],[40,0]]},{"kind":"low","points":[[0,5],[8,5],[12,5]],"walls":[1,2]},{"kind":"hvdc","points":[[0,0],[1,1]]},{"kind":"low","points":[[3,3]]}],"#,
            "[]",
        );
        assert_eq!((route.kv_of(0), route.kv_of(7)), (63, 0));
        // What this build does not know, and a line of one support, are
        // let go.
        assert_eq!(route.power.len(), 2);
        assert_eq!(route.power[0].kind, PowerKind::Medium);
        let low = &route.power[1];
        assert_eq!(low.kind, PowerKind::Low);
        assert!(!low.on_wall(0) && low.on_wall(1) && low.on_wall(2));
    }

    #[test]
    fn a_file_that_says_nothing_of_its_road_has_two_lanes() {
        // As every file did before this was said: nothing changes for it.
        let route = square();
        assert!(route.profiles.iter().all(|kind| *kind == Profile::Lined));
        assert_eq!(route.profiles.len(), route.line.len());
        assert!((0..route.line.len()).all(|index| route.carriageway_at(index).is_none()));
        // Nor for a kind of road this build has never heard of.
        let newer = square_with(r#""profiles":[[0,9],[50,1]],"#, "[]");
        assert_eq!(newer.profiles[10], Profile::Lined);
        assert_eq!(newer.profiles[60], Profile::Single);
    }

    #[test]
    fn a_side_road_that_ends_on_the_road_is_a_mouth() {
        // The square's first side runs east along z = 0. A road five
        // metres wide comes down to it from the north, at x = 50, and ends
        // on its middle.
        let route = crossroads(r#"{"kind":0,"width":5,"points":[[50,-40],[50,0]]}"#);
        let [mouth] = &route.mouths[..] else {
            panic!("{:?}", route.mouths)
        };
        // On the left of a road that goes east, at its edge.
        assert_eq!((mouth.way, mouth.side, mouth.across), (0, -1.0, None));
        assert!((mouth.at[0] - 50.0).abs() < 1e-2 && (mouth.at[1] + ROAD_HALF_WIDTH).abs() < 1e-2);
        assert!(mouth.away[0].abs() < 1e-3 && (mouth.away[1] + 1.0).abs() < 1e-3);
        // Its own band stops beyond the shoulder; the edge of the road is
        // open for its width and its flare, in whole steps of the line.
        assert!((mouth.throat[1] + ROAD_HALF_WIDTH + SHOULDER_M + 0.6).abs() < 1e-2);
        assert_eq!(mouth.points, (11, 14));
        assert!(route.in_mouth(12, -1.0) && route.in_mouth(14, -1.0));
        assert!(!route.in_mouth(12, 1.0) && !route.in_mouth(15, -1.0));
        // A path that ends there opens less of the shoulder.
        let path = crossroads(r#"{"kind":3,"width":1.2,"points":[[50,-40],[50,0]]}"#);
        assert_eq!(path.mouths[0].points, (12, 13));
        assert!((path.mouths[0].throat[1] + ROAD_HALF_WIDTH + SHOULDER_M).abs() < 1e-2);
    }

    #[test]
    fn a_way_that_comes_in_aslant_opens_all_the_edge_its_band_takes() {
        // A road five metres wide comes down aslant from the north-west
        // to a junction three and a half metres off the middle of the
        // square's first side, at x = 48, from where it is carried to the
        // road the shortest way. Between the road's edge and where its own
        // band stops, its band takes far more of the edge than the last
        // metres say, and all of it is open (no pavement nor shoulder
        // across it).
        let route = crossroads(r#"{"kind":0,"width":5,"points":[[10,-12],[48,-3.5]]}"#);
        let [mouth] = &route.mouths[..] else {
            panic!("{:?}", route.mouths)
        };
        let (from, to) = (mouth.points.0 as f32 * 4.0, mouth.points.1 as f32 * 4.0);
        let beyond = ROAD_HALF_WIDTH + route.shoulder_at(mouth.index) + 0.6;
        let (a, b) = ([10.0f32, -12.0f32], [48.0f32, -3.5f32]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        let across = [-(b[1] - a[1]) / length * 2.5, (b[0] - a[0]) / length * 2.5];
        for t in 0..=200 {
            let t = t as f32 / 200.0;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            for side in [-1.0, 1.0] {
                let (x, z) = (p[0] + across[0] * side, p[1] + across[1] * side);
                if z < -ROAD_HALF_WIDTH && z > -beyond {
                    assert!(from <= x && x <= to, "{x} {z}: {from}..{to}");
                }
            }
        }
    }

    #[test]
    fn a_stub_that_stops_short_is_carried_to_the_road() {
        // Cut by an import eight metres from the middle of the road, and
        // heading for it: it is carried on, and opens onto the road.
        let route = crossroads(r#"{"kind":0,"width":5,"points":[[50,-40],[50,-8]]}"#);
        let end = route.ways[0].points.last().unwrap();
        assert!(end[1] > -ROAD_HALF_WIDTH && end[1] < 0.0, "{end:?}");
        assert_eq!(route.mouths.len(), 1);
        // One that ends where another way starts is not short of anything.
        let joined = crossroads(
            r#"{"kind":0,"width":5,"points":[[50,-40],[50,-8]]},{"kind":2,"width":3,"points":[[50,-8],[80,-30]]}"#,
        );
        assert_eq!(joined.ways[0].points.len(), 2);
        assert!(joined.mouths.is_empty());
    }

    #[test]
    fn the_ways_that_meet_at_a_corner_of_the_route_open_onto_it() {
        // The route goes east and turns south at (100, 0). The data turn
        // at (104, -4), where the street that goes on east and a track
        // that goes north both start: the route's line cuts the corner
        // nearly six metres from them, and nothing else joins them to the
        // road. Both are carried to it, and open onto it.
        let route = crossroads(
            r#"{"kind":0,"width":5,"points":[[104,-4],[140,-4]]},{"kind":2,"width":3,"points":[[104,-4],[108,-40]]}"#,
        );
        for way in &route.ways {
            let first = way.points[0];
            assert!(first[0] <= 101.0 && first[1] >= -1.0, "{first:?}");
            // On by the corner where the data turn, rounded.
            let by = |p: &[f32; 2]| (p[0] - 104.0).hypot(p[1] + 4.0);
            assert!(
                way.points[1..].iter().any(|p| by(p) < 1.5),
                "{:?}",
                way.points
            );
        }
        let mut opening: Vec<usize> = route.mouths.iter().map(|mouth| mouth.way).collect();
        opening.sort();
        assert_eq!(opening, [0, 1], "{:?}", route.mouths);
        // Two pieces of a way that runs beside the road and meet there are
        // left alone, and so is a track that starts where a street that
        // reaches the road by itself ends.
        let beside = crossroads(
            r#"{"kind":0,"width":5,"points":[[20,-7],[50,-7]]},{"kind":0,"width":5,"points":[[50,-7],[80,-7]]}"#,
        );
        assert_eq!(beside.ways[0].points, [[20.0, -7.0], [50.0, -7.0]]);
        assert_eq!(beside.ways[1].points, [[50.0, -7.0], [80.0, -7.0]]);
        assert!(beside.mouths.is_empty());
        let reached = crossroads(
            r#"{"kind":0,"width":5,"points":[[44,0],[50,-7]]},{"kind":2,"width":3,"points":[[50,-7],[30,-40]]}"#,
        );
        assert_eq!(reached.ways[1].points, [[50.0, -7.0], [30.0, -40.0]]);
        assert_eq!(reached.mouths.len(), 1);
    }

    #[test]
    fn the_street_the_route_turns_off_opens_onto_it() {
        // The route goes east and turns south at (100, 0); the street it
        // came along goes on east, three metres off the middle of the road
        // as the data have it, and stops five metres from the corner,
        // where the import cut it. Straight on it would run beside the road
        // for ever: it joins it the shortest way, and opens onto it (no
        // pavement across it).
        let route = crossroads(r#"{"kind":0,"width":5,"points":[[130,-3],[104,-3]]}"#);
        let end = route.ways[0].points.last().unwrap();
        assert!(end[0] <= 101.0 && end[1].abs() <= 1.0, "{end:?}");
        assert_eq!(route.mouths.len(), 1, "{:?}", route.mouths);
        // Further than that from the road, it is another street.
        let far = crossroads(r#"{"kind":0,"width":5,"points":[[130,-9],[106,-9]]}"#);
        assert_eq!(far.ways[0].points.len(), 2);
        assert!(far.mouths.is_empty());
    }

    #[test]
    fn a_way_that_crosses_makes_a_mouth_on_each_side() {
        let route = crossroads(r#"{"kind":2,"width":3,"points":[[30,-30],[30,30]]}"#);
        let [north, south] = &route.mouths[..] else {
            panic!("{:?}", route.mouths)
        };
        assert_eq!((north.side, south.side), (-1.0, 1.0));
        assert_eq!((north.across, south.across), (Some(1), Some(0)));
        assert!(north.at[1] < 0.0 && south.at[1] > 0.0);
        // One that only brushes the edge of the road opens nothing.
        let brushing = crossroads(r#"{"kind":2,"width":3,"points":[[20,-12],[40,-2],[60,-12]]}"#);
        assert!(brushing.mouths.is_empty(), "{:?}", brushing.mouths);
    }

    #[test]
    fn a_bridge_is_no_mouth() {
        // Its own heights: it passes over the road, and joins nothing.
        let route =
            crossroads(r#"{"kind":0,"width":5,"points":[[50,-40],[50,40]],"heights":[12,12]}"#);
        assert!(route.mouths.is_empty());
        assert_eq!(route.ways.len(), 1);
    }

    #[test]
    fn a_piece_of_the_riders_own_road_is_not_another_road() {
        // Twenty metres of the road itself, as the data has them, a little
        // off its middle: older files hold such pieces. A road that runs
        // nine metres beside it is another road, and is left alone.
        let route = crossroads(
            r#"{"kind":0,"width":6,"points":[[20,0.5],[40,0.5]]},{"kind":0,"width":4,"points":[[10,-9],[90,-9]]}"#,
        );
        assert_eq!(route.ways.len(), 1);
        assert_eq!(route.ways[0].points, [[10.0, -9.0], [90.0, -9.0]]);
        assert!(route.mouths.is_empty());
    }

    #[test]
    fn the_strips_beside_a_road_never_overlap() {
        // Whatever the road is made of and however wide: its edge, then
        // people, then parked cars, each on their own ground.
        for code in 0..4 {
            let route = square_with(&format!(r#""surfaces":[[0,0],[40,{code}]],"#), "[]");
            for index in 0..route.line.len() {
                let beside = route.beside(index);
                assert_eq!(beside.edge, route.half_width_at(index));
                assert!(beside.edge <= beside.pass && beside.pass < beside.walk.0);
                assert!(beside.walk.0 < beside.walk.1);
                assert!((beside.walk.0..beside.walk.1).contains(&beside.walked()));
                if let Some(park) = beside.park {
                    assert!(beside.walk.1 < park.0 && park.0 < park.1);
                    assert_eq!(route.surfaces[index], Surface::Paved);
                }
                assert_eq!(
                    beside.park.is_some(),
                    route.surfaces[index] == Surface::Paved
                );
            }
        }
    }

    #[test]
    fn a_route_says_where_its_bridges_are() {
        // The square's loop is on a bridge from its 10th point to its 20th
        // and round its start, from the 95th to the 3rd; what the file says
        // more of a bridge is let be, and a bridge past the end of the line
        // is none.
        let route = square_with(
            r#""bridges":[{"from":10,"to":20,"kind":"stone"},{"from":95,"to":3},{"from":99,"to":120}],"#,
            "[]",
        );
        let spans: Vec<(usize, usize)> = route.bridges.iter().map(|b| (b.from, b.to)).collect();
        assert_eq!(spans, [(10, 20), (95, 3)]);
        // A bridge says nothing more of itself: a plain one, no name.
        assert_eq!(route.bridges[0].style, BridgeStyle::Plain);
        assert_eq!(route.bridges[0].name, None);
        let on: Vec<usize> = (0..100).filter(|&k| route.on_bridge(k)).collect();
        let said: Vec<usize> = (0..=3).chain(10..=20).chain(95..100).collect();
        assert_eq!(on, said);
        assert!(route.on_bridge(100), "round the loop again");
        assert_eq!(
            route.bridges[1].points(100).collect::<Vec<_>>(),
            [95, 96, 97, 98, 99, 0, 1, 2, 3]
        );
        // A file that says nothing of bridges has none.
        let plain = square();
        assert!(plain.bridges.is_empty());
        assert!((0..100).all(|k| !plain.on_bridge(k)));
    }

    #[test]
    fn a_bridge_says_how_it_is_built_its_name_and_how_high() {
        let route = square_with(
            r#""bridges":[{"from":10,"to":20,"style":"arches","name":"Viaduc du Bail","high":25.3},{"from":30,"to":35,"style":"suspended"}],"#,
            "[]",
        );
        let viaduct = &route.bridges[0];
        assert_eq!(viaduct.style, BridgeStyle::Arches);
        assert_eq!(viaduct.name.as_deref(), Some("Viaduc du Bail"));
        assert_eq!(viaduct.high, Some(25.3));
        // A make this game does not know is said to be other.
        assert_eq!(route.bridges[1].style, BridgeStyle::Other);
    }

    #[test]
    fn a_route_says_where_its_tunnels_are() {
        // The square's road goes through a tunnel from its 30th point to
        // its 45th; one on a bridge, or past the end of the line, is none.
        let route = square_with(
            r#""bridges":[{"from":10,"to":20}],"tunnels":[{"from":30,"to":45},{"from":15,"to":25},{"from":99,"to":120}],"#,
            "[]",
        );
        assert_eq!(route.tunnels, [Tunnel { from: 30, to: 45 }]);
        let inside: Vec<usize> = (0..100).filter(|&k| route.in_tunnel(k)).collect();
        assert_eq!(inside, (30..=45).collect::<Vec<_>>());
        let plain = square();
        assert!(plain.tunnels.is_empty() && (0..100).all(|k| !plain.in_tunnel(k)));
    }

    #[test]
    fn nothing_on_the_ground_is_near_a_road_in_a_tunnel() {
        let (route, plain) = (
            square_with(r#""tunnels":[{"from":30,"to":45}],"#, "[]"),
            square(),
        );
        let (line, open) = (Line::of(&route), Line::of(&plain));
        // Over the tunnel, by its road: far from any road, as it was not.
        assert!(line.off(103.0, 50.0).is_none());
        assert!(
            open.off(103.0, 50.0)
                .is_some_and(|(d, ..)| (d - 3.0).abs() < 1e-3)
        );
        // By the road before the tunnel's mouth, near it; just beyond the
        // mouth, over the tunnel, far.
        assert!(
            line.off(103.0, 10.0)
                .is_some_and(|(d, k, _)| (d - 3.0).abs() < 1e-3 && k < 30)
        );
        assert!(line.off(102.0, 23.0).is_none(), "beyond the mouth");
        // In it, a walkway along the wall, and nowhere to park nor to pull
        // over.
        let beside = route.beside(38);
        assert!(beside.park.is_none() && beside.pass == beside.edge);
        assert!(beside.walk.0 >= beside.edge && beside.walk.1 <= route.bore_half_width_at(38));
        assert_eq!(route.beside(10), plain.beside(10));
    }

    #[test]
    fn a_bridge_has_a_footway_and_nowhere_to_park() {
        let route = square_with(r#""bridges":[{"from":10,"to":20}],"#, "[]");
        let plain = square();
        for k in 0..100 {
            let (beside, deck) = (route.beside(k), route.deck_half_width_at(k));
            if !route.on_bridge(k) {
                assert_eq!(beside, plain.beside(k));
                continue;
            }
            assert_eq!(beside.edge, route.half_width_at(k));
            assert_eq!(beside.pass, beside.edge);
            assert!(beside.edge + KERB_M < beside.walk.0 && beside.walk.1 < deck);
            assert_eq!(beside.raised, PAVEMENT_UP_M);
            assert_eq!(beside.park, None);
            assert_eq!(route.shoulder_at(k), FOOTWAY_M);
            assert_eq!(deck, beside.edge + FOOTWAY_M);
        }
    }

    #[test]
    fn a_deck_rests_on_the_ground_at_its_ends() {
        // The ground rises a metre every ten eastwards: 24 m at the
        // deck's west end, 29 m at its east end. Ends the file has under
        // the ground come up to it, as far as the deck's top; ends over
        // it stay as they were said.
        let ways = r#"{"kind":0,"width":5,"points":[[140,50],[160,50],[190,50]],"heights":[18,30,20]},
                      {"kind":0,"width":5,"points":[[140,60],[160,60],[190,60]],"heights":[24,26,29]},
                      {"kind":0,"width":5,"points":[[140,70],[160,70],[190,70]],"heights":[18,21,20]}"#;
        let route = square_of("", "[]", ways, 0.0);
        let heights = |n: usize| route.ways[n].heights.clone().unwrap();
        let ground = |x: f32| route.grid.height(x, 50.0);
        assert!((ground(140.0) - 24.0).abs() < 0.01 && (ground(190.0) - 29.0).abs() < 0.01);
        let first = heights(0);
        assert!(
            (first[0] - 24.0).abs() < 0.01 && (first[2] - 29.0).abs() < 0.01,
            "{first:?}"
        );
        assert_eq!(first[1], 30.0);
        assert_eq!(heights(1), vec![24.0, 26.0, 29.0]);
        // A deck all under the ground at its ends is left as said.
        assert_eq!(heights(2), vec![18.0, 21.0, 20.0]);
    }

    #[test]
    fn nobody_parks_beside_a_greenway() {
        let route = square_with(r#""greenways":[{"from":90,"to":10}],"#, "[]");
        let plain = square();
        assert!(route.on_greenway(95) && route.on_greenway(0) && route.on_greenway(10));
        assert!(!route.on_greenway(11) && !route.on_greenway(89));
        for k in 0..100 {
            let (beside, there) = (route.beside(k), plain.beside(k));
            if route.on_greenway(k) {
                assert_eq!(beside.park, None, "{k}");
                assert_eq!((beside.edge, beside.walk), (there.edge, there.walk));
            } else {
                assert_eq!(beside, there);
            }
        }
    }

    #[test]
    fn nothing_grows_by_a_bridge_nor_opens_onto_it() {
        // A trunk 4.2 m from the middle of the road stands by it on the
        // ground, not by its bridge; one 7 m away stands by both.
        let trees = "[[60,4.2,12,0],[60,7,12,0]]";
        assert_eq!(square_with("", trees).trees.len(), 2);
        let bridged = square_with(r#""bridges":[{"from":10,"to":20}],"#, trees);
        assert_eq!((bridged.trees.len(), bridged.trees[0].1), (1, 7.0));
        // A track that stops short of the road, heading for it, is carried
        // on to it and opens onto it; under a bridge, it stops where it does.
        let ways = r#"{"kind":2,"width":3,"points":[[60,-30],[60,-6]]}"#;
        let ground = square_of("", "[]", ways, 10.0);
        assert_eq!(ground.mouths.len(), 1);
        assert!(ground.ways[0].points.len() > 2);
        let bridge = square_of(r#""bridges":[{"from":10,"to":20}],"#, "[]", ways, 10.0);
        assert!(bridge.mouths.is_empty());
        assert_eq!(bridge.ways[0].points, [[60.0, -30.0], [60.0, -6.0]]);
    }

    #[test]
    fn buildings_say_what_they_are_made_of() {
        // The square's church, of stone and brick under slate, two floors,
        // from 1850, its roof three metres high; a file whose styles do not
        // fit its buildings says nothing; one without says nothing either.
        let route = square_with(r#""styles":[[14,20,2,1850,30]],"#, "[]");
        let style = route.buildings[0].3;
        assert_eq!(style.walls, [Style::STONE, Style::BRICK]);
        assert_eq!(
            (style.roof, style.floors, style.year),
            (Style::SLATE, 2, 1850)
        );
        assert_eq!(style.rise, Some(3.0));
        assert!(style.known());
        assert_eq!(Style::of(&[1, 1, 0, 0, -1]).walls, [Style::STONE, 0]);
        assert_eq!(Style::of(&[10, 10, 0, 0, -1]).roof, Style::TILES);
        assert_eq!(Style::of(&[0, 0, 0, 0, -1]), Style::default());
        assert_eq!(Style::of(&[10]).walls, [Style::STONE, 0]);
        // The colour of its roof, from a list of its own: a roof seen is
        // known even where the registry says nothing.
        let shaped = square_with(r#""roof_shapes":[3],"#, "[]");
        assert_eq!(shaped.buildings[0].3.shape, Some(RoofShape::Hipped));
        assert!(shaped.buildings[0].3.known());
        let unshaped = square_with(r#""roof_shapes":[-1],"#, "[]");
        assert_eq!(unshaped.buildings[0].3.shape, None);
        let seen = square_with(r#""roofs":[9067076],"#, "[]");
        assert_eq!(seen.buildings[0].3.roof_color, Some(0x8a5a44));
        assert!(seen.buildings[0].3.known());
        let unseen = square_with(r#""roofs":[-1],"#, "[]");
        assert!(!unseen.buildings[0].3.known());
        let wrong = square_with(r#""styles":[[14,20,2,1850,30],[10,10,1,1900,20]],"#, "[]");
        assert!(!wrong.buildings[0].3.known());
        assert!(!square().buildings[0].3.known());
    }

    #[test]
    fn railways_and_cemeteries_are_read() {
        // Two railways, one of two electrified tracks and a bridge, and a
        // cemetery; a railway of one point is none, nor a bridge whose
        // heights do not fit it. A tree on the ballast goes; one beside it,
        // or under the bridge, stays.
        let route = square_with(
            r#""railways":[{"points":[[0,50],[100,50]],"tracks":2,"electric":true},
                           {"points":[[150,0],[150,100]],"heights":[3,4]},
                           {"points":[[0,0]]},{"points":[[0,0],[5,5]],"heights":[1]}],
               "cemeteries":[[[20,20],[40,20],[40,40],[20,40]],[[0,0],[1,1]]],"#,
            "[[50,52,9,0],[50,58,9,0],[150,50,9,0]]",
        );
        assert_eq!(route.railways.len(), 2);
        let (main, other) = (&route.railways[0], &route.railways[1]);
        assert_eq!((main.tracks, main.electric, main.narrow), (2, true, false));
        assert_eq!((other.tracks, other.electric), (1, false));
        assert_eq!(main.half_width(), 1.7 + 2.0);
        assert_eq!(route.cemeteries.len(), 1);
        let stand: Vec<[f32; 2]> = route.trees.iter().map(|tree| [tree.0, tree.1]).collect();
        assert_eq!(stand, [[50.0, 58.0], [150.0, 50.0]]);
        // A file that says nothing of them has none.
        let plain = square();
        assert!(plain.railways.is_empty() && plain.cemeteries.is_empty());
    }

    #[test]
    fn points_of_interest_are_read_and_a_kind_unknown_is_let_go() {
        let route = square_with(
            r#""pois":[{"kind":"cafe","x":10,"z":20,"name":"Le Commerce"},
                       {"kind":"bench","x":30,"z":40},
                       {"kind":"carousel","x":50,"z":50}],"#,
            "[]",
        );
        assert_eq!(route.pois.len(), 2);
        assert_eq!(route.pois[0].name.as_deref(), Some("Le Commerce"));
        assert!(route.pois[0].serves() && route.pois[0].indoors());
        assert_eq!(
            (route.pois[1].kind, route.pois[1].name.as_ref()),
            (PoiKind::Bench, None)
        );
        assert!(square().pois.is_empty());
    }

    #[test]
    fn the_small_things_and_the_signs_by_the_road_are_read() {
        let route = square_with(
            r#""pois":[{"kind":"lavoir","x":10,"z":20},
                       {"kind":"col","x":30,"z":40,"name":"Col des Essais","number":812},
                       {"kind":"marker","x":30,"z":40,"name":"D 14","number":3},
                       {"kind":"cycle_route","x":50,"z":50,"name":"V16"}],
               "pools":[[[0,0],[8,0],[8,4],[0,4]],[[1,1],[2,2]]],
               "walls":[{"points":[[0,10],[20,10]]},{"points":[[0,30],[20,30]],"retaining":true},{"points":[[5,5]]}],
               "pitches":[{"kind":"tennis","points":[[0,0],[36,0],[36,18],[0,18]]},{"kind":"curling","points":[[0,0],[9,0],[9,9]]}],"#,
            "[]",
        );
        let kinds: Vec<PoiKind> = route.pois.iter().map(|poi| poi.kind).collect();
        assert_eq!(
            kinds,
            [
                PoiKind::Lavoir,
                PoiKind::Col,
                PoiKind::Marker,
                PoiKind::CycleRoute
            ]
        );
        assert_eq!(route.pois[1].number, Some(812));
        assert!(route.pois[3].by_the_road() && !route.pois[0].by_the_road());
        // An outline of two points is no pool, a line of one point no wall.
        assert_eq!(route.pools.len(), 1);
        assert_eq!(route.walls.len(), 2);
        assert!(!route.walls[0].retaining && route.walls[1].retaining);
        // A pitch a newer file knows and this build does not is let go.
        assert_eq!(route.pitches.len(), 1);
        assert_eq!(route.pitches[0].kind, PitchKind::Tennis);
        let plain = square();
        assert!(plain.pools.is_empty() && plain.walls.is_empty());
    }

    #[test]
    fn a_tree_on_a_way_in_a_stream_or_in_water_is_left_out() {
        // The square has a track from its first corner to (15, 15), three
        // metres wide, and a pond beyond the loop. A wood knows of
        // neither: of four trees, one on the track and one in the pond go.
        let route = square_with(
            "",
            "[[4.5,6.5,9,0],[22,14,9,0],[150,150,9,0],[150,95,9,0],[5.5,16,12.5,1]]",
        );
        let stand: Vec<[f32; 2]> = route.trees.iter().map(|tree| [tree.0, tree.1]).collect();
        assert_eq!(stand, [[22.0, 14.0], [150.0, 95.0], [5.5, 16.0]]);
    }

    #[test]
    fn a_tree_keeps_its_species_when_others_are_left_out() {
        // The same four trees, of the species the file says: those that
        // stand keep theirs, those left out take theirs along.
        let route = square_with(
            r#""tree_species":[3,4,0,13,5],"#,
            "[[4.5,6.5,9,0],[22,14,9,0],[150,150,9,0],[150,95,9,0],[5.5,16,12.5,1]]",
        );
        assert_eq!(
            route.species,
            [Species::Poplar, Species::HolmOak, Species::Douglas]
        );
        assert_eq!(route.species_of(1), Species::HolmOak);
        assert!(Species::HolmOak.evergreen() && !Species::Poplar.evergreen());
        // A list that is not one a tree is let go, and so is a species not
        // known yet.
        let short = square_with(r#""tree_species":[3],"#, "[[22,14,9,0],[150,95,9,0]]");
        assert!(short.species.is_empty());
        assert_eq!(short.species_of(1), Species::Unknown);
        assert_eq!(Species::of(200), Species::Unknown);
        // The importer's village says the species of its woods.
        let village =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        assert_eq!(village.species.len(), village.trees.len());
        assert!(village.species.contains(&Species::Chestnut));
        assert!(village.species.contains(&Species::Poplar));
    }

    #[test]
    fn a_bush_by_the_road_is_moved_back() {
        // A bush four metres high is 3.6 m across at its foot: 4.2 m from
        // the middle of an asphalt road, it hangs over the shoulder. It is
        // moved back, straight away from the road; a trunk is left there.
        let route = square_with("", "[[50,4.2,4,2],[60,4.2,12,0],[70,9,4,2]]");
        let [bush, trunk, far] = route.trees[..] else {
            panic!("{:?}", route.trees)
        };
        assert_eq!(bush.0, 50.0);
        assert!(
            (bush.1 - (ROAD_HALF_WIDTH + 0.3 + 1.8 + 0.1)).abs() < 1e-3,
            "{bush:?}"
        );
        assert_eq!((trunk.0, trunk.1), (60.0, 4.2));
        assert_eq!((far.0, far.1), (70.0, 9.0));
        // Beside a path, one rider wide, it may stand closer.
        let path = square_with(r#""surfaces":[[0,3]],"#, "[[50,2.0,4,2],[60,3.0,4,2]]");
        assert!((path.trees[0].1 - (0.75 + 0.3 + 1.8 + 0.1)).abs() < 1e-3);
        assert_eq!(path.trees[1].1, 3.0);
        // On the road itself there is nowhere to move it to.
        let on_it = square_with("", "[[50,0,4,2]]");
        assert!(on_it.trees.is_empty());
    }

    #[test]
    fn a_car_park_is_even_and_nothing_of_the_ground_stands_over_it() {
        // The village's, near its road; the ground under it is not.
        let mut route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        route.car_parks = vec![vec![
            [120.0, 12.0],
            [160.0, 12.0],
            [160.0, 32.0],
            [120.0, 32.0],
        ]];
        let bumps = |route: &Route| {
            // How far the ground is from straight between two points.
            let y = |x: f32| route.grid.height(x, 22.0);
            (1..20)
                .map(|k| {
                    (y(120.0 + 2.0 * k as f32) - y(120.0) - (y(160.0) - y(120.0)) * k as f32 / 20.0)
                        .abs()
                })
                .fold(0.0, f32::max)
        };
        let before = bumps(&route);
        route.level_car_parks();
        let level = route.level_of(0).expect("cut fine all over it");
        assert!(bumps(&route) < 0.01 && bumps(&route) <= before);
        for i in 0..=80 {
            for j in 0..=40 {
                let (x, z) = (120.0 + i as f32 * 0.5, 12.0 + j as f32 * 0.5);
                let over = route.grid.height(x, z) - level.at(x, z);
                assert!(over < 0.0, "{over} at {x}, {z}");
            }
        }
        // It may slope, as a whole, and gently.
        let slope = (level.at(160.0, 22.0) - level.at(120.0, 22.0)).abs() / 40.0;
        assert!(slope < 0.1, "{slope}");
    }

    #[test]
    fn a_car_park_is_level_with_the_road_through_it_or_by_it() {
        // In a hollow of the ground, or on a rise: the road says how high
        // it is, and nothing of it stands over the road's asphalt.
        let route =
            Route::parse(include_str!("../../../scripts/tests/village.route.json")).unwrap();
        let mut looked_at = 0;
        for k in (4..route.line.len() - 4).step_by(5) {
            let (p, q) = (route.line[k], route.line[k + 1]);
            let length = (q[0] - p[0]).hypot(q[1] - p[1]);
            let (ux, uz) = ((q[0] - p[0]) / length, (q[1] - p[1]) / length);
            // Forty metres along it: over it all, then beside it.
            for (from, to) in [(-9.0, 9.0), (6.0, 22.0)] {
                let corner = |s: f32, t: f32| [p[0] + ux * s - uz * t, p[1] + uz * s + ux * t];
                let mut route = route.clone();
                route.car_parks = vec![vec![
                    corner(-20.0, from),
                    corner(20.0, from),
                    corner(20.0, to),
                    corner(-20.0, to),
                ]];
                route.level_car_parks();
                let Some(level) = route.level_of(0) else {
                    continue;
                };
                if from > 0.0 && level.plane_only() {
                    continue;
                }
                let line = near::Line::of(&route);
                for i in -20..=20 {
                    for j in (from as i32)..=(to as i32) {
                        let [x, z] = corner(i as f32, j as f32);
                        let Some((d, n, _)) = line.off(x, z) else {
                            continue;
                        };
                        if route.on_bridge(n) || route.in_tunnel(n) || (from > 0.0 && d > 7.0) {
                            continue;
                        }
                        if d < route.half_width_at(n) + route.shoulder_at(n) + 0.3 {
                            let over = level.at(x, z) - route.line[n][2];
                            let step = (route.line[n][2]
                                - route.line[(n + 1).min(route.line.len() - 1)][2])
                                .abs();
                            assert!(over.abs() < 0.12 + step, "{over} at {x}, {z}, point {n}");
                            looked_at += 1;
                        }
                    }
                }
            }
        }
        assert!(looked_at > 500, "{looked_at}");
    }

    #[test]
    fn no_tree_stands_in_a_wash_house() {
        let route = square_with(
            r#""pois":[{"kind":"lavoir","x":60,"z":30},{"kind":"bench","x":90,"z":30}],"#,
            "[[61,31,12,0],[63,30,12,0],[67,30,12,0],[90,30.5,12,0]]",
        );
        let stand: Vec<f32> = route.trees.iter().map(|tree| tree.0).collect();
        assert_eq!(stand, [67.0, 90.0]);
    }

    #[test]
    fn no_tall_bush_stands_under_a_tree_nor_against_it() {
        // An avenue: a tree 20 m tall (its leaves 6 m around it), "hedges"
        // as tall as the surface model says the trees are, a true hedge
        // against the tree and one away from it, and undergrowth.
        let route = square_with(
            r#""tree_species":[4,0,0,0,0,0,0],"#,
            "[[60,20,20,0],[63,20,14,2],[80,20,14,2],[84,20,14,2],[60,27,4,2],[60,32,4,2],[61,21,2,2]]",
        );
        let stand: Vec<(f32, f32, u8)> = route.trees.iter().map(|t| (t.0, t.1, t.3)).collect();
        assert_eq!(
            stand,
            [
                (60.0, 20.0, Tree::BROADLEAF),
                // What was too tall for a hedge is a tree, one for a crown.
                (80.0, 20.0, Tree::BROADLEAF),
                (60.0, 32.0, Tree::HEDGE),
                (61.0, 21.0, Tree::HEDGE),
            ]
        );
        assert_eq!(route.species.len(), 4);
        assert_eq!(route.species_of(0), Species::Poplar);
    }

    #[test]
    fn a_file_the_importer_made_loses_no_tree() {
        // The importer applies the same rule, a few centimetres stricter:
        // the routes it makes of the village of its tests (and of the one
        // whose lane goes through a ridge) are read as they are.
        for json in [
            include_str!("../../../scripts/tests/village.route.json"),
            include_str!("../../../scripts/tests/village-tunnel.route.json"),
        ] {
            let said: serde_json::Value = serde_json::from_str(json).unwrap();
            let said: Vec<Tree> = serde_json::from_value(said["trees"].clone()).unwrap();
            let route = Route::parse(json).unwrap();
            assert!(said.len() > 500);
            assert_eq!(route.trees.len(), said.len());
            for (read, said) in route.trees.iter().zip(&said) {
                assert_eq!((read.0, read.1), (said.0, said.1));
            }
        }
    }

    #[test]
    fn no_tree_stands_at_a_tunnels_mouth() {
        // The village whose single lane goes through a ridge, with five
        // trees of a file made before the importer knew better: in front
        // of a mouth by the road (a trunk stood there in the air, in front
        // of a portal of the Dolce Via), over the vault just behind a face
        // (its trunk rose through the stone into the bore), beside a portal
        // past its block, over the middle of the ridge, and down the road
        // well before a mouth. The first two go.
        let json = include_str!("../../../scripts/tests/village-tunnel.route.json");
        let mut said: serde_json::Value = serde_json::from_str(json).unwrap();
        let route = Route::parse(json).unwrap();
        let [tunnel] = route.tunnels[..] else {
            panic!("{:?}", route.tunnels)
        };
        let (p, q) = (route.line[tunnel.to], route.line[tunnel.to - 1]);
        let length = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
        let into = [(q[0] - p[0]) / length, (q[1] - p[1]) / length];
        let at = |along: f32, across: f32| {
            [
                p[0] + into[0] * along - into[1] * across,
                p[1] + into[1] * along + into[0] * across,
            ]
        };
        let middle = route.line[(tunnel.from + tunnel.to) / 2];
        let trees = [
            at(-0.2, 1.5),
            at(1.7, 3.0),
            at(0.0, 30.0),
            [middle[0], middle[1]],
            at(-40.0, 12.0),
        ];
        said["trees"] = trees
            .iter()
            .map(|[x, z]| serde_json::json!([x, z, 20.0, 1]))
            .collect();
        said.as_object_mut().unwrap().remove("tree_species");
        let read = Route::parse(&said.to_string()).unwrap();
        let stand: Vec<[f32; 2]> = read.trees.iter().map(|tree| [tree.0, tree.1]).collect();
        assert_eq!(stand, trees[2..]);
        assert!(route.at_a_portal(trees[0][0], trees[0][1], 0.0));
        assert!(!route.at_a_portal(trees[3][0], trees[3][1], 0.6));
    }

    #[test]
    fn a_route_file_is_read() {
        let route = square();
        assert_eq!(route.name, "Carré");
        assert!(route.closed);
        assert_eq!(route.line.len(), 100);
        assert_eq!(route.step(), 4.0);
        assert_eq!(route.buildings[0].0, Building::CHURCH);
        assert_eq!(route.buildings[0].2.len(), 4);
        assert_eq!(route.trees[0].3, Tree::CONIFER);
        assert_eq!(route.ways[0].kind, Way::TRACK);
        assert_eq!(route.ways[1].heights.as_deref(), Some(&[1.0, 2.0][..]));
        assert_eq!(route.landmarks[0].kind, "pylon");
        assert_eq!(route.grid.cover(1, 1), (Cover::Crop, 2, 7));
        assert_eq!(route.grid.cover(0, 0), (Cover::Grass, 0, 0));
        // Nothing said about the climate: a green country.
        assert_eq!(route.climate, Climate::Temperate);
    }

    #[test]
    fn a_list_reads_a_route_without_building_it() {
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let text = |more: &str| {
            format!(
                r#"{{"format":1,"name":"Le tour",{more}"closed":true,"length":8,"climb":3.5,"base":0,
                    "line":[[0,0,0],[4,0,0]],"geo":[[48.5,2.25],[48.5,2.2501]],
                    "grid":{{"x0":0,"z0":0,"cell":4,"nx":1,"nz":1,"heights":"{}","cover":"AA==","detail":"AA=="}}}}"#,
                encode(&[0; 8])
            )
        };
        let summary = Route::summary(&text(r#""country":"ES-CT","#)).unwrap();
        assert_eq!(summary.name, "Le tour");
        assert_eq!(summary.country.as_deref(), Some("ES-CT"));
        assert!(summary.closed);
        assert_eq!((summary.length, summary.climb), (8.0, 3.5));
        // Nothing said of its surface: all asphalt.
        assert_eq!(summary.unpaved(), 0.0);
        // A file from before countries: none, and the route reads the same.
        assert_eq!(Route::summary(&text("")).unwrap().country, None);
        assert_eq!(Route::parse(&text("")).unwrap().country, None);
        // What is not a route is not listed.
        assert!(Route::summary(&text("").replace("\"format\":1", "\"format\":2")).is_err());
        assert!(Route::summary("{}").is_err());
        // Where the road is on Earth: between its points, and round the loop.
        let route = Route::parse(&text(r#""country":"FR","#)).unwrap();
        assert_eq!(route.country.as_deref(), Some("FR"));
        let (lat, lon) = route.position(2.0).unwrap();
        assert!(
            (lat - 48.5).abs() < 1e-9 && (lon - 2.25005).abs() < 1e-9,
            "{lat} {lon}"
        );
        let (_, lon) = route.position(6.0).unwrap();
        assert!((lon - 2.25005).abs() < 1e-9);
        // A file that says it for some points only says nothing.
        let partial = text("").replace(",[48.5,2.2501]]", "]");
        assert_eq!(Route::parse(&partial).unwrap().position(2.0), None);
        assert_eq!(square().position(10.0), None);
    }

    #[test]
    fn a_route_says_where_it_is() {
        let text = |climate: &str| {
            format!(
                r#"{{"format":1,"name":"x","climate":"{climate}","closed":false,"length":1,"base":0,
                    "line":[[0,0,0],[1,0,0]],
                    "grid":{{"x0":0,"z0":0,"cell":1,"nx":1,"nz":1,"heights":"AAAAAAAAAAA=","cover":"DA==","detail":"AA=="}}}}"#
            )
        };
        let south = Route::parse(&text("mediterranean")).unwrap();
        assert_eq!(south.climate, Climate::Mediterranean);
        // Its one cell is an olive grove.
        assert_eq!(south.grid.cover(0, 0).0, Cover::Olives);
        // A climate a newer importer may know, and this build does not.
        assert_eq!(
            Route::parse(&text("alpine")).unwrap().climate,
            Climate::Temperate
        );
    }

    #[test]
    fn what_is_not_a_route_is_refused() {
        assert!(Route::parse("{}").is_err());
        let newer = r#"{"format":2,"name":"x","closed":false,"length":1,"base":0,"line":[[0,0,0],[1,0,0]],
            "grid":{"x0":0,"z0":0,"cell":1,"nx":1,"nz":1,"heights":"","cover":"","detail":""}}"#;
        assert!(Route::parse(newer).unwrap_err().contains("format 2"));
        let short = newer.replace("\"format\":2", "\"format\":1");
        assert!(Route::parse(&short).unwrap_err().contains("size"));
    }

    #[test]
    fn the_ground_is_where_it_is_drawn() {
        let grid = square().grid;
        // Nodes, then the slope between them: 10 m every 100 m eastwards.
        assert_eq!(grid.node(0, 0), 0.0);
        assert_eq!(grid.node(3, 2), 30.0);
        assert!((grid.height(-50.0, -30.0) - 5.0).abs() < 1e-3);
        assert!((grid.height(120.0, 180.0) - 22.0).abs() < 1e-3);
        // Beyond the grid: its edge.
        assert!((grid.height(-500.0, 0.0) - 0.0).abs() < 1e-3);
        assert!((grid.height(900.0, 0.0) - 30.0).abs() < 0.05);
        assert_eq!(grid.cell_at(50.0, 50.0), Some((1, 1)));
        assert_eq!(grid.cell_at(-150.0, 0.0), None);
    }

    #[test]
    fn a_rider_is_placed_along_the_road() {
        let route = square();
        // Half way along the first side: heading east, climbing 10 %.
        let here = route.along(50.0);
        assert!((here.position[0] - 50.0).abs() < 1e-3 && here.position[2].abs() < 1e-3);
        assert!((here.position[1] - 5.0).abs() < 1e-3);
        assert!((here.forward[0] - 1.0).abs() < 1e-3 && here.forward[1].abs() < 1e-3);
        assert!((here.grade - 0.1).abs() < 1e-3);
        assert!((route.altitude(50.0) - 55.0).abs() < 1e-3);
        // The second side heads south on the level, the third comes down.
        let south = route.along(150.0);
        assert!(south.forward[1] > 0.99 && south.grade.abs() < 1e-3);
        assert!((route.along(250.0).grade + 0.1).abs() < 1e-3);
        // A loop goes round.
        assert_eq!(route.along(450.0), route.along(50.0));
        assert_eq!(route.along(-350.0).position, route.along(50.0).position);
    }

    #[test]
    fn the_road_turns_without_a_jolt() {
        let route = square();
        // Round the first corner, a right angle at 100 m: the direction
        // turns a little at every step, never all at once.
        let heading = |d: f64| {
            let forward = route.along(d).forward;
            forward[1].atan2(forward[0]).to_degrees()
        };
        let (mut before, mut sharpest) = (heading(90.0), 0.0f32);
        let mut d = 90.0;
        while d < 110.0 {
            d += 0.05;
            let now = heading(d);
            sharpest = sharpest.max((now - before).abs());
            before = now;
        }
        assert!(sharpest < 1.0, "{sharpest} degrees in 5 cm");
        assert!(heading(90.0).abs() < 0.01 && (heading(110.0) - 90.0).abs() < 0.01);
        // Half way round the corner, half the turn.
        assert!((heading(100.0) - 45.0).abs() < 0.01);
        // The slope too: from 10 % to none, with nothing sudden.
        let (mut before, mut sharpest) = (route.along(90.0).grade, 0.0f32);
        let mut d = 90.0;
        while d < 110.0 {
            d += 0.05;
            let now = route.along(d).grade;
            sharpest = sharpest.max((now - before).abs());
            before = now;
        }
        assert!(sharpest < 0.002, "{sharpest}");
    }

    #[test]
    fn a_road_is_paved_unless_the_file_says_otherwise() {
        let route = square();
        assert!(route.surfaces.iter().all(|s| *s == Surface::Paved));
        assert_eq!(route.half_width(123.0), ROAD_HALF_WIDTH);
        // A straight road of 396 m, with a track from 100 m to 200 m and a
        // path from there to 240 m.
        let encode = |data: &[u8]| base64::engine::general_purpose::STANDARD.encode(data);
        let line: Vec<String> = (0..100).map(|k| format!("[{},0,0]", k * 4)).collect();
        let text = format!(
            r#"{{"format":1,"name":"x","closed":false,"length":396,"base":0,"line":[{}],
                "surfaces":[[25,2],[50,3],[60,0]],
                "grid":{{"x0":0,"z0":0,"cell":400,"nx":1,"nz":1,"heights":"{}","cover":"{}","detail":"{}"}}}}"#,
            line.join(","),
            encode(&[0; 8]),
            encode(&[0]),
            encode(&[0]),
        );
        let route = Route::parse(&text).unwrap();
        assert_eq!(route.surface(50.0), Surface::Paved);
        assert_eq!(route.surface(150.0), Surface::Track);
        assert_eq!(route.surface(220.0), Surface::Path);
        assert_eq!(route.surface(300.0), Surface::Paved);
        // Each has its width, and its rolling: the narrower, the harder.
        assert_eq!(route.half_width(50.0), ROAD_HALF_WIDTH);
        assert_eq!(route.half_width(150.0), Surface::Track.half_width());
        assert!(Surface::Path.half_width() < Surface::Track.half_width());
        assert!(Surface::Track.half_width() < Surface::Gravel.half_width());
        assert!(Surface::Paved.rolling() < Surface::Gravel.rolling());
        assert!(Surface::Gravel.rolling() < Surface::Track.rolling());
        assert!(Surface::Track.rolling() < Surface::Path.rolling());
        // The road narrows over a few points, not at one.
        let (mut before, mut sharpest) = (route.half_width(80.0), 0.0f32);
        let mut d = 80.0;
        while d < 120.0 {
            d += 0.5;
            let now = route.half_width(d);
            sharpest = sharpest.max((now - before).abs());
            before = now;
        }
        assert!(sharpest < 0.05, "{sharpest}");
        assert_eq!(route.half_width(120.0), Surface::Track.half_width());
    }

    #[test]
    fn places_are_announced_as_they_are_entered() {
        let route = square();
        assert_eq!(route.sign_between(100.0, 119.0), None);
        assert_eq!(route.sign_between(119.0, 121.0), Some("Le Bourg"));
        assert_eq!(route.sign_between(121.0, 130.0), None);
        // And again at each lap.
        assert_eq!(route.sign_between(519.5, 520.5), Some("Le Bourg"));
    }
}
