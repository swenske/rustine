//! A session: its parts, each a step or a step repeated, what each step
//! asks (a power, a ramp, nothing, or all out) and for how long. Targets
//! are thousandths of the FTP and durations whole seconds: the game and
//! the server work out the same figures from them, to the last one.

use serde::{Deserialize, Serialize};

/// The longest session, seconds.
pub const MAX_SECONDS: u32 = 6 * 3600;
/// The most steps a session has once its repeats are laid out.
pub const MAX_STEPS: usize = 1000;
/// How deep repeats go into each other.
pub const MAX_DEPTH: usize = 3;
/// The highest target, thousandths of the FTP.
pub const MAX_TARGET: u16 = 3000;

/// What a step is for: an effort is ridden at its power; around it, less
/// is fine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    WarmUp,
    Work,
    Rest,
    CoolDown,
}

/// What a step asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Target {
    /// From `from` to `to` thousandths of the FTP along the step: steady
    /// where they are the same.
    Power { from: u16, to: u16 },
    /// As the rider likes: only its time counts.
    Free,
    /// All out: judged on its mean, `floor` thousandths of the FTP at
    /// least.
    Max { floor: u16 },
}

/// A range of cadence, revolutions a minute, both ends in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cadence {
    pub low: u8,
    pub high: u8,
}

impl Cadence {
    pub fn holds(self, rpm: u8) -> bool {
        (self.low..=self.high).contains(&rpm)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Step {
    pub seconds: u32,
    pub role: Role,
    pub target: Target,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence: Option<Cadence>,
}

impl Step {
    /// What it asks at its second `k` (from 0), thousandths of the FTP: a
    /// ramp's in the middle of that second; none for a free step.
    pub fn target_at(&self, k: u32) -> Option<u16> {
        match self.target {
            Target::Power { from, to } => {
                let n = i64::from(self.seconds.max(1));
                let (from, to) = (i64::from(from), i64::from(to));
                let k = i64::from(k.min(self.seconds.saturating_sub(1)));
                Some((from + (to - from) * (2 * k + 1) / (2 * n)) as u16)
            }
            Target::Free => None,
            Target::Max { floor } => Some(floor),
        }
    }

    /// The highest it asks, thousandths of the FTP (none for a free step).
    pub fn peak(&self) -> Option<u16> {
        match self.target {
            Target::Power { from, to } => Some(from.max(to)),
            Target::Free => None,
            Target::Max { floor } => Some(floor),
        }
    }
}

/// A part of a session: a step, or parts repeated.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Step(Step),
    Repeat { times: u16, parts: Vec<Part> },
}

/// A session.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Workout {
    pub parts: Vec<Part>,
}

/// Where a step stands in its session: which line of the summary it is
/// in, and which repetition of what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flat {
    pub step: Step,
    /// When it starts, seconds into the session.
    pub start_s: u32,
    /// Its line of the summary: a part of the session, a repetition of a
    /// repeat being a line of its own.
    pub row: u16,
    /// The repeat at the top that it is in: which repetition, of how many;
    /// and whether that repeat holds repeats of its own (a set).
    pub outer: Option<(u16, u16)>,
    pub set: bool,
    /// The repeat inside it that it is in, if any: which, of how many.
    pub inner: Option<(u16, u16)>,
}

impl Flat {
    pub fn end_s(&self) -> u32 {
        self.start_s + self.step.seconds
    }
}

/// What is wrong with a session as given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Empty,
    TooLong,
    TooManySteps,
    TooDeep,
    /// A step of no time, a repeat of none, a target over the most, a
    /// cadence the wrong way round.
    Bad,
}

impl Workout {
    /// Its steps one after the other, repeats laid out.
    pub fn steps(&self) -> Vec<Flat> {
        let mut out = Vec::new();
        let mut at = 0u32;
        let mut row = 0u16;
        for part in &self.parts {
            match part {
                Part::Step(step) => {
                    out.push(Flat {
                        step: *step,
                        start_s: at,
                        row,
                        outer: None,
                        set: false,
                        inner: None,
                    });
                    at = at.saturating_add(step.seconds);
                    row = row.saturating_add(1);
                }
                Part::Repeat { times, parts } => {
                    let set = parts.iter().any(|p| matches!(p, Part::Repeat { .. }));
                    for k in 0..*times {
                        lay_out(parts, &mut out, &mut at, row, (k + 1, *times), set, None);
                        row = row.saturating_add(1);
                    }
                }
            }
        }
        out
    }

    /// How long it lasts, seconds.
    pub fn length_s(&self) -> u32 {
        fn of(parts: &[Part]) -> u64 {
            parts
                .iter()
                .map(|part| match part {
                    Part::Step(step) => u64::from(step.seconds),
                    Part::Repeat { times, parts } => u64::from(*times) * of(parts),
                })
                .sum()
        }
        of(&self.parts).min(u64::from(u32::MAX)) as u32
    }

    /// How many steps it has once laid out.
    fn count(&self) -> u64 {
        fn of(parts: &[Part]) -> u64 {
            parts
                .iter()
                .map(|part| match part {
                    Part::Step(_) => 1,
                    Part::Repeat { times, parts } => u64::from(*times).saturating_mul(of(parts)),
                })
                .fold(0, u64::saturating_add)
        }
        of(&self.parts)
    }

    /// Whether it is one a game may ride and a server judge.
    pub fn check(&self) -> Result<(), Problem> {
        fn depth(parts: &[Part]) -> usize {
            parts
                .iter()
                .map(|part| match part {
                    Part::Step(_) => 0,
                    Part::Repeat { parts, .. } => 1 + depth(parts),
                })
                .max()
                .unwrap_or(0)
        }
        fn sound(parts: &[Part]) -> bool {
            parts.iter().all(|part| match part {
                Part::Step(step) => {
                    let target = match step.target {
                        Target::Power { from, to } => from.max(to) <= MAX_TARGET,
                        Target::Free => true,
                        Target::Max { floor } => floor <= MAX_TARGET,
                    };
                    step.seconds > 0
                        && target
                        && step.cadence.is_none_or(|c| c.low <= c.high && c.high > 0)
                }
                Part::Repeat { times, parts } => *times > 0 && !parts.is_empty() && sound(parts),
            })
        }
        if self.parts.is_empty() {
            return Err(Problem::Empty);
        }
        if depth(&self.parts) > MAX_DEPTH {
            return Err(Problem::TooDeep);
        }
        if !sound(&self.parts) {
            return Err(Problem::Bad);
        }
        if self.count() > MAX_STEPS as u64 {
            return Err(Problem::TooManySteps);
        }
        if self.length_s() > MAX_SECONDS {
            return Err(Problem::TooLong);
        }
        Ok(())
    }
}

/// Lays `parts` out after `at`, all on `row`, a repetition `outer` of the
/// repeat at the top.
fn lay_out(
    parts: &[Part],
    out: &mut Vec<Flat>,
    at: &mut u32,
    row: u16,
    outer: (u16, u16),
    set: bool,
    inner: Option<(u16, u16)>,
) {
    for part in parts {
        match part {
            Part::Step(step) => {
                out.push(Flat {
                    step: *step,
                    start_s: *at,
                    row,
                    outer: Some(outer),
                    set,
                    inner,
                });
                *at = at.saturating_add(step.seconds);
            }
            Part::Repeat { times, parts } => {
                for k in 0..*times {
                    lay_out(parts, out, at, row, outer, set, Some((k + 1, *times)));
                }
            }
        }
    }
}

/// A steady step, `pct` percent of the FTP.
pub fn steady(seconds: u32, role: Role, pct: u16) -> Part {
    ramp(seconds, role, pct, pct)
}

/// A step from `from` to `to` percent of the FTP.
pub fn ramp(seconds: u32, role: Role, from: u16, to: u16) -> Part {
    Part::Step(Step {
        seconds,
        role,
        target: Target::Power {
            from: from * 10,
            to: to * 10,
        },
        cadence: None,
    })
}

/// An effort at `pct` percent of the FTP, at a cadence of `rpm` give or
/// take five.
pub fn spun(seconds: u32, role: Role, pct: u16, rpm: u8) -> Part {
    let Part::Step(step) = steady(seconds, role, pct) else {
        unreachable!()
    };
    Part::Step(Step {
        cadence: Some(Cadence {
            low: rpm.saturating_sub(5),
            high: rpm.saturating_add(5),
        }),
        ..step
    })
}

/// All out for `seconds`, `floor` percent of the FTP on average at least.
pub fn all_out(seconds: u32, floor: u16) -> Part {
    Part::Step(Step {
        seconds,
        role: Role::Work,
        target: Target::Max { floor: floor * 10 },
        cadence: None,
    })
}

/// `parts`, `times` times.
pub fn repeat(times: u16, parts: Vec<Part>) -> Part {
    Part::Repeat { times, parts }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats_are_laid_out_each_on_its_line() {
        let w = Workout {
            parts: vec![
                ramp(600, Role::WarmUp, 50, 75),
                repeat(
                    2,
                    vec![
                        repeat(
                            3,
                            vec![steady(30, Role::Work, 120), steady(15, Role::Rest, 50)],
                        ),
                        steady(180, Role::Rest, 50),
                    ],
                ),
                steady(300, Role::CoolDown, 50),
            ],
        };
        assert_eq!(w.check(), Ok(()));
        assert_eq!(w.length_s(), 600 + 2 * (3 * 45 + 180) + 300);
        let steps = w.steps();
        assert_eq!(steps.len(), 1 + 2 * 7 + 1);
        assert_eq!(steps[0].row, 0);
        assert_eq!(steps[1].row, 1);
        assert_eq!(steps[1].outer, Some((1, 2)));
        assert!(steps[1].set);
        assert_eq!(steps[1].inner, Some((1, 3)));
        assert_eq!(steps[5].inner, Some((3, 3)));
        assert_eq!(steps[7].inner, None);
        assert_eq!(steps[8].row, 2);
        assert_eq!(steps[8].outer, Some((2, 2)));
        assert_eq!(steps.last().unwrap().row, 3);
        assert_eq!(steps.last().unwrap().end_s(), w.length_s());
        // One after the other.
        for pair in steps.windows(2) {
            assert_eq!(pair[0].end_s(), pair[1].start_s);
        }
    }

    #[test]
    fn a_ramp_asks_more_each_second() {
        let Part::Step(step) = ramp(10, Role::WarmUp, 50, 60) else {
            unreachable!()
        };
        assert_eq!(step.target_at(0), Some(505));
        assert_eq!(step.target_at(9), Some(595));
        assert_eq!(step.target_at(99), Some(595));
        let Part::Step(steady) = steady(10, Role::Work, 90) else {
            unreachable!()
        };
        assert_eq!(steady.target_at(4), Some(900));
    }

    #[test]
    fn what_cannot_be_ridden_is_refused() {
        assert_eq!(Workout::default().check(), Err(Problem::Empty));
        let long = Workout {
            parts: vec![repeat(7, vec![steady(3600, Role::Work, 60)])],
        };
        assert_eq!(long.check(), Err(Problem::TooLong));
        let many = Workout {
            parts: vec![repeat(1001, vec![steady(1, Role::Work, 60)])],
        };
        assert_eq!(many.check(), Err(Problem::TooManySteps));
        let deep = Workout {
            parts: vec![repeat(
                1,
                vec![repeat(
                    1,
                    vec![repeat(1, vec![repeat(1, vec![steady(1, Role::Work, 60)])])],
                )],
            )],
        };
        assert_eq!(deep.check(), Err(Problem::TooDeep));
        let none = Workout {
            parts: vec![steady(0, Role::Work, 60)],
        };
        assert_eq!(none.check(), Err(Problem::Bad));
        let huge = Workout {
            parts: vec![steady(60, Role::Work, 400)],
        };
        assert_eq!(huge.check(), Err(Problem::Bad));
    }

    #[test]
    fn a_session_reads_as_it_was_written() {
        let w = Workout {
            parts: vec![
                spun(60, Role::Work, 65, 100),
                repeat(
                    2,
                    vec![
                        all_out(15, 150),
                        Part::Step(Step {
                            seconds: 30,
                            role: Role::Rest,
                            target: Target::Free,
                            cadence: None,
                        }),
                    ],
                ),
            ],
        };
        let json = serde_json::to_string(&w).unwrap();
        assert_eq!(serde_json::from_str::<Workout>(&json).unwrap(), w);
        assert!(json.contains(r#""kind":"max""#), "{json}");
    }
}
