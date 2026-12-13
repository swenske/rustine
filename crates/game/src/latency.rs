//! How long the trainer takes to change: measured on the trainer's page
//! of the settings, at the player's word (« Mesurer le retard »), so that
//! a ride sends it the road a little ahead (`config::Trainer::anticipation_ms`,
//! `trainer::ahead_m`), and the rider feels a slope where it is.
//!
//! The rider pedals on a flat road. At a moment nobody knows, after a few
//! seconds of pedalling, the trainer is asked a steep grade at once
//! ([`STEP_PCT`]), and the rider presses as soon as they feel it: the
//! time from the ask to the press is a try. Pressed too early, the wait
//! starts again; nothing pressed within [`MISSED_S`], the try is not
//! counted. After [`TRIES`] tries, the trainer's delay is their median
//! less the time a rider takes to press once they feel it
//! ([`REACTION_MS`]), offered to the rider, never taken by itself.
//!
//! Nothing here writes to a trainer: the game shell asks the grade this
//! says (`trainer::measuring`) only while the page is up, the trainer
//! driven and the settings' box ticked (`CLAUDE.md`, "Hardware safety").
//! What is drawn at random comes from the seed the shell gives.

/// The tries a measure takes.
pub const TRIES: usize = 4;
/// The grade felt at once, percent: steep enough to be felt at any gear.
pub const STEP_PCT: f32 = 8.0;
/// The seconds of pedalling before the grade comes, drawn between these.
const CALM_S: (f64, f64) = (4.0, 9.0);
/// The seconds the grade waits for a press.
pub const MISSED_S: f64 = 6.0;
/// What a rider takes to press once they feel it, milliseconds: left out
/// of what is measured.
pub const REACTION_MS: u32 = 250;
/// The most a trainer's delay is said to be, milliseconds (the setting's
/// own most).
pub const MOST_MS: u32 = 3000;

/// Where a measure stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// The rider pedals on a flat road; the grade comes in so many
    /// seconds of pedalling.
    Calm { left_s: f64 },
    /// The grade was asked at that time: a press is waited for.
    Step { since: f64 },
    /// The tries are done.
    Done,
}

/// What the last press, or the lack of one, said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Said {
    Nothing,
    /// A try, so many milliseconds.
    Felt(u32),
    /// Pressed before the grade came.
    TooEarly,
    /// Nothing pressed while the grade was there.
    Missed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Calibration {
    seed: u64,
    pub phase: Phase,
    /// The tries, milliseconds from the ask to the press.
    pub tries: Vec<u32>,
    pub said: Said,
    /// The rider pedals: the wait goes on only then.
    pub pedalling: bool,
    last: Option<f64>,
}

impl Calibration {
    /// A measure, its waits drawn from `seed`.
    pub fn new(seed: u64) -> Self {
        let mut calibration = Self {
            seed: seed | 1,
            phase: Phase::Done,
            tries: Vec::new(),
            said: Said::Nothing,
            pedalling: false,
            last: None,
        };
        calibration.phase = calibration.calm();
        calibration
    }

    /// A wait of a few seconds, never the same.
    fn calm(&mut self) -> Phase {
        // xorshift64.
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        let share = (self.seed >> 11) as f64 / (1u64 << 53) as f64;
        Phase::Calm {
            left_s: CALM_S.0 + share * (CALM_S.1 - CALM_S.0),
        }
    }

    /// The measure at `now` seconds, the rider pedalling or not.
    pub fn step(&mut self, now: f64, pedalling: bool) {
        let dt = self.last.map_or(0.0, |last| (now - last).max(0.0));
        self.last = Some(now);
        self.pedalling = pedalling;
        match self.phase {
            Phase::Calm { left_s } if pedalling => {
                let left_s = left_s - dt;
                self.phase = if left_s <= 0.0 {
                    Phase::Step { since: now }
                } else {
                    Phase::Calm { left_s }
                };
            }
            Phase::Step { since } if now - since >= MISSED_S => {
                self.said = Said::Missed;
                self.phase = self.calm();
            }
            _ => {}
        }
    }

    /// The rider pressed, at `now` seconds.
    pub fn press(&mut self, now: f64) {
        // A wait drawn now counts from now.
        self.last = Some(now);
        match self.phase {
            Phase::Calm { .. } => {
                self.said = Said::TooEarly;
                self.phase = self.calm();
            }
            Phase::Step { since } => {
                let ms = ((now - since).max(0.0) * 1000.0).round() as u32;
                self.tries.push(ms);
                self.said = Said::Felt(ms);
                self.phase = if self.tries.len() >= TRIES {
                    Phase::Done
                } else {
                    self.calm()
                };
            }
            Phase::Done => {}
        }
    }

    /// The grade the trainer is asked now, percent: flat while the rider
    /// waits, steep once it came; none once the tries are done (the
    /// settings say it again).
    pub fn felt_pct(&self) -> Option<f32> {
        match self.phase {
            Phase::Calm { .. } => Some(0.0),
            Phase::Step { .. } => Some(STEP_PCT),
            Phase::Done => None,
        }
    }

    /// The trainer's delay the tries say, milliseconds, to the tenth of a
    /// second: their median, the rider's reaction left out.
    pub fn result_ms(&self) -> Option<u32> {
        if self.phase != Phase::Done || self.tries.is_empty() {
            return None;
        }
        let mut tries = self.tries.clone();
        tries.sort_unstable();
        let n = tries.len();
        let median = if n.is_multiple_of(2) {
            (tries[n / 2 - 1] + tries[n / 2]) / 2
        } else {
            tries[n / 2]
        };
        let ms = median.saturating_sub(REACTION_MS).min(MOST_MS);
        Some((ms + 50) / 100 * 100)
    }

    /// What a page shows of it: the same while the grade comes as before
    /// it, which the rider is not to see.
    pub fn shown(&self) -> (usize, Said, bool, bool) {
        (
            self.tries.len(),
            self.said,
            self.pedalling,
            self.phase == Phase::Done,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steps of a tenth of a second from `from`, pedalling, until the
    /// grade comes: when it came.
    fn until_the_step(c: &mut Calibration, mut now: f64) -> f64 {
        loop {
            c.step(now, true);
            if let Phase::Step { since } = c.phase {
                return since;
            }
            assert_eq!(c.felt_pct(), Some(0.0));
            now += 0.1;
            assert!(now < 1000.0, "the grade never came");
        }
    }

    #[test]
    fn the_grade_comes_unannounced_and_the_tries_say_the_trainer_s_delay() {
        let mut c = Calibration::new(42);
        let mut now = 0.0;
        let mut waits = Vec::new();
        for (k, delay) in [1.4, 1.1, 1.3, 2.5].into_iter().enumerate() {
            let came = until_the_step(&mut c, now);
            waits.push(came - now);
            assert_eq!(c.felt_pct(), Some(STEP_PCT));
            // Nothing a page shows tells the grade came.
            let before = c.shown();
            c.step(came + 0.5, true);
            assert_eq!(c.shown(), before);
            c.press(came + delay);
            assert_eq!(c.tries.len(), k + 1);
            assert_eq!(c.said, Said::Felt((delay * 1000.0f64).round() as u32));
            now = came + delay + 0.1;
        }
        // Between four and nine seconds, never twice the same.
        assert!(waits.iter().all(|w| (3.9..9.2).contains(w)), "{waits:?}");
        assert!(waits.windows(2).all(|w| (w[0] - w[1]).abs() > 1e-6));
        assert_eq!(c.phase, Phase::Done);
        assert_eq!(c.felt_pct(), None);
        // The median of 1.1, 1.3, 1.4, 2.5 s, 1.35 s, less the rider's
        // reaction: 1.1 s.
        assert_eq!(c.result_ms(), Some(1100));
    }

    #[test]
    fn too_early_missed_or_resting_counts_nothing() {
        let mut c = Calibration::new(7);
        // Not pedalling: the wait does not go on.
        for k in 0..200 {
            c.step(f64::from(k) * 0.1, false);
        }
        assert!(matches!(c.phase, Phase::Calm { .. }));
        assert!(!c.shown().2);
        // Pressed before it came: drawn again.
        let Phase::Calm { left_s } = c.phase else {
            unreachable!()
        };
        c.press(20.0);
        assert_eq!(c.said, Said::TooEarly);
        assert!(matches!(c.phase, Phase::Calm { left_s: l } if l != left_s));
        assert!(c.tries.is_empty());
        // Nothing pressed within six seconds: not counted, the trainer
        // flat again.
        let came = until_the_step(&mut c, 20.1);
        c.step(came + MISSED_S - 0.1, true);
        assert_eq!(c.felt_pct(), Some(STEP_PCT));
        c.step(came + MISSED_S, true);
        assert_eq!(c.said, Said::Missed);
        assert_eq!(c.felt_pct(), Some(0.0));
        assert!(c.tries.is_empty() && c.result_ms().is_none());
    }

    #[test]
    fn what_it_says_stays_within_what_a_setting_holds() {
        let mut quick = Calibration::new(1);
        let mut slow = Calibration::new(2);
        for (c, delay) in [(&mut quick, 0.15), (&mut slow, 5.0)] {
            let mut now = 0.0;
            for _ in 0..TRIES {
                let came = until_the_step(c, now);
                c.press(came + delay);
                now = came + delay + 0.1;
            }
        }
        // Quicker than a rider's reaction: none; slower than the most: the
        // most.
        assert_eq!(quick.result_ms(), Some(0));
        assert_eq!(slow.result_ms(), Some(MOST_MS));
    }
}
