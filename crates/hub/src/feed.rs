//! Live feed of the devices around the bike, for applications.
//!
//! [`Feed::start`] runs on its own thread with its own async runtime: it
//! looks for a trainer, Zwift controllers and a heart rate strap, connects
//! to them, reconnects when they drop, and sends what they report as
//! [`Event`]s that a game loop can drain without blocking.
//!
//! The feed writes `RideOn` to Zwift controllers, which opens their
//! session, and nothing to a trainer unless it is asked to drive it
//! ([`Feed::wish`], `control.rs`).

use std::collections::HashMap;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result};
use btleplug::api::{BDAddr, CharPropFlags, Peripheral as _, WriteType};
use btleplug::platform::{Adapter, Peripheral};
use futures::StreamExt;
use rustine_proto::{DeviceKind, fec, ftms, sensors, zwift};
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::ble;
use crate::control::{Driver, Protocol, Refusal, Wish};

/// What the feed reports.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Human-readable progress or trouble ("Bluetooth: no adapter", …).
    Status(String),
    Connected {
        device: Device,
    },
    Disconnected {
        device: Device,
    },
    /// Fields the trainer sent in one notification; absent ones did not
    /// change.
    Trainer(TrainerData),
    HeartRate {
        bpm: u16,
    },
    /// A heart rate monitor that is connected but gives no heart rate, or
    /// no longer, even when asked again ([`SILENT`] each time): a watch
    /// that does not broadcast it (or stopped when an activity started on
    /// it), as far as one can tell from here. It is let go just after, to
    /// be connected afresh when it is seen again.
    Silent {
        device: Device,
    },
    /// Button and paddle state from one Zwift Ride controller. The left
    /// controller also relays the right one's buttons.
    Ride {
        from: BDAddr,
        state: zwift::RideState,
    },
    /// A trainer is driven, and how; none once it is only read again
    /// (handed back, refused, or gone).
    Control {
        device: Device,
        protocol: Option<Protocol>,
    },
    /// A trainer says it holds a power asked for (ERG, FTMS's Fitness
    /// Machine Feature), and within what, where it says (its Supported
    /// Power Range): read once connected, nothing written. An FE-C
    /// trainer says it when it is asked what it can do, once driven.
    HoldsPower {
        device: Device,
        range: Option<ftms::PowerRange>,
    },
    /// The resistance level written to a machine driven by levels
    /// (`control::Protocol::Levels`), as a share of its range: from the
    /// easiest, 0, to the hardest, 1.
    Resistance {
        share: f32,
    },
    /// What a device is made of, as far as is read without any risk, once
    /// connected: what it advertised, its services and characteristics,
    /// what the standard ones that say what it can do read (never its
    /// serial number): what a report of it says ([`layout`]).
    Layout {
        device: Device,
        layout: String,
    },
    /// One of the first values a characteristic of a device notified
    /// ([`SAMPLES`] of each a connection), as it came: for a report.
    Sample {
        from: BDAddr,
        characteristic: uuid::Uuid,
        value: Vec<u8>,
    },
    /// The trainer refused what it was asked, or did not answer.
    Refused {
        device: Device,
        what: Refusal,
    },
    /// A Zwift controller whose firmware keeps it to Zwift: its session
    /// cannot be opened, and it is let go.
    Locked {
        device: Device,
    },
    /// A device nearby that looks like one of sport
    /// (`rustine_proto::sporty`) and that Rustine does not know: once a
    /// run, never connected to.
    Unknown {
        name: Option<String>,
        services: Vec<uuid::Uuid>,
    },
    /// What a device says of itself once connected (its Device
    /// Information): maker, model, firmware. Never its serial number.
    Described {
        device: Device,
        info: DeviceInfo,
    },
    /// The Bluetooth adapter the devices are reached through.
    Adapter(String),
    /// With [`Options::raw`]: every notification and every write, as is.
    Raw {
        device: BDAddr,
        characteristic: uuid::Uuid,
        value: Vec<u8>,
        written: bool,
    },
}

/// How the feed runs.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    /// Also report every notification and every write
    /// ([`Event::Raw`]), for a capture.
    pub raw: bool,
    /// The devices on trial, not yet tried on a bike: FE-C trainers over
    /// Bluetooth (read and driven; else seen as power meters, as before),
    /// and machines driven by resistance levels
    /// ([`crate::control::Protocol::Levels`]). Off, the feed does exactly
    /// what it did before them.
    pub trials: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub address: BDAddr,
    pub kind: DeviceKind,
    pub name: String,
}

/// What a device's Device Information service says, as far as it says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceInfo {
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub firmware: Option<String>,
    pub hardware: Option<String>,
    pub software: Option<String>,
}

/// How long a device is given to say what it is, a value at a time.
const DESCRIBE: Duration = Duration::from_secs(2);

/// Reads what a connected device says of itself: only what a read gives,
/// as text, and never its serial number.
async fn describe(p: &Peripheral) -> DeviceInfo {
    use rustine_proto::gatt;
    DeviceInfo {
        manufacturer: read_text(p, gatt::MANUFACTURER_NAME).await,
        model: read_text(p, gatt::MODEL_NUMBER).await,
        firmware: read_text(p, gatt::FIRMWARE_REVISION).await,
        hardware: read_text(p, gatt::HARDWARE_REVISION).await,
        software: read_text(p, gatt::SOFTWARE_REVISION).await,
    }
}

/// What is read of a device for a report: the standard characteristics
/// that say what it can do, and what it says of itself, but its serial
/// number. Reading them changes nothing.
const LAYOUT_READS: [uuid::Uuid; 15] = [
    rustine_proto::gatt::MANUFACTURER_NAME,
    rustine_proto::gatt::MODEL_NUMBER,
    rustine_proto::gatt::HARDWARE_REVISION,
    rustine_proto::gatt::FIRMWARE_REVISION,
    rustine_proto::gatt::SOFTWARE_REVISION,
    rustine_proto::gatt::BATTERY_LEVEL,
    ftms::FEATURE,
    rustine_proto::gatt::sig(0x2ad4),
    rustine_proto::gatt::sig(0x2ad5),
    ftms::SUPPORTED_RESISTANCE_LEVEL_RANGE,
    ftms::SUPPORTED_POWER_RANGE,
    rustine_proto::gatt::sig(0x2a65),
    rustine_proto::gatt::sig(0x2a5c),
    rustine_proto::gatt::sig(0x2a5d),
    rustine_proto::gatt::sig(0x2a38),
];

/// What a device is made of, as text: what it advertised (`advertised`,
/// its services), then each service and its characteristics, how each
/// may be used, and what [`LAYOUT_READS`] read.
async fn layout(p: &Peripheral, device: &Device, advertised: &[uuid::Uuid]) -> String {
    use std::fmt::Write as _;
    let mut text = format!("{} ({})\n", device.name, device.kind.label());
    let names: Vec<String> = advertised.iter().map(named).collect();
    let _ = writeln!(text, "advertised: {}", names.join(", "));
    for service in p.services() {
        let _ = writeln!(text, "service {}", named(&service.uuid));
        for c in &service.characteristics {
            let _ = write!(text, "  {} {}", named(&c.uuid), properties(c.properties));
            if LAYOUT_READS.contains(&c.uuid) && c.properties.contains(CharPropFlags::READ) {
                match tokio::time::timeout(DESCRIBE, p.read(c)).await {
                    Ok(Ok(value)) => {
                        let _ = write!(text, " = {}", rustine_proto::hex(&value));
                        if let Ok(words) = std::str::from_utf8(&value) {
                            let words = words.trim_matches('\0');
                            if !words.is_empty() && !words.chars().any(char::is_control) {
                                let _ = write!(text, " “{words}”");
                            }
                        }
                    }
                    Ok(Err(e)) => {
                        let _ = write!(text, " (read: {e})");
                    }
                    Err(_) => text.push_str(" (read: no answer)"),
                }
            }
            text.push('\n');
        }
    }
    text
}

/// How a characteristic may be used, in short.
fn properties(flags: CharPropFlags) -> String {
    let all = [
        (CharPropFlags::READ, "read"),
        (CharPropFlags::WRITE, "write"),
        (CharPropFlags::WRITE_WITHOUT_RESPONSE, "write-no-answer"),
        (CharPropFlags::NOTIFY, "notify"),
        (CharPropFlags::INDICATE, "indicate"),
    ];
    let said: Vec<&str> = all
        .iter()
        .filter(|(flag, _)| flags.contains(*flag))
        .map(|(_, word)| *word)
        .collect();
    format!("[{}]", said.join(" "))
}

/// Whether a trainer says it holds a power asked for (`Some`), and
/// within what range, where it says.
async fn holds_power(p: &Peripheral) -> Option<Option<ftms::PowerRange>> {
    let features = ftms::Features::parse(&read(p, ftms::FEATURE).await?)?;
    if !features.power_target() {
        return None;
    }
    let range = read(p, ftms::SUPPORTED_POWER_RANGE)
        .await
        .and_then(|v| ftms::PowerRange::parse(&v));
    Some(range)
}

/// What a characteristic a device lets read says.
async fn read(p: &Peripheral, uuid: uuid::Uuid) -> Option<Vec<u8>> {
    let characteristics = p.characteristics();
    let c = characteristics
        .iter()
        .find(|c| c.uuid == uuid && c.properties.contains(CharPropFlags::READ))?;
    tokio::time::timeout(DESCRIBE, p.read(c)).await.ok()?.ok()
}

/// A characteristic a device lets read, as a line of text.
async fn read_text(p: &Peripheral, uuid: uuid::Uuid) -> Option<String> {
    let value = read(p, uuid).await?;
    let text = String::from_utf8(value).ok()?;
    let text = text.trim_matches(|c: char| c.is_control() || c.is_whitespace());
    (!text.is_empty() && text.len() <= 64).then(|| text.to_string())
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TrainerData {
    pub power_w: Option<i16>,
    pub cadence_rpm: Option<f32>,
    pub speed_kmh: Option<f32>,
}

/// Running feed; dropping it hands the trainer back and disconnects
/// every device.
pub struct Feed {
    events: mpsc::Receiver<Event>,
    wish: watch::Sender<Wish>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Feed {
    /// Starts the feed on Bluetooth adapter `adapter_index`.
    pub fn start(adapter_index: usize) -> Self {
        Self::start_with(adapter_index, Options::default())
    }

    pub fn start_with(adapter_index: usize, options: Options) -> Self {
        let (tx, events) = mpsc::channel();
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let (wish, wished) = watch::channel(Wish::default());
        let thread = std::thread::Builder::new()
            .name("rustine-feed".to_string())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        let _ = tx.send(Event::Status(format!("Bluetooth: no runtime: {e}")));
                        return;
                    }
                };
                runtime.block_on(run(adapter_index, tx, stopped, wished, options));
            })
            .ok();
        Self {
            events,
            wish,
            stop: Some(stop),
            thread,
        }
    }

    /// What the game wants of the trainer from now on: nothing is written
    /// to it until [`Wish::control`].
    pub fn wish(&self, wish: Wish) {
        self.wish.send_if_modified(|current| {
            let changed = *current != wish;
            *current = wish;
            changed
        });
    }

    /// Events received since the last call, without waiting.
    pub fn drain(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        // The trainer is handed back before anything is disconnected, and
        // nobody wishes anything any more: drivers that drive nothing end
        // at once.
        self.wish.send_modify(|wish| wish.control = false);
        drop(std::mem::replace(
            &mut self.wish,
            watch::channel(Wish::default()).0,
        ));
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// How long each look for missing devices listens.
const SCAN: Duration = Duration::from_secs(5);
/// Pause between looks once the trainer is there.
const IDLE: Duration = Duration::from_secs(10);
/// How many of the first values of each characteristic of a device are
/// told ([`Event::Sample`]).
pub const SAMPLES: usize = 3;

/// How long a stopping feed gives its trainer to be handed back.
const HAND_BACK: Duration = Duration::from_secs(3);
/// How long a heart rate monitor may say nothing, a heart rate coming
/// every second: once, and it is asked again; twice, and it is said to be
/// silent, and let go.
pub const SILENT: Duration = Duration::from_secs(15);
/// How long any device may say nothing before the feed looks whether it
/// is still connected: on Windows, the stream of a device that is gone
/// does not end, and it would stay shown connected, never connected again.
const QUIET: Duration = Duration::from_secs(5);

/// A characteristic as a status says it: its name when Rustine reads it,
/// else its short number for the standard ones, else all of it.
fn named(uuid: &uuid::Uuid) -> String {
    let name = match *uuid {
        sensors::HEART_RATE_MEASUREMENT => "heart rate",
        sensors::CYCLING_POWER_MEASUREMENT => "cycling power",
        sensors::CSC_MEASUREMENT => "speed and cadence",
        fec::FROM_TRAINER => "FE-C",
        ftms::INDOOR_BIKE_DATA => "indoor bike data",
        ftms::CONTROL_POINT => "FTMS control point",
        zwift::SYNC_TX_CHARACTERISTIC => "Zwift sync",
        zwift::ASYNC_CHARACTERISTIC => "Zwift async",
        _ => {
            let text = uuid.to_string();
            return match text.strip_suffix("-0000-1000-8000-00805f9b34fb") {
                Some(sig) if sig.starts_with("0000") => format!("0x{}", &sig[4..]),
                _ => text,
            };
        }
    };
    name.to_string()
}

async fn run(
    adapter_index: usize,
    tx: mpsc::Sender<Event>,
    mut stopped: tokio::sync::oneshot::Receiver<()>,
    wish: watch::Receiver<Wish>,
    options: Options,
) {
    let adapter = match ble::adapter(adapter_index).await {
        Ok(adapter) => adapter,
        Err(e) => {
            let _ = tx.send(Event::Status(format!("Bluetooth: {e:#}")));
            return;
        }
    };
    if let Ok(info) = btleplug::api::Central::adapter_info(&adapter).await {
        let _ = tx.send(Event::Adapter(info));
    }
    let (closed_tx, mut closed_rx) = tokio::sync::mpsc::unbounded_channel::<BDAddr>();
    let mut connected: HashMap<BDAddr, (Peripheral, Device)> = HashMap::new();
    // The devices of sport Rustine does not know, told once.
    let mut unknown = std::collections::HashSet::new();
    let mut drivers = JoinSet::new();

    'feed: loop {
        // Forget devices whose notification stream ended.
        while let Ok(address) = closed_rx.try_recv() {
            if let Some((_, device)) = connected.remove(&address) {
                let _ = tx.send(Event::Disconnected { device });
            }
        }
        let has_trainer = connected.values().any(|(_, d)| d.kind.is_trainer());
        let _ = tx.send(Event::Status("Bluetooth: looking for devices…".to_string()));

        let found = tokio::select! {
            _ = &mut stopped => break,
            found = ble::discover(&adapter, SCAN) => found,
        };
        match found {
            Ok(found) => {
                for f in found {
                    let Some(kind) = f.kind else {
                        if rustine_proto::sporty(f.name(), &f.props.services)
                            && unknown.insert(f.address())
                        {
                            let _ = tx.send(Event::Unknown {
                                name: f.name().map(str::to_string),
                                services: f.props.services.clone(),
                            });
                        }
                        continue;
                    };
                    let kind = seen_as(kind, options);
                    if connected.contains_key(&f.address()) {
                        continue;
                    }
                    if kind.is_trainer()
                        && (has_trainer || connected.values().any(|(_, d)| d.kind == kind))
                    {
                        continue;
                    }
                    let device = Device {
                        address: f.address(),
                        kind,
                        name: f.name().unwrap_or(&kind.label()).to_string(),
                    };
                    let _ = tx.send(Event::Status(format!(
                        "Bluetooth: connecting to {}…",
                        device.name
                    )));
                    let link = Link {
                        tx: &tx,
                        closed: &closed_tx,
                        wish: &wish,
                        options,
                    };
                    let setup = tokio::select! {
                        _ = &mut stopped => break 'feed,
                        r = attach(&adapter, &f.peripheral, &device, link) => r,
                    };
                    match setup {
                        Ok(driver) => {
                            if let Some(driver) = driver {
                                drivers.spawn(driver.run());
                            }
                            let _ = tx.send(Event::Connected {
                                device: device.clone(),
                            });
                            // What it says of itself: read only, beside
                            // the next devices' connections.
                            let (peripheral, described, told) =
                                (f.peripheral.clone(), device.clone(), tx.clone());
                            let advertised = f.props.services.clone();
                            tokio::spawn(async move {
                                let layout = layout(&peripheral, &described, &advertised).await;
                                let _ = told.send(Event::Layout {
                                    device: described.clone(),
                                    layout,
                                });
                                let info = describe(&peripheral).await;
                                if info != DeviceInfo::default() {
                                    let _ = told.send(Event::Described {
                                        device: described.clone(),
                                        info,
                                    });
                                }
                                if described.kind == DeviceKind::FtmsTrainer
                                    && let Some(range) = holds_power(&peripheral).await
                                {
                                    let _ = told.send(Event::HoldsPower {
                                        device: described,
                                        range,
                                    });
                                }
                            });
                            connected.insert(device.address, (f.peripheral.clone(), device));
                        }
                        Err(e) => {
                            let _ = tx
                                .send(Event::Status(format!("Bluetooth: {}: {e:#}", device.name)));
                            let _ = f.peripheral.disconnect().await;
                        }
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(Event::Status(format!("Bluetooth: {e:#}")));
            }
        }

        let wait = if has_trainer {
            IDLE
        } else {
            Duration::from_secs(1)
        };
        tokio::select! {
            _ = &mut stopped => break,
            _ = tokio::time::sleep(wait) => {}
        }
    }
    // The wish says no control by now: let the drivers hand their
    // trainer back first.
    let _ = tokio::time::timeout(HAND_BACK, async {
        while drivers.join_next().await.is_some() {}
    })
    .await;
    disconnect_all(&connected).await;
}

/// What a device is taken for: off trial, an FE-C trainer is the power
/// meter it was before them.
fn seen_as(kind: DeviceKind, options: Options) -> DeviceKind {
    match kind {
        DeviceKind::FecTrainer if !options.trials => DeviceKind::CyclingPower,
        kind => kind,
    }
}

/// What a connected device is tied to.
#[derive(Clone, Copy)]
struct Link<'a> {
    tx: &'a mpsc::Sender<Event>,
    closed: &'a tokio::sync::mpsc::UnboundedSender<BDAddr>,
    wish: &'a watch::Receiver<Wish>,
    options: Options,
}

async fn disconnect_all(connected: &HashMap<BDAddr, (Peripheral, Device)>) {
    for (peripheral, _) in connected.values() {
        let _ = peripheral.disconnect().await;
    }
}

/// Connects to one device, subscribes to what Rustine reads from it and
/// forwards its notifications as events. A trainer comes with what is to
/// drive it, which writes nothing until it is asked to.
async fn attach(
    adapter: &Adapter,
    p: &Peripheral,
    device: &Device,
    link: Link<'_>,
) -> Result<Option<Driver>> {
    let Link {
        tx,
        closed,
        wish,
        options,
    } = link;
    let status = tx.clone();
    let name = device.name.clone();
    ble::connect(adapter, p, &move |msg| {
        let _ = status.send(Event::Status(format!("Bluetooth: {name}: {msg}")));
    })
    .await?;
    p.discover_services_with_timeout(Duration::from_secs(15))
        .await
        .context("discover services")?;

    let wanted: &[uuid::Uuid] = match device.kind {
        // Both: FTMS for power and speed, the power service for its crank
        // data, which gives a cadence that reacts at the first strokes.
        // And where the trainer answers whoever drives it: they say
        // nothing until somebody does.
        DeviceKind::FtmsTrainer => &[
            ftms::INDOOR_BIKE_DATA,
            sensors::CYCLING_POWER_MEASUREMENT,
            ftms::CONTROL_POINT,
            zwift::SYNC_TX_CHARACTERISTIC,
            zwift::ASYNC_CHARACTERISTIC,
        ],
        // FE-C's pages: the speed, the cadence and the power, and what
        // the trainer can do when it is asked; the speed and cadence
        // service's crank, where the power service has none (the first
        // D500's).
        DeviceKind::FecTrainer => &[
            fec::FROM_TRAINER,
            sensors::CYCLING_POWER_MEASUREMENT,
            sensors::CSC_MEASUREMENT,
        ],
        DeviceKind::CyclingPower => &[sensors::CYCLING_POWER_MEASUREMENT],
        DeviceKind::HeartRate => &[sensors::HEART_RATE_MEASUREMENT],
        DeviceKind::ZwiftController(_) => {
            &[zwift::ASYNC_CHARACTERISTIC, zwift::SYNC_TX_CHARACTERISTIC]
        }
    };

    // Take the stream before subscribing so the first values are not lost.
    let mut notifications = p.notifications().await.context("notification stream")?;
    let characteristics = p.characteristics();
    let mut read = Vec::new();
    for c in characteristics.iter().filter(|c| {
        wanted.contains(&c.uuid)
            && c.properties
                .intersects(CharPropFlags::NOTIFY | CharPropFlags::INDICATE)
    }) {
        let subscribed = p.subscribe(c).await;
        // A cadence of its own is a nicety: no reason to let it go.
        if c.uuid == sensors::CSC_MEASUREMENT
            && let Err(e) = &subscribed
        {
            let _ = tx.send(Event::Status(format!(
                "Bluetooth: {}: subscribe to {}: {e}",
                device.name,
                named(&c.uuid)
            )));
            continue;
        }
        subscribed.with_context(|| format!("subscribe to {}", c.uuid))?;
        read.push(named(&c.uuid));
    }
    // What is read of it, for the log; a heart rate monitor that has no
    // heart rate to give is no connection to show as made.
    let heart = characteristics
        .iter()
        .find(|c| c.uuid == sensors::HEART_RATE_MEASUREMENT)
        .filter(|_| read.contains(&named(&sensors::HEART_RATE_MEASUREMENT)))
        .cloned();
    if device.kind == DeviceKind::HeartRate && heart.is_none() {
        let mut found: Vec<String> = characteristics.iter().map(|c| named(&c.uuid)).collect();
        found.sort();
        anyhow::bail!("no heart rate to read (it has {})", found.join(", "));
    }
    let _ = tx.send(Event::Status(format!(
        "Bluetooth: {}: reading {}",
        device.name,
        if read.is_empty() {
            "nothing".to_string()
        } else {
            read.join(", ")
        }
    )));
    if let DeviceKind::ZwiftController(_) = device.kind {
        let Some(sync_rx) = characteristics
            .iter()
            .find(|c| c.uuid == zwift::SYNC_RX_CHARACTERISTIC)
        else {
            let _ = tx.send(Event::Locked {
                device: device.clone(),
            });
            anyhow::bail!("Zwift controller without its sync RX characteristic (locked firmware?)");
        };
        p.write(sync_rx, zwift::RIDE_ON, WriteType::WithoutResponse)
            .await
            .context("write RideOn")?;
    }

    let (answers_tx, answers) = tokio::sync::mpsc::unbounded_channel();
    let driven = matches!(
        device.kind,
        DeviceKind::FtmsTrainer | DeviceKind::FecTrainer
    );
    let driver = driven.then(|| Driver {
        peripheral: p.clone(),
        device: device.clone(),
        characteristics: characteristics.iter().cloned().collect(),
        wish: wish.clone(),
        answers,
        events: tx.clone(),
        raw: options.raw,
        trials: options.trials,
    });

    let tx = tx.clone();
    let closed = closed.clone();
    let from = device.address;
    // A heart rate monitor is watched for as long as it is connected: a
    // watch can stop broadcasting and stay connected.
    let heart = heart.filter(|_| device.kind == DeviceKind::HeartRate);
    let (peripheral, device) = (p.clone(), device.clone());
    tokio::spawn(async move {
        let mut decoder = Decoder::new(from);
        // How many values of each characteristic were told as samples.
        let mut sampled: HashMap<uuid::Uuid, usize> = HashMap::new();
        let start = std::time::Instant::now();
        let mut heard_heart = std::time::Instant::now();
        let mut asked_again = false;
        loop {
            let next = tokio::time::timeout(QUIET, notifications.next()).await;
            if let Ok(Some(n)) = &next
                && n.uuid == sensors::HEART_RATE_MEASUREMENT
            {
                heard_heart = std::time::Instant::now();
                asked_again = false;
            }
            // A heart rate monitor that says nothing: asked again, then
            // said to be silent and let go, to be connected afresh when it
            // is seen again.
            if let Some(heart) = &heart
                && heard_heart.elapsed() >= SILENT
            {
                if asked_again {
                    let _ = tx.send(Event::Silent {
                        device: device.clone(),
                    });
                    let _ = peripheral.disconnect().await;
                    break;
                }
                asked_again = true;
                heard_heart = std::time::Instant::now();
                let _ = tx.send(Event::Status(format!(
                    "Bluetooth: {}: no heart rate for {} s, asking again",
                    device.name,
                    SILENT.as_secs()
                )));
                let _ = peripheral.unsubscribe(heart).await;
                if let Err(e) = peripheral.subscribe(heart).await {
                    let _ = tx.send(Event::Status(format!(
                        "Bluetooth: {}: subscribe to heart rate: {e}",
                        device.name
                    )));
                }
            }
            let n = match next {
                Ok(Some(n)) => n,
                // The stream ended: the device is gone.
                Ok(None) => break,
                Err(_) => {
                    // Nothing for a while: is it still there? Windows does
                    // not end the stream of a device that is gone.
                    if !peripheral.is_connected().await.unwrap_or(true) {
                        let _ = tx.send(Event::Status(format!(
                            "Bluetooth: {}: link lost",
                            device.name
                        )));
                        break;
                    }
                    continue;
                }
            };
            let now_s = start.elapsed().as_secs_f64();
            let told = sampled.entry(n.uuid).or_default();
            if *told < SAMPLES {
                *told += 1;
                let _ = tx.send(Event::Sample {
                    from,
                    characteristic: n.uuid,
                    value: n.value.clone(),
                });
            }
            if options.raw {
                let _ = tx.send(Event::Raw {
                    device: from,
                    characteristic: n.uuid,
                    value: n.value.clone(),
                    written: false,
                });
            }
            if matches!(
                n.uuid,
                ftms::CONTROL_POINT
                    | zwift::SYNC_TX_CHARACTERISTIC
                    | zwift::ASYNC_CHARACTERISTIC
                    | fec::FROM_TRAINER
            ) {
                // Nobody listens on a controller's.
                let _ = answers_tx.send((n.uuid, n.value.clone()));
            }
            if let Some(event) = decoder.decode(&n.uuid, &n.value, now_s)
                && tx.send(event).is_err()
            {
                return;
            }
        }
        // Also tells the driver that the trainer is gone.
        drop(answers_tx);
        let _ = closed.send(from);
    });
    Ok(driver)
}

/// Turns one device's notifications into events, when they carry something
/// the game uses. Keeps the per-device state cadence needs.
pub struct Decoder {
    from: BDAddr,
    crank: sensors::CrankCadence,
    /// Once crank data has been seen, cadence comes only from it: the FTMS
    /// cadence field of some trainers lags behind for seconds.
    crank_seen: bool,
    /// The speed and cadence service's crank, counted apart (its counts
    /// are not the power service's): only where the power service has
    /// none.
    csc: sensors::CrankCadence,
    csc_seen: bool,
    /// Once FE-C has said a power, the power service's is let go: the
    /// first D500's is of its own making, and two would jitter.
    fec_power: bool,
}

impl Decoder {
    pub fn new(from: BDAddr) -> Self {
        Self {
            from,
            crank: sensors::CrankCadence::default(),
            crank_seen: false,
            csc: sensors::CrankCadence::default(),
            csc_seen: false,
            fec_power: false,
        }
    }

    /// Whether a cadence the trainer says itself is let go: one is
    /// counted from the crank.
    fn cranked(&self) -> bool {
        self.crank_seen || self.csc_seen
    }

    /// `now_s` is the caller's clock, in seconds.
    pub fn decode(
        &mut self,
        characteristic: &uuid::Uuid,
        value: &[u8],
        now_s: f64,
    ) -> Option<Event> {
        match *characteristic {
            ftms::INDOOR_BIKE_DATA => {
                let d = ftms::IndoorBikeData::parse(value)?;
                Some(Event::Trainer(TrainerData {
                    power_w: d.power_w,
                    cadence_rpm: d.cadence_rpm.filter(|_| !self.cranked()),
                    speed_kmh: d.speed_kmh,
                }))
            }
            sensors::CSC_MEASUREMENT => {
                let crank = sensors::csc_crank(value).filter(|_| !self.crank_seen)?;
                self.csc_seen = true;
                Some(Event::Trainer(TrainerData {
                    power_w: None,
                    cadence_rpm: Some(self.csc.update(crank, now_s)),
                    speed_kmh: None,
                }))
            }
            fec::FROM_TRAINER => match fec::Page::parse(value)? {
                fec::Page::General { speed_kmh } => Some(Event::Trainer(TrainerData {
                    power_w: None,
                    cadence_rpm: None,
                    speed_kmh,
                })),
                fec::Page::Trainer {
                    cadence_rpm,
                    power_w,
                } => {
                    // Said: the power service's is let go from now on.
                    self.fec_power |= power_w.is_some();
                    Some(Event::Trainer(TrainerData {
                        power_w: power_w.map(|w| w.min(i16::MAX as u16) as i16),
                        cadence_rpm: cadence_rpm.map(f32::from).filter(|_| !self.cranked()),
                        speed_kmh: None,
                    }))
                }
                fec::Page::Capabilities(_) | fec::Page::Other(_) => None,
            },
            sensors::CYCLING_POWER_MEASUREMENT => {
                let m = sensors::CyclingPower::parse(value)?;
                let cadence_rpm = m.crank.map(|crank| {
                    self.crank_seen = true;
                    self.crank.update(crank, now_s)
                });
                Some(Event::Trainer(TrainerData {
                    power_w: (!self.fec_power).then_some(m.power_w),
                    cadence_rpm,
                    speed_kmh: None,
                }))
            }
            sensors::HEART_RATE_MEASUREMENT => Some(Event::HeartRate {
                bpm: sensors::heart_rate_bpm(value)?,
            }),
            zwift::ASYNC_CHARACTERISTIC => {
                let state = zwift::Message::parse(value)?.ride_state()?;
                Some(Event::Ride {
                    from: self.from,
                    state,
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characteristics_are_named_in_a_status() {
        assert_eq!(named(&sensors::HEART_RATE_MEASUREMENT), "heart rate");
        // A standard one Rustine does not read: its short number.
        assert_eq!(
            named(&uuid::Uuid::from_u128(
                0x00002a19_0000_1000_8000_00805f9b34fb
            )),
            "0x2a19"
        );
        // Anything else, whole.
        let garmin = uuid::Uuid::from_u128(0x6a4e2401_667b_11e3_949a_0800200c9a66);
        assert_eq!(named(&garmin), garmin.to_string());
    }

    #[test]
    fn off_trial_an_fe_c_trainer_is_the_power_meter_it_was() {
        let off = Options::default();
        let on = Options {
            trials: true,
            ..off
        };
        assert_eq!(
            seen_as(DeviceKind::FecTrainer, off),
            DeviceKind::CyclingPower
        );
        assert_eq!(seen_as(DeviceKind::FecTrainer, on), DeviceKind::FecTrainer);
        for kind in [
            DeviceKind::FtmsTrainer,
            DeviceKind::CyclingPower,
            DeviceKind::HeartRate,
        ] {
            assert_eq!(seen_as(kind, off), kind);
        }
    }

    #[test]
    fn decodes_trainer_and_ride() {
        let mut decoder = Decoder::new(BDAddr::default());
        let trainer = decoder.decode(
            &ftms::INDOOR_BIKE_DATA,
            &[0x44, 0x00, 0x28, 0x0a, 0xb4, 0x00, 0xc8, 0x00],
            0.0,
        );
        assert_eq!(
            trainer,
            Some(Event::Trainer(TrainerData {
                power_w: Some(200),
                cadence_rpm: Some(90.0),
                speed_kmh: Some(26.0),
            }))
        );
        let ride = decoder.decode(
            &zwift::ASYNC_CHARACTERISTIC,
            &[0x23, 0x08, 0xfd, 0xff, 0xff, 0xff, 0x0f],
            0.0,
        );
        let Some(Event::Ride { state, .. }) = ride else {
            panic!("{ride:?}")
        };
        assert_eq!(state.buttons(), vec![zwift::RideButton::Up]);
        assert_eq!(
            decoder.decode(&zwift::ASYNC_CHARACTERISTIC, &[0x15], 0.0),
            None
        );
    }

    fn frame(hex: &str) -> Vec<u8> {
        hex.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// An FE-C page as a trainer broadcasts it.
    fn fec_page(page: [u8; 8]) -> Vec<u8> {
        let mut v = vec![0xa4, 0x09, 0x4e, 0x05];
        v.extend_from_slice(&page);
        v.push(v.iter().fold(0, |sum, b| sum ^ b));
        v
    }

    #[test]
    fn decodes_fe_c_and_the_speed_and_cadence_service() {
        // Van Rysel's first D500: its power in FE-C's pages and its
        // power service (no crank there), its cadence in FE-C's pages
        // until the speed and cadence service counts it.
        let mut decoder = Decoder::new(BDAddr::default());
        let trainer = |decoder: &mut Decoder, page, now| match decoder.decode(
            &fec::FROM_TRAINER,
            &fec_page(page),
            now,
        ) {
            Some(Event::Trainer(data)) => data,
            other => panic!("{other:?}"),
        };
        let data = trainer(&mut decoder, [0x19, 1, 88, 0, 0, 0xfa, 0x30, 0x30], 0.0);
        assert_eq!((data.power_w, data.cadence_rpm), (Some(250), Some(88.0)));
        let general = trainer(
            &mut decoder,
            [0x10, 0x19, 0, 0, 0x8d, 0x20, 0xff, 0x34],
            0.1,
        );
        assert!((general.speed_kmh.unwrap() - 30.0).abs() < 0.01);
        assert_eq!(general.power_w, None);
        // A page Rustine does not read, or what the trainer can do: no
        // event.
        assert_eq!(
            decoder.decode(
                &fec::FROM_TRAINER,
                &fec_page([0x50, 0, 0, 0, 0, 0, 0, 0]),
                0.2
            ),
            None
        );
        // The speed and cadence service: two turns in a second, 120 rpm.
        let csc = sensors::CSC_MEASUREMENT;
        decoder.decode(&csc, &[0x02, 0x10, 0x00, 0x00, 0x04], 1.0);
        let Some(Event::Trainer(counted)) =
            decoder.decode(&csc, &[0x02, 0x12, 0x00, 0x00, 0x08], 2.0)
        else {
            panic!()
        };
        assert!((counted.cadence_rpm.unwrap() - 120.0).abs() < 0.01);
        // From now on, FE-C's own cadence is let go, its power kept.
        let data = trainer(&mut decoder, [0x19, 2, 90, 0, 0, 0xfa, 0x30, 0x30], 2.1);
        assert_eq!((data.power_w, data.cadence_rpm), (Some(250), None));
        // And the power service's power, which FE-C says already.
        let Some(Event::Trainer(power)) = decoder.decode(
            &sensors::CYCLING_POWER_MEASUREMENT,
            &[0x00, 0x01, 0xf0, 0x00],
            2.2,
        ) else {
            panic!()
        };
        assert_eq!(power.power_w, None);
    }

    #[test]
    fn the_power_service_s_crank_wins_over_the_speed_and_cadence_service_s() {
        let mut decoder = Decoder::new(BDAddr::default());
        decoder.decode(
            &sensors::CYCLING_POWER_MEASUREMENT,
            &frame("34 00 70 03 ce d8 b6 03 00 00 10 52 38 a8 60 b6"),
            0.0,
        );
        // Its counts are not the power service's: let go.
        assert_eq!(
            decoder.decode(
                &sensors::CSC_MEASUREMENT,
                &[0x02, 0x10, 0x00, 0x00, 0x04],
                0.5
            ),
            None
        );
    }

    #[test]
    fn crank_cadence_replaces_the_ftms_one() {
        let mut decoder = Decoder::new(BDAddr::default());
        let power = sensors::CYCLING_POWER_MEASUREMENT;
        decoder.decode(
            &power,
            &frame("34 00 70 03 ce d8 b6 03 00 00 10 52 38 a8 60 b6"),
            0.0,
        );
        let event = decoder.decode(
            &power,
            &frame("34 00 a7 02 4d e9 bb 03 00 00 2d 5a 3a a8 88 bb"),
            1.0,
        );
        let Some(Event::Trainer(data)) = event else {
            panic!("{event:?}")
        };
        assert_eq!(data.power_w, Some(679));
        assert!((data.cadence_rpm.unwrap() - 93.1).abs() < 0.1);
        // FTMS keeps power and speed but its cadence is dropped from now on.
        let ftms = decoder.decode(
            &ftms::INDOOR_BIKE_DATA,
            &[0x44, 0x00, 0x28, 0x0a, 0x14, 0x00, 0xc8, 0x00],
            1.5,
        );
        let Some(Event::Trainer(data)) = ftms else {
            panic!("{ftms:?}")
        };
        assert_eq!((data.power_w, data.cadence_rpm), (Some(200), None));
    }
}
