//! Thin layer over btleplug: adapter selection and discovery.

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{Context, Result};
use btleplug::api::{
    BDAddr, Central, CentralEvent, CharPropFlags, Manager as _, Peripheral as _,
    PeripheralProperties, ScanFilter,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::StreamExt;
use rustine_proto::DeviceKind;

pub async fn adapter(index: usize) -> Result<Adapter> {
    let manager = Manager::new()
        .await
        .context("cannot reach the Bluetooth stack (is bluetoothd running?)")?;
    let adapters = manager
        .adapters()
        .await
        .context("cannot list Bluetooth adapters")?;
    let count = adapters.len();
    adapters
        .into_iter()
        .nth(index)
        .with_context(|| format!("no Bluetooth adapter #{index} ({count} found)"))
}

/// A peripheral seen during a scan.
pub struct Found {
    pub peripheral: Peripheral,
    pub props: PeripheralProperties,
    pub kind: Option<DeviceKind>,
}

impl Found {
    pub fn name(&self) -> Option<&str> {
        self.props
            .local_name
            .as_deref()
            .or(self.props.advertisement_name.as_deref())
    }

    pub fn address(&self) -> BDAddr {
        self.props.address
    }

    /// Short human label: kind (or name) plus the end of the address, which
    /// tells the two sides of a controller apart.
    pub fn label(&self) -> String {
        let what = match (&self.kind, self.name()) {
            (Some(kind), _) => kind.label(),
            (None, Some(name)) => name.to_string(),
            (None, None) => "unknown".to_string(),
        };
        let addr = self.address().to_string();
        format!("{what} …{}", &addr[addr.len().saturating_sub(5)..])
    }

    /// Whether `filter` (lowercase) matches the name, address or kind.
    pub fn matches(&self, filter: &str) -> bool {
        let haystacks = [
            self.name().unwrap_or_default().to_lowercase(),
            self.address().to_string().to_lowercase(),
            self.kind
                .map(|k| k.label().to_lowercase())
                .unwrap_or_default(),
        ];
        haystacks.iter().any(|h| h.contains(filter))
    }
}

/// Listens for advertisements for `duration`, then returns the peripherals
/// heard during that time, strongest signal first, plus those already
/// connected (a connected peripheral stops advertising). Devices BlueZ
/// merely remembers are left out.
///
/// Properties are read before the scan stops: BlueZ only exposes a
/// device's RSSI while discovery is running.
pub async fn discover(adapter: &Adapter, duration: Duration) -> Result<Vec<Found>> {
    let mut events = adapter
        .events()
        .await
        .context("cannot listen to Bluetooth events")?;
    adapter
        .start_scan(ScanFilter::default())
        .await
        .context("cannot start scanning")?;

    let mut heard = HashSet::new();
    let deadline = tokio::time::sleep(duration);
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            _ = &mut deadline => break,
            event = events.next() => match event {
                Some(
                    CentralEvent::DeviceDiscovered(id)
                    | CentralEvent::DeviceUpdated(id)
                    | CentralEvent::ManufacturerDataAdvertisement { id, .. }
                    | CentralEvent::ServiceDataAdvertisement { id, .. }
                    | CentralEvent::ServicesAdvertisement { id, .. }
                    | CentralEvent::RssiUpdate { id, .. },
                ) => {
                    heard.insert(id);
                }
                Some(_) => {}
                None => break,
            },
        }
    }

    let mut found = Vec::new();
    for peripheral in adapter.peripherals().await? {
        let connected = peripheral.is_connected().await.unwrap_or(false);
        if !connected && !heard.contains(&peripheral.id()) {
            continue;
        }
        let Some(props) = peripheral.properties().await? else {
            continue;
        };
        let kind = DeviceKind::classify(&props.manufacturer_data, &props.services);
        found.push(Found {
            peripheral,
            props,
            kind,
        });
    }
    adapter.stop_scan().await.context("cannot stop scanning")?;
    found.sort_by_key(|f| std::cmp::Reverse(f.props.rssi));
    Ok(found)
}

/// `READ | NOTIFY` as `["read", "notify"]`.
pub fn flag_names(flags: CharPropFlags) -> Vec<&'static str> {
    [
        (CharPropFlags::BROADCAST, "broadcast"),
        (CharPropFlags::READ, "read"),
        (
            CharPropFlags::WRITE_WITHOUT_RESPONSE,
            "write-without-response",
        ),
        (CharPropFlags::WRITE, "write"),
        (CharPropFlags::NOTIFY, "notify"),
        (CharPropFlags::INDICATE, "indicate"),
        (CharPropFlags::AUTHENTICATED_SIGNED_WRITES, "signed-write"),
        (CharPropFlags::EXTENDED_PROPERTIES, "extended"),
    ]
    .into_iter()
    .filter(|(flag, _)| flags.contains(*flag))
    .map(|(_, name)| name)
    .collect()
}

/// A UUID in its 16-bit form when it is a Bluetooth SIG one (`0x2ad2`),
/// in full otherwise.
pub fn uuid_label(uuid: &uuid::Uuid) -> String {
    match rustine_proto::gatt::short(uuid) {
        Some(short) => format!("0x{short:04x}"),
        None => uuid.to_string(),
    }
}
