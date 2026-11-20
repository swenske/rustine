//! `rustine-hub trainer`: drives the trainer by hand, through the feed the
//! game uses, to try it on the bike. Its resistance follows the grade
//! asked for, from the Ride's pad (up and down a percent, Y flat) or
//! typed in; on a trainer that speaks Zwift's protocol, the Ride's
//! shifters (or `+` and `-`) shift its 24 virtual gears.
//!
//! This command writes to the trainer: that is what it is asked for.
//! Quitting (`q`, or Ctrl-C) hands it back: FTMS is reset, and the
//! trainer is disconnected, which ends Zwift's mode.

use std::collections::{HashMap, HashSet};
use std::io::BufRead as _;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use rustine_hub::control::{Protocol, Wish};
use rustine_hub::feed::{self, Event, Feed};
use rustine_proto::zwift::trainer::{GEAR_RATIOS, gear_ratio};
use rustine_proto::zwift::{self, RideButton, Shifter};
use rustine_proto::{DeviceKind, ftms, hex, pb};
use serde_json::json;

use crate::dump::{Recorder, default_output};

pub struct Options {
    pub adapter: usize,
    pub ftms: bool,
    pub out: Option<PathBuf>,
    pub grade_pct: f32,
    pub gear: usize,
    pub rider_kg: f32,
    pub bike_kg: f32,
}

/// What can be typed, a line at a time.
const HELP: &str = "+ / - : harder / easier gear   g 4.5 : a 4.5 % grade   f : flat   q : quit";
/// And what the Ride does.
const RIDE_HELP: &str =
    "On the Ride: shifters for the gears, pad up / down for a percent more or less, Y for flat";

/// The grade asked for with the Ride's buttons newly pressed (`new`, bits
/// of `RideState::pressed`), from `grade`.
fn graded(grade: f32, new: u32) -> f32 {
    let pressed = |b: RideButton| new & (1 << b as u32) != 0;
    if pressed(RideButton::Y) {
        return 0.0;
    }
    let up = f32::from(u8::from(pressed(RideButton::Up)));
    let down = f32::from(u8::from(pressed(RideButton::Down)));
    (grade + up - down).clamp(MIN_GRADE, MAX_GRADE)
}

/// The grades this command asks for, percent.
const MIN_GRADE: f32 = -20.0;
const MAX_GRADE: f32 = 25.0;

/// Reads what is typed on another thread: the feed is not to wait for it.
fn typed() -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { return };
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    rx
}

pub async fn run(options: Options) -> Result<()> {
    let wanted = match options.out {
        Some(path) => path,
        None => default_output("trainer")?,
    };
    let (path, mut rec) = Recorder::create(&wanted)?;
    let unix_ms = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    rec.record(
        "start",
        json!({ "unix_ms": unix_ms, "tool": concat!("rustine-hub ", env!("CARGO_PKG_VERSION")), "command": "trainer" }),
    )?;

    let feed = Feed::start_with(options.adapter, feed::Options { raw: true });
    let mut wish = Wish {
        control: true,
        grade_pct: options.grade_pct,
        gear_ratio: gear_ratio(options.gear),
        rider_kg: options.rider_kg,
        bike_kg: options.bike_kg,
        ftms_only: options.ftms,
    };
    let mut gear = options.gear.clamp(1, GEAR_RATIOS.len());
    feed.wish(wish);
    eprintln!("Looking for the trainer and the controllers… (pedal to wake the trainer)");
    eprintln!("{HELP}");
    eprintln!("{RIDE_HELP}");

    let lines = typed();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut trainers: HashSet<String> = HashSet::new();
    let mut held: HashMap<String, u32> = HashMap::new();
    let mut shifter = Shifter::default();
    let mut was_held = 0u32;
    let mut protocol: Option<Protocol> = None;
    let (mut power, mut cadence) = (None, None);
    let start = Instant::now();
    let mut shown = Instant::now();
    'ride: loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break 'ride,
            _ = tokio::time::sleep(Duration::from_millis(100)) => {}
        }
        let mut shift = 0;
        // The grade moved: shown at once.
        let mut regraded = false;
        for event in feed.drain() {
            match event {
                Event::Status(s) => eprintln!("{s}"),
                Event::Connected { device } => {
                    eprintln!("✓ {} ({})", device.name, device.kind.label());
                    names.insert(device.address.to_string(), device.name.clone());
                    if device.kind == DeviceKind::FtmsTrainer {
                        trainers.insert(device.address.to_string());
                    }
                    rec.record(
                        "device",
                        json!({ "addr": device.address.to_string(), "kind": device.kind.label(), "name": device.name }),
                    )?;
                }
                Event::Disconnected { device } => {
                    eprintln!("✗ {} disconnected", device.name);
                    held.remove(&device.address.to_string());
                    rec.record(
                        "disconnected",
                        json!({ "addr": device.address.to_string() }),
                    )?;
                }
                Event::Control {
                    device,
                    protocol: p,
                } => {
                    protocol = p;
                    match p {
                        Some(Protocol::Zwift) => eprintln!(
                            "► {} driven with Zwift's protocol: grade and {} virtual gears",
                            device.name,
                            GEAR_RATIOS.len()
                        ),
                        Some(Protocol::Ftms) => {
                            eprintln!("► {} driven with FTMS: grade only", device.name)
                        }
                        None => eprintln!("► {} is only read now", device.name),
                    }
                    rec.record(
                        "control",
                        json!({ "addr": device.address.to_string(), "protocol": p.map(|p| format!("{p:?}")) }),
                    )?;
                }
                Event::Trainer(d) => {
                    power = d.power_w.or(power);
                    cadence = d.cadence_rpm.or(cadence);
                }
                Event::Ride { from, state } => {
                    held.insert(from.to_string(), state.pressed);
                    let pressed = held.values().fold(0, |all, p| all | p);
                    shift += shifter.shift(pressed);
                    // The left controller relays the right one: a press is
                    // counted once.
                    let grade = graded(wish.grade_pct, pressed & !was_held);
                    was_held = pressed;
                    if grade != wish.grade_pct {
                        wish.grade_pct = grade;
                        regraded = true;
                    }
                }
                Event::Raw {
                    device,
                    characteristic,
                    value,
                    written,
                } => {
                    let addr = device.to_string();
                    rec.record(
                        if written { "write" } else { "notify" },
                        json!({ "addr": addr, "char": characteristic.to_string(), "hex": hex(&value) }),
                    )?;
                    let name = names.get(&addr).map_or(addr.as_str(), String::as_str);
                    // What the trainer is told and what it answers; not
                    // its stream of data, nor the controllers'.
                    let answer = trainers.contains(&addr)
                        && (characteristic == ftms::CONTROL_POINT
                            || characteristic == zwift::SYNC_TX_CHARACTERISTIC);
                    if written || answer {
                        let body = value.get(1..).map(pb::describe).unwrap_or_default();
                        println!(
                            "{:>8.3}s  {name:<20} {} {}   ({body})",
                            start.elapsed().as_secs_f64(),
                            if written { "→" } else { "←" },
                            hex(&value)
                        );
                    }
                }
                Event::Described { device, info } => {
                    if let Some(firmware) = &info.firmware {
                        eprintln!("  {} · firmware {firmware}", device.name);
                    }
                }
                Event::HeartRate { .. } | Event::Silent { .. } | Event::Adapter(_) => {}
            }
        }
        for line in lines.try_iter() {
            let line = line.trim();
            match line.split_whitespace().collect::<Vec<_>>().as_slice() {
                ["+"] => shift += 1,
                ["-"] => shift -= 1,
                ["f"] => wish.grade_pct = 0.0,
                ["g", grade] => match grade.replace(',', ".").parse::<f32>() {
                    Ok(g) => wish.grade_pct = g.clamp(MIN_GRADE, MAX_GRADE),
                    Err(_) => eprintln!("{HELP}"),
                },
                ["q"] | ["quit"] => break 'ride,
                [] => {}
                _ => eprintln!("{HELP}"),
            }
        }
        if shift != 0 {
            gear = gear
                .saturating_add_signed(shift as isize)
                .clamp(1, GEAR_RATIOS.len());
            wish.gear_ratio = gear_ratio(gear);
        }
        feed.wish(wish);
        if shown.elapsed() >= Duration::from_secs(1) || shift != 0 || regraded {
            shown = Instant::now();
            let gears = match protocol {
                Some(Protocol::Zwift) => format!(
                    "gear {gear:>2}/{} ({:.2})",
                    GEAR_RATIOS.len(),
                    wish.gear_ratio
                ),
                Some(Protocol::Ftms) => "no gears (FTMS)".to_string(),
                None => "not driven".to_string(),
            };
            println!(
                "{gears} · grade {:+.1} % · {} W · {} rpm",
                wish.grade_pct,
                power.map_or("–".to_string(), |p| p.to_string()),
                cadence.map_or("–".to_string(), |c| format!("{c:.0}"))
            );
        }
    }
    eprintln!("Handing the trainer back…");
    drop(feed);
    rec.record("stop", json!({}))?;
    rec.flush()?;
    eprintln!("Done. Capture: {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bit(b: RideButton) -> u32 {
        1 << b as u32
    }

    #[test]
    fn the_pad_climbs_and_descends_a_percent_and_y_flattens() {
        assert_eq!(graded(0.0, bit(RideButton::Up)), 1.0);
        assert_eq!(graded(2.5, bit(RideButton::Down)), 1.5);
        assert_eq!(graded(7.0, bit(RideButton::Y)), 0.0);
        // Other buttons, or nothing new: the same grade.
        assert_eq!(
            graded(3.0, bit(RideButton::A) | bit(RideButton::LeftShift1)),
            3.0
        );
        assert_eq!(graded(3.0, 0), 3.0);
        // Within what the command asks for.
        assert_eq!(graded(MAX_GRADE, bit(RideButton::Up)), MAX_GRADE);
        assert_eq!(graded(MIN_GRADE, bit(RideButton::Down)), MIN_GRADE);
    }
}
