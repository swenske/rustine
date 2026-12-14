//! What riders achieve: worked out by the server from what it keeps of
//! their rides, their bravos, their proposals and their fitness, never
//! taken from a game; kept with when each was reached, a tier at a time.
//! But for the souvenirs ([`Def::souvenir`]): what a ride saw that its
//! samples do not say (`crate::activity::Souvenir`), as its game said,
//! shown apart as such.
//!
//! | Method | Path                          | Body       | Answer           |
//! |--------|-------------------------------|------------|------------------|
//! | GET    | `/me/achievements`            | –          | [`Mine`]         |
//! | PUT    | `/me/achievements`            | [`Choice`] | [`Mine`]         |
//! | GET    | `/riders/{name}/achievements` | –          | [`Shown`]        |
//! | GET    | `/achievements`               | –          | `[`[`Listed`]`]` |
//!
//! The last is the catalogue as it is, for a page that words it itself
//! (the website's, which has no build of this crate): a game has it
//! built in.
//!
//! A rider says who sees them ([`Audience`]): their accepted followers
//! only (at first), or every member; either way, the [`SHOWCASE`] they
//! choose are on their card for every member. A rider not active, or
//! unknown, is a 404 as their card is.

use serde::{Deserialize, Serialize};

/// As many as a rider shows on their card.
pub const SHOWCASE: usize = 3;
/// The height of Everest, metres.
pub const EVEREST_M: f64 = 8849.0;

/// What there is to achieve. A key a game does not know is let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    /// A first ride kept.
    FirstRide,
    /// So many kilometres in all.
    Kilometres,
    /// A hundred kilometres in a ride.
    Century,
    /// A thousand metres climbed in a ride.
    VerticalKm,
    /// The height of Everest climbed in all.
    Everest,
    /// The height of Everest climbed in a month.
    EverestMonth,
    /// The height of Everest climbed in a ride.
    Everesting,
    /// The Col du Lurenberg ridden to its top; then under an hour.
    Lurenberg,
    /// Listenbourg's own roads ridden whole (the Col du Lurenberg, the
    /// Col du Firn, the Grand Erg, the Glutberg, the Voie céleste): one,
    /// three, all five.
    Listenbourg,
    /// So many laps of the velodrome, in all, on a trainer.
    TrackLaps,
    /// Every shared route of a country ridden whole; then every one.
    Explorer,
    /// The first member to ride a shared route whole.
    Pioneer,
    /// A track of theirs made a route.
    Builder,
    /// So many weeks in a row with a ride.
    Regular,
    /// The FTP test ridden to its end.
    Test,
    /// Five minutes at 120 % of the FTP of the day.
    RedZone,
    /// An FTP that went up, as the rides said.
    Rise,
    /// So many watts held three seconds, on a trainer
    /// ([`crate::fitness::PEAK_S`]): each tier named after a machine that
    /// draws as much, a mixer to a nuclear power station (the owner's
    /// wish, his page « Idées »). It took the place of the five seconds'
    /// `sprint` of 0.94.0, which a server now lets go.
    Peak,
    /// So many watts held twenty minutes, on a trainer.
    TwentyMinutes,
    /// So many watts held an hour, on a trainer.
    HourPower,
    /// So many kilowatt-hours made on a trainer, in all (what the rides
    /// add up to, `energy_kj`).
    Energy,
    /// So many of the catalogue's sessions ridden, most of each at least
    /// (`crate::activity::SessionResult`, as the server judged them).
    Sessions,
    /// A session held to its powers 95 % of twenty minutes at least, on
    /// the road (the trainer not holding them).
    OnTarget,
    /// So many minutes of efforts at the FTP or above held in sessions,
    /// ridden at the FTP of their day.
    HardMinutes,
    /// So many training plans followed to their end
    /// (`crate::training`).
    PlanDone,
    /// So many bravos given.
    Supporter,
    /// So many bravos received.
    Popular,
    /// A first place on a route's board.
    First,
    /// The fastest up a climb of a route: the polka-dot jersey.
    Climber,
    /// Souvenirs: rides that saw a rainbow, a shooting star, lightning
    /// strike, snow fall, the night.
    Rainbow,
    ShootingStar,
    Storm,
    Snowfall,
    NightRide,
    /// What a newer build knows.
    #[serde(other)]
    Unknown,
}

/// What a [`Key`] takes: the values its tiers are reached at, whether it
/// is kept secret until it is reached, and whether it is a souvenir (what
/// the game said its rides saw).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Def {
    pub key: Key,
    pub tiers: &'static [f64],
    pub secret: bool,
    pub souvenir: bool,
}

const fn def(key: Key, tiers: &'static [f64]) -> Def {
    Def {
        key,
        tiers,
        secret: false,
        souvenir: false,
    }
}

const fn souvenir(key: Key, tiers: &'static [f64]) -> Def {
    Def {
        key,
        tiers,
        secret: false,
        souvenir: true,
    }
}

/// Everything there is to achieve, in the order a page shows it.
pub const CATALOGUE: [Def; 34] = [
    def(Key::FirstRide, &[1.0]),
    def(Key::Kilometres, &[100.0, 1000.0, 3400.0, 10_000.0]),
    def(Key::Century, &[100.0]),
    def(Key::VerticalKm, &[1000.0]),
    def(Key::Everest, &[EVEREST_M]),
    def(Key::EverestMonth, &[EVEREST_M]),
    Def {
        key: Key::Everesting,
        tiers: &[EVEREST_M],
        secret: true,
        souvenir: false,
    },
    def(Key::Lurenberg, &[1.0, 2.0]),
    def(Key::Listenbourg, &[1.0, 3.0, 5.0]),
    def(Key::TrackLaps, &[100.0, 500.0, 1000.0, 2000.0, 5000.0]),
    def(Key::Explorer, &[1.0, 2.0]),
    def(Key::Pioneer, &[1.0]),
    def(Key::Builder, &[1.0]),
    def(Key::Regular, &[4.0, 12.0, 52.0]),
    def(Key::Test, &[1.0]),
    def(Key::RedZone, &[1.0]),
    def(Key::Rise, &[1.0]),
    def(
        Key::Peak,
        &[300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0],
    ),
    def(Key::TwentyMinutes, &[200.0, 250.0, 300.0, 350.0]),
    def(Key::HourPower, &[150.0, 200.0, 250.0, 300.0]),
    def(Key::Energy, &[1.0, 10.0, 50.0]),
    def(Key::Sessions, &[1.0, 10.0, 50.0, 100.0]),
    def(Key::OnTarget, &[1.0]),
    def(Key::HardMinutes, &[60.0, 300.0, 1000.0]),
    def(Key::PlanDone, &[1.0, 4.0]),
    def(Key::Supporter, &[10.0, 100.0]),
    def(Key::Popular, &[50.0]),
    def(Key::First, &[1.0]),
    def(Key::Climber, &[1.0]),
    souvenir(Key::Rainbow, &[1.0, 10.0]),
    souvenir(Key::ShootingStar, &[1.0, 10.0]),
    souvenir(Key::Storm, &[1.0, 10.0]),
    souvenir(Key::Snowfall, &[1.0, 10.0]),
    souvenir(Key::NightRide, &[1.0, 10.0, 50.0]),
];

impl Key {
    /// The souvenir a ride's game says that counts towards this one.
    pub fn souvenir(self) -> Option<crate::activity::Souvenir> {
        use crate::activity::Souvenir;
        Some(match self {
            Key::Rainbow => Souvenir::Rainbow,
            Key::ShootingStar => Souvenir::ShootingStar,
            Key::Storm => Souvenir::Storm,
            Key::Snowfall => Souvenir::Snowfall,
            Key::NightRide => Souvenir::Night,
            _ => return None,
        })
    }
}

impl Key {
    /// What it takes.
    pub fn def(self) -> Option<Def> {
        CATALOGUE.iter().copied().find(|def| def.key == self)
    }

    /// As it goes in a database and in an address.
    pub fn as_str(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default()
    }

    pub fn from_text(text: &str) -> Self {
        serde_json::from_value(serde_json::Value::String(text.to_string())).unwrap_or(Key::Unknown)
    }
}

impl Def {
    /// The tier a value reaches: 0 for none.
    pub fn tier(&self, value: f64) -> u8 {
        self.tiers.iter().filter(|t| value >= **t).count() as u8
    }
}

/// One of the [`CATALOGUE`], as a server lists it: its key, the values
/// its tiers are reached at, and what it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    pub key: Key,
    pub tiers: Vec<f64>,
    /// Kept secret until it is reached.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub secret: bool,
    /// What the rider's game said its rides saw.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub souvenir: bool,
}

/// The catalogue, in the order a page shows it.
pub fn listed() -> Vec<Listed> {
    CATALOGUE
        .iter()
        .map(|def| Listed {
            key: def.key,
            tiers: def.tiers.to_vec(),
            secret: def.secret,
            souvenir: def.souvenir,
        })
        .collect()
}

/// Who sees a rider's achievements, but for those on their card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    /// Their accepted followers.
    #[default]
    Followers,
    /// Every member.
    Everyone,
}

/// An achievement reached: how far up its tiers (1 the first), and since
/// when (Unix seconds).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Got {
    pub key: Key,
    pub tier: u8,
    pub at: i64,
}

/// Where a rider stands on one: the value its tiers are reached at.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    pub key: Key,
    pub value: f64,
}

/// What a rider is told of their own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Mine {
    pub got: Vec<Got>,
    pub progress: Vec<Progress>,
    pub showcase: Vec<Key>,
    pub audience: Audience,
}

/// What a rider chooses: those on their card, and who sees the rest.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Choice {
    pub showcase: Vec<Key>,
    pub audience: Audience,
}

/// What another member sees of a rider's: those on their card, and all
/// of them when the rider lets them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Shown {
    pub showcase: Vec<Got>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<Vec<Got>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_a_word_and_tiers_are_counted() {
        for def in CATALOGUE {
            assert_eq!(Key::from_text(&def.key.as_str()), def.key);
            assert!(def.tiers.windows(2).all(|w| w[0] < w[1]), "{:?}", def.key);
        }
        assert_eq!(Key::Kilometres.as_str(), "kilometres");
        assert_eq!(Key::TrackLaps.as_str(), "track_laps");
        // Each souvenir is counted by one, which says so.
        for souvenir in crate::activity::Souvenir::ALL {
            let counted: Vec<Def> = CATALOGUE
                .into_iter()
                .filter(|def| def.key.souvenir() == Some(souvenir))
                .collect();
            assert_eq!(counted.len(), 1, "{souvenir:?}");
            assert!(counted[0].souvenir);
        }
        assert!(
            CATALOGUE
                .iter()
                .all(|def| def.souvenir == def.key.souvenir().is_some())
        );
        assert_eq!(Key::from_text("from_the_future"), Key::Unknown);
        let km = Key::Kilometres.def().unwrap();
        assert_eq!((km.tier(99.0), km.tier(100.0), km.tier(5000.0)), (0, 1, 3));
        // A newer server's: let go, the rest read.
        let mine: Mine = serde_json::from_str(
            r#"{"got":[{"key":"century","tier":1,"at":5},{"key":"moon","tier":1,"at":6}],
                "progress":[],"showcase":["century"],"audience":"everyone"}"#,
        )
        .unwrap();
        assert_eq!(mine.got[0].key, Key::Century);
        assert_eq!(mine.got[1].key, Key::Unknown);
        assert_eq!(mine.audience, Audience::Everyone);
    }

    #[test]
    fn the_catalogue_is_listed_as_it_is() {
        let listed = listed();
        assert_eq!(listed.len(), CATALOGUE.len());
        let json = serde_json::to_string(&listed[..2]).unwrap();
        assert_eq!(
            json,
            r#"[{"key":"first_ride","tiers":[1.0]},{"key":"kilometres","tiers":[100.0,1000.0,3400.0,10000.0]}]"#
        );
        let secret = listed.iter().find(|l| l.key == Key::Everesting).unwrap();
        assert!(secret.secret && !secret.souvenir);
        let night = listed.iter().find(|l| l.key == Key::NightRide).unwrap();
        assert!(night.souvenir && !night.secret);
        assert_eq!(
            serde_json::from_str::<Vec<Listed>>(&json).unwrap(),
            listed[..2]
        );
    }
}
