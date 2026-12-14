//! A rider's fitness: their functional threshold power (FTP) and their
//! highest heart rate, which their training zones are made of; what their
//! rides say of them; and what a server offers to change.
//!
//! | Method | Path                  | Body           | Answer      |
//! |--------|-----------------------|----------------|-------------|
//! | GET    | `/me/fitness`         | –              | [`Fitness`] |
//! | PUT    | `/me/fitness`         | [`SetFitness`] | [`Fitness`] |
//! | POST   | `/me/fitness/decline` | [`Decline`]    | 204         |
//!
//! All of them need a session, and nobody but the rider reads any of it.
//! What a ride says of its rider (its best efforts, [`Bests`]) is worked
//! out by whoever holds its samples, as what it adds up to is.
//!
//! The FTP is the power a rider holds for about an hour (Allen and
//! Coggan). An effort of `t`, between 8 and 60 minutes, at `p` watts says
//! an FTP of `p × (t / 1 h)^K` ([`FTP_EXPONENT`]): 95 % of twenty minutes
//! and 91 % of eight, as the usual tests have it. A shorter effort says
//! nothing of it: a sprinter's would make it too high. Only an effort at
//! the rider's limit says their FTP, and a ride rarely is one: what the
//! rides say is offered, never taken ([`Offer`]), a rise as soon as a ride
//! shows it, a fall only when hard rides keep falling short of it (the
//! heart beating at [`HARD_PCT`] of its highest), since easy rides prove
//! nothing. The highest heart rate a ride shows is only ever as high as
//! the heart went: it is offered when it goes higher.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::activity::{Samples, Source};

/// The efforts a ride's best power is kept over, seconds.
pub const DURATIONS_S: [u32; 11] = [5, 60, 300, 480, 600, 720, 900, 1200, 1800, 2400, 3600];
/// A peak of power, seconds: what the achievement of the machines a rider
/// could run takes (`crate::achievements::Key::Peak`), kept apart from
/// the bests.
pub const PEAK_S: usize = 3;
/// The shortest and the longest effort that says an FTP, seconds.
pub const FTP_FROM_S: u32 = 480;
pub const FTP_UNTIL_S: u32 = 3600;
/// What an effort's power is raised by to say an FTP: `ln 0.95 / ln ⅓`,
/// so that twenty minutes say 95 % of their power.
pub const FTP_EXPONENT: f64 = 0.046_69;
/// A heart rate counts once held this many seconds: a strap's spike does
/// not.
pub const HELD_S: usize = 5;
/// The first seconds of a ride, while a strap settles, say nothing of the
/// highest heart rate.
pub const SETTLING_S: usize = 60;
/// Heart rates a heart beats at; a strap that says otherwise is wrong.
pub const HEART_BPM: RangeInclusive<u8> = 40..=230;

/// An FTP a rider may say, watts, and a highest heart rate, beats a
/// minute.
pub const FTP_W: RangeInclusive<u16> = 30..=2000;
pub const MAX_HEART_BPM: RangeInclusive<u16> = 100..=240;
/// How far back the rides say what they say, days.
pub const CURVE_DAYS: i64 = 90;
/// An FTP is said to fall only once this old, from the hard rides of as
/// many days.
pub const RECENT_DAYS: i64 = 42;
/// A rise is offered from this much more, percent and watts.
pub const RISE_PCT: f64 = 2.0;
pub const RISE_W: u16 = 3;
/// A fall is offered from this much less, percent.
pub const FALL_PCT: f64 = 5.0;
/// A ride is hard when the heart beat at this much of its highest.
pub const HARD_PCT: f64 = 93.0;
/// So many hard rides falling short make a fall.
pub const HARD_RIDES: usize = 3;
/// An offer said no to comes again after so many days, or sooner when it
/// moves on as far again.
pub const DECLINED_DAYS: i64 = 30;

const DAY_S: i64 = 86_400;

/// The best mean power over a stretch of a ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Effort {
    /// How long, seconds.
    pub s: u32,
    pub w: u16,
}

/// What a ride says of its rider.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bests {
    /// Its best mean power over each of [`DURATIONS_S`] it lasted, on a
    /// trainer only (the keys, or power the game made up, say nothing).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub power: Vec<Effort>,
    /// The highest heart rate held [`HELD_S`] seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heart_bpm: Option<u8>,
}

impl Bests {
    /// The best mean power over `s` seconds, if the ride says it.
    pub fn power_over(&self, s: u32) -> Option<u16> {
        self.power.iter().find(|e| e.s == s).map(|e| e.w)
    }

    /// The FTP the ride's efforts of 8 to 60 minutes say, and the effort
    /// that says the most.
    pub fn ftp(&self) -> Option<(u16, Effort)> {
        self.power
            .iter()
            .filter(|e| (FTP_FROM_S..=FTP_UNTIL_S).contains(&e.s))
            .map(|e| (ftp_of(*e), *e))
            .max_by_key(|(ftp, _)| *ftp)
    }
}

/// The FTP an effort says.
pub fn ftp_of(effort: Effort) -> u16 {
    let share = (f64::from(effort.s) / 3600.0).powf(FTP_EXPONENT);
    (f64::from(effort.w) * share).round() as u16
}

impl Samples {
    /// The best power the ride held [`PEAK_S`] seconds, its power from
    /// `source`: a trainer's alone.
    pub fn peak_w(&self, source: Source) -> Option<u16> {
        if source != Source::Trainer {
            return None;
        }
        self.power_w
            .windows(PEAK_S)
            .map(|held| held.iter().map(|w| u32::from(*w)).sum::<u32>())
            .max()
            .map(|sum| (f64::from(sum) / PEAK_S as f64).round() as u16)
            .filter(|w| *w > 0)
    }

    /// What the ride says of its rider, its power from `source`.
    pub fn bests(&self, source: Source) -> Bests {
        Bests {
            power: if source == Source::Trainer {
                mean_maximal(&self.power_w)
            } else {
                Vec::new()
            },
            heart_bpm: held_heart(&self.heart_bpm),
        }
    }
}

/// The best mean power over each of [`DURATIONS_S`] the ride lasted.
fn mean_maximal(power_w: &[u16]) -> Vec<Effort> {
    let mut sums = Vec::with_capacity(power_w.len() + 1);
    sums.push(0u64);
    for w in power_w {
        sums.push(sums.last().copied().unwrap_or(0) + u64::from(*w));
    }
    DURATIONS_S
        .iter()
        .filter(|s| **s as usize <= power_w.len())
        .filter_map(|&s| {
            let d = s as usize;
            let best = (0..=power_w.len() - d)
                .map(|i| sums[i + d] - sums[i])
                .max()?;
            let w = (best as f64 / f64::from(s)).round() as u16;
            (w > 0).then_some(Effort { s, w })
        })
        .collect()
}

/// The highest heart rate held [`HELD_S`] seconds, the first seconds
/// left out; seconds without one, or with one no heart beats at, break a
/// hold.
fn held_heart(beats: &[u8]) -> Option<u8> {
    beats
        .get(SETTLING_S..)?
        .windows(HELD_S)
        .filter(|held| held.iter().all(|b| HEART_BPM.contains(b)))
        .filter_map(|held| held.iter().min().copied())
        .max()
}

/// What is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The FTP, watts.
    Ftp,
    /// The highest heart rate, beats a minute.
    MaxHeart,
    /// Something a newer build knows.
    #[serde(other)]
    Unknown,
}

impl Kind {
    /// As it goes in a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ftp => "ftp",
            Self::MaxHeart => "max_heart",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "ftp" => Self::Ftp,
            "max_heart" => Self::MaxHeart,
            _ => Self::Unknown,
        }
    }
}

/// Where a value came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// The rider said it.
    Entered,
    /// Their age said it (the highest heart rate only).
    Age,
    /// Their rides said it, and they took it.
    Rides,
    /// A test said it.
    Test,
    /// Something a newer build knows.
    #[default]
    #[serde(other)]
    Unknown,
}

impl How {
    /// As it goes in a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Entered => "entered",
            Self::Age => "age",
            Self::Rides => "rides",
            Self::Test => "test",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "entered" => Self::Entered,
            "age" => Self::Age,
            "rides" => Self::Rides,
            "test" => Self::Test,
            _ => Self::Unknown,
        }
    }
}

/// A value a rider took, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub kind: Kind,
    pub value: u16,
    /// Unix time.
    pub at: i64,
    pub how: How,
    /// The ride that said it, if one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ride: Option<i64>,
}

/// The best mean power over a duration in the last [`CURVE_DAYS`], and
/// the ride it was ridden in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Best {
    pub s: u32,
    pub w: u16,
    /// When that ride started, Unix time.
    pub at: i64,
    pub ride: i64,
}

/// What the rides of the last [`CURVE_DAYS`] say, at most, and which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Estimate {
    pub value: u16,
    /// When that ride started, Unix time.
    pub at: i64,
    pub ride: i64,
    /// The effort that says it (an FTP's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
}

/// A value the rides say has changed, for the rider to take or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub kind: Kind,
    pub value: u16,
    /// The value it would replace.
    pub was: u16,
    /// The ride that says it most, and when it started.
    pub ride: i64,
    pub at: i64,
    /// The effort that says it (an FTP's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<Effort>,
}

impl Offer {
    /// Whether it is lower than what it would replace.
    pub fn falls(&self) -> bool {
        self.value < self.was
    }
}

/// What a rider's fitness is, as far as the server knows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fitness {
    /// The FTP they took last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ftp: Option<Mark>,
    /// The highest heart rate they took last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_heart: Option<Mark>,
    /// All they took, the oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Mark>,
    /// Their best power over each of [`DURATIONS_S`], in the last
    /// [`CURVE_DAYS`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curve: Vec<Best>,
    /// The FTP and the highest heart rate their rides of the last
    /// [`CURVE_DAYS`] say, at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ftp_estimate: Option<Estimate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heart_estimate: Option<Estimate>,
    /// What their rides say has changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<Offer>,
}

/// A ride as what it says of its rider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ridden {
    pub id: i64,
    /// When it started, Unix time.
    pub at: i64,
    pub bests: Bests,
}

/// An offer the rider said no to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Declined {
    pub kind: Kind,
    pub value: u16,
    /// Unix time.
    pub at: i64,
}

impl Fitness {
    /// What a rider's `history` (in the order it was taken), their rides
    /// of the last [`CURVE_DAYS`] and the offers they declined make, at
    /// `now`.
    pub fn of(history: Vec<Mark>, rides: &[Ridden], declined: &[Declined], now: i64) -> Self {
        let rides: Vec<&Ridden> = rides
            .iter()
            .filter(|r| r.at >= now - CURVE_DAYS * DAY_S)
            .collect();
        let last = |kind: Kind| history.iter().rev().find(|m| m.kind == kind).copied();
        let (ftp, max_heart) = (last(Kind::Ftp), last(Kind::MaxHeart));
        let curve = DURATIONS_S
            .iter()
            .filter_map(|&s| {
                rides
                    .iter()
                    .filter_map(|r| {
                        r.bests.power_over(s).map(|w| Best {
                            s,
                            w,
                            at: r.at,
                            ride: r.id,
                        })
                    })
                    .max_by_key(|b| (b.w, b.at))
            })
            .collect();
        let ftp_estimate = best_ftp(rides.iter().copied());
        let heart_estimate = best_heart(rides.iter().copied());
        let mut offers = Vec::new();
        if let Some(ftp) = ftp {
            let since = rides.iter().copied().filter(|r| r.at > ftp.at);
            if let Some(best) = best_ftp(since) {
                let more = f64::from(ftp.value) * (1.0 + RISE_PCT / 100.0);
                if f64::from(best.value) >= more && best.value >= ftp.value + RISE_W {
                    offers.push(offer(Kind::Ftp, best, ftp.value));
                }
            }
            if let Some(fall) = fall(ftp, max_heart, &rides, now) {
                offers.push(fall);
            }
        }
        if let Some(heart) = max_heart {
            let since = rides.iter().copied().filter(|r| r.at > heart.at);
            if let Some(best) = best_heart(since)
                && best.value > heart.value
            {
                offers.push(offer(Kind::MaxHeart, best, heart.value));
            }
        }
        offers.retain(|o| {
            let taken = if o.kind == Kind::Ftp { ftp } else { max_heart };
            !declined.iter().any(|d| {
                d.kind == o.kind
                    && taken.is_none_or(|t| d.at > t.at)
                    && now - d.at < DECLINED_DAYS * DAY_S
                    && !moved_on(o, d.value)
            })
        });
        Self {
            ftp,
            max_heart,
            history,
            curve,
            ftp_estimate,
            heart_estimate,
            offers,
        }
    }
}

fn offer(kind: Kind, best: Estimate, was: u16) -> Offer {
    Offer {
        kind,
        value: best.value,
        was,
        ride: best.ride,
        at: best.at,
        effort: best.effort,
    }
}

/// The FTP the rides say at most.
fn best_ftp<'a>(rides: impl Iterator<Item = &'a Ridden>) -> Option<Estimate> {
    rides
        .filter_map(|r| {
            r.bests.ftp().map(|(value, effort)| Estimate {
                value,
                at: r.at,
                ride: r.id,
                effort: Some(effort),
            })
        })
        .max_by_key(|e| (e.value, e.at))
}

/// The highest heart rate the rides say.
fn best_heart<'a>(rides: impl Iterator<Item = &'a Ridden>) -> Option<Estimate> {
    rides
        .filter_map(|r| {
            r.bests.heart_bpm.map(|bpm| Estimate {
                value: u16::from(bpm),
                at: r.at,
                ride: r.id,
                effort: None,
            })
        })
        .max_by_key(|e| (e.value, e.at))
}

/// A lower FTP, when it is [`RECENT_DAYS`] old or more and the hard rides
/// of as many days fall short of it.
fn fall(ftp: Mark, max_heart: Option<Mark>, rides: &[&Ridden], now: i64) -> Option<Offer> {
    let max_heart = max_heart?;
    if now - ftp.at < RECENT_DAYS * DAY_S {
        return None;
    }
    let recent: Vec<&Ridden> = rides
        .iter()
        .copied()
        .filter(|r| r.at >= now - RECENT_DAYS * DAY_S)
        .collect();
    let hard_bpm = f64::from(max_heart.value) * HARD_PCT / 100.0;
    let hard = recent
        .iter()
        .filter(|r| r.bests.heart_bpm.is_some_and(|b| f64::from(b) >= hard_bpm))
        .count();
    if hard < HARD_RIDES {
        return None;
    }
    let best = best_ftp(recent.into_iter())?;
    let less = f64::from(ftp.value) * (1.0 - FALL_PCT / 100.0);
    (f64::from(best.value) <= less).then(|| offer(Kind::Ftp, best, ftp.value))
}

/// Whether an offer went as far again beyond the value declined, the way
/// it goes.
fn moved_on(offer: &Offer, declined: u16) -> bool {
    let (value, declined) = (f64::from(offer.value), f64::from(declined));
    match (offer.kind, offer.falls()) {
        (Kind::Ftp, false) => {
            value >= declined * (1.0 + RISE_PCT / 100.0) && value >= declined + f64::from(RISE_W)
        }
        (Kind::Ftp, true) => value <= declined * (1.0 - FALL_PCT / 100.0),
        _ => value > declined,
    }
}

/// What a rider takes: an FTP, a highest heart rate, or both.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetFitness {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ftp_w: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_heart_bpm: Option<u16>,
    #[serde(default)]
    pub how: How,
    /// The ride that said it, if one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ride: Option<i64>,
}

/// An offer the rider says no to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decline {
    pub kind: Kind,
    pub value: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    /// A ride of `seconds` at `watts`, its heart at `bpm`.
    fn steady(seconds: usize, watts: u16, bpm: u8) -> Samples {
        Samples {
            distance_dm: (1..=seconds as u32).map(|k| k * 80).collect(),
            speed_cms: vec![800; seconds],
            power_w: vec![watts; seconds],
            cadence_rpm: vec![90; seconds],
            heart_bpm: vec![bpm; seconds],
            ..Samples::default()
        }
    }

    fn ridden(id: i64, days_ago: i64, ftp_effort: Option<(u32, u16)>, bpm: Option<u8>) -> Ridden {
        Ridden {
            id,
            at: NOW - days_ago * DAY_S,
            bests: Bests {
                power: ftp_effort
                    .map(|(s, w)| vec![Effort { s, w }])
                    .unwrap_or_default(),
                heart_bpm: bpm,
            },
        }
    }

    fn mark(kind: Kind, value: u16, days_ago: i64) -> Mark {
        Mark {
            kind,
            value,
            at: NOW - days_ago * DAY_S,
            how: How::Entered,
            ride: None,
        }
    }

    #[test]
    fn twenty_minutes_say_95_percent_and_eight_91() {
        assert_eq!(ftp_of(Effort { s: 1200, w: 300 }), 285);
        assert_eq!(ftp_of(Effort { s: 480, w: 300 }), 273);
        assert_eq!(ftp_of(Effort { s: 3600, w: 300 }), 300);
        let exact = 0.95f64.ln() / (1.0f64 / 3.0).ln();
        assert!((FTP_EXPONENT - exact).abs() < 1e-5);
    }

    #[test]
    fn a_ride_says_its_best_efforts_and_its_held_heart_rate() {
        // A quarter of an hour easy, twenty minutes hard, then easy again.
        let mut ride = steady(3600, 150, 130);
        for k in 900..2100 {
            ride.power_w[k] = 280;
            ride.heart_bpm[k] = 165;
        }
        // The strap's spike, a second without, and its first minute.
        ride.heart_bpm[2500] = 210;
        ride.heart_bpm[2600] = 0;
        ride.heart_bpm[10] = 220;
        let bests = ride.bests(Source::Trainer);
        assert_eq!(bests.power_over(5), Some(280));
        assert_eq!(bests.power_over(1200), Some(280));
        assert_eq!(bests.power_over(3600), Some(193));
        assert_eq!(bests.heart_bpm, Some(165));
        assert_eq!(bests.ftp(), Some((266, Effort { s: 1200, w: 280 })));
        // The keys, or power made up, say nothing of the legs.
        let keys = ride.bests(Source::Keyboard);
        assert!(keys.power.is_empty());
        assert_eq!(keys.heart_bpm, Some(165));
        // A short ride says only what it lasted; without a strap, no heart.
        let short = Samples {
            heart_bpm: Vec::new(),
            ..steady(400, 200, 0)
        };
        let bests = short.bests(Source::Trainer);
        assert_eq!(
            bests.power.iter().map(|e| e.s).collect::<Vec<_>>(),
            [5, 60, 300]
        );
        assert_eq!(bests.ftp(), None);
        assert_eq!(bests.heart_bpm, None);
    }

    #[test]
    fn a_peak_is_three_seconds_on_a_trainer() {
        // Four seconds of a sprint, the second of them higher still: three
        // of them count, more than five do.
        let mut ride = steady(60, 150, 0);
        ride.power_w[20..24].copy_from_slice(&[900, 1100, 1000, 700]);
        assert_eq!(ride.peak_w(Source::Trainer), Some(1000));
        assert_eq!(ride.bests(Source::Trainer).power_over(5), Some(770));
        // The keys say nothing of the legs, nor does a ride without power.
        assert_eq!(ride.peak_w(Source::Keyboard), None);
        assert_eq!(steady(60, 0, 0).peak_w(Source::Trainer), None);
        assert_eq!(steady(2, 500, 0).peak_w(Source::Trainer), None);
    }

    #[test]
    fn bests_on_the_wire() {
        let bests = Bests {
            power: vec![Effort { s: 1200, w: 280 }],
            heart_bpm: Some(171),
        };
        let json = serde_json::to_string(&bests).unwrap();
        assert_eq!(json, r#"{"power":[{"s":1200,"w":280}],"heart_bpm":171}"#);
        assert_eq!(
            serde_json::from_str::<Bests>("{}").unwrap(),
            Bests::default()
        );
        let newer: Mark =
            serde_json::from_str(r#"{"kind":"lthr","value":160,"at":1,"how":"lab"}"#).unwrap();
        assert_eq!((newer.kind, newer.how), (Kind::Unknown, How::Unknown));
    }

    #[test]
    fn the_rides_say_the_most_they_can_and_the_curve() {
        let rides = [
            ridden(1, 80, Some((1200, 260)), Some(170)),
            ridden(2, 10, Some((480, 300)), Some(176)),
            ridden(3, 100, Some((1200, 400)), Some(190)),
        ];
        let fitness = Fitness::of(Vec::new(), &rides, &[], NOW);
        // The ride of 100 days ago is too old to count.
        let estimate = fitness.ftp_estimate.unwrap();
        assert_eq!((estimate.value, estimate.ride), (273, 2));
        assert_eq!(fitness.heart_estimate.unwrap().value, 176);
        assert_eq!(
            fitness
                .curve
                .iter()
                .map(|b| (b.s, b.w, b.ride))
                .collect::<Vec<_>>(),
            [(480, 300, 2), (1200, 260, 1)]
        );
        // Nothing taken yet: nothing to offer, only what the rides say.
        assert!(fitness.offers.is_empty());
    }

    #[test]
    fn a_rise_is_offered_once_a_ride_shows_it() {
        let history = vec![mark(Kind::Ftp, 250, 20), mark(Kind::MaxHeart, 180, 20)];
        // Before the FTP was taken, or not 2 % more (253 W): nothing.
        let rides = [
            ridden(1, 30, Some((1200, 300)), None),
            ridden(2, 5, Some((1200, 266)), None),
        ];
        assert!(
            Fitness::of(history.clone(), &rides, &[], NOW)
                .offers
                .is_empty()
        );
        // 20 minutes at 280 W say 266 W.
        let rides = [ridden(3, 1, Some((1200, 280)), Some(183))];
        let fitness = Fitness::of(history.clone(), &rides, &[], NOW);
        assert_eq!(fitness.ftp.unwrap().value, 250);
        let offers: Vec<_> = fitness
            .offers
            .iter()
            .map(|o| (o.kind, o.value, o.was, o.ride))
            .collect();
        assert_eq!(
            offers,
            [(Kind::Ftp, 266, 250, 3), (Kind::MaxHeart, 183, 180, 3)]
        );
        assert!(!fitness.offers[0].falls());
    }

    #[test]
    fn a_fall_takes_hard_rides_falling_short_of_an_old_ftp() {
        let history = vec![mark(Kind::Ftp, 300, 60), mark(Kind::MaxHeart, 190, 60)];
        // Three hard rides (177 bpm is 93 % of 190), the best saying 266.
        let hard = [
            ridden(1, 30, Some((1200, 280)), Some(178)),
            ridden(2, 20, Some((1200, 270)), Some(180)),
            ridden(3, 10, Some((1200, 260)), Some(177)),
        ];
        let fitness = Fitness::of(history.clone(), &hard, &[], NOW);
        assert_eq!(fitness.offers.len(), 1);
        let offer = fitness.offers[0];
        assert_eq!((offer.value, offer.was, offer.ride), (266, 300, 1));
        assert!(offer.falls());
        // Easy rides prove nothing.
        let mut easy = hard.clone();
        easy[2].bests.heart_bpm = Some(150);
        assert!(
            Fitness::of(history.clone(), &easy, &[], NOW)
                .offers
                .is_empty()
        );
        // Nor do hard ones against a recent FTP, or without a highest
        // heart rate to say what hard is.
        let recent = vec![mark(Kind::Ftp, 300, 20), mark(Kind::MaxHeart, 190, 60)];
        assert!(Fitness::of(recent, &hard, &[], NOW).offers.is_empty());
        let no_heart = vec![mark(Kind::Ftp, 300, 60)];
        assert!(Fitness::of(no_heart, &hard, &[], NOW).offers.is_empty());
    }

    #[test]
    fn an_offer_declined_comes_again_later_or_further() {
        let history = vec![mark(Kind::Ftp, 250, 20)];
        let rides = [ridden(1, 1, Some((1200, 280)), None)];
        let declined = |value, days_ago| Declined {
            kind: Kind::Ftp,
            value,
            at: NOW - days_ago * DAY_S,
        };
        let offered = |declined: &[Declined]| Fitness::of(history.clone(), &rides, declined, NOW);
        assert!(offered(&[declined(266, 2)]).offers.is_empty());
        // 266 is not 2 % over 261, but over 260, and 3 W more: as far
        // again.
        assert!(offered(&[declined(261, 2)]).offers.is_empty());
        assert_eq!(offered(&[declined(260, 2)]).offers.len(), 1);
        // A month later, it comes again.
        assert_eq!(offered(&[declined(266, 31)]).offers.len(), 1);
        // Declined before the FTP was taken: it does not count.
        assert_eq!(offered(&[declined(266, 25)]).offers.len(), 1);
    }
}
