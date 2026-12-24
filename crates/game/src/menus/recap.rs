//! What a ride came to, once it is over: a page of its own
//! (`Screen::RideDone`), and under a session's summary
//! (`Screen::SessionDone`). What it adds up to; its power, heart, cadence
//! and speed, each its mean, highest and lowest; how they went along it;
//! and what it achieved, once the server has it. Made of what the journal
//! sends (`Recorder::finish`), so that it says what the ride's page will
//! say of it: a ride not kept has none.

use std::collections::BTreeMap;

use rustine_net::achievements::{Key, Mine};
use rustine_net::activity::{MOVING_CMS, NewActivity, Samples, Totals};

use super::{Menus, Screen};
use crate::clock;
use crate::i18n::{number, t};

/// A ride over, as the menus show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Recap {
    pub title: String,
    /// When it started, by the computer's clock: what it achieved was
    /// reached since.
    pub started_at: i64,
    pub samples: Samples,
    totals: Totals,
    /// It reached the server since: what the rider achieves is asked
    /// for again.
    pub sent: bool,
    /// What the rider achieves came since: what it achieved is known.
    pub heard: bool,
}

/// A line of the table: what, in which unit, its mean, highest and
/// lowest.
#[derive(Debug, Clone, PartialEq)]
pub struct Spread {
    pub name: &'static str,
    pub unit: &'static str,
    pub mean: String,
    pub max: String,
    pub min: String,
}

/// What the ride achieved.
#[derive(Debug, Clone, PartialEq)]
pub enum Reached {
    /// The server has not said yet.
    Waiting,
    /// Nothing new.
    Nothing,
    /// What was reached during it, each at the highest tier reached.
    Got(Vec<(Key, u8)>),
}

impl Recap {
    pub fn of(ride: &NewActivity) -> Self {
        Self {
            title: ride.title.clone(),
            started_at: ride.started_at,
            totals: ride.samples.totals(),
            samples: ride.samples.clone(),
            sent: false,
            heard: false,
        }
    }

    /// What it adds up to: a name, a number, its unit.
    pub fn figures(&self) -> Vec<(&'static str, String, &'static str)> {
        let totals = &self.totals;
        let mut all = vec![
            (
                t("activity.distance"),
                number(f64::from(totals.distance_m) / 1000.0, 1),
                "km",
            ),
            (t("activity.time"), clock::span(totals.moving_s), ""),
        ];
        if totals.climb_m >= 1.0 {
            all.push((t("activity.climb"), format!("{:.0}", totals.climb_m), "m"));
        }
        all.push((t("activity.energy"), totals.energy_kj.to_string(), "kJ"));
        all
    }

    /// The power, the heart (with a strap), the cadence (where the legs
    /// turned) and the speed: each its mean as the ride's page says it,
    /// its highest and its lowest. The lowest is of the seconds that say
    /// something: the legs turning, the strap counting, the bike moving;
    /// the power's of those it was pushed, the mean of all, as the ride's.
    pub fn spreads(&self) -> Vec<Spread> {
        let samples = &self.samples;
        let totals = &self.totals;
        let whole = |value: u32| value.to_string();
        let mut all = Vec::new();
        let low = |values: &[u32]| values.iter().copied().filter(|v| *v > 0).min();
        let power: Vec<u32> = samples.power_w.iter().map(|w| u32::from(*w)).collect();
        if let (Some(mean), Some(max)) = (totals.avg_power_w, totals.max_power_w) {
            all.push(Spread {
                name: t("recap.power"),
                unit: "W",
                mean: whole(u32::from(mean)),
                max: whole(u32::from(max)),
                min: whole(low(&power).unwrap_or(0)),
            });
        }
        let heart: Vec<u32> = samples.heart_bpm.iter().map(|b| u32::from(*b)).collect();
        if let (Some(mean), Some(max), Some(min)) =
            (totals.avg_heart_bpm, totals.max_heart_bpm, low(&heart))
        {
            all.push(Spread {
                name: t("recap.heart"),
                unit: "bpm",
                mean: whole(u32::from(mean)),
                max: whole(u32::from(max)),
                min: whole(min),
            });
        }
        let legs: Vec<u32> = samples.cadence_rpm.iter().map(|r| u32::from(*r)).collect();
        if let (Some(mean), Some(min)) = (totals.avg_cadence_rpm, low(&legs)) {
            all.push(Spread {
                name: t("recap.cadence"),
                unit: t("hud.cadence_unit"),
                mean: whole(u32::from(mean)),
                max: whole(legs.iter().copied().max().unwrap_or(0)),
                min: whole(min),
            });
        }
        let moving = samples.speed_cms.iter().filter(|v| **v >= MOVING_CMS);
        if let (Some(max), Some(min)) = (moving.clone().max(), moving.min())
            && totals.moving_s > 0
        {
            let kmh = |cms: f64| number(cms * 0.036, 1);
            all.push(Spread {
                name: t("recap.speed"),
                unit: "km/h",
                // As the ride's page: the distance over the time moving.
                mean: number(
                    f64::from(totals.distance_m) / f64::from(totals.moving_s) * 3.6,
                    1,
                ),
                max: kmh(f64::from(*max)),
                min: kmh(f64::from(*min)),
            });
        }
        all
    }

    /// What the ride achieved, as the server said last (`mine`): what was
    /// reached since it started, once the server has heard of it.
    pub fn reached(&self, mine: Option<&Mine>) -> Reached {
        if !self.heard {
            return Reached::Waiting;
        }
        let mut got: BTreeMap<String, (Key, u8)> = BTreeMap::new();
        for g in mine
            .map(|mine| mine.got.as_slice())
            .unwrap_or_default()
            .iter()
            .filter(|g| g.at >= self.started_at && g.key != Key::Unknown)
        {
            let entry = got.entry(g.key.as_str()).or_insert((g.key, g.tier));
            entry.1 = entry.1.max(g.tier);
        }
        if got.is_empty() {
            Reached::Nothing
        } else {
            Reached::Got(got.into_values().collect())
        }
    }
}

/// A ride of three quarters of an hour up a col, four efforts of eight
/// minutes in it, and what it achieved, for a look at its page
/// (`--preview ride-done`, and under `session-done`'s summary).
pub fn preview() -> (Recap, Mine) {
    use rustine_net::achievements::Got;
    let n = 45 * 60;
    let mut samples = Samples {
        distance_dm: Vec::with_capacity(n),
        speed_cms: Vec::with_capacity(n),
        power_w: Vec::with_capacity(n),
        cadence_rpm: Vec::with_capacity(n),
        heart_bpm: Vec::with_capacity(n),
        altitude_dm: Vec::with_capacity(n),
        lat_e7: Vec::new(),
        lon_e7: Vec::new(),
        grade_pct: Vec::new(),
    };
    let (mut dm, mut heart) = (0u32, 105.0f32);
    for k in 0..n {
        let minute = k / 60;
        let hard = minute >= 6 && (minute - 6) % 10 < 8 && minute < 46;
        let wave = ((k as f32) / 23.0).sin();
        let power = if hard { 282.0 } else { 165.0 } + 12.0 * wave;
        heart += ((if hard { 168.0 } else { 132.0 }) - heart) / 40.0;
        let speed = 600.0 + 1.5 * power + 60.0 * wave;
        dm += (speed / 10.0) as u32;
        samples.distance_dm.push(dm);
        samples.speed_cms.push(speed as u16);
        samples.power_w.push(power as u16);
        samples.cadence_rpm.push((89.0 + 4.0 * wave) as u8);
        samples.heart_bpm.push(heart as u8);
        samples
            .altitude_dm
            .push(4500 + (dm as f32 * 0.055 + 120.0 * wave) as i32);
    }
    let started_at = clock::now() - n as i64 - 60;
    let recap = Recap {
        title: "Col du Lurenberg".to_string(),
        started_at,
        totals: samples.totals(),
        samples,
        sent: true,
        heard: true,
    };
    let got = |key, tier, at| Got {
        key,
        tier,
        at,
        gold: false,
    };
    let mine = Mine {
        got: vec![
            got(Key::FirstRide, 1, started_at - 40 * 86_400),
            got(Key::Kilometres, 2, started_at + n as i64),
            got(Key::VerticalKm, 1, started_at + n as i64),
        ],
        ..Mine::default()
    };
    (recap, mine)
}

impl Menus {
    /// A ride kept is over: what it came to, on its page, or under the
    /// summary of the session it followed.
    pub fn ride_done(&mut self, recap: Recap) {
        self.recap = Some(recap);
        if self.screen != Screen::SessionDone {
            self.error = None;
            self.screen = Screen::RideDone;
        }
    }
}

#[cfg(test)]
mod tests {
    use rustine_net::achievements::Got;
    use rustine_net::activity::Source;

    use super::*;

    /// A ride of `n` seconds: 200 W at 90 rpm, then a minute
    /// freewheeling down at 40 km/h; the heart where a strap is.
    fn ride(n: usize, strap: bool) -> NewActivity {
        let down = 60;
        let all = n + down;
        let mut samples = Samples {
            distance_dm: Vec::new(),
            speed_cms: Vec::new(),
            power_w: Vec::new(),
            cadence_rpm: Vec::new(),
            heart_bpm: Vec::new(),
            altitude_dm: Vec::new(),
            lat_e7: Vec::new(),
            lon_e7: Vec::new(),
            grade_pct: Vec::new(),
        };
        let mut dm = 0u32;
        for k in 0..all {
            let riding = k < n;
            let speed = if riding { 800 } else { 1111 };
            dm += u32::from(speed) / 10;
            samples.distance_dm.push(dm);
            samples.speed_cms.push(speed);
            samples
                .power_w
                .push(if riding { 180 + (k % 41) as u16 } else { 0 });
            samples
                .cadence_rpm
                .push(if riding { 85 + (k % 11) as u8 } else { 0 });
            if strap {
                // A beat missed now and then.
                samples
                    .heart_bpm
                    .push(if k % 50 == 7 { 0 } else { 120 + (k % 31) as u8 });
            }
        }
        NewActivity {
            together: false,
            id: "0123456789abcdef0123456789abcdef".to_string(),
            started_at: 1_794_400_000,
            utc_offset_s: Some(3600),
            title: "Col du Lurenberg".to_string(),
            route: None,
            country: None,
            source: Source::Trainer,
            route_length_m: None,
            route_from_m: None,
            climbs: Vec::new(),
            workout: None,
            souvenirs: Vec::new(),
            sealed: None,
            samples,
        }
    }

    #[test]
    fn it_says_the_mean_the_highest_and_the_lowest_of_what_was_said() {
        let recap = Recap::of(&ride(600, true));
        let spreads = recap.spreads();
        let names: Vec<&str> = spreads.iter().map(|s| s.name).collect();
        assert_eq!(names, ["Puissance", "Cardio", "Cadence", "Vitesse"]);
        let [power, heart, legs, speed] = &spreads[..] else {
            unreachable!()
        };
        // The power's mean counts the minute freewheeling, as the ride's
        // page does; its lowest is of the seconds pushed.
        assert_eq!(recap.totals.avg_power_w, Some(182));
        assert_eq!((power.mean.as_str(), power.max.as_str()), ("182", "220"));
        assert_eq!(power.min, "180");
        // The strap's missed beats are no lowest.
        assert_eq!((heart.max.as_str(), heart.min.as_str()), ("150", "120"));
        assert_eq!(
            (legs.mean.as_str(), legs.max.as_str(), legs.min.as_str()),
            ("90", "95", "85")
        );
        assert_eq!(legs.unit, "tr/min");
        assert_eq!((speed.max.as_str(), speed.min.as_str()), ("40,0", "28,8"));
        // Without a strap, no heart.
        let names: Vec<&str> = Recap::of(&ride(600, false))
            .spreads()
            .iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(names, ["Puissance", "Cadence", "Vitesse"]);
        let figures: Vec<&str> = recap.figures().iter().map(|f| f.0).collect();
        assert_eq!(figures, ["DISTANCE", "TEMPS", "ÉNERGIE"]);
    }

    #[test]
    fn what_it_achieved_is_what_was_reached_since_it_started() {
        let mut recap = Recap::of(&ride(600, true));
        let got = |key, tier, at| Got {
            key,
            tier,
            at,
            gold: false,
        };
        let mine = Mine {
            got: vec![
                got(Key::FirstRide, 1, recap.started_at - 86_400),
                got(Key::Kilometres, 1, recap.started_at - 3600),
                got(Key::Kilometres, 2, recap.started_at + 1800),
                got(Key::Century, 1, recap.started_at + 1800),
            ],
            ..Mine::default()
        };
        // Until the server has the ride, nothing is known.
        assert_eq!(recap.reached(Some(&mine)), Reached::Waiting);
        recap.heard = true;
        assert_eq!(
            recap.reached(Some(&mine)),
            Reached::Got(vec![(Key::Century, 1), (Key::Kilometres, 2)])
        );
        let before = Mine {
            got: mine.got[..2].to_vec(),
            ..Mine::default()
        };
        assert_eq!(recap.reached(Some(&before)), Reached::Nothing);
        assert_eq!(recap.reached(None), Reached::Nothing);
    }

    #[test]
    fn a_ride_kept_shows_on_its_page_and_a_session_under_its_summary() {
        let mut m = Menus {
            screen: Screen::Menu,
            ..Menus::default()
        };
        m.ride_done(Recap::of(&ride(600, true)));
        assert_eq!(m.screen, Screen::RideDone);
        let mut m = Menus::default();
        m.session_done(crate::session::preview(), true);
        m.ride_done(Recap::of(&ride(600, true)));
        assert_eq!(m.screen, Screen::SessionDone);
        assert!(m.recap.is_some());
    }
}
