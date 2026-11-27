//! Driving a trainer: its resistance follows the road the game is on, and
//! on a trainer that speaks Zwift's protocol, the virtual gear too; or it
//! holds a power asked for whatever the cadence (ERG, [`Wish::power_w`]):
//! FTMS's Set Target Power, or Zwift's `HubCommand.PowerTarget`, within
//! what the trainer says it can hold (its Supported Power Range) and
//! [`MAX_POWER_W`]. While it holds one, no road and no gear are written;
//! once it no longer does, the road and the gear go at once.
//!
//! Nothing here writes to a trainer unless the game, or the command line,
//! asked for it ([`Wish::control`]). A trainer is taken with Zwift's
//! protocol when it has it (`RideOn`, then a simulated road and a gear),
//! else with FTMS (control requested, then a simulated road; on a machine
//! that takes no road but resistance levels, an exercise bike, the road's
//! grade made a level, [`Protocol::Levels`]), else with FE-C over
//! Bluetooth (Tacx's: what it can do asked, then the weights and a
//! simulated road). It is handed back when control is no longer wished
//! for, or the feed stops: FTMS is reset, an FE-C trainer given a flat
//! road, and the trainer is disconnected either way, which is what ends
//! Zwift's mode (the feed then reconnects it, to read it only).
//!
//! [`Plan`] decides what to write and when, without Bluetooth, and is
//! tested; [`drive`] does it.

use std::time::{Duration, Instant};

use btleplug::api::{CharPropFlags, Characteristic, Peripheral as _, WriteType};
use btleplug::platform::Peripheral;
use rustine_proto::zwift::trainer as zt;
use rustine_proto::{fec, ftms, zwift};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::feed::{Device, Event};

/// How a trainer is driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    /// Zwift's: road and virtual gear, the trainer works the rest out.
    Zwift,
    /// The standard one: the road only.
    Ftms,
    /// The standard one on a machine that takes no road but a resistance
    /// level (an exercise bike: Domyos's): the road's grade made a level
    /// ([`level_share`]).
    Levels,
    /// FE-C over Bluetooth (Tacx's): the road, the weights.
    Fec,
}

/// What a trainer refused, or did not answer: what a game tells its
/// player of it (`compat.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// To be driven: its FTMS result, none where it did not answer.
    Control(Option<u8>),
    /// A road (a simulation or a resistance level): its FTMS result.
    Road(u8),
    /// A power to hold: its FTMS result.
    Power(u8),
}

impl Protocol {
    /// Whether the trainer shifts virtual gears.
    pub fn gears(self) -> bool {
        self == Self::Zwift
    }
}

/// What the game wants of the trainer. The latest wish is the one that
/// counts: the feed applies it as soon as it can.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wish {
    /// The trainer's resistance follows the road: nothing is written to
    /// it without this.
    pub control: bool,
    /// The road's grade, percent, positive uphill.
    pub grade_pct: f32,
    /// The virtual gear, chainring over cog (Zwift's protocol only).
    pub gear_ratio: f32,
    pub rider_kg: f32,
    pub bike_kg: f32,
    /// FTMS even where Zwift's protocol is there: to try it.
    pub ftms_only: bool,
    /// A power to hold whatever the cadence (ERG), watts; none: the road.
    /// What keeps the legs from stalling is the wisher's (`erg.rs`).
    pub power_w: Option<u16>,
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            control: false,
            grade_pct: 0.0,
            gear_ratio: zt::gear_ratio(zt::FIRST_GEAR),
            rider_kg: 75.0,
            bike_kg: 8.0,
            ftms_only: false,
            power_w: None,
        }
    }
}

/// One message for the trainer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub to: Uuid,
    pub bytes: Vec<u8>,
}

/// A grade is sent again once it has moved this much (hundredths of a
/// percent)…
const GRADE_STEP: i32 = 10;
/// …at most this often, seconds;
const GRADE_EVERY_S: f64 = 1.0;
/// and a smaller move once this long has passed.
const GRADE_SETTLE_S: f64 = 5.0;
/// The same grade goes again this long after it went: Zwift says its
/// road all the time, and a trainer that hears nothing for a while is not
/// to drop the mode it is in.
const GRADE_AGAIN_S: f64 = 10.0;
/// The most a trainer is ever asked to hold, watts.
pub const MAX_POWER_W: u16 = 1500;
/// A resistance level goes once it changed, at most this often, seconds
/// (exercise bikes refuse what comes quicker)…
const LEVEL_EVERY_S: f64 = 1.5;
/// …and the same one again this long after it went.
const LEVEL_AGAIN_S: f64 = 10.0;
/// How the tyre rolls on the road, as said to a trainer that simulates
/// it.
const CRR: f32 = 0.004;

/// How hard a machine driven by levels is made for a road's grade
/// (percent, as felt: the difficulty applied), from its easiest, 0, to
/// its hardest, 1: a flat road a quarter of the way, 4 % half, 12 % and
/// steeper the hardest, a descent of 4 % and steeper the easiest.
pub fn level_share(grade_pct: f32) -> f32 {
    (0.25 + grade_pct / 16.0).clamp(0.0, 1.0)
}
/// A power goes once it changed, at most this often, seconds…
const POWER_EVERY_S: f64 = 1.0;
/// …and the same one again this long after it went.
const POWER_AGAIN_S: f64 = 10.0;

/// What has been written to a trainer under control, and what is to be.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    protocol: Protocol,
    /// Grade sent, hundredths of a percent, and when.
    grade: Option<(i32, f64)>,
    /// Gear ratio and weights sent, as the trainer reads them.
    physical: Option<(u32, u32, u32)>,
    /// Power held, watts, and when it was sent.
    power: Option<(u16, f64)>,
    /// What the trainer says it can hold.
    range: Option<ftms::PowerRange>,
    /// The levels a machine driven by levels takes, whether it wants one
    /// on a single byte, and the level sent and when.
    levels: ftms::ResistanceRange,
    short: bool,
    level: Option<(i16, f64)>,
}

impl Plan {
    pub fn new(protocol: Protocol) -> Self {
        Self {
            protocol,
            grade: None,
            physical: None,
            power: None,
            range: None,
            levels: ftms::ResistanceRange::UNSAID,
            short: false,
            level: None,
        }
    }

    /// The levels the machine says it takes ([`ftms::ResistanceRange::UNSAID`]
    /// where it does not say).
    pub fn with_levels(mut self, levels: Option<ftms::ResistanceRange>) -> Self {
        self.levels = levels.unwrap_or(ftms::ResistanceRange::UNSAID);
        self
    }

    /// The machine wants its level on one byte: the same level goes again
    /// so.
    pub fn short_levels(&mut self) {
        self.short = true;
        self.level = None;
    }

    pub fn is_short(&self) -> bool {
        self.short
    }

    /// Forgets what was sent: all of it goes again (to a machine that
    /// was taken back and given again).
    pub fn again(&mut self) {
        self.grade = None;
        self.physical = None;
        self.power = None;
        self.level = None;
    }

    /// The level last sent, as a share of the machine's range.
    pub fn level_share(&self) -> Option<f32> {
        self.level.map(|(level, _)| self.levels.share(level))
    }

    /// The powers the trainer says it can hold: none asked beyond them.
    pub fn with_range(mut self, range: Option<ftms::PowerRange>) -> Self {
        self.range = range;
        self
    }

    /// The power asked, as the trainer can hold it.
    fn held(&self, watts: u16) -> u16 {
        let w = i32::from(watts.min(MAX_POWER_W));
        let w = self.range.map_or(w, |range| range.clamp(w));
        w.clamp(0, i32::from(MAX_POWER_W)) as u16
    }

    /// A power to hold: nothing else goes, and once it is over the road
    /// and the gear go at once.
    fn power(&mut self, watts: u16, now_s: f64) -> Option<Write> {
        self.grade = None;
        self.physical = None;
        self.level = None;
        let w = self.held(watts);
        let due = match self.power {
            None => true,
            Some((sent, at)) => {
                let since = now_s - at;
                (sent != w && since >= POWER_EVERY_S) || since >= POWER_AGAIN_S
            }
        };
        if !due {
            return None;
        }
        self.power = Some((w, now_s));
        Some(match self.protocol {
            Protocol::Zwift => Write {
                to: zwift::SYNC_RX_CHARACTERISTIC,
                bytes: zt::power_target(u32::from(w)),
            },
            Protocol::Ftms | Protocol::Levels => Write {
                to: ftms::CONTROL_POINT,
                bytes: ftms::control::target_power(w as i16),
            },
            Protocol::Fec => Write {
                to: fec::TO_TRAINER,
                bytes: fec::target_power(w),
            },
        })
    }

    /// The level for the road's grade, when it changed and not too often,
    /// and again now and then.
    fn level(&mut self, grade_pct: f32, now_s: f64) -> Option<Write> {
        let level = self.levels.level(level_share(grade_pct));
        let due = match self.level {
            None => true,
            Some((sent, at)) => {
                let since = now_s - at;
                (sent != level && since >= LEVEL_EVERY_S) || since >= LEVEL_AGAIN_S
            }
        };
        if !due {
            return None;
        }
        self.level = Some((level, now_s));
        Some(Write {
            to: ftms::CONTROL_POINT,
            bytes: ftms::control::target_resistance(level, self.short),
        })
    }

    /// The messages to write now for `wish`, in order; `now_s` is any
    /// clock in seconds. A gear goes at once, a grade when it moved
    /// enough and not too often.
    pub fn writes(&mut self, wish: &Wish, now_s: f64) -> Vec<Write> {
        let mut out = Vec::new();
        if !wish.control {
            return out;
        }
        if let Some(watts) = wish.power_w {
            out.extend(self.power(watts, now_s));
            return out;
        }
        self.power = None;
        if self.protocol == Protocol::Levels {
            out.extend(self.level(wish.grade_pct, now_s));
            return out;
        }
        if matches!(self.protocol, Protocol::Zwift | Protocol::Fec) {
            // FE-C has no gears: the weights only.
            let gear = if self.protocol == Protocol::Zwift {
                wish.gear_ratio
            } else {
                0.0
            };
            let physical = (
                (gear * 10_000.0).round().max(0.0) as u32,
                (wish.bike_kg * 100.0).round().max(0.0) as u32,
                (wish.rider_kg * 100.0).round().max(0.0) as u32,
            );
            if self.physical != Some(physical) {
                self.physical = Some(physical);
                out.push(match self.protocol {
                    Protocol::Zwift => Write {
                        to: zwift::SYNC_RX_CHARACTERISTIC,
                        bytes: zt::physical(wish.gear_ratio, wish.bike_kg, wish.rider_kg),
                    },
                    _ => Write {
                        to: fec::TO_TRAINER,
                        bytes: fec::user_configuration(wish.rider_kg, wish.bike_kg),
                    },
                });
            }
        }
        let grade = (wish.grade_pct.clamp(-100.0, 100.0) * 100.0).round() as i32;
        let due = match self.grade {
            None => true,
            Some((sent, at)) => {
                let moved = (grade - sent).abs();
                let since = now_s - at;
                (moved >= GRADE_STEP && since >= GRADE_EVERY_S)
                    || (moved > 0 && since >= GRADE_SETTLE_S)
                    || since >= GRADE_AGAIN_S
            }
        };
        if due {
            self.grade = Some((grade, now_s));
            let grade_pct = grade as f32 / 100.0;
            out.push(match self.protocol {
                Protocol::Zwift => Write {
                    to: zwift::SYNC_RX_CHARACTERISTIC,
                    bytes: zt::simulation(grade_pct),
                },
                Protocol::Ftms | Protocol::Levels => Write {
                    to: ftms::CONTROL_POINT,
                    bytes: ftms::control::simulation(0.0, grade_pct, CRR, 0.51),
                },
                Protocol::Fec => Write {
                    to: fec::TO_TRAINER,
                    bytes: fec::track_resistance(grade_pct, CRR),
                },
            });
        }
        out
    }
}

/// How long the trainer has to answer `RideOn`, or a request for control.
const ANSWER: Duration = Duration::from_secs(3);
/// How long an FTMS request waits for its answer before the next one.
const FTMS_ANSWER: Duration = Duration::from_secs(1);
/// How often the plan is looked at while nothing else happens.
const TICK: Duration = Duration::from_millis(200);
/// How long after control was asked again it may be asked again.
const RETAKE: Duration = Duration::from_secs(3);

/// What drives one trainer for as long as it stays connected.
pub(crate) struct Driver {
    pub peripheral: Peripheral,
    pub device: Device,
    pub characteristics: Vec<Characteristic>,
    pub wish: watch::Receiver<Wish>,
    /// What the trainer says on the characteristics that answer: the
    /// control point (FTMS) and Zwift's two. Closed when it is gone.
    pub answers: mpsc::UnboundedReceiver<(Uuid, Vec<u8>)>,
    pub events: std::sync::mpsc::Sender<Event>,
    /// Every write is reported as an [`Event::Raw`].
    pub raw: bool,
    /// Machines driven by levels, on trial (`feed::Options::trials`): off,
    /// an FTMS trainer is driven with its road only, as before.
    pub trials: bool,
}

/// Why driving stopped.
#[derive(Clone, Copy)]
enum Gone {
    /// The trainer went away.
    Lost,
    /// Control is no longer wished for.
    NotWished,
}

impl Driver {
    fn status(&self, text: String) {
        let _ = self.events.send(Event::Status(format!(
            "Bluetooth: {}: {text}",
            self.device.name
        )));
    }

    fn refused(&self, what: Refusal) {
        let _ = self.events.send(Event::Refused {
            device: self.device.clone(),
            what,
        });
    }

    fn control(&self, protocol: Option<Protocol>) {
        let _ = self.events.send(Event::Control {
            device: self.device.clone(),
            protocol,
        });
    }

    fn characteristic(&self, uuid: Uuid) -> Option<&Characteristic> {
        self.characteristics.iter().find(|c| c.uuid == uuid)
    }

    async fn write(&self, to: Uuid, bytes: &[u8]) -> bool {
        let Some(c) = self.characteristic(to) else {
            return false;
        };
        let kind = if c.properties.contains(CharPropFlags::WRITE) {
            WriteType::WithResponse
        } else {
            WriteType::WithoutResponse
        };
        if self.raw {
            let _ = self.events.send(Event::Raw {
                device: self.device.address,
                characteristic: to,
                value: bytes.to_vec(),
                written: true,
            });
        }
        match self.peripheral.write(c, bytes, kind).await {
            Ok(()) => true,
            Err(e) => {
                self.status(format!("write: {e}"));
                false
            }
        }
    }

    /// Waits up to `wait` for an answer that `wanted` recognises; `None`
    /// also when the trainer goes away.
    async fn answer<T>(
        &mut self,
        wait: Duration,
        wanted: impl Fn(Uuid, &[u8]) -> Option<T>,
    ) -> Option<T> {
        let until = Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match tokio::time::timeout(left, self.answers.recv()).await {
                Ok(Some((uuid, value))) => {
                    if let Some(found) = wanted(uuid, &value) {
                        return Some(found);
                    }
                }
                Ok(None) | Err(_) => return None,
            }
        }
    }

    /// The levels a machine driven by levels takes (its Supported
    /// Resistance Level Range), said in a status.
    async fn levels(&self) -> Option<ftms::ResistanceRange> {
        let levels = self
            .read(ftms::SUPPORTED_RESISTANCE_LEVEL_RANGE)
            .await
            .and_then(|v| ftms::ResistanceRange::parse(&v));
        let tenths = |t: i16| f32::from(t) / 10.0;
        self.status(match levels {
            Some(r) => format!(
                "takes resistance levels {} to {} by {}",
                tenths(r.min),
                tenths(r.max),
                f32::from(r.step) / 10.0
            ),
            None => {
                let r = ftms::ResistanceRange::UNSAID;
                format!(
                    "does not say its resistance levels: {} to {} taken",
                    tenths(r.min),
                    tenths(r.max)
                )
            }
        });
        levels
    }

    /// What an FE-C trainer can do, asked once: whether it holds a power
    /// (ERG), told to the game.
    async fn fec_capabilities(&mut self) {
        if !self.write(fec::TO_TRAINER, &fec::ask_capabilities()).await {
            return;
        }
        let said = self
            .answer(ANSWER, |uuid, value| match fec::Page::parse(value) {
                Some(fec::Page::Capabilities(c)) if uuid == fec::FROM_TRAINER => Some(c),
                _ => None,
            })
            .await;
        match said {
            Some(c) => {
                self.status(format!(
                    "FE-C: {}{}{}",
                    if c.simulation { "a road" } else { "no road" },
                    if c.power_target {
                        ", holds a power asked (ERG)"
                    } else {
                        ", no ERG"
                    },
                    c.max_resistance_n
                        .map_or(String::new(), |n| format!(", up to {n} N"))
                ));
                if c.power_target {
                    let _ = self.events.send(Event::HoldsPower {
                        device: self.device.clone(),
                        range: None,
                    });
                }
            }
            None => self.status("FE-C: does not say what it can do".to_string()),
        }
    }

    /// What a characteristic of the trainer reads, if it lets it be read.
    async fn read(&self, uuid: Uuid) -> Option<Vec<u8>> {
        let c = self
            .characteristic(uuid)
            .filter(|c| c.properties.contains(CharPropFlags::READ))?;
        tokio::time::timeout(ANSWER, self.peripheral.read(c))
            .await
            .ok()?
            .ok()
    }

    /// What the trainer says of the powers it holds (FTMS's Feature and
    /// Supported Power Range), said in a status.
    async fn power_range(&self) -> Option<ftms::PowerRange> {
        let features = self
            .read(ftms::FEATURE)
            .await
            .and_then(|v| ftms::Features::parse(&v));
        let range = self
            .read(ftms::SUPPORTED_POWER_RANGE)
            .await
            .and_then(|v| ftms::PowerRange::parse(&v));
        let holds = match features {
            Some(f) if f.power_target() => "holds a power asked (ERG)",
            Some(_) => "says it holds no power asked (no ERG)",
            None => "does not say whether it holds a power asked",
        };
        let within = match range {
            Some(r) => format!(", {} to {} W by {} W", r.min_w, r.max_w, r.step_w),
            None => String::new(),
        };
        self.status(format!("{holds}{within}"));
        range
    }

    /// An FTMS request, then its answer: whether it went well.
    async fn ftms(&mut self, request: Vec<u8>) -> Option<ftms::control::Response> {
        let op = *request.first()?;
        if !self.write(ftms::CONTROL_POINT, &request).await {
            return None;
        }
        self.answer(FTMS_ANSWER, |uuid, value| {
            ftms::control::Response::parse(value)
                .filter(|r| uuid == ftms::CONTROL_POINT && r.request == op)
        })
        .await
    }

    async fn take(&mut self, wish: &Wish) -> Option<Protocol> {
        if !wish.ftms_only && self.characteristic(zwift::SYNC_RX_CHARACTERISTIC).is_some() {
            self.write(zwift::SYNC_RX_CHARACTERISTIC, zwift::RIDE_ON)
                .await;
            let answered = self
                .answer(ANSWER, |_, value| {
                    zt::is_ride_on_answer(value).then_some(())
                })
                .await;
            if answered.is_some() {
                return Some(Protocol::Zwift);
            }
            self.status("no answer to RideOn, trying FTMS".to_string());
        }
        if self.characteristic(ftms::CONTROL_POINT).is_none() {
            // FE-C over Bluetooth, where there is no FTMS: nothing to ask
            // before it is told a road.
            self.characteristic(fec::TO_TRAINER)?;
            self.fec_capabilities().await;
            return Some(Protocol::Fec);
        }
        let granted = self.ftms(ftms::control::request_control()).await;
        match granted {
            Some(r) if r.succeeded() => {
                // Some trainers do not need it, or do not know it.
                self.ftms(ftms::control::start()).await;
                // A machine that says it takes levels and no road (on
                // trial only: else nothing more is read).
                if self.trials
                    && self
                        .read(ftms::FEATURE)
                        .await
                        .and_then(|v| ftms::Features::parse(&v))
                        .is_some_and(|f| f.resistance_target() && !f.simulation())
                {
                    return Some(Protocol::Levels);
                }
                Some(Protocol::Ftms)
            }
            Some(r) => {
                self.status(format!("control refused (FTMS result {})", r.result));
                self.refused(Refusal::Control(Some(r.result)));
                None
            }
            None => {
                self.status("no answer to the request for control".to_string());
                self.refused(Refusal::Control(None));
                None
            }
        }
    }

    /// Waits for the wish to change; `false` once nobody can wish any
    /// more (the feed is stopping), which is as good as not wishing.
    async fn changed(wish: &mut watch::Receiver<Wish>) -> bool {
        wish.changed().await.is_ok()
    }

    /// Waits until control is wished for; `None` if the trainer goes away
    /// or the feed stops first.
    async fn until_wished(&mut self) -> Option<Wish> {
        loop {
            let wish = *self.wish.borrow_and_update();
            if wish.control {
                return Some(wish);
            }
            tokio::select! {
                alive = Self::changed(&mut self.wish) => if !alive { return None },
                answer = self.answers.recv() => { answer?; }
            }
        }
    }

    /// What drives the trainer with `protocol`, from what it says it can
    /// do.
    async fn plan(&self, protocol: Protocol) -> Plan {
        match protocol {
            Protocol::Fec => Plan::new(protocol),
            Protocol::Levels => Plan::new(protocol)
                .with_range(self.power_range().await)
                .with_levels(self.levels().await),
            Protocol::Zwift | Protocol::Ftms => {
                Plan::new(protocol).with_range(self.power_range().await)
            }
        }
    }

    /// Applies the wishes to a trainer under control until it goes or
    /// control is not wished for any more; and how it was driven last. It
    /// was taken as `wished` (its protocol chosen by it): a wish for
    /// Zwift's protocol, or for FTMS, that changes since hands it back,
    /// to be taken again so.
    async fn ride(&mut self, mut protocol: Protocol, wished: Wish) -> (Gone, Protocol) {
        let start = Instant::now();
        let mut plan = self.plan(protocol).await;
        // When control was last asked again, the machine having taken it
        // back (an exercise bike's console): not more often than this.
        let mut asked_again: Option<Instant> = None;
        loop {
            let wish = *self.wish.borrow_and_update();
            if !wish.control {
                return (Gone::NotWished, protocol);
            }
            // Virtual gears turned off, or on again where FTMS was taken
            // because they were off (not because RideOn went unanswered).
            let unwished = protocol == Protocol::Zwift && wish.ftms_only;
            let wished_again = wished.ftms_only
                && !wish.ftms_only
                && protocol == Protocol::Ftms
                && self.characteristic(zwift::SYNC_RX_CHARACTERISTIC).is_some();
            if unwished || wished_again {
                self.status("virtual gears turned on or off: taken again".to_string());
                return (Gone::NotWished, protocol);
            }
            for w in plan.writes(&wish, start.elapsed().as_secs_f64()) {
                if !matches!(protocol, Protocol::Ftms | Protocol::Levels) {
                    if !self.write(w.to, &w.bytes).await {
                        return (Gone::Lost, protocol);
                    }
                    continue;
                }
                let op = w.bytes.first().copied().unwrap_or_default();
                let what = match op {
                    ftms::control::SET_TARGET_POWER => "power target",
                    ftms::control::SET_TARGET_RESISTANCE_LEVEL => "resistance level",
                    _ => "simulation",
                };
                let Some(r) = self.ftms(w.bytes).await else {
                    continue;
                };
                if r.succeeded() {
                    if op == ftms::control::SET_TARGET_RESISTANCE_LEVEL
                        && let Some(share) = plan.level_share()
                    {
                        let _ = self.events.send(Event::Resistance { share });
                    }
                } else if op == ftms::control::SET_INDOOR_BIKE_SIMULATION
                    && r.result == ftms::control::NOT_SUPPORTED
                    && protocol == Protocol::Ftms
                    && self.trials
                {
                    // It takes no road: by levels from now on.
                    self.status("takes no road: driven by resistance levels".to_string());
                    protocol = Protocol::Levels;
                    plan = self.plan(protocol).await;
                    self.control(Some(protocol));
                    break;
                } else if r.result == ftms::control::CONTROL_NOT_PERMITTED
                    && protocol == Protocol::Levels
                    && asked_again.is_none_or(|at| at.elapsed() >= RETAKE)
                {
                    // Taken back: asked again, and all of it goes again.
                    asked_again = Some(Instant::now());
                    self.status(format!("{what}: control taken back, asking again"));
                    if self
                        .ftms(ftms::control::request_control())
                        .await
                        .is_some_and(|r| r.succeeded())
                    {
                        self.ftms(ftms::control::start()).await;
                        plan.again();
                    }
                    break;
                } else if op == ftms::control::SET_TARGET_RESISTANCE_LEVEL
                    && r.result == ftms::control::INVALID_PARAMETER
                    && !plan.is_short()
                {
                    // The first version of the standard: on one byte.
                    self.status("wants its level on one byte".to_string());
                    plan.short_levels();
                    break;
                } else {
                    self.status(format!("{what} refused (FTMS result {})", r.result));
                    self.refused(if op == ftms::control::SET_TARGET_POWER {
                        Refusal::Power(r.result)
                    } else {
                        Refusal::Road(r.result)
                    });
                }
            }
            tokio::select! {
                alive = Self::changed(&mut self.wish) => if !alive { return (Gone::NotWished, protocol) },
                answer = self.answers.recv() => if answer.is_none() { return (Gone::Lost, protocol) },
                _ = tokio::time::sleep(TICK) => {}
            }
        }
    }

    /// Drives the trainer for as long as it stays connected.
    pub(crate) async fn run(mut self) {
        loop {
            let Some(wish) = self.until_wished().await else {
                return;
            };
            let Some(protocol) = self.take(&wish).await else {
                self.control(None);
                // Not again before the player turns it off and on.
                while self.wish.borrow().control {
                    tokio::select! {
                        alive = Self::changed(&mut self.wish) => if !alive { return },
                        answer = self.answers.recv() => if answer.is_none() { return },
                    }
                }
                continue;
            };
            self.control(Some(protocol));
            let (gone, protocol) = self.ride(protocol, wish).await;
            self.control(None);
            match (gone, protocol) {
                (Gone::NotWished, Protocol::Ftms | Protocol::Levels) => {
                    self.ftms(ftms::control::reset()).await;
                }
                // FE-C has nothing to hand it back: a flat road.
                (Gone::NotWished, Protocol::Fec) => {
                    self.write(fec::TO_TRAINER, &fec::track_resistance(0.0, CRR))
                        .await;
                }
                _ => {}
            }
            // What ends Zwift's mode, and a trainer that no longer takes
            // what is written is not left in it; the feed reconnects it,
            // to read it only.
            let _ = self.peripheral.disconnect().await;
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(grade_pct: f32) -> Wish {
        Wish {
            control: true,
            grade_pct,
            ..Wish::default()
        }
    }

    fn kinds(writes: &[Write]) -> Vec<u8> {
        writes.iter().map(|w| w.bytes[0]).collect()
    }

    #[test]
    fn nothing_is_written_unless_asked() {
        for protocol in [Protocol::Zwift, Protocol::Ftms] {
            let mut plan = Plan::new(protocol);
            let idle = Wish {
                grade_pct: 8.0,
                ..Wish::default()
            };
            assert!(plan.writes(&idle, 0.0).is_empty());
            assert!(plan.writes(&idle, 100.0).is_empty());
        }
    }

    #[test]
    fn zwift_gets_the_gear_then_the_road() {
        let mut plan = Plan::new(Protocol::Zwift);
        let first = plan.writes(&wish(0.0), 0.0);
        assert_eq!(first.len(), 2);
        assert!(first.iter().all(|w| w.to == zwift::SYNC_RX_CHARACTERISTIC));
        assert_eq!(first[0].bytes, zt::physical(2.40, 8.0, 75.0));
        assert_eq!(first[1].bytes, zt::simulation(0.0));
        // Nothing changed: nothing goes…
        assert!(plan.writes(&wish(0.0), 9.0).is_empty());
        // …until the road is said again, now and then.
        assert_eq!(plan.writes(&wish(0.0), 10.0)[0].bytes, zt::simulation(0.0));
        // A gear goes at once, alone.
        let harder = Wish {
            gear_ratio: zt::gear_ratio(13),
            ..wish(0.0)
        };
        let shifted = plan.writes(&harder, 10.1);
        assert_eq!(shifted.len(), 1);
        assert_eq!(shifted[0].bytes, zt::physical(2.61, 8.0, 75.0));
        // So does a new weight.
        let heavier = Wish {
            rider_kg: 80.0,
            ..harder
        };
        assert_eq!(kinds(&plan.writes(&heavier, 10.2)), vec![zt::COMMAND]);
    }

    #[test]
    fn a_grade_goes_when_it_moved_enough_and_not_too_often() {
        let mut plan = Plan::new(Protocol::Ftms);
        let sent = plan.writes(&wish(2.0), 0.0);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].to, ftms::CONTROL_POINT);
        assert_eq!(
            sent[0].bytes,
            ftms::control::simulation(0.0, 2.0, 0.004, 0.51)
        );
        // Too soon after the last one.
        assert!(plan.writes(&wish(4.0), 0.5).is_empty());
        // A second later, it goes.
        assert_eq!(plan.writes(&wish(4.0), 1.0).len(), 1);
        // Less than a tenth of a percent: not yet…
        assert!(plan.writes(&wish(4.05), 3.0).is_empty());
        // …but it settles after a while.
        let settled = plan.writes(&wish(4.05), 6.0);
        assert_eq!(
            settled[0].bytes,
            ftms::control::simulation(0.0, 4.05, 0.004, 0.51)
        );
        // FTMS has no gears.
        let shifted = Wish {
            gear_ratio: 5.49,
            ..wish(4.05)
        };
        assert!(plan.writes(&shifted, 7.0).is_empty());
    }

    #[test]
    fn grades_are_hundredths_and_kept_within_reason() {
        let mut plan = Plan::new(Protocol::Zwift);
        let w = plan.writes(&wish(-3.456), 0.0);
        assert_eq!(w[1].bytes, zt::simulation(-3.46));
        let mut plan = Plan::new(Protocol::Zwift);
        let w = plan.writes(&wish(500.0), 0.0);
        assert_eq!(w[1].bytes, zt::simulation(100.0));
    }

    fn erg(watts: u16) -> Wish {
        Wish {
            power_w: Some(watts),
            ..wish(3.0)
        }
    }

    #[test]
    fn a_power_held_writes_no_road_nor_gear() {
        for protocol in [
            Protocol::Zwift,
            Protocol::Ftms,
            Protocol::Levels,
            Protocol::Fec,
        ] {
            let mut plan = Plan::new(protocol);
            let first = plan.writes(&erg(150), 0.0);
            assert_eq!(first.len(), 1, "{protocol:?}");
            let expected = match protocol {
                Protocol::Zwift => Write {
                    to: zwift::SYNC_RX_CHARACTERISTIC,
                    bytes: zt::power_target(150),
                },
                Protocol::Ftms | Protocol::Levels => Write {
                    to: ftms::CONTROL_POINT,
                    bytes: ftms::control::target_power(150),
                },
                Protocol::Fec => Write {
                    to: fec::TO_TRAINER,
                    bytes: fec::target_power(150),
                },
            };
            assert_eq!(first[0], expected);
            // The same: not again before ten seconds; another, after one.
            assert!(plan.writes(&erg(150), 5.0).is_empty());
            assert_eq!(plan.writes(&erg(150), 10.0).len(), 1);
            assert!(plan.writes(&erg(151), 10.5).is_empty());
            assert_eq!(plan.writes(&erg(151), 11.0).len(), 1);
            // A gear shifted meanwhile goes nowhere.
            let shifted = Wish {
                gear_ratio: zt::gear_ratio(20),
                ..erg(151)
            };
            assert!(plan.writes(&shifted, 12.0).is_empty());
            // Back on the road: the road (and the gear) at once.
            let road = Wish {
                power_w: None,
                ..shifted
            };
            let back = plan.writes(&road, 12.1);
            let wanted = match protocol {
                Protocol::Zwift => vec![
                    zt::physical(zt::gear_ratio(20), 8.0, 75.0),
                    zt::simulation(3.0),
                ],
                Protocol::Ftms => vec![ftms::control::simulation(0.0, 3.0, 0.004, 0.51)],
                // 3 %: level 7.
                Protocol::Levels => vec![ftms::control::target_resistance(70, false)],
                Protocol::Fec => vec![
                    fec::user_configuration(75.0, 8.0),
                    fec::track_resistance(3.0, 0.004),
                ],
            };
            assert_eq!(
                back.into_iter().map(|w| w.bytes).collect::<Vec<_>>(),
                wanted
            );
            // And a power again at once.
            assert_eq!(plan.writes(&erg(200), 12.2).len(), 1);
        }
    }

    #[test]
    fn a_power_is_kept_within_what_the_trainer_holds() {
        let range = ftms::PowerRange {
            min_w: 0,
            max_w: 2000,
            step_w: 1,
        };
        let mut plan = Plan::new(Protocol::Zwift).with_range(Some(range));
        assert_eq!(
            plan.writes(&erg(1800), 0.0)[0].bytes,
            zt::power_target(1500)
        );
        let small = ftms::PowerRange {
            min_w: 50,
            max_w: 900,
            step_w: 1,
        };
        let mut plan = Plan::new(Protocol::Ftms).with_range(Some(small));
        assert_eq!(
            plan.writes(&erg(1000), 0.0)[0].bytes,
            ftms::control::target_power(900)
        );
        assert_eq!(
            plan.writes(&erg(20), 1.0)[0].bytes,
            ftms::control::target_power(50)
        );
        // Nothing, without the player's word.
        let idle = Wish {
            control: false,
            ..erg(200)
        };
        assert!(plan.writes(&idle, 20.0).is_empty());
    }

    #[test]
    fn only_zwift_shifts() {
        assert!(Protocol::Zwift.gears());
        for protocol in [Protocol::Ftms, Protocol::Levels, Protocol::Fec] {
            assert!(!protocol.gears(), "{protocol:?}");
        }
    }

    #[test]
    fn a_machine_driven_by_levels_gets_the_road_as_a_level() {
        // Levels 1 to 15 (where it does not say).
        let mut plan = Plan::new(Protocol::Levels).with_levels(None);
        let level = |grade| ftms::control::target_resistance(grade, false);
        // Flat: a quarter of the way, level 4.5 on a step of 1: 5.
        let flat = plan.writes(&wish(0.0), 0.0);
        assert_eq!(flat.len(), 1);
        assert_eq!(flat[0].to, ftms::CONTROL_POINT);
        assert_eq!(flat[0].bytes, level(50));
        assert_eq!(plan.level_share(), Some(40.0 / 140.0));
        // A climb as felt: harder, but not before a second and a half.
        assert!(plan.writes(&wish(4.0), 1.0).is_empty());
        assert_eq!(plan.writes(&wish(4.0), 1.5)[0].bytes, level(80));
        // The same level: again only ten seconds later.
        assert!(plan.writes(&wish(4.1), 5.0).is_empty());
        assert_eq!(plan.writes(&wish(4.1), 11.5)[0].bytes, level(80));
        // Steep: the hardest; down: the easiest.
        assert_eq!(plan.writes(&wish(15.0), 13.0)[0].bytes, level(150));
        assert_eq!(plan.writes(&wish(-6.0), 14.5)[0].bytes, level(10));
        // On one byte, once it wants it so: the same level at once.
        plan.short_levels();
        assert_eq!(
            plan.writes(&wish(-6.0), 14.6)[0].bytes,
            ftms::control::target_resistance(10, true)
        );
        // Its own levels where it says them.
        let mut said = Plan::new(Protocol::Levels).with_levels(Some(ftms::ResistanceRange {
            min: 0,
            max: 1000,
            step: 10,
        }));
        assert_eq!(said.writes(&wish(4.0), 0.0)[0].bytes, level(500));
        // A power held as on FTMS, then the level again at once.
        assert_eq!(
            said.writes(&erg(180), 1.0)[0].bytes,
            ftms::control::target_power(180)
        );
        assert_eq!(said.writes(&wish(4.0), 1.1)[0].bytes, level(500));
        // Nothing without the player's word.
        let idle = Wish {
            control: false,
            ..wish(8.0)
        };
        assert!(said.writes(&idle, 30.0).is_empty());
    }

    #[test]
    fn a_machine_given_again_gets_all_of_it_again() {
        let mut plan = Plan::new(Protocol::Levels);
        assert_eq!(plan.writes(&wish(0.0), 0.0).len(), 1);
        assert!(plan.writes(&wish(0.0), 2.0).is_empty());
        plan.again();
        assert_eq!(plan.writes(&wish(0.0), 2.1).len(), 1);
        let mut zwift = Plan::new(Protocol::Zwift);
        assert_eq!(zwift.writes(&wish(1.0), 0.0).len(), 2);
        zwift.again();
        assert_eq!(zwift.writes(&wish(1.0), 0.1).len(), 2);
    }

    #[test]
    fn the_share_of_a_machine_s_levels_follows_the_road() {
        assert_eq!(level_share(0.0), 0.25);
        assert_eq!(level_share(4.0), 0.5);
        assert_eq!(level_share(12.0), 1.0);
        assert_eq!(level_share(20.0), 1.0);
        assert_eq!(level_share(-4.0), 0.0);
        assert_eq!(level_share(-10.0), 0.0);
    }

    #[test]
    fn fe_c_gets_the_weights_then_the_road() {
        let mut plan = Plan::new(Protocol::Fec);
        let first = plan.writes(&wish(2.0), 0.0);
        assert!(first.iter().all(|w| w.to == fec::TO_TRAINER));
        assert_eq!(
            first.into_iter().map(|w| w.bytes).collect::<Vec<_>>(),
            vec![
                fec::user_configuration(75.0, 8.0),
                fec::track_resistance(2.0, 0.004)
            ]
        );
        // A road as often as FTMS's; a gear shifted is nothing to it.
        assert!(plan.writes(&wish(4.0), 0.5).is_empty());
        assert_eq!(
            plan.writes(&wish(4.0), 1.0)[0].bytes,
            fec::track_resistance(4.0, 0.004)
        );
        let shifted = Wish {
            gear_ratio: zt::gear_ratio(20),
            ..wish(4.0)
        };
        assert!(plan.writes(&shifted, 2.0).is_empty());
        // A new weight goes at once.
        let heavier = Wish {
            rider_kg: 80.0,
            ..shifted
        };
        assert_eq!(
            plan.writes(&heavier, 2.1)[0].bytes,
            fec::user_configuration(80.0, 8.0)
        );
        // A power held: FE-C's page, alone.
        let held = plan.writes(&erg(210), 3.0);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].bytes, fec::target_power(210));
        // Nothing without the player's word.
        let idle = Wish {
            control: false,
            ..erg(210)
        };
        assert!(plan.writes(&idle, 30.0).is_empty());
    }
}
