//! The virtual riders of a room where somebody rides
//! (`rustine_net::ride::Rider::virtual_rider`): riders the server makes
//! up, each riding again an outing of the room, second by second, once,
//! under a name and a country it makes up, in colours it draws: nothing
//! of whose outing it was goes with it, which keeps it anonymous (the
//! owner's word of 2026-11-30: no member's choice to keep theirs out).
//! They are played back, not simulated: each is where its outing was as
//! many seconds in.
//!
//! An outing is, best, a whole ride of the room the server keeps as it
//! came (never a sealed one: it cannot read those), from where it began
//! along the route to where it ended; where a room has too few of those,
//! the laps of its board (`lap_traces`, the laps ghosts are made of): on
//! a route a lap, the road whole, on the track a chain of laps, each the
//! next whose first second goes as the last one's did. Once its outing is
//! over a virtual rider leaves, as a rider whose ride ends, and another
//! comes a little later in its place, from the start of its own outing
//! (the owner's wish of 2026-12-02: none rides the same lap again and
//! again).
//!
//! A room's riders set off from around the first who asks for them, each
//! already on its way: a little ahead and behind on a route, round the
//! lap on the track; they come and go for as long as somebody who asks
//! rides there, and are gone with the last (`presence.rs`). How many
//! depends on the route's length ([`how_many`]).

use std::sync::Arc;
use std::time::Instant;

use rustine_net::activity::TRACK_LAP_M;
use rustine_net::appearance::{Appearance, Pattern, Rgb};
use rustine_net::ride::{Position, Rider, RiderState, TRACK_FINISH_M};

/// As many laps of a room as are looked at, the latest first.
pub const LAPS_LOOKED_AT: i64 = 60;
/// As many whole rides of a room as are looked at, the latest first.
pub const RIDES_LOOKED_AT: i64 = 24;
/// A ride shorter than this, seconds, is not ridden again whole.
pub const SHORTEST_RIDE_S: u32 = 300;
/// With fewer whole rides than this, the board's laps are ridden too.
const ENOUGH_RIDES: usize = 3;
/// How many ride the track.
const TRACK_RIDERS: usize = 4;
/// On a route: one every so many metres of it, within these bounds.
const EVERY_M: f64 = 2_500.0;
const ROAD_RIDERS: (usize, usize) = (3, 12);
/// An outing slower than this on average, km/h, is let go: it stood
/// still too long.
const SLOWEST_KMH: f64 = 12.0;
/// A lap of fewer seconds than this is none.
const SHORTEST_S: usize = 10;
/// How far around the first rider the others set off on a route: a
/// share of its length, within these bounds, metres.
const AROUND_SHARE: f64 = 0.2;
const AROUND_M: (f64, f64) = (300.0, 3_000.0);
/// Their legs turn at about this, riding.
const CADENCE_RPM: (f32, f32) = (80.0, 96.0);
/// The seconds standing still before a ride sets off that are kept: a
/// standing start, not a wait.
const STANDING_START_S: usize = 3;
/// On the track, an outing of laps rides so many of them.
const CHAIN_LAPS: (usize, usize) = (15, 40);
/// The next lap of a chain sets off within this of the speed the last
/// one ended at, m/s (else the nearest).
const JOIN_MPS: f64 = 1.0;
/// Those that set off first are this far into their outing: a share of
/// its seconds, on the track and wherever a route's rider cannot be put.
const PARTWAY: (f64, f64) = (0.15, 0.6);
/// On a route, a rider set off first is where its outing passes within
/// this share of its seconds (not at its end).
const PASSES_WITHIN: f64 = 0.8;
/// One gone, the next comes after so many seconds.
const PAUSE_S: (f64, f64) = (5.0, 60.0);

/// A lap to ride again: decimetres from its line at each second.
pub type Lap = Arc<Vec<u32>>;

/// What a virtual rider rides again, once.
#[derive(Debug, Clone, PartialEq)]
pub struct Outing {
    /// Decimetres from where it set off at each second, the first 0.
    trace: Vec<u32>,
    /// Where along a route it set off, metres from its line (on the
    /// track, nothing: it sets off anywhere round the lap).
    from_m: f64,
}

impl Outing {
    /// Seconds it takes.
    fn span_s(&self) -> f64 {
        (self.trace.len() - 1) as f64
    }

    /// Decimetres along it, and its speed (m/s), `t` seconds in.
    fn at(&self, t: f64) -> (f64, f64) {
        let t = t.clamp(0.0, self.span_s());
        let k = (t.floor() as usize).min(self.trace.len() - 2);
        let (a, b) = (f64::from(self.trace[k]), f64::from(self.trace[k + 1]));
        let share = (t - k as f64).clamp(0.0, 1.0);
        (a + (b - a) * share, (b - a) / 10.0)
    }

    /// When it first passes `place` metres along a route `lap_m` long
    /// (its laps add up), seconds in; none where it never does.
    fn passes(&self, place: f64, lap_m: f64) -> Option<f64> {
        let dm = (place - self.from_m).rem_euclid(lap_m) * 10.0;
        let k = self.trace.partition_point(|v| f64::from(*v) < dm);
        if k == 0 {
            return Some(0.0);
        }
        let (a, b) = (f64::from(self.trace[k - 1]), f64::from(*self.trace.get(k)?));
        Some((k - 1) as f64 + ((dm - a) / (b - a).max(1.0)).clamp(0.0, 1.0))
    }
}

/// The laps of a room fit to ride again: long enough, never going back,
/// not too slow.
pub fn usable(traces: Vec<Vec<u32>>) -> Vec<Lap> {
    traces
        .into_iter()
        .filter(|trace| trace.len() > SHORTEST_S && fit(trace))
        .map(Arc::new)
        .collect()
}

/// A ride kept as it came, to ride again whole: its decimetres at each
/// second, `from_m` along its route where it began (none, on its line).
/// Without the seconds it stood still at its end, and but a few of those
/// before it set off; none for a ride too short, too slow, or that goes
/// back.
pub fn ride(from_m: Option<u32>, distance_dm: &[u32]) -> Option<Outing> {
    let mut end = distance_dm.len();
    while end >= 2 && distance_dm[end - 1] == distance_dm[end - 2] {
        end -= 1;
    }
    let moving = distance_dm.windows(2).position(|w| w[1] != w[0])?;
    let start = moving.saturating_sub(STANDING_START_S);
    let seconds = distance_dm.get(start..end)?;
    let first = *seconds.first()?;
    let trace = seconds
        .iter()
        .map(|dm| dm.checked_sub(first))
        .collect::<Option<Vec<u32>>>()?;
    (trace.len() > SHORTEST_RIDE_S as usize && fit(&trace)).then(|| Outing {
        trace,
        from_m: f64::from(from_m.unwrap_or(0)) + f64::from(first) / 10.0,
    })
}

fn fit(trace: &[u32]) -> bool {
    if trace.len() < 2 || !trace.windows(2).all(|w| w[0] <= w[1]) {
        return false;
    }
    let metres = f64::from(trace[trace.len() - 1] - trace[0]) / 10.0;
    let seconds = (trace.len() - 1) as f64;
    metres / seconds * 3.6 >= SLOWEST_KMH
}

/// What a room's virtual riders are made of.
#[derive(Debug, Clone, Default)]
pub struct Outings {
    /// Whole rides kept as they came ([`ride`]).
    pub rides: Vec<Arc<Outing>>,
    /// The laps of its board ([`usable`]).
    pub laps: Vec<Lap>,
}

/// How many ride a room `length_m` long (`track`: the velodrome's).
pub fn how_many(length_m: f64, track: bool) -> usize {
    if track {
        return TRACK_RIDERS;
    }
    ((length_m / EVERY_M).round() as usize).clamp(ROAD_RIDERS.0, ROAD_RIDERS.1)
}

/// The speed a lap sets off at, and ends at (its last whole second
/// before the line), m/s.
fn first_mps(lap: &[u32]) -> f64 {
    f64::from(lap[1] - lap[0]) / 10.0
}

fn last_mps(lap: &[u32]) -> f64 {
    let n = lap.len();
    f64::from(lap[n - 2] - lap[n - 3]) / 10.0
}

/// Laps `lap_dm` long laid end to end on one clock, each from the moment
/// it crosses its line to the moment it crosses it again, read at whole
/// seconds: decimetres from the first line.
fn chained(laps: &[Lap], lap_dm: f64) -> Vec<u32> {
    let value = |lap: &[u32], t: f64| {
        let t = t.clamp(0.0, (lap.len() - 1) as f64);
        let k = (t.floor() as usize).min(lap.len() - 2);
        let (a, b) = (f64::from(lap[k]), f64::from(lap[k + 1]));
        a + (b - a) * (t - k as f64)
    };
    // When each lap begins on the chain's clock, and how far.
    let mut pieces: Vec<(f64, f64, &Lap)> = Vec::new();
    let (mut clock, mut base) = (0.0, 0.0);
    for lap in laps {
        pieces.push((clock, base, lap));
        let k = lap.partition_point(|v| f64::from(*v) < lap_dm);
        let ends = if k == 0 || k >= lap.len() {
            (lap.len() - 1) as f64
        } else {
            let (a, b) = (f64::from(lap[k - 1]), f64::from(lap[k]));
            (k - 1) as f64 + (lap_dm - a) / (b - a).max(1.0)
        };
        clock += ends;
        base += lap_dm;
    }
    let mut piece = 0;
    (0..=clock.floor() as usize)
        .map(|s| {
            let s = s as f64;
            while piece + 1 < pieces.len() && s >= pieces[piece + 1].0 {
                piece += 1;
            }
            let (from, base, lap) = pieces[piece];
            (base + value(lap, s - from)).round() as u32
        })
        .collect()
}

/// Numbers drawn at random, from a seed (xorshift64*).
#[derive(Debug, Clone)]
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    /// Seeded by the system (by the clock where it has nothing to give).
    pub fn fresh() -> Self {
        let mut bytes = [0u8; 8];
        if getrandom::fill(&mut bytes).is_err() {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() as u64);
            bytes = nanos.to_le_bytes();
        }
        Self::new(u64::from_le_bytes(bytes))
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// One of `0..n`.
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// Between 0 and 1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }
}

/// Where the made-up riders say they are from, and names that go with
/// it: common ones, none of a champion's.
const PEOPLE: &[(&str, &[&str], &[&str])] = &[
    (
        "FR",
        &[
            "Lucie", "Thomas", "Camille", "Julien", "Manon", "Antoine", "Léa", "Nicolas", "Chloé",
            "Maxime", "Inès", "Romain",
        ],
        &[
            "Martin",
            "Bernard",
            "Dubois",
            "Moreau",
            "Laurent",
            "Girard",
            "Roux",
            "Fontaine",
            "Chevalier",
            "Lemoine",
            "Garnier",
            "Perrin",
        ],
    ),
    (
        "BE",
        &[
            "Lotte",
            "Pieter",
            "Elise",
            "Jens",
            "Marie",
            "Arnaud",
            "Fien",
            "Simon",
            "Charlotte",
            "Bert",
        ],
        &[
            "Peeters", "Janssens", "Maes", "Jacobs", "Willems", "Claes", "Goossens", "Wouters",
            "Dumont", "Lambert",
        ],
    ),
    (
        "ES",
        &[
            "Lucía", "Javier", "Marta", "Pablo", "Carmen", "Sergio", "Laura", "Álvaro", "Elena",
            "Diego",
        ],
        &[
            "García",
            "Fernández",
            "López",
            "Martínez",
            "Sánchez",
            "Romero",
            "Navarro",
            "Torres",
            "Ruiz",
            "Moreno",
        ],
    ),
    (
        "IT",
        &[
            "Giulia",
            "Marco",
            "Chiara",
            "Luca",
            "Francesca",
            "Matteo",
            "Sara",
            "Andrea",
            "Elisa",
            "Davide",
        ],
        &[
            "Rossi", "Bianchi", "Colombo", "Ferrari", "Ricci", "Marino", "Greco", "Bruno", "Gallo",
            "Conti",
        ],
    ),
    (
        "DE",
        &[
            "Anna", "Jonas", "Lena", "Felix", "Laura", "Lukas", "Hannah", "Moritz", "Julia",
            "Tobias",
        ],
        &[
            "Müller",
            "Schmidt",
            "Schneider",
            "Fischer",
            "Weber",
            "Becker",
            "Wagner",
            "Hoffmann",
            "Koch",
            "Richter",
        ],
    ),
    (
        "NL",
        &[
            "Sanne", "Daan", "Fleur", "Bram", "Iris", "Ruben", "Lieke", "Thijs", "Femke", "Sem",
        ],
        &[
            "de Jong", "Jansen", "de Vries", "van Dijk", "Bakker", "Visser", "Smit", "Meijer",
            "de Boer", "Mulder",
        ],
    ),
    (
        "GB",
        &[
            "Emily",
            "James",
            "Sophie",
            "Oliver",
            "Charlotte",
            "Harry",
            "Lucy",
            "George",
            "Grace",
            "Jack",
        ],
        &[
            "Smith", "Jones", "Taylor", "Brown", "Wilson", "Evans", "Thomas", "Roberts", "Walker",
            "Wright",
        ],
    ),
    (
        "DK",
        &[
            "Freja", "Rasmus", "Ida", "Mikkel", "Emma", "Kasper", "Sofie", "Anders", "Clara",
            "Troels",
        ],
        &[
            "Nielsen",
            "Jensen",
            "Hansen",
            "Andersen",
            "Christensen",
            "Larsen",
            "Sørensen",
            "Rasmussen",
            "Madsen",
            "Kristensen",
        ],
    ),
    (
        "NO",
        &[
            "Ingrid", "Henrik", "Nora", "Sindre", "Silje", "Eirik", "Maja", "Håkon", "Thea",
            "Sander",
        ],
        &[
            "Hansen", "Johansen", "Olsen", "Larsen", "Berg", "Haugen", "Bakken", "Lie", "Dahl",
            "Moen",
        ],
    ),
    (
        "CH",
        &[
            "Lara", "Nico", "Selina", "Reto", "Alina", "Yannick", "Noemi", "Dario", "Jana", "Urs",
        ],
        &[
            "Meier",
            "Keller",
            "Huber",
            "Brunner",
            "Baumann",
            "Frei",
            "Zimmermann",
            "Gerber",
            "Favre",
            "Rochat",
        ],
    ),
    (
        "PT",
        &[
            "Beatriz", "Tiago", "Inês", "João", "Mariana", "Rui", "Carolina", "Miguel", "Joana",
            "Nuno",
        ],
        &[
            "Silva",
            "Santos",
            "Ferreira",
            "Pereira",
            "Oliveira",
            "Costa",
            "Rodrigues",
            "Martins",
            "Sousa",
            "Gomes",
        ],
    ),
    (
        "CO",
        &[
            "Valentina",
            "Camilo",
            "Daniela",
            "Andrés",
            "Camila",
            "Julián",
            "Paula",
            "Santiago",
            "Natalia",
            "Felipe",
        ],
        &[
            "Rodríguez",
            "Gómez",
            "Herrera",
            "Vargas",
            "Castro",
            "Rojas",
            "Quintero",
            "Osorio",
            "Cárdenas",
            "Muñoz",
        ],
    ),
    (
        "US",
        &[
            "Ashley", "Ryan", "Megan", "Tyler", "Hannah", "Kyle", "Lauren", "Brandon", "Rachel",
            "Austin",
        ],
        &[
            "Johnson", "Miller", "Davis", "Anderson", "Clark", "Lewis", "Hall", "Young", "Allen",
            "King",
        ],
    ),
    (
        "AU",
        &[
            "Chloe", "Lachlan", "Jess", "Mitchell", "Tahlia", "Riley", "Zoe", "Callum", "Mia",
            "Hayden",
        ],
        &[
            "Kelly", "Murphy", "Ryan", "Campbell", "Stewart", "Cooper", "Ward", "Morris", "Bell",
            "Fraser",
        ],
    ),
];

/// A name and the country it goes with.
fn name(dice: &mut Dice) -> (String, &'static str) {
    let (country, firsts, lasts) = dice.pick(PEOPLE);
    let name = format!("{} {}", dice.pick(firsts), dice.pick(lasts));
    (name, country)
}

/// Jerseys, frames and helmets of all sorts.
const COLOURS: [u32; 16] = [
    0xd94f3d, 0x2f6fb5, 0x3a9d6a, 0xf08a24, 0x7a3fa0, 0x1b1b1b, 0xf4f4f4, 0xe6c229, 0x1b998b,
    0xc5283d, 0x0b3954, 0xff6f59, 0x5c946e, 0x8d6a9f, 0x2ec4b6, 0xe71d73,
];
const SKINS: [u32; 6] = [0xffdbac, 0xf1c7a5, 0xe0ac69, 0xc68642, 0x8d5524, 0x6b4423];
const DARK: u32 = 0x1b1b1b;
const WHITE: u32 = 0xf4f4f4;

/// Colours drawn for a made-up rider: a jersey and its second colour,
/// one of the patterns anybody wears (not the climber's dots).
fn dressed(dice: &mut Dice) -> Appearance {
    let jersey = dice.pick(&COLOURS);
    let second = loop {
        let colour = dice.pick(&COLOURS);
        if colour != jersey {
            break colour;
        }
    };
    let worn = [
        Pattern::Plain,
        Pattern::Band,
        Pattern::Hoops,
        Pattern::Stripes,
        Pattern::TwoTone,
    ];
    Appearance {
        frame: Rgb(dice.pick(&COLOURS)),
        jersey: Rgb(jersey),
        jersey2: Rgb(second),
        sleeves: Rgb(dice.pick(&[jersey, second])),
        shorts: Rgb(dice.pick(&[DARK, DARK, second])),
        helmet: Rgb(dice.pick(&[jersey, WHITE, DARK])),
        skin: Rgb(dice.pick(&SKINS)),
        socks: Rgb(dice.pick(&[WHITE, jersey, DARK])),
        pattern: dice.pick(&worn),
        ..Appearance::default()
    }
}

/// A virtual rider: who it says it is, the outing it rides again, and
/// where in it.
#[derive(Debug, Clone)]
pub struct Bot {
    pub rider: Rider,
    outing: Arc<Outing>,
    /// When its outing began on its room's clock, seconds (before it came
    /// for one already on its way when it did).
    from_s: f64,
    /// Where its outing began: on the track, metres past its finish line;
    /// on a route, along it.
    start_m: f64,
    cadence_rpm: f32,
}

impl Bot {
    /// Whether its outing is over `now_s` seconds on its room's clock.
    fn over(&self, now_s: f64) -> bool {
        now_s - self.from_s >= self.outing.span_s()
    }

    /// Where it is `now_s` seconds on its room's clock: on the track from
    /// its origin, its laps adding up from the finish line; on a route
    /// along it, a lap of `lap_m` from its line again.
    fn state(&self, now_s: f64, track: bool, lap_m: f64) -> RiderState {
        let (dm, speed_mps) = self.outing.at(now_s - self.from_s);
        let along = self.start_m + dm / 10.0;
        let distance_m = if track {
            TRACK_FINISH_M + along
        } else {
            along.rem_euclid(lap_m)
        };
        let speed_mps = speed_mps as f32;
        RiderState {
            distance_m,
            lateral_m: 0.0,
            heading: 0.0,
            speed_mps,
            power_w: 0.0,
            cadence_rpm: if speed_mps > 1.0 {
                self.cadence_rpm
            } else {
                0.0
            },
            at_s: Some(now_s),
        }
    }

    /// Where round the track it is, metres past the finish line.
    fn round_m(&self, now_s: f64) -> f64 {
        (self.start_m + self.outing.at(now_s - self.from_s).0 / 10.0)
            .rem_euclid(f64::from(TRACK_LAP_M))
    }
}

/// The virtual riders of a room.
#[derive(Debug)]
pub struct Pack {
    pub bots: Vec<Bot>,
    /// The outings they are made of.
    rides: Vec<Arc<Outing>>,
    laps: Vec<Lap>,
    /// On the velodrome's track.
    track: bool,
    /// A lap of the course, metres.
    lap_m: f64,
    /// Its clock: when it was made.
    born: Instant,
    dice: Dice,
    /// The outings to ride next, the next last: the whole rides first.
    deck: Vec<Arc<Outing>>,
    /// How many ride, once they set off.
    count: usize,
    /// When the next come, on its clock: one for each gone.
    coming: Vec<f64>,
    set_off: bool,
}

impl Pack {
    /// The pack of a room, of its `outings` (none, or a route without a
    /// lap of it, which says how long it is: no pack), on the `track` or
    /// a route, its clock starting `now`, not set off yet.
    pub fn new(outings: Outings, track: bool, now: Instant, dice: Dice) -> Option<Self> {
        let lap_m = if track {
            f64::from(TRACK_LAP_M)
        } else {
            // A lap's trace ends at most a second past its line: the
            // shortest is the nearest.
            outings
                .laps
                .iter()
                .map(|lap| f64::from(lap[lap.len() - 1] - lap[0]) / 10.0)
                .min_by(f64::total_cmp)?
        };
        (lap_m >= 1.0 && !(outings.rides.is_empty() && outings.laps.is_empty())).then_some(Self {
            bots: Vec::new(),
            rides: outings.rides,
            laps: outings.laps,
            track,
            lap_m,
            born: now,
            dice,
            deck: Vec::new(),
            count: 0,
            coming: Vec::new(),
            set_off: false,
        })
    }

    pub fn set_off_yet(&self) -> bool {
        self.set_off
    }

    fn clock_s(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.born).as_secs_f64()
    }

    fn shuffle<T>(&mut self, list: &mut [T]) {
        for k in (1..list.len()).rev() {
            let j = self.dice.below(k + 1);
            list.swap(k, j);
        }
    }

    /// The deck again: the whole rides in an order of their own, each
    /// once before any twice, then, where they are too few, the laps.
    fn deal(&mut self) {
        let mut rides = self.rides.clone();
        self.shuffle(&mut rides);
        let mut laps: Vec<Arc<Outing>> = Vec::new();
        if self.rides.len() < ENOUGH_RIDES {
            if self.track {
                for _ in 0..self.laps.len().clamp(1, 8) {
                    if let Some(chain) = self.chain() {
                        laps.push(Arc::new(chain));
                    }
                }
            } else {
                laps = self
                    .laps
                    .iter()
                    .map(|lap| {
                        Arc::new(Outing {
                            trace: lap.iter().map(|dm| dm - lap[0]).collect(),
                            from_m: 0.0,
                        })
                    })
                    .collect();
            }
            self.shuffle(&mut laps);
        }
        // Drawn from the end: the whole rides first.
        laps.extend(rides.into_iter().rev());
        self.deck = laps;
    }

    /// The next outing to ride.
    fn draw(&mut self) -> Option<Arc<Outing>> {
        if self.deck.is_empty() {
            self.deal();
        }
        self.deck.pop()
    }

    /// Laps of the track one after the other, as many as a chain rides,
    /// each the next whose first second goes as the last one ended.
    fn chain(&mut self) -> Option<Outing> {
        if self.laps.is_empty() {
            return None;
        }
        let n = CHAIN_LAPS.0 + self.dice.below(CHAIN_LAPS.1 - CHAIN_LAPS.0 + 1);
        let mut picked = vec![self.laps[self.dice.below(self.laps.len())].clone()];
        while picked.len() < n {
            let ended = last_mps(&picked[picked.len() - 1]);
            let near: Vec<&Lap> = self
                .laps
                .iter()
                .filter(|lap| (first_mps(lap) - ended).abs() <= JOIN_MPS)
                .collect();
            let next = if near.is_empty() {
                self.laps
                    .iter()
                    .min_by(|a, b| {
                        (first_mps(a) - ended)
                            .abs()
                            .total_cmp(&(first_mps(b) - ended).abs())
                    })?
                    .clone()
            } else {
                near[self.dice.below(near.len())].clone()
            };
            picked.push(next);
        }
        let trace = chained(&picked, f64::from(TRACK_LAP_M) * 10.0);
        (trace.len() > SHORTEST_S).then_some(Outing { trace, from_m: 0.0 })
    }

    /// A made-up rider: a name and a country, colours, a number from
    /// `ids`, on `outing` from `start_m`, which began `from_s` on the
    /// room's clock.
    fn bot(&mut self, outing: Arc<Outing>, from_s: f64, start_m: f64, ids: &mut u64) -> Bot {
        let (name, country) = loop {
            let (name, country) = name(&mut self.dice);
            if self.bots.len() >= 100 || !self.bots.iter().any(|b| b.rider.display_name == name) {
                break (name, country);
            }
        };
        *ids += 1;
        let id = *ids;
        let cadence_rpm = CADENCE_RPM.0 + (CADENCE_RPM.1 - CADENCE_RPM.0) * self.dice.unit() as f32;
        Bot {
            rider: Rider {
                id,
                username: format!("~{id}"),
                display_name: name,
                appearance: dressed(&mut self.dice),
                country: Some(country.to_string()),
                virtual_rider: true,
            },
            outing,
            from_s,
            start_m,
            cadence_rpm,
        }
    }

    /// A share of an outing's seconds within [`PARTWAY`].
    fn partway(&mut self, outing: &Outing) -> f64 {
        outing.span_s() * (PARTWAY.0 + (PARTWAY.1 - PARTWAY.0) * self.dice.unit())
    }

    /// Sets them off around a rider `at_m` along the course (on the
    /// track, its measurement line), each on its way: on a route where
    /// its outing passes, on the track round the lap; each a name and a
    /// country, colours, and a number from `ids`. Who they are, to be
    /// told.
    pub fn set_off(&mut self, at_m: f64, now: Instant, ids: &mut u64) -> Vec<Rider> {
        self.set_off = true;
        let lap_m = self.lap_m;
        let n = how_many(lap_m, self.track);
        self.count = n;
        let mine = if self.track {
            (at_m - TRACK_FINISH_M).rem_euclid(lap_m)
        } else {
            at_m.rem_euclid(lap_m)
        };
        let around = (lap_m * AROUND_SHARE).clamp(AROUND_M.0, AROUND_M.1);
        let now_s = self.clock_s(now);
        for k in 0..n {
            let place = if self.track {
                // Round the lap, never on the rider.
                let share = (k as f64 + 0.5 + (self.dice.unit() - 0.5) * 0.5) / n as f64;
                (mine + lap_m * share).rem_euclid(lap_m)
            } else {
                // Ahead and behind in turn, further each pair.
                let rank = (k / 2 + 1) as f64 / n.div_ceil(2) as f64;
                let far = around * rank * (0.75 + 0.25 * self.dice.unit());
                let at = if k % 2 == 0 || mine < far {
                    mine + far
                } else {
                    mine - far
                };
                at.rem_euclid(lap_m)
            };
            if self.deck.is_empty() {
                self.deal();
            }
            // On a route, the next outing that passes there on its way;
            // else the next, wherever it is then.
            let passing = (!self.track)
                .then(|| {
                    self.deck.iter().rposition(|outing| {
                        outing
                            .passes(place, lap_m)
                            .is_some_and(|t| t < outing.span_s() * PASSES_WITHIN)
                    })
                })
                .flatten();
            let Some(outing) = (match passing {
                Some(k) => Some(self.deck.remove(k)),
                None => self.draw(),
            }) else {
                break;
            };
            let (into, start_m) = match outing.passes(place, lap_m) {
                Some(t) if !self.track && t < outing.span_s() * PASSES_WITHIN => (t, outing.from_m),
                _ => {
                    let t = self.partway(&outing);
                    let start_m = if self.track {
                        (place - outing.at(t).0 / 10.0).rem_euclid(lap_m)
                    } else {
                        outing.from_m
                    };
                    (t, start_m)
                }
            };
            let bot = self.bot(outing, now_s - into, start_m, ids);
            self.bots.push(bot);
        }
        self.bots.iter().map(|bot| bot.rider.clone()).collect()
    }

    /// Those whose outing is over leave, and others come in their place
    /// a little later, from the start of their own: on a route where it
    /// began, on the track round the lap away from the riders there
    /// (`riders_m`, where they say they are) and the others. Who left, and
    /// who came, to be told.
    pub fn turnover(
        &mut self,
        now: Instant,
        ids: &mut u64,
        riders_m: &[f64],
    ) -> (Vec<u64>, Vec<Rider>) {
        if !self.set_off {
            return (Vec::new(), Vec::new());
        }
        let now_s = self.clock_s(now);
        let mut left = Vec::new();
        self.bots.retain(|bot| {
            let over = bot.over(now_s);
            if over {
                left.push(bot.rider.id);
            }
            !over
        });
        for _ in &left {
            let pause = PAUSE_S.0 + (PAUSE_S.1 - PAUSE_S.0) * self.dice.unit();
            self.coming.push(now_s + pause);
        }
        let mut came = Vec::new();
        let due = self.coming.iter().filter(|at| **at <= now_s).count();
        self.coming.retain(|at| *at > now_s);
        for _ in 0..due {
            if self.bots.len() >= self.count {
                break;
            }
            let Some(outing) = self.draw() else {
                break;
            };
            let start_m = if self.track {
                self.away(now_s, riders_m)
            } else {
                outing.from_m
            };
            let bot = self.bot(outing, now_s, start_m, ids);
            came.push(bot.rider.clone());
            self.bots.push(bot);
        }
        (left, came)
    }

    /// A place round the track, metres past its finish line, as far as
    /// can be from the riders there and the virtual ones: the best of a
    /// few drawn.
    fn away(&mut self, now_s: f64, riders_m: &[f64]) -> f64 {
        let lap = f64::from(TRACK_LAP_M);
        let taken: Vec<f64> = riders_m
            .iter()
            .map(|m| (m - TRACK_FINISH_M).rem_euclid(lap))
            .chain(self.bots.iter().map(|bot| bot.round_m(now_s)))
            .collect();
        let gap = |at: f64| {
            taken
                .iter()
                .map(|t| {
                    let d = (at - t).rem_euclid(lap);
                    d.min(lap - d)
                })
                .fold(lap, f64::min)
        };
        (0..8)
            .map(|_| self.dice.unit() * lap)
            .max_by(|a, b| gap(*a).total_cmp(&gap(*b)))
            .unwrap_or(0.0)
    }

    /// Where each is `now`.
    pub fn states(&self, now: Instant) -> Vec<Position> {
        let now_s = self.clock_s(now);
        self.bots
            .iter()
            .map(|bot| Position {
                id: bot.rider.id,
                state: bot.state(now_s, self.track, self.lap_m),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rustine_net::countries::is_country;
    use rustine_net::rules::validate_username;

    use super::*;

    /// A lap of `length_m` at a steady `kmh`, from its line.
    fn steady(length_m: f64, kmh: f64) -> Vec<u32> {
        let mps = kmh / 3.6;
        let seconds = (length_m / mps).ceil() as usize;
        (0..=seconds)
            .map(|s| ((s as f64 * mps).min(length_m) * 10.0).round() as u32)
            .collect()
    }

    /// A ride's decimetres: standing `still` seconds, then `seconds` at
    /// `kmh`, then standing again.
    fn riding(still: usize, seconds: usize, kmh: f64) -> Vec<u32> {
        let dm = kmh / 3.6 * 10.0;
        let mut all = vec![0; still];
        all.extend((0..=seconds).map(|s| (s as f64 * dm).round() as u32));
        let end = *all.last().unwrap();
        all.extend(std::iter::repeat_n(end, 40));
        all
    }

    fn laps_only(laps: Vec<Vec<u32>>) -> Outings {
        Outings {
            rides: Vec::new(),
            laps: usable(laps),
        }
    }

    fn after(born: Instant, s: f64) -> Instant {
        born + Duration::from_secs_f64(s)
    }

    #[test]
    fn only_whole_laps_that_ride_on_are_ridden_again() {
        let laps = usable(vec![
            steady(10_000.0, 30.0),
            // Too short, going back, standing still for most of it.
            vec![0, 10, 20],
            vec![0, 100, 90, 200, 300, 400, 500, 600, 700, 800, 900, 1000],
            {
                let mut lap = steady(2_000.0, 30.0);
                let end = *lap.last().unwrap();
                lap.extend(std::iter::repeat_n(end, 3_600));
                lap
            },
        ]);
        assert_eq!(laps.len(), 1);
    }

    #[test]
    fn a_ride_is_ridden_again_from_its_standing_start_to_its_last_turn_of_the_pedals() {
        // Twenty seconds waiting, ten minutes at 30 km/h, then standing.
        let outing = ride(Some(1_500), &riding(20, 600, 30.0)).unwrap();
        // A standing start of a few seconds; the wait and the end gone.
        assert_eq!(outing.trace.len(), STANDING_START_S + 601);
        assert_eq!(outing.trace[0], 0);
        assert_eq!(outing.trace[STANDING_START_S], 0);
        assert!(outing.trace[STANDING_START_S + 1] > 0);
        assert_eq!(outing.from_m, 1_500.0);
        // None began: on the line.
        assert_eq!(ride(None, &riding(0, 600, 30.0)).unwrap().from_m, 0.0);
        // Too short, too slow, going back, never moving: none.
        assert!(ride(None, &riding(0, 200, 30.0)).is_none());
        assert!(ride(None, &riding(0, 900, 8.0)).is_none());
        let mut back = riding(0, 600, 30.0);
        back[300] = 10;
        assert!(ride(None, &back).is_none());
        assert!(ride(None, &[0; 900]).is_none());
    }

    #[test]
    fn how_many_ride_goes_with_the_length() {
        assert_eq!(how_many(250.0, true), 4);
        assert_eq!(how_many(2_000.0, false), 3);
        assert_eq!(how_many(15_000.0, false), 6);
        assert_eq!(how_many(30_000.0, false), 12);
        assert_eq!(how_many(120_000.0, false), 12);
    }

    #[test]
    fn made_up_names_take_no_member_s_and_say_a_country() {
        for (country, firsts, lasts) in PEOPLE {
            assert!(is_country(country), "{country}");
            assert!(firsts.len() >= 10 && lasts.len() >= 10, "{country}");
        }
        let mut dice = Dice::new(7);
        let born = Instant::now();
        let mut pack = Pack::new(
            laps_only(vec![steady(12_000.0, 32.0)]),
            false,
            born,
            Dice::new(3),
        )
        .unwrap();
        let mut ids = 40;
        let riders = pack.set_off(500.0, born, &mut ids);
        assert_eq!(riders.len(), 5);
        assert_eq!(ids, 45);
        for rider in &riders {
            assert!(rider.virtual_rider);
            // A name no account can have.
            assert!(validate_username(&rider.username).is_err());
            assert!(rider.display_name.contains(' '));
        }
        let (name, country) = name(&mut dice);
        assert!(!name.is_empty() && is_country(country));
    }

    #[test]
    fn no_pack_without_something_to_ride_nor_a_route_without_a_lap() {
        let born = Instant::now();
        assert!(Pack::new(Outings::default(), true, born, Dice::new(1)).is_none());
        // A whole ride says not how long its route is: a lap does.
        let rides = Outings {
            rides: vec![Arc::new(ride(None, &riding(0, 600, 30.0)).unwrap())],
            laps: Vec::new(),
        };
        assert!(Pack::new(rides.clone(), false, born, Dice::new(1)).is_none());
        assert!(Pack::new(rides, true, born, Dice::new(1)).is_some());
    }

    #[test]
    fn they_set_off_around_the_first_rider_each_on_its_way() {
        let born = Instant::now();
        let lap = steady(10_000.0, 36.0);
        let mut pack = Pack::new(laps_only(vec![lap]), false, born, Dice::new(11)).unwrap();
        assert!(!pack.set_off_yet());
        let mut ids = 0;
        pack.set_off(4_000.0, born, &mut ids);
        assert!(pack.set_off_yet());
        let states = pack.states(born);
        assert_eq!(states.len(), 4);
        let mut ahead = 0;
        for p in &states {
            let gap = p.state.distance_m - 4_000.0;
            assert!(gap.abs() <= 2_000.0 + 1.0, "{gap}");
            assert!(gap.abs() > 100.0, "{gap}");
            ahead += usize::from(gap > 0.0);
            assert!((p.state.speed_mps - 10.0).abs() < 0.2);
            assert!(p.state.cadence_rpm >= CADENCE_RPM.0);
            assert_eq!(p.state.power_w, 0.0);
        }
        assert_eq!(ahead, 2, "ahead and behind");
        // A minute later, 600 m further on.
        let first = states[0].state.distance_m;
        let later = pack.states(after(born, 60.0));
        assert!((later[0].state.distance_m - first - 600.0).abs() < 1.0);
    }

    #[test]
    fn a_rider_rides_its_outing_once_then_leaves_and_another_comes_from_its_start() {
        let born = Instant::now();
        // A lap of 3 km at 36 km/h: 300 s.
        let mut pack = Pack::new(
            laps_only(vec![steady(3_000.0, 36.0)]),
            false,
            born,
            Dice::new(21),
        )
        .unwrap();
        let mut ids = 0;
        let riders = pack.set_off(1_000.0, born, &mut ids);
        assert_eq!(riders.len(), 3);
        let (left, came) = pack.turnover(born, &mut ids, &[1_000.0]);
        assert!(left.is_empty() && came.is_empty());
        // Never back to the line to ride it again: once at its end, gone.
        let mut gone = Vec::new();
        let mut back = Vec::new();
        let mut s = 0.0;
        while s < 400.0 {
            let now = after(born, s);
            let (left, came) = pack.turnover(now, &mut ids, &[1_000.0]);
            gone.extend(left);
            for rider in came {
                assert!(rider.virtual_rider);
                assert!(riders.iter().all(|r| r.id != rider.id));
                // From the line, standing.
                let state = pack
                    .states(now)
                    .into_iter()
                    .find(|p| p.id == rider.id)
                    .unwrap()
                    .state;
                assert!(state.distance_m < 15.0, "{}", state.distance_m);
                back.push(rider.id);
            }
            for p in pack.states(now) {
                assert!((0.0..3_000.0).contains(&p.state.distance_m));
            }
            s += 1.0;
        }
        assert_eq!(gone.len(), 3, "each once");
        assert!(!back.is_empty(), "others came");
        assert!(pack.bots.len() <= 3);
        // In their place, as many as there were, once the pause is over.
        let (_, came) = pack.turnover(after(born, 400.0 + PAUSE_S.1), &mut ids, &[]);
        assert_eq!(pack.bots.len(), 3, "{came:?}");
    }

    #[test]
    fn a_whole_ride_kept_is_ridden_rather_than_a_lap() {
        let born = Instant::now();
        // Begun 1.5 km along a route of 3 km, half an hour at 30 km/h:
        // five laps.
        let whole = ride(Some(1_500), &riding(5, 1_800, 30.0)).unwrap();
        let outings = Outings {
            rides: vec![Arc::new(whole.clone())],
            laps: usable(vec![steady(3_000.0, 45.0)]),
        };
        let mut pack = Pack::new(outings, false, born, Dice::new(4)).unwrap();
        let mut ids = 0;
        pack.set_off(100.0, born, &mut ids);
        // The first draws the ride; the next a lap, as it is alone (the
        // third the ride again).
        assert_eq!(*pack.bots[0].outing, whole);
        assert_ne!(*pack.bots[1].outing, whole);
        // On its way where its outing passes the place it set off at, at
        // its pace.
        let state = pack.states(born)[0].state;
        assert!((state.speed_mps - 30.0 / 3.6).abs() < 0.1);
        // Its laps go round, from where it began.
        for p in pack.states(after(born, 600.0)) {
            assert!((0.0..3_000.0).contains(&p.state.distance_m));
        }
        // With rides enough, no lap is ridden.
        let rides: Vec<Arc<Outing>> = (0..ENOUGH_RIDES)
            .map(|k| Arc::new(ride(Some(k as u32 * 100), &riding(5, 900, 28.0)).unwrap()))
            .collect();
        let mut pack = Pack::new(
            Outings {
                rides: rides.clone(),
                laps: usable(vec![steady(3_000.0, 45.0)]),
            },
            false,
            born,
            Dice::new(9),
        )
        .unwrap();
        pack.set_off(100.0, born, &mut ids);
        for bot in &pack.bots {
            assert!(rides.iter().any(|r| Arc::ptr_eq(r, &bot.outing)));
        }
    }

    #[test]
    fn one_who_comes_on_a_route_sets_off_where_its_ride_began() {
        let born = Instant::now();
        let whole = ride(Some(2_200), &riding(0, 900, 30.0)).unwrap();
        let mut pack = Pack::new(
            Outings {
                rides: vec![Arc::new(whole)],
                laps: usable(vec![steady(5_000.0, 40.0)]),
            },
            false,
            born,
            Dice::new(2),
        )
        .unwrap();
        let mut ids = 0;
        pack.set_off(0.0, born, &mut ids);
        // Everyone done with their outing, and the pause over: all new.
        let late = after(born, 2_000.0);
        pack.turnover(late, &mut ids, &[]);
        let later = after(born, 2_000.0 + PAUSE_S.1 + 1.0);
        let (_, came) = pack.turnover(later, &mut ids, &[]);
        assert!(!came.is_empty());
        let mut from_the_ride = 0;
        for p in pack.states(later) {
            let bot = pack.bots.iter().find(|b| b.rider.id == p.id).unwrap();
            assert_eq!(bot.from_s, pack.clock_s(later), "from its start");
            assert!((p.state.distance_m - bot.outing.from_m).abs() < 0.01);
            if bot.outing.from_m == 2_200.0 {
                from_the_ride += 1;
            }
        }
        assert!(from_the_ride >= 1);
    }

    #[test]
    fn on_the_track_laps_make_a_chain_that_ends_and_never_jumps() {
        let born = Instant::now();
        // Flying laps, each to the second past its line.
        let flying = |kmh: f64| -> Vec<u32> {
            let mps = kmh / 3.6;
            (0..=(250.0 / mps).ceil() as usize)
                .map(|s| (s as f64 * mps * 10.0).round() as u32)
                .collect()
        };
        let laps = vec![
            flying(45.0),
            flying(44.0),
            flying(30.0),
            // From a standing start.
            (0..=40).map(|s: u32| s * s * 25 / 16).collect(),
        ];
        let mut pack = Pack::new(laps_only(laps), true, born, Dice::new(5)).unwrap();
        for _ in 0..20 {
            let chain = pack.chain().unwrap();
            let span = chain.span_s();
            // 15 to 40 laps of 250 m.
            let laps = f64::from(chain.trace[chain.trace.len() - 1]) / 2_500.0;
            assert!((14.5..=40.5).contains(&laps), "{laps}");
            assert!(span > 15.0 * 19.0);
            // Its speed changes at a join no more than the joins allow.
            let speeds: Vec<f64> = chain
                .trace
                .windows(2)
                .map(|w| f64::from(w[1] - w[0]) / 10.0)
                .collect();
            for pair in speeds.windows(2) {
                let jump = (pair[1] - pair[0]).abs();
                assert!(jump <= JOIN_MPS + 0.35, "{jump} in {speeds:?}");
            }
        }
    }

    #[test]
    fn on_the_track_they_ride_round_from_its_finish_line_and_come_away_from_riders() {
        let born = Instant::now();
        let mut pack = Pack::new(
            laps_only(vec![steady(250.0, 45.0), steady(250.0, 40.0)]),
            true,
            born,
            Dice::new(5),
        )
        .unwrap();
        let mut ids = 0;
        pack.set_off(TRACK_FINISH_M + 1_000.0, born, &mut ids);
        let states = pack.states(born);
        assert_eq!(states.len(), 4);
        for p in &states {
            let along = p.state.distance_m - TRACK_FINISH_M;
            assert!(along >= 0.0, "{along}");
        }
        // Their laps add up, as a rider's.
        let later = pack.states(after(born, 120.0));
        for (before, after) in states.iter().zip(&later) {
            assert!(after.state.distance_m > before.state.distance_m + 1_000.0);
        }
        // Their chains end (40 laps at most, at 40 km/h at least): others
        // come, away from the rider.
        let mut came = Vec::new();
        let mut s = 0.0;
        while s < 1_200.0 && came.is_empty() {
            let rider = TRACK_FINISH_M + 50.0;
            let (_, new) = pack.turnover(after(born, s), &mut ids, &[rider]);
            for r in new {
                let p = pack
                    .states(after(born, s))
                    .into_iter()
                    .find(|p| p.id == r.id)
                    .unwrap();
                let round = (p.state.distance_m - rider).rem_euclid(250.0);
                came.push(round.min(250.0 - round));
            }
            s += 1.0;
        }
        assert!(!came.is_empty());
        assert!(came.iter().all(|gap| *gap > 10.0), "{came:?}");
    }
}
