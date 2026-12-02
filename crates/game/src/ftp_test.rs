//! The FTP test, as Allen and Coggan give it: twenty minutes of warm-up
//! (three of them spun fast), five minutes all out, ten easy, then twenty
//! minutes as hard as can be held, and ten to cool down: the FTP is 95 %
//! of those twenty minutes' power. Or, warmed up already, ten minutes easy
//! before the twenty. Ridden anywhere (`--fitness-test`), and from the
//! fitness page on the Col du Lurenberg (`listenbourg.rs`), a road that
//! climbs steadily for an hour; the trainer follows the grade as on any
//! road, nothing more is written to it. The phases go by the ride's clock;
//! the HUD says which, how long is left, what is asked and, during the
//! twenty minutes, their power so far.

use crate::i18n::t;
use crate::tr;
use crate::zones::Zones;

/// What a part of the test asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Riding easily, in zone 2.
    WarmUp,
    /// A minute spun fast, at 100 rpm.
    Spin,
    /// Five minutes all out.
    Hard,
    /// Easy, before the effort.
    Easy,
    /// The twenty minutes.
    Effort,
    CoolDown,
    /// Over.
    Done,
}

/// The whole test, and the one without its warm-up: each part and how
/// long it lasts, seconds.
const WHOLE: [(Phase, f64); 11] = [
    (Phase::WarmUp, 780.0),
    (Phase::Spin, 60.0),
    (Phase::WarmUp, 60.0),
    (Phase::Spin, 60.0),
    (Phase::WarmUp, 60.0),
    (Phase::Spin, 60.0),
    (Phase::WarmUp, 120.0),
    (Phase::Hard, 300.0),
    (Phase::Easy, 600.0),
    (Phase::Effort, 1200.0),
    (Phase::CoolDown, 600.0),
];
const SHORT: [(Phase, f64); 3] = [
    (Phase::Easy, 600.0),
    (Phase::Effort, 1200.0),
    (Phase::CoolDown, 600.0),
];
/// The FTP is this much of the twenty minutes' power.
pub const SHARE: f64 = 0.95;

/// What the test says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub ftp_w: u16,
    /// The twenty minutes' power.
    pub mean_w: u16,
    /// All of it from a trainer: legs, not keys nor power made up.
    pub real: bool,
    /// The ramp test's (`session.rs`): `mean_w` its best minute.
    pub ramp: bool,
}

#[derive(Debug, Clone)]
pub struct FtpTest {
    parts: &'static [(Phase, f64)],
    /// Where on the test's clock the ride's started (`--fitness-test-at`).
    from_s: f64,
    /// The twenty minutes so far: their work and their seconds.
    work_j: f64,
    effort_s: f64,
    real: bool,
    outcome: Option<Outcome>,
}

impl FtpTest {
    /// The whole test, or the one without its warm-up.
    pub fn new(whole: bool) -> Self {
        Self {
            parts: if whole { &WHOLE } else { &SHORT },
            from_s: 0.0,
            work_j: 0.0,
            effort_s: 0.0,
            real: true,
            outcome: None,
        }
    }

    /// The test as if `seconds` of it had gone by already (to look at a
    /// part of it).
    pub fn starting_at(mut self, seconds: f64) -> Self {
        self.from_s = seconds.max(0.0);
        self
    }

    /// How long it lasts, seconds.
    pub fn length_s(&self) -> f64 {
        self.parts.iter().map(|(_, s)| s).sum()
    }

    /// The part at `t` seconds of the test, and the seconds left of it.
    pub fn phase_at(&self, t: f64) -> (Phase, f64) {
        let mut end = 0.0;
        for (phase, seconds) in self.parts {
            end += seconds;
            if t < end {
                return (*phase, end - t);
            }
        }
        (Phase::Done, 0.0)
    }

    /// A frame of `dt` seconds of the ride at `elapsed_s` on its clock, at
    /// `power_w` from a trainer or not.
    pub fn step(&mut self, elapsed_s: f64, power_w: f32, trainer: bool, dt: f32) {
        let t = self.from_s + elapsed_s;
        match self.phase_at(t).0 {
            Phase::Effort => {
                self.work_j += f64::from(power_w) * f64::from(dt);
                self.effort_s += f64::from(dt);
                self.real &= trainer;
            }
            _ if self.effort_s > 0.0 && self.outcome.is_none() => {
                // The twenty minutes are over.
                let mean = self.work_j / self.effort_s;
                self.outcome = Some(Outcome {
                    ftp_w: (mean * SHARE).round() as u16,
                    mean_w: mean.round() as u16,
                    real: self.real,
                    ramp: false,
                });
            }
            _ => {}
        }
    }

    /// Whether it is over, cool-down and all, at `elapsed_s` on the
    /// ride's clock: its ride then ends, as a session's does.
    pub fn is_over(&self, elapsed_s: f64) -> bool {
        self.phase_at(self.from_s + elapsed_s).0 == Phase::Done
    }

    /// What the test says, once its twenty minutes are over.
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// What the HUD says of it at `elapsed_s` on the ride's clock, the
    /// watts asked from the rider's `zones` when known.
    pub fn words(&self, elapsed_s: f64, zones: Zones) -> String {
        let (phase, left) = self.phase_at(self.from_s + elapsed_s);
        let left = clock(left);
        let easy = |pct: (u32, u32)| match zones.ftp_w {
            Some(ftp) => tr!(
                "ftp_test.watts",
                from = pct.0 * u32::from(ftp) / 100,
                to = pct.1 * u32::from(ftp) / 100
            ),
            None => String::new(),
        };
        match phase {
            Phase::WarmUp => tr!("ftp_test.warm_up", left = left, watts = easy((56, 75))),
            Phase::Spin => tr!("ftp_test.spin", left = left),
            Phase::Hard => tr!("ftp_test.hard", left = left),
            Phase::Easy => tr!("ftp_test.easy", left = left, watts = easy((45, 55))),
            Phase::Effort => {
                let mean = if self.effort_s > 0.0 {
                    (self.work_j / self.effort_s).round()
                } else {
                    0.0
                };
                tr!("ftp_test.effort", left = left, mean = mean)
            }
            Phase::CoolDown => match self.outcome {
                Some(o) => tr!(
                    "ftp_test.cool_down",
                    left = left,
                    ftp = o.ftp_w,
                    mean = o.mean_w
                ),
                None => t("ftp_test.over").to_string(),
            },
            Phase::Done => match self.outcome {
                Some(o) => tr!("ftp_test.done", ftp = o.ftp_w),
                None => t("ftp_test.over").to_string(),
            },
        }
    }
}

/// Seconds as minutes and seconds: `12:05`.
fn clock(seconds: f64) -> String {
    let s = seconds.ceil().max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_the_test_go_by_the_clock() {
        let test = FtpTest::new(true);
        assert_eq!(test.length_s(), 3900.0);
        assert_eq!(test.phase_at(0.0), (Phase::WarmUp, 780.0));
        assert_eq!(test.phase_at(790.0).0, Phase::Spin);
        assert_eq!(test.phase_at(1250.0), (Phase::Hard, 250.0));
        assert_eq!(test.phase_at(2100.0).0, Phase::Effort);
        assert_eq!(test.phase_at(3900.0).0, Phase::Done);
        let short = FtpTest::new(false);
        assert_eq!(short.length_s(), 2400.0);
        assert_eq!(short.phase_at(600.0).0, Phase::Effort);
        assert_eq!(clock(725.2), "12:06");
        // Over once its cool-down is, from where it started.
        assert!(!short.is_over(2399.0));
        assert!(short.is_over(2400.0));
        assert!(FtpTest::new(true).starting_at(3800.0).is_over(100.0));
    }

    #[test]
    fn twenty_minutes_say_the_ftp_once_they_are_over() {
        let mut test = FtpTest::new(false);
        let mut t = 0.0;
        // Easy, then the twenty minutes at 280 W but a minute at 220.
        while t < 2000.0 {
            let power = match test.phase_at(t).0 {
                Phase::Effort if t < 660.0 => 220.0,
                Phase::Effort => 280.0,
                _ => 120.0,
            };
            test.step(t, power, true, 0.5);
            if t < 1790.0 {
                assert_eq!(test.outcome(), None);
            }
            t += 0.5;
        }
        // 19 minutes at 280 W and one at 220: 277 W, 95 % of it 263.
        let outcome = test.outcome().unwrap();
        assert_eq!(
            (outcome.mean_w, outcome.ftp_w, outcome.real),
            (277, 263, true)
        );
        let words = test.words(1900.0, Zones::default());
        assert!(words.contains("263"), "{words}");
        // Begun in the middle of it, to look at it; power made up says so.
        let mut later = FtpTest::new(false).starting_at(1700.0);
        for k in 0..400 {
            later.step(f64::from(k), 200.0, false, 1.0);
        }
        assert!(!later.outcome().unwrap().real);
        let zones = Zones {
            ftp_w: Some(250),
            max_heart_bpm: None,
        };
        assert!(FtpTest::new(true).words(10.0, zones).contains("140"));
    }
}
