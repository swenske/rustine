//! The game's own sessions, written from what was published of each
//! (the studies are named in the game's texts, `workouts.rs`): endurance,
//! threshold, the efforts at the maximal aerobic power (VO2max), sprints
//! and the pedal stroke. Each has a key that never changes and a version
//! that does when its steps do: a server judges a ride on the version it
//! was ridden on, so an older one stays here as long as games may send
//! it.

use crate::model::{Part, Role, Workout, all_out, ramp, repeat, spun, steady};

/// What a session works on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    Endurance,
    Threshold,
    /// The maximal aerobic power.
    Vo2,
    Sprint,
    /// The pedal stroke: cadence, strength.
    Technique,
    /// What the FTP is now.
    Test,
}

impl Family {
    pub const ALL: [Family; 6] = [
        Family::Endurance,
        Family::Threshold,
        Family::Vo2,
        Family::Sprint,
        Family::Technique,
        Family::Test,
    ];
}

/// A session of the catalogue.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub key: &'static str,
    pub version: u16,
    pub family: Family,
    make: fn() -> Vec<Part>,
}

impl Entry {
    pub fn workout(&self) -> Workout {
        Workout {
            parts: (self.make)(),
        }
    }
}

/// The warm-up and the cool-down most sessions share.
fn warm() -> Part {
    ramp(900, Role::WarmUp, 50, 75)
}
fn cool() -> Part {
    ramp(600, Role::CoolDown, 55, 40)
}
fn short_cool() -> Part {
    ramp(300, Role::CoolDown, 55, 40)
}

/// The catalogue, in the order the game lists it.
pub const CATALOGUE: [Entry; 15] = [
    Entry {
        key: "recovery",
        version: 1,
        family: Family::Endurance,
        make: || {
            vec![
                ramp(300, Role::WarmUp, 40, 55),
                steady(1200, Role::Rest, 52),
                ramp(300, Role::CoolDown, 52, 40),
            ]
        },
    },
    Entry {
        key: "endurance_60",
        version: 1,
        family: Family::Endurance,
        make: || {
            vec![
                ramp(600, Role::WarmUp, 45, 65),
                repeat(
                    3,
                    vec![steady(720, Role::Work, 68), spun(60, Role::Work, 68, 100)],
                ),
                steady(420, Role::Work, 70),
                ramp(300, Role::CoolDown, 65, 45),
            ]
        },
    },
    Entry {
        key: "endurance_90",
        version: 1,
        family: Family::Endurance,
        make: || {
            vec![
                ramp(600, Role::WarmUp, 45, 65),
                steady(3900, Role::Work, 68),
                steady(600, Role::Work, 78),
                ramp(300, Role::CoolDown, 65, 45),
            ]
        },
    },
    Entry {
        key: "sweet_spot_3x15",
        version: 1,
        family: Family::Threshold,
        make: || {
            vec![
                ramp(600, Role::WarmUp, 50, 75),
                repeat(
                    3,
                    vec![steady(900, Role::Work, 90), steady(300, Role::Rest, 55)],
                ),
                short_cool(),
            ]
        },
    },
    Entry {
        key: "threshold_2x20",
        version: 1,
        family: Family::Threshold,
        make: || {
            vec![
                ramp(720, Role::WarmUp, 50, 75),
                repeat(
                    3,
                    vec![steady(60, Role::Work, 100), steady(60, Role::Rest, 55)],
                ),
                steady(1200, Role::Work, 97),
                steady(600, Role::Rest, 55),
                steady(1200, Role::Work, 97),
                ramp(600, Role::CoolDown, 50, 40),
            ]
        },
    },
    Entry {
        key: "over_unders",
        version: 1,
        family: Family::Threshold,
        make: || {
            vec![
                warm(),
                repeat(
                    3,
                    vec![
                        repeat(
                            3,
                            vec![steady(120, Role::Work, 105), steady(120, Role::Work, 90)],
                        ),
                        steady(300, Role::Rest, 55),
                    ],
                ),
                short_cool(),
            ]
        },
    },
    Entry {
        key: "seiler_4x8",
        version: 1,
        family: Family::Vo2,
        make: || {
            vec![
                warm(),
                repeat(
                    4,
                    vec![steady(480, Role::Work, 105), steady(120, Role::Rest, 50)],
                ),
                cool(),
            ]
        },
    },
    Entry {
        key: "seiler_4x4",
        version: 1,
        family: Family::Vo2,
        make: || {
            vec![
                warm(),
                repeat(
                    4,
                    vec![steady(240, Role::Work, 115), steady(120, Role::Rest, 50)],
                ),
                cool(),
            ]
        },
    },
    Entry {
        key: "ronnestad_30_15",
        version: 1,
        family: Family::Vo2,
        make: || {
            vec![
                warm(),
                repeat(
                    3,
                    vec![
                        repeat(
                            13,
                            vec![steady(30, Role::Work, 120), steady(15, Role::Rest, 50)],
                        ),
                        steady(180, Role::Rest, 50),
                    ],
                ),
                cool(),
            ]
        },
    },
    Entry {
        key: "thirty_thirty",
        version: 1,
        family: Family::Vo2,
        make: || {
            vec![
                warm(),
                repeat(
                    2,
                    vec![
                        repeat(
                            10,
                            vec![steady(30, Role::Work, 125), steady(30, Role::Rest, 50)],
                        ),
                        steady(300, Role::Rest, 50),
                    ],
                ),
                cool(),
            ]
        },
    },
    Entry {
        key: "tabata",
        version: 1,
        family: Family::Sprint,
        make: || {
            vec![
                warm(),
                steady(300, Role::Rest, 65),
                repeat(8, vec![all_out(20, 120), steady(10, Role::Rest, 40)]),
                cool(),
            ]
        },
    },
    Entry {
        key: "sprints_6x15",
        version: 1,
        family: Family::Sprint,
        make: || {
            vec![
                warm(),
                repeat(6, vec![all_out(15, 150), steady(225, Role::Rest, 50)]),
                cool(),
            ]
        },
    },
    Entry {
        key: "cadence",
        version: 1,
        family: Family::Technique,
        make: || {
            vec![
                ramp(600, Role::WarmUp, 50, 65),
                repeat(
                    4,
                    vec![
                        spun(120, Role::Work, 65, 90),
                        spun(120, Role::Work, 65, 100),
                        spun(60, Role::Work, 65, 110),
                        steady(60, Role::Rest, 55),
                    ],
                ),
                short_cool(),
            ]
        },
    },
    Entry {
        key: "strength",
        version: 1,
        family: Family::Technique,
        make: || {
            vec![
                warm(),
                repeat(
                    4,
                    vec![spun(480, Role::Work, 85, 60), steady(240, Role::Rest, 55)],
                ),
                short_cool(),
            ]
        },
    },
    // The ramp test: a minute at a time, harder each, until the legs give
    // up (the game ends its steps there, `RAMP_TEST`); the FTP is 75 % of
    // the best minute.
    Entry {
        key: RAMP_TEST,
        version: 1,
        family: Family::Test,
        make: || {
            let mut parts = vec![ramp(300, Role::WarmUp, 40, 50)];
            parts.extend((0..RAMP_STEPS).map(|k| steady(60, Role::Work, 50 + RAMP_STEP_PCT * k)));
            parts.push(ramp(300, Role::CoolDown, 45, 35));
            parts
        },
    },
];

/// The ramp test's key.
pub const RAMP_TEST: &str = "ramp_test";
/// Its steps of a minute, and how much harder each is than the one
/// before, percent of the FTP.
pub const RAMP_STEPS: u16 = 30;
pub const RAMP_STEP_PCT: u16 = 6;
/// Its FTP: this share of the best minute, percent.
pub const RAMP_FTP_PCT: u32 = 75;

/// The session of the catalogue with this key, at its latest version.
pub fn find(key: &str) -> Option<&'static Entry> {
    CATALOGUE.iter().find(|entry| entry.key == key)
}

/// Whether `workout` is the catalogue's session `key` at `version`, as it
/// says it is.
pub fn verified(key: &str, version: u16, workout: &Workout) -> bool {
    CATALOGUE
        .iter()
        .any(|entry| entry.key == key && entry.version == version && entry.workout() == *workout)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Target;

    fn minutes(key: &str) -> u32 {
        find(key).unwrap().workout().length_s() / 60
    }

    #[test]
    fn every_session_can_be_ridden_and_has_its_key_once() {
        for (k, entry) in CATALOGUE.iter().enumerate() {
            assert_eq!(entry.workout().check(), Ok(()), "{}", entry.key);
            assert!(
                CATALOGUE[..k].iter().all(|e| e.key != entry.key),
                "{} twice",
                entry.key
            );
            assert!(
                entry
                    .key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                "{}",
                entry.key
            );
            assert!(verified(entry.key, entry.version, &entry.workout()));
        }
        assert!(!verified(
            "seiler_4x8",
            2,
            &find("seiler_4x8").unwrap().workout()
        ));
        assert!(!verified(
            "seiler_4x8",
            1,
            &find("seiler_4x4").unwrap().workout()
        ));
        for family in Family::ALL {
            assert!(CATALOGUE.iter().any(|e| e.family == family), "{family:?}");
        }
    }

    #[test]
    fn the_sessions_last_what_their_protocols_say() {
        assert_eq!(minutes("recovery"), 30);
        assert_eq!(minutes("endurance_60"), 61);
        assert_eq!(minutes("endurance_90"), 90);
        assert_eq!(minutes("sweet_spot_3x15"), 75);
        assert_eq!(minutes("threshold_2x20"), 78);
        assert_eq!(minutes("seiler_4x8"), 65);
        assert_eq!(minutes("seiler_4x4"), 49);
        // Rønnestad: three sets of thirteen 30 s on, 15 s off, 3 minutes
        // between them.
        let r = find("ronnestad_30_15").unwrap().workout();
        let work: Vec<_> = r
            .steps()
            .into_iter()
            .filter(|f| f.step.role == Role::Work)
            .collect();
        assert_eq!(work.len(), 39);
        assert!(work.iter().all(|f| f.step.seconds == 30));
        // Tabata: eight times 20 s all out, 10 s off.
        let t = find("tabata").unwrap().workout();
        let out: Vec<_> = t
            .steps()
            .into_iter()
            .filter(|f| matches!(f.step.target, Target::Max { .. }))
            .collect();
        assert_eq!(out.len(), 8);
        assert!(out.iter().all(|f| f.step.seconds == 20));
        // Seiler: four times eight minutes, two between.
        let s = find("seiler_4x8").unwrap().workout().steps();
        let eights = s
            .iter()
            .filter(|f| f.step.role == Role::Work && f.step.seconds == 480)
            .count();
        assert_eq!(eights, 4);
    }
}
