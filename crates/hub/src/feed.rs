//! Live feed of the devices around the bike, for applications.
//!
//! [`Feed::start`] runs on its own thread with its own async runtime: it
//! looks for a trainer, Zwift controllers and a heart rate strap, connects
//! to them, reconnects when they drop, and sends what they report as
//! [`Event`]s that a game loop can drain without blocking.
//!
//! The feed only listens to trainers. The only thing it writes is `RideOn`
//! to Zwift controllers, which opens their session.

use std::collections::HashMap;
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{Context, Result};
use btleplug::api::{BDAddr, CharPropFlags, Peripheral as _, WriteType};
use btleplug::platform::{Adapter, Peripheral};
use futures::StreamExt;
use rustine_proto::{DeviceKind, ftms, sensors, zwift};

use crate::ble;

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

/// Running feed; dropping it disconnects every device.
pub struct Feed {
    events: mpsc::Receiver<Event>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Feed {
    /// Starts the feed on Bluetooth adapter `adapter_index`.
    pub fn start(adapter_index: usize) -> Self {
        let (tx, events) = mpsc::channel();
        let (stop, stopped) = tokio::sync::oneshot::channel();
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
                runtime.block_on(run(adapter_index, tx, stopped));
            })
            .ok();
        Self {
            events,
            stop: Some(stop),
            thread,
        }
    }

    /// Events received since the last call, without waiting.
    pub fn drain(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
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

async fn run(
    adapter_index: usize,
    tx: mpsc::Sender<Event>,
    mut stopped: tokio::sync::oneshot::Receiver<()>,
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

    loop {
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
                    let setup = tokio::select! {
                        _ = &mut stopped => { disconnect_all(&connected).await; return; }
                        r = attach(&adapter, &f.peripheral, &device, &tx, &closed_tx) => r,
                    };
                    match setup {
                        Ok(()) => {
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
    disconnect_all(&connected).await;
}

async fn disconnect_all(connected: &HashMap<BDAddr, (Peripheral, Device)>) {
    for (peripheral, _) in connected.values() {
        let _ = peripheral.disconnect().await;
    }
}

/// Connects to one device, subscribes to what Rustine reads from it and
/// forwards its notifications as events.
async fn attach(
    adapter: &Adapter,
    p: &Peripheral,
    device: &Device,
    tx: &mpsc::Sender<Event>,
    closed: &tokio::sync::mpsc::UnboundedSender<BDAddr>,
) -> Result<()> {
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
        DeviceKind::FtmsTrainer => &[ftms::INDOOR_BIKE_DATA],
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

    let tx = tx.clone();
    let closed = closed.clone();
    let from = device.address;
    tokio::spawn(async move {
        while let Some(n) = notifications.next().await {
            if let Some(event) = decode(from, &n.uuid, &n.value) {
                if tx.send(event).is_err() {
                    return;
                }
            }
        }
        let _ = closed.send(from);
    });
    Ok(())
}

/// Turns one notification into an event, when it carries something the
/// game uses.
pub fn decode(from: BDAddr, characteristic: &uuid::Uuid, value: &[u8]) -> Option<Event> {
    match *characteristic {
        ftms::INDOOR_BIKE_DATA => {
            let d = ftms::IndoorBikeData::parse(value)?;
            Some(Event::Trainer(TrainerData {
                power_w: d.power_w,
                cadence_rpm: d.cadence_rpm,
                speed_kmh: d.speed_kmh,
            }))
        }
        sensors::CYCLING_POWER_MEASUREMENT => Some(Event::Trainer(TrainerData {
            power_w: Some(sensors::cycling_power_w(value)?),
            ..TrainerData::default()
        })),
        sensors::HEART_RATE_MEASUREMENT => Some(Event::HeartRate {
            bpm: sensors::heart_rate_bpm(value)?,
        }),
        zwift::ASYNC_CHARACTERISTIC => {
            let state = zwift::Message::parse(value)?.ride_state()?;
            Some(Event::Ride { from, state })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_trainer_and_ride() {
        let from = BDAddr::default();
        let trainer = decode(
            from,
            &ftms::INDOOR_BIKE_DATA,
            &[0x44, 0x00, 0x28, 0x0a, 0xb4, 0x00, 0xc8, 0x00],
        );
        assert_eq!(
            trainer,
            Some(Event::Trainer(TrainerData {
                power_w: Some(200),
                cadence_rpm: Some(90.0),
                speed_kmh: Some(26.0),
            }))
        );
        let ride = decode(
            from,
            &zwift::ASYNC_CHARACTERISTIC,
            &[0x23, 0x08, 0xfd, 0xff, 0xff, 0xff, 0x0f],
        );
        let Some(Event::Ride { state, .. }) = ride else {
            panic!("{ride:?}")
        };
        assert_eq!(state.buttons(), vec![zwift::RideButton::Up]);
        assert_eq!(decode(from, &zwift::ASYNC_CHARACTERISTIC, &[0x15]), None);
    }
}
