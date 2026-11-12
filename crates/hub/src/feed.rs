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
use rustine_proto::{DeviceKind, ftms, sensors, zwift};
use tokio::sync::watch;
use tokio::task::JoinSet;

use crate::ble;
use crate::control::{Driver, Protocol, Wish};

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
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub address: BDAddr,
    pub kind: DeviceKind,
    pub name: String,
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
/// How long a stopping feed gives its trainer to be handed back.
const HAND_BACK: Duration = Duration::from_secs(3);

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
    let (closed_tx, mut closed_rx) = tokio::sync::mpsc::unbounded_channel::<BDAddr>();
    let mut connected: HashMap<BDAddr, (Peripheral, Device)> = HashMap::new();
    let mut drivers = JoinSet::new();

    'feed: loop {
        // Forget devices whose notification stream ended.
        while let Ok(address) = closed_rx.try_recv() {
            if let Some((_, device)) = connected.remove(&address) {
                let _ = tx.send(Event::Disconnected { device });
            }
        }
        let has_trainer = connected
            .values()
            .any(|(_, d)| matches!(d.kind, DeviceKind::FtmsTrainer | DeviceKind::CyclingPower));
        let _ = tx.send(Event::Status("Bluetooth: looking for devices…".to_string()));

        let found = tokio::select! {
            _ = &mut stopped => break,
            found = ble::discover(&adapter, SCAN) => found,
        };
        match found {
            Ok(found) => {
                for f in found {
                    let Some(kind) = f.kind else { continue };
                    if connected.contains_key(&f.address()) {
                        continue;
                    }
                    let is_trainer =
                        matches!(kind, DeviceKind::FtmsTrainer | DeviceKind::CyclingPower);
                    if is_trainer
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
        DeviceKind::CyclingPower => &[sensors::CYCLING_POWER_MEASUREMENT],
        DeviceKind::HeartRate => &[sensors::HEART_RATE_MEASUREMENT],
        DeviceKind::ZwiftController(_) => {
            &[zwift::ASYNC_CHARACTERISTIC, zwift::SYNC_TX_CHARACTERISTIC]
        }
    };

    // Take the stream before subscribing so the first values are not lost.
    let mut notifications = p.notifications().await.context("notification stream")?;
    let characteristics = p.characteristics();
    for c in characteristics.iter().filter(|c| {
        wanted.contains(&c.uuid)
            && c.properties
                .intersects(CharPropFlags::NOTIFY | CharPropFlags::INDICATE)
    }) {
        p.subscribe(c)
            .await
            .with_context(|| format!("subscribe to {}", c.uuid))?;
    }
    if let DeviceKind::ZwiftController(_) = device.kind {
        let sync_rx = characteristics
            .iter()
            .find(|c| c.uuid == zwift::SYNC_RX_CHARACTERISTIC)
            .context("Zwift controller without its sync RX characteristic (locked firmware?)")?;
        p.write(sync_rx, zwift::RIDE_ON, WriteType::WithoutResponse)
            .await
            .context("write RideOn")?;
    }

    let (answers_tx, answers) = tokio::sync::mpsc::unbounded_channel();
    let driver = (device.kind == DeviceKind::FtmsTrainer).then(|| Driver {
        peripheral: p.clone(),
        device: device.clone(),
        characteristics: characteristics.iter().cloned().collect(),
        wish: wish.clone(),
        answers,
        events: tx.clone(),
        raw: options.raw,
    });

    let tx = tx.clone();
    let closed = closed.clone();
    let from = device.address;
    tokio::spawn(async move {
        let mut decoder = Decoder::new(from);
        let start = std::time::Instant::now();
        while let Some(n) = notifications.next().await {
            let now_s = start.elapsed().as_secs_f64();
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
                ftms::CONTROL_POINT | zwift::SYNC_TX_CHARACTERISTIC | zwift::ASYNC_CHARACTERISTIC
            ) {
                // Nobody listens on a controller's.
                let _ = answers_tx.send((n.uuid, n.value.clone()));
            }
            if let Some(event) = decoder.decode(&n.uuid, &n.value, now_s) {
                if tx.send(event).is_err() {
                    return;
                }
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
}

impl Decoder {
    pub fn new(from: BDAddr) -> Self {
        Self {
            from,
            crank: sensors::CrankCadence::default(),
            crank_seen: false,
        }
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
                    cadence_rpm: d.cadence_rpm.filter(|_| !self.crank_seen),
                    speed_kmh: d.speed_kmh,
                }))
            }
            sensors::CYCLING_POWER_MEASUREMENT => {
                let m = sensors::CyclingPower::parse(value)?;
                let cadence_rpm = m.crank.map(|crank| {
                    self.crank_seen = true;
                    self.crank.update(crank, now_s)
                });
                Some(Event::Trainer(TrainerData {
                    power_w: Some(m.power_w),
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
