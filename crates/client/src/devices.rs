//! The bike's devices, as the game sees them: latest trainer readings,
//! heart rate, Zwift controller state, connection status; and what the
//! game wants of the trainer ([`Devices::wish`]), which the feed only
//! writes to it once the player asked for its resistance.

use std::collections::HashMap;
use std::sync::Mutex;

use bevy::app::{AppExit, OnAppExitSystems};
use bevy::prelude::*;
use rustine_hub::control::{Protocol, Wish};
use rustine_hub::feed::{Event, Feed};
use rustine_proto::DeviceKind;
use rustine_proto::zwift::{AnalogInput, RideState, Shifter};

use crate::Args;
use crate::i18n::{t, tr};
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

#[derive(Resource, Default)]
pub struct Devices {
    feed: Option<Mutex<Feed>>,
    pub status: String,
    pub trainer: Option<String>,
    pub controllers: Vec<String>,
    pub heart_strap: Option<String>,
    power_w: Option<(f64, f32)>,
    cadence_rpm: Option<(f64, f32)>,
    heart_rate: Option<(f64, u16)>,
    ride: HashMap<String, RideState>,
    /// How the trainer is driven; none while it is only read.
    pub control: Option<Protocol>,
    /// The virtual gear, on a trainer that has them.
    pub gear: Gear,
    shifter: Shifter,
    /// Gears asked for with the shifters since the ride last looked.
    shifts: i32,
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
}

pub struct DevicesPlugin;

impl Plugin for DevicesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Devices>()
            .add_systems(Startup, start)
            .add_systems(PreUpdate, drain)
            .add_systems(Last, stop.in_set(OnAppExitSystems));
    }
}

/// The game ends: the trainer is handed back and every device let go
/// now, while the game waits for it, rather than whenever what is left
/// of the game goes.
fn stop(mut exits: MessageReader<AppExit>, mut devices: ResMut<Devices>) {
    if exits.read().next().is_some() {
        drop(devices.feed.take());
    }
}

fn start(args: Res<Args>, mut devices: ResMut<Devices>) {
    if args.no_bluetooth {
        devices.status = t("devices.bluetooth_off").to_string();
        return;
    }
    devices.status = t("devices.bluetooth_starting").to_string();
    devices.feed = Some(Mutex::new(Feed::start(args.adapter)));
}

fn drain(time: Res<Time<Real>>, mut devices: ResMut<Devices>) {
    let now = time.elapsed_secs_f64();
    let events: Vec<Event> = match &devices.feed {
        Some(feed) => match feed.lock() {
            Ok(feed) => feed.drain().collect(),
            Err(_) => return,
        },
        None => return,
    };
    for event in events {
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
            _ => {}
        }
        match event {
            Event::Status(s) => devices.status = s,
            Event::Connected { device } => {
                devices.status = tr!("devices.connected", name = device.name);
                match device.kind {
                    DeviceKind::FtmsTrainer | DeviceKind::CyclingPower => {
                        devices.trainer = Some(device.name)
                    }
                    DeviceKind::ZwiftController(t) => {
                        devices.controllers.push(t.label().to_string())
                    }
                    DeviceKind::HeartRate => devices.heart_strap = Some(device.name),
                }
            }
            Event::Disconnected { device } => {
                devices.status = tr!("devices.disconnected", name = device.name);
                match device.kind {
                    DeviceKind::FtmsTrainer | DeviceKind::CyclingPower => {
                        devices.trainer = None;
                        devices.control = None;
                    }
                    DeviceKind::ZwiftController(t) => {
                        let label = t.label();
                        devices.controllers.retain(|c| c != label);
                        devices.ride.remove(&device.address.to_string());
                    }
                    DeviceKind::HeartRate => devices.heart_strap = None,
                }
            }
            Event::Trainer(d) => {
                if let Some(p) = d.power_w {
                    devices.power_w = Some((now, f32::from(p.max(0))));
                }
                if let Some(c) = d.cadence_rpm {
                    devices.cadence_rpm = Some((now, c));
                }
            }
            Event::HeartRate { bpm } => devices.heart_rate = Some((now, bpm)),
            Event::Ride { from, state } => {
                devices.ride.insert(from.to_string(), state);
                // The left controller relays the right one: a press is
                // counted once, however many report it.
                let held = devices.ride.values().fold(0, |all, s| all | s.pressed);
                let shift = devices.shifter.shift(held);
                devices.shifts += shift;
            }
            Event::Control { protocol, .. } => devices.control = protocol,
            Event::Raw { .. } => {}
        }
    }
}
