//! The seasons: which one a ride is in (the computer's date, unless the
//! settings or `--season` hold one), and what each changes: how high the
//! sun goes and how long the day is, the leaves, the fields and, in
//! winter, snow now and then.
//!
//! Summer is the world as it always was: a look of summer without snow
//! draws exactly what the game drew before there were seasons.

use crate::life::dice;

/// A season, as weather services count them: three months each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Season {
    Spring,
    #[default]
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub const ALL: [Self; 4] = [Self::Spring, Self::Summer, Self::Autumn, Self::Winter];

    /// The season of a month, 1 to 12, north of the equator.
    pub fn of_month(month: u32) -> Self {
        match month {
            3..=5 => Self::Spring,
            6..=8 => Self::Summer,
            9..=11 => Self::Autumn,
            _ => Self::Winter,
        }
    }

    /// The season of this computer's date.
    pub fn today() -> Self {
        use chrono::Datelike;
        Self::of_month(chrono::Local::now().month())
    }

    /// The hour the sun is highest: on summer time from spring to autumn,
    /// half past noon in winter.
    pub fn noon(self) -> f32 {
        if self == Self::Winter { 12.5 } else { 13.0 }
    }

    /// How far north of the equator the sun is, degrees, in the heart of
    /// it: summer's is the game's day as it always was.
    pub fn declination(self) -> f32 {
        match self {
            Self::Spring => 8.0,
            Self::Summer => 18.0,
            Self::Autumn => -8.0,
            Self::Winter => -18.0,
        }
    }
}

/// How a ride's world looks: its season, and whether snow lies on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Look {
    pub season: Season,
    pub snow: bool,
}

impl Look {
    /// The look of a ride in `season`: in winter, snow on the ground when
    /// it starts in the snow, and on one ride in three anyway (`seed`: the
    /// ride's own dice).
    pub fn of(season: Season, snowing: bool, seed: u32) -> Self {
        Self::of_at(season, snowing, seed, 1.0)
    }

    /// The same where it is only so cold (`cold`, 0 to 1: how much of
    /// what falls in winter is snow, `weather::Local`): snow lies on as
    /// many fewer rides.
    pub fn of_at(season: Season, snowing: bool, seed: u32, cold: f32) -> Self {
        Self {
            season,
            snow: season == Season::Winter && (snowing || dice(seed, 141) < cold / 3.0),
        }
    }

    /// The month a ride in `season` is in: today's for the season of the
    /// date, else the middle of the season.
    pub fn month_of(season: Season, today: bool) -> u32 {
        if today {
            use chrono::Datelike;
            chrono::Local::now().month()
        } else {
            match season {
                Season::Winter => 1,
                Season::Spring => 4,
                Season::Summer => 7,
                Season::Autumn => 10,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_has_its_season() {
        let seasons: Vec<Season> = (1..=12).map(Season::of_month).collect();
        assert_eq!(seasons[0], Season::Winter);
        assert_eq!(seasons[2], Season::Spring);
        assert_eq!(seasons[6], Season::Summer);
        assert_eq!(seasons[10], Season::Autumn);
        assert_eq!(seasons[11], Season::Winter);
        // The sun higher in summer than in winter, spring and autumn
        // between.
        let sun: Vec<f32> = Season::ALL.map(Season::declination).to_vec();
        assert!(sun[1] > sun[0] && sun[0] > sun[2] && sun[2] > sun[3]);
    }

    #[test]
    fn snow_lies_in_winter_only() {
        for seed in 0..100 {
            for season in [Season::Spring, Season::Summer, Season::Autumn] {
                assert!(!Look::of(season, true, seed).snow);
            }
            assert!(Look::of(Season::Winter, true, seed).snow);
        }
        let snowy = (0..300)
            .filter(|seed| Look::of(Season::Winter, false, *seed).snow)
            .count();
        assert!((60..140).contains(&snowy), "{snowy}");
    }
}
