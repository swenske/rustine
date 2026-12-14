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
//! A badge is cast in a metal by how far up its tiers it is ([`Metal`],
//! [`Def::metal`]), but one done again: that one earns a star a tier,
//! three at most ([`Def::stars`]), the owner's choice of 2026-12-14 (his
//! canvas « Hauts faits : nouveaux badges »), with the scales he took
//! there: none to be had all in a fortnight.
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
    /// Rides of a hundred kilometres: one, five, twenty.
    Century,
    /// So many metres climbed in a ride: a thousand, then more.
    VerticalKm,
    /// The height of Everest climbed in all: once, three times, ten.
    Everest,
    /// Half the height of Everest climbed in a month, then all of it.
    EverestMonth,
    /// The height of Everest climbed in a ride.
    Everesting,
    /// The Col du Lurenberg ridden to its top: once, ten times, 25; and
    /// gold once under an hour ([`Got::gold`]).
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
    /// Tracks of theirs made routes.
    Builder,
    /// So many weeks in a row with a ride.
    Regular,
    /// The FTP test ridden to its end, so many times.
    Test,
    /// Rides with five minutes at 120 % of the FTP of the day.
    RedZone,
    /// Times the FTP went up, as the rides said.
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
    /// Sessions held to their powers 95 % of twenty minutes at least, on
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
    /// The routes whose board they led, now or once.
    First,
    /// The climbs of routes they were the fastest up: the polka-dot
    /// jersey.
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

/// What a badge is cast in: its tier's metal, from bronze to the
/// legendary's rainbow; locked before its first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Metal {
    #[default]
    Locked,
    Bronze,
    Silver,
    Gold,
    Platinum,
    Legendary,
}

impl Metal {
    /// The metals up from bronze, by a tier (1 bronze, 5 and up the
    /// legendary).
    pub const fn of_tier(tier: u8) -> Self {
        match tier {
            0 => Metal::Locked,
            1 => Metal::Bronze,
            2 => Metal::Silver,
            3 => Metal::Gold,
            4 => Metal::Platinum,
            _ => Metal::Legendary,
        }
    }

    /// As a number, 0 locked to 5 the legendary: what a server lists.
    pub const fn rank(self) -> u8 {
        self as u8
    }
}

/// What a [`Key`] takes: the values its tiers are reached at, whether it
/// is kept secret until it is reached, whether it is a souvenir (what
/// the game said its rides saw), whether it is one done again, whose
/// tiers are stars, and the metal of each tier where it is not its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Def {
    pub key: Key,
    pub tiers: &'static [f64],
    pub secret: bool,
    pub souvenir: bool,
    /// Done again: its three tiers are stars, the badge in silver, in
    /// gold with the third.
    pub stars: bool,
    /// The metal of each tier, where it is not the tier's own
    /// ([`Metal::of_tier`]).
    pub metals: &'static [Metal],
}

const fn def(key: Key, tiers: &'static [f64]) -> Def {
    Def {
        key,
        tiers,
        secret: false,
        souvenir: false,
        stars: false,
        metals: &[],
    }
}

/// One done again: a star a tier.
const fn starred(key: Key, tiers: &'static [f64]) -> Def {
    Def {
        stars: true,
        ..def(key, tiers)
    }
}

const fn souvenir(key: Key, tiers: &'static [f64]) -> Def {
    Def {
        souvenir: true,
        stars: true,
        ..def(key, tiers)
    }
}

/// As many stars as one done again has.
pub const STARS: u8 = 3;

/// Everything there is to achieve, in the order a page shows it.
pub const CATALOGUE: [Def; 34] = [
    def(Key::FirstRide, &[1.0]),
    // The last, the length of the equator.
    def(
        Key::Kilometres,
        &[250.0, 1000.0, 3400.0, 10_000.0, 40_075.0],
    ),
    starred(Key::Century, &[1.0, 5.0, 20.0]),
    def(Key::VerticalKm, &[1000.0, 1500.0, 2000.0]),
    def(
        Key::Everest,
        &[EVEREST_M, 3.0 * EVEREST_M, 10.0 * EVEREST_M],
    ),
    def(Key::EverestMonth, &[EVEREST_M / 2.0, EVEREST_M]),
    Def {
        secret: true,
        metals: &[Metal::Legendary],
        ..def(Key::Everesting, &[EVEREST_M])
    },
    starred(Key::Lurenberg, &[1.0, 10.0, 25.0]),
    def(Key::Listenbourg, &[1.0, 3.0, 5.0]),
    def(Key::TrackLaps, &[200.0, 1000.0, 4000.0, 10_000.0]),
    def(Key::Explorer, &[1.0, 2.0]),
    def(Key::Pioneer, &[1.0]),
    starred(Key::Builder, &[1.0, 3.0, 10.0]),
    def(Key::Regular, &[4.0, 12.0, 26.0, 52.0, 104.0]),
    starred(Key::Test, &[1.0, 4.0, 12.0]),
    starred(Key::RedZone, &[1.0, 10.0, 40.0]),
    starred(Key::Rise, &[1.0, 3.0, 6.0]),
    // Two machines a metal, the power station the legendary's.
    Def {
        metals: &[
            Metal::Bronze,
            Metal::Bronze,
            Metal::Silver,
            Metal::Silver,
            Metal::Gold,
            Metal::Gold,
            Metal::Platinum,
            Metal::Legendary,
        ],
        ..def(
            Key::Peak,
            &[300.0, 400.0, 500.0, 600.0, 700.0, 800.0, 900.0, 1000.0],
        )
    },
    def(Key::TwentyMinutes, &[200.0, 250.0, 300.0, 350.0, 400.0]),
    def(Key::HourPower, &[150.0, 200.0, 250.0, 300.0, 350.0]),
    def(Key::Energy, &[2.0, 10.0, 25.0, 50.0]),
    def(Key::Sessions, &[1.0, 10.0, 50.0, 150.0, 300.0]),
    starred(Key::OnTarget, &[1.0, 10.0, 30.0]),
    def(Key::HardMinutes, &[60.0, 300.0, 1000.0, 3000.0]),
    starred(Key::PlanDone, &[1.0, 3.0, 6.0]),
    def(Key::Supporter, &[10.0, 100.0, 500.0, 1000.0]),
    def(Key::Popular, &[10.0, 50.0, 250.0, 1000.0]),
    starred(Key::First, &[1.0, 5.0, 20.0]),
    starred(Key::Climber, &[1.0, 5.0, 25.0]),
    souvenir(Key::Rainbow, &[1.0, 5.0, 20.0]),
    souvenir(Key::ShootingStar, &[1.0, 5.0, 20.0]),
    souvenir(Key::Storm, &[1.0, 5.0, 20.0]),
    souvenir(Key::Snowfall, &[1.0, 5.0, 20.0]),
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

    /// What its badge is cast in at `tier` (0 before the first), and in
    /// gold at least where `gold` (the Col du Lurenberg under an hour).
    pub fn metal(&self, tier: u8, gold: bool) -> Metal {
        let metal = match usize::from(tier) {
            0 => return Metal::Locked,
            k if k <= self.metals.len() => self.metals[k - 1],
            k if self.stars && k >= usize::from(STARS) => Metal::Gold,
            _ if self.stars => Metal::Silver,
            _ => Metal::of_tier(tier),
        };
        if gold { metal.max(Metal::Gold) } else { metal }
    }

    /// The metal of each of its tiers.
    pub fn metals(&self) -> Vec<Metal> {
        (1..=self.tiers.len() as u8)
            .map(|tier| self.metal(tier, false))
            .collect()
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
    /// Done again: its tiers are stars.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stars: bool,
    /// The metal of each tier ([`Metal::rank`]: 1 bronze to 5 the
    /// legendary); none from a server before them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metals: Vec<u8>,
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
            stars: def.stars,
            metals: def.metals().into_iter().map(Metal::rank).collect(),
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
    /// In gold whatever its tier: the Col du Lurenberg ridden under an
    /// hour.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gold: bool,
}

impl Got {
    /// What its badge is cast in.
    pub fn metal(&self) -> Metal {
        self.key
            .def()
            .map_or(Metal::Locked, |def| def.metal(self.tier, self.gold))
    }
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
        assert_eq!((km.tier(249.0), km.tier(250.0), km.tier(5000.0)), (0, 1, 3));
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
        let json = serde_json::to_string(&listed[..3]).unwrap();
        assert_eq!(
            json,
            r#"[{"key":"first_ride","tiers":[1.0],"metals":[1]},{"key":"kilometres","tiers":[250.0,1000.0,3400.0,10000.0,40075.0],"metals":[1,2,3,4,5]},{"key":"century","tiers":[1.0,5.0,20.0],"stars":true,"metals":[2,2,3]}]"#
        );
        let secret = listed.iter().find(|l| l.key == Key::Everesting).unwrap();
        assert!(secret.secret && !secret.souvenir);
        let night = listed.iter().find(|l| l.key == Key::NightRide).unwrap();
        assert!(night.souvenir && !night.secret);
        assert_eq!(
            serde_json::from_str::<Vec<Listed>>(&json).unwrap(),
            listed[..3]
        );
        // A server before the metals: none said, none read.
        let old: Listed = serde_json::from_str(r#"{"key":"century","tiers":[100.0]}"#).unwrap();
        assert!(!old.stars && old.metals.is_empty());
    }

    #[test]
    fn a_badge_is_cast_by_its_tier_but_one_done_again_shines_with_stars() {
        use Metal::*;
        let metals = |key: Key| key.def().unwrap().metals();
        assert_eq!(
            metals(Key::Kilometres),
            [Bronze, Silver, Gold, Platinum, Legendary]
        );
        assert_eq!(metals(Key::Everest), [Bronze, Silver, Gold]);
        assert_eq!(metals(Key::Everesting), [Legendary]);
        assert_eq!(
            metals(Key::Peak),
            [
                Bronze, Bronze, Silver, Silver, Gold, Gold, Platinum, Legendary
            ]
        );
        // A star a tier: silver, gold with the third.
        for def in CATALOGUE.iter().filter(|def| def.stars) {
            assert_eq!(def.tiers.len(), usize::from(STARS), "{:?}", def.key);
            assert_eq!(def.metals(), [Silver, Silver, Gold], "{:?}", def.key);
        }
        // Every souvenir is one done again.
        assert!(
            CATALOGUE
                .iter()
                .filter(|def| def.souvenir)
                .all(|def| def.stars)
        );
        // The col under an hour: gold from its first star.
        let col = Key::Lurenberg.def().unwrap();
        assert_eq!(
            (col.metal(1, false), col.metal(1, true), col.metal(0, true)),
            (Silver, Gold, Locked)
        );
        let got = Got {
            key: Key::Lurenberg,
            tier: 2,
            at: 0,
            gold: true,
        };
        assert_eq!(got.metal(), Gold);
        assert_eq!(
            serde_json::to_string(&got).unwrap(),
            r#"{"key":"lurenberg","tier":2,"at":0,"gold":true}"#
        );
        // A server before the gold: not gold.
        let old: Got = serde_json::from_str(r#"{"key":"lurenberg","tier":1,"at":5}"#).unwrap();
        assert!(!old.gold);
    }
}
