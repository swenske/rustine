//! The time of day: where the sun and the moon are, what colour the sky
//! is, and the light, the haze and the dark that follow.
//!
//! The hour is the start's in the menus (late afternoon, unless the
//! settings say otherwise) and, during a ride, goes by twelve times as
//! fast as the ride: a whole day in two hours of riding.
//!
//! One light is the sun by day and the moon by night. The night is a
//! stylised one: a dark blue sky with its stars and its moon, and a
//! road that still reads.
//!
//! The sky is painted for every pixel from a handful of colours and
//! directions ([`SkyPaint`], what [`Daylight::sky`] is made of), told
//! again only when they have changed; the haze, the light around and the
//! camera's exposure follow the same hour.
//!
//! Here: the hour and what it decides (where the sun and the moon are, the
//! light's colour and strength, the sky's colours, the haze, the dark),
//! and what the sky is painted with. What draws the game puts it on its
//! lights, its sky and its camera.

use glam::{Vec2, Vec3};

use crate::geometry::{mix, rgb};
use crate::season::Season;
use crate::weather::Conditions;

/// The exposure a camera starts from (EV100), as Blender's and Bevy's.
pub const EV100_BLENDER: f32 = 9.7;

/// Hours of the day that go by in an hour of riding: a day in two.
pub const SPEED: f32 = 12.0;

/// The hour of the day, 0 to 24, in a season.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clock {
    pub hour: f32,
    pub season: Season,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            hour: 17.0,
            season: Season::Summer,
        }
    }
}

impl Clock {
    /// The hour a ride starts at: the command line's (`--hour`), else the
    /// settings'; in `season`.
    pub fn starting(asked: Option<f32>, settings: f32, season: Season) -> Self {
        Self {
            hour: asked.unwrap_or(settings).rem_euclid(24.0),
            season,
        }
    }

    /// The light of this hour, in this season.
    pub fn daylight(&self) -> Daylight {
        Daylight::at_in(self.hour, self.season)
    }

    /// `dt` seconds of riding later: the hour moves on, `SPEED` times as
    /// fast as the ride, if time passes (the settings say so, and not
    /// `--hold-hour`).
    pub fn ride_on(&mut self, passes: bool, dt: f32) {
        if passes {
            self.hour = (self.hour + dt * SPEED / 3600.0).rem_euclid(24.0);
        }
    }
}

/// A day in France: how high the pole star is. How far north the sun is,
/// and the hour it is highest, are the season's (`Season::declination`,
/// `Season::noon`).
const LATITUDE: f32 = 46.0;

/// Where something of `declination` is at `hours` from its highest, as a
/// unit vector towards it: up is +Y, east +X, south +Z.
fn towards(hours: f32, declination: f32) -> Vec3 {
    let (lat, dec) = (LATITUDE.to_radians(), declination.to_radians());
    let h = (hours * 15.0).to_radians();
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * h.cos();
    // West of south, and south: from the hour angle.
    let west = dec.cos() * h.sin();
    let south = lat.sin() * dec.cos() * h.cos() - lat.cos() * dec.sin();
    Vec3::new(-west, up, south).normalize()
}

/// Towards the sun at `hour`, on a summer's day.
pub fn sun(hour: f32) -> Vec3 {
    sun_in(hour, Season::Summer)
}

/// Towards the moon at `hour`, on a summer's night.
pub fn moon(hour: f32) -> Vec3 {
    moon_in(hour, Season::Summer)
}

/// Towards the sun at `hour` in `season`.
pub fn sun_in(hour: f32, season: Season) -> Vec3 {
    towards(hour - season.noon(), season.declination())
}

/// Towards the moon at `hour`: full, so across the sky from the sun.
pub fn moon_in(hour: f32, season: Season) -> Vec3 {
    towards(hour - season.noon() - 12.0, -season.declination())
}

/// How high above the horizon a direction is, degrees.
fn elevation(towards: Vec3) -> f32 {
    towards.y.clamp(-1.0, 1.0).asin().to_degrees()
}

/// What a value is at `x`, from a table of keys in order: in between two,
/// the mix of both; beyond the ends, the nearest.
fn along<const N: usize>(keys: [(f32, [f32; 4]); N], x: f32) -> [f32; 4] {
    if x <= keys[0].0 {
        return keys[0].1;
    }
    for pair in keys.windows(2) {
        let ((a, va), (b, vb)) = (pair[0], pair[1]);
        if x <= b {
            let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
            return mix(va, vb, t * t * (3.0 - 2.0 * t));
        }
    }
    keys[N - 1].1
}

/// The same, for a number.
fn amount<const N: usize>(keys: [(f32, f32); N], x: f32) -> f32 {
    along(keys.map(|(k, v)| (k, [v; 4])), x)[0]
}

fn brighter(color: [f32; 4], by: f32) -> [f32; 4] {
    [color[0] * by, color[1] * by, color[2] * by, color[3]]
}

/// Everything the hour decides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Daylight {
    /// Towards the light there is: the sun, or the moon at night.
    pub light: Vec3,
    pub light_color: [f32; 4],
    pub illuminance: f32,
    pub sun: Vec3,
    pub moon: Vec3,
    /// The light around, where the sky's own light is not worked out
    /// with rays.
    pub ambient_color: [f32; 4],
    pub ambient: f32,
    /// The sky overhead and at the horizon, and the glow towards the sun
    /// low in it, with how strong it is.
    pub zenith: [f32; 4],
    pub horizon: [f32; 4],
    pub glow: [f32; 4],
    pub glow_strength: f32,
    /// How much the stars and the moon show, 0 to 1.
    pub stars: f32,
    pub moon_shown: f32,
    /// How much of the sun's disc shows, 0 to 1: none under the horizon,
    /// nor behind the clouds.
    pub sun_shown: f32,
    /// How dark it is, 0 by day, 1 at night: what the camera opens for,
    /// and what lights up.
    pub night: f32,
}

impl Daylight {
    /// The light of `hour` on a summer's day.
    pub fn at(hour: f32) -> Self {
        Self::at_in(hour, Season::Summer)
    }

    /// The light of `hour` in `season`.
    pub fn at_in(hour: f32, season: Season) -> Self {
        let (sun, moon) = (sun_in(hour, season), moon_in(hour, season));
        let (high, moon_high) = (elevation(sun), elevation(moon));
        // The sun, warm low down; nothing of it once it is well set.
        let sun_color = along(
            [
                (0.0, rgb(0xff8a4c)),
                (12.0, rgb(0xffcf96)),
                (30.0, rgb(0xffe6c2)),
                (50.0, rgb(0xfff1e0)),
            ],
            high,
        );
        let sun_lux = amount(
            [
                (-3.0, 0.0),
                (8.0, 6500.0),
                (30.0, 11_000.0),
                (60.0, 12_000.0),
            ],
            high,
        );
        // The moon, blue and much dimmer, but enough to read a road by.
        let moon_lux = amount([(-2.0, 0.0), (15.0, 1700.0)], moon_high)
            * amount([(-8.0, 1.0), (-2.0, 0.0)], high);
        let (light, light_color, illuminance) = if high > -3.0 || moon_lux <= 0.0 {
            (sun, sun_color, sun_lux)
        } else {
            (moon, rgb(0x9fb4ff), moon_lux)
        };
        let night = amount([(-12.0, 1.0), (-2.0, 0.0)], high);
        let zenith = along(
            [
                (-14.0, rgb(0x070d22)),
                (-6.0, rgb(0x1c2c5c)),
                (0.0, rgb(0x34558f)),
                (6.0, rgb(0x4b82cc)),
                (20.0, brighter(rgb(0x3f93ea), 1.4)),
            ],
            high,
        );
        let horizon = along(
            [
                (-14.0, rgb(0x16213e)),
                (-6.0, rgb(0x5e4b6b)),
                (0.0, rgb(0xeb9a64)),
                (6.0, rgb(0xf3c590)),
                (20.0, rgb(0xf2dcb3)),
            ],
            high,
        );
        let glow = along(
            [
                (-6.0, rgb(0xb8586a)),
                (0.0, rgb(0xff7e3d)),
                (8.0, rgb(0xffb26e)),
            ],
            high,
        );
        let glow_strength = amount([(-10.0, 0.0), (-3.0, 0.7), (2.0, 1.0), (16.0, 0.0)], high);
        let ambient_color = along(
            [
                (-12.0, rgb(0x6f82c8)),
                (0.0, rgb(0xd8b8b0)),
                (15.0, rgb(0xbfd0ff)),
            ],
            high,
        );
        let ambient = amount([(-12.0, 300.0), (0.0, 550.0), (15.0, 900.0)], high);
        Self {
            light,
            light_color,
            illuminance,
            sun,
            moon,
            ambient_color,
            ambient,
            zenith,
            horizon,
            glow,
            glow_strength,
            stars: amount([(-14.0, 1.0), (-6.0, 0.0)], high),
            moon_shown: amount([(-8.0, 1.0), (-1.0, 0.0)], high)
                * amount([(-2.0, 0.0), (2.0, 1.0)], moon_high),
            sun_shown: amount([(-1.0, 0.0), (1.0, 1.0)], high),
            night,
        }
    }

    /// The colour of the sky looking `towards`, from the level of the sea.
    pub fn sky(&self, towards: Vec3) -> [f32; 4] {
        self.sky_from(towards, 0.0)
    }

    /// The colour of the sky looking `towards` from so far `above` the
    /// sea, as a share of how far the sky is ([`SKY_M`]): the sky is a
    /// dome around the foot of where one stands, and from a col one
    /// looks at it higher up. The horizon's haze lies lower there and
    /// the sky is deeper at the level of the eyes.
    pub fn sky_from(&self, towards: Vec3, above: f32) -> [f32; 4] {
        // From a little below the horizon up to the zenith: haze for a
        // hand's width above the horizon, then quickly the sky's colour.
        let up = lifted(towards, above).asin();
        let height = (up + 0.12) / (std::f32::consts::FRAC_PI_2 + 0.12);
        let t = ((height - 0.07) / 0.3).clamp(0.0, 1.0);
        let mut color = mix(self.horizon, self.zenith, t * t * (3.0 - 2.0 * t));
        // Towards the sun, low down, the sky glows.
        let flat = Vec2::new(towards.x, towards.z).normalize_or_zero();
        let sun_flat = Vec2::new(self.sun.x, self.sun.z).normalize_or_zero();
        let facing = flat.dot(sun_flat).max(0.0).powi(3);
        let low = (1.0 - t).powi(2);
        color = mix(color, self.glow, facing * low * self.glow_strength);
        color
    }

    /// The same hour in this weather: less sun, a greyer sky, fewer stars,
    /// more light around under the clouds.
    pub fn weathered(mut self, c: &Conditions) -> Self {
        self.illuminance *= c.sun;
        self.ambient *= c.around;
        let lum = |x: [f32; 4]| 0.2126 * x[0] + 0.7152 * x[1] + 0.0722 * x[2];
        let level = (lum(self.zenith) + lum(self.horizon)) / 2.0;
        let grey = [level * 0.95, level * 0.98, level * 1.04, 1.0];
        self.zenith = mix(self.zenith, grey, c.grey);
        self.horizon = mix(self.horizon, grey, c.grey);
        self.glow_strength *= 1.0 - c.grey;
        self.stars *= 1.0 - c.cover;
        self.moon_shown *= 1.0 - 0.9 * c.cover;
        self.sun_shown *= 1.0 - c.grey;
        self
    }

    /// The same over a land of this climate: over the desert, a warm haze
    /// at the horizon and a paler sky by day.
    pub fn tinted(mut self, climate: rustine_world::Climate) -> Self {
        if climate == rustine_world::Climate::Desert {
            let day = 1.0 - self.night;
            self.horizon = mix(self.horizon, rgb(0xe8cf9c), 0.4 * day);
            self.zenith = mix(self.zenith, rgb(0xb9d3e6), 0.15 * day);
        }
        self
    }

    /// The camera opens up in the dark, as eyes do.
    pub fn exposure(&self) -> f32 {
        EV100_BLENDER - 1.6 * self.night
    }
}

/// From when the evening's lamps are lit, and the night's.
pub const EVENING: f32 = 0.04;
pub const LATE: f32 = 0.6;

/// How far what is drawn in the sky is (a rainbow, a shooting star): past
/// everything drawn of a route, inside what the camera sees.
pub const SKY_M: f32 = 5200.0;

/// How high on the sky's dome one looks, looking `towards` from `above`
/// its middle (a share of its radius): the sine of that height, seen
/// from the middle.
fn lifted(towards: Vec3, above: f32) -> f32 {
    let (above, y) = (above.clamp(0.0, HIGHEST), towards.y.clamp(-1.0, 1.0));
    // How far along the look the dome is.
    let along = -above * y + (above * above * (y * y - 1.0) + 1.0).sqrt();
    (above + along * y).clamp(-1.0, 1.0)
}

/// How high the sky is looked at from, at most, as a share of how far it
/// is: no road goes so high.
const HIGHEST: f32 = 0.9;
/// How much higher or lower the eye has to be for the sky to be painted
/// again, metres.
const HIGHER_M: f32 = 25.0;
/// How wide the moon is drawn, radians: four times what it is, or nobody
/// would see it.
pub const MOON_RADIUS: f32 = 0.018;

/// What the sky is painted with: the colours and the directions that
/// make [`Daylight::sky_from`], and what shows on it. What draws the game
/// paints every pixel of the sky from them (crates/godot's
/// `shaders/sky.gdshader`, which is [`Daylight::sky_from`] again), and is told
/// them again only once they have [`SkyPaint::changed`]: what reflects
/// the sky is made again each time. Colours are linear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyPaint {
    pub zenith: [f32; 3],
    pub horizon: [f32; 3],
    pub glow: [f32; 3],
    pub glow_strength: f32,
    /// Towards the sun and the moon.
    pub sun: Vec3,
    pub moon: Vec3,
    /// How much the stars and the moon show, and the moon's colour.
    pub stars: f32,
    pub moon_shown: f32,
    pub moon_color: [f32; 3],
    /// How much of the sun's disc shows, and its colour.
    pub sun_shown: f32,
    pub sun_color: [f32; 3],
    /// How far above the sea the sky is looked at from, as a share of
    /// how far it is ([`Daylight::sky_from`]).
    pub above: f32,
}

impl Daylight {
    /// What its sky is painted with, seen from `above_m` the sea; the
    /// sun's disc only where one is drawn (`sun_disc`).
    pub fn painted(&self, sun_disc: bool, above_m: f32) -> SkyPaint {
        let rgb3 = |c: [f32; 4]| [c[0], c[1], c[2]];
        SkyPaint {
            zenith: rgb3(self.zenith),
            horizon: rgb3(self.horizon),
            glow: rgb3(self.glow),
            glow_strength: self.glow_strength,
            sun: self.sun,
            moon: self.moon,
            stars: self.stars,
            moon_shown: self.moon_shown,
            moon_color: rgb3(rgb(0xf4f1e6)),
            sun_shown: if sun_disc { self.sun_shown } else { 0.0 },
            // While the sun is up, the light is the sun's.
            sun_color: rgb3(self.light_color),
            above: (above_m / SKY_M).clamp(0.0, HIGHEST),
        }
    }
}

impl SkyPaint {
    /// Whether the sky painted with `self` shows another picture than the
    /// one painted with `before`: a colour a shade apart, the sun or the
    /// moon gone on by a tenth of a degree. A direction counts only while
    /// something is painted from it (the glow towards the sun, a disc).
    pub fn changed(&self, before: &SkyPaint) -> bool {
        // As the eye tells shades apart: finer in the dark.
        let shade = |a: f32, b: f32| (a.max(0.0).sqrt() - b.max(0.0).sqrt()).abs() > 0.002;
        let colour = |a: [f32; 3], b: [f32; 3]| (0..3).any(|k| shade(a[k], b[k]));
        let amount = |a: f32, b: f32| (a - b).abs() > 0.004;
        let turned = |a: Vec3, b: Vec3| a.angle_between(b) > 0.1f32.to_radians();
        let sun_seen = |paint: &SkyPaint| paint.glow_strength > 0.0 || paint.sun_shown > 0.0;
        let moon_seen = |paint: &SkyPaint| paint.moon_shown > 0.0;
        colour(self.zenith, before.zenith)
            || colour(self.horizon, before.horizon)
            || amount(self.glow_strength, before.glow_strength)
            || amount(self.stars, before.stars)
            || amount(self.moon_shown, before.moon_shown)
            || amount(self.sun_shown, before.sun_shown)
            || (self.above - before.above).abs() > HIGHER_M / SKY_M
            || ((sun_seen(self) || sun_seen(before))
                && (colour(self.glow, before.glow)
                    || colour(self.sun_color, before.sun_color)
                    || turned(self.sun, before.sun)))
            || ((moon_seen(self) || moon_seen(before)) && turned(self.moon, before.moon))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_rises_in_the_east_and_sets_in_the_west() {
        // Below the horizon at night, above it by day, highest at noon.
        assert!(sun(3.0).y < 0.0 && sun(23.5).y < 0.0);
        assert!(sun(7.0).y > 0.0 && sun(19.5).y > 0.0);
        assert!(elevation(sun(13.0)) > 60.0 && elevation(sun(13.0)) < 63.0);
        assert!(sun(13.0).y > sun(10.0).y && sun(13.0).y > sun(16.0).y);
        // East in the morning, south at noon, west in the evening.
        assert!(sun(8.0).x > 0.5 && sun(18.5).x < -0.5);
        assert!(sun(13.0).z > 0.4 && sun(13.0).x.abs() < 1e-3);
        // At five in the afternoon, as the game always had it: from the
        // west, some thirty degrees up.
        let five = sun(17.0);
        assert!(
            (25.0..40.0).contains(&elevation(five)),
            "{}",
            elevation(five)
        );
        assert!(five.x < 0.0);
        // Rising and setting near six and eight.
        assert!(sun(5.5).y < 0.0 && sun(6.2).y > 0.0);
        assert!(sun(20.0).y > 0.0 && sun(20.6).y < 0.0);
    }

    #[test]
    fn winter_days_are_short_and_low() {
        let (summer, winter) = (Season::Summer, Season::Winter);
        // Lower at noon, set by half past five, up later in the morning
        // (on standard time).
        assert!(sun_in(13.0, winter).y < sun_in(13.0, summer).y - 0.3);
        assert!(sun_in(17.5, winter).y < 0.0 && sun_in(17.5, summer).y > 0.0);
        assert!(sun_in(7.5, winter).y < 0.0 && sun_in(7.5, summer).y > 0.0);
        // Summer is the day as it always was.
        assert_eq!(
            Daylight::at(17.0).light,
            Daylight::at_in(17.0, summer).light
        );
        assert!(Clock::starting(None, 17.5, winter).daylight().night > 0.0);
    }

    #[test]
    fn the_full_moon_is_up_when_the_sun_is_down() {
        for hour in [22.0, 0.0, 1.0, 3.0] {
            assert!(moon(hour).y > 0.0, "{hour}");
            assert!(sun(hour).y < 0.0, "{hour}");
        }
        assert!(moon(13.0).y < 0.0);
    }

    #[test]
    fn the_light_is_the_sun_by_day_and_the_moon_by_night() {
        let noon = Daylight::at(13.0);
        assert_eq!(noon.light, sun(13.0));
        assert!(noon.illuminance > 11_500.0 && noon.night == 0.0);
        assert!(noon.stars == 0.0 && noon.moon_shown == 0.0);
        // The game's late afternoon: the light it always had, or nearly.
        let five = Daylight::at(17.0);
        assert!((9_500.0..12_500.0).contains(&five.illuminance));
        let midnight = Daylight::at(0.5);
        assert_eq!(midnight.light, moon(0.5));
        assert!((1000.0..2000.0).contains(&midnight.illuminance));
        assert!(midnight.night == 1.0 && midnight.stars == 1.0);
        assert!(midnight.moon_shown > 0.9);
        // The camera opens in the dark.
        assert!(midnight.exposure() < noon.exposure());
    }

    #[test]
    fn the_sky_is_blue_by_day_glows_at_sunset_and_is_dark_at_night() {
        let up = Vec3::Y;
        let blue = Daylight::at(13.0).sky(up);
        assert!(blue[2] > blue[0] && blue[2] > 0.5);
        // At sunset, towards the sun low down: orange; the other way: not.
        let dusk = Daylight::at(20.2);
        let towards_sun = Vec3::new(dusk.sun.x, 0.05, dusk.sun.z).normalize();
        let away = Vec3::new(-dusk.sun.x, 0.05, -dusk.sun.z).normalize();
        let (glow, other) = (dusk.sky(towards_sun), dusk.sky(away));
        assert!(glow[0] > glow[2] && glow[0] > other[0]);
        // Night: dark, and darker overhead than at the horizon.
        let night = Daylight::at(1.0);
        let (over, low) = (night.sky(up), night.sky(Vec3::new(1.0, 0.02, 0.0)));
        assert!(over.iter().take(3).all(|c| *c < 0.05));
        assert!(over[2] <= low[2] + 1e-6);
    }

    /// The sky looking `d`, worked out from what it is painted with alone,
    /// line for line as crates/godot's `shaders/sky.gdshader` does: a
    /// change to [`Daylight::sky_from`] is a change to both.
    fn shaded(paint: &SkyPaint, d: Vec3) -> [f32; 3] {
        let blend = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
        };
        let y = d.y.clamp(-1.0, 1.0);
        let along = -paint.above * y + (paint.above * paint.above * (y * y - 1.0) + 1.0).sqrt();
        let up = (paint.above + along * y).clamp(-1.0, 1.0).asin();
        let height = (up + 0.12) / (std::f32::consts::PI * 0.5 + 0.12);
        let t = ((height - 0.07) / 0.3).clamp(0.0, 1.0);
        let mut color = blend(paint.horizon, paint.zenith, t * t * (3.0 - 2.0 * t));
        let level = Vec2::new(d.x, d.z).length();
        let sun_level = Vec2::new(paint.sun.x, paint.sun.z).length();
        if level > 1e-6 && sun_level > 1e-6 {
            let facing = (Vec2::new(d.x, d.z) / level)
                .dot(Vec2::new(paint.sun.x, paint.sun.z) / sun_level)
                .max(0.0);
            let low = (1.0 - t) * (1.0 - t);
            color = blend(
                color,
                paint.glow,
                facing * facing * facing * low * paint.glow_strength,
            );
        }
        color
    }

    #[test]
    fn the_sky_is_painted_from_a_handful_of_colours() {
        use crate::weather::Kind;
        let directions: Vec<Vec3> = (0..40)
            .flat_map(|turn| {
                (-2..=10).map(move |rise| {
                    let (turn, up) = (turn as f32 * 0.157, rise as f32 * 0.157);
                    Vec3::new(up.cos() * turn.cos(), up.sin(), up.cos() * turn.sin())
                })
            })
            .chain([Vec3::Y, Vec3::NEG_Y])
            .collect();
        for hour in [1.0, 5.8, 6.4, 10.0, 13.0, 17.0, 20.2, 20.8, 22.0] {
            let fine = Daylight::at(hour);
            let grey = fine.weathered(&Kind::Overcast.conditions());
            let desert = fine.tinted(rustine_world::Climate::Desert);
            for daylight in [fine, grey, desert] {
                // From the sea, from a col, from higher than any road.
                for above_m in [0.0, 1727.0, 2700.0, 9000.0] {
                    let paint = daylight.painted(false, above_m);
                    for d in &directions {
                        let said = daylight.sky_from(*d, above_m / SKY_M);
                        let painted = shaded(&paint, *d);
                        for k in 0..3 {
                            assert!(
                                (said[k] - painted[k]).abs() < 1e-5,
                                "{hour} h, {above_m} m up, towards {d}: {said:?} against {painted:?}"
                            );
                        }
                    }
                }
            }
        }
        // Under the horizon the sky goes on as the horizon's haze.
        let noon = Daylight::at(13.0);
        assert_eq!(noon.sky(Vec3::NEG_Y), noon.horizon);
        // From a col, the sky at the level of the eyes is the one seen
        // higher up from the sea: deeper, out of the horizon's haze.
        let level = Vec3::X;
        let (low, high) = (noon.sky(level), noon.sky_from(level, 1727.0 / SKY_M));
        assert!(high[2] > low[2] + 0.2, "{low:?} {high:?}");
        let risen = Vec3::new(1.0, (1727.0f32 / SKY_M).asin().tan(), 0.0).normalize();
        let from_sea = noon.sky(risen);
        for k in 0..3 {
            assert!(
                (high[k] - from_sea[k]).abs() < 1e-4,
                "{high:?} {from_sea:?}"
            );
        }
        // Straight up it is the same sky from anywhere.
        assert_eq!(noon.sky_from(Vec3::Y, 0.4), noon.sky(Vec3::Y));
    }

    #[test]
    fn the_sky_is_painted_again_only_when_it_shows_another_picture() {
        // Half a minute of riding: six minutes of the day.
        let later = |hour: f32| (Daylight::at(hour), Daylight::at(hour + 0.1));
        // The sun high: the same sky, whichever way the sun has turned.
        let (noon, after) = later(13.0);
        assert!(!after.painted(false, 0.0).changed(&noon.painted(false, 0.0)));
        // But its disc, where one is drawn, has moved on.
        assert!(noon.painted(true, 0.0).sun_shown > 0.9);
        assert!(after.painted(true, 0.0).changed(&noon.painted(true, 0.0)));
        // At dusk the colours turn, and the glow follows the sun.
        let (dusk, after) = later(20.2);
        assert!(after.painted(false, 0.0).changed(&dusk.painted(false, 0.0)));
        // At night the moon goes on, where it shows.
        let (night, after) = later(1.0);
        assert!(night.moon_shown > 0.9);
        assert!(
            after
                .painted(false, 0.0)
                .changed(&night.painted(false, 0.0))
        );
        let hidden = |daylight: Daylight| SkyPaint {
            moon_shown: 0.0,
            ..daylight.painted(false, 0.0)
        };
        assert!(!hidden(after).changed(&hidden(night)));
        // A shade apart is another picture; less is not.
        let paint = noon.painted(false, 0.0);
        let shade = |by: f32| SkyPaint {
            zenith: [paint.zenith[0] + by, paint.zenith[1], paint.zenith[2]],
            ..paint
        };
        assert!(shade(0.01).changed(&paint));
        assert!(!shade(0.0005).changed(&paint));
        // Climbing, the sky is another once the eye is well higher.
        assert!(
            !noon
                .painted(false, 1010.0)
                .changed(&noon.painted(false, 1000.0))
        );
        assert!(
            noon.painted(false, 1040.0)
                .changed(&noon.painted(false, 1000.0))
        );
        // The sun's disc shows by day, not behind an overcast sky.
        let grey = noon.weathered(&crate::weather::Kind::Overcast.conditions());
        assert!(grey.sun_shown < noon.sun_shown && Daylight::at(1.0).sun_shown == 0.0);
    }

    #[test]
    fn tables_mix_between_their_keys() {
        let keys = [(0.0, 10.0), (10.0, 20.0)];
        assert_eq!(amount(keys, -5.0), 10.0);
        assert_eq!(amount(keys, 15.0), 20.0);
        assert!((amount(keys, 5.0) - 15.0).abs() < 1e-4);
    }
}
