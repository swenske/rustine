//! Where the HUD's elements stand and how each looks: the player's to
//! choose on the settings' HUD page. Seven elements (the figures with the
//! power, the time in each zone, who rides here, the map, the profile, the
//! power and the heart of the last minutes, the reminder of the icons'
//! menu), each shown or not, in one of the looks the three first drafts
//! had (A, the band at the top, is the game's own; B, the cockpit; C, the
//! dial) and in a size, put anywhere on the screen (in the HUD's own units,
//! 1080 high and 1920 wide at least, `window::ui_scale` makes them pixels;
//! wider at 21:9, higher at 16:10), which the layout keeps: on a screen of another
//! shape, what stood by a side or a middle keeps to it. Moved, an
//! element sticks to what is near (`Layout::snap`): the screen's edges
//! and middle, the others' edges and middles, a gap from them. Four
//! layouts are ready made (`Preset`), A the first a game has.

use serde::{Deserialize, Serialize};

use crate::camera::View;

/// The HUD's own screen, in its units: the layouts ready made are made
/// on it, and a layout of a game before 0.82 was.
pub const WIDTH: f32 = 1920.0;
pub const HEIGHT: f32 = 1080.0;

/// The screen the HUD is shown on, in its units, for a picture `width` ×
/// `height` big as the menus count (the window's pixels over
/// `window::ui_scale`): never less than [`HEIGHT`] high nor [`WIDTH`]
/// wide, a lower or narrower one drawing the HUD smaller. A 16:10 screen
/// (a tablet's, many a laptop's) is so 1920 × 1200, where what stands at
/// the top keeps the room it has at 16:9: 1728 wide, the band of figures
/// in the middle ran over who rides here and the map.
pub fn screen_of(width: f32, height: f32) -> (f32, f32) {
    let scale = (height / HEIGHT).min(width / WIDTH).clamp(0.1, 1.0);
    (width / scale, height / scale)
}
/// How far from the screen's sides and its top and bottom an element
/// sticks.
pub const MARGIN_X: f32 = 24.0;
pub const MARGIN_Y: f32 = 18.0;
/// How far from another it sticks beside it.
pub const GAP: f32 = 14.0;
/// How near something an element must come to stick to it.
pub const MAGNET: f32 = 22.0;
/// How far an element moves at a push of the pad where nothing is there
/// to stick to.
pub const PUSH: f32 = 40.0;
/// Riders shown ahead and behind, at most.
pub const RIDERS_MAX: u8 = 5;
/// How large the devices' sign is drawn.
const DEVICES: (f32, f32) = (104.0, 44.0);

/// What the HUD is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Element {
    /// The power, and the figures chosen.
    Figures,
    /// The time spent in each zone of power.
    Zones,
    /// Who rides here: those ahead above, the rider, those behind under.
    Riders,
    Map,
    Profile,
    /// The power and the heart of the last minutes.
    Histogram,
    /// The reminder of the icons' menu (▲): where it opens, and how.
    Menu,
    /// The sign of the bike's devices: how many are connected, or that
    /// one is missing.
    Devices,
}

impl Element {
    pub const ALL: [Element; 8] = [
        Element::Figures,
        Element::Zones,
        Element::Riders,
        Element::Map,
        Element::Profile,
        Element::Histogram,
        Element::Menu,
        Element::Devices,
    ];

    /// The looks it has, of the three drafts'.
    pub fn looks(self) -> &'static [Look] {
        match self {
            Element::Figures | Element::Riders | Element::Profile | Element::Menu => {
                &[Look::A, Look::B, Look::C]
            }
            Element::Zones => &[Look::A, Look::B],
            Element::Map | Element::Histogram => &[Look::A, Look::C],
            Element::Devices => &[Look::A],
        }
    }

    /// Its key, for the texts (`hud_settings.<key>`) and the logs.
    pub fn key(self) -> &'static str {
        match self {
            Element::Figures => "figures",
            Element::Zones => "zones",
            Element::Riders => "riders",
            Element::Map => "map",
            Element::Profile => "profile",
            Element::Histogram => "histogram",
            Element::Menu => "menu",
            Element::Devices => "devices",
        }
    }
}

/// One of the three drafts' looks. A file of a newer game that says
/// another is read as A.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", from = "String")]
pub enum Look {
    /// The game's own: a band at the top, a list of riders, the map north
    /// up, the whole route's profile, bars of power under a line of the
    /// heart, a bar of icons at the bottom.
    #[default]
    A,
    /// The cockpit: the power in a column, the zones each with its time,
    /// the gaps to scale, the next kilometres' grades, two rows of icons.
    B,
    /// The dial: the power on a dial, the riders on a line, the map round
    /// and turning with the road, the next three kilometres, the power
    /// and the heart on either side of a line, a ring of icons around the
    /// rider.
    C,
}

/// How large an element is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", from = "String")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

/// What a file says: a name this game does not know is the default.
macro_rules! named {
    ($kind:ty, $($variant:ident = $name:literal),+) => {
        impl From<String> for $kind {
            fn from(name: String) -> Self {
                match name.as_str() {
                    $($name => <$kind>::$variant,)+
                    _ => <$kind>::default(),
                }
            }
        }
    };
}
named!(Look, A = "a", B = "b", C = "c");
named!(Size, Small = "small", Medium = "medium", Large = "large");
named!(Width, Narrow = "narrow", Medium = "medium", Wide = "wide");

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Medium, Size::Large];

    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.85,
            Size::Medium => 1.0,
            Size::Large => 1.15,
        }
    }
}

/// How wide the bar of the zones is, in look A.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", from = "String")]
pub enum Width {
    Narrow,
    Medium,
    #[default]
    Wide,
}

impl Width {
    pub const ALL: [Width; 3] = [Width::Narrow, Width::Medium, Width::Wide];

    fn units(self) -> f32 {
        match self {
            Width::Narrow => 360.0,
            Width::Medium => 770.0,
            Width::Wide => 1100.0,
        }
    }
}

/// A figure the player may show beside the power.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Figure {
    Cadence,
    Heart,
    Speed,
    Grade,
    Distance,
    Time,
    /// The metres climbed since the start.
    Climbed,
    Altitude,
    Temperature,
    Gear,
    /// One a newer game knows: let go.
    #[serde(other)]
    Other,
}

impl Figure {
    /// In the order they are shown.
    pub const ALL: [Figure; 10] = [
        Figure::Cadence,
        Figure::Heart,
        Figure::Speed,
        Figure::Grade,
        Figure::Distance,
        Figure::Time,
        Figure::Climbed,
        Figure::Altitude,
        Figure::Temperature,
        Figure::Gear,
    ];

    /// Whether the band shows it large beside the power, rather than in
    /// the row under it.
    pub fn main(self) -> bool {
        matches!(
            self,
            Figure::Cadence | Figure::Heart | Figure::Speed | Figure::Grade
        )
    }
}

/// Where an element stands, whether it shows, and how.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub on: bool,
    /// Its top left corner, in the HUD's units.
    pub x: f32,
    pub y: f32,
    pub look: Look,
    pub size: Size,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            on: true,
            x: MARGIN_X,
            y: MARGIN_Y,
            look: Look::A,
            size: Size::Medium,
        }
    }
}

/// A layout ready made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    /// The band at the top: the game's own.
    A,
    /// The cockpit: the figures on the sides, the middle the road's.
    B,
    /// The dial.
    C,
    /// Little, and nothing at the bottom.
    Clear,
}

impl Preset {
    pub const ALL: [Preset; 4] = [Preset::A, Preset::B, Preset::C, Preset::Clear];
}

/// The place of an element a file says nothing of, until the layout read
/// gives it one.
fn unplaced() -> Place {
    Place {
        x: -1.0,
        ..Place::default()
    }
}

/// A layout ready made a file names; none for one this game does not know.
fn lenient<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Preset>, D::Error> {
    let said = Option::<serde_json::Value>::deserialize(d)?;
    Ok(said.and_then(|value| serde_json::from_value(value).ok()))
}

/// An element's frame on the screen, in the HUD's units: where, how large
/// it stands, and how much its drawing (made at `inner`) is scaled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
    /// The size it is drawn at, before it is scaled.
    pub inner: (f32, f32),
}

impl Frame {
    fn overlaps(&self, other: &Frame) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }
}

/// A line an element sticks to as it is moved: across (an x) or along (a
/// y), in the HUD's units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Guide {
    /// An upright line at this x.
    Upright(f32),
    /// A level line at this y.
    Level(f32),
}

/// Where a moved element ends up.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapped {
    pub x: f32,
    pub y: f32,
    /// What it stuck to.
    pub guides: Vec<Guide>,
}

/// A line an element sticks to: where its corner goes, and where the
/// line is shown.
type Magnet = (f32, f32);

/// A push of the pad, placing an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Push {
    Left,
    Right,
    Up,
    Down,
}

/// The HUD as the player made it. A file that says nothing of it, or not
/// all, has A's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    /// The layout ready made it still is; none once changed (or one a
    /// newer game made).
    #[serde(deserialize_with = "lenient")]
    pub preset: Option<Preset>,
    pub figures: Place,
    pub zones: Place,
    pub riders: Place,
    pub map: Place,
    pub profile: Place,
    pub histogram: Place,
    pub menu: Place,
    /// The devices' sign: a file of a game before 0.81 says nothing of
    /// it, and has it where there is room ([`Layout::settled`]).
    #[serde(default = "unplaced")]
    pub devices: Place,
    /// The figures shown beside the power.
    pub shown: Vec<Figure>,
    /// How wide the zones' bar is, in look A.
    pub zones_width: Width,
    /// Riders shown ahead and behind (lists and line; the ruler shows all
    /// within its reach).
    pub ahead: u8,
    pub behind: u8,
    /// Drinking water and cafés on the map.
    pub stops: bool,
    /// Minutes of power and heart shown, and whether they take the
    /// screen's whole width.
    pub minutes: u8,
    pub histogram_wide: bool,
    /// The camera chosen from the icons' menu.
    pub camera: View,
    /// The screen it was laid out on, in the HUD's units: its places are
    /// on it ([`WIDTH`] × [`HEIGHT`] for a file that does not say). On
    /// another, what stood by a side or a middle keeps to it
    /// ([`Layout::laid_on`]).
    pub screen: (f32, f32),
}

impl Default for Layout {
    fn default() -> Self {
        Self::preset(Preset::A)
    }
}

impl Layout {
    /// A layout ready made.
    pub fn preset(preset: Preset) -> Self {
        let at = |x: f32, y: f32, look: Look| Place {
            on: true,
            x,
            y,
            look,
            size: Size::Medium,
        };
        let off = |place: Place| Place { on: false, ..place };
        let small = |place: Place| Place {
            size: Size::Small,
            ..place
        };
        let base = Self {
            preset: Some(preset),
            figures: at(410.0, 18.0, Look::A),
            zones: at(410.0, 278.0, Look::A),
            riders: at(24.0, 18.0, Look::A),
            map: at(1524.0, 18.0, Look::A),
            profile: at(1524.0, 452.0, Look::A),
            histogram: at(24.0, 926.0, Look::A),
            menu: at(835.0, 868.0, Look::A),
            devices: at(WIDTH - MARGIN_X - DEVICES.0, 868.0, Look::A),
            shown: Figure::ALL.to_vec(),
            zones_width: Width::Wide,
            ahead: 3,
            behind: 3,
            stops: true,
            minutes: 3,
            histogram_wide: true,
            camera: View::Behind,
            screen: (WIDTH, HEIGHT),
        };
        match preset {
            Preset::A => base,
            Preset::B => Self {
                figures: at(24.0, 18.0, Look::B),
                zones: at(24.0, 612.0, Look::B),
                riders: at(1524.0, 616.0, Look::B),
                profile: at(1524.0, 452.0, Look::B),
                histogram: off(base.histogram),
                menu: at(835.0, 1018.0, Look::B),
                devices: at(MARGIN_X, 1018.0, Look::A),
                ..base
            },
            Preset::C => Self {
                figures: at(24.0, 18.0, Look::C),
                zones: at(24.0, 368.0, Look::A),
                zones_width: Width::Medium,
                riders: at(24.0, 428.0, Look::C),
                ahead: 4,
                behind: 4,
                map: at(1524.0, 18.0, Look::C),
                profile: at(1524.0, 432.0, Look::C),
                histogram: at(24.0, 912.0, Look::C),
                menu: at(835.0, 854.0, Look::C),
                devices: at(WIDTH - MARGIN_X - DEVICES.0, 854.0, Look::A),
                ..base
            },
            Preset::Clear => Self {
                figures: small(at(493.0, 18.0, Look::A)),
                zones: off(base.zones),
                riders: small(base.riders),
                ahead: 2,
                behind: 2,
                map: small(at(1580.0, 18.0, Look::A)),
                profile: off(base.profile),
                histogram: off(base.histogram),
                menu: at(835.0, 1018.0, Look::A),
                devices: at(WIDTH - MARGIN_X - DEVICES.0, 1018.0, Look::A),
                ..base
            },
        }
    }

    pub fn place(&self, element: Element) -> &Place {
        match element {
            Element::Figures => &self.figures,
            Element::Zones => &self.zones,
            Element::Riders => &self.riders,
            Element::Map => &self.map,
            Element::Profile => &self.profile,
            Element::Histogram => &self.histogram,
            Element::Menu => &self.menu,
            Element::Devices => &self.devices,
        }
    }

    pub fn place_mut(&mut self, element: Element) -> &mut Place {
        match element {
            Element::Figures => &mut self.figures,
            Element::Zones => &mut self.zones,
            Element::Riders => &mut self.riders,
            Element::Map => &mut self.map,
            Element::Profile => &mut self.profile,
            Element::Histogram => &mut self.histogram,
            Element::Menu => &mut self.menu,
            Element::Devices => &mut self.devices,
        }
    }

    /// Its look, one it has (a file may say another).
    pub fn look(&self, element: Element) -> Look {
        let look = self.place(element).look;
        if element.looks().contains(&look) {
            look
        } else {
            Look::A
        }
    }

    /// Whether a figure is shown.
    pub fn shows(&self, figure: Figure) -> bool {
        self.shown.contains(&figure)
    }

    /// The figures shown, in their order.
    pub fn figures_shown(&self) -> Vec<Figure> {
        Figure::ALL
            .into_iter()
            .filter(|figure| self.shows(*figure))
            .collect()
    }

    pub fn ahead(&self) -> usize {
        usize::from(self.ahead.clamp(1, RIDERS_MAX))
    }

    pub fn behind(&self) -> usize {
        usize::from(self.behind.clamp(1, RIDERS_MAX))
    }

    /// The size an element is drawn at, before its size is applied: what
    /// its look and its options take.
    pub fn inner(&self, element: Element) -> (f32, f32) {
        let look = self.look(element);
        let figures = self.figures_shown();
        let rows = |n: usize| n.div_ceil(2) as f32;
        let riders = (self.ahead() + self.behind() + 1) as f32;
        match (element, look) {
            (Element::Figures, Look::A) => {
                let under = figures.iter().any(|figure| !figure.main());
                (1100.0, if under { 250.0 } else { 172.0 })
            }
            (Element::Figures, Look::B) => (360.0, 250.0 + 66.0 * rows(figures.len())),
            (Element::Figures, Look::C) => (770.0, (36.0 + 60.0 * rows(figures.len())).max(268.0)),
            (Element::Zones, Look::B) => (360.0, 270.0),
            (Element::Zones, _) => (self.zones_width.units(), 46.0),
            (Element::Riders, Look::A) => (370.0, 96.0 + 54.0 * riders),
            (Element::Riders, Look::B) => (372.0, 404.0),
            (Element::Riders, Look::C) => (400.0, 70.0 + 44.0 * riders),
            (Element::Map, Look::C) => (372.0, 400.0),
            (Element::Map, _) => (372.0, 420.0),
            (Element::Profile, Look::A) => (372.0, 156.0),
            (Element::Profile, Look::B) => (372.0, 150.0),
            (Element::Profile, Look::C) => (372.0, 140.0),
            (Element::Histogram, look) => (
                if self.histogram_wide {
                    self.screen.0 - 2.0 * MARGIN_X
                } else {
                    1100.0
                },
                if look == Look::C { 150.0 } else { 136.0 },
            ),
            (Element::Menu, _) => (250.0, 44.0),
            (Element::Devices, _) => DEVICES,
        }
    }

    /// Where an element stands on the screen it was laid out on, and how
    /// large.
    pub fn frame(&self, element: Element) -> Frame {
        let place = self.place(element);
        let k = place.size.factor();
        let (iw, ih) = self.inner(element);
        // Never wider than the screen between its margins: the drawing is
        // made wider still at a smaller scale.
        let w = (iw * k).min(self.screen.0 - 2.0 * MARGIN_X).round();
        let h = (ih * k).round();
        Frame {
            x: place.x,
            y: place.y,
            w,
            h,
            scale: k,
            inner: (w / k, ih),
        }
    }

    /// Where an element stands on a screen `width` × `height` of the HUD's
    /// units: as [`Layout::laid_on`] it.
    pub fn frame_on(&self, element: Element, width: f32, height: f32) -> Frame {
        self.laid_on(width, height).frame(element)
    }

    /// The layout on a screen `width` × `height` of the HUD's units
    /// (another shape than the one it was laid out on): what stood by a
    /// side or a middle keeps to it, inside the screen; what takes the
    /// whole width takes the new one's. The HUD a ride shows, and the one
    /// its page shows and changes there: a layout laid on a screen and
    /// back is the same (but for what stood against a side of a screen
    /// too narrow for it).
    pub fn laid_on(&self, width: f32, height: f32) -> Self {
        if self.screen == (width, height) {
            return self.clone();
        }
        let (was_w, was_h) = self.screen;
        // Where an element `size` long at `at` on a side `whole` long goes
        // on one `now` long, `fits` long there.
        let side = |at: f32, size: f32, fits: f32, whole: f32, now: f32| {
            let middle = at + size / 2.0;
            let moved = if middle < whole / 3.0 {
                at
            } else if middle > whole * 2.0 / 3.0 {
                at + size + (now - whole) - fits
            } else {
                middle + (now - whole) / 2.0 - fits / 2.0
            };
            moved.clamp(0.0, (now - fits).max(0.0))
        };
        let mut laid = Self {
            screen: (width, height),
            ..self.clone()
        };
        for element in Element::ALL {
            let (was, now) = (self.frame(element), laid.frame(element));
            let place = laid.place_mut(element);
            place.x = side(was.x, was.w, now.w, was_w, width);
            place.y = side(was.y, was.h, now.h, was_h, height);
        }
        laid
    }

    /// The frames of the elements shown, but `but`.
    fn others(&self, but: Element) -> Vec<Frame> {
        Element::ALL
            .into_iter()
            .filter(|element| *element != but && self.place(*element).on)
            .map(|element| self.frame(element))
            .collect()
    }

    /// Whether `element`, put at `x`, `y`, covers none of the others shown.
    fn free(&self, element: Element, x: f32, y: f32) -> bool {
        let there = Frame {
            x,
            y,
            ..self.frame(element)
        };
        !self.others(element).iter().any(|o| there.overlaps(o))
    }

    /// The place nearest to `x`, `y` where `element` covers no other
    /// element shown, inside the screen: there if it is free, else just
    /// beside one of the others (a gap from it where there is room, else
    /// against it); none where the screen has no room left for it.
    pub fn clear_of(&self, element: Element, x: f32, y: f32) -> Option<(f32, f32)> {
        let frame = self.frame(element);
        let (max_x, max_y) = (
            (self.screen.0 - frame.w).max(0.0),
            (self.screen.1 - frame.h).max(0.0),
        );
        let (x, y) = (x.clamp(0.0, max_x).round(), y.clamp(0.0, max_y).round());
        let others = self.others(element);
        let free = |x: f32, y: f32| {
            let there = Frame { x, y, ..frame };
            !others.iter().any(|o| there.overlaps(o))
        };
        if free(x, y) {
            return Some((x, y));
        }
        for gap in [GAP, 0.0] {
            let (mut across, mut along) = (vec![x], vec![y]);
            for o in &others {
                across.extend([o.x - gap - frame.w, o.x + o.w + gap]);
                along.extend([o.y - gap - frame.h, o.y + o.h + gap]);
            }
            let mut nearest: Option<(f32, f32, f32)> = None;
            for to_x in across.iter().filter(|to| (0.0..=max_x).contains(*to)) {
                for to_y in along.iter().filter(|to| (0.0..=max_y).contains(*to)) {
                    let (to_x, to_y) = (to_x.round(), to_y.round());
                    let far = (to_x - x).hypot(to_y - y);
                    if free(to_x, to_y) && nearest.is_none_or(|(_, _, least)| far < least) {
                        nearest = Some((to_x, to_y, far));
                    }
                }
            }
            if let Some((to_x, to_y, _)) = nearest {
                return Some((to_x, to_y));
            }
        }
        None
    }

    /// The lines an element `w` × `h` sticks to, across and along: where
    /// its corner goes, and the line shown.
    fn magnets(&self, element: Element, w: f32, h: f32) -> (Vec<Magnet>, Vec<Magnet>) {
        let mut across = vec![
            (MARGIN_X, MARGIN_X),
            (self.screen.0 - MARGIN_X - w, self.screen.0 - MARGIN_X),
            ((self.screen.0 - w) / 2.0, self.screen.0 / 2.0),
        ];
        let mut along = vec![
            (MARGIN_Y, MARGIN_Y),
            (self.screen.1 - MARGIN_Y - h, self.screen.1 - MARGIN_Y),
            ((self.screen.1 - h) / 2.0, self.screen.1 / 2.0),
        ];
        for o in self.others(element) {
            across.extend([
                (o.x, o.x),
                (o.x + o.w - w, o.x + o.w),
                (o.x + o.w + GAP, o.x + o.w),
                (o.x - GAP - w, o.x),
                (o.x + (o.w - w) / 2.0, o.x + o.w / 2.0),
            ]);
            along.extend([
                (o.y, o.y),
                (o.y + o.h - h, o.y + o.h),
                (o.y + o.h + GAP, o.y + o.h),
                (o.y - GAP - h, o.y),
                (o.y + (o.h - h) / 2.0, o.y + o.h / 2.0),
            ]);
        }
        (across, along)
    }

    /// Where `element` goes when moved to `x`, `y`: stuck to the nearest
    /// line within [`MAGNET`] on each axis where `magnets`, inside the
    /// screen, and never on another element: beside it, the nearest place
    /// that is free (where there is none, it stays where it was).
    pub fn snap(&self, element: Element, x: f32, y: f32, magnets: bool) -> Snapped {
        let frame = self.frame(element);
        let (across, along) = self.magnets(element, frame.w, frame.h);
        let nearest = |lines: &[(f32, f32)], at: f32| {
            lines
                .iter()
                .filter(|(to, _)| (to - at).abs() <= MAGNET)
                .min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))
                .copied()
        };
        let mut snapped = Snapped {
            x,
            y,
            guides: Vec::new(),
        };
        if magnets {
            if let Some((to, line)) = nearest(&across, x) {
                snapped.x = to;
                snapped.guides.push(Guide::Upright(line));
            }
            if let Some((to, line)) = nearest(&along, y) {
                snapped.y = to;
                snapped.guides.push(Guide::Level(line));
            }
        }
        snapped.x = snapped
            .x
            .clamp(0.0, (self.screen.0 - frame.w).max(0.0))
            .round();
        snapped.y = snapped
            .y
            .clamp(0.0, (self.screen.1 - frame.h).max(0.0))
            .round();
        if !self.free(element, snapped.x, snapped.y) {
            let (x, y) = self
                .clear_of(element, snapped.x, snapped.y)
                .unwrap_or((frame.x, frame.y));
            snapped = Snapped {
                x,
                y,
                guides: Vec::new(),
            };
        }
        snapped
    }

    /// Where a push of the pad takes `element`: to the next line it
    /// sticks to that way where it covers nothing, else [`PUSH`] further,
    /// or over what stands in the way to the next free line beyond it;
    /// inside the screen, and where it is when nothing that way is free.
    pub fn pushed(&self, element: Element, push: Push) -> (f32, f32) {
        let frame = self.frame(element);
        let (across, along) = self.magnets(element, frame.w, frame.h);
        let others = self.others(element);
        let free = |x: f32, y: f32| {
            let there = Frame { x, y, ..frame };
            !others.iter().any(|o| there.overlaps(o))
        };
        let next = |lines: &[(f32, f32)], at: f32, forward: bool, level: bool| {
            let most = if level {
                (self.screen.1 - frame.h).max(0.0)
            } else {
                (self.screen.0 - frame.w).max(0.0)
            };
            let is_free = |to: f32| {
                if level {
                    free(frame.x, to)
                } else {
                    free(to, frame.y)
                }
            };
            let beyond = lines
                .iter()
                .map(|(to, _)| to.round())
                .filter(|to| {
                    if forward {
                        *to > at + 0.5
                    } else {
                        *to < at - 0.5
                    }
                })
                .filter(|to| (0.0..=most).contains(to) && is_free(*to));
            let nearest = if forward {
                beyond.fold(f32::MAX, f32::min)
            } else {
                beyond.fold(f32::MIN, f32::max)
            };
            let step = (if forward { at + PUSH } else { at - PUSH }).clamp(0.0, most);
            if (nearest - at).abs() < PUSH * 4.0 {
                nearest
            } else if is_free(step) {
                step
            } else if nearest.abs() < f32::MAX {
                nearest
            } else {
                at
            }
        };
        let (x, y) = match push {
            Push::Left => (next(&across, frame.x, false, false), frame.y),
            Push::Right => (next(&across, frame.x, true, false), frame.y),
            Push::Up => (frame.x, next(&along, frame.y, false, true)),
            Push::Down => (frame.x, next(&along, frame.y, true, true)),
        };
        (
            x.clamp(0.0, (self.screen.0 - frame.w).max(0.0)).round(),
            y.clamp(0.0, (self.screen.1 - frame.h).max(0.0)).round(),
        )
    }

    /// Moves an element there: the layout is the player's own now.
    pub fn put(&mut self, element: Element, x: f32, y: f32) {
        let place = self.place_mut(element);
        place.x = x;
        place.y = y;
        self.preset = None;
    }

    /// Changes something of an element that may change its size: what
    /// stood by the screen's right side, its middle or its bottom keeps
    /// to it. No element ends up on another: one shown again where
    /// another came to stand goes to the nearest free place, and one that
    /// grew pushes those it would cover to theirs; where the screen has
    /// no such place, nothing changes and the answer is no. One that
    /// covered another already (a layout of an older game) is left to the
    /// player.
    pub fn change(&mut self, element: Element, change: impl FnOnce(&mut Self)) -> bool {
        let was = self.clone();
        let covering = {
            let place = self.place(element);
            place.on && !self.free(element, place.x, place.y)
        };
        let (sw, sh) = self.screen;
        let before = self.frame(element);
        change(self);
        let after = self.frame(element);
        let near = |a: f32, b: f32| (a - b).abs() < 40.0;
        let left = near(before.x, MARGIN_X);
        let right = near(before.x + before.w, sw - MARGIN_X);
        let middle = near(before.x + before.w / 2.0, sw / 2.0);
        let place = self.place_mut(element);
        // What took the whole width, or stood in the middle, stays there.
        if middle && left == right {
            place.x = ((sw - after.w) / 2.0).round();
        } else if right && !left {
            place.x = sw - MARGIN_X - after.w;
        }
        if near(before.y + before.h, sh - MARGIN_Y) {
            place.y = sh - MARGIN_Y - after.h;
        }
        place.x = place.x.clamp(0.0, (sw - after.w).max(0.0));
        place.y = place.y.clamp(0.0, (sh - after.h).max(0.0));
        self.preset = None;
        let (on, x, y) = {
            let place = self.place(element);
            (place.on, place.x, place.y)
        };
        if !on || covering || self.free(element, x, y) {
            return true;
        }
        // Shown again: it finds its place. Grown: the others make room.
        let moved: Vec<Element> = if was.place(element).on {
            let grown = self.frame(element);
            Element::ALL
                .into_iter()
                .filter(|other| *other != element && self.place(*other).on)
                .filter(|other| grown.overlaps(&self.frame(*other)))
                .collect()
        } else {
            vec![element]
        };
        for one in moved {
            let (x, y) = {
                let place = self.place(one);
                (place.x, place.y)
            };
            match self.clear_of(one, x, y) {
                Some((x, y)) => {
                    let place = self.place_mut(one);
                    place.x = x;
                    place.y = y;
                }
                None => {
                    *self = was;
                    return false;
                }
            }
        }
        true
    }

    /// The elements shown that cover each other, two by two.
    pub fn overlaps(&self) -> Vec<(Element, Element)> {
        let shown: Vec<Element> = Element::ALL
            .into_iter()
            .filter(|element| self.place(*element).on)
            .collect();
        let mut pairs = Vec::new();
        for (k, a) in shown.iter().enumerate() {
            for b in &shown[k + 1..] {
                if self.frame(*a).overlaps(&self.frame(*b)) {
                    pairs.push((*a, *b));
                }
            }
        }
        pairs
    }

    /// A layout as read from a file, each element with its place: the
    /// devices' sign, which a game before 0.81 knew nothing of, where its
    /// layout ready made has it, else where the player's own leaves room
    /// near there (hidden where it leaves none).
    pub fn settled(mut self) -> Self {
        // A screen no window has: the HUD's own.
        let (w, h) = self.screen;
        if !((320.0..=20_000.0).contains(&w) && (HEIGHT - 1.0..=20_000.0).contains(&h)) {
            self.screen = (WIDTH, HEIGHT);
        }
        if self.devices.x >= 0.0 {
            return self;
        }
        let made = Self::preset(self.preset.unwrap_or(Preset::A)).devices;
        self.devices = made;
        if self.preset.is_none() {
            match self.clear_of(Element::Devices, made.x, made.y) {
                Some((x, y)) => {
                    self.devices.x = x;
                    self.devices.y = y;
                }
                None => self.devices.on = false,
            }
        }
        self
    }

    /// The layout as it is but for the camera, to tell whether it is one
    /// ready made (laid on its screen).
    pub fn is(&self, preset: Preset) -> bool {
        Self {
            camera: self.camera,
            ..Self::preset(preset).laid_on(self.screen.0, self.screen.1)
        } == Self {
            preset: Some(preset),
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_is_the_hud_a_game_starts_with_and_a_file_without_it_has() {
        let layout = Layout::default();
        assert_eq!(layout, Layout::preset(Preset::A));
        assert_eq!(layout.figures.look, Look::A);
        let read = serde_json::from_str::<Layout>("{}").unwrap().settled();
        assert_eq!(read, layout);
        // What a newer game says that this one does not know is let go,
        // and the rest kept.
        let read: Layout = serde_json::from_str(
            r#"{"preset":"d","riders":{"look":"z","x":30},"shown":["speed","wind"],"zones_width":"vast","comet":1}"#,
        )
        .unwrap();
        assert_eq!(read.riders.look, Look::A);
        assert_eq!(read.riders.x, 30.0);
        assert_eq!(read.figures_shown(), [Figure::Speed]);
        assert_eq!(read.zones_width, Width::Wide);
        assert_eq!(read.preset, None);
    }

    #[test]
    fn the_layouts_ready_made_overlap_nowhere_and_stay_on_the_screen() {
        for preset in Preset::ALL {
            let layout = Layout::preset(preset);
            assert_eq!(layout.overlaps(), [], "{preset:?}");
            assert!(layout.is(preset));
            for element in Element::ALL {
                let frame = layout.frame(element);
                assert!(
                    frame.x >= 0.0
                        && frame.y >= 0.0
                        && frame.x + frame.w <= WIDTH
                        && frame.y + frame.h <= HEIGHT,
                    "{preset:?} {element:?} {frame:?}"
                );
            }
        }
        // A's band is in the middle, its bar of zones under it as wide.
        let a = Layout::preset(Preset::A);
        let band = a.frame(Element::Figures);
        let zones = a.frame(Element::Zones);
        assert_eq!(band.x + band.w / 2.0, WIDTH / 2.0);
        assert_eq!((zones.x, zones.w), (band.x, band.w));
        assert_eq!(zones.y, band.y + band.h + 10.0);
    }

    #[test]
    fn a_moved_element_sticks_to_the_edges_the_middle_and_the_others() {
        let layout = Layout::preset(Preset::A);
        let map = layout.frame(Element::Map);
        // Near the right side: against its margin.
        let s = layout.snap(Element::Map, WIDTH - map.w - 10.0, 30.0, true);
        assert_eq!(s.x, WIDTH - MARGIN_X - map.w);
        assert!(s.guides.contains(&Guide::Upright(WIDTH - MARGIN_X)));
        // Near the middle: on it.
        let s = layout.snap(Element::Map, (WIDTH - map.w) / 2.0 + 12.0, 400.0, true);
        assert_eq!(s.x, ((WIDTH - map.w) / 2.0).round());
        // Under the profile, a gap from it.
        let profile = layout.frame(Element::Profile);
        let s = layout.snap(Element::Menu, 1520.0, profile.y + profile.h + 20.0, true);
        assert_eq!(s.y, profile.y + profile.h + GAP);
        assert_eq!(s.x, profile.x);
        // Without the magnets, where it was let go, inside the screen.
        let s = layout.snap(Element::Map, 1531.4, -50.0, false);
        assert_eq!((s.x, s.y), (1531.0, 0.0));
        assert!(s.guides.is_empty());
    }

    #[test]
    fn the_pad_pushes_an_element_from_one_line_to_the_next() {
        let mut layout = Layout::preset(Preset::A);
        // Without the devices' sign, whose lines are near the reminder's.
        layout.devices.on = false;
        let menu = layout.frame(Element::Menu);
        // From the middle, left: nothing to stick to near enough, so a
        // push's length.
        let (x, y) = layout.pushed(Element::Menu, Push::Left);
        assert_eq!((x, y), (menu.x - PUSH, menu.y));
        // Up: the next lines that way are far: a push's length too.
        let (_, up) = layout.pushed(Element::Menu, Push::Up);
        assert_eq!(up, menu.y - PUSH);
        // Down: every line there would put it on the histogram, and so
        // would a push's length: it stays where it is.
        let (_, y) = layout.pushed(Element::Menu, Push::Down);
        assert_eq!(y, menu.y);
        // Moved next to the map, a push right sticks it against it.
        let mut near = layout.clone();
        near.put(Element::Menu, 1200.0, 600.0);
        let (x, _) = near.pushed(Element::Menu, Push::Right);
        assert_eq!(x, 1524.0 - GAP - 250.0);
        layout.put(Element::Menu, x, y);
        assert_eq!(layout.preset, None);
    }

    #[test]
    fn what_changes_an_element_s_size_keeps_it_to_its_side() {
        let mut layout = Layout::preset(Preset::A);
        // The bar of zones narrower: still in the middle.
        layout.change(Element::Zones, |l| l.zones_width = Width::Narrow);
        let zones = layout.frame(Element::Zones);
        assert_eq!(zones.w, 360.0);
        assert_eq!(zones.x + zones.w / 2.0, WIDTH / 2.0);
        // The map larger: still against the right side, and the profile
        // under it makes room.
        assert!(layout.change(Element::Map, |l| l.map.size = Size::Large));
        let map = layout.frame(Element::Map);
        assert_eq!(map.x + map.w, WIDTH - MARGIN_X);
        assert!(layout.frame(Element::Profile).y >= map.y + map.h);
        assert_eq!(layout.overlaps(), []);
        // The histogram in the middle only: still at the bottom, centred.
        layout.change(Element::Histogram, |l| l.histogram_wide = false);
        let h = layout.frame(Element::Histogram);
        assert_eq!(h.y + h.h, HEIGHT - MARGIN_Y);
        assert_eq!(h.x + h.w / 2.0, WIDTH / 2.0);
        assert_eq!(layout.preset, None);
        assert!(!layout.is(Preset::A));
    }

    #[test]
    fn nothing_is_put_or_grows_on_another_element() {
        let mut layout = Layout::preset(Preset::A);
        let riders = layout.frame(Element::Riders);
        let map = layout.frame(Element::Map);
        // The reminder, small, let go on the riders' list near its right
        // side: just beside it, a gap from it.
        let s = layout.snap(Element::Menu, riders.x + riders.w - 30.0, 400.0, false);
        assert_eq!((s.x, s.y), (riders.x + riders.w + GAP, 400.0));
        // Dragged onto the riders' list: off it, as near as can be to
        // where it was let go.
        let s = layout.snap(Element::Map, riders.x + 40.0, riders.y + 30.0, false);
        let there = Frame {
            x: s.x,
            y: s.y,
            ..map
        };
        assert!(!there.overlaps(&riders));
        layout.put(Element::Map, s.x, s.y);
        assert_eq!(layout.overlaps(), []);

        // Every place of the screen asked for ends on nothing.
        for x in (0..1920).step_by(96) {
            for y in (0..1080).step_by(90) {
                let mut moved = layout.clone();
                let (x, y) = moved
                    .clear_of(Element::Menu, x as f32, y as f32)
                    .expect("the reminder is small: there is room");
                moved.put(Element::Menu, x, y);
                assert_eq!(moved.overlaps(), [], "at {x}, {y}");
            }
        }
        // The pad never pushes one onto another either.
        let mut pushed = Layout::preset(Preset::A);
        for push in [Push::Down, Push::Left, Push::Up, Push::Right]
            .into_iter()
            .cycle()
            .take(60)
        {
            let (x, y) = pushed.pushed(Element::Menu, push);
            pushed.put(Element::Menu, x, y);
            assert_eq!(pushed.overlaps(), [], "after {push:?}");
        }
        // Grown where the others cannot make room: refused, nothing moved.
        let mut grown = Layout::preset(Preset::A);
        let took = grown.change(Element::Riders, |l| l.riders.size = Size::Large);
        assert_eq!(grown.overlaps(), []);
        assert_eq!(took, grown.riders.size == Size::Large);
        // Shown again where another came to stand: beside it.
        let mut shown = Layout::preset(Preset::A);
        assert!(shown.change(Element::Map, |l| l.map.on = false));
        let (x, y) = (map.x + 10.0, map.y + 10.0);
        shown.put(Element::Menu, x, y);
        assert!(shown.change(Element::Map, |l| l.map.on = true));
        assert_eq!(shown.overlaps(), []);
        // No room anywhere: nothing changes, and it is said.
        let mut full = Layout::preset(Preset::A);
        full.put(Element::Histogram, 0.0, 300.0);
        full.histogram.on = false;
        let before = full.clone();
        let took = full.change(Element::Histogram, |l| {
            l.histogram.on = true;
            l.histogram.size = Size::Large;
            l.histogram_wide = true;
        });
        assert_eq!(took, full.overlaps().is_empty());
        if !took {
            assert_eq!(full, before);
        }
    }

    #[test]
    fn a_layout_of_before_the_devices_sign_gets_it_where_there_is_room() {
        let without = |layout: &Layout| {
            let mut said = serde_json::to_value(layout).expect("a layout");
            said.as_object_mut().expect("an object").remove("devices");
            serde_json::from_value::<Layout>(said).expect("read again")
        };
        // A layout ready made: where that one has it.
        for preset in Preset::ALL {
            let read = without(&Layout::preset(preset)).settled();
            assert_eq!(read, Layout::preset(preset), "{preset:?}");
        }
        // The player's own, something standing where A has the sign:
        // beside it, on nothing.
        let mut own = Layout::preset(Preset::A);
        let sign = own.frame(Element::Devices);
        own.devices.on = false;
        own.put(Element::Menu, sign.x - 100.0, sign.y);
        let read = without(&own).settled();
        assert!(read.devices.on);
        assert_eq!(read.overlaps(), []);
        assert_eq!(read.preset, None);
        // A file that says where it is keeps it there.
        let mut moved = Layout::preset(Preset::A);
        moved.put(Element::Devices, 700.0, 500.0);
        let said = serde_json::to_string(&moved).expect("a layout");
        let read = serde_json::from_str::<Layout>(&said)
            .expect("read")
            .settled();
        assert_eq!((read.devices.x, read.devices.y), (700.0, 500.0));
    }

    #[test]
    fn covering_another_is_said() {
        let mut layout = Layout::preset(Preset::A);
        layout.put(Element::Map, 30.0, 40.0);
        assert_eq!(layout.overlaps(), [(Element::Riders, Element::Map)]);
        layout.riders.on = false;
        assert_eq!(layout.overlaps(), []);
    }

    #[test]
    fn on_another_screen_what_stood_by_a_side_keeps_to_it() {
        let layout = Layout::preset(Preset::A);
        // 16:10 at 1080 units high is narrower; 21:9 wider.
        for width in [1728.0, 2520.0] {
            let map = layout.frame_on(Element::Map, width, HEIGHT);
            assert_eq!(map.x + map.w, width - MARGIN_X);
            let band = layout.frame_on(Element::Figures, width, HEIGHT);
            assert_eq!(band.x + band.w / 2.0, width / 2.0);
            let riders = layout.frame_on(Element::Riders, width, HEIGHT);
            assert_eq!(riders.x, MARGIN_X);
        }
    }

    #[test]
    fn the_screen_of_a_window_is_1080_units_high_at_least() {
        assert_eq!(screen_of(1920.0, 1080.0), (1920.0, 1080.0));
        assert_eq!(screen_of(2560.0, 1080.0), (2560.0, 1080.0));
        // Lower: the HUD drawn smaller, its screen as high as its own.
        assert_eq!(screen_of(1600.0, 900.0), (1920.0, 1080.0));
        assert_eq!(screen_of(2646.0, 1108.0), (2646.0, 1108.0));
        // Narrower: as wide as a 16:9 one, higher. A tablet of 2560 × 1600
        // (its menus 1765 × 1103), a laptop of 1920 × 1200.
        let (w, h) = screen_of(1765.0, 1103.0);
        assert_eq!((w.round(), h.round()), (1920.0, 1200.0));
        let (w, h) = screen_of(1745.0, 1090.0);
        assert_eq!((w.round(), h.round()), (1920.0, 1199.0));
    }

    /// What stands apart at 16:9 stands apart at 16:10 and at 4:3.
    #[test]
    fn the_layouts_ready_made_keep_apart_on_a_narrower_screen() {
        for preset in Preset::ALL {
            let shown = |layout: &Layout| -> Vec<(Element, Frame)> {
                Element::ALL
                    .into_iter()
                    .filter(|element| layout.place(*element).on)
                    .map(|element| (element, layout.frame(element)))
                    .collect()
            };
            let made = Layout::preset(preset);
            let apart = |frames: &[(Element, Frame)]| -> Vec<(Element, Element)> {
                let mut over = Vec::new();
                for (i, (a, fa)) in frames.iter().enumerate() {
                    for (b, fb) in &frames[i + 1..] {
                        if fa.overlaps(fb) {
                            over.push((*a, *b));
                        }
                    }
                }
                over
            };
            let wide = apart(&shown(&made));
            for (width, height) in [(1765.0, 1103.0), (1440.0, 1080.0)] {
                let (w, h) = screen_of(width, height);
                let laid = made.laid_on(w, h);
                assert_eq!(apart(&shown(&laid)), wide, "{preset:?} on {w} × {h}");
            }
        }
    }

    #[test]
    fn a_layout_is_shown_and_changed_on_the_screen_s_own_shape() {
        let wide = (2560.0, 1080.0);
        for preset in Preset::ALL {
            let made = Layout::preset(preset);
            let laid = made.laid_on(wide.0, wide.1);
            assert_eq!(laid.screen, wide);
            // Still the layout ready made, on that screen, covering
            // nothing, all of it on it.
            assert!(laid.is(preset), "{preset:?}");
            assert_eq!(laid.overlaps(), [], "{preset:?}");
            for element in Element::ALL {
                let frame = laid.frame(element);
                assert!(
                    frame.x >= 0.0 && frame.x + frame.w <= wide.0,
                    "{preset:?} {element:?}"
                );
                // Where a ride shows it.
                assert_eq!(made.frame_on(element, wide.0, wide.1), frame);
            }
            // Back on 16:9, as it was.
            assert_eq!(laid.laid_on(WIDTH, HEIGHT), made, "{preset:?}");
        }
        let a = Layout::preset(Preset::A).laid_on(wide.0, wide.1);
        // The map against the right side, the band in the middle, the
        // riders on the left, the histogram across the whole width.
        let map = a.frame(Element::Map);
        assert_eq!(map.x + map.w, wide.0 - MARGIN_X);
        let band = a.frame(Element::Figures);
        assert_eq!(band.x + band.w / 2.0, wide.0 / 2.0);
        assert_eq!(a.frame(Element::Riders).x, MARGIN_X);
        let histogram = a.frame(Element::Histogram);
        assert_eq!(
            (histogram.x, histogram.w),
            (MARGIN_X, wide.0 - 2.0 * MARGIN_X)
        );

        // Moved on that screen, it sticks to that screen's side; and a
        // ride on it shows it exactly where it was put.
        let mut own = a.clone();
        let menu = own.frame(Element::Menu);
        let s = own.snap(Element::Menu, wide.0 - menu.w - 30.0, 600.0, true);
        assert_eq!(s.x, wide.0 - MARGIN_X - menu.w);
        own.put(Element::Menu, s.x, s.y);
        assert!(!own.is(Preset::A));
        let ridden = own.frame_on(Element::Menu, wide.0, wide.1);
        assert_eq!((ridden.x, ridden.y), (s.x, s.y));
        // On 16:9 then, still against the right side.
        let narrow = own.frame_on(Element::Menu, WIDTH, HEIGHT);
        assert_eq!(narrow.x + narrow.w, WIDTH - MARGIN_X);

        // Kept in the file with its screen; a file that says none was
        // laid out on 16:9, and one that says a screen no window has is
        // read as if it said none.
        let said = serde_json::to_string(&own).expect("a layout");
        let read = serde_json::from_str::<Layout>(&said)
            .expect("read")
            .settled();
        assert_eq!(read, own);
        let mut said = serde_json::to_value(&own).expect("a layout");
        said["screen"] = serde_json::json!([0.0, -3.0]);
        let read = serde_json::from_value::<Layout>(said)
            .expect("read")
            .settled();
        assert_eq!(read.screen, (WIDTH, HEIGHT));
    }

    #[test]
    fn sizes_follow_what_is_shown() {
        let mut layout = Layout::preset(Preset::A);
        assert_eq!(layout.frame(Element::Riders).h, 96.0 + 54.0 * 7.0);
        layout.ahead = 9;
        assert_eq!(layout.ahead(), 5);
        layout.shown.retain(|figure| figure.main());
        assert_eq!(layout.frame(Element::Figures).h, 172.0);
        layout.figures.size = Size::Small;
        assert_eq!(layout.frame(Element::Figures).w, 935.0);
        // Never wider than the screen.
        layout.histogram.size = Size::Large;
        assert_eq!(layout.frame(Element::Histogram).w, WIDTH - 2.0 * MARGIN_X);
    }
}
