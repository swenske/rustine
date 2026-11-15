//! The weather: fine, hazy, overcast, foggy, rainy, or in winter snowy.
//!
//! A ride's weather is drawn when it starts, then changes now and then
//! (every fifteen to thirty minutes of riding; a shower lasts five to
//! ten), going from one to the next over a minute; the settings can hold
//! it to one. Elsewhere (the menus)
//! it is fine.
//!
//! What it changes, blended: how much of the sun gets through, how grey
//! the sky is, how many clouds there are (more layers of them shown), how
//! far one sees through the haze, the light around, and the rain, a
//! curtain of streaks around the camera. `daylight.rs` puts it together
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
        }
    }

    /// Where the weather may go from here: fine weather does not turn to
    /// rain at once, nor fog to fine.
    pub fn next(self, roll: f32) -> Self {
        let choices: &[Self] = match self {
            Self::Fine => &[Self::Hazy, Self::Hazy, Self::Fog],
            Self::Hazy => &[Self::Fine, Self::Overcast, Self::Fine],
            Self::Overcast => &[Self::Rain, Self::Hazy, Self::Rain],
            Self::Fog => &[Self::Hazy, Self::Overcast, Self::Hazy],
            Self::Rain | Self::Snow => &[Self::Overcast, Self::Overcast, Self::Hazy],
        };
        choices[((roll * choices.len() as f32) as usize).min(choices.len() - 1)]
    }

    /// The weather a ride starts with: fine more often than not.
    pub fn first(roll: f32) -> Self {
        match roll {
            r if r < 0.45 => Self::Fine,
            r if r < 0.65 => Self::Hazy,
            r if r < 0.80 => Self::Overcast,
            r if r < 0.88 => Self::Fog,
            _ => Self::Rain,
        }
    }

    /// How long it holds, seconds of riding, at least and at most: a
    /// shower is shorter than the rest.
    pub fn holds(self) -> (f32, f32) {
        match self {
            Self::Rain | Self::Snow => (5.0 * 60.0, 10.0 * 60.0),
            _ => (15.0 * 60.0, 30.0 * 60.0),
        }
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
        }
    }
}

/// How long the weather takes to turn, seconds.
const TURNS_S: f32 = 60.0;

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
}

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
        }
    }

    /// A ride's weather as it starts: the one the player holds, else
    /// drawn by `seed` (the ride's own dice), as the season has it.
    pub fn starting(held: Option<Kind>, seed: u32, season: Season) -> Self {
        let kind = held.unwrap_or_else(|| Kind::first(dice(seed, 90)).in_season(season));
        Self {
            season,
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
                        ..Self::of(kind, self.roll)
                    };
                }
            }
            None => self.tick(dt),
        }
    }

    /// Moves the weather on by `dt` seconds of riding: it holds, then
    /// turns to the next.
    pub fn tick(&mut self, dt: f32) {
        match self.turning {
            Some((to, t)) => {
                let t = t + dt / TURNS_S;
                if t >= 1.0 {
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
                    let to = self.kind.next(dice(self.roll, 91)).in_season(self.season);
                    self.turning = Some((to, 0.0));
                }
            }
        }
        self.conditions = match self.turning {
            Some((to, t)) => self.kind.conditions().blend(to.conditions(), t),
            None => self.kind.conditions(),
        };
    }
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

/// Flakes of snow: small white squares, every way, in the rain's box.
pub fn snow() -> FlatMesh {
    let mut m = FlatMesh::new();
    let color = rgb(0xf4f6f8);
    for n in 0..SNOW_FLAKES {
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

pub fn rain() -> FlatMesh {
    let mut m = FlatMesh::new();
    let color = rgb(0xb9c3cf);
    for n in 0..RAIN_STREAKS {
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

    #[test]
    fn a_shower_lasts_five_to_ten_minutes() {
        for roll in 0..200 {
            let shower = Weather::of(Kind::Rain, roll).left_s;
            assert!((300.0..=600.0).contains(&shower), "{shower}");
        }
        // And when the weather turns to rain, it is as short.
        let mut weather = Weather::of(Kind::Overcast, 1);
        while weather.kind != Kind::Rain {
            weather.tick(30.0);
            if weather.turning.is_some_and(|(to, _)| to != Kind::Rain) {
                weather = Weather::of(Kind::Overcast, weather.roll.wrapping_add(7));
            }
        }
        assert!(weather.left_s <= 600.0, "{}", weather.left_s);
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
        assert!(Weather::of(Kind::Snow, 5).left_s <= 600.0);
        assert!(Kind::Snow.conditions().snow > 0.9 && Kind::Snow.conditions().rain == 0.0);
        assert!(snow().triangle_count() > 1000);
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
}
