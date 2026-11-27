//! Human-readable reading of a characteristic value, for the console.

use rustine_proto::{fec, ftms, gatt, pb, sensors, zwift};
use uuid::Uuid;

/// What a notification means, when Rustine knows. `None` for values it
/// cannot read yet: they are still recorded raw.
pub fn annotate(characteristic: &Uuid, value: &[u8]) -> Option<String> {
    match *characteristic {
        ftms::INDOOR_BIKE_DATA => ftms::IndoorBikeData::parse(value).map(|d| bike_data(&d)),
        sensors::CYCLING_POWER_MEASUREMENT => {
            sensors::cycling_power_w(value).map(|w| format!("power {w} W"))
        }
        sensors::CSC_MEASUREMENT => Some(match sensors::csc_crank(value) {
            Some(c) => format!("crank {} turns at {}/1024 s", c.revolutions, c.event_time),
            None => "speed and cadence, no crank".to_string(),
        }),
        fec::FROM_TRAINER => fec::Page::parse(value).map(|page| fec_page(&page)),
        ftms::FEATURE => ftms::Features::parse(value).map(|f| {
            format!(
                "features: power {}, road {}, levels {}, ERG {}",
                yes(f.measures_power()),
                yes(f.simulation()),
                yes(f.resistance_target()),
                yes(f.power_target())
            )
        }),
        ftms::SUPPORTED_RESISTANCE_LEVEL_RANGE => ftms::ResistanceRange::parse(value).map(|r| {
            format!(
                "resistance levels {} to {} by {} (tenths)",
                r.min, r.max, r.step
            )
        }),
        sensors::HEART_RATE_MEASUREMENT => {
            sensors::heart_rate_bpm(value).map(|b| format!("heart rate {b} bpm"))
        }
        gatt::BATTERY_LEVEL => value.first().map(|b| format!("battery {b} %")),
        zwift::ASYNC_CHARACTERISTIC | zwift::SYNC_TX_CHARACTERISTIC => {
            zwift::Message::parse(value).map(|m| zwift_message(&m))
        }
        _ => None,
    }
}

/// Whether a value is one of the idle messages Zwift controllers repeat
/// while nothing happens.
pub fn is_zwift_idle(characteristic: &Uuid, value: &[u8]) -> bool {
    *characteristic == zwift::ASYNC_CHARACTERISTIC
        && matches!(
            zwift::Message::parse(value),
            Some(zwift::Message::Typed {
                kind: zwift::MessageType::Idle,
                ..
            })
        )
}

fn yes(said: bool) -> &'static str {
    if said { "yes" } else { "no" }
}

fn fec_page(page: &fec::Page) -> String {
    let or = |v: Option<String>| v.unwrap_or_else(|| "unsaid".to_string());
    match page {
        fec::Page::General { speed_kmh } => {
            format!(
                "FE-C speed {}",
                or(speed_kmh.map(|v| format!("{v:.1} km/h")))
            )
        }
        fec::Page::Trainer {
            cadence_rpm,
            power_w,
        } => format!(
            "FE-C cadence {}, power {}",
            or(cadence_rpm.map(|v| format!("{v} rpm"))),
            or(power_w.map(|v| format!("{v} W")))
        ),
        fec::Page::Capabilities(c) => format!(
            "FE-C can do: road {}, ERG {}, basic {}, up to {}",
            yes(c.simulation),
            yes(c.power_target),
            yes(c.basic),
            or(c.max_resistance_n.map(|n| format!("{n} N")))
        ),
        fec::Page::Other(n) => format!("FE-C page {n}"),
    }
}

fn bike_data(d: &ftms::IndoorBikeData) -> String {
    let mut parts = Vec::new();
    if let Some(v) = d.speed_kmh {
        parts.push(format!("speed {v:.1} km/h"));
    }
    if let Some(v) = d.cadence_rpm {
        parts.push(format!("cadence {v:.0} rpm"));
    }
    if let Some(v) = d.power_w {
        parts.push(format!("power {v} W"));
    }
    if let Some(v) = d.resistance_level {
        parts.push(format!("resistance {v}"));
    }
    if let Some(v) = d.heart_rate_bpm {
        parts.push(format!("heart rate {v} bpm"));
    }
    if let Some(v) = d.total_distance_m {
        parts.push(format!("distance {v} m"));
    }
    if let Some(v) = d.elapsed_time_s {
        parts.push(format!("elapsed {v} s"));
    }
    if parts.is_empty() {
        "indoor bike data (no field)".to_string()
    } else {
        parts.join(", ")
    }
}

fn zwift_message(m: &zwift::Message<'_>) -> String {
    match m {
        zwift::Message::RideOnReply { header, public_key } => {
            format!(
                "RideOn reply, header {}, public key {} bytes",
                rustine_proto::hex(header),
                public_key.len()
            )
        }
        zwift::Message::Typed { kind, payload } => {
            if let Some(level) = m.battery_level() {
                format!("battery {level} %")
            } else if let Some(state) = m.ride_state() {
                ride_state(&state)
            } else if let Some(text) = m.report_text() {
                format!("report: {text}")
            } else {
                format!("{kind:?} {}", pb::describe(payload))
            }
        }
    }
}

fn ride_state(s: &zwift::RideState) -> String {
    let mut parts: Vec<String> = s
        .pressed_bits()
        .into_iter()
        .map(|bit| match zwift::RideButton::from_bit(bit) {
            Some(button) => button.label().to_string(),
            None => format!("bit {bit}"),
        })
        .collect();
    parts.extend(
        s.active_analog()
            .map(|a| format!("paddle {}={}", a.slot, a.value)),
    );
    if parts.is_empty() {
        "Ride: released".to_string()
    } else {
        format!("Ride: {}", parts.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trainer_data() {
        let value = [0x44, 0x00, 0x28, 0x0a, 0xb4, 0x00, 0xc8, 0x00];
        assert_eq!(
            annotate(&ftms::INDOOR_BIKE_DATA, &value).as_deref(),
            Some("speed 26.0 km/h, cadence 90 rpm, power 200 W")
        );
    }

    #[test]
    fn zwift_messages() {
        let pressed = [0x23, 0x08, 0xfd, 0xff, 0xff, 0xff, 0x0f];
        let ride = annotate(&zwift::ASYNC_CHARACTERISTIC, &pressed);
        assert_eq!(ride.as_deref(), Some("Ride: up"));
        let shift_and_paddle = [
            0x23, 0x08, 0xff, 0xdf, 0xff, 0xff, 0x0f, 0x1a, 0x05, 0x08, 0x01, 0x10, 0xc8, 0x01,
        ];
        let ride = annotate(&zwift::ASYNC_CHARACTERISTIC, &shift_and_paddle);
        assert_eq!(ride.as_deref(), Some("Ride: right shifter 1, paddle 1=100"));
        let released = [0x23, 0x08, 0xff, 0xff, 0xff, 0xff, 0x0f];
        let ride = annotate(&zwift::ASYNC_CHARACTERISTIC, &released);
        assert_eq!(ride.as_deref(), Some("Ride: released"));
        assert!(is_zwift_idle(&zwift::ASYNC_CHARACTERISTIC, &[0x15]));
        assert!(!is_zwift_idle(&ftms::INDOOR_BIKE_DATA, &[0x15]));
    }

    #[test]
    fn unknown_characteristic() {
        assert_eq!(annotate(&gatt::sig(0xffff), &[1, 2]), None);
    }
}
