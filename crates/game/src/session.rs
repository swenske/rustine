//! A session ridden (`rustine_workout`), as the ride goes: the seconds of
//! the ride held against it (`ride::Seconds`, counted as the journal
//! counts its own, so that the server finds what the game found), what
//! the HUD shows of it (its steps in the colours of their zones, where the
//! rider is, what is asked now and next), the beeps before a step
//! changes, and once over what it came to (`menus/session_done.rs`).
//! Ridden on any road: the trainer follows the road's grade as ever; or,
//! where the rider ticked ERG, it holds the power each step asks whatever
//! the cadence (`Session::hold`, `trainer::wish`), as long as the legs
//! turn (`rustine_hub::erg::Guard`), the Ride's shifters setting how hard
//! (a percent a press); not in a free step nor one all out, which are
//! ridden on the road. The ramp test (`catalogue::RAMP_TEST`) ends its
//! steps once the legs cannot hold one (`Ramp`), and says the FTP its
//! best minute makes, as the FTP test does.

use rustine_hub::erg::{DROP_RPM, ENGAGE_RPM, Guard, Hold, RESUME_RPM};
use rustine_workout::model::{Flat, Role, Target};
use rustine_workout::run::{Label, Row, Score};
use rustine_workout::{Runner, WorkoutRun, catalogue};

use crate::i18n::t;
use crate::ride::{RideSession, Seconds, second_of};
use crate::tr;
use crate::workouts;
use crate::zones::POWER_TOPS;

/// What the shell is to sound now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// So many seconds before the next step asks something else.
    Count(u32),
    /// A step starts.
    Go,
    /// The session is over.
    Done,
}

/// The zone of a target, thousandths of the FTP: 1 to 7, as the HUD's.
pub fn zone_of(thousandths: u16) -> u8 {
    let above = POWER_TOPS
        .iter()
        .filter(|top| u32::from(thousandths) > **top * 10)
        .count();
    1 + above as u8
}

/// A step drawn on the HUD's strip: from and to along the session (0 to
/// 1), how high it starts and ends (0 to 1 of the strip), its zone (none:
/// free).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub from: f32,
    pub to: f32,
    pub start: f32,
    pub end: f32,
    pub zone: Option<u8>,
}

/// The steps of a session as blocks: their heights to the highest target,
/// or the FTP, whichever is higher.
pub fn blocks(steps: &[Flat]) -> Vec<Block> {
    let length = steps.last().map_or(1, Flat::end_s).max(1) as f32;
    let top = steps
        .iter()
        .filter_map(|f| f.step.peak())
        .max()
        .unwrap_or(1000)
        .max(1000) as f32;
    steps
        .iter()
        .map(|f| {
            let (start, end, zone) = match f.step.target {
                Target::Power { from, to } => (
                    f32::from(from) / top,
                    f32::from(to) / top,
                    Some(zone_of(from.max(to))),
                ),
                Target::Max { floor } => (1.0, 1.0, Some(zone_of(floor).max(6))),
                Target::Free => (0.3, 0.3, None),
            };
            Block {
                from: f.start_s as f32 / length,
                to: f.end_s() as f32 / length,
                start,
                end,
                zone,
            }
        })
        .collect()
}

/// Seconds as minutes and seconds: `12:05`; an hour or more, `1:02:05`.
pub fn clock(seconds: u32) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// What a step is, in words.
pub fn role_words(role: Role) -> &'static str {
    match role {
        Role::WarmUp => t("session.warm_up"),
        Role::Work => t("session.work"),
        Role::Rest => t("session.rest"),
        Role::CoolDown => t("session.cool_down"),
    }
}

/// What a line of the summary is, in words.
pub fn label_words(label: Label) -> String {
    match label {
        Label::Step(role) => role_words(role).to_string(),
        Label::Interval(k, n) => tr!("session.interval", k = k, n = n),
        Label::Set(k, n) => tr!("session.set", k = k, n = n),
    }
}

/// What ERG does, in words, for the Training tab.
pub fn erg_hint() -> String {
    tr!(
        "training.erg_hint",
        low = DROP_RPM as u32,
        high = RESUME_RPM as u32
    )
}

/// What a step asks, in words: watts, a ramp of them, all out, as the
/// rider likes.
fn asked(runner: &Runner, flat: &Flat, at_s: u32) -> String {
    match flat.step.target {
        Target::Power { from, to } if from != to && at_s <= flat.start_s => tr!(
            "session.ramp",
            from = runner.watts(from),
            to = runner.watts(to)
        ),
        Target::Power { .. } => {
            let k = at_s.saturating_sub(flat.start_s);
            tr!(
                "session.watts",
                watts = runner.watts(flat.step.target_at(k).unwrap_or(0))
            )
        }
        Target::Max { floor } => tr!("session.all_out", watts = runner.watts(floor)),
        Target::Free => t("session.free").to_string(),
    }
}

/// Where a step stands in its session, in words: `Intervalle 3/4 ·
/// Effort`, `Série 2/3 · 7/13 · Effort`.
fn where_words(flat: &Flat) -> String {
    let role = role_words(flat.step.role);
    let outer = flat.outer.map(|(k, n)| {
        if flat.set {
            tr!("session.set", k = k, n = n)
        } else {
            tr!("session.interval", k = k, n = n)
        }
    });
    let inner = flat
        .inner
        .map(|(k, n)| tr!("session.repetition", k = k, n = n));
    [outer, inner, Some(role.to_string())]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// What the HUD shows of the session.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    /// The session's name.
    pub name: String,
    pub blocks: Vec<Block>,
    /// Where the session is, 0 to 1.
    pub here: f32,
    /// Where the step is in the session, what it asks now, and whether
    /// the power of the last seconds holds it (none: nothing asked).
    pub step: String,
    pub target: String,
    pub zone: Option<u8>,
    pub held: Option<bool>,
    /// What is left of it.
    pub left: String,
    /// The step after it.
    pub next: Option<String>,
    /// The cadence it asks, and whether the legs turn at it.
    pub cadence: Option<(String, bool)>,
    /// The seconds before the next step, the last three.
    pub count: Option<u32>,
    /// Over, or stopped: what to say instead.
    pub note: Option<String>,
    /// Ridden in ERG: what the trainer does, and whether it holds the
    /// power (none: a step ridden on the road).
    pub erg: Option<(String, Option<bool>)>,
}

/// A second of the ramp test (`effort`: in one of its steps, which asks
/// `target_w`): its best minute so far, and whether the legs gave up, the
/// steps left then to leave.
fn ramp_second(
    ramp: &mut Ramp,
    runner: &Runner,
    effort: bool,
    target_w: Option<u16>,
    power_w: u16,
    ride: &RideSession,
) {
    if ramp.over || !effort {
        return;
    }
    ramp.real &= ride.source == crate::ride::PowerSource::Trainer;
    if ramp.last.len() == MINUTE_S {
        ramp.last.pop_front();
    }
    ramp.last.push_back(power_w);
    if ramp.last.len() == MINUTE_S {
        let mean = ramp.last.iter().map(|w| u32::from(*w)).sum::<u32>() / MINUTE_S as u32;
        ramp.best_w = ramp.best_w.max(mean as u16);
    }
    let recent: Vec<u32> = ramp
        .last
        .iter()
        .rev()
        .take(RAMP_GIVES_S)
        .map(|w| u32::from(*w))
        .collect();
    let gave_up = recent.len() == RAMP_GIVES_S
        && target_w.is_some_and(|target| {
            recent.iter().sum::<u32>() * 100
                < u32::from(target) * RAMP_GIVES_PCT * RAMP_GIVES_S as u32
        });
    let now = runner.now();
    let steps = runner.steps();
    let in_effort = steps
        .get(now.step)
        .is_some_and(|f| f.step.role == Role::Work);
    if gave_up || !in_effort {
        ramp.over = true;
        // Its efforts left, to the cool-down.
        ramp.skips = steps[now.step.min(steps.len())..]
            .iter()
            .take_while(|f| f.step.role == Role::Work)
            .count() as u32;
    }
}

/// What a session came to, for its summary.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub key: String,
    pub name: String,
    pub ftp_w: u16,
    pub score: Score,
    pub stars: u8,
    pub rows: Vec<Row>,
    pub blocks: Vec<Block>,
    /// The power the rider gave along the session, each from 0 to 1 of
    /// the strip's height, as many as there are points.
    pub power: Vec<f32>,
    /// Seconds ridden in each zone of power, 1 to 7.
    pub zones_s: [u32; 7],
}

/// A press of the shifters in ERG moves the power held so much, percent…
pub const BIAS_STEP_PCT: i32 = 1;
/// …up to so much either way.
pub const BIAS_MAX_PCT: i32 = 20;
/// The most a session ever asks the trainer to hold, times the FTP.
const ERG_MAX_FTP: u32 = 2;

/// The ramp test's steps end once the power of the last seconds is under
/// this share of the step's, percent…
const RAMP_GIVES_PCT: u32 = 85;
/// …over so many seconds.
const RAMP_GIVES_S: usize = 10;
/// The best minute, seconds.
const MINUTE_S: usize = 60;

/// How the ramp test goes: the power of its last minute, the best one,
/// whether it is over, all from a trainer, and the steps it leaves.
#[derive(Debug, Clone, Default)]
struct Ramp {
    last: std::collections::VecDeque<u16>,
    best_w: u16,
    over: bool,
    real: bool,
    skips: u32,
}

impl Ramp {
    fn new() -> Self {
        Self {
            real: true,
            ..Self::default()
        }
    }
}

/// A session ridden in ERG: what keeps the legs turning, how hard the
/// rider set it, what was last asked.
#[derive(Debug, Clone)]
struct Erg {
    guard: Guard,
    bias_pct: i32,
    hold: Hold,
    /// The step asked a power then (else, it is ridden on the road).
    wanted: bool,
    /// The trainer was driven then.
    driven: bool,
}

/// A session ridden.
#[derive(Debug, Clone)]
pub struct Session {
    run: WorkoutRun,
    runner: Runner,
    seconds: Seconds,
    name: String,
    /// The power of each second judged, and where on the session's clock
    /// it was given.
    trace: Vec<(u32, u16)>,
    cue: Option<Cue>,
    erg: Option<Erg>,
    /// The ramp test's.
    ramp: Option<Ramp>,
    /// When the player first asked to go on to the next step, the
    /// game's seconds: a second press within [`SKIP_CONFIRM_S`] does it.
    skip_asked: Option<f64>,
}

/// How long a first press on to the next step waits for the second,
/// seconds: one press by mistake on the Ride's pad left steps out.
pub const SKIP_CONFIRM_S: f64 = 3.0;

impl Session {
    /// The catalogue's session `key`, at `ftp_w`; none for a key that is
    /// not in it.
    pub fn of(key: &str, ftp_w: u16) -> Option<Self> {
        let entry = catalogue::find(key)?;
        let (low, high) = rustine_workout::FTP_RANGE;
        let run = WorkoutRun {
            key: entry.key.to_string(),
            version: entry.version,
            ftp_w: ftp_w.clamp(low, high),
            workout: entry.workout(),
            skips: Vec::new(),
            erg: Vec::new(),
        };
        Some(Self {
            runner: Runner::new(&run.workout, run.ftp_w),
            run,
            seconds: Seconds::default(),
            name: workouts::name(entry.key).to_string(),
            trace: Vec::new(),
            cue: None,
            erg: None,
            ramp: (entry.key == catalogue::RAMP_TEST).then(Ramp::new),
            skip_asked: None,
        })
    }

    /// One of the player's own sessions (`workouts::Own`), `name`d, at
    /// `ftp_w`; none for one that cannot be ridden.
    pub fn own(name: &str, workout: rustine_workout::Workout, ftp_w: u16) -> Option<Self> {
        workout.check().ok()?;
        let (low, high) = rustine_workout::FTP_RANGE;
        let run = WorkoutRun {
            key: String::new(),
            version: 0,
            ftp_w: ftp_w.clamp(low, high),
            workout,
            skips: Vec::new(),
            erg: Vec::new(),
        };
        Some(Self {
            runner: Runner::new(&run.workout, run.ftp_w),
            run,
            seconds: Seconds::default(),
            name: name.to_string(),
            trace: Vec::new(),
            cue: None,
            erg: None,
            ramp: None,
            skip_asked: None,
        })
    }

    /// The same ridden in ERG: the trainer holds the power each step
    /// asks; taken up from the road over three seconds where it rises by
    /// more than a fifth of the FTP, a step's change at once.
    pub fn in_erg(mut self) -> Self {
        self.erg = Some(Erg {
            guard: Guard::new(self.run.ftp_w / 5).at_once(),
            bias_pct: 0,
            hold: Hold::Road { stalled: false },
            wanted: false,
            driven: false,
        });
        self
    }

    /// Whether it is ridden in ERG.
    pub fn erg(&self) -> bool {
        self.erg.is_some()
    }

    /// Whether the trainer is holding its power now.
    pub fn holding(&self) -> bool {
        matches!(
            self.erg,
            Some(Erg {
                hold: Hold::Power(_),
                ..
            })
        )
    }

    /// How hard the rider set it, percent of what is asked.
    pub fn bias_pct(&self) -> i32 {
        self.erg.as_ref().map_or(0, |erg| erg.bias_pct)
    }

    /// The shifters pressed `by` times, harder (or easier, below zero),
    /// while the trainer holds the power.
    pub fn bias(&mut self, by: i32) {
        if let Some(erg) = &mut self.erg {
            erg.bias_pct = (erg.bias_pct + by * BIAS_STEP_PCT).clamp(-BIAS_MAX_PCT, BIAS_MAX_PCT);
        }
    }

    /// The power the trainer is to hold now, watts: the step's, as the
    /// rider set it, never more than twice the FTP; none in a free step, a
    /// step all out, or once the session is over.
    fn erg_wanted(&self) -> Option<u16> {
        let erg = self.erg.as_ref()?;
        let now = self.runner.now();
        let flat = self.runner.steps().get(now.step)?;
        let Target::Power { .. } = flat.step.target else {
            return None;
        };
        let asked = flat
            .step
            .target_at(now.elapsed_s.saturating_sub(flat.start_s))?;
        let watts = i64::from(self.runner.watts(asked)) * i64::from(100 + erg.bias_pct) / 100;
        let most = i64::from(self.run.ftp_w) * i64::from(ERG_MAX_FTP);
        Some(watts.clamp(0, most) as u16)
    }

    /// What the trainer is to do now, in a session ridden in ERG (none:
    /// not one, or once it is over: the trainer is then as the settings
    /// say), the legs at `cadence_rpm`, the trainer driven or not
    /// (`driven`: the feed drives it), at `now_s` on any clock.
    pub fn hold(&mut self, cadence_rpm: Option<f32>, driven: bool, now_s: f64) -> Option<Hold> {
        let wanted = self.erg_wanted();
        let over = self.runner.is_over();
        let erg = self.erg.as_mut()?;
        if over {
            erg.hold = Hold::Road { stalled: false };
            erg.wanted = false;
            return None;
        }
        erg.hold = erg
            .guard
            .hold(wanted.filter(|_| driven), cadence_rpm, now_s);
        erg.wanted = wanted.is_some();
        erg.driven = driven;
        Some(erg.hold)
    }

    /// Whether the trainer holding the power changed, as the session
    /// counts its seconds: the change, to say in the journal between the
    /// same seconds.
    pub fn erg_changed(&mut self) -> Option<bool> {
        let holding = self.holding();
        (holding != self.runner.in_erg()).then(|| {
            self.runner.erg(holding);
            holding
        })
    }

    /// The session as if `seconds` of it had gone by (to look at a part
    /// of it).
    pub fn starting_at(mut self, seconds: u32) -> Self {
        self.runner = self.runner.starting_at(seconds);
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn key(&self) -> &str {
        &self.run.key
    }

    /// What the journal's first line says of it.
    pub fn run(&self) -> WorkoutRun {
        self.run.clone()
    }

    pub fn is_over(&self) -> bool {
        self.runner.is_over()
    }

    /// Whether the rider rode any of it.
    pub fn ridden(&self) -> bool {
        self.runner.tallies().iter().any(|t| t.ridden_s > 0)
    }

    /// A frame of the ride: the second that has gone by, if one has.
    pub fn step(&mut self, ride: &RideSession) {
        if self.seconds.tick(ride).is_none() {
            return;
        }
        let before = self.runner.now();
        let tick = second_of(ride);
        let asked = self.runner.band_w(before.step, before.elapsed_s);
        let effort = self
            .runner
            .steps()
            .get(before.step)
            .is_some_and(|f| f.step.role == Role::Work);
        self.runner.second(tick);
        let now = self.runner.now();
        if now.elapsed_s > before.elapsed_s {
            self.trace.push((now.elapsed_s - 1, tick.power_w));
        }
        if let Some(ramp) = &mut self.ramp {
            let target_w = asked.map(|(low, high)| ((u32::from(low) + u32::from(high)) / 2) as u16);
            ramp_second(ramp, &self.runner, effort, target_w, tick.power_w, ride);
        }
        if now.step != before.step {
            self.cue = Some(if self.runner.is_over() {
                Cue::Done
            } else {
                Cue::Go
            });
        } else if now.elapsed_s != before.elapsed_s
            && (1..=3).contains(&now.left_s)
            && self.changes_after(now.step)
        {
            self.cue = Some(Cue::Count(now.left_s));
        }
    }

    /// The steps the session leaves by itself (the ramp test's, once the
    /// legs gave up), to leave as the rider's are, once.
    pub fn take_skips(&mut self) -> u32 {
        self.ramp
            .as_mut()
            .map_or(0, |ramp| std::mem::take(&mut ramp.skips))
    }

    /// What the ramp test says, once over: its best minute, and the FTP
    /// it makes.
    pub fn ramp_outcome(&self) -> Option<crate::ftp_test::Outcome> {
        let ramp = self
            .ramp
            .as_ref()
            .filter(|ramp| ramp.over && ramp.best_w > 0)?;
        Some(crate::ftp_test::Outcome {
            ftp_w: (u32::from(ramp.best_w) * catalogue::RAMP_FTP_PCT / 100) as u16,
            mean_w: ramp.best_w,
            real: ramp.real,
            ramp: true,
        })
    }

    /// Whether the step after `k` asks something else than `k`.
    fn changes_after(&self, k: usize) -> bool {
        let steps = self.runner.steps();
        match (steps.get(k), steps.get(k + 1)) {
            (Some(this), Some(next)) => {
                let end = this.step.target_at(this.step.seconds.saturating_sub(1));
                next.step.target_at(0) != end || this.step.cadence != next.step.cadence
            }
            (Some(_), None) => true,
            _ => false,
        }
    }

    /// The player asks to go on to the next step, `now_s` on the game's
    /// clock: a first press is told on the strip and waits; the second,
    /// within [`SKIP_CONFIRM_S`], goes on. Whether it went on.
    pub fn ask_skip(&mut self, now_s: f64) -> bool {
        if self.runner.is_over() {
            return false;
        }
        match self.skip_asked {
            Some(at) if now_s - at <= SKIP_CONFIRM_S => {
                self.skip_asked = None;
                self.skip();
                true
            }
            _ => {
                self.skip_asked = Some(now_s);
                false
            }
        }
    }

    /// A first press left without its second, `now_s`: forgotten.
    pub fn forget_skip(&mut self, now_s: f64) {
        if self
            .skip_asked
            .is_some_and(|at| now_s - at > SKIP_CONFIRM_S)
        {
            self.skip_asked = None;
        }
    }

    /// On to the next step now.
    pub fn skip(&mut self) {
        if self.runner.is_over() {
            return;
        }
        self.runner.skip();
        self.cue = Some(if self.runner.is_over() {
            Cue::Done
        } else {
            Cue::Go
        });
    }

    /// What to sound, once.
    pub fn take_cue(&mut self) -> Option<Cue> {
        self.cue.take()
    }

    /// What the HUD shows of it, the power of the last seconds
    /// `power_smooth_w` and the legs at `cadence_rpm`.
    pub fn strip(&self, power_smooth_w: f32, cadence_rpm: f32) -> Strip {
        let runner = &self.runner;
        let now = runner.now();
        let steps = runner.steps();
        let length = runner.length_s().max(1);
        let mut strip = Strip {
            name: self.name.clone(),
            blocks: blocks(steps),
            here: (now.elapsed_s as f32 / length as f32).min(1.0),
            step: String::new(),
            target: String::new(),
            zone: None,
            held: None,
            left: clock(now.left_s),
            next: None,
            cadence: None,
            count: None,
            note: None,
            erg: self.erg_words(),
        };
        let Some(flat) = steps.get(now.step) else {
            strip.note = Some(t("session.over").to_string());
            strip.left = clock(0);
            strip.erg = None;
            return strip;
        };
        strip.step = where_words(flat);
        strip.target = asked(runner, flat, now.elapsed_s);
        strip.zone = flat.step.peak().map(zone_of);
        strip.held = runner.band_w(now.step, now.elapsed_s).map(|(low, high)| {
            let w = power_smooth_w.max(0.0);
            w >= f32::from(low) && w <= f32::from(high)
        });
        if let Target::Max { .. } = flat.step.target {
            strip.held = None;
        }
        strip.cadence = flat.step.cadence.map(|c| {
            let rpm = cadence_rpm.round();
            (
                tr!("session.cadence", low = c.low, high = c.high),
                rpm >= f32::from(c.low) && rpm <= f32::from(c.high),
            )
        });
        strip.next = steps.get(now.step + 1).map(|next| {
            tr!(
                "session.next",
                what = role_words(next.step.role),
                time = clock(next.step.seconds),
                target = asked(runner, next, next.start_s)
            )
        });
        if (1..=3).contains(&now.left_s) && self.changes_after(now.step) {
            strip.count = Some(now.left_s);
        }
        if now.paused {
            strip.note = Some(t("session.paused").to_string());
        }
        if self.skip_asked.is_some() {
            strip.note = Some(t("session.skip_again").to_string());
        }
        if let Some(outcome) = self.ramp_outcome() {
            strip.note = Some(tr!("session.ramp_over", watts = outcome.mean_w));
        }
        strip
    }

    /// What the HUD says of the trainer holding the power.
    fn erg_words(&self) -> Option<(String, Option<bool>)> {
        let erg = self.erg.as_ref()?;
        Some(match erg.hold {
            Hold::Power(_) if erg.bias_pct == 0 => (t("session.erg").to_string(), Some(true)),
            Hold::Power(_) => (
                tr!("session.erg_bias", bias = format!("{:+}", erg.bias_pct)),
                Some(true),
            ),
            Hold::Road { stalled: true } => (
                tr!("session.erg_stalled", rpm = RESUME_RPM as u32),
                Some(false),
            ),
            Hold::Road { .. } if erg.wanted && !erg.driven => {
                (t("session.erg_trainer").to_string(), Some(false))
            }
            Hold::Road { .. } if erg.wanted => (
                tr!("session.erg_waiting", rpm = ENGAGE_RPM as u32),
                Some(false),
            ),
            Hold::Road { .. } => (t("session.erg_road").to_string(), None),
        })
    }

    /// What it came to.
    pub fn done(&self) -> Done {
        const POINTS: usize = 360;
        let runner = &self.runner;
        let score = runner.score();
        let blocks = blocks(runner.steps());
        let length = runner.length_s().max(1);
        let top = runner
            .steps()
            .iter()
            .filter_map(|f| f.step.peak())
            .max()
            .unwrap_or(1000)
            .max(1000);
        let top_w = f32::from(runner.watts(top)).max(1.0);
        // The power in buckets along the session's clock.
        let mut sums = vec![(0u64, 0u32); POINTS];
        let mut zones_s = [0u32; 7];
        for (at, w) in &self.trace {
            let k = (*at as usize * POINTS / length as usize).min(POINTS - 1);
            sums[k].0 += u64::from(*w);
            sums[k].1 += 1;
            let pm = (u32::from(*w) * 1000 / u32::from(runner.ftp_w())).min(u32::from(u16::MAX));
            zones_s[usize::from(zone_of(pm as u16) - 1)] += 1;
        }
        let mut power = Vec::with_capacity(POINTS);
        let mut last = 0.0;
        for (sum, n) in sums {
            if n > 0 {
                last = (sum as f32 / n as f32 / top_w).min(1.2);
            }
            power.push(last);
        }
        Done {
            key: self.run.key.clone(),
            name: self.name.clone(),
            ftp_w: runner.ftp_w(),
            stars: rustine_workout::run::stars(score.score),
            score,
            rows: runner.rows(),
            blocks,
            power,
            zones_s,
        }
    }
}

/// A session ridden nearly as asked, a little short of its last
/// efforts, for a look at its summary (`--preview session-done`).
pub fn preview() -> Done {
    let mut session = Session::of("seiler_4x8", 250).expect("in the catalogue");
    let mut ride = RideSession {
        source: crate::ride::PowerSource::Trainer,
        cadence_rpm: 91.0,
        ..RideSession::default()
    };
    ride.motion.speed_mps = 9.0;
    let mut k = 0u32;
    while !session.is_over() {
        let now = session.runner.now();
        let flat = session.runner.steps()[now.step];
        let asked = flat
            .step
            .target_at(now.elapsed_s - flat.start_s)
            .map_or(150, |pm| session.runner.watts(pm));
        // A little up and down, and the last interval a little short.
        let wobble = [0.97, 1.02, 1.0, 1.04, 0.99][k as usize % 5];
        let tired = if now.elapsed_s > 2700 && flat.step.role == Role::Work {
            0.9
        } else {
            1.0
        };
        ride.power_w = f32::from(asked) * wobble * tired;
        ride.motion.elapsed_s += 1.0;
        ride.motion.distance_m += 9.0;
        session.step(&ride);
        k += 1;
    }
    session.done()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ride::PowerSource;

    /// A ride of `seconds` at `watts`, a frame a quarter of a second.
    fn ride(session: &mut Session, ride: &mut RideSession, seconds: u32, watts: f32) {
        ride.power_w = watts;
        ride.cadence_rpm = 92.0;
        ride.source = PowerSource::Trainer;
        for _ in 0..seconds * 4 {
            ride.motion.elapsed_s += 0.25;
            ride.motion.speed_mps = 8.0;
            ride.motion.distance_m += 2.0;
            session.step(ride);
        }
    }

    #[test]
    fn a_session_goes_by_the_seconds_of_the_ride() {
        let mut session = Session::of("seiler_4x8", 250).unwrap();
        let mut r = RideSession::default();
        assert_eq!(session.key(), "seiler_4x8");
        assert!(!session.ridden());
        // The warm-up asks 125 to 188 W, 125 W at first.
        let strip = session.strip(130.0, 90.0);
        assert!(strip.step.contains("Échauffement"), "{}", strip.step);
        assert_eq!(strip.target, "125 → 188 W");
        assert_eq!(strip.held, Some(true));
        assert_eq!(strip.left, "15:00");
        ride(&mut session, &mut r, 897, 160.0);
        // The last seconds before the first interval: counted down.
        assert_eq!(session.strip(160.0, 90.0).count, Some(3));
        assert_eq!(session.take_cue(), Some(Cue::Count(3)));
        ride(&mut session, &mut r, 3, 160.0);
        assert_eq!(session.take_cue(), Some(Cue::Go));
        let strip = session.strip(160.0, 90.0);
        assert_eq!(strip.step, "Intervalle 1/4 · Effort");
        assert_eq!(strip.target, "263 W");
        assert_eq!(strip.held, Some(false), "160 W is short of 263");
        assert_eq!(strip.zone, Some(4), "105 %: the top of the threshold");
        assert!(strip.next.unwrap().contains("Récupération"));
        // On to the rest.
        session.skip();
        assert_eq!(session.take_cue(), Some(Cue::Go));
        assert!(session.strip(100.0, 90.0).step.contains("Récupération"));
        let done = session.done();
        assert_eq!(done.rows[0].ridden_s, 900);
        assert!(done.rows[1].skipped);
        assert_eq!(done.power.len(), 360);
        assert_eq!(done.zones_s.iter().sum::<u32>(), 900);
        assert!(done.stars <= 1);
        assert_eq!(label_words(done.rows[1].label), "Intervalle 1/4");
    }

    #[test]
    fn in_erg_the_trainer_holds_what_is_asked_while_the_legs_turn() {
        let mut session = Session::of("seiler_4x8", 250).unwrap().in_erg();
        let mut r = RideSession::default();
        assert!(session.erg());
        // Not driven yet: the road, and the HUD says why.
        assert_eq!(
            session.hold(Some(90.0), false, 0.0),
            Some(Hold::Road { stalled: false })
        );
        let (words, held) = session.strip(0.0, 90.0).erg.unwrap();
        assert_eq!(held, Some(false));
        assert!(words.contains("home trainer"), "{words}");
        // The warm-up's 125 W, taken up from the road over three seconds.
        assert_eq!(session.hold(Some(90.0), true, 1.0), Some(Hold::Power(75)));
        assert_eq!(session.hold(Some(90.0), true, 4.0), Some(Hold::Power(125)));
        assert_eq!(session.erg_changed(), Some(true));
        assert_eq!(session.erg_changed(), None);
        assert_eq!(
            session.strip(125.0, 90.0).erg.unwrap().0,
            "ERG · vitesses + / − : intensité"
        );
        // The shifters: a percent a press, 20 at most.
        session.bias(3);
        assert_eq!(session.hold(Some(90.0), true, 5.0), Some(Hold::Power(128)));
        assert_eq!(
            session.strip(128.0, 90.0).erg.unwrap().0,
            "ERG +3 % · vitesses + / − : intensité"
        );
        session.bias(-100);
        assert_eq!(session.bias_pct(), -BIAS_MAX_PCT);
        session.bias(BIAS_MAX_PCT);
        // Its seconds are counted as held.
        ride(&mut session, &mut r, 60, 125.0);
        // The legs slow down: let go, and said.
        session.hold(Some(30.0), true, 70.0);
        assert_eq!(
            session.hold(Some(30.0), true, 72.5),
            Some(Hold::Road { stalled: true })
        );
        assert_eq!(session.erg_changed(), Some(false));
        let (words, held) = session.strip(80.0, 30.0).erg.unwrap();
        assert!(words.contains("65"), "{words}");
        assert_eq!(held, Some(false));
        ride(&mut session, &mut r, 60, 125.0);
        let score = session.done().score;
        assert_eq!(score.erg_pm, 500, "a minute of two held");
        // Over: the trainer is as the settings say again.
        while !session.is_over() {
            session.skip();
        }
        assert_eq!(session.hold(Some(90.0), true, 200.0), None);
        assert_eq!(session.erg_changed(), None);
        assert!(session.strip(0.0, 90.0).erg.is_none());
        // A step all out is ridden on the road.
        let mut tabata = Session::of("tabata", 250).unwrap().in_erg();
        let mut r = RideSession::default();
        ride(&mut tabata, &mut r, 600, 125.0);
        while tabata.erg_wanted().is_some() {
            ride(&mut tabata, &mut r, 1, 400.0);
        }
        assert_eq!(
            tabata.hold(Some(90.0), true, 0.0),
            Some(Hold::Road { stalled: false })
        );
        assert_eq!(tabata.strip(400.0, 90.0).erg.unwrap().1, None);
        // Not in ERG: nothing asked.
        let mut plain = Session::of("seiler_4x8", 250).unwrap();
        assert_eq!(plain.hold(Some(90.0), true, 0.0), None);
        assert!(plain.strip(0.0, 90.0).erg.is_none());
    }

    #[test]
    fn the_ramp_test_ends_where_the_legs_give_up() {
        let mut test = Session::of("ramp_test", 250).unwrap();
        let mut r = RideSession {
            source: PowerSource::Trainer,
            cadence_rpm: 90.0,
            ..RideSession::default()
        };
        // Each minute held up to 320 W, then 200 W.
        let mut seconds = 0;
        while test.ramp_outcome().is_none() && seconds < 3000 {
            let now = test.runner.now();
            let asked = test
                .runner
                .band_w(now.step, now.elapsed_s)
                .map_or(120.0, |(low, high)| {
                    (f32::from(low) + f32::from(high)) / 2.0
                });
            r.power_w = if asked <= 320.0 { asked } else { 200.0 };
            for _ in 0..4 {
                r.motion.elapsed_s += 0.25;
                r.motion.speed_mps = 8.0;
                r.motion.distance_m += 2.0;
                test.step(&r);
            }
            seconds += 1;
        }
        let outcome = test.ramp_outcome().expect("over");
        assert_eq!((outcome.mean_w, outcome.ftp_w), (320, 240));
        assert!(outcome.ramp && outcome.real);
        // Its efforts left, to leave as the rider's: on to the cool-down.
        let left = test.take_skips();
        assert_eq!(left, 16);
        assert_eq!(test.take_skips(), 0, "once");
        for _ in 0..left {
            test.skip();
        }
        let now = test.runner.now();
        assert_eq!(test.runner.steps()[now.step].step.role, Role::CoolDown);
        assert!(test.strip(150.0, 90.0).note.unwrap().contains("320"));
        // Not a ramp test: nothing of the sort.
        let plain = Session::of("seiler_4x8", 250).unwrap();
        assert_eq!(plain.ramp_outcome(), None);
    }

    #[test]
    fn blocks_are_as_high_as_their_targets() {
        let entry = catalogue::find("tabata").unwrap();
        let steps = entry.workout().steps();
        let b = blocks(&steps);
        assert_eq!(b.len(), steps.len());
        assert_eq!(b[0].from, 0.0);
        assert!((b.last().unwrap().to - 1.0).abs() < 1e-6);
        // All out: as high as the strip, in the colours of the sprints.
        let out = b.iter().find(|b| b.start == 1.0).unwrap();
        assert_eq!(out.zone, Some(6));
        assert_eq!(zone_of(500), 1);
        assert_eq!(zone_of(900), 3);
        assert_eq!(zone_of(1050), 4);
        assert_eq!(zone_of(1051), 5);
        assert_eq!(clock(65), "1:05");
        assert_eq!(clock(3725), "1:02:05");
    }

    #[test]
    fn going_on_to_the_next_step_takes_a_second_press() {
        let mut session = Session::of(catalogue::RAMP_TEST, 250).expect("the ramp test");
        let first = session.runner.now().step;
        // One press: asked again, nothing left out.
        assert!(!session.ask_skip(10.0));
        assert_eq!(session.runner.now().step, first);
        assert_eq!(
            session.strip(0.0, 0.0).note.as_deref(),
            Some(t("session.skip_again"))
        );
        // Too late: forgotten, and a press asks again.
        session.forget_skip(14.0);
        assert_eq!(session.strip(0.0, 0.0).note, None);
        assert!(!session.ask_skip(20.0));
        // A second within the seconds: on to the next step.
        assert!(session.ask_skip(21.5));
        assert_eq!(session.runner.now().step, first + 1);
        assert_eq!(session.strip(0.0, 0.0).note, None);
    }
}
