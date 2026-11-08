//! `rustine-hub dump`: connect to the devices around the bike and record
//! everything they send, raw, as JSON lines. These captures are what the
//! protocol decoders get tested against.
//!
//! The only thing ever written to a device is "RideOn" to Zwift controllers
//! (unless `--no-handshake`). Trainers are only read and listened to.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use btleplug::api::{Central, CharPropFlags, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::{Adapter, Peripheral};
use futures::StreamExt;
use rustine_proto::{DeviceKind, gatt, hex, zwift};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::annotate::{annotate, is_zwift_idle};
use crate::ble::{self, Found, flag_names, uuid_label};

pub struct Options {
    pub scan: Duration,
    pub only: Vec<String>,
    pub out: Option<PathBuf>,
    pub handshake: bool,
    pub stop_after: Option<Duration>,
    pub verbose: bool,
}

const CONNECT_ATTEMPTS: u32 = 3;
/// Covers the link and the whole GATT discovery that btleplug waits for
/// (BlueZ "ServicesResolved"). On a weak link discovery alone can take tens
/// of seconds; it is much faster once BlueZ has the device in its cache.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const DISCOVER_TIMEOUT: Duration = Duration::from_secs(15);
/// Scan run before a new connection attempt. BlueZ forgets a device it has
/// not heard from for about 30 s once discovery stops ("Method Connect
/// doesn't exist"); hearing it again brings it back.
const REFRESH_SCAN: Duration = Duration::from_secs(4);

/// Connects, retrying. When an attempt times out with the link up, GATT
/// discovery is still running: the next attempt keeps the link and waits
/// for it. Only a device that is not connected gets a refresh scan first.
async fn connect(adapter: &Adapter, p: &Peripheral) -> Result<()> {
    if p.is_connected().await.unwrap_or(false) {
        return Ok(());
    }
    let mut attempt = 1;
    loop {
        match p.connect_with_timeout(CONNECT_TIMEOUT).await {
            Ok(()) => return Ok(()),
            Err(e) if attempt < CONNECT_ATTEMPTS => {
                if p.is_connected().await.unwrap_or(false) {
                    eprintln!(
                        "  attempt {attempt}/{CONNECT_ATTEMPTS}: linked, still discovering services…"
                    );
                } else {
                    eprintln!("  attempt {attempt}/{CONNECT_ATTEMPTS} failed: {e}");
                    if adapter.start_scan(ScanFilter::default()).await.is_ok() {
                        tokio::time::sleep(REFRESH_SCAN).await;
                        let _ = adapter.stop_scan().await;
                    }
                }
                attempt += 1;
            }
            Err(e) => {
                // A timed-out attempt can still complete inside BlueZ later
                // and leave the device connected to nobody: cancel it.
                let _ = p.disconnect().await;
                return Err(e).context(format!("connect ({CONNECT_ATTEMPTS} attempts)"));
            }
        }
    }
}

/// Something a device sent, forwarded from its notification task.
enum Incoming {
    Notification {
        device: usize,
        service: uuid::Uuid,
        characteristic: uuid::Uuid,
        value: Vec<u8>,
    },
    Closed {
        device: usize,
    },
}

/// JSON-lines recorder; `t` is seconds since the start of the dump.
struct Recorder {
    file: std::io::BufWriter<std::fs::File>,
    start: Instant,
}

impl Recorder {
    fn record(&mut self, event: &str, mut fields: Value) -> Result<()> {
        let t = (self.start.elapsed().as_secs_f64() * 1000.0).round() / 1000.0;
        let object = fields
            .as_object_mut()
            .context("record fields must be an object")?;
        object.insert("t".into(), json!(t));
        object.insert("event".into(), json!(event));
        serde_json::to_writer(&mut self.file, &fields)?;
        self.file.write_all(b"\n")?;
        Ok(())
    }

    fn flush(&mut self) -> Result<()> {
        Ok(self.file.flush()?)
    }
}

fn default_output() -> Result<PathBuf> {
    let unix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    std::fs::create_dir_all("captures").context("cannot create captures/")?;
    Ok(PathBuf::from(format!("captures/dump-{unix}.jsonl")))
}

/// Creates the capture file without ever overwriting one: if `path` exists,
/// `name-2.jsonl`, `name-3.jsonl`… are tried instead.
fn create_new(path: &Path) -> Result<(PathBuf, std::fs::File)> {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("dump");
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("jsonl");
    for n in 1..1000 {
        let candidate = if n == 1 {
            path.to_path_buf()
        } else {
            path.with_file_name(format!("{stem}-{n}.{ext}"))
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(e).with_context(|| format!("cannot create {}", candidate.display()));
            }
        }
    }
    bail!("too many captures named like {}", path.display())
}

pub async fn run(adapter: &Adapter, options: Options) -> Result<()> {
    let wanted = match options.out {
        Some(path) => path,
        None => default_output()?,
    };
    let (path, file) = create_new(&wanted)?;
    let mut rec = Recorder {
        file: std::io::BufWriter::new(file),
        start: Instant::now(),
    };
    let unix_ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let adapter_info = adapter.adapter_info().await.unwrap_or_default();
    rec.record("start", json!({ "unix_ms": unix_ms, "tool": concat!("rustine-hub ", env!("CARGO_PKG_VERSION")), "adapter": adapter_info }))?;

    eprintln!(
        "Scanning for {} s… (press a button on each controller, pedal to wake the trainer)",
        options.scan.as_secs()
    );
    let filters: Vec<String> = options.only.iter().map(|f| f.to_lowercase()).collect();
    let mut devices: Vec<Found> = ble::discover(adapter, options.scan)
        .await?
        .into_iter()
        .filter(|f| f.kind.is_some())
        .filter(|f| filters.is_empty() || filters.iter().any(|flt| f.matches(flt)))
        .collect();
    if devices.is_empty() {
        bail!(
            "no controller, trainer or sensor found (are they awake? see `rustine-hub scan --all`)"
        );
    }
    // Zwift controllers stop advertising soon after they wake up: connect
    // to them before anything slower to set up. The sort is stable, so the
    // strongest signal still comes first within each group.
    devices.sort_by_key(|f| !matches!(f.kind, Some(DeviceKind::ZwiftController(_))));

    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut connected = Vec::new();
    for (index, device) in devices.iter().enumerate() {
        rec.record("device", describe_device(device))?;
        let rssi = device
            .props
            .rssi
            .map(|r| format!("{r} dBm"))
            .unwrap_or_else(|| "? dBm".to_string());
        eprintln!("→ {} ({}, {rssi})", device.label(), device.address());
        match setup(adapter, device, index, &tx, options.handshake, &mut rec).await {
            Ok(()) => connected.push(index),
            Err(e) => {
                eprintln!("  ✗ {e:#}");
                rec.record(
                    "error",
                    json!({ "addr": device.address().to_string(), "what": format!("{e:#}") }),
                )?;
            }
        }
    }
    drop(tx);
    rec.flush()?;
    if connected.is_empty() {
        bail!("could not set up any device");
    }

    eprintln!("Recording to {} — Ctrl-C to stop.", path.display());
    let stop_after = async {
        match options.stop_after {
            Some(d) => tokio::time::sleep(d).await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(stop_after);
    let mut open = connected.len();
    let start = Instant::now();
    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            _ = &mut stop_after => break,
            incoming = rx.recv() => match incoming {
                Some(Incoming::Notification { device, service, characteristic, value }) => {
                    let d = &devices[device];
                    rec.record("notify", json!({
                        "addr": d.address().to_string(),
                        "service": service.to_string(),
                        "char": characteristic.to_string(),
                        "hex": hex(&value),
                    }))?;
                    if options.verbose || !is_zwift_idle(&characteristic, &value) {
                        let meaning = annotate(&characteristic, &value).map(|m| format!("  → {m}")).unwrap_or_default();
                        println!("{:>8.3}s  {:<28} {:<38} {}{meaning}", start.elapsed().as_secs_f64(), d.label(), uuid_label(&characteristic), hex(&value));
                    }
                }
                Some(Incoming::Closed { device }) => {
                    let d = &devices[device];
                    eprintln!("✗ {} disconnected", d.label());
                    rec.record("disconnected", json!({ "addr": d.address().to_string() }))?;
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                }
                None => break,
            },
        }
        rec.flush()?;
    }

    for index in connected {
        let _ = devices[index].peripheral.disconnect().await;
    }
    rec.record("stop", json!({}))?;
    rec.flush()?;
    eprintln!("Saved {}", path.display());
    Ok(())
}

fn describe_device(d: &Found) -> Value {
    let manufacturer_data: serde_json::Map<String, Value> = d
        .props
        .manufacturer_data
        .iter()
        .map(|(id, data)| (format!("0x{id:04x}"), json!(hex(data))))
        .collect();
    json!({
        "addr": d.address().to_string(),
        "name": d.name(),
        "kind": d.kind.map(|k| k.label()),
        "rssi": d.props.rssi,
        "manufacturer_data": manufacturer_data,
        "services": d.props.services.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
    })
}

/// Connects, records the GATT layout and the identity characteristics,
/// subscribes to everything that notifies or indicates, and opens the Zwift
/// session when asked.
async fn setup(
    adapter: &Adapter,
    device: &Found,
    index: usize,
    tx: &mpsc::UnboundedSender<Incoming>,
    handshake: bool,
    rec: &mut Recorder,
) -> Result<()> {
    let p = &device.peripheral;
    let addr = device.address().to_string();
    connect(adapter, p).await?;
    p.discover_services_with_timeout(DISCOVER_TIMEOUT)
        .await
        .context("discover services")?;

    let services: Vec<Value> = p
        .services()
        .iter()
        .map(|s| {
            json!({
                "uuid": s.uuid.to_string(),
                "primary": s.primary,
                "characteristics": s.characteristics.iter().map(|c| json!({
                    "uuid": c.uuid.to_string(),
                    "props": flag_names(c.properties),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    rec.record(
        "gatt",
        json!({ "addr": addr, "mtu": p.mtu(), "services": services }),
    )?;

    let characteristics = p.characteristics();
    for c in characteristics.iter().filter(|c| {
        gatt::DESCRIBE_READS.contains(&c.uuid) && c.properties.contains(CharPropFlags::READ)
    }) {
        match p.read(c).await {
            Ok(value) => {
                let text = String::from_utf8(value.clone())
                    .ok()
                    .filter(|s| s.chars().all(|ch| !ch.is_control()));
                eprintln!(
                    "  {} = {}",
                    uuid_label(&c.uuid),
                    text.clone().unwrap_or_else(|| hex(&value))
                );
                rec.record("read", json!({ "addr": addr, "char": c.uuid.to_string(), "hex": hex(&value), "text": text }))?;
            }
            Err(e) => rec.record(
                "error",
                json!({ "addr": addr, "char": c.uuid.to_string(), "what": format!("read: {e}") }),
            )?,
        }
    }

    // Take the stream before subscribing so the first values are not lost.
    let mut notifications = p.notifications().await.context("notification stream")?;
    let forward = tx.clone();
    tokio::spawn(async move {
        while let Some(n) = notifications.next().await {
            let msg = Incoming::Notification {
                device: index,
                service: n.service_uuid,
                characteristic: n.uuid,
                value: n.value,
            };
            if forward.send(msg).is_err() {
                return;
            }
        }
        let _ = forward.send(Incoming::Closed { device: index });
    });

    let mut subscribed = 0;
    for c in characteristics.iter().filter(|c| {
        c.uuid != gatt::SERVICE_CHANGED
            && c.properties
                .intersects(CharPropFlags::NOTIFY | CharPropFlags::INDICATE)
    }) {
        match p.subscribe(c).await {
            Ok(()) => subscribed += 1,
            Err(e) => {
                eprintln!("  ! cannot subscribe to {}: {e}", uuid_label(&c.uuid));
                rec.record("error", json!({ "addr": addr, "char": c.uuid.to_string(), "what": format!("subscribe: {e}") }))?;
            }
        }
    }
    eprintln!("  subscribed to {subscribed} characteristic(s)");

    if handshake && matches!(device.kind, Some(DeviceKind::ZwiftController(_))) {
        let sync_rx = characteristics
            .iter()
            .find(|c| c.uuid == zwift::SYNC_RX_CHARACTERISTIC)
            .context("Zwift controller without its sync RX characteristic (locked firmware?)")?;
        p.write(sync_rx, zwift::RIDE_ON, WriteType::WithoutResponse)
            .await
            .context("write RideOn")?;
        rec.record(
            "write",
            json!({ "addr": addr, "char": sync_rx.uuid.to_string(), "hex": hex(zwift::RIDE_ON) }),
        )?;
        eprintln!("  RideOn sent");
    }
    Ok(())
}
