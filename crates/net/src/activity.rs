//! Rides kept by a server: what a game sends when a ride ends, and what a
//! server gives back.
//!
//! | Method | Path                     | Body            | Answer                         |
//! |--------|--------------------------|-----------------|--------------------------------|
//! | POST   | `/activities`            | [`NewActivity`] | 201 [`ActivitySummary`]; 200 when it was already there |
//! | GET    | `/activities`            | `?limit=&before=` | `[`[`ActivitySummary`]`]`, the latest first |
//! | GET    | `/activities/{id}`       | –               | [`ActivityDetail`]             |
//! | DELETE | `/activities/{id}`       | –               | 204                            |
//! | GET    | `/activities/{id}/fit`   | –               | the ride as a FIT file         |
//!
//! All of them need a session, and a rider only ever sees their own rides
//! here: somebody else's is not found. Their followers see what they add
//! up to, and nothing more, in [`crate::social`]. A ride is a column of numbers per thing
//! measured, one number a second, as whole numbers: a ride of three hours
//! is half a megabyte of JSON.
//!
//! The game gives each ride an identifier of its own before sending it, so
//! that a ride sent twice (the answer got lost) is kept once. What a ride
//! adds up to is worked out by whoever holds the samples, never taken from
//! the other side: [`Samples::totals`], and the fastest whole lap of its
//! route ([`Samples::best_lap_s`]), which the route's best times are made
//! of ([`crate::routes::Board`]).

use crate::connections::Export;
use rustine_proto::fit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The longest ride kept: twelve hours, a sample a second.
pub const MAX_SAMPLES: usize = 12 * 3600;
/// A ride shorter than this, in seconds or in metres, is not worth keeping.
pub const MIN_SECONDS: usize = 60;
pub const MIN_METRES: f32 = 200.0;
/// Slower than this, a rider is not moving, cm/s.
pub const MOVING_CMS: u16 = 50;
/// A route shorter than this has no laps that count.
pub const MIN_LAP_M: u32 = 200;
/// As many characters as a ride's title holds.
pub const MAX_TITLE_CHARS: usize = 120;
/// A lap of the velodrome, metres: a ride without a route is ridden
/// there, and its laps are counted from its distance.
pub const TRACK_LAP_M: f32 = 250.0;
/// Where along its lap a ride on the velodrome begins, metres past the
/// finish line, when its game does not say ([`NewActivity::route_from_m`]):
/// the games up to 0.88 set off 20 metres before the line.
pub const TRACK_FROM_M: u32 = 230;
/// A lap counts on a route's board only where the trainer followed at
/// least this much of the road's grade all along it, percent.
pub const MIN_GRADE_PCT: u8 = 50;

/// The longest sealed copy of a ride's samples, as sent (base64url).
pub const MAX_SEALED_CHARS: usize = 3 << 20;

/// What a ride's samples are sealed with in its rider's vault
/// (`crate::vault`): its rider's name and its own (the game's), so that one
/// ride's cannot be taken for another's.
pub fn ride_context(username: &str, client_id: &str) -> Vec<u8> {
    format!("rustine/v1/ride|{username}|{}", client_id.to_lowercase()).into_bytes()
}

/// A ride's samples sealed again, from a copy the server kept as it came:
/// the envelope (base64url), and the SHA-256 of the samples sealed
/// ([`Samples::digest`], base64url), which the server checks against its
/// own copy before it lets that go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resealed {
    pub sealed: String,
    pub digest: String,
}

/// The samples of a sealed ride, sent for Strava to have it: the server
/// keeps them only until Strava does. Or of a ride on the velodrome kept
/// sealed before its track had a board, sent once for the server to time
/// its laps (`GET /activities/unplaced` lists them, `PUT
/// /activities/{id}/placed` takes them): it keeps none of them, and takes
/// them only where their SHA-256 is the one it kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForExport {
    pub samples: Samples,
}

/// Where the power of a ride came from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A trainer: real legs.
    Trainer,
    /// A trainer that measures no power (an exercise bike): real legs,
    /// a power estimated from their cadence. Nothing it says is a time
    /// on a board nor a best.
    Estimated,
    /// The arrow keys.
    Keyboard,
    /// Made up by the game.
    Simulated,
    /// Something a newer build knows.
    #[default]
    #[serde(other)]
    Unknown,
}

impl Source {
    /// As it goes on the wire and in a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trainer => "trainer",
            Self::Estimated => "estimated",
            Self::Keyboard => "keyboard",
            Self::Simulated => "simulated",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        match text {
            "trainer" => Self::Trainer,
            "estimated" => Self::Estimated,
            "keyboard" => Self::Keyboard,
            "simulated" => Self::Simulated,
            _ => Self::Unknown,
        }
    }
}

/// A ride, second by second: the same number of values in every column
/// that is there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Samples {
    /// Decimetres ridden since the start.
    pub distance_dm: Vec<u32>,
    /// Centimetres a second.
    pub speed_cms: Vec<u16>,
    pub power_w: Vec<u16>,
    pub cadence_rpm: Vec<u8>,
    /// Beats a minute; 0 where the strap said nothing. Empty without a strap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heart_bpm: Vec<u8>,
    /// Decimetres above sea level. Empty where the ground has no height
    /// (a velodrome).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub altitude_dm: Vec<i32>,
    /// Latitude and longitude, in ten-millionths of a degree. Empty when
    /// the road is nowhere on Earth.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lat_e7: Vec<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lon_e7: Vec<i32>,
    /// How much of the road's grade the trainer followed, percent: 0
    /// where it followed none (unticked, or a trainer only read). Empty
    /// from games before 0.50, whose laps count as they did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grade_pct: Vec<u8>,
}

/// What a ride adds up to.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Totals {
    pub elapsed_s: u32,
    /// The seconds spent moving.
    pub moving_s: u32,
    pub distance_m: f32,
    pub climb_m: f32,
    pub avg_power_w: Option<u16>,
    pub max_power_w: Option<u16>,
    pub avg_heart_bpm: Option<u8>,
    pub max_heart_bpm: Option<u8>,
    /// Over the seconds the legs turned.
    pub avg_cadence_rpm: Option<u8>,
    /// The work put in the pedals.
    pub energy_kj: u32,
    /// The turns of the pedals, from the cadence of each second.
    pub pedal_turns: u32,
}

impl Samples {
    /// The bytes the samples are sealed as (before compression), and named
    /// by: their JSON, the same from the game and the server for the same
    /// samples.
    pub fn canonical(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// What names them: the SHA-256 of [`Samples::canonical`].
    pub fn digest(&self) -> [u8; 32] {
        Sha256::digest(self.canonical()).into()
    }

    /// How many seconds the ride has.
    pub fn len(&self) -> usize {
        self.distance_dm.len()
    }

    pub fn is_empty(&self) -> bool {
        self.distance_dm.is_empty()
    }

    /// Whether the ride says where on Earth it went.
    pub fn has_position(&self) -> bool {
        !self.lat_e7.is_empty()
    }

    /// What is wrong with the samples, if anything: columns of different
    /// lengths, a ride too long, numbers no bike gives.
    pub fn check(&self) -> Result<(), &'static str> {
        let count = self.len();
        if count == 0 {
            return Err("no samples");
        }
        if count > MAX_SAMPLES {
            return Err("too many samples");
        }
        let whole = [
            self.speed_cms.len(),
            self.power_w.len(),
            self.cadence_rpm.len(),
        ];
        let optional = [
            self.heart_bpm.len(),
            self.altitude_dm.len(),
            self.lat_e7.len(),
            self.lon_e7.len(),
            self.grade_pct.len(),
        ];
        if whole.iter().any(|len| *len != count)
            || optional.iter().any(|len| *len != 0 && *len != count)
            || self.lat_e7.len() != self.lon_e7.len()
        {
            return Err("columns of different lengths");
        }
        if self.distance_dm.windows(2).any(|pair| pair[1] < pair[0]) {
            return Err("a distance that goes backwards");
        }
        let plausible = self.speed_cms.iter().all(|v| *v <= 4000)
            && self.power_w.iter().all(|v| *v <= 3000)
            && self.cadence_rpm.iter().all(|v| *v <= 250)
            && self
                .altitude_dm
                .iter()
                .all(|v| (-5000..=90_000).contains(v))
            && self.lat_e7.iter().all(|v| v.abs() <= 900_000_000)
            && self.lon_e7.iter().all(|v| v.abs() <= 1_800_000_000)
            && self.grade_pct.iter().all(|v| *v <= 100);
        if !plausible {
            return Err("a value no bike gives");
        }
        Ok(())
    }

    /// What the ride adds up to.
    pub fn totals(&self) -> Totals {
        let count = self.len();
        let mean = |sum: u64, over: usize| (over > 0).then(|| (sum as f64 / over as f64).round());
        let work_j: u64 = self.power_w.iter().map(|w| u64::from(*w)).sum();
        let turning: Vec<u64> = self
            .cadence_rpm
            .iter()
            .filter(|rpm| **rpm > 0)
            .map(|rpm| u64::from(*rpm))
            .collect();
        let beats: Vec<u8> = self.heart_bpm.iter().copied().filter(|b| *b > 0).collect();
        let climb_dm: i64 = self
            .altitude_dm
            .windows(2)
            .map(|pair| i64::from((pair[1] - pair[0]).max(0)))
            .sum();
        Totals {
            elapsed_s: count as u32,
            moving_s: self.speed_cms.iter().filter(|v| **v >= MOVING_CMS).count() as u32,
            distance_m: self.distance_dm.last().map_or(0.0, |dm| *dm as f32 / 10.0),
            climb_m: climb_dm as f32 / 10.0,
            avg_power_w: mean(work_j, count).map(|w| w as u16),
            max_power_w: self.power_w.iter().copied().max(),
            avg_heart_bpm: mean(
                beats.iter().map(|b| u64::from(*b)).sum::<u64>(),
                beats.len(),
            )
            .map(|b| b as u8),
            max_heart_bpm: beats.iter().copied().max(),
            avg_cadence_rpm: mean(turning.iter().sum::<u64>(), turning.len()).map(|rpm| rpm as u8),
            energy_kj: (work_j as f64 / 1000.0).round() as u32,
            pedal_turns: (turning.iter().sum::<u64>() as f64 / 60.0).round() as u32,
        }
    }

    /// The fastest whole lap of a route `length_m` long, in seconds: from
    /// the moment the distance ridden passed a whole number of laps to the
    /// moment it passed the next, each found between the two seconds
    /// around it. A ride starts on the route's start line; a road that is
    /// not a loop sends its rider back there at its end, so that a ride
    /// along it is laps of it too. A lap counts only where the trainer
    /// followed [`MIN_GRADE_PCT`] of the grade or more all along it (when
    /// the ride says). None before a lap is whole.
    pub fn best_lap_s(&self, length_m: u32) -> Option<u32> {
        self.best_lap_s_from(length_m, 0)
    }

    /// [`Samples::best_lap_s`] of a ride that began `from_m` metres along
    /// the route rather than on its line
    /// ([`NewActivity::route_from_m`]): what it rode before it first came
    /// to the line is no lap, and its laps are counted from there.
    pub fn best_lap_s_from(&self, length_m: u32, from_m: u32) -> Option<u32> {
        self.best_lap(length_m, from_m)
            .map(|(_, from, to)| (to - from).round().max(1.0) as u32)
    }

    /// The same lap in tenths of a second, as finely as the seconds
    /// around its lines say it: what tells two laps of the velodrome
    /// apart.
    pub fn best_lap_ds_from(&self, length_m: u32, from_m: u32) -> Option<u32> {
        self.best_lap(length_m, from_m)
            .map(|(_, from, to)| ((to - from) * 10.0).round().max(10.0) as u32)
    }

    /// The same lap in hundredths of a second: what the velodrome's
    /// times say, from games that write where the rider was at each
    /// second itself (since 0.90; the frame after it before, up to a
    /// hundredth or two later).
    pub fn best_lap_cs_from(&self, length_m: u32, from_m: u32) -> Option<u32> {
        self.best_lap(length_m, from_m)
            .map(|(_, from, to)| ((to - from) * 100.0).round().max(100.0) as u32)
    }

    /// How the fastest whole lap ([`Samples::best_lap_s`]) went: the
    /// decimetres ridden from its line at each second from its start, to
    /// the first second at or past its end, a lap or more. What a ghost
    /// rides.
    pub fn best_lap_trace(&self, length_m: u32) -> Option<Vec<u32>> {
        self.best_lap_trace_from(length_m, 0)
    }

    /// [`Samples::best_lap_trace`] of a ride that began `from_m` metres
    /// along the route.
    pub fn best_lap_trace_from(&self, length_m: u32, from_m: u32) -> Option<Vec<u32>> {
        let (line, from, to) = self.best_lap(length_m, from_m)?;
        let seconds = (to - from).ceil().max(1.0) as usize;
        Some(
            (0..=seconds)
                .map(|k| (self.distance_at(from + k as f64) - line).round().max(0.0) as u32)
                .collect(),
        )
    }

    /// The fastest the ride went up `climb` of a route `length_m` long,
    /// seconds: from the moment the distance ridden passed its foot (laps
    /// of the route add up) to the moment it passed its top, on the
    /// trainer following the grade as a lap must ([`MIN_GRADE_PCT`]).
    /// None where it never went up it whole.
    pub fn best_climb_s(&self, length_m: u32, climb: Climb) -> Option<u32> {
        self.best_climb_s_from(length_m, 0, climb)
    }

    /// [`Samples::best_climb_s`] of a ride that began `from_m` metres
    /// along the route: a climb it began above the foot of is not timed
    /// that time round.
    pub fn best_climb_s_from(&self, length_m: u32, from_m: u32, climb: Climb) -> Option<u32> {
        if length_m < MIN_LAP_M || !climb.fits(length_m) || from_m >= length_m {
            return None;
        }
        let lap_dm = f64::from(length_m) * 10.0;
        let ridden = f64::from(*self.distance_dm.last()?);
        // Where the climb is in what the ride rode: its place on the
        // route, less where the ride began.
        let began = f64::from(from_m) * 10.0;
        let (foot, top) = (
            f64::from(climb.from_m) * 10.0 - began,
            f64::from(climb.to_m) * 10.0 - began,
        );
        let mut best: Option<f64> = None;
        let mut lap = if foot < 0.0 { 1.0 } else { 0.0 };
        while lap * lap_dm + top <= ridden {
            let from = self.time_at(lap * lap_dm + foot);
            let to = self.time_at(lap * lap_dm + top);
            if let (Some(from), Some(to)) = (from, to)
                && self.followed(from, to)
            {
                best = Some(best.map_or(to - from, |b| b.min(to - from)));
            }
            lap += 1.0;
        }
        best.map(|s| s.round().max(1.0) as u32)
    }

    /// When the distance ridden reached `dm` decimetres, seconds, between
    /// the two seconds around it (none before the first, as
    /// [`Samples::best_lap_s`] counts).
    fn time_at(&self, dm: f64) -> Option<f64> {
        let k = self.distance_dm.partition_point(|d| f64::from(*d) < dm);
        let after = f64::from(*self.distance_dm.get(k)?);
        let before = k
            .checked_sub(1)
            .map_or(0.0, |b| f64::from(self.distance_dm[b]));
        let share = if after > before {
            (dm - before) / (after - before)
        } else {
            1.0
        };
        Some(k as f64 - 1.0 + share)
    }

    /// Whether the trainer followed the grade as much as a time asks from
    /// the second before `from` to the one after `to` (when the ride says).
    fn followed(&self, from: f64, to: f64) -> bool {
        let last = self.grade_pct.len().saturating_sub(1);
        let from = (from.floor().max(0.0) as usize).min(last);
        let to = (to.ceil().max(0.0) as usize).min(last);
        self.grade_pct.is_empty()
            || self.grade_pct[from..=to]
                .iter()
                .all(|pct| *pct >= MIN_GRADE_PCT)
    }

    /// Decimetres ridden `t` seconds into the ride, between the seconds
    /// around it: none a second before the first, as many as the last
    /// after it.
    fn distance_at(&self, t: f64) -> f64 {
        let last = self.distance_dm.len().saturating_sub(1);
        let at = |k: f64| {
            if k < 0.0 {
                0.0
            } else {
                self.distance_dm
                    .get((k as usize).min(last))
                    .map_or(0.0, |dm| f64::from(*dm))
            }
        };
        let k = t.floor();
        at(k) + (at(k + 1.0) - at(k)) * (t - k)
    }

    /// The fastest whole lap that counts, of a ride that began `from_m`
    /// metres along the route: its line, decimetres into the ride, and
    /// when it was passed and passed again, seconds.
    fn best_lap(&self, length_m: u32, from_m: u32) -> Option<(f64, f64, f64)> {
        if length_m < MIN_LAP_M || from_m >= length_m {
            return None;
        }
        let lap_dm = f64::from(length_m) * 10.0;
        let ridden = f64::from(*self.distance_dm.last()?);
        // What the ride rode before it first came to the line: nothing
        // when it began on it.
        let first = if from_m == 0 {
            0.0
        } else {
            f64::from(length_m - from_m) * 10.0
        };
        // When the distance reached each line, seconds: the ride's start
        // on the line itself.
        let mut lines = Vec::new();
        let mut lap = 0.0;
        while first + lap * lap_dm <= ridden {
            let line = first + lap * lap_dm;
            lines.push(if line == 0.0 {
                0.0
            } else {
                self.time_at(line)?
            });
            lap += 1.0;
        }
        // The seconds a lap took in, from the one before its start to the
        // one after its end, followed the grade as much as they must.
        lines
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| self.followed(pair[0], pair[1]))
            .min_by(|(_, a), (_, b)| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
            .map(|(lap, pair)| (first + lap as f64 * lap_dm, pair[0], pair[1]))
    }

    /// Whether the ride is long enough to keep.
    pub fn worth_keeping(&self) -> bool {
        self.len() >= MIN_SECONDS
            && self
                .distance_dm
                .last()
                .is_some_and(|dm| *dm as f32 / 10.0 >= MIN_METRES)
    }
}

/// Whether `trace` (decimetres from a lap's line at each second, as
/// [`Samples::best_lap_trace`] writes it) is how a lap of `length_m` in
/// `time_s` seconds can have gone: a second at most more or less, never
/// going back, from about its line to a lap and at most a second's ride
/// more.
pub fn lap_trace_fits(trace: &[u32], time_s: u32, length_m: u32) -> bool {
    /// A second's ride, decimetres: faster than anyone rides.
    const SECOND_DM: u32 = 1000;
    let lap_dm = length_m.saturating_mul(10);
    let (Some(first), Some(last)) = (trace.first(), trace.last()) else {
        return false;
    };
    let seconds = trace.len() as i64 - 1;
    (seconds - i64::from(time_s)).abs() <= 1
        && *first <= SECOND_DM
        && (lap_dm..=lap_dm.saturating_add(SECOND_DM)).contains(last)
        && trace
            .windows(2)
            .all(|pair| pair[0] <= pair[1] && pair[1] - pair[0] <= SECOND_DM)
}

/// A ride as a game sends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewActivity {
    /// The game's own name for this ride: 32 hexadecimal digits, drawn once.
    pub id: String,
    /// When it started: Unix time, seconds.
    pub started_at: i64,
    /// How far east of UTC the rider's clock was then, seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset_s: Option<i32>,
    /// What the rider's game calls it, in the rider's language.
    pub title: String,
    /// The name of the route; none on the velodrome.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// The code of the country the route is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(default)]
    pub source: Source,
    /// The route's length, whole metres: with its name, which route it is
    /// ([`crate::ride::route_room`]), and how long a lap of it is. None on
    /// the velodrome (whose laps are on the board of
    /// [`crate::ride::track_room`]), and from games before 0.49.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_length_m: Option<u32>,
    /// Where along the route the ride began, whole metres from its line,
    /// when not on it (one begun beside another rider, once on its own):
    /// its laps and its climbs are timed from the line all the same
    /// ([`Samples::best_lap_s_from`]). None, on the line. On the
    /// velodrome, how far past its finish line ([`TRACK_FROM_M`] when a
    /// game says none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route_from_m: Option<u32>,
    pub samples: Samples,
    /// The same samples sealed in the rider's vault (base64url of
    /// [`Samples::canonical`], zlib, sealed): what the server keeps once it
    /// has read them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealed: Option<String>,
    /// What the game saw on the ride that its samples do not say: as the
    /// game says, once each ([`Souvenir`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub souvenirs: Vec<Souvenir>,
    /// The climbs of its route, as the game finds them in the route's
    /// file, as its length is: where each is timed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub climbs: Vec<Climb>,
    /// The session the ride followed, as it was ridden
    /// (`rustine_workout::WorkoutRun`): the server judges it again on the
    /// samples ([`SessionResult`]); one before 0.76 lets it go.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workout: Option<rustine_workout::WorkoutRun>,
    /// Ridden with friends who stayed together (`crate::meetups`): each
    /// game drew its rider towards the others, whatever their legs, so
    /// the ride makes no time on a board.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub together: bool,
}

/// A climb of a route: from its foot to its top, metres along the road
/// from its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Climb {
    pub from_m: u32,
    pub to_m: u32,
}

/// As many climbs as a ride's route says it has, at most.
pub const MAX_CLIMBS: usize = 24;
/// The shortest climb timed, metres.
pub const MIN_CLIMB_M: u32 = 1000;

impl Climb {
    /// One a route `length_m` long can have.
    pub fn fits(&self, length_m: u32) -> bool {
        self.to_m <= length_m && self.to_m >= self.from_m.saturating_add(MIN_CLIMB_M)
    }
}

/// Something a ride saw that its samples do not say, and a server cannot
/// know but from the game that rode it: what riders achieve counts it as
/// a souvenir, as said, never on a board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Souvenir {
    /// A rainbow in the sky.
    Rainbow,
    /// A shooting star.
    ShootingStar,
    /// Lightning that struck.
    Storm,
    /// Snow falling.
    Snowfall,
    /// Ten minutes of riding in the dark of the night.
    Night,
    /// What a newer game saw.
    #[serde(other)]
    Unknown,
}

impl Souvenir {
    pub const ALL: [Self; 5] = [
        Self::Rainbow,
        Self::ShootingStar,
        Self::Storm,
        Self::Snowfall,
        Self::Night,
    ];

    /// As it goes in a journal and a database.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rainbow => "rainbow",
            Self::ShootingStar => "shooting_star",
            Self::Storm => "storm",
            Self::Snowfall => "snowfall",
            Self::Night => "night",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_text(text: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|s| s.as_str() == text)
            .unwrap_or(Self::Unknown)
    }
}

/// A ride as a list shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivitySummary {
    /// The server's number for it.
    pub id: i64,
    pub started_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset_s: Option<i32>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(default)]
    pub source: Source,
    pub elapsed_s: u32,
    pub moving_s: u32,
    pub distance_m: f32,
    pub climb_m: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_power_w: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_power_w: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_heart_bpm: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_heart_bpm: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_cadence_rpm: Option<u8>,
    #[serde(default)]
    pub energy_kj: u32,
    /// Whether it says where on Earth it went.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_position: bool,
    /// Where it stands at Strava, once it was sent there or was to be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strava: Option<Export>,
    /// How many bravos the rider's followers gave it
    /// ([`crate::social`]).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bravos: u32,
    /// Its samples are kept sealed in the rider's vault.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sealed: bool,
    /// The session it followed, as the server judged it. None from
    /// servers before 0.76.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionResult>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// A session a ride followed (`rustine_workout`), as the server judged
/// it again on the ride's samples: never as its game said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionResult {
    /// Its key in the catalogue: none for one the catalogue does not hold
    /// as it was sent (the rider's own).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// The FTP it was ridden at, watts.
    pub ftp_w: u16,
    /// Out of 100, and its parts, thousandths (`rustine_workout::run::Score`).
    pub score: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_pm: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence_pm: Option<u16>,
    pub completion_pm: u16,
    /// Of its seconds ridden, those the trainer held the power of (ERG).
    #[serde(default)]
    pub erg_pm: u16,
}

impl SessionResult {
    /// The session `run` judged on a ride's `samples`, with all its
    /// figures; none for a run that is not one to judge
    /// (`WorkoutRun::check`). One the catalogue does not hold as sent
    /// (`rustine_workout::catalogue::verified`) is judged as the rider's
    /// own: without its key.
    pub fn judge(
        run: &rustine_workout::WorkoutRun,
        samples: &Samples,
    ) -> Option<(Self, rustine_workout::run::Score)> {
        run.check().ok()?;
        let known = rustine_workout::catalogue::verified(&run.key, run.version, &run.workout);
        let score = run.replay(&samples.power_w, &samples.cadence_rpm).score();
        Some((
            Self {
                key: if known {
                    run.key.clone()
                } else {
                    String::new()
                },
                ftp_w: run.ftp_w,
                score: score.score,
                power_pm: score.power_pm,
                cadence_pm: score.cadence_pm,
                completion_pm: score.completion_pm,
                erg_pm: score.erg_pm,
            },
            score,
        ))
    }
}

/// A ride with its samples.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityDetail {
    #[serde(flatten)]
    pub summary: ActivitySummary,
    /// Empty where they are sealed.
    pub samples: Samples,
    /// The game's own name for it, which its seal names
    /// ([`ride_context`]). None from servers before 0.58.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// Its samples sealed in the rider's vault (base64url), for a game
    /// that asked for them so (`?sealed=1`). (`summary.sealed` says
    /// whether they are.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seal: Option<String>,
}

/// The ride as a FIT file, with or without where it went.
pub fn fit(detail: &ActivityDetail, position: bool) -> Vec<u8> {
    fit_by(detail, position, fit::Maker::Rustine)
}

/// The ride as a FIT file for Garmin Connect, which counts it in its
/// rider's training load only from a maker it knows: the file says it is
/// an Edge 830's ([`fit::Maker::GarminEdge830`]).
pub fn garmin_fit(detail: &ActivityDetail, position: bool) -> Vec<u8> {
    fit_by(detail, position, fit::Maker::GarminEdge830)
}

fn fit_by(detail: &ActivityDetail, position: bool, maker: fit::Maker) -> Vec<u8> {
    let s = &detail.samples;
    let position = position && s.has_position();
    let records: Vec<fit::Record> = (0..s.len())
        .map(|k| fit::Record {
            elapsed_s: k as u32,
            distance_m: f64::from(s.distance_dm[k]) / 10.0,
            speed_mps: f32::from(s.speed_cms[k]) / 100.0,
            power_w: s.power_w[k],
            cadence_rpm: s.cadence_rpm[k],
            heart_bpm: s.heart_bpm.get(k).copied().filter(|bpm| *bpm > 0),
            altitude_m: s.altitude_dm.get(k).map(|dm| *dm as f32 / 10.0),
            position: position
                .then(|| (f64::from(s.lat_e7[k]) / 1e7, f64::from(s.lon_e7[k]) / 1e7)),
        })
        .collect();
    fit::encode(&fit::Activity {
        maker,
        started_at: detail.summary.started_at,
        utc_offset_s: detail.summary.utc_offset_s.unwrap_or(0),
        // Two rides never start at the same second on the same account.
        serial: (detail.summary.started_at as u32) ^ (detail.summary.id as u32).rotate_left(16),
        // What the ride is called: Garmin Connect's title for it.
        name: Some(detail.summary.title.as_str()),
        records: &records,
    })
}

/// Whether a ride's own identifier is one: 32 hexadecimal digits.
pub fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two minutes at 9 m/s and 200 W, climbing a decimetre a second for
    /// the first minute.
    pub(crate) fn ride() -> Samples {
        let seconds = 120u32;
        Samples {
            distance_dm: (1..=seconds).map(|k| k * 90).collect(),
            speed_cms: vec![900; seconds as usize],
            power_w: (0..seconds)
                .map(|k| if k < 60 { 180 } else { 220 })
                .collect(),
            cadence_rpm: (0..seconds).map(|k| if k < 100 { 90 } else { 0 }).collect(),
            heart_bpm: (0..seconds).map(|k| if k == 0 { 0 } else { 140 }).collect(),
            altitude_dm: (0..seconds as i32).map(|k| 1000 + k.min(60)).collect(),
            lat_e7: (0..seconds as i32).map(|k| 485_000_000 + k * 800).collect(),
            lon_e7: vec![22_500_000; seconds as usize],
            grade_pct: Vec::new(),
        }
    }

    #[test]
    fn a_ride_adds_up() {
        let samples = ride();
        assert_eq!(samples.check(), Ok(()));
        assert!(samples.worth_keeping() && samples.has_position());
        let totals = samples.totals();
        assert_eq!((totals.elapsed_s, totals.moving_s), (120, 120));
        assert_eq!(totals.distance_m, 1080.0);
        assert_eq!(totals.climb_m, 6.0);
        assert_eq!(
            (totals.avg_power_w, totals.max_power_w),
            (Some(200), Some(220))
        );
        // The strap missed the first second; the legs stopped for the last twenty.
        assert_eq!(
            (totals.avg_heart_bpm, totals.max_heart_bpm),
            (Some(140), Some(140))
        );
        assert_eq!(totals.avg_cadence_rpm, Some(90));
        assert_eq!(totals.energy_kj, 24);
        // A hundred seconds at 90 turns a minute.
        assert_eq!(totals.pedal_turns, 150);
        // The velodrome, without a strap: what is not measured is not zero.
        let bare = Samples {
            heart_bpm: Vec::new(),
            altitude_dm: Vec::new(),
            lat_e7: Vec::new(),
            lon_e7: Vec::new(),
            ..ride()
        };
        assert_eq!(bare.check(), Ok(()));
        let totals = bare.totals();
        assert_eq!((totals.avg_heart_bpm, totals.climb_m), (None, 0.0));
        assert!(!bare.has_position());
    }

    #[test]
    fn the_best_lap_is_found_between_seconds() {
        // 10 m/s for 1000 s: a lap of 2 km every 200 s, the first from a
        // standing start.
        let mut steady = ride();
        steady.distance_dm = (0..1000u32).map(|k| k * 100).collect();
        assert_eq!(steady.best_lap_s(2000), Some(200));
        // A faster third lap: from 4 km to 6 km at 20 m/s.
        let mut faster = Vec::new();
        let mut at = 0u32;
        for _ in 0..1000 {
            faster.push(at);
            at += if (40_000..60_000).contains(&at) {
                200
            } else {
                100
            };
        }
        steady.distance_dm = faster;
        assert_eq!(steady.best_lap_s(2000), Some(100));
        // With the trainer following half the grade all along, it counts;
        // a few seconds of less in the fast lap, and only the others do.
        steady.grade_pct = vec![MIN_GRADE_PCT; 1000];
        assert_eq!(steady.best_lap_s(2000), Some(100));
        steady.grade_pct[420..430].fill(30);
        assert_eq!(steady.best_lap_s(2000), Some(200));
        steady.grade_pct.fill(0);
        assert_eq!(steady.best_lap_s(2000), None, "the grade never followed");
        steady.grade_pct.clear();
        // A line passed between two seconds counts the share of a second.
        steady.distance_dm = vec![0, 70, 140, 210, 280, 350];
        assert_eq!(steady.best_lap_s(1000), None, "not a whole lap");
        steady.distance_dm = (0..40u32).map(|k| k * 70).collect();
        // 200 m at 7 m/s: 28.6 s; 250 m, 35.71 s.
        assert_eq!(steady.best_lap_s(200), Some(29));
        assert_eq!(steady.best_lap_ds_from(200, 0), Some(286));
        assert_eq!(steady.best_lap_cs_from(250, 0), Some(3571));
        // Too short a route has no laps.
        assert_eq!(steady.best_lap_s(MIN_LAP_M - 1), None);
        assert_eq!(Samples::default().best_lap_s(2000), None);
    }

    #[test]
    fn a_ride_that_began_along_the_route_is_timed_from_the_line() {
        // 10 m/s for 600 s, begun 1500 m along a loop of 2 km: 500 m to
        // the line, then two whole laps and the start of a third.
        let mut ride = ride();
        ride.distance_dm = (0..600u32).map(|k| k * 100).collect();
        // Taken for a ride from the line, its first 2 km would be a lap.
        assert_eq!(ride.best_lap_s(2000), Some(200));
        assert_eq!(ride.best_lap_s_from(2000, 0), Some(200));
        assert_eq!(ride.best_lap_s_from(2000, 1500), Some(200));
        // Faster before the line only: no lap is the faster for it.
        let mut at = 0u32;
        ride.distance_dm = (0..600)
            .map(|_| {
                let here = at;
                at += if at < 5000 { 200 } else { 100 };
                here
            })
            .collect();
        assert_eq!(ride.best_lap_s(2000), Some(175));
        assert_eq!(ride.best_lap_s_from(2000, 1500), Some(200));
        // Its trace starts on the line: 500 m into the ride.
        let trace = ride.best_lap_trace_from(2000, 1500).unwrap();
        assert!(lap_trace_fits(&trace, 200, 2000), "{trace:?}");
        assert!(trace[0] < 100 && *trace.last().unwrap() >= 20_000);
        // Not yet round to the line and round again: no lap.
        ride.distance_dm.truncate(120);
        assert_eq!(ride.best_lap_s_from(2000, 1500), None);
        // A place that is not on the route is none.
        assert_eq!(ride.best_lap_s_from(2000, 2000), None);

        // A climb from 1000 m to 2500 m of a loop of 5 km: begun above
        // its foot, it is timed the next time round; begun below, at once.
        let mut ride = self::ride();
        ride.distance_dm = (0..900u32).map(|k| k * 100).collect();
        let climb = Climb {
            from_m: 1000,
            to_m: 2500,
        };
        assert_eq!(ride.best_climb_s_from(5000, 2000, climb), Some(150));
        assert_eq!(ride.best_climb_s_from(5000, 500, climb), Some(150));
        // 3 km ridden: from 2000 m, to the line and its foot, no higher.
        ride.distance_dm.truncate(300);
        assert_eq!(ride.best_climb_s_from(5000, 2000, climb), None);
        assert_eq!(ride.best_climb_s_from(5000, 500, climb), Some(150));
    }

    #[test]
    fn the_best_lap_is_traced_as_it_went() {
        // 10 m/s, then 20 m/s from 4 km to 6 km: the third lap of 2 km.
        let mut ride = ride();
        let mut at = 0u32;
        ride.distance_dm = (0..1000)
            .map(|_| {
                let here = at;
                at += if (40_000..60_000).contains(&at) {
                    200
                } else {
                    100
                };
                here
            })
            .collect();
        let trace = ride.best_lap_trace(2000).unwrap();
        // From its line at 4 km, 20 m a second, to 2 km on.
        assert_eq!(trace.len(), 101);
        assert_eq!(trace[0], 0);
        assert_eq!(trace[1], 200);
        assert_eq!(trace[100], 20_000);
        assert!(lap_trace_fits(&trace, 100, 2000));
        // A line passed between two seconds: the trace starts there.
        ride.distance_dm = (0..40u32).map(|k| k * 70).collect();
        let trace = ride.best_lap_trace(200).unwrap();
        assert_eq!(trace[0], 0);
        assert_eq!(trace[1], 70);
        assert!(*trace.last().unwrap() >= 2000);
        assert!(lap_trace_fits(&trace, 29, 200));
        assert_eq!(Samples::default().best_lap_trace(2000), None);
    }

    #[test]
    fn the_best_climb_is_timed_lap_after_lap() {
        // Laps of 3 km at 10 m/s, but from 1 km to 2.5 km of each: 5 m/s,
        // or 7.5 m/s on the second lap (`faster`).
        let riding = |faster: bool| {
            let mut at = 0u32;
            (0..1500)
                .map(|_| {
                    let here = at;
                    let climbing = (10_000..25_000).contains(&(here % 30_000));
                    at += match (climbing, faster && here / 30_000 == 1) {
                        (false, _) => 100,
                        (true, false) => 50,
                        (true, true) => 75,
                    };
                    here
                })
                .collect::<Vec<u32>>()
        };
        let mut ride = ride();
        ride.distance_dm = riding(false);
        let climb = Climb {
            from_m: 1000,
            to_m: 2500,
        };
        assert_eq!(ride.best_climb_s(3000, climb), Some(300));
        ride.distance_dm = riding(true);
        assert_eq!(ride.best_climb_s(3000, climb), Some(200));
        // Not on the trainer following the grade: not timed.
        ride.grade_pct = vec![0; 1500];
        assert_eq!(ride.best_climb_s(3000, climb), None);
        ride.grade_pct.clear();
        // A climb the route cannot have, or too short, is none.
        assert_eq!(ride.best_climb_s(2000, climb), None);
        let short = Climb {
            from_m: 1000,
            to_m: 1500,
        };
        assert_eq!(ride.best_climb_s(3000, short), None);
        // Never up it whole.
        ride.distance_dm.truncate(150);
        assert_eq!(ride.best_climb_s(3000, climb), None);
    }

    #[test]
    fn a_trace_that_is_not_the_lap_does_not_fit() {
        let lap: Vec<u32> = (0..=100).map(|k| k * 200).collect();
        assert!(lap_trace_fits(&lap, 100, 2000));
        assert!(lap_trace_fits(&lap, 99, 2000));
        assert!(!lap_trace_fits(&lap, 90, 2000), "another time");
        assert!(!lap_trace_fits(&lap, 100, 3000), "another route");
        assert!(!lap_trace_fits(&[], 0, 2000));
        let mut back = lap.clone();
        back[50] = 0;
        assert!(!lap_trace_fits(&back, 100, 2000), "going back");
        let mut leap = lap.clone();
        leap[1..].iter_mut().for_each(|dm| *dm += 5000);
        assert!(!lap_trace_fits(&leap, 100, 2000), "a leap");
    }

    #[test]
    fn what_is_not_a_ride_is_refused() {
        assert!(Samples::default().check().is_err());
        let mut short = ride();
        short.power_w.pop();
        assert!(short.check().is_err());
        let mut half = ride();
        half.lon_e7.clear();
        assert!(half.check().is_err());
        let mut back = ride();
        back.distance_dm[50] = 0;
        assert!(back.check().is_err());
        let mut rocket = ride();
        rocket.speed_cms[3] = 9000;
        assert!(rocket.check().is_err());
        let mut long = ride();
        long.distance_dm = vec![0; MAX_SAMPLES + 1];
        assert!(long.check().is_err());
        // Thirty seconds, or a hundred metres, is not a ride to keep.
        let mut brief = ride();
        brief.distance_dm.truncate(30);
        assert!(!brief.worth_keeping());
        let mut slow = ride();
        slow.distance_dm = (1..=120).collect();
        assert!(!slow.worth_keeping());
        assert!(valid_id("0123456789abcdef0123456789ABCDEF"));
        assert!(!valid_id("0123456789abcdef") && !valid_id(&"g".repeat(32)));
    }

    #[test]
    fn rides_on_the_wire() {
        let new = NewActivity {
            together: false,
            workout: None,
            souvenirs: Vec::new(),
            climbs: Vec::new(),
            sealed: None,
            id: "00112233445566778899aabbccddeeff".to_string(),
            started_at: 1_794_400_000,
            utc_offset_s: Some(3600),
            title: "Sortie".to_string(),
            route: None,
            country: None,
            source: Source::Trainer,
            route_length_m: None,
            route_from_m: None,
            samples: Samples {
                heart_bpm: Vec::new(),
                ..ride()
            },
        };
        let json = serde_json::to_string(&new).unwrap();
        // Columns nobody filled, and what has no value, are not sent.
        assert!(!json.contains("heart_bpm") && !json.contains("route"));
        assert!(json.contains(r#""source":"trainer""#));
        assert_eq!(serde_json::from_str::<NewActivity>(&json).unwrap(), new);
        // A source a newer game knows reads as unknown, and a detail is a
        // summary with its samples beside it.
        let summary: ActivitySummary = serde_json::from_str(
            r#"{"id":7,"started_at":1,"title":"x","source":"rollers","elapsed_s":2,"moving_s":2,
                "distance_m":10.0,"climb_m":0.0}"#,
        )
        .unwrap();
        assert_eq!(summary.source, Source::Unknown);
        assert!(!summary.has_position);
        let detail = ActivityDetail {
            summary,
            samples: ride(),
            client_id: None,
            seal: None,
        };
        let json = serde_json::to_string(&detail).unwrap();
        assert!(json.contains(r#""id":7"#) && json.contains(r#""samples":{"#));
        assert_eq!(
            serde_json::from_str::<ActivityDetail>(&json).unwrap(),
            detail
        );
    }

    #[test]
    fn a_ride_becomes_a_file_with_or_without_where_it_went() {
        let detail = ActivityDetail {
            summary: ActivitySummary {
                id: 7,
                started_at: 1_794_400_000,
                utc_offset_s: Some(3600),
                title: "Sortie".to_string(),
                route: None,
                country: None,
                source: Source::Trainer,
                elapsed_s: 120,
                moving_s: 120,
                distance_m: 1080.0,
                climb_m: 6.0,
                avg_power_w: Some(200),
                max_power_w: Some(220),
                avg_heart_bpm: Some(140),
                max_heart_bpm: Some(140),
                avg_cadence_rpm: Some(90),
                energy_kj: 24,
                has_position: true,
                strava: None,
                bravos: 0,
                sealed: false,
                session: None,
            },
            samples: ride(),
            client_id: None,
            seal: None,
        };
        let (with, without) = (fit(&detail, true), fit(&detail, false));
        assert_eq!(&with[8..12], b".FIT");
        assert_eq!(rustine_proto::fit::crc(&with), 0);
        // Eight bytes of position a second, and their definition.
        assert_eq!(with.len() - without.len(), 120 * 8 + 6);
        assert_eq!(fit(&detail, true), with);
        // For Garmin Connect, the same size: only who made it differs.
        let garmin = garmin_fit(&detail, true);
        assert_eq!(garmin.len(), with.len());
        assert_ne!(garmin, with);
        assert_eq!(rustine_proto::fit::crc(&garmin), 0);
    }
}
