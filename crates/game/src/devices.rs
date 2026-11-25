//! The bike's devices, as the game sees them: latest trainer readings,
//! heart rate, Zwift controller state, connection status; and what the
//! game wants of the trainer ([`Devices::wish`]), which the feed only
//! writes to it while the player has its resistance follow the road.
//!
//! What the game shell does: start it, drain it every frame, and stop it
//! when the game ends.

use std::collections::HashMap;
use std::sync::Mutex;

use rustine_hub::control::{Protocol, Wish};
use rustine_hub::feed::{DeviceInfo, Event, Feed};
use rustine_proto::DeviceKind;
use rustine_proto::zwift::{AnalogInput, RideState, Shifter};
use tracing::info;

use crate::i18n::t;
use crate::nav::{Buttons, Move};
use crate::tr;
use crate::trainer::Gear;

/// Readings older than this are treated as gone (the trainer stopped
/// talking).
const STALE_S: f64 = 3.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Paddles {
    pub left_pull: f32,
    pub right_pull: f32,
    /// The harder of the two paddles pushed in.
    pub push: f32,
}

/// A device connected during this run, and what it said of itself: what
/// the game may tell of it (`telemetry.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub kind: DeviceKind,
    pub name: String,
    pub info: DeviceInfo,
    /// How it was driven, a trainer that was.
    pub protocol: Option<Protocol>,
}

#[derive(Default)]
pub struct Devices {
    feed: Option<Mutex<Feed>>,
    /// Every device connected during this run.
    pub seen: Vec<Seen>,
    /// The Bluetooth adapter, as the system names it.
    pub adapter: Option<String>,
    pub status: String,
    pub trainer: Option<String>,
    pub controllers: Vec<String>,
    pub heart_strap: Option<String>,
    /// The heart rate monitor gave no heart rate, or stopped, and was let
    /// go: a watch not broadcasting it, as far as the game can tell. Until
    /// a heart rate comes again.
    pub heart_silent: bool,
    power_w: Option<(f64, f32)>,
    cadence_rpm: Option<(f64, f32)>,
    heart_rate: Option<(f64, u16)>,
    ride: HashMap<String, RideState>,
    /// How the trainer is driven; none while it is only read.
    pub control: Option<Protocol>,
    /// The trainer says it holds a power asked (ERG): a session may be
    /// ridden so.
    pub holds_power: bool,
    /// The virtual gear, on a trainer that has them.
    pub gear: Gear,
    shifter: Shifter,
    /// Gears asked for with the shifters since the ride last looked.
    shifts: i32,
    /// The buttons, as moves through the menus.
    buttons: Buttons,
}

impl Devices {
    fn fresh<T: Copy>(value: Option<(f64, T)>, now: f64) -> Option<T> {
        value.filter(|(t, _)| now - t < STALE_S).map(|(_, v)| v)
    }

    pub fn power_w(&self, now: f64) -> Option<f32> {
        Self::fresh(self.power_w, now)
    }

    pub fn cadence_rpm(&self, now: f64) -> Option<f32> {
        Self::fresh(self.cadence_rpm, now)
    }

    pub fn heart_rate(&self, now: f64) -> Option<u16> {
        Self::fresh(self.heart_rate, now)
    }

    /// How many of the three kinds of device found on a bike are found:
    /// the trainer, the controllers, the heart strap.
    pub fn found(&self) -> usize {
        usize::from(self.trainer.is_some())
            + usize::from(!self.controllers.is_empty())
            + usize::from(self.heart_strap.is_some())
    }

    /// Whether the game looks for devices at all.
    pub fn bluetooth_on(&self) -> bool {
        self.feed.is_some()
    }

    /// Whether the trainer shifts virtual gears.
    pub fn gears(&self) -> bool {
        self.control.is_some_and(Protocol::gears)
    }

    /// The gears asked for with the Ride's shifters since the last call:
    /// -1 a gear easier, +1 harder.
    pub fn take_shifts(&mut self) -> i32 {
        std::mem::take(&mut self.shifts)
    }

    /// The moves made with the Ride's buttons since the last call, at
    /// `now` (the game's clock, seconds); the shifters' only `in_menus`.
    pub fn moves(&mut self, now: f64, in_menus: bool) -> Vec<Move> {
        self.buttons.take(now, in_menus)
    }

    /// What the game wants of the trainer from now on.
    pub fn wish(&self, wish: Wish) {
        if let Some(Ok(feed)) = self.feed.as_ref().map(Mutex::lock) {
            feed.wish(wish);
        }
    }

    /// The paddles: how far each is pulled out and how hard any is pushed
    /// in, 0 to 1. The left controller relays the right paddle, so each
    /// paddle keeps its strongest report across controllers.
    pub fn paddles(&self) -> Paddles {
        let mut p = Paddles::default();
        for state in self.ride.values() {
            for a in &state.analog {
                match a.slot {
                    AnalogInput::LEFT_PADDLE => p.left_pull = p.left_pull.max(a.pull()),
                    AnalogInput::RIGHT_PADDLE => p.right_pull = p.right_pull.max(a.pull()),
                    _ => continue,
                }
                p.push = p.push.max(a.push());
            }
        }
        p
    }

    /// Starts looking for the devices, unless the game was told not to
    /// (`--no-bluetooth`).
    pub fn start(&mut self, bluetooth: bool, adapter: usize) {
        if !bluetooth {
            self.status = t("devices.bluetooth_off").to_string();
            return;
        }
        self.status = t("devices.bluetooth_starting").to_string();
        self.feed = Some(Mutex::new(Feed::start(adapter)));
    }

    /// The game ends: the trainer is handed back and every device let go
    /// now, while the game waits for it, rather than whenever what is left
    /// of the game goes.
    pub fn stop(&mut self) {
        drop(self.feed.take());
    }

    /// Takes in what the devices said since the last call; `now` is the
    /// game's clock, seconds.
    pub fn drain(&mut self, now: f64) {
        let events: Vec<Event> = match &self.feed {
            Some(feed) => match feed.lock() {
                Ok(feed) => feed.drain().collect(),
                Err(_) => return,
            },
            None => return,
        };
        for event in events {
            self.take(event, now);
        }
    }

    /// Takes in one thing the devices said, at `now`.
    fn take(&mut self, event: Event, now: f64) {
        match &event {
            Event::Status(s) => info!("bluetooth: {s}"),
            Event::Connected { device } => info!(
                "bluetooth: connected to {} ({:?})",
                device.name, device.kind
            ),
            Event::Disconnected { device } => {
                info!("bluetooth: lost {} ({:?})", device.name, device.kind)
            }
            Event::Control { device, protocol } => match protocol {
                Some(p) => info!("trainer: {} driven ({p:?})", device.name),
                None => info!("trainer: {} only read", device.name),
            },
            Event::Silent { device } => info!(
                "bluetooth: {} is connected but gives no heart rate",
                device.name
            ),
            _ => {}
        }
        match event {
            Event::Status(s) => self.status = s,
            Event::Connected { device } => {
                self.status = tr!("devices.connected", name = device.name);
                if !self
                    .seen
                    .iter()
                    .any(|s| s.kind == device.kind && s.name == device.name)
                {
                    self.seen.push(Seen {
                        kind: device.kind,
                        name: device.name.clone(),
                        info: DeviceInfo::default(),
                        protocol: None,
                    });
                }
                match device.kind {
                    DeviceKind::FtmsTrainer | DeviceKind::CyclingPower => {
                        self.trainer = Some(device.name)
                    }
                    DeviceKind::ZwiftController(t) => self.controllers.push(t.label().to_string()),
                    DeviceKind::HeartRate => self.heart_strap = Some(device.name),
                }
            }
            Event::Disconnected { device } => {
                self.status = tr!("devices.disconnected", name = device.name);
                match device.kind {
                    DeviceKind::FtmsTrainer | DeviceKind::CyclingPower => {
                        self.trainer = None;
                        self.control = None;
                        self.holds_power = false;
                    }
                    DeviceKind::ZwiftController(t) => {
                        let label = t.label();
                        self.controllers.retain(|c| c != label);
                        self.ride.remove(&device.address.to_string());
                        // What it held is let go.
                        let held = self.ride.values().fold(0, |all, s| all | s.pressed);
                        self.buttons.feed(held, now);
                    }
                    DeviceKind::HeartRate => self.heart_strap = None,
                }
            }
            Event::Trainer(d) => {
                if let Some(p) = d.power_w {
                    self.power_w = Some((now, f32::from(p.max(0))));
                }
                if let Some(c) = d.cadence_rpm {
                    self.cadence_rpm = Some((now, c));
                }
            }
            Event::HeartRate { bpm } => {
                self.heart_rate = Some((now, bpm));
                self.heart_silent = false;
            }
            Event::Silent { device } => {
                self.heart_silent = device.kind == DeviceKind::HeartRate;
            }
            Event::Ride { from, state } => {
                self.ride.insert(from.to_string(), state);
                // The left controller relays the right one: a press is
                // counted once, however many report it.
                let held = self.ride.values().fold(0, |all, s| all | s.pressed);
                let shift = self.shifter.shift(held);
                self.shifts += shift;
                self.buttons.feed(held, now);
            }
            Event::Control { device, protocol } => {
                self.control = protocol;
                if let (Some(protocol), Some(seen)) = (
                    protocol,
                    self.seen.iter_mut().find(|s| s.name == device.name),
                ) {
                    seen.protocol = Some(protocol);
                }
            }
            Event::Described { device, info } => {
                info!(
                    "bluetooth: {} is {} {}, firmware {}",
                    device.name,
                    info.manufacturer.as_deref().unwrap_or("?"),
                    info.model.as_deref().unwrap_or("?"),
                    info.firmware.as_deref().unwrap_or("?")
                );
                if let Some(seen) = self
                    .seen
                    .iter_mut()
                    .find(|s| s.kind == device.kind && s.name == device.name)
                {
                    seen.info = info;
                }
            }
            Event::HoldsPower { device, range } => {
                info!(
                    "trainer: {} holds a power asked (ERG){}",
                    device.name,
                    range.map_or(String::new(), |r| format!(", {} to {} W", r.min_w, r.max_w))
                );
                self.holds_power = true;
            }
            Event::Adapter(name) => {
                info!("bluetooth: adapter {name}");
                self.adapter = Some(name);
            }
            Event::Raw { .. } => {}
        }
    }

    /// Shifts by `by` gears (the keyboard's), and by those the Ride's
    /// shifters asked for, during a ride (`riding`) and on a trainer that
    /// has gears; presses elsewhere are let go.
    pub fn shift(&mut self, by: i32, riding: bool) {
        let by = by + self.take_shifts();
        if by != 0 && riding && self.gears() {
            self.gear = self.gear.shifted(by);
        }
    }
}

#[cfg(test)]
mod tests {
    use rustine_hub::feed::Device;

    use super::*;

    #[test]
    fn three_kinds_of_device_are_counted() {
        let mut devices = Devices::default();
        assert_eq!(devices.found(), 0);
        devices.trainer = Some("KICKR CORE".to_string());
        // Both controllers of a Ride are one kind.
        devices.controllers = vec!["Ride (gauche)".to_string(), "Ride (droite)".to_string()];
        assert_eq!(devices.found(), 2);
        devices.heart_strap = Some("HRM".to_string());
        assert_eq!(devices.found(), 3);
    }

    #[test]
    fn a_watch_that_gives_no_heart_rate_is_said_silent_until_it_does() {
        let mut devices = Devices::default();
        let watch = Device {
            address: Default::default(),
            kind: DeviceKind::HeartRate,
            name: "fenix 6X Sapphire".to_string(),
        };
        devices.take(
            Event::Connected {
                device: watch.clone(),
            },
            0.0,
        );
        assert!(!devices.heart_silent);
        devices.take(Event::HeartRate { bpm: 56 }, 1.0);
        // It stops (an activity started on the watch): said, then let go,
        // and still said once connected again, until a heart rate comes.
        devices.take(
            Event::Silent {
                device: watch.clone(),
            },
            30.0,
        );
        assert!(devices.heart_silent);
        devices.take(
            Event::Disconnected {
                device: watch.clone(),
            },
            30.0,
        );
        assert!(devices.heart_silent && devices.heart_strap.is_none());
        assert_eq!(devices.heart_rate(30.0), None);
        devices.take(
            Event::Connected {
                device: watch.clone(),
            },
            45.0,
        );
        assert!(devices.heart_silent);
        devices.take(Event::HeartRate { bpm: 118 }, 46.0);
        assert!(!devices.heart_silent);
        assert_eq!(devices.heart_rate(46.5), Some(118));
    }
}
