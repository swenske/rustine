//! Structured training sessions, whatever rides them: their steps
//! (`model.rs`), the game's own (`catalogue.rs`), and how a ride follows
//! one (`run.rs`), which the game works out as the ride goes and the
//! server again from its samples. No I/O.

pub mod catalogue;
pub mod model;
pub mod plans;
pub mod road;
pub mod run;
pub mod zwo;

use serde::{Deserialize, Serialize};

pub use model::{Problem, Workout};
pub use run::{Runner, Tick};

/// The lowest and the highest FTP a session is ridden at, watts.
pub const FTP_RANGE: (u16, u16) = (50, 2000);

/// A session as it was ridden, as a game sends it with its ride: which
/// one, at what FTP, its steps, when the rider went on to the next step
/// before its end, and when the trainer held the power asked (ERG).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkoutRun {
    /// Its key in the catalogue, and its version there; none for the
    /// player's own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(default)]
    pub version: u16,
    pub ftp_w: u16,
    pub workout: Workout,
    /// After how many of the ride's seconds each step was left early, in
    /// their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skips: Vec<u32>,
    /// After how many of the ride's seconds the trainer took the power to
    /// hold (ERG), then let it go, in turn: none, it never held it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub erg: Vec<u32>,
}

impl WorkoutRun {
    /// Whether it is one a server can judge.
    pub fn check(&self) -> Result<(), Problem> {
        self.workout.check()?;
        let (low, high) = FTP_RANGE;
        let ordered = |s: &[u32]| s.windows(2).all(|pair| pair[0] <= pair[1]);
        if !(low..=high).contains(&self.ftp_w)
            || !ordered(&self.skips)
            || !ordered(&self.erg)
            || self.skips.len() > model::MAX_STEPS
            || self.erg.len() > model::MAX_SECONDS as usize
            || self.key.len() > 64
        {
            return Err(Problem::Bad);
        }
        Ok(())
    }

    /// The session ridden again on a ride's seconds, a power and a cadence
    /// each (a ride without cadence has none).
    pub fn replay(&self, power_w: &[u16], cadence_rpm: &[u8]) -> Runner {
        let mut runner = Runner::new(&self.workout, self.ftp_w);
        let mut skips = self.skips.iter().copied().peekable();
        let mut erg = self.erg.iter().copied().peekable();
        for (k, power) in power_w.iter().enumerate() {
            while skips.next_if(|s| *s as usize <= k).is_some() {
                runner.skip();
            }
            while erg.next_if(|s| *s as usize <= k).is_some() {
                runner.erg(!runner.in_erg());
            }
            runner.second(Tick {
                power_w: *power,
                cadence_rpm: cadence_rpm.get(k).copied().unwrap_or(0),
            });
        }
        for _ in skips {
            runner.skip();
        }
        for _ in erg {
            runner.erg(!runner.in_erg());
        }
        runner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ride of `seconds`, its power and cadence drawn from a number.
    fn ride(seconds: usize, seed: u64) -> (Vec<u16>, Vec<u8>) {
        let mut x = seed;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut power = Vec::new();
        let mut cadence = Vec::new();
        for _ in 0..seconds {
            let r = next();
            // Now and then a stop, long or short.
            let stopped = r % 37 < 3;
            power.push(if stopped { 0 } else { 60 + (r % 340) as u16 });
            cadence.push(if stopped {
                0
            } else {
                60 + (r >> 20) as u8 % 50
            });
        }
        (power, cadence)
    }

    #[test]
    fn the_server_finds_what_the_game_found() {
        for (k, entry) in catalogue::CATALOGUE.iter().enumerate() {
            let workout = entry.workout();
            let (power, cadence) = ride(workout.length_s() as usize + 200, 7 + k as u64);
            // Live: a second at a time, a step skipped now and then, the
            // trainer holding the power for a while, then not.
            let mut live = Runner::new(&workout, 240);
            let (mut skips, mut erg) = (Vec::new(), Vec::new());
            for s in 0..power.len() {
                if s % 701 == 300 {
                    live.skip();
                    skips.push(s as u32);
                }
                if s % 233 == 50 {
                    live.erg(!live.in_erg());
                    erg.push(s as u32);
                }
                live.second(Tick {
                    power_w: power[s],
                    cadence_rpm: cadence[s],
                });
            }
            let run = WorkoutRun {
                key: entry.key.to_string(),
                version: entry.version,
                ftp_w: 240,
                workout,
                skips,
                erg,
            };
            assert_eq!(run.check(), Ok(()));
            // As the server reads it.
            let json = serde_json::to_string(&run).unwrap();
            let read: WorkoutRun = serde_json::from_str(&json).unwrap();
            let replayed = read.replay(&power, &cadence);
            assert!(live.score().erg_pm > 0, "{}", entry.key);
            assert_eq!(replayed.score(), live.score(), "{}", entry.key);
            assert_eq!(replayed.rows(), live.rows(), "{}", entry.key);
            assert_eq!(replayed.now(), live.now(), "{}", entry.key);
        }
    }

    #[test]
    fn a_ride_cut_short_and_its_last_seconds_standing() {
        let workout = catalogue::find("seiler_4x8").unwrap().workout();
        let (mut power, mut cadence) = ride(1500, 3);
        let mut live = Runner::new(&workout, 250);
        // The rider stops for good: those seconds are left out of the
        // journal, they changed nothing.
        power.extend([0; 40]);
        cadence.extend([0; 40]);
        for s in 0..power.len() {
            live.second(Tick {
                power_w: power[s],
                cadence_rpm: cadence[s],
            });
        }
        let run = WorkoutRun {
            key: String::new(),
            version: 0,
            ftp_w: 250,
            workout,
            skips: vec![1540, 1540],
            erg: Vec::new(),
        };
        live.skip();
        live.skip();
        let replayed = run.replay(&power[..1500], &cadence[..1500]);
        assert_eq!(replayed.score(), live.score());
        assert_eq!(replayed.rows(), live.rows());
    }

    #[test]
    fn what_a_server_cannot_judge() {
        let workout = catalogue::find("tabata").unwrap().workout();
        let run = |ftp_w, skips: Vec<u32>| WorkoutRun {
            key: "tabata".to_string(),
            version: 1,
            ftp_w,
            workout: workout.clone(),
            skips,
            erg: vec![12, 40],
        };
        assert_eq!(run(250, vec![3, 9]).check(), Ok(()));
        assert_eq!(run(20, vec![]).check(), Err(Problem::Bad));
        assert_eq!(run(250, vec![9, 3]).check(), Err(Problem::Bad));
        let erg_backwards = WorkoutRun {
            erg: vec![40, 12],
            ..run(250, vec![])
        };
        assert_eq!(erg_backwards.check(), Err(Problem::Bad));
        let empty = WorkoutRun {
            workout: Workout::default(),
            ..run(250, vec![])
        };
        assert_eq!(empty.check(), Err(Problem::Empty));
    }
}
