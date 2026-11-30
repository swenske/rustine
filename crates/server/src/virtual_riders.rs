//! The virtual riders of a room where somebody rides
//! (`rustine_net::ride::Rider::virtual_rider`): riders the server makes
//! up, each riding again a whole lap of the room's board, second by
//! second (`lap_traces`, the laps ghosts are made of), under a name and a
//! country it makes up, in colours it draws: nothing of whose lap it was
//! goes with it, which keeps it anonymous (the owner's word of
//! 2026-11-30: no member's choice to keep their laps out). They are
//! played back, not simulated: each is where its lap was as many seconds
//! in.
//!
//! A room's riders set off from around the first who asks for them: a
//! little ahead and behind on a route, round the lap on the track; they
//! ride lap after lap for as long as somebody who asks rides there, and
//! are gone with the last (`presence.rs`). How many depends on the
//! route's length ([`how_many`]).

use std::sync::Arc;
use std::time::Instant;

use rustine_net::activity::TRACK_LAP_M;
use rustine_net::appearance::{Appearance, Pattern, Rgb};
use rustine_net::ride::{Position, Rider, RiderState, TRACK_FINISH_M};

/// As many laps of a room as are looked at, the latest first.
pub const LAPS_LOOKED_AT: i64 = 60;
/// How many ride the track.
const TRACK_RIDERS: usize = 4;
/// On a route: one every so many metres of it, within these bounds.
const EVERY_M: f64 = 2_500.0;
const ROAD_RIDERS: (usize, usize) = (3, 12);
/// A lap slower than this on average, km/h, is let go: it stood still
/// too long.
const SLOWEST_KMH: f64 = 12.0;
/// A lap of fewer seconds than this is none.
const SHORTEST_S: usize = 10;
/// How far around the first rider the others set off on a route: a
/// share of its length, within these bounds, metres.
const AROUND_SHARE: f64 = 0.2;
const AROUND_M: (f64, f64) = (300.0, 3_000.0);
/// Their legs turn at about this, riding.
const CADENCE_RPM: (f32, f32) = (80.0, 96.0);

/// A lap to ride again: decimetres from its line at each second.
pub type Lap = Arc<Vec<u32>>;

/// The laps of a room fit to ride again: long enough, never going back,
/// not too slow.
pub fn usable(traces: Vec<Vec<u32>>) -> Vec<Lap> {
    traces
        .into_iter()
        .filter(|trace| fit(trace))
        .map(Arc::new)
        .collect()
}

fn fit(trace: &[u32]) -> bool {
    if trace.len() <= SHORTEST_S || !trace.windows(2).all(|w| w[0] <= w[1]) {
        return false;
    }
    let metres = f64::from(trace[trace.len() - 1] - trace[0]) / 10.0;
    let seconds = (trace.len() - 1) as f64;
    metres / seconds * 3.6 >= SLOWEST_KMH
}

/// How many ride a room `length_m` long (`track`: the velodrome's).
pub fn how_many(length_m: f64, track: bool) -> usize {
    if track {
        return TRACK_RIDERS;
    }
    ((length_m / EVERY_M).round() as usize).clamp(ROAD_RIDERS.0, ROAD_RIDERS.1)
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

/// A virtual rider: who it says it is, the lap it rides again, and where
/// in it.
#[derive(Debug, Clone)]
pub struct Bot {
    pub rider: Rider,
    lap: Lap,
    /// When its lap began on its room's clock, seconds (below zero for
    /// one it was already into when it set off).
    from_s: f64,
    /// Its laps done, which add up on the track.
    laps: u32,
    cadence_rpm: f32,
}

impl Bot {
    /// Seconds its lap takes.
    fn span_s(&self) -> f64 {
        (self.lap.len() - 1) as f64
    }

    /// Where it is `now_s` seconds on its room's clock (on to its next
    /// lap once one is done): on the track from its origin, its laps from
    /// the finish line; on a route from its start, each lap again.
    fn state(&mut self, now_s: f64, track: bool) -> RiderState {
        let span = self.span_s();
        while now_s - self.from_s >= span {
            self.from_s += span;
            self.laps += 1;
        }
        let t = (now_s - self.from_s).max(0.0);
        let k = (t.floor() as usize).min(self.lap.len() - 2);
        let (a, b) = (f64::from(self.lap[k]), f64::from(self.lap[k + 1]));
        let share = (t - k as f64).clamp(0.0, 1.0);
        let along = (a + (b - a) * share - f64::from(self.lap[0])) / 10.0;
        let speed_mps = ((b - a) / 10.0) as f32;
        let distance_m = if track {
            TRACK_FINISH_M + f64::from(self.laps) * f64::from(TRACK_LAP_M) + along
        } else {
            along
        };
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
}

/// Where in a lap a rider `at_m` from its line is, seconds in.
fn seconds_into(lap: &[u32], at_m: f64) -> usize {
    let start = lap[0];
    lap.partition_point(|dm| f64::from(dm - start) / 10.0 < at_m)
        .min(lap.len() - 2)
}

/// The virtual riders of a room.
#[derive(Debug)]
pub struct Pack {
    /// None until they set off.
    pub bots: Vec<Bot>,
    /// The laps they are made of.
    laps: Vec<Lap>,
    /// On the velodrome's track.
    track: bool,
    /// Its clock: when it was made.
    born: Instant,
    dice: Dice,
}

impl Pack {
    /// The pack of a room, of its `laps` ([`usable`]; none, no pack), on
    /// the `track` or a route, its clock starting `now`, not set off yet.
    pub fn new(laps: Vec<Lap>, track: bool, now: Instant, dice: Dice) -> Option<Self> {
        (!laps.is_empty()).then_some(Self {
            bots: Vec::new(),
            laps,
            track,
            born: now,
            dice,
        })
    }

    pub fn set_off_yet(&self) -> bool {
        !self.bots.is_empty()
    }

    /// The length of a lap, metres: their median.
    fn length_m(&self) -> f64 {
        let mut lengths: Vec<f64> = self
            .laps
            .iter()
            .map(|lap| f64::from(lap[lap.len() - 1] - lap[0]) / 10.0)
            .collect();
        lengths.sort_by(f64::total_cmp);
        lengths[lengths.len() / 2]
    }

    fn clock_s(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.born).as_secs_f64()
    }

    /// Sets them off around a rider `at_m` along the course (on the
    /// track, its measurement line): each a lap, a name and a country,
    /// colours, and a number from `ids`. Who they are, to be told.
    pub fn set_off(&mut self, at_m: f64, now: Instant, ids: &mut u64) -> Vec<Rider> {
        let lap_m = if self.track {
            f64::from(TRACK_LAP_M)
        } else {
            self.length_m().max(1.0)
        };
        let n = how_many(lap_m, self.track);
        let mine = if self.track {
            (at_m - TRACK_FINISH_M).rem_euclid(lap_m)
        } else {
            at_m.rem_euclid(lap_m)
        };
        let around = (lap_m * AROUND_SHARE).clamp(AROUND_M.0, AROUND_M.1);
        let now_s = self.clock_s(now);
        // The laps in an order of their own, each once before any twice.
        let mut order: Vec<usize> = (0..self.laps.len()).collect();
        for k in (1..order.len()).rev() {
            let j = self.dice.below(k + 1);
            order.swap(k, j);
        }
        let mut names: Vec<String> = Vec::new();
        for k in 0..n {
            let lap = self.laps[order[k % order.len()]].clone();
            let at = if self.track {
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
            let into = seconds_into(&lap, at);
            let (name, country) = loop {
                let (name, country) = name(&mut self.dice);
                if !names.contains(&name) || names.len() >= 100 {
                    break (name, country);
                }
            };
            names.push(name.clone());
            *ids += 1;
            let id = *ids;
            let cadence_rpm =
                CADENCE_RPM.0 + (CADENCE_RPM.1 - CADENCE_RPM.0) * self.dice.unit() as f32;
            self.bots.push(Bot {
                rider: Rider {
                    id,
                    username: format!("~{id}"),
                    display_name: name,
                    appearance: dressed(&mut self.dice),
                    country: Some(country.to_string()),
                    virtual_rider: true,
                },
                lap,
                from_s: now_s - into as f64,
                laps: 0,
                cadence_rpm,
            });
        }
        self.bots.iter().map(|bot| bot.rider.clone()).collect()
    }

    /// Where each is `now`.
    pub fn states(&mut self, now: Instant) -> Vec<Position> {
        let now_s = self.clock_s(now);
        let track = self.track;
        self.bots
            .iter_mut()
            .map(|bot| Position {
                id: bot.rider.id,
                state: bot.state(now_s, track),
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
            usable(vec![steady(12_000.0, 32.0)]),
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
    fn they_set_off_around_the_first_rider_and_ride_their_lap_again() {
        let born = Instant::now();
        let lap = steady(10_000.0, 36.0);
        let mut pack = Pack::new(usable(vec![lap.clone()]), false, born, Dice::new(11)).unwrap();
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
        let later = pack.states(born + Duration::from_secs(60));
        assert!((later[0].state.distance_m - first - 600.0).abs() < 1.0);
        // A lap done, from the start again.
        let much_later = pack.states(born + Duration::from_secs(1_000));
        let d = much_later[0].state.distance_m;
        assert!(
            (d - (first + 10_000.0).rem_euclid(10_000.0)).abs() < 5.0,
            "{d}"
        );
    }

    #[test]
    fn on_the_track_they_ride_round_from_its_finish_line() {
        let born = Instant::now();
        let mut pack = Pack::new(
            usable(vec![steady(250.0, 45.0), steady(250.0, 40.0)]),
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
            assert!((0.0..250.0).contains(&along), "{along}");
        }
        // Their laps add up, as a rider's.
        let later = pack.states(born + Duration::from_secs(120));
        for (before, after) in states.iter().zip(&later) {
            assert!(after.state.distance_m > before.state.distance_m + 1_000.0);
        }
    }
}
