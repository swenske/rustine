//! The weather: fine, hazy, overcast, foggy, rainy, or in winter snowy.
//!
//! A ride's weather is drawn when it starts, then changes now and then
//! (every fifteen to thirty minutes of riding), going from one to the
//! next over a minute; the settings can hold it to one. A shower is
//! shorter: five minutes at most from its first drops to its last, the
//! rain thinning out over its last minute and a half; while it rains or
//! snows, it falls harder and less by turns ([`squall`]); when the sun comes
//! out after it, a rainbow stands opposite the sun for a while
//! ([`Weather::rainbow`], `rainbow.rs`). Elsewhere (the menus) it is
//! fine. Where a route says what the weather is like there month by month
//! (`rustine_world::Normals`), the month's days of rain make the rides
//! start wet and the grey turn to rain more or less often, and snow falls
//! and lies in winter only where it is cold enough ([`Local`]).
//!
//! What it changes, blended: how much of the sun gets through, how grey
//! the sky is, how many clouds there are (more layers of them shown), how
//! far one sees through the haze, the light around, and the rain, a
//! curtain of streaks around the camera, as many of its layers shown as
//! it rains hard ([`falling`]). `daylight.rs` puts it together
//! with the hour.
//!
//! As with the hour, nothing here changes a material: where rays are
//! traced, that would have their world made again. Clouds and rain are
//! shown or hidden.
//!
//! Here: the kinds of weather, what each does, and how it turns; the rain's
//! streaks. What draws the game shows them.

use glam::{Vec2, Vec3};

use crate::config::WeatherChoice;
use crate::geometry::{FlatMesh, rgb};
use crate::life::dice;
use crate::season::Season;

/// What the weather is like where a route is, in the month of the ride:
/// how often it rains against most places (1, as the game has always had
/// it; the month's days with a millimetre of rain, over ten), and how
/// much of what falls in winter is snow and lies (1 where the month's mean
/// is at freezing, none from 5 °C).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Local {
    pub wet: f32,
    pub cold: f32,
}

impl Local {
    /// Where nothing is said: as the game has always had it.
    pub const AS_EVER: Self = Self {
        wet: 1.0,
        cold: 1.0,
    };

    /// From what a route says of its weather (nothing: as ever), in a
    /// month, 1 to 12.
    pub fn of(normals: Option<&rustine_world::Normals>, month: u32) -> Self {
        match normals.and_then(|normals| normals.month(month)) {
            Some((mean_c, rain_days)) => Self {
                wet: (rain_days / 10.0).clamp(0.25, 2.0),
                cold: ((5.0 - mean_c) / 5.0).clamp(0.0, 1.0),
            },
            None => Self::AS_EVER,
        }
    }
}

/// The air's temperature where the rider is, °C, as the place has it in
/// that month (`normals`: the means of its days' lowest and highest, else
/// its mean and four degrees either side), at that hour: the lowest at
/// dawn (6 h), the highest at 15 h; `above_m` metres above the route's
/// mean height, 6.5 °C a kilometre less; and as the weather of the moment
/// has it: grey skies narrow the day's swing by up to a half, and what
/// falls cools it by up to 3 °C. None where the route says nothing of its
/// weather.
pub fn temperature(
    normals: &rustine_world::Normals,
    month: u32,
    hour: f32,
    conditions: &Conditions,
    above_m: f32,
) -> Option<f32> {
    use std::f32::consts::PI;
    let (mean, _) = normals.month(month)?;
    let (low, high) = normals.range(month).unwrap_or((mean - 4.0, mean + 4.0));
    let hour = hour.rem_euclid(24.0);
    // How far from the night's cold to the day's warmth, 0 to 1.
    let warm = if (DAWN_H..WARMEST_H).contains(&hour) {
        (1.0 - (PI * (hour - DAWN_H) / (WARMEST_H - DAWN_H)).cos()) / 2.0
    } else {
        let since = (hour - WARMEST_H).rem_euclid(24.0);
        (1.0 + (PI * since / (24.0 - WARMEST_H + DAWN_H)).cos()) / 2.0
    };
    let middle = (low + high) / 2.0;
    let swing = (high - low) / 2.0 * (1.0 - 0.5 * conditions.grey.clamp(0.0, 1.0));
    let falling = conditions.rain.max(conditions.snow).clamp(0.0, 1.0);
    Some(middle + swing * (2.0 * warm - 1.0) - 3.0 * falling - 0.0065 * above_m)
}

/// The coldest hour of the day, and the warmest.
const DAWN_H: f32 = 6.0;
const WARMEST_H: f32 = 15.0;

impl Default for Local {
    fn default() -> Self {
        Self::AS_EVER
    }
}

/// The kinds of weather.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fine,
    Hazy,
    Overcast,
    Fog,
    Rain,
    Snow,
}

impl Kind {
    #[cfg(test)]
    pub const ALL: [Self; 6] = [
        Self::Fine,
        Self::Hazy,
        Self::Overcast,
        Self::Fog,
        Self::Rain,
        Self::Snow,
    ];

    /// What falls is snow in winter, and rain the rest of the year.
    pub fn in_season(self, season: Season) -> Self {
        match (self, season) {
            (Self::Rain, Season::Winter) => Self::Snow,
            (Self::Snow, Season::Spring | Season::Summer | Season::Autumn) => Self::Rain,
            (kind, _) => kind,
        }
    }

    /// What it does.
    pub fn conditions(self) -> Conditions {
        let (sun, grey, cover, seeing_m, around, rain) = match self {
            Self::Fine => (1.0, 0.0, 0.0, None, 1.0, 0.0),
            Self::Hazy => (0.7, 0.3, 0.45, Some(2600.0), 1.1, 0.0),
            Self::Overcast => (0.25, 0.75, 1.0, Some(1800.0), 1.35, 0.0),
            Self::Fog => (0.3, 0.8, 0.5, Some(260.0), 1.3, 0.0),
            Self::Rain => (0.18, 0.85, 1.0, Some(900.0), 1.3, 1.0),
            Self::Snow => (0.3, 0.8, 1.0, Some(600.0), 1.4, 0.0),
        };
        Conditions {
            sun,
            grey,
            cover,
            seeing_m: seeing_m.unwrap_or(FAR_M),
            around,
            rain,
            snow: if self == Self::Snow { 1.0 } else { 0.0 },
            // A breeze on a fine day, still air in a fog, a wind with the
            // rain.
            wind: match self {
                Self::Fine => 0.3,
                Self::Hazy => 0.2,
                Self::Overcast => 0.45,
                Self::Fog => 0.08,
                Self::Rain => 0.75,
                Self::Snow => 0.3,
            },
        }
    }

    /// Where the weather may go from here: fine weather does not turn to
    /// rain at once, nor fog to fine; after a shower the sky clears, or
    /// stays grey.
    pub fn next(self, roll: f32) -> Self {
        self.next_in(roll, Local::AS_EVER)
    }

    /// The same where it rains more or less often than most places
    /// (`local.wet`): the grey turns to rain as often as that.
    pub fn next_in(self, roll: f32, local: Local) -> Self {
        if self == Self::Overcast {
            let rain = (2.0 / 3.0 * local.wet).clamp(0.15, 0.9);
            return if roll < rain / 2.0 || roll >= 1.0 - rain / 2.0 {
                Self::Rain
            } else {
                Self::Hazy
            };
        }
        let choices: &[Self] = match self {
            Self::Fine => &[Self::Hazy, Self::Hazy, Self::Fog],
            Self::Hazy => &[Self::Fine, Self::Overcast, Self::Fine],
            Self::Overcast => &[Self::Rain, Self::Hazy, Self::Rain],
            Self::Fog => &[Self::Hazy, Self::Overcast, Self::Hazy],
            Self::Rain => &[Self::Overcast, Self::Hazy, Self::Fine],
            Self::Snow => &[Self::Overcast, Self::Overcast, Self::Hazy],
        };
        choices[((roll * choices.len() as f32) as usize).min(choices.len() - 1)]
    }

    /// The weather a ride starts with: fine more often than not.
    pub fn first(roll: f32) -> Self {
        Self::first_in(roll, Local::AS_EVER)
    }

    /// The same where it rains more or less often than most places: as
    /// many rides start in the rain, and grey, as that.
    pub fn first_in(roll: f32, local: Local) -> Self {
        let rain = (0.12 * local.wet).min(0.3);
        let overcast = (0.15 * local.wet.sqrt()).min(0.25);
        let fine = 1.0 - rain - overcast - 0.08 - 0.20;
        match roll {
            r if r < fine => Self::Fine,
            r if r < fine + 0.20 => Self::Hazy,
            r if r < fine + 0.20 + overcast => Self::Overcast,
            r if r < 1.0 - rain => Self::Fog,
            _ => Self::Rain,
        }
    }

    /// What falls, as the season and the cold have it: in winter snow,
    /// where it is cold enough (`roll` against `local.cold`), else rain.
    pub fn in_season_at(self, season: Season, local: Local, roll: f32) -> Self {
        match self.in_season(season) {
            Self::Snow if roll >= local.cold => Self::Rain,
            kind => kind,
        }
    }

    /// How long it holds, seconds of riding, at least and at most: a
    /// shower is shorter than the rest (with the minute it comes in and the
    /// minute and a half it goes out over, it falls five minutes at most).
    pub fn holds(self) -> (f32, f32) {
        match self {
            Self::Rain | Self::Snow => (90.0, 150.0),
            _ => (15.0 * 60.0, 30.0 * 60.0),
        }
    }

    /// How long it takes to turn from this weather to the next, seconds:
    /// what falls thins out more slowly.
    pub fn turns_s(self) -> f32 {
        match self {
            Self::Rain | Self::Snow => 90.0,
            _ => TURNS_S,
        }
    }

    /// Whether the sun gets through it, after a shower: what a rainbow
    /// needs.
    fn sunny(self) -> bool {
        matches!(self, Self::Fine | Self::Hazy)
    }

    pub fn from_choice(choice: WeatherChoice) -> Option<Self> {
        match choice {
            WeatherChoice::Changing => None,
            WeatherChoice::Fine => Some(Self::Fine),
            WeatherChoice::Hazy => Some(Self::Hazy),
            WeatherChoice::Overcast => Some(Self::Overcast),
            WeatherChoice::Fog => Some(Self::Fog),
            WeatherChoice::Rain => Some(Self::Rain),
            WeatherChoice::Snow => Some(Self::Snow),
        }
    }
}

/// How far one sees in fine weather, metres: the route's own haze then.
pub const FAR_M: f32 = 1.0e6;

/// What the weather does, each from 0 to 1 unless said.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Conditions {
    /// The share of the sun (or the moon) that gets through.
    pub sun: f32,
    /// How grey the sky is.
    pub grey: f32,
    /// How many clouds: 0 the few of fine weather, 1 overcast.
    pub cover: f32,
    /// How far one sees, metres.
    pub seeing_m: f32,
    /// The light around, as a share of a fine day's (more under clouds).
    pub around: f32,
    /// How hard it rains.
    pub rain: f32,
    /// How hard it snows.
    pub snow: f32,
    /// How hard the wind blows: what sways in it sways by as much.
    pub wind: f32,
}

impl Conditions {
    /// The haze of a place (`base`: where it starts and where it hides
    /// all, metres) under this weather: no further than one sees, and
    /// starting nearer where one does not see far.
    pub fn haze(&self, base: (f32, f32)) -> (f32, f32) {
        let end = base.1.min(self.seeing_m);
        let start = if self.seeing_m < FAR_M {
            base.0.min(end * 0.08)
        } else {
            base.0
        };
        (start, end)
    }

    /// Where this weather hides the land sooner than a fine day's haze
    /// does (fog, rain, snow): as far as anything is seen, beyond which
    /// nothing need be drawn.
    pub fn hiding_beyond(&self, base: (f32, f32)) -> Option<f32> {
        (self.seeing_m < FAR_M).then(|| self.haze(base).1)
    }

    pub fn blend(self, to: Self, t: f32) -> Self {
        if t <= 0.0 {
            return self;
        }
        if t >= 1.0 {
            return to;
        }
        let t = t * t * (3.0 - 2.0 * t);
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self {
            sun: mix(self.sun, to.sun),
            grey: mix(self.grey, to.grey),
            cover: mix(self.cover, to.cover),
            // Through the log of it: from 4 km to 250 m is not linear.
            seeing_m: mix(self.seeing_m.ln(), to.seeing_m.ln()).exp(),
            around: mix(self.around, to.around),
            rain: mix(self.rain, to.rain),
            snow: mix(self.snow, to.snow),
            wind: mix(self.wind, to.wind),
        }
    }
}

/// How long the weather takes to turn, seconds, but from a shower.
const TURNS_S: f32 = 60.0;

/// How long a rainbow stays once the shower is over, seconds: whole, then
/// fading out.
const RAINBOW_STAYS_S: (f32, f32) = (60.0, 120.0);

/// How many layers the rain's (and the snow's) streaks are drawn in: as
/// it rains less, fewer are shown.
pub const LAYERS: usize = 5;

/// How many of the `LAYERS` show for rain (or snow) this hard, 0 to 1.
pub fn falling(amount: f32) -> usize {
    (0..LAYERS)
        .filter(|&n| amount > 0.04 + 0.19 * n as f32)
        .count()
}

/// The weather now.
#[derive(Debug, Clone, Copy)]
pub struct Weather {
    pub kind: Kind,
    /// Turning to another, and how far along, 0 to 1.
    pub turning: Option<(Kind, f32)>,
    /// Seconds left before it turns.
    pub left_s: f32,
    /// What the dice say next.
    pub roll: u32,
    pub conditions: Conditions,
    /// What falls is snow in winter.
    pub season: Season,
    /// What the weather is like where the ride is.
    pub local: Local,
    /// Seconds since a shower gave way to the sun, for a while after.
    pub cleared_s: Option<f32>,
    /// How wet the ground is, 0 to 1: it soaks under the rain and dries
    /// once the rain is over, sooner in the sun. A road shines for it.
    pub soaked: f32,
    /// Seconds the rain or the snow has been falling: it falls harder
    /// and less by turns ([`squall`]).
    pub fallen_s: f32,
}

/// How long a hard rain takes to soak the ground, seconds, and how long
/// the ground takes to dry under a grey sky; in the sun, half as long.
const SOAKS_S: f32 = 50.0;
const DRIES_S: f32 = 600.0;

impl Default for Weather {
    fn default() -> Self {
        Self::of(Kind::Fine, 0)
    }
}

impl Weather {
    pub fn of(kind: Kind, roll: u32) -> Self {
        Self {
            kind,
            turning: None,
            left_s: hold(kind, roll),
            roll,
            conditions: kind.conditions(),
            season: Season::Summer,
            local: Local::AS_EVER,
            cleared_s: None,
            // It rains: it has been raining.
            soaked: if kind == Kind::Rain { 1.0 } else { 0.0 },
            fallen_s: 0.0,
        }
    }

    /// A ride's weather as it starts: the one the player holds, else
    /// drawn by `seed` (the ride's own dice), as the season has it.
    pub fn starting(held: Option<Kind>, seed: u32, season: Season) -> Self {
        Self::starting_at(held, seed, season, Local::AS_EVER)
    }

    /// The same where the weather is as `local` says.
    pub fn starting_at(held: Option<Kind>, seed: u32, season: Season, local: Local) -> Self {
        let kind = held.unwrap_or_else(|| {
            Kind::first_in(dice(seed, 90), local).in_season_at(season, local, dice(seed, 92))
        });
        Self {
            season,
            local,
            ..Self::of(kind, seed)
        }
    }

    /// A frame of a ride later, `dt` seconds: the weather the player
    /// holds, as soon as it changes; else it holds, then turns.
    pub fn ride_on(&mut self, held: Option<Kind>, dt: f32) {
        match held {
            Some(kind) => {
                if self.kind != kind || self.turning.is_some() {
                    *self = Self {
                        season: self.season,
                        local: self.local,
                        ..Self::of(kind, self.roll)
                    };
                }
                self.fall_on(dt);
            }
            None => self.tick(dt),
        }
    }

    /// Moves the weather on by `dt` seconds of riding: it holds, then
    /// turns to the next.
    pub fn tick(&mut self, dt: f32) {
        self.cleared_s = self
            .cleared_s
            .map(|s| s + dt)
            .filter(|s| *s < RAINBOW_STAYS_S.1);
        match self.turning {
            Some((to, t)) => {
                let t = t + dt / self.kind.turns_s();
                if t >= 1.0 {
                    if self.kind == Kind::Rain && to.sunny() {
                        self.cleared_s = Some(0.0);
                    }
                    self.kind = to;
                    self.turning = None;
                    self.roll = self.roll.wrapping_add(1);
                    self.left_s = hold(to, self.roll);
                } else {
                    self.turning = Some((to, t));
                }
            }
            None => {
                self.left_s -= dt;
                if self.left_s <= 0.0 {
                    let to = self
                        .kind
                        .next_in(dice(self.roll, 91), self.local)
                        .in_season_at(self.season, self.local, dice(self.roll, 93));
                    self.turning = Some((to, 0.0));
                }
            }
        }
        self.conditions = match self.turning {
            Some((to, t)) => self.kind.conditions().blend(to.conditions(), t),
            None => self.kind.conditions(),
        };
        // The ground soaks as hard as it rains, and dries after.
        let rain = self.conditions.rain;
        self.soaked = if rain > 0.04 {
            (self.soaked + dt * rain / SOAKS_S).min(1.0)
        } else {
            let dries_s = DRIES_S * (1.0 - 0.5 * self.conditions.sun);
            (self.soaked - dt / dries_s).max(0.0)
        };
        self.fall_on(dt);
    }

    /// `dt` seconds more of what falls, while something does.
    fn fall_on(&mut self, dt: f32) {
        self.fallen_s = if self.conditions.rain > 0.04 || self.conditions.snow > 0.04 {
            self.fallen_s + dt
        } else {
            0.0
        };
    }

    /// How hard it rains and snows now, 0 to 1: as hard as the weather
    /// has it (`conditions`), less by turns ([`squall`]). What is seen
    /// and heard to fall; the ground soaks, and the air cools, as the
    /// weather has it.
    pub fn falls(&self) -> (f32, f32) {
        let now = squall(self.fallen_s);
        (self.conditions.rain * now, self.conditions.snow * now)
    }

    /// How much of a rainbow there is, 0 to 1, as far as the weather goes
    /// (`rainbow::seen` says how much the sun allows): as a shower gives
    /// way to the sun, the rain thinning out, and for a while after.
    pub fn rainbow(&self) -> f32 {
        let ease = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        match (self.turning, self.cleared_s) {
            (Some((to, t)), _) if self.kind == Kind::Rain && to.sunny() => ease((t - 0.4) / 0.35),
            (None, Some(s)) => {
                1.0 - ease((s - RAINBOW_STAYS_S.0) / (RAINBOW_STAYS_S.1 - RAINBOW_STAYS_S.0))
            }
            _ => 0.0,
        }
    }
}

/// How much of a rain or a snow falls `s` seconds after it began: all of
/// it at first, then less and more by turns, a lull every couple of
/// minutes, no two alike; never under `1 - LULLS` of it.
pub fn squall(s: f32) -> f32 {
    let wave = |period_s: f32| 0.5 - 0.5 * (s * std::f32::consts::TAU / period_s).cos();
    1.0 - LULLS * wave(140.0) * (0.55 + 0.45 * wave(53.0))
}

/// How much of it a lull takes away at most.
const LULLS: f32 = 0.45;

/// How often a rain is a storm, and how long apart its strikes are at
/// most, seconds, as hard as it rains.
const STORMY: f32 = 0.35;
const STRIKES_EVERY_S: f32 = 18.0;

impl Weather {
    /// How stormy it is, 0 to 1: a rain now and then (always, `stormy`),
    /// as hard as it rains (never snow).
    pub fn storm(&self, stormy: bool) -> f32 {
        if stormy || dice(self.roll, 93) < STORMY {
            self.conditions.rain
        } else {
            0.0
        }
    }
}

/// A stroke of lightning: the way it is from the camera (radians round
/// from +X), how far, metres, and which of the bolts' shapes it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bolt {
    pub bearing: f32,
    pub far_m: f32,
    pub shape: u32,
}

/// How bright the lightning is `t` seconds into a ride (0 dark, 1 a full
/// flash), in a storm this hard (`Weather::storm`), its dice `roll`, and
/// the bolt it comes from while it shines: a strike now and then, up to
/// every `STRIKES_EVERY_S` (more often as it storms harder), in one to
/// three flashes in under half a second.
pub fn lightning(roll: u32, t: f32, storm: f32) -> (f32, Option<Bolt>) {
    if storm < 0.2 || t < 0.0 {
        return (0.0, None);
    }
    let n = (t / STRIKES_EVERY_S).floor() as u32;
    let seed = roll ^ n.wrapping_mul(2_654_435_761);
    if dice(seed, 94) > storm {
        return (0.0, None);
    }
    let into = t - n as f32 * STRIKES_EVERY_S - dice(seed, 95) * (STRIKES_EVERY_S - 1.0);
    let flashes = 1 + (dice(seed, 96) * 3.0) as usize;
    let bright = [1.0, 0.55, 0.85];
    let shine = (0..flashes)
        .map(|k| {
            let from = [0.0, 0.14, 0.32][k];
            if (from..from + 0.07).contains(&into) {
                bright[k]
            } else {
                0.0
            }
        })
        .fold(0.0f32, f32::max);
    if shine <= 0.0 {
        return (0.0, None);
    }
    let bolt = Bolt {
        bearing: dice(seed, 97) * std::f32::consts::TAU,
        far_m: 900.0 + dice(seed, 98) * 1600.0,
        shape: (dice(seed, 99) * BOLTS as f32) as u32 % BOLTS,
    };
    (shine, Some(bolt))
}

/// How many shapes of bolts there are.
pub const BOLTS: u32 = 4;

/// A bolt of lightning, its foot at the origin, 900 m high: a crooked line
/// down from the clouds, a branch or two off it. Glowing.
pub fn bolt(shape: u32) -> FlatMesh {
    let mut m = FlatMesh::new();
    let white = [1.0, 1.0, 1.0, 1.0];
    let stroke = |m: &mut FlatMesh, from: Vec3, down: f32, steps: u32, salt: u32, wide: f32| {
        let mut at = from;
        for k in 0..steps {
            let next = at
                + Vec3::new(
                    (dice(shape ^ salt, k * 2) - 0.5) * 60.0,
                    -down / steps as f32 * (0.6 + 0.8 * dice(shape ^ salt, k * 3 + 7)),
                    (dice(shape ^ salt, k * 2 + 1) - 0.5) * 60.0,
                );
            m.beam(at, next, wide, white);
            at = next;
        }
        at
    };
    // The stroke down, then its branches from where it passed.
    let mut passed = Vec::new();
    let mut at = Vec3::new(0.0, 900.0, 0.0);
    for k in 0..4 {
        at = stroke(&mut m, at, 225.0, 6, k, 7.0);
        passed.push(at);
    }
    for branch in 0..2 {
        stroke(&mut m, passed[branch as usize], 260.0, 5, 100 + branch, 4.0);
    }
    m
}

/// The weather the player holds, if any: the command line's (`--weather`),
/// else the settings'.
pub fn held(asked: Option<WeatherChoice>, settings: WeatherChoice) -> Option<Kind> {
    asked
        .and_then(Kind::from_choice)
        .or_else(|| Kind::from_choice(settings))
}

/// Dice for a ride of its own, from the clock.
pub fn fresh_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(7, |d| d.subsec_nanos() ^ d.as_secs() as u32)
}

/// How long this weather holds, seconds of riding.
pub fn hold(kind: Kind, roll: u32) -> f32 {
    let (least, most) = kind.holds();
    least + dice(roll, 92) * (most - least)
}

/// The rain's box, metres: across, and high.
pub const RAIN_BOX: Vec2 = Vec2::new(36.0, 14.0);
pub const RAIN_STREAKS: u32 = 2600;
/// How fast it falls, m/s.
pub const RAIN_FALLS: f32 = 9.0;

/// The snow's flakes, in the rain's box, and how fast they fall, m/s.
pub const SNOW_FLAKES: u32 = 2200;
pub const SNOW_FALLS: f32 = 1.1;

/// The rain and the snow as drops and flakes of their own, each falling
/// where it is in the world (what draws the game's full picture:
/// crates/godot's `falling.rs`; the layers above are the lighter way):
/// how many at most, how long each falls, seconds, and the box they start
/// in around the camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fall {
    pub most: i32,
    pub falls_s: f32,
    /// Half as wide as the box is, how far above the camera its middle
    /// is, and half as high as it is, metres.
    pub half_wide_m: f32,
    pub above_m: f32,
    pub half_high_m: f32,
}

/// Drops start well above the camera and fall past it to the ground.
pub const DROPS: Fall = Fall {
    most: 4000,
    falls_s: 2.6,
    half_wide_m: 20.0,
    above_m: 14.0,
    half_high_m: 1.0,
};

/// Flakes, slow, start all around the camera: the air is full of them.
pub const FLAKES: Fall = Fall {
    most: 6000,
    falls_s: 4.0,
    half_wide_m: 20.0,
    above_m: 3.0,
    half_high_m: 5.0,
};

/// How fast the wind takes along what falls, m/s, when it blows as hard
/// as it ever does on a fine day or in the rain (1).
const CARRIES_MPS: f32 = 3.0;

/// How a drop or a flake falls in the `wind` (which way it blows on the
/// ground, east and south, as long as it is strong), m/s: down at
/// `falls`, and along with the wind; a flake, slow, nearly as much along
/// as down.
pub fn carried(wind: Vec2, falls: f32) -> Vec3 {
    Vec3::new(wind.x * CARRIES_MPS, -falls, wind.y * CARRIES_MPS)
}

/// A camera that moves further than this in a frame was put elsewhere
/// (another view, another place), metres; and the fastest it goes by,
/// m/s.
const LEAP_M: f32 = 15.0;
const FASTEST_MPS: f32 = 35.0;

/// How fast the camera goes by, m/s: it went at `before` and has `moved`
/// so far in the `dt` seconds of a frame; smoothed over a quarter of a
/// second, as a frame's own length jitters. A leap is no speed.
pub fn passing(before: Vec3, moved: Vec3, dt: f32) -> Vec3 {
    if dt <= 0.0 || moved.length() > LEAP_M {
        return before;
    }
    let now = (moved / dt).clamp_length_max(FASTEST_MPS);
    before.lerp(now, 1.0 - (-dt / 0.25).exp())
}

/// A drop of rain, around the origin: a streak along +Y, which what draws
/// it turns the way it falls.
pub fn drop() -> FlatMesh {
    let mut m = FlatMesh::new();
    let color = rgb(0xb9c3cf);
    let (a, b, w) = (Vec3::Y * -0.3, Vec3::Y * 0.3, 0.008);
    m.quad_both(
        a - Vec3::X * w,
        a + Vec3::X * w,
        b + Vec3::X * w,
        b - Vec3::X * w,
        Vec3::Z,
        color,
    );
    m.quad_both(
        a - Vec3::Z * w,
        a + Vec3::Z * w,
        b + Vec3::Z * w,
        b - Vec3::Z * w,
        Vec3::X,
        color,
    );
    m
}

/// A flake of snow, or a drop of a splash of so many metres across: a
/// small square around the origin, facing +Z, which what draws it turns
/// to the camera.
pub fn speck(across_m: f32, color: [f32; 4]) -> FlatMesh {
    let mut m = FlatMesh::new();
    let (x, y) = (Vec3::X * across_m / 2.0, Vec3::Y * across_m / 2.0);
    m.quad_both(-x - y, x - y, x + y, -x + y, Vec3::Z, color);
    m
}

/// What shelters from the rain (a bridge, a roof, the leaves of a tree, a
/// tunnel's hill) is known in a square around the camera, `SHELTER_M`
/// wide and as high, which follows it by steps of `SHELTER_STEP_M`: each
/// move has what stands in it looked at again from above.
pub const SHELTER_M: f32 = 64.0;
pub const SHELTER_STEP_M: f32 = 8.0;

/// Where the middle of that square is for a camera at `eye`.
pub fn shelter_at(eye: Vec3) -> Vec3 {
    (eye / SHELTER_STEP_M).round() * SHELTER_STEP_M
}

/// Flakes of snow: small white squares, every way, in the rain's box; one
/// of the `LAYERS` of them.
pub fn snow(layer: usize) -> FlatMesh {
    let mut m = FlatMesh::new();
    let color = rgb(0xf4f6f8);
    for n in (0..SNOW_FLAKES).filter(|n| *n as usize % LAYERS == layer) {
        let at = Vec3::new(
            (dice(n, 111) - 0.5) * RAIN_BOX.x,
            dice(n, 112) * RAIN_BOX.y * 2.0,
            (dice(n, 113) - 0.5) * RAIN_BOX.x,
        );
        let w = 0.025 + dice(n, 114) * 0.02;
        let turn = dice(n, 115) * std::f32::consts::TAU;
        let (across, up) = (Vec3::new(turn.cos(), 0.0, turn.sin()) * w, Vec3::Y * w);
        m.quad_both(
            at - across - up,
            at + across - up,
            at + across + up,
            at - across + up,
            Vec3::new(-turn.sin(), 0.0, turn.cos()),
            color,
        );
    }
    m
}

/// The rain's streaks, one of the `LAYERS` of them.
pub fn rain(layer: usize) -> FlatMesh {
    let mut m = FlatMesh::new();
    let color = rgb(0xb9c3cf);
    for n in (0..RAIN_STREAKS).filter(|n| *n as usize % LAYERS == layer) {
        let at = Vec3::new(
            (dice(n, 101) - 0.5) * RAIN_BOX.x,
            dice(n, 102) * RAIN_BOX.y * 2.0,
            (dice(n, 103) - 0.5) * RAIN_BOX.x,
        );
        let long = 0.45 + dice(n, 104) * 0.35;
        let (a, b) = (at, at + Vec3::new(0.04, long, 0.02));
        let w = 0.008;
        m.quad_both(
            a - Vec3::X * w,
            a + Vec3::X * w,
            b + Vec3::X * w,
            b - Vec3::X * w,
            Vec3::Z,
            color,
        );
        m.quad_both(
            a - Vec3::Z * w,
            a + Vec3::Z * w,
            b + Vec3::Z * w,
            b - Vec3::Z * w,
            Vec3::X,
            color,
        );
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fine_weather_is_the_game_as_it_was() {
        let fine = Kind::Fine.conditions();
        assert_eq!(
            (fine.sun, fine.grey, fine.cover, fine.rain),
            (1.0, 0.0, 0.0, 0.0)
        );
        assert_eq!(fine.seeing_m, FAR_M);
        assert_eq!(Weather::default().kind, Kind::Fine);
        // A fine day hides nothing more than the place's haze does.
        assert_eq!(fine.hiding_beyond((300.0, 6000.0)), None);
    }

    #[test]
    fn fog_hides_what_is_further_than_one_sees() {
        let fog = Kind::Fog.conditions();
        let beyond = fog.hiding_beyond((300.0, 6000.0));
        assert_eq!(beyond, Some(fog.seeing_m.min(6000.0)));
        assert!(beyond.is_some_and(|m| m < 2000.0), "{beyond:?}");
    }

    #[test]
    fn the_weather_holds_then_turns_over_a_minute() {
        let mut weather = Weather::of(Kind::Fine, 3);
        let holds = weather.left_s;
        assert!((15.0 * 60.0..=30.0 * 60.0).contains(&holds));
        weather.tick(holds - 1.0);
        assert!(weather.turning.is_none());
        weather.tick(2.0);
        let (to, _) = weather.turning.unwrap();
        // Fine weather does not turn to rain at once.
        assert_ne!(to, Kind::Rain);
        weather.tick(TURNS_S / 2.0);
        let halfway = weather.conditions;
        assert!(halfway.sun < 1.0 && halfway.sun > to.conditions().sun);
        weather.tick(TURNS_S);
        assert_eq!(weather.kind, to);
        assert!(weather.turning.is_none());
    }

    /// From grey weather into a shower and out of it, a second at a time:
    /// the weather each second for twelve minutes, before any other
    /// weather turns.
    #[test]
    fn a_storm_strikes_now_and_then_in_short_flashes() {
        // Over ten minutes of a hard storm: strikes, each a few flashes of
        // well under a second; nothing in fair weather.
        let (mut lit, mut strikes, mut was) = (0usize, 0usize, false);
        for step in 0..(600 * 50) {
            let t = step as f32 / 50.0;
            let (shine, bolt) = lightning(7, t, 1.0);
            assert_eq!(shine > 0.0, bolt.is_some());
            if shine > 0.0 {
                lit += 1;
                if !was {
                    strikes += 1;
                }
            }
            was = shine > 0.0;
            assert_eq!(lightning(7, t, 0.1), (0.0, None));
        }
        assert!((15..=100).contains(&strikes), "{strikes}");
        assert!((lit as f32 / 50.0) < 15.0, "{lit}");
        // A rain is stormy now and then, never another weather.
        let stormy = (0..100)
            .filter(|roll| Weather::of(Kind::Rain, *roll).storm(false) > 0.0)
            .count();
        assert!((15..60).contains(&stormy), "{stormy}");
        assert!((0..100).all(|roll| Weather::of(Kind::Fine, roll).storm(true) == 0.0));
        assert!(bolt(1).triangle_count() > 50);
    }

    fn a_shower(roll: u32) -> Vec<Weather> {
        let mut weather = Weather::of(Kind::Overcast, roll);
        weather.turning = Some((Kind::Rain, 0.0));
        (0..12 * 60)
            .map(|_| {
                weather.tick(1.0);
                weather
            })
            .collect()
    }

    #[test]
    fn a_shower_falls_five_minutes_at_most_and_thins_out() {
        for roll in 0..60 {
            let seconds = a_shower(roll);
            let wet: Vec<usize> = (0..seconds.len())
                .filter(|&s| falling(seconds[s].conditions.rain) > 0)
                .collect();
            let (first, last) = (wet[0], *wet.last().unwrap());
            // Once, from the first drops to the last.
            assert_eq!(wet.len(), last - first + 1);
            assert!((200..=300).contains(&(last - first)), "{}", last - first);
            // Hard, then less and less: every layer goes, one after the
            // other, never back.
            let going: Vec<usize> = seconds[first..=last + 1]
                .iter()
                .map(|w| falling(w.conditions.rain))
                .skip_while(|n| *n < LAYERS)
                .collect();
            assert!(going.windows(2).all(|pair| pair[1] <= pair[0]));
            for n in 0..LAYERS {
                assert!(going.contains(&n), "{n} layers never shown");
            }
        }
        assert_eq!(falling(0.0), 0);
        assert_eq!(falling(1.0), LAYERS);
        let shown: usize = (0..LAYERS).map(|n| rain(n).triangle_count()).sum();
        // Every streak in one of them: two quads, both faces.
        assert_eq!(shown, RAIN_STREAKS as usize * 8);
    }

    #[test]
    fn drops_fall_past_the_camera_inside_what_is_known_to_shelter() {
        let [drops, flakes] = [DROPS, FLAKES].map(std::hint::black_box);
        // A drop falls from above the camera to well under it.
        let fallen = drops.falls_s * RAIN_FALLS;
        assert!(drops.above_m - drops.half_high_m > 10.0);
        assert!(fallen > drops.above_m + drops.half_high_m + 5.0);
        // Flakes fill the air around it, and do not all reach the ground.
        assert!(flakes.above_m - flakes.half_high_m < 0.0);
        assert!(flakes.falls_s * SNOW_FALLS < 2.0 * flakes.half_high_m);
        // The square that knows what shelters moves only once the camera
        // has left its step, and holds every drop's start wherever the
        // camera is in it.
        let at = shelter_at(Vec3::new(101.0, 12.0, -55.0));
        assert_eq!(at, Vec3::new(104.0, 16.0, -56.0));
        assert_eq!(shelter_at(Vec3::new(103.9, 13.0, -53.0)), at);
        assert_ne!(shelter_at(Vec3::new(108.1, 12.0, -55.0)), at);
        for fall in [DROPS, FLAKES] {
            let reach = fall.half_wide_m + SHELTER_STEP_M / 2.0;
            assert!(reach < SHELTER_M / 2.0, "{fall:?}");
            let top = fall.above_m + fall.half_high_m + SHELTER_STEP_M / 2.0;
            assert!(top < SHELTER_M / 2.0, "{fall:?}");
        }
        // A drop is a streak of two crossed strips, a flake a square.
        assert_eq!(drop().triangle_count(), 8);
        assert_eq!(speck(0.04, rgb(0xffffff)).triangle_count(), 4);
    }

    #[test]
    fn what_falls_goes_with_the_wind_and_comes_at_a_rider_who_goes_fast() {
        // Without wind, straight down; in a wind, along with it: a drop
        // a little aslant, a flake nearly as much along as down.
        assert_eq!(carried(Vec2::ZERO, RAIN_FALLS), Vec3::NEG_Y * RAIN_FALLS);
        let wind = Vec2::new(0.6, -0.45);
        let (drop, flake) = (carried(wind, RAIN_FALLS), carried(wind, SNOW_FALLS));
        assert!(drop.x > 0.0 && drop.z < 0.0 && drop.y == -RAIN_FALLS);
        let aslant = |v: Vec3| Vec2::new(v.x, v.z).length() / -v.y;
        assert!(aslant(drop) > 0.15 && aslant(drop) < 0.4, "{drop}");
        assert!(aslant(flake) > 1.0, "{flake}");

        // The camera's speed is found from where it was, in a second or
        // so, whatever the frames' length, and held while nothing moves.
        let riding = Vec3::new(12.0, -1.0, 9.0);
        for frame in [1.0 / 120.0, 1.0 / 30.0, 0.1] {
            let mut speed = Vec3::ZERO;
            for _ in 0..(1.5 / frame) as usize {
                speed = passing(speed, riding * frame, frame);
            }
            assert!(speed.distance(riding) < 0.1, "{frame}: {speed}");
            assert_eq!(passing(speed, Vec3::ZERO, 0.0), speed);
            // Another view, another place: no speed in that.
            assert_eq!(passing(speed, Vec3::X * 40.0, frame), speed);
        }
        // Never faster than a descent.
        let mut speed = Vec3::ZERO;
        for _ in 0..200 {
            speed = passing(speed, Vec3::X * 10.0, 0.1);
        }
        assert!(speed.length() <= FASTEST_MPS + 1e-3);
    }

    #[test]
    fn it_rains_and_snows_harder_and_less_by_turns() {
        // All of it at first (a picture taken as a ride starts shows the
        // weather asked for), then lulls, never under half of it.
        assert_eq!(squall(0.0), 1.0);
        assert!((0..15).all(|s| squall(s as f32) > 0.95));
        let over: Vec<f32> = (0..1200).map(|s| squall(s as f32)).collect();
        let least = over.iter().copied().fold(1.0f32, f32::min);
        assert!((0.55..0.62).contains(&least), "{least}");
        assert!(over.iter().all(|now| *now <= 1.0));
        // Slowly: nothing a rider sees jump.
        assert!(over.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 0.03));
        // No two lulls alike.
        let lull = |from: usize| {
            over[from..from + 140]
                .iter()
                .copied()
                .fold(1.0f32, f32::min)
        };
        assert!((lull(0) - lull(140)).abs() > 0.02);

        // A weather that is held falls by turns too; what the weather
        // says of it (the wet ground, the cold) stays as it is.
        let mut held = Weather::of(Kind::Fine, 7);
        held.ride_on(Some(Kind::Snow), 0.0);
        assert_eq!(held.falls(), (0.0, 1.0));
        let mut least = 1.0f32;
        for _ in 0..300 {
            held.ride_on(Some(Kind::Snow), 1.0);
            least = least.min(held.falls().1);
            assert_eq!(held.conditions.snow, 1.0);
        }
        assert!(least < 0.7, "{least}");
        // Nothing falls: nothing to count; the next shower starts whole.
        held.ride_on(Some(Kind::Fine), 1.0);
        assert_eq!((held.fallen_s, held.falls()), (0.0, (0.0, 0.0)));
        // A shower that turns up by itself does the same.
        let mut shower = Weather::of(Kind::Rain, 3);
        for _ in 0..80 {
            shower.tick(1.0);
        }
        if shower.kind == Kind::Rain && shower.turning.is_none() {
            assert!(shower.falls().0 < shower.conditions.rain);
        }
    }

    #[test]
    fn the_ground_soaks_under_a_shower_and_dries_after() {
        let rains = |w: &Weather| falling(w.conditions.rain) > 0;
        for roll in 0..40 {
            let seconds = a_shower(roll);
            let first = seconds.iter().position(rains).unwrap();
            let last = seconds.iter().rposition(rains).unwrap();
            // Dry until the first drops, soaked two minutes into them, and
            // never drier while it rains.
            assert!(seconds[..first].iter().all(|w| w.soaked == 0.0));
            assert!(seconds[first + 120].soaked > 0.95, "{roll}");
            assert!(
                seconds[first..=last]
                    .windows(2)
                    .all(|pair| pair[1].soaked >= pair[0].soaked)
            );
            // Still wet a minute after the last drops (when a rainbow may
            // stand), drier and drier from then on.
            assert_eq!(seconds[last].soaked, 1.0);
            assert!(seconds[last + 60].soaked > 0.7, "{roll}");
            assert!(
                seconds[last + 1..]
                    .windows(2)
                    .all(|pair| pair[1].soaked < pair[0].soaked || pair[1].soaked == 0.0)
            );
        }
        // Dry in five minutes of sun, in some nine under a grey sky.
        let drying = |kind: Kind, seconds: usize| {
            let mut weather = Weather {
                soaked: 1.0,
                ..Weather::of(kind, 3)
            };
            for _ in 0..seconds {
                weather.tick(1.0);
            }
            assert_eq!(weather.kind, kind);
            weather.soaked
        };
        assert!(drying(Kind::Fine, 290) > 0.0 && drying(Kind::Fine, 310) == 0.0);
        assert!(drying(Kind::Overcast, 500) > 0.0 && drying(Kind::Overcast, 540) == 0.0);
        // Neither a fog nor snow wets it: ten minutes of a winter,
        // whatever its weather turns to.
        for kind in [Kind::Fog, Kind::Snow, Kind::Fine] {
            let mut weather = Weather {
                season: Season::Winter,
                ..Weather::of(kind, 5)
            };
            for _ in 0..600 {
                weather.tick(1.0);
                assert_eq!(weather.soaked, 0.0, "{:?}", weather.kind);
            }
        }
        // A rain that is held has been falling; held to something else,
        // the road is as that weather has it.
        let mut held = Weather::of(Kind::Fine, 7);
        held.ride_on(Some(Kind::Rain), 1.0);
        assert_eq!(held.soaked, 1.0);
        held.ride_on(Some(Kind::Rain), 60.0);
        assert_eq!(held.soaked, 1.0);
        held.ride_on(Some(Kind::Fine), 1.0);
        assert_eq!(held.soaked, 0.0);
    }

    #[test]
    fn a_rainbow_when_the_sun_comes_out_after_a_shower() {
        let mut seen_one = false;
        for roll in 0..40 {
            let seconds = a_shower(roll);
            // What the shower gave way to.
            let rained = seconds.iter().position(|w| w.kind == Kind::Rain).unwrap();
            let after = seconds[rained..]
                .iter()
                .find(|w| w.kind != Kind::Rain)
                .map(|w| w.kind);
            let bows: Vec<f32> = seconds.iter().map(Weather::rainbow).collect();
            let most = bows.iter().copied().fold(0.0, f32::max);
            match after {
                Some(Kind::Fine | Kind::Hazy) => {
                    seen_one = true;
                    assert!(most > 0.99);
                    // It shows while the last drops fall, and is gone two
                    // minutes after.
                    let from = bows.iter().position(|b| *b > 0.0).unwrap();
                    assert!(falling(seconds[from].conditions.rain) > 0);
                    let to = bows.iter().rposition(|b| *b > 0.0).unwrap();
                    let dry = seconds
                        .iter()
                        .rposition(|w| falling(w.conditions.rain) > 0)
                        .unwrap();
                    assert!((60..=150).contains(&(to - dry)), "{}", to - dry);
                }
                _ => assert_eq!(most, 0.0),
            }
        }
        assert!(seen_one);
        assert_eq!(Weather::of(Kind::Fine, 3).rainbow(), 0.0);
    }

    #[test]
    fn it_snows_in_winter_and_rains_the_rest_of_the_year() {
        for seed in 0..400 {
            let winter = Weather::starting(None, seed, Season::Winter);
            assert_ne!(winter.kind, Kind::Rain);
            let summer = Weather::starting(None, seed, Season::Summer);
            assert_ne!(summer.kind, Kind::Snow);
        }
        assert!(
            (0..400).any(|seed| Weather::starting(None, seed, Season::Winter).kind == Kind::Snow)
        );
        // A held snow is snow whatever the season, and a shower of snow is
        // as short as one of rain.
        assert_eq!(
            Weather::starting(Some(Kind::Snow), 3, Season::Summer).kind,
            Kind::Snow
        );
        assert!(Weather::of(Kind::Snow, 5).left_s <= 150.0);
        assert!(Kind::Snow.conditions().snow > 0.9 && Kind::Snow.conditions().rain == 0.0);
        assert!(snow(0).triangle_count() > 300);
    }

    #[test]
    fn blends_go_from_one_to_the_other() {
        let (fine, fog) = (Kind::Fine.conditions(), Kind::Fog.conditions());
        assert_eq!(fine.blend(fog, 0.0), fine);
        let all = fine.blend(fog, 1.0);
        assert!((all.seeing_m - fog.seeing_m).abs() < 1.0);
        let half = fine.blend(fog, 0.5);
        assert!(half.seeing_m < 20_000.0 && half.seeing_m > fog.seeing_m);
    }

    #[test]
    fn rides_start_fine_more_often_than_not() {
        let fine = (0..1000)
            .filter(|n| Kind::first(dice(*n, 90)) == Kind::Fine)
            .count();
        assert!((350..550).contains(&fine), "{fine}");
        for kind in Kind::ALL {
            for roll in [0.0, 0.5, 0.99] {
                assert_ne!(kind.next(roll), kind);
            }
        }
    }

    #[test]
    fn the_air_is_as_warm_as_the_place_the_hour_the_height_and_the_weather() {
        let mut normals = rustine_world::Normals {
            temperature: vec![18.0; 12],
            rain_days: vec![8.0; 12],
            low: vec![12.0; 12],
            high: vec![25.0; 12],
            ..Default::default()
        };
        let fine = Kind::Fine.conditions();
        let at =
            |normals: &rustine_world::Normals, hour: f32, conditions: &Conditions, above: f32| {
                temperature(normals, 7, hour, conditions, above).unwrap()
            };
        // The lowest at dawn, the highest at 15 h, between them on the way.
        assert!((at(&normals, 6.0, &fine, 0.0) - 12.0).abs() < 0.01);
        assert!((at(&normals, 15.0, &fine, 0.0) - 25.0).abs() < 0.01);
        let (morning, evening) = (
            at(&normals, 10.0, &fine, 0.0),
            at(&normals, 21.0, &fine, 0.0),
        );
        assert!(morning > 12.0 && morning < 25.0 && evening > 12.0 && evening < 25.0);
        assert!(at(&normals, 3.0, &fine, 0.0) < evening);
        // Up a col, colder; in the rain, colder; under grey skies, a day
        // less warm.
        assert!((at(&normals, 15.0, &fine, 500.0) - (25.0 - 3.25)).abs() < 0.01);
        assert!(at(&normals, 15.0, &Kind::Rain.conditions(), 0.0) < 21.0);
        assert!(at(&normals, 15.0, &Kind::Overcast.conditions(), 0.0) < 23.0);
        // Without its lows and highs, its mean and four degrees either side;
        // without normals for the month, nothing.
        normals.low.clear();
        assert!((at(&normals, 15.0, &fine, 0.0) - 22.0).abs() < 0.01);
        assert!(temperature(&normals, 13, 15.0, &fine, 0.0).is_none());
    }

    #[test]
    fn the_weather_is_as_the_place_has_it() {
        let normals = rustine_world::Normals {
            station: "Somewhere".to_string(),
            temperature: vec![
                1.0, 2.0, 6.0, 9.0, 13.0, 16.0, 19.0, 19.0, 15.0, 11.0, 6.0, 2.5,
            ],
            rain_days: vec![
                14.0, 12.0, 10.0, 9.0, 9.0, 3.0, 2.5, 3.0, 7.0, 11.0, 13.0, 15.0,
            ],
            ..Default::default()
        };
        // Nothing said, or a month not known: as the game always had it.
        assert_eq!(Local::of(None, 7), Local::AS_EVER);
        assert_eq!(Local::of(Some(&normals), 13), Local::AS_EVER);
        assert!((0..100).all(|k| {
            let roll = k as f32 / 100.0;
            Kind::first(roll) == Kind::first_in(roll, Local::AS_EVER)
                && Kind::Overcast.next(roll) == Kind::Overcast.next_in(roll, Local::AS_EVER)
        }));
        let wet = |local: Local| {
            (0..1000)
                .filter(|k| Kind::first_in(*k as f32 / 1000.0, local) == Kind::Rain)
                .count()
        };
        assert_eq!(wet(Local::AS_EVER), 120);
        // A dry July starts wet a quarter as often; a wet December more.
        let (july, december) = (Local::of(Some(&normals), 7), Local::of(Some(&normals), 12));
        assert!(
            wet(july) < 40 && wet(december) > 150,
            "{july:?} {december:?}"
        );
        // At freezing in January, what falls is snow; at 6 °C, rain.
        let (january, mild) = (
            Local::of(Some(&normals), 1),
            Local {
                wet: 1.0,
                cold: 0.0,
            },
        );
        assert!(january.cold > 0.75);
        assert!((0..100).all(|k| {
            Kind::Rain.in_season_at(Season::Winter, mild, k as f32 / 100.0) == Kind::Rain
        }));
        assert_eq!(
            Kind::Rain.in_season_at(Season::Winter, Local::AS_EVER, 0.99),
            Kind::Snow
        );
        // Nor does snow lie where it is mild.
        assert!(
            (0..300).all(|seed| !crate::season::Look::of_at(Season::Winter, false, seed, 0.0).snow)
        );
    }
}
