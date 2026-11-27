//! What the game finds a device can do, the first time a model of it is
//! connected (in a firmware): a trainer's power, cadence and road (what
//! needs the legs, settled once they turned), the controllers' firmware,
//! a heart rate monitor's heart rate, or a device of sport the game does
//! not know. Told once to the player (`menus/feedback.rs`'
//! `Form::Device`): 100 % compatible, or what does not work, with what a
//! report of it would say (its layout, its first values, what it refused,
//! never a serial number) for its makers to be looked at by ours.
//!
//! Nothing here writes to anything: it watches what the feed says.

use std::collections::HashMap;

use rustine_hub::control::{Protocol, Refusal};
use rustine_hub::feed::{DeviceInfo, Event};
use rustine_proto::DeviceKind;
use rustine_proto::zwift::ControllerType;

/// How long the legs turn on a trainer before what it did is told, even
/// where something was not seen, seconds.
const ACTIVE_S: f64 = 90.0;
/// How long the legs turn on a trainer driven with nothing refused before
/// its road is said to be followed, seconds.
const FOLLOWED_S: f64 = 20.0;
/// How long a controller is given to say its firmware, seconds.
const CONTROLLER_S: f64 = 10.0;
/// The newest firmware of the Zwift Ride's controllers Rustine works with:
/// newer ones only answer Zwift.
pub const RIDE_FIRMWARE: (u32, u32, u32) = (1, 2, 0);
/// As much as a report says of a device, bytes.
const REPORT_BYTES: usize = 24 << 10;

/// What a verdict is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Trainer,
    Controllers,
    Heart,
    /// A device of sport the game does not know.
    Unknown,
}

/// One thing a verdict says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    PowerMeasured,
    /// Estimated from the cadence: it measures none.
    PowerEstimated,
    PowerNone,
    Cadence,
    CadenceNone,
    RoadFollowed,
    /// The settings' box is unticked: not tried.
    RoadUnticked,
    RoadRefused,
    ControlRefused,
    /// Virtual gears, or none.
    Gears(bool),
    /// It holds a power asked (ERG), or not.
    Erg(bool),
    /// The controllers' firmware.
    Firmware(String),
    /// Their firmware is not to be updated.
    DontUpdate,
    /// Their firmware keeps them to Zwift.
    Locked,
    /// Their firmware is newer than the newest Rustine works with.
    TooNew(String),
    /// Their buttons are not read: only the Zwift Ride's are.
    ButtonsUnread,
    HeartRate,
    /// A monitor that gives no heart rate (a watch not broadcasting it).
    HeartSilent,
    /// The game does not know how to speak to it.
    Unknown,
}

impl Line {
    /// Whether it works (`Some(true)`), does not (`Some(false)`), or is
    /// only said.
    pub fn works(&self) -> Option<bool> {
        match self {
            Self::PowerMeasured | Self::Cadence | Self::RoadFollowed | Self::HeartRate => {
                Some(true)
            }
            Self::PowerEstimated
            | Self::PowerNone
            | Self::CadenceNone
            | Self::RoadRefused
            | Self::ControlRefused
            | Self::Locked
            | Self::TooNew(_)
            | Self::ButtonsUnread
            | Self::HeartSilent
            | Self::Unknown => Some(false),
            Self::RoadUnticked
            | Self::Gears(_)
            | Self::Erg(_)
            | Self::Firmware(_)
            | Self::DontUpdate => None,
        }
    }

    /// As a report says it, in English, for the administrators.
    fn said(&self) -> String {
        match self {
            Self::PowerMeasured => "power measured".to_string(),
            Self::PowerEstimated => "no power measured: estimated from the cadence".to_string(),
            Self::PowerNone => "no power received".to_string(),
            Self::Cadence => "cadence received".to_string(),
            Self::CadenceNone => "no cadence received".to_string(),
            Self::RoadFollowed => "the road followed".to_string(),
            Self::RoadUnticked => "the road not tried (unticked)".to_string(),
            Self::RoadRefused => "the road refused".to_string(),
            Self::ControlRefused => "control refused".to_string(),
            Self::Gears(on) => format!("virtual gears: {on}"),
            Self::Erg(on) => format!("ERG: {on}"),
            Self::Firmware(firmware) => format!("firmware {firmware}"),
            Self::DontUpdate => "not to be updated".to_string(),
            Self::Locked => "locked to Zwift".to_string(),
            Self::TooNew(firmware) => format!("firmware {firmware}, newer than supported"),
            Self::ButtonsUnread => "buttons not read (only the Ride's are)".to_string(),
            Self::HeartRate => "heart rate received".to_string(),
            Self::HeartSilent => "no heart rate".to_string(),
            Self::Unknown => "a device of sport the game does not know".to_string(),
        }
    }
}

/// What the game found a device can do.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    /// What the settings remember it by (`Config::devices_told`): its
    /// kind, maker, model and firmware, never its own number.
    pub key: String,
    /// Its name, as the player knows it.
    pub name: String,
    pub kind: Kind,
    pub lines: Vec<Line>,
    /// What a report of it says: what went wrong, then what it is made
    /// of, its first values and what it refused.
    pub report: String,
}

impl Verdict {
    /// Whether all of it works.
    pub fn whole(&self) -> bool {
        self.lines.iter().all(|line| line.works() != Some(false))
    }

    /// What goes first in a report: the device and what does not work.
    pub fn gist(&self) -> String {
        let lines: Vec<String> = self.lines.iter().map(Line::said).collect();
        format!(
            "Device: {} ({:?})\n{}",
            self.name,
            self.kind,
            lines.join("; ")
        )
    }
}

/// What is watched of one device.
#[derive(Debug, Clone)]
struct Watch {
    kind: DeviceKind,
    name: String,
    since: f64,
    info: Option<DeviceInfo>,
    layout: String,
    /// The first values its characteristics notified.
    samples: Vec<(String, Vec<u8>)>,
    refusals: Vec<Refusal>,
    /// Seconds the legs turned, and when last heard.
    active_s: f64,
    heard: Option<f64>,
    power: bool,
    cadence: bool,
    control: Option<Protocol>,
    /// The legs' seconds when it was taken.
    taken_at: Option<f64>,
    holds_power: bool,
    locked: bool,
    heart: bool,
    silent: bool,
    told: bool,
}

impl Watch {
    fn new(kind: DeviceKind, name: &str, now: f64) -> Self {
        Self {
            kind,
            name: name.to_string(),
            since: now,
            info: None,
            layout: String::new(),
            samples: Vec::new(),
            refusals: Vec::new(),
            active_s: 0.0,
            heard: None,
            power: false,
            cadence: false,
            control: None,
            taken_at: None,
            holds_power: false,
            locked: false,
            heart: false,
            silent: false,
            told: false,
        }
    }
}

/// A name without the number a device adds to its model's
/// (`KICKR CORE 7519`, `Domyos-Bike-1740`): its last word, where it is
/// four characters long or more with a figure, and not the only one.
pub fn model_of(name: &str) -> String {
    let name = name.trim();
    let cut = name
        .rfind(|c: char| c.is_whitespace() || c == '-' || c == '_')
        .filter(|at| {
            let last = &name[at + 1..];
            last.len() >= 4 && last.chars().any(|c| c.is_ascii_digit())
        });
    match cut {
        Some(at) => name[..at].trim_end().to_string(),
        None => name.to_string(),
    }
}

/// A firmware's version, as its three first figures.
fn version(firmware: &str) -> Option<(u32, u32, u32)> {
    let mut figures = firmware
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['.', '-', ' '])
        .map(|part| part.parse::<u32>().ok());
    Some((
        figures.next()??,
        figures.next().flatten().unwrap_or(0),
        figures.next().flatten().unwrap_or(0),
    ))
}

/// A controller's family, as a verdict says it: a Ride's two sides are
/// one.
fn family(kind: ControllerType) -> &'static str {
    match kind {
        ControllerType::RideLeft | ControllerType::RideRight => "Zwift Ride",
        ControllerType::PlayLeft | ControllerType::PlayRight | ControllerType::PlayFw2 => {
            "Zwift Play"
        }
        ControllerType::Click => "Zwift Click",
        ControllerType::ClickV2Left | ControllerType::ClickV2Right => "Zwift Click V2",
        ControllerType::Other(_) => "Zwift",
    }
}

/// What the game watches of the devices, and the verdicts ready.
#[derive(Debug, Default)]
pub struct Compat {
    /// By the device's address.
    watched: HashMap<String, Watch>,
    /// The verdicts ready to be told, and the keys told this run.
    ready: Vec<Verdict>,
    told: Vec<String>,
}

impl Compat {
    /// Takes in what the feed said, at `now` (seconds).
    pub fn take(&mut self, event: &Event, now: f64) {
        match event {
            // Connected again (a trainer handed back is, to be read only):
            // what was seen of it stays.
            Event::Connected { device } => {
                self.watched
                    .entry(device.address.to_string())
                    .or_insert_with(|| Watch::new(device.kind, &device.name, now));
            }
            Event::Described { device, info } => {
                if let Some(watch) = self.watched.get_mut(&device.address.to_string()) {
                    watch.info = Some(info.clone());
                }
            }
            Event::Layout { device, layout } => {
                if let Some(watch) = self.watched.get_mut(&device.address.to_string()) {
                    watch.layout = layout.clone();
                }
            }
            Event::Sample {
                from,
                characteristic,
                value,
            } => {
                if let Some(watch) = self.watched.get_mut(&from.to_string())
                    && watch.samples.len() < 40
                {
                    watch
                        .samples
                        .push((characteristic.to_string(), value.clone()));
                }
            }
            Event::Trainer(data) => {
                // The one trainer connected says it.
                if let Some(watch) = self.watched.values_mut().find(|w| w.kind.is_trainer()) {
                    let power = data.power_w.is_some_and(|p| p > 0);
                    let cadence = data.cadence_rpm.is_some_and(|c| c > 0.0);
                    if power || cadence {
                        if let Some(heard) = watch.heard {
                            watch.active_s += (now - heard).clamp(0.0, 1.0);
                        }
                        watch.heard = Some(now);
                    }
                    watch.power |= power;
                    watch.cadence |= cadence;
                }
            }
            Event::Control { device, protocol } => {
                if let Some(watch) = self.watched.get_mut(&device.address.to_string()) {
                    watch.control = *protocol;
                    if protocol.is_some() && watch.taken_at.is_none() {
                        watch.taken_at = Some(watch.active_s);
                    }
                }
            }
            Event::HoldsPower { device, .. } => {
                if let Some(watch) = self.watched.get_mut(&device.address.to_string()) {
                    watch.holds_power = true;
                }
            }
            Event::Refused { device, what } => {
                if let Some(watch) = self.watched.get_mut(&device.address.to_string()) {
                    watch.refusals.push(*what);
                }
            }
            Event::Locked { device } => {
                let mut watch = Watch::new(device.kind, &device.name, now);
                watch.locked = true;
                self.watched.insert(device.address.to_string(), watch);
            }
            Event::HeartRate { .. } => {
                for watch in self.watched.values_mut() {
                    if watch.kind == DeviceKind::HeartRate {
                        watch.heart = true;
                    }
                }
            }
            Event::Silent { device } => {
                if let Some(watch) = self.watched.get_mut(&device.address.to_string()) {
                    watch.silent = true;
                }
            }
            Event::Unknown { name, services } => {
                let name = name.clone().unwrap_or_else(|| "?".to_string());
                let advertised: Vec<String> = services.iter().map(ToString::to_string).collect();
                let key = format!("unknown|{}|{}", model_of(&name), advertised.join(","));
                let report = format!(
                    "{name}, not connected to\nadvertised: {}",
                    advertised.join(", ")
                );
                self.tell(Verdict {
                    key,
                    name: model_of(&name),
                    kind: Kind::Unknown,
                    lines: vec![Line::Unknown],
                    report,
                });
            }
            _ => {}
        }
    }

    /// Tells a verdict, unless its key was told this run.
    fn tell(&mut self, verdict: Verdict) {
        if !self.told.contains(&verdict.key) {
            self.told.push(verdict.key.clone());
            self.ready.push(verdict);
        }
    }

    /// Settles what can be, at `now`: whether the trainer's road is asked
    /// (`resistance`, the settings' box) and its power estimated now
    /// (`estimating`).
    pub fn settle(&mut self, now: f64, resistance: bool, estimating: bool) {
        let mut verdicts = Vec::new();
        for watch in self.watched.values_mut().filter(|w| !w.told) {
            let lines = match watch.kind {
                kind if kind.is_trainer() => trainer_lines(watch, resistance, estimating),
                DeviceKind::ZwiftController(kind) => controller_lines(watch, kind, now),
                DeviceKind::HeartRate => heart_lines(watch),
                _ => None,
            };
            if let Some(lines) = lines {
                watch.told = true;
                verdicts.push(verdict(watch, lines));
            }
        }
        for verdict in verdicts {
            self.tell(verdict);
        }
    }

    /// The verdicts settled since the last call.
    pub fn take_ready(&mut self) -> Vec<Verdict> {
        std::mem::take(&mut self.ready)
    }
}

/// A trainer's lines, once settled: all it needs seen, or the legs having
/// turned long enough.
fn trainer_lines(watch: &Watch, resistance: bool, estimating: bool) -> Option<Vec<Line>> {
    let refused_control = watch
        .refusals
        .iter()
        .any(|r| matches!(r, Refusal::Control(_)));
    let refused_road = watch.refusals.iter().any(|r| matches!(r, Refusal::Road(_)));
    let followed = watch.control.is_some()
        && watch
            .taken_at
            .is_some_and(|at| watch.active_s - at >= FOLLOWED_S)
        && !refused_road;
    let road_settled = !resistance || refused_control || refused_road || followed;
    let seen_all = watch.power && watch.cadence && road_settled;
    if !seen_all && watch.active_s < ACTIVE_S {
        return None;
    }
    let mut lines = vec![
        if watch.power {
            Line::PowerMeasured
        } else if estimating {
            Line::PowerEstimated
        } else {
            Line::PowerNone
        },
        if watch.cadence {
            Line::Cadence
        } else {
            Line::CadenceNone
        },
    ];
    lines.push(if !resistance {
        Line::RoadUnticked
    } else if refused_control || (watch.control.is_none() && !refused_road) {
        Line::ControlRefused
    } else if refused_road {
        Line::RoadRefused
    } else {
        Line::RoadFollowed
    });
    if watch.control.is_some() {
        lines.push(Line::Gears(watch.control == Some(Protocol::Zwift)));
    }
    lines.push(Line::Erg(watch.holds_power));
    Some(lines)
}

/// The controllers' lines, once their firmware is said or locked.
fn controller_lines(watch: &Watch, kind: ControllerType, now: f64) -> Option<Vec<Line>> {
    if watch.locked {
        return Some(vec![Line::Locked]);
    }
    let firmware = watch.info.as_ref().and_then(|info| info.firmware.clone());
    if firmware.is_none() && now - watch.since < CONTROLLER_S {
        return None;
    }
    let ride = matches!(kind, ControllerType::RideLeft | ControllerType::RideRight);
    if !ride {
        let mut lines = vec![Line::ButtonsUnread];
        lines.extend(firmware.map(Line::Firmware));
        return Some(lines);
    }
    let mut lines = Vec::new();
    match firmware {
        Some(firmware) if version(&firmware).is_some_and(|v| v > RIDE_FIRMWARE) => {
            lines.push(Line::TooNew(firmware));
        }
        Some(firmware) => {
            lines.push(Line::Firmware(firmware));
            lines.push(Line::DontUpdate);
        }
        None => lines.push(Line::DontUpdate),
    }
    Some(lines)
}

/// A heart rate monitor's lines, once a heart rate came or it was silent.
fn heart_lines(watch: &Watch) -> Option<Vec<Line>> {
    if watch.heart {
        Some(vec![Line::HeartRate])
    } else if watch.silent {
        Some(vec![Line::HeartSilent])
    } else {
        None
    }
}

/// The verdict on a device watched: its key, and its report.
fn verdict(watch: &Watch, lines: Vec<Line>) -> Verdict {
    let (kind, name) = match watch.kind {
        DeviceKind::ZwiftController(controller) => {
            (Kind::Controllers, family(controller).to_string())
        }
        DeviceKind::HeartRate => (Kind::Heart, model_of(&watch.name)),
        _ => (Kind::Trainer, model_of(&watch.name)),
    };
    let info = watch.info.clone().unwrap_or_default();
    let key = format!(
        "{kind:?}|{}|{}|{}",
        info.manufacturer.as_deref().unwrap_or(""),
        info.model.clone().unwrap_or_else(|| name.clone()),
        info.firmware.as_deref().unwrap_or(""),
    )
    .to_lowercase();
    let mut report = watch.layout.clone();
    if report.is_empty() {
        report = format!("{} ({})\n", watch.name, watch.kind.label());
    }
    if !watch.samples.is_empty() {
        report += "first values:\n";
        for (characteristic, value) in &watch.samples {
            report += &format!("  {}: {}\n", characteristic, rustine_proto::hex(value));
        }
    }
    if !watch.refusals.is_empty() {
        report += &format!("refused: {:?}\n", watch.refusals);
    }
    if let Some(protocol) = watch.control {
        report += &format!("driven with {protocol:?}\n");
    }
    if report.len() > REPORT_BYTES {
        let mut cut = REPORT_BYTES;
        while !report.is_char_boundary(cut) {
            cut -= 1;
        }
        report.truncate(cut);
    }
    Verdict {
        key,
        name,
        kind,
        lines,
        report,
    }
}

/// A verdict to look at (`--preview device`, `device-whole`): an exercise
/// bike that does not do all, or a trainer that does.
pub fn preview(whole: bool) -> Verdict {
    let (name, lines) = if whole {
        (
            "KICKR CORE",
            vec![
                Line::PowerMeasured,
                Line::Cadence,
                Line::RoadFollowed,
                Line::Gears(true),
                Line::Erg(true),
            ],
        )
    } else {
        (
            "Domyos-Bike",
            vec![
                Line::PowerEstimated,
                Line::Cadence,
                Line::RoadRefused,
                Line::Gears(false),
                Line::Erg(false),
            ],
        )
    };
    Verdict {
        key: format!("preview|{name}"),
        name: name.to_string(),
        kind: Kind::Trainer,
        lines,
        report: format!("{name} (FTMS trainer)\nservice 0x1826\n  0x2ad2 [notify]\n"),
    }
}

#[cfg(test)]
mod tests {
    use rustine_hub::feed::{Device, TrainerData};

    use super::*;

    fn device(kind: DeviceKind, name: &str, last: u8) -> Device {
        Device {
            address: format!("00:00:00:00:00:{last:02x}").parse().unwrap(),
            kind,
            name: name.to_string(),
        }
    }

    fn pedalling(power: Option<i16>) -> Event {
        Event::Trainer(TrainerData {
            power_w: power,
            cadence_rpm: Some(85.0),
            speed_kmh: Some(30.0),
        })
    }

    /// Pedals for `seconds`, from `from`, a value a second.
    fn ride(compat: &mut Compat, from: f64, seconds: u32, power: Option<i16>) -> f64 {
        for k in 0..=seconds {
            compat.take(&pedalling(power), from + f64::from(k));
        }
        from + f64::from(seconds)
    }

    #[test]
    fn a_trainer_that_does_it_all_is_said_whole_once_the_legs_turned() {
        let mut compat = Compat::default();
        let kickr = device(DeviceKind::FtmsTrainer, "KICKR CORE 7519", 1);
        compat.take(
            &Event::Connected {
                device: kickr.clone(),
            },
            0.0,
        );
        compat.take(
            &Event::Layout {
                device: kickr.clone(),
                layout: "KICKR CORE 7519 (FTMS trainer)\nservice 0x1826\n".to_string(),
            },
            0.5,
        );
        compat.take(
            &Event::Sample {
                from: kickr.address,
                characteristic: rustine_proto::ftms::INDOOR_BIKE_DATA,
                value: vec![0x44, 0x00],
            },
            0.6,
        );
        compat.take(
            &Event::Control {
                device: kickr.clone(),
                protocol: Some(Protocol::Zwift),
            },
            1.0,
        );
        compat.take(
            &Event::HoldsPower {
                device: kickr.clone(),
                range: None,
            },
            1.0,
        );
        // Nothing before the legs turn.
        compat.settle(5.0, true, false);
        assert!(compat.take_ready().is_empty());
        // Power and cadence at once, the road after twenty seconds.
        let now = ride(&mut compat, 10.0, 10, Some(200));
        compat.settle(now, true, false);
        assert!(compat.take_ready().is_empty());
        let now = ride(&mut compat, now, 15, Some(200));
        compat.settle(now, true, false);
        let told = compat.take_ready();
        assert_eq!(told.len(), 1);
        let verdict = &told[0];
        assert!(verdict.whole());
        assert_eq!(verdict.name, "KICKR CORE");
        assert_eq!(
            verdict.lines,
            [
                Line::PowerMeasured,
                Line::Cadence,
                Line::RoadFollowed,
                Line::Gears(true),
                Line::Erg(true)
            ]
        );
        assert!(verdict.report.contains("service 0x1826"));
        assert!(verdict.report.contains("44 00"));
        // Never told again this run.
        compat.settle(now + 100.0, true, false);
        assert!(compat.take_ready().is_empty());
    }

    #[test]
    fn what_a_bike_does_not_do_is_said_once_the_legs_turned_long_enough() {
        let mut compat = Compat::default();
        let bike = device(DeviceKind::FtmsTrainer, "Domyos-Bike-1740", 2);
        compat.take(
            &Event::Connected {
                device: bike.clone(),
            },
            0.0,
        );
        compat.take(
            &Event::Control {
                device: bike.clone(),
                protocol: Some(Protocol::Ftms),
            },
            1.0,
        );
        compat.take(
            &Event::Refused {
                device: bike.clone(),
                what: Refusal::Road(2),
            },
            2.0,
        );
        // A cadence and no power: told after a minute and a half.
        let now = ride(&mut compat, 3.0, 60, None);
        compat.settle(now, true, true);
        assert!(compat.take_ready().is_empty());
        let now = ride(&mut compat, now, 31, None);
        compat.settle(now, true, true);
        let told = compat.take_ready();
        let verdict = &told[0];
        assert!(!verdict.whole());
        assert_eq!(verdict.name, "Domyos-Bike");
        assert_eq!(
            verdict.lines,
            [
                Line::PowerEstimated,
                Line::Cadence,
                Line::RoadRefused,
                Line::Gears(false),
                Line::Erg(false)
            ]
        );
        assert!(verdict.report.contains("Road(2)"));
        assert!(verdict.gist().contains("estimated"));
    }

    #[test]
    fn a_road_not_asked_is_said_so_and_spoils_nothing() {
        let mut compat = Compat::default();
        let trainer = device(DeviceKind::CyclingPower, "VANRYSEL-HT-0042", 3);
        compat.take(&Event::Connected { device: trainer }, 0.0);
        let now = ride(&mut compat, 1.0, 3, Some(150));
        compat.settle(now, false, false);
        let verdict = compat.take_ready().remove(0);
        assert_eq!(
            verdict.lines,
            [
                Line::PowerMeasured,
                Line::Cadence,
                Line::RoadUnticked,
                Line::Erg(false)
            ]
        );
        assert!(verdict.whole());
    }

    #[test]
    fn controllers_are_told_their_firmware_and_one_side_is_enough() {
        let mut compat = Compat::default();
        let left = device(
            DeviceKind::ZwiftController(ControllerType::RideLeft),
            "Zwift Ride",
            4,
        );
        let right = device(
            DeviceKind::ZwiftController(ControllerType::RideRight),
            "Zwift Ride",
            5,
        );
        let info = |firmware: &str| DeviceInfo {
            manufacturer: Some("Zwift".to_string()),
            model: Some("Zwift Ride".to_string()),
            firmware: Some(firmware.to_string()),
            ..DeviceInfo::default()
        };
        for side in [&left, &right] {
            compat.take(
                &Event::Connected {
                    device: side.clone(),
                },
                0.0,
            );
            compat.take(
                &Event::Described {
                    device: side.clone(),
                    info: info("1.2.0"),
                },
                1.0,
            );
        }
        compat.settle(1.0, true, false);
        let told = compat.take_ready();
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].name, "Zwift Ride");
        assert_eq!(
            told[0].lines,
            [Line::Firmware("1.2.0".to_string()), Line::DontUpdate]
        );
        assert!(told[0].whole());
        // Updated past it: said so, in a run of its own.
        let mut later = Compat::default();
        later.take(
            &Event::Connected {
                device: left.clone(),
            },
            0.0,
        );
        later.take(
            &Event::Described {
                device: left.clone(),
                info: info("1.3.1"),
            },
            1.0,
        );
        later.settle(1.0, true, false);
        let told = later.take_ready();
        assert_eq!(told[0].lines, [Line::TooNew("1.3.1".to_string())]);
        assert!(!told[0].whole());
        // Locked: said at once.
        let mut locked = Compat::default();
        let click = device(
            DeviceKind::ZwiftController(ControllerType::ClickV2Left),
            "Zwift Click",
            6,
        );
        locked.take(&Event::Locked { device: click }, 0.0);
        locked.settle(0.0, true, false);
        let told = locked.take_ready();
        assert_eq!(
            (told[0].name.as_str(), &told[0].lines[..]),
            ("Zwift Click V2", &[Line::Locked][..])
        );
        // A Play: its buttons are not read yet.
        let mut play = Compat::default();
        let left_play = device(
            DeviceKind::ZwiftController(ControllerType::PlayLeft),
            "Zwift Play",
            9,
        );
        play.take(
            &Event::Connected {
                device: left_play.clone(),
            },
            0.0,
        );
        play.take(
            &Event::Described {
                device: left_play,
                info: info("1.1.0"),
            },
            1.0,
        );
        play.settle(1.0, true, false);
        let told = play.take_ready();
        assert_eq!(
            (told[0].name.as_str(), &told[0].lines[..]),
            (
                "Zwift Play",
                &[Line::ButtonsUnread, Line::Firmware("1.1.0".to_string())][..]
            )
        );
        // A controller that says no firmware: after ten seconds.
        let mut quiet = Compat::default();
        quiet.take(&Event::Connected { device: right }, 0.0);
        quiet.settle(5.0, true, false);
        assert!(quiet.take_ready().is_empty());
        quiet.settle(10.0, true, false);
        assert_eq!(quiet.take_ready()[0].lines, [Line::DontUpdate]);
    }

    #[test]
    fn a_heart_rate_monitor_is_told_whether_it_gives_one() {
        let mut compat = Compat::default();
        let strap = device(DeviceKind::HeartRate, "HRM-Pro:123456", 7);
        compat.take(
            &Event::Connected {
                device: strap.clone(),
            },
            0.0,
        );
        compat.settle(1.0, true, false);
        assert!(compat.take_ready().is_empty());
        compat.take(&Event::HeartRate { bpm: 120 }, 2.0);
        compat.settle(2.0, true, false);
        assert_eq!(compat.take_ready()[0].lines, [Line::HeartRate]);
        let mut watch = Compat::default();
        let fenix = device(DeviceKind::HeartRate, "fenix 6X Sapphire", 8);
        watch.take(
            &Event::Connected {
                device: fenix.clone(),
            },
            0.0,
        );
        watch.take(&Event::Silent { device: fenix }, 30.0);
        watch.settle(30.0, true, false);
        let told = watch.take_ready();
        assert_eq!(told[0].lines, [Line::HeartSilent]);
        assert!(!told[0].whole());
    }

    #[test]
    fn a_device_of_sport_unknown_is_told_once_with_what_it_advertised() {
        let mut compat = Compat::default();
        let seen = Event::Unknown {
            name: Some("Domyos-EL-0042".to_string()),
            services: vec!["49535343-fe7d-4ae5-8fa9-9fafd205e455".parse().unwrap()],
        };
        compat.take(&seen, 0.0);
        compat.take(&seen, 10.0);
        let told = compat.take_ready();
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].name, "Domyos-EL");
        assert_eq!(told[0].lines, [Line::Unknown]);
        assert!(
            told[0]
                .report
                .contains("49535343-fe7d-4ae5-8fa9-9fafd205e455")
        );
        assert!(!told[0].key.contains("0042"));
    }

    #[test]
    fn a_model_is_its_name_without_its_own_number() {
        assert_eq!(model_of("KICKR CORE 7519"), "KICKR CORE");
        assert_eq!(model_of("Domyos-Bike-1740"), "Domyos-Bike");
        assert_eq!(model_of("VANRYSEL-HT-0042"), "VANRYSEL-HT");
        assert_eq!(model_of("Zwift Ride"), "Zwift Ride");
        assert_eq!(model_of("D500V2"), "D500V2");
        assert_eq!(model_of("Polar H10"), "Polar H10");
        assert_eq!(model_of("fenix 6X Sapphire"), "fenix 6X Sapphire");
    }

    #[test]
    fn versions_compare_by_their_figures() {
        assert_eq!(version("1.2.0"), Some((1, 2, 0)));
        assert_eq!(version("v1.10"), Some((1, 10, 0)));
        assert_eq!(version("A.0"), None);
        assert!(version("1.3.1").unwrap() > RIDE_FIRMWARE);
        assert!(version("1.1.9").unwrap() <= RIDE_FIRMWARE);
    }
}
