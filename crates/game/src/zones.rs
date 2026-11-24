//! Training zones: of power, from the rider's FTP (Coggan's seven levels),
//! and of the heart, from its highest rate (tenths of it from a half, as
//! Garmin and Polar have them); the highest heart rate an age says (Tanaka); and
//! the VO2max a rider's best five minutes say (the ACSM's equation of
//! pedalling), against the middle of riders of their age and sex.

use serde::{Deserialize, Serialize};

/// The top of each power zone but the last, percent of the FTP: active
/// recovery, endurance, tempo, threshold, VO2max, anaerobic capacity;
/// beyond, neuromuscular power.
pub const POWER_TOPS: [u32; 6] = [55, 75, 90, 105, 120, 150];
/// The bottom of each heart zone, percent of the highest heart rate (the
/// first's only for its table: lower is the first too).
pub const HEART_FLOORS: [u32; 5] = [50, 60, 70, 80, 90];
pub const POWER_ZONES: u8 = 7;
pub const HEART_ZONES: u8 = 5;

/// The zone a figure of the HUD is in, the colour it is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// Of power, 1 to 7.
    Power(u8),
    /// Of the heart, 1 to 5.
    Heart(u8),
}

/// What the zones are made of: the rider's FTP and highest heart rate,
/// as their account last said, kept on this computer for the HUD.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Zones {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ftp_w: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_heart_bpm: Option<u16>,
}

impl Zones {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The zone of a power, 1 to 7; none without an FTP.
    pub fn power(&self, watts: f32) -> Option<u8> {
        let ftp = f64::from(self.ftp_w?.max(1));
        let hundredfold = f64::from(watts.max(0.0)) * 100.0;
        let above = POWER_TOPS
            .iter()
            .filter(|top| hundredfold > f64::from(**top) * ftp)
            .count();
        Some(1 + above as u8)
    }

    /// The zone of a heart rate, 1 to 5; none without the highest.
    pub fn heart(&self, bpm: u16) -> Option<u8> {
        let max = u32::from(self.max_heart_bpm?.max(1));
        let above = HEART_FLOORS[1..]
            .iter()
            .filter(|floor| u32::from(bpm) * 100 >= *floor * max)
            .count();
        Some(1 + above as u8)
    }
}

/// Each power zone's watts, from and to (none: no end).
pub fn power_bounds(ftp_w: u16) -> Vec<(u16, Option<u16>)> {
    // The most watts still in a zone.
    let top = |pct: u32| (pct * u32::from(ftp_w) / 100) as u16;
    (0..POWER_TOPS.len() + 1)
        .map(|k| {
            let from = if k == 0 {
                0
            } else {
                top(POWER_TOPS[k - 1]) + 1
            };
            (from, POWER_TOPS.get(k).map(|pct| top(*pct)))
        })
        .collect()
}

/// Each heart zone's beats a minute, from and to.
pub fn heart_bounds(max_bpm: u16) -> Vec<(u16, u16)> {
    // The fewest beats in a zone.
    let floor = |pct: u32| ((pct * u32::from(max_bpm)).div_ceil(100)) as u16;
    (0..HEART_FLOORS.len())
        .map(|k| {
            let to = HEART_FLOORS
                .get(k + 1)
                .map_or(max_bpm, |next| floor(*next) - 1);
            (floor(HEART_FLOORS[k]), to)
        })
        .collect()
}

/// How old someone born in `birth_year` is in `year`, at most.
pub fn age(birth_year: u16, year: i32) -> i32 {
    year - i32::from(birth_year)
}

/// The year it is at `now`, Unix time.
pub fn year_of(now: i64) -> i32 {
    1970 + (now / 31_556_952) as i32
}

/// The highest heart rate an age says: `208 − 0.7 × age` (Tanaka, Monahan
/// and Seals, 2001), men and women alike, give or take ten beats.
pub fn max_heart_by_age(age: i32) -> u16 {
    (208.0 - 0.7 * f64::from(age)).round().max(100.0) as u16
}

/// The VO2max, mL/kg/min, that the best power over five minutes says for
/// a rider of `kg`: what pedalling at that power takes (the ACSM's
/// equation, 10.8 mL a minute a watt a kilo), and 7 more, at rest and
/// unloaded. An estimate: the error of one rider's can be large.
pub fn vo2max(p5_w: u16, kg: f32) -> f32 {
    10.8 * f32::from(p5_w) / kg.max(1.0) + 7.0
}

/// A rider's sex, as their profile says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sex {
    Female,
    Male,
}

impl Sex {
    pub fn of(said: Option<&str>) -> Option<Self> {
        match said? {
            "female" => Some(Self::Female),
            "male" => Some(Self::Male),
            _ => None,
        }
    }
}

/// The middle VO2max, mL/kg/min, of people of an age and sex tested on a
/// bicycle: the FRIEND registry's medians at 20 to 29 and at 70 to 79
/// (Kaminsky et al., Mayo Clinic Proceedings, 2017: 41.9 and 19.5 for men,
/// 31.0 and 14.8 for women), the ages between in a straight line, and
/// those beyond as at either end. About, then.
pub fn median_vo2max(age: i32, sex: Sex) -> f32 {
    let (young, old) = match sex {
        Sex::Male => (41.9, 19.5),
        Sex::Female => (31.0, 14.8),
    };
    let share = ((age as f32 - 25.0) / 50.0).clamp(0.0, 1.0);
    young + (old - young) * share
}

/// The VO2max measured on a cycle ergometer of people of each age group
/// of the LowLands Fitness Registry (van der Steeg and Takken, European
/// Journal of Applied Physiology, 2021, CC BY: 4612 tests in the
/// Netherlands and Flanders, its tables 1 and 2): the group's mean age,
/// and its VO2max's mean and standard deviation, mL/kg/min; men, then
/// women.
const LOWLANDS: [[(f32, f32, f32); 2]; 6] = [
    [(18.33, 50.63, 7.97), (17.57, 40.53, 6.29)],
    [(25.60, 47.67, 6.49), (25.24, 39.51, 8.76)],
    [(35.01, 45.50, 7.62), (35.30, 35.84, 8.03)],
    [(45.16, 42.61, 8.40), (44.54, 34.19, 8.66)],
    [(53.94, 38.50, 8.97), (54.22, 31.00, 8.81)],
    [(62.52, 38.54, 8.90), (61.96, 29.45, 7.83)],
];

/// What share of people of an age and sex tested on a bicycle have a
/// lower VO2max than `vo2`, in percent: against the LowLands registry's
/// groups, their mean and spread in a straight line between their mean
/// ages (as at either end beyond), the spread taken as a bell curve's.
/// About, then: 1 to 99.
pub fn vo2max_rank(vo2: f32, age: i32, sex: Sex) -> u8 {
    let (mean, spread) = lowlands(age, sex);
    let below = 0.5 * (1.0 + erf((vo2 - mean) / (spread * std::f32::consts::SQRT_2)));
    (below * 100.0).round().clamp(1.0, 99.0) as u8
}

/// The mean and the spread of the VO2max of the LowLands registry's people
/// of an age and sex: between its groups in a straight line, beyond them
/// as at either end.
fn lowlands(age: i32, sex: Sex) -> (f32, f32) {
    let column = usize::from(sex == Sex::Female);
    let age = age as f32;
    let groups = LOWLANDS.map(|group| group[column]);
    match groups.iter().position(|(at, ..)| *at >= age) {
        Some(0) => (groups[0].1, groups[0].2),
        None => (groups[5].1, groups[5].2),
        Some(k) => {
            let ((a, m0, s0), (b, m1, s1)) = (groups[k - 1], groups[k]);
            let t = (age - a) / (b - a);
            (m0 + (m1 - m0) * t, s0 + (s1 - s0) * t)
        }
    }
}

/// The error function, within a few millionths (Abramowitz and Stegun,
/// 7.1.26).
fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = t
        * (0.254_829_6
            + t * (-0.284_496_74 + t * (1.421_413_7 + t * (-1.453_152_1 + t * 1.061_405_4))));
    let y = 1.0 - poly * (-x * x).exp();
    if x < 0.0 { -y } else { y }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vo2max_is_ranked_among_those_of_its_age_and_sex() {
        // At the mean, half are below; a spread above, about 84 %; a
        // spread below, 16.
        let (mean, spread) = lowlands(30, Sex::Male);
        assert_eq!(vo2max_rank(mean, 30, Sex::Male), 50);
        assert_eq!(vo2max_rank(mean + spread, 30, Sex::Male), 84);
        assert_eq!(vo2max_rank(mean - spread, 30, Sex::Male), 16);
        // Between two groups, between their means; beyond, as at the ends.
        let (forty, _) = lowlands(40, Sex::Male);
        assert!(forty < 45.50 && forty > 42.61, "{forty}");
        assert_eq!(lowlands(75, Sex::Male), (38.54, 8.90));
        assert_eq!(lowlands(12, Sex::Female), (40.53, 6.29));
        // Women's own.
        assert!(lowlands(30, Sex::Female).0 < lowlands(30, Sex::Male).0);
        // Never none nor all.
        assert_eq!(vo2max_rank(5.0, 30, Sex::Male), 1);
        assert_eq!(vo2max_rank(95.0, 30, Sex::Female), 99);
        assert!((erf(1.0) - 0.842_700_8).abs() < 1e-5);
    }

    #[test]
    fn seven_zones_of_power_from_the_ftp() {
        let zones = Zones {
            ftp_w: Some(250),
            max_heart_bpm: None,
        };
        let of = |w: f32| zones.power(w).unwrap();
        assert_eq!(
            [
                0.0, 137.0, 138.0, 187.0, 188.0, 225.0, 226.0, 262.0, 263.0, 300.0, 301.0, 375.0,
                376.0, 900.0
            ]
            .map(of),
            [1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7]
        );
        assert_eq!(zones.heart(150), None);
        assert_eq!(Zones::default().power(300.0), None);
        assert_eq!(
            power_bounds(250),
            [
                (0, Some(137)),
                (138, Some(187)),
                (188, Some(225)),
                (226, Some(262)),
                (263, Some(300)),
                (301, Some(375)),
                (376, None)
            ]
        );
    }

    #[test]
    fn five_zones_of_the_heart_from_its_highest() {
        let zones = Zones {
            ftp_w: None,
            max_heart_bpm: Some(190),
        };
        let of = |bpm: u16| zones.heart(bpm).unwrap();
        assert_eq!(
            [60, 113, 114, 132, 133, 151, 152, 170, 171, 200].map(of),
            [1, 1, 2, 2, 3, 3, 4, 4, 5, 5]
        );
        assert_eq!(
            heart_bounds(190),
            [(95, 113), (114, 132), (133, 151), (152, 170), (171, 190)]
        );
    }

    #[test]
    fn an_age_says_a_highest_heart_rate_and_the_middle_vo2max() {
        assert_eq!(max_heart_by_age(40), 180);
        assert_eq!(max_heart_by_age(25), 191);
        assert_eq!(age(1984, year_of(1_800_000_000)), 43);
        assert!((vo2max(300, 75.0) - 50.2).abs() < 0.01);
        assert!((median_vo2max(25, Sex::Male) - 41.9).abs() < 0.01);
        assert!((median_vo2max(50, Sex::Female) - 22.9).abs() < 0.01);
        assert!((median_vo2max(90, Sex::Male) - 19.5).abs() < 0.01);
        assert_eq!(Sex::of(Some("female")), Some(Sex::Female));
        assert_eq!(Sex::of(Some("x")), None);
    }

    #[test]
    fn zones_kept_as_the_account_says() {
        let zones = Zones {
            ftp_w: Some(250),
            max_heart_bpm: None,
        };
        assert_eq!(serde_json::to_string(&zones).unwrap(), r#"{"ftp_w":250}"#);
        assert!(Zones::default().is_empty());
    }
}
