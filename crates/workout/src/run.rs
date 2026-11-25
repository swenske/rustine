//! A session ridden: the seconds of a ride, one after the other, each
//! held against what the session asks then. The game runs it as the ride
//! goes, the server again on the ride's samples: the same seconds give
//! the same figures, to the last one (all of it in whole numbers).
//!
//! The session's clock goes on only while the rider pushes: a few
//! seconds freewheeling count once the pedals turn again, a longer stop
//! holds it (and the seconds freewheeling at the end of a ride never
//! count, as a journal leaves out a ride's last seconds standing). A
//! second of an effort is in its band when the power of the last three
//! seconds is within 5 % of the FTP or 8 % of the target, whichever is
//! wider; under it is fine everywhere but in an effort. The first seconds
//! of a step are not judged: the legs take them to get there. A step all
//! out is judged on its mean, a free step only on its time. The seconds
//! the trainer held the power asked (ERG) are counted apart, and judged
//! as the others: what the summary and a server make of them is theirs.

use std::collections::VecDeque;

use crate::model::{Cadence, Flat, Role, Target, Workout};

/// The first seconds of a step not judged, at most (a fifth of a short
/// step).
pub const GRACE_S: u32 = 3;
/// Seconds freewheeling the session's clock lets go by: more, it stops.
pub const COAST_S: usize = 3;
/// The power judged is the mean of this many seconds.
pub const WINDOW_S: usize = 3;

/// A second of a ride: its power and cadence, as a journal keeps them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tick {
    pub power_w: u16,
    pub cadence_rpm: u8,
}

/// What a step's seconds added up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tally {
    /// Its seconds ridden.
    pub ridden_s: u32,
    /// Of them, those held against its power, and those in its band.
    pub judged_s: u32,
    pub in_band_s: u32,
    /// The same for its cadence.
    pub cadence_judged_s: u32,
    pub cadence_ok_s: u32,
    /// Its work, joules, and its turns of the cranks a minute, added up.
    pub work_j: u64,
    pub cadence_sum: u64,
    /// The rider went on to the next step before its end.
    pub skipped: bool,
    /// Of its seconds ridden, those the trainer held the power of (ERG);
    /// of those judged, and of those in its band.
    pub erg_s: u32,
    pub judged_erg_s: u32,
    pub in_band_erg_s: u32,
}

/// Where the session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Now {
    /// The step it is in: as many as there are once it is over.
    pub step: usize,
    /// Its clock, seconds.
    pub elapsed_s: u32,
    /// What is left of the step, seconds.
    pub left_s: u32,
    /// Stopped: the rider stopped pushing for longer than [`COAST_S`].
    pub paused: bool,
}

/// How a session went, all in all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Score {
    /// Out of 100.
    pub score: u8,
    /// Of the seconds held against the power, those in their band,
    /// thousandths (none when no step asks a power).
    pub power_pm: Option<u16>,
    /// The same for the cadence.
    pub cadence_pm: Option<u16>,
    /// Of the session's seconds, those ridden, thousandths.
    pub completion_pm: u16,
    pub ridden_s: u32,
    pub length_s: u32,
    /// The work of the seconds ridden, joules.
    pub work_j: u64,
    /// Of the seconds ridden, those the trainer held the power of (ERG),
    /// thousandths.
    pub erg_pm: u16,
    /// The seconds held against a power on the road (the trainer not
    /// holding it), and of them those in their band.
    pub road_judged_s: u32,
    pub road_in_band_s: u32,
    /// The seconds of the efforts at the FTP or above (their target, an
    /// all-out step's floor) held in their band.
    pub hard_s: u32,
}

/// How many stars a score is worth: three from 90, two from 75, one from
/// 50.
pub fn stars(score: u8) -> u8 {
    match score {
        90.. => 3,
        75.. => 2,
        50.. => 1,
        _ => 0,
    }
}

/// What a line of the summary is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Label {
    /// A step of its own.
    Step(Role),
    /// A repetition `k` of `n` of an interval.
    Interval(u16, u16),
    /// Of a set of intervals.
    Set(u16, u16),
}

/// A line of the summary: a part of the session, or a repetition of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub label: Label,
    /// Its seconds, and those ridden.
    pub seconds: u32,
    pub ridden_s: u32,
    /// What its efforts asked on average, and what they got, watts (its
    /// steps all, where none is an effort); none where nothing was asked.
    pub target_w: Option<u16>,
    pub mean_w: Option<u16>,
    /// Of its seconds judged, those in their band, thousandths.
    pub in_band_pm: Option<u16>,
    /// The cadence it asked, and the mean of its seconds ridden.
    pub cadence: Option<(Cadence, u8)>,
    pub skipped: bool,
}

/// The first seconds of `step` not judged.
fn grace(seconds: u32) -> u32 {
    GRACE_S.min(seconds / 5)
}

/// Whether a mean of `mean_mw` milliwatts is in the band of `target`
/// thousandths of `ftp_w`; under it fine but for an effort.
fn in_band(mean_mw: u64, target: u16, ftp_w: u16, role: Role) -> bool {
    let target_mw = u64::from(ftp_w) * u64::from(target);
    let half = (u64::from(ftp_w) * 50).max(target_mw * 80 / 1000);
    mean_mw <= target_mw + half && (role != Role::Work || mean_mw + half >= target_mw)
}

#[derive(Debug, Clone)]
pub struct Runner {
    steps: Vec<Flat>,
    length_s: u32,
    ftp_w: u16,
    /// The session's clock, and the step it is in.
    at_s: u32,
    step: usize,
    /// Seconds freewheeling, to count once the pedals turn again, and
    /// whether the trainer held the power then.
    pending: Vec<(Tick, bool)>,
    paused: bool,
    /// The trainer holds the power asked (ERG).
    erg: bool,
    window: VecDeque<u16>,
    tallies: Vec<Tally>,
}

impl Runner {
    pub fn new(workout: &Workout, ftp_w: u16) -> Self {
        let steps = workout.steps();
        Self {
            length_s: steps.last().map_or(0, Flat::end_s),
            tallies: vec![Tally::default(); steps.len()],
            steps,
            ftp_w: ftp_w.max(1),
            at_s: 0,
            step: 0,
            pending: Vec::new(),
            paused: false,
            erg: false,
            window: VecDeque::with_capacity(WINDOW_S),
        }
    }

    /// The session as if `seconds` of it had gone by (to look at a part
    /// of it): what went before is not ridden.
    pub fn starting_at(mut self, seconds: u32) -> Self {
        self.at_s = seconds.min(self.length_s);
        self.step = self
            .steps
            .iter()
            .position(|f| f.end_s() > self.at_s)
            .unwrap_or(self.steps.len());
        self
    }

    pub fn steps(&self) -> &[Flat] {
        &self.steps
    }

    pub fn tallies(&self) -> &[Tally] {
        &self.tallies
    }

    pub fn ftp_w(&self) -> u16 {
        self.ftp_w
    }

    pub fn length_s(&self) -> u32 {
        self.length_s
    }

    /// Thousandths of the FTP, in watts.
    pub fn watts(&self, thousandths: u16) -> u16 {
        ((u32::from(self.ftp_w) * u32::from(thousandths) + 500) / 1000) as u16
    }

    pub fn is_over(&self) -> bool {
        self.step >= self.steps.len()
    }

    pub fn now(&self) -> Now {
        Now {
            step: self.step,
            elapsed_s: self.at_s,
            left_s: self
                .steps
                .get(self.step)
                .map_or(0, |f| f.end_s().saturating_sub(self.at_s)),
            paused: self.paused,
        }
    }

    /// What step `k` asks at the session's second `at_s`, watts: its band
    /// (no floor but in an effort), none for a free step.
    pub fn band_w(&self, k: usize, at_s: u32) -> Option<(u16, u16)> {
        let flat = self.steps.get(k)?;
        let target = flat.step.target_at(at_s.saturating_sub(flat.start_s))?;
        if let Target::Max { .. } = flat.step.target {
            return Some((self.watts(target), u16::MAX));
        }
        let target_mw = u64::from(self.ftp_w) * u64::from(target);
        let half = (u64::from(self.ftp_w) * 50).max(target_mw * 80 / 1000);
        let low = if flat.step.role == Role::Work {
            target_mw.saturating_sub(half)
        } else {
            0
        };
        let w = |mw: u64| ((mw + 500) / 1000).min(u64::from(u16::MAX)) as u16;
        Some((w(low), w(target_mw + half)))
    }

    /// From the next second on, the trainer holds the power asked (ERG),
    /// or no longer.
    pub fn erg(&mut self, on: bool) {
        self.erg = on;
    }

    pub fn in_erg(&self) -> bool {
        self.erg
    }

    /// A second of the ride.
    pub fn second(&mut self, tick: Tick) {
        if self.is_over() {
            return;
        }
        if tick.power_w > 0 {
            self.paused = false;
            for (coasting, erg) in std::mem::take(&mut self.pending) {
                self.commit(coasting, erg);
            }
            self.commit(tick, self.erg);
        } else if !self.paused {
            self.pending.push((tick, self.erg));
            if self.pending.len() > COAST_S {
                self.pending.clear();
                self.paused = true;
            }
        }
    }

    /// On to the next step, now: what is left of this one is not ridden.
    pub fn skip(&mut self) {
        if self.is_over() {
            return;
        }
        self.pending.clear();
        self.tallies[self.step].skipped = true;
        self.at_s = self.steps[self.step].end_s();
        self.step += 1;
    }

    fn commit(&mut self, tick: Tick, erg: bool) {
        let Some(flat) = self.steps.get(self.step).copied() else {
            return;
        };
        if self.window.len() == WINDOW_S {
            self.window.pop_front();
        }
        self.window.push_back(tick.power_w);
        let k = self.at_s - flat.start_s;
        let t = &mut self.tallies[self.step];
        t.ridden_s += 1;
        t.erg_s += u32::from(erg);
        t.work_j += u64::from(tick.power_w);
        t.cadence_sum += u64::from(tick.cadence_rpm);
        if k >= grace(flat.step.seconds) {
            match flat.step.target {
                Target::Power { .. } => {
                    t.judged_s += 1;
                    t.judged_erg_s += u32::from(erg);
                    let sum: u64 = self.window.iter().map(|w| u64::from(*w)).sum();
                    let mean_mw = sum * 1000 / self.window.len() as u64;
                    let target = flat.step.target_at(k).unwrap_or(0);
                    if in_band(mean_mw, target, self.ftp_w, flat.step.role) {
                        t.in_band_s += 1;
                        t.in_band_erg_s += u32::from(erg);
                    }
                }
                Target::Max { .. } => t.judged_s += 1,
                Target::Free => {}
            }
            if let Some(cadence) = flat.step.cadence {
                t.cadence_judged_s += 1;
                if cadence.holds(tick.cadence_rpm) {
                    t.cadence_ok_s += 1;
                }
            }
        }
        self.at_s += 1;
        if self.at_s >= flat.end_s() {
            self.step += 1;
        }
    }

    /// Of step `k`'s seconds judged, those in its band: all of an all-out
    /// step's when its mean held its floor.
    fn in_band_s(&self, k: usize) -> u32 {
        let t = &self.tallies[k];
        match self.steps[k].step.target {
            Target::Max { floor } => {
                let held = t.ridden_s > 0
                    && t.work_j * 1000
                        >= u64::from(self.ftp_w) * u64::from(floor) * u64::from(t.ridden_s);
                if held { t.judged_s } else { 0 }
            }
            _ => t.in_band_s,
        }
    }

    /// How the session went: its power held to the seconds it asked for,
    /// its cadence the same, and how much of it was ridden; out of 100,
    /// 60, 15 and 25 of it (the power's share the cadence's where none is
    /// asked, all of it the time's where nothing is).
    pub fn score(&self) -> Score {
        let (mut planned, mut ok, mut planned_cad, mut ok_cad) = (0u64, 0u64, 0u64, 0u64);
        let (mut ridden, mut work, mut erg) = (0u64, 0u64, 0u64);
        let (mut road_judged, mut road_in_band, mut hard) = (0u32, 0u32, 0u32);
        for (k, flat) in self.steps.iter().enumerate() {
            let span = u64::from(flat.step.seconds - grace(flat.step.seconds));
            if !matches!(flat.step.target, Target::Free) {
                planned += span;
            }
            if flat.step.cadence.is_some() {
                planned_cad += span;
            }
            let t = &self.tallies[k];
            ok += u64::from(self.in_band_s(k));
            ok_cad += u64::from(t.cadence_ok_s);
            ridden += u64::from(t.ridden_s);
            work += t.work_j;
            erg += u64::from(t.erg_s);
            if let Target::Power { .. } = flat.step.target {
                road_judged += t.judged_s - t.judged_erg_s;
                road_in_band += t.in_band_s - t.in_band_erg_s;
            }
            let floor = match flat.step.target {
                Target::Power { from, to } => from.min(to),
                Target::Max { floor } => floor,
                Target::Free => 0,
            };
            if flat.step.role == Role::Work && floor >= 1000 {
                hard += self.in_band_s(k);
            }
        }
        let length = u64::from(self.length_s.max(1));
        let (wp, wc, wt) = match (planned > 0, planned_cad > 0) {
            (true, true) => (60, 15, 25),
            (true, false) => (75, 0, 25),
            (false, true) => (0, 75, 25),
            (false, false) => (0, 0, 100),
        };
        let share = |got: u64, of: u64| (got.min(of) * 10_000).checked_div(of).unwrap_or(0);
        let points =
            wp * share(ok, planned) + wc * share(ok_cad, planned_cad) + wt * share(ridden, length);
        let thousandths = |got: u64, of: u64| (of > 0).then(|| (got.min(of) * 1000 / of) as u16);
        Score {
            score: ((points + 5_000) / 10_000).min(100) as u8,
            power_pm: thousandths(ok, planned),
            cadence_pm: thousandths(ok_cad, planned_cad),
            completion_pm: (ridden.min(length) * 1000 / length) as u16,
            ridden_s: ridden as u32,
            length_s: self.length_s,
            work_j: work,
            erg_pm: (erg * 1000).checked_div(ridden).unwrap_or(0) as u16,
            road_judged_s: road_judged,
            road_in_band_s: road_in_band,
            hard_s: hard,
        }
    }

    /// The summary, a line for each part of the session or repetition of
    /// one.
    pub fn rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        let mut k = 0;
        while k < self.steps.len() {
            let row = self.steps[k].row;
            let end = (k..self.steps.len())
                .find(|j| self.steps[*j].row != row)
                .unwrap_or(self.steps.len());
            rows.push(self.row(k..end));
            k = end;
        }
        rows
    }

    fn row(&self, range: std::ops::Range<usize>) -> Row {
        let steps = &self.steps[range.clone()];
        let first = steps[0];
        let label = match first.outer {
            Some((k, n)) if first.set => Label::Set(k, n),
            Some((k, n)) => Label::Interval(k, n),
            None => Label::Step(first.step.role),
        };
        // Its efforts, where it has some; else all its steps.
        let efforts = steps.iter().any(|f| f.step.role == Role::Work);
        let counted: Vec<usize> = range
            .clone()
            .filter(|j| !efforts || self.steps[*j].step.role == Role::Work)
            .filter(|j| !matches!(self.steps[*j].step.target, Target::Free))
            .collect();
        let (mut asked_mw, mut asked_s, mut work, mut ridden, mut judged, mut ok) =
            (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
        for j in &counted {
            let flat = &self.steps[*j];
            for s in 0..flat.step.seconds {
                asked_mw += u64::from(self.ftp_w) * u64::from(flat.step.target_at(s).unwrap_or(0));
            }
            asked_s += u64::from(flat.step.seconds);
            let t = &self.tallies[*j];
            work += t.work_j;
            ridden += u64::from(t.ridden_s);
            judged += u64::from(t.judged_s);
            ok += u64::from(self.in_band_s(*j));
        }
        let cadence = steps.iter().find_map(|f| f.step.cadence).map(|c| {
            let (sum, s) = range
                .clone()
                .filter(|j| self.steps[*j].step.cadence.is_some())
                .map(|j| &self.tallies[j])
                .fold((0u64, 0u64), |(sum, s), t| {
                    (sum + t.cadence_sum, s + u64::from(t.ridden_s))
                });
            (c, sum.checked_div(s).unwrap_or(0).min(255) as u8)
        });
        Row {
            label,
            seconds: steps.iter().map(|f| f.step.seconds).sum(),
            ridden_s: range.clone().map(|j| self.tallies[j].ridden_s).sum(),
            target_w: (asked_s > 0).then(|| ((asked_mw / asked_s + 500) / 1000) as u16),
            mean_w: (ridden > 0).then(|| (work / ridden).min(u64::from(u16::MAX)) as u16),
            in_band_pm: (judged > 0).then(|| (ok * 1000 / judged) as u16),
            cadence,
            skipped: range.clone().any(|j| self.tallies[j].skipped),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use crate::model::{Role, Workout, all_out, ramp, repeat, spun, steady};

    fn simple() -> Workout {
        Workout {
            parts: vec![
                ramp(60, Role::WarmUp, 50, 70),
                repeat(
                    2,
                    vec![steady(30, Role::Work, 120), steady(30, Role::Rest, 50)],
                ),
                steady(60, Role::CoolDown, 50),
            ],
        }
    }

    /// Rides `runner` to its end at what it asks.
    fn ride_it(runner: &mut Runner, rpm: u8) {
        while !runner.is_over() {
            let now = runner.now();
            let step = runner.steps()[now.step].step;
            let k = now.elapsed_s - runner.steps()[now.step].start_s;
            let watts = runner.watts(step.target_at(k).unwrap_or(600) + 10);
            runner.second(Tick {
                power_w: watts,
                cadence_rpm: step.cadence.map_or(rpm, |c| (c.low + c.high) / 2),
            });
        }
    }

    #[test]
    fn a_session_ridden_as_asked_scores_100() {
        for entry in catalogue::CATALOGUE {
            let mut runner = Runner::new(&entry.workout(), 250);
            ride_it(&mut runner, 90);
            let score = runner.score();
            assert_eq!(score.score, 100, "{}: {score:?}", entry.key);
            assert_eq!(score.completion_pm, 1000);
            assert_eq!(stars(score.score), 3);
        }
    }

    #[test]
    fn what_was_held_on_the_road_and_at_the_ftp_or_above() {
        // The road: every second judged, past each step's first three.
        let mut road = Runner::new(&simple(), 200);
        ride_it(&mut road, 90);
        let score = road.score();
        assert_eq!((score.road_judged_s, score.road_in_band_s), (222, 222));
        // The two efforts at 120 %.
        assert_eq!(score.hard_s, 54);
        assert_eq!(score.erg_pm, 0);
        // The power held by the trainer: none of it on the road, as hard.
        let mut held = Runner::new(&simple(), 200);
        held.erg(true);
        ride_it(&mut held, 90);
        let score = held.score();
        assert_eq!((score.road_judged_s, score.road_in_band_s), (0, 0));
        assert_eq!((score.hard_s, score.erg_pm), (54, 1000));
    }

    #[test]
    fn the_clock_waits_for_the_pedals() {
        let mut runner = Runner::new(&simple(), 200);
        let push = Tick {
            power_w: 120,
            cadence_rpm: 85,
        };
        let coast = Tick::default();
        for _ in 0..10 {
            runner.second(push);
        }
        assert_eq!(runner.now().elapsed_s, 10);
        // Three seconds freewheeling count once the pedals turn again.
        for _ in 0..3 {
            runner.second(coast);
        }
        assert_eq!(runner.now().elapsed_s, 10);
        runner.second(push);
        assert_eq!(runner.now().elapsed_s, 14);
        // A longer stop holds the clock.
        for _ in 0..20 {
            runner.second(coast);
        }
        assert!(runner.now().paused);
        runner.second(push);
        assert_eq!(runner.now().elapsed_s, 15);
        assert!(!runner.now().paused);
        // Freewheeling at the end never counts.
        let before = runner.score();
        runner.second(coast);
        runner.second(coast);
        assert_eq!(runner.score(), before);
    }

    #[test]
    fn efforts_are_held_to_their_band_and_rests_only_under_it() {
        let w = Workout {
            parts: vec![steady(60, Role::Work, 100), steady(60, Role::Rest, 50)],
        };
        let mut runner = Runner::new(&w, 200);
        // 10 % short of the effort: out of its band (5 % of the FTP, 8 %
        // of 200 W: 16 W).
        for _ in 0..60 {
            runner.second(Tick {
                power_w: 180,
                cadence_rpm: 90,
            });
        }
        // Resting easier than asked: fine.
        for _ in 0..60 {
            runner.second(Tick {
                power_w: 40,
                cadence_rpm: 90,
            });
        }
        let rows = runner.rows();
        assert_eq!(rows[0].in_band_pm, Some(0));
        assert_eq!(rows[1].in_band_pm, Some(1000));
        assert_eq!(rows[0].target_w, Some(200));
        assert_eq!(rows[0].mean_w, Some(180));
        // Half the power right, all of it ridden: 75 × ½ + 25.
        assert_eq!(runner.score().score, 63);
        assert_eq!(runner.band_w(0, 10), Some((184, 216)));
        assert_eq!(runner.band_w(1, 70), Some((0, 110)));
    }

    #[test]
    fn all_out_is_judged_on_its_mean_and_cadence_on_its_range() {
        let w = Workout {
            parts: vec![all_out(10, 150), spun(20, Role::Work, 60, 100)],
        };
        let mut runner = Runner::new(&w, 200);
        // 10 s: 400 then 250 W, a mean of 325: over 300.
        for k in 0..10 {
            runner.second(Tick {
                power_w: if k < 5 { 400 } else { 250 },
                cadence_rpm: 110,
            });
        }
        assert_eq!(runner.rows()[0].in_band_pm, Some(1000));
        // At the power, half of it at the cadence.
        for k in 0..20 {
            runner.second(Tick {
                power_w: 120,
                cadence_rpm: if k < 10 { 100 } else { 80 },
            });
        }
        let score = runner.score();
        assert_eq!(score.power_pm, Some(1000));
        // 3 seconds of grace: 7 of 17 at the cadence.
        assert_eq!(score.cadence_pm, Some(411));
        assert_eq!(runner.rows()[1].cadence.map(|c| c.1), Some(90));
        // Too weak a sprint holds nothing.
        let mut weak = Runner::new(&w, 200);
        for _ in 0..10 {
            weak.second(Tick {
                power_w: 250,
                cadence_rpm: 100,
            });
        }
        assert_eq!(weak.rows()[0].in_band_pm, Some(0));
    }

    #[test]
    fn a_step_skipped_is_not_ridden() {
        let mut runner = Runner::new(&simple(), 200);
        for _ in 0..20 {
            runner.second(Tick {
                power_w: 120,
                cadence_rpm: 90,
            });
        }
        runner.skip();
        assert_eq!(runner.now().step, 1);
        assert_eq!(runner.now().elapsed_s, 60);
        assert_eq!(runner.now().left_s, 30);
        let rows = runner.rows();
        assert!(rows[0].skipped);
        assert_eq!(rows[0].ridden_s, 20);
        // Skipping to the end ends it.
        for _ in 0..10 {
            runner.skip();
        }
        assert!(runner.is_over());
        assert_eq!(runner.score().completion_pm, 20 * 1000 / 240);
    }

    #[test]
    fn a_session_looked_at_from_its_middle() {
        let runner = Runner::new(&simple(), 200).starting_at(70);
        assert_eq!(runner.now().step, 1);
        assert_eq!(runner.now().left_s, 20);
        assert!(!runner.is_over());
        assert!(Runner::new(&simple(), 200).starting_at(9999).is_over());
    }
}
