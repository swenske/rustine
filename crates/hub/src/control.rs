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
//! else with FTMS (control requested, then a simulated road). It is handed
//! back when control is no longer wished for, or the feed stops: FTMS is
//! reset, and the trainer is disconnected either way, which is what ends
//! Zwift's mode (the feed then reconnects it, to read it only).
//!
//! [`Plan`] decides what to write and when, without Bluetooth, and is
//! tested; [`drive`] does it.

use std::time::{Duration, Instant};

use btleplug::api::{CharPropFlags, Characteristic, Peripheral as _, WriteType};
use btleplug::platform::Peripheral;
use rustine_proto::zwift::trainer as zt;
use rustine_proto::{ftms, zwift};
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
}

impl Plan {
    pub fn new(protocol: Protocol) -> Self {
        Self {
            protocol,
            grade: None,
            physical: None,
            power: None,
            range: None,
        }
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
            Protocol::Ftms => Write {
                to: ftms::CONTROL_POINT,
                bytes: ftms::control::target_power(w as i16),
            },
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
        if self.protocol == Protocol::Zwift {
            let physical = (
                (wish.gear_ratio * 10_000.0).round().max(0.0) as u32,
                (wish.bike_kg * 100.0).round().max(0.0) as u32,
                (wish.rider_kg * 100.0).round().max(0.0) as u32,
            );
            if self.physical != Some(physical) {
                self.physical = Some(physical);
                out.push(Write {
                    to: zwift::SYNC_RX_CHARACTERISTIC,
                    bytes: zt::physical(wish.gear_ratio, wish.bike_kg, wish.rider_kg),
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
                Protocol::Ftms => Write {
                    to: ftms::CONTROL_POINT,
                    bytes: ftms::control::simulation(0.0, grade_pct, 0.004, 0.51),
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
        self.characteristic(ftms::CONTROL_POINT)?;
        let granted = self.ftms(ftms::control::request_control()).await;
        match granted {
            Some(r) if r.succeeded() => {
                // Some trainers do not need it, or do not know it.
                self.ftms(ftms::control::start()).await;
                Some(Protocol::Ftms)
            }
            Some(r) => {
                self.status(format!("control refused (FTMS result {})", r.result));
                None
            }
            None => {
                self.status("no answer to the request for control".to_string());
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

    /// Applies the wishes to a trainer under control until it goes or
    /// control is not wished for any more.
    async fn ride(&mut self, protocol: Protocol) -> Gone {
        let start = Instant::now();
        let range = self.power_range().await;
        let mut plan = Plan::new(protocol).with_range(range);
        loop {
            let wish = *self.wish.borrow_and_update();
            if !wish.control {
                return Gone::NotWished;
            }
            for w in plan.writes(&wish, start.elapsed().as_secs_f64()) {
                if protocol == Protocol::Ftms {
                    let what = match w.bytes.first() {
                        Some(&ftms::control::SET_TARGET_POWER) => "power target",
                        _ => "simulation",
                    };
                    if let Some(r) = self.ftms(w.bytes).await
                        && !r.succeeded()
                    {
                        self.status(format!("{what} refused (FTMS result {})", r.result));
                    }
                } else if !self.write(w.to, &w.bytes).await {
                    return Gone::Lost;
                }
            }
            tokio::select! {
                alive = Self::changed(&mut self.wish) => if !alive { return Gone::NotWished },
                answer = self.answers.recv() => if answer.is_none() { return Gone::Lost },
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
            let gone = self.ride(protocol).await;
            self.control(None);
            if let (Gone::NotWished, Protocol::Ftms) = (gone, protocol) {
                self.ftms(ftms::control::reset()).await;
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
        for protocol in [Protocol::Zwift, Protocol::Ftms] {
            let mut plan = Plan::new(protocol);
            let first = plan.writes(&erg(150), 0.0);
            assert_eq!(first.len(), 1, "{protocol:?}");
            let expected = match protocol {
                Protocol::Zwift => Write {
                    to: zwift::SYNC_RX_CHARACTERISTIC,
                    bytes: zt::power_target(150),
                },
                Protocol::Ftms => Write {
                    to: ftms::CONTROL_POINT,
                    bytes: ftms::control::target_power(150),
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
        assert!(!Protocol::Ftms.gears());
    }
}
