//! `rustine-hub scan`: what is around the bike.

use std::time::Duration;

use anyhow::Result;
use btleplug::api::Central;
use btleplug::platform::Adapter;
use rustine_proto::hex;

use rustine_hub::ble::{self, uuid_label};

pub async fn run(adapter: &Adapter, duration: Duration, all: bool) -> Result<()> {
    eprintln!(
        "Adapter: {}",
        adapter
            .adapter_info()
            .await
            .unwrap_or_else(|e| format!("? ({e})"))
    );
    eprintln!(
        "Listening for {} s… (press a button on each controller and pedal a few strokes to wake the trainer)",
        duration.as_secs()
    );
    let found = ble::discover(adapter, duration).await?;

    let shown: Vec<_> = found.iter().filter(|f| all || f.kind.is_some()).collect();
    if shown.is_empty() {
        eprintln!("Nothing recognised. Try --all, or a longer --seconds.");
        return Ok(());
    }
    println!(
        "{:>5}  {:<17}  {:<24}  {:<20}  details",
        "rssi", "address", "kind", "name"
    );
    for f in shown {
        let kind = f.kind.map(|k| k.label()).unwrap_or_else(|| "-".to_string());
        let mut details: Vec<String> = f
            .props
            .manufacturer_data
            .iter()
            .map(|(id, data)| format!("mfr 0x{id:04x}=[{}]", hex(data)))
            .collect();
        if !f.props.services.is_empty() {
            let services: Vec<_> = f.props.services.iter().map(uuid_label).collect();
            details.push(format!("services {}", services.join(",")));
        }
        println!(
            "{:>5}  {:<17}  {:<24}  {:<20}  {}",
            f.props.rssi.map(|r| r.to_string()).unwrap_or_default(),
            f.address(),
            kind,
            f.name().unwrap_or("-"),
            details.join("  "),
        );
    }
    Ok(())
}
