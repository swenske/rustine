//! `rustine-hub trainer`: drives the trainer by hand, through the feed the
//! game uses, to try it on the bike. Its resistance follows the grade
//! asked for, from the Ride's pad (up and down a percent, Y flat) or
//! typed in; on a trainer that speaks Zwift's protocol, the Ride's
//! shifters (or `+` and `-`) shift its 24 virtual gears. Or it holds a
//! power asked for (ERG: `--power`, or `p 180` typed; the pad then ten
//! watts more or less), once the legs turn and for as long as they do
//! (`erg::Guard`); `g` or `f` goes back to a grade.
//!
//! This command writes to the trainer: that is what it is asked for.
//! Quitting (`q`, or Ctrl-C) hands it back: FTMS is reset, and the
//! trainer is disconnected, which ends Zwift's mode.

use std::collections::{HashMap, HashSet};
use std::io::BufRead as _;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use rustine_hub::control::{MAX_POWER_W, Protocol, Wish};
use rustine_hub::erg::{DROP_RPM, ENGAGE_RPM, Guard, Hold, RESUME_RPM};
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
    /// A power to hold from the start (ERG), watts.
    pub power_w: Option<u16>,
}

/// What can be typed, a line at a time.
const HELP: &str = "+ / - : harder / easier gear   g 4.5 : a 4.5 % grade   f : flat   p 180 : hold 180 W (ERG)   q : quit";
/// And what the Ride does.
const RIDE_HELP: &str = "On the Ride: shifters for the gears, pad up / down for a percent more or less (in ERG, 10 W), Y for flat";
/// A rise of the power bigger than this comes in over three seconds.
const RAMP_OVER_W: u16 = 50;
/// What the pad adds to the power held, watts.
const PAD_W: i32 = 10;

/// The power asked with the Ride's buttons newly pressed (`new`), from
/// `watts`: none (the road) for Y.
fn powered(watts: u16, new: u32) -> Option<u16> {
    let pressed = |b: RideButton| new & (1 << b as u32) != 0;
    if pressed(RideButton::Y) {
        return None;
    }
    let by = PAD_W * (i32::from(pressed(RideButton::Up)) - i32::from(pressed(RideButton::Down)));
    Some((i32::from(watts) + by).clamp(0, i32::from(MAX_POWER_W)) as u16)
}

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

    // Trying devices is what it is for: those on trial too.
    let feed = Feed::start_with(
        options.adapter,
        feed::Options {
            raw: true,
            trials: true,
        },
    );
    let mut wish = Wish {
        control: true,
        grade_pct: options.grade_pct,
        gear_ratio: gear_ratio(options.gear),
        rider_kg: options.rider_kg,
        bike_kg: options.bike_kg,
        ftms_only: options.ftms,
        power_w: None,
    };
    // The power asked (ERG), and what keeps the legs from stalling.
    let mut erg = options.power_w.map(|w| w.min(MAX_POWER_W));
    let mut guard = Guard::new(RAMP_OVER_W);
    let mut held = Hold::Road { stalled: false };
    let mut gear = options.gear.clamp(1, GEAR_RATIOS.len());
    feed.wish(wish);
    eprintln!("Looking for the trainer and the controllers… (pedal to wake the trainer)");
    eprintln!("{HELP}");
    eprintln!("{RIDE_HELP}");

    let lines = typed();
    let mut names: HashMap<String, String> = HashMap::new();
    let mut trainers: HashSet<String> = HashSet::new();
    let mut pressed_by: HashMap<String, u32> = HashMap::new();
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
                    if matches!(
                        device.kind,
                        DeviceKind::FtmsTrainer | DeviceKind::FecTrainer
                    ) {
                        trainers.insert(device.address.to_string());
                    }
                    rec.record(
                        "device",
                        json!({ "addr": device.address.to_string(), "kind": device.kind.label(), "name": device.name }),
                    )?;
                }
                Event::Disconnected { device } => {
                    eprintln!("✗ {} disconnected", device.name);
                    pressed_by.remove(&device.address.to_string());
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
                        Some(Protocol::Levels) => eprintln!(
                            "► {} driven with FTMS by resistance levels: the grade made a level",
                            device.name
                        ),
                        Some(Protocol::Fec) => {
                            eprintln!("► {} driven with FE-C: grade only", device.name)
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
                    pressed_by.insert(from.to_string(), state.pressed);
                    let pressed = pressed_by.values().fold(0, |all, p| all | p);
                    shift += shifter.shift(pressed);
                    // The left controller relays the right one: a press is
                    // counted once.
                    let new = pressed & !was_held;
                    was_held = pressed;
                    match erg {
                        // In ERG, the pad moves the power; Y, the road.
                        Some(watts) => {
                            let now = powered(watts, new);
                            if now != erg {
                                erg = now;
                                wish.grade_pct = if now.is_none() { 0.0 } else { wish.grade_pct };
                                regraded = true;
                            }
                        }
                        None => {
                            let grade = graded(wish.grade_pct, new);
                            if grade != wish.grade_pct {
                                wish.grade_pct = grade;
                                regraded = true;
                            }
                        }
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
                Event::HoldsPower { device, range } => {
                    let within = range.map_or(String::new(), |r| {
                        format!(", {} to {} W by {} W", r.min_w, r.max_w, r.step_w)
                    });
                    eprintln!("  {} holds a power asked (ERG){within}", device.name);
                }
                Event::Resistance { share } => {
                    eprintln!("► resistance at {:.0} % of the machine's", share * 100.0)
                }
                Event::Refused { device, what } => {
                    eprintln!("✗ {} refused: {what:?}", device.name)
                }
                Event::Locked { device } => eprintln!(
                    "✗ {}: its firmware keeps it to Zwift, it cannot be used",
                    device.name
                ),
                Event::Unknown { name, .. } => eprintln!(
                    "? {}: a device of sport Rustine does not know",
                    name.as_deref().unwrap_or("(no name)")
                ),
                Event::HeartRate { .. }
                | Event::Silent { .. }
                | Event::Adapter(_)
                | Event::Layout { .. }
                | Event::Sample { .. } => {}
            }
        }
        for line in lines.try_iter() {
            let line = line.trim();
            match line.split_whitespace().collect::<Vec<_>>().as_slice() {
                ["+"] => shift += 1,
                ["-"] => shift -= 1,
                ["f"] => {
                    erg = None;
                    wish.grade_pct = 0.0;
                }
                ["g", grade] => match grade.replace(',', ".").parse::<f32>() {
                    Ok(g) => {
                        erg = None;
                        wish.grade_pct = g.clamp(MIN_GRADE, MAX_GRADE);
                    }
                    Err(_) => eprintln!("{HELP}"),
                },
                ["p", watts] => match watts.parse::<u16>() {
                    Ok(w) => erg = Some(w.min(MAX_POWER_W)),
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
        // What the guard lets the trainer be asked.
        let now_held = guard.hold(erg, cadence, start.elapsed().as_secs_f64());
        match (held, now_held) {
            (Hold::Power(_), Hold::Road { stalled: true }) => eprintln!(
                "! the legs slowed under {DROP_RPM:.0} rpm: the power is let go, the road is flat until {RESUME_RPM:.0} rpm"
            ),
            (Hold::Road { stalled: true }, Hold::Power(_)) => {
                eprintln!("✓ the legs turn again: the power comes back gently")
            }
            _ => {}
        }
        if std::mem::discriminant(&held) != std::mem::discriminant(&now_held) {
            regraded = true;
        }
        held = now_held;
        wish.power_w = match held {
            Hold::Power(w) => Some(w),
            Hold::Road { .. } => None,
        };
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
                Some(Protocol::Levels) => "no gears (FTMS, by levels)".to_string(),
                Some(Protocol::Fec) => "no gears (FE-C)".to_string(),
                None => "not driven".to_string(),
            };
            let asked = match (erg, held) {
                (None, _) => format!("grade {:+.1} %", wish.grade_pct),
                (Some(w), Hold::Power(now)) if now == w => format!("ERG {w} W"),
                (Some(w), Hold::Power(now)) => format!("ERG {w} W (now {now} W, coming in)"),
                (Some(w), Hold::Road { stalled: false }) => {
                    format!("ERG {w} W once the legs turn at {ENGAGE_RPM:.0} rpm (flat meanwhile)")
                }
                (Some(w), Hold::Road { stalled: true }) => {
                    format!("ERG {w} W let go: flat until {RESUME_RPM:.0} rpm")
                }
            };
            println!(
                "{gears} · {asked} · {} W · {} rpm",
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
    fn in_erg_the_pad_asks_ten_watts_more_or_less_and_y_the_road() {
        assert_eq!(powered(180, bit(RideButton::Up)), Some(190));
        assert_eq!(powered(180, bit(RideButton::Down)), Some(170));
        assert_eq!(powered(180, bit(RideButton::Y)), None);
        assert_eq!(powered(180, 0), Some(180));
        assert_eq!(powered(5, bit(RideButton::Down)), Some(0));
        assert_eq!(powered(MAX_POWER_W, bit(RideButton::Up)), Some(MAX_POWER_W));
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
