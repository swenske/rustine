//! Zwift's trainer protocol: how Zwift drives the trainers that speak it
//! (Wahoo KICKR CORE, Zwift Hub, JetBlack Victory…), through the same
//! service as the controllers ([`super::SERVICE`]), unencrypted.
//!
//! What is known, from public work (Makinolo's write-up, made on a KICKR
//! Core; the `zwift.proto` of pymmog/virtual-cog, in the public domain)
//! and from our own captures:
//!
//! - The app writes [`super::RIDE_ON`] to [`super::SYNC_RX_CHARACTERISTIC`]
//!   and the trainer answers with a message that starts with the same
//!   bytes ([`is_ride_on_answer`]).
//! - Then each message is one type byte and a protobuf payload. The app
//!   writes a `HubCommand` ([`COMMAND`]): a simulated road ([`simulation`])
//!   or a virtual gear with the weights the trainer's physics use
//!   ([`physical`]), or a power to hold, ERG ([`power_target`]: its field
//!   3 in virtual-cog's `zwift.proto`, not yet tried on a trainer). The trainer works the resistance out by itself, from
//!   the cadence and the ratio of the bike's real gear, which it measures:
//!   a single cog behind the bike is enough for 24 gears.
//! - The trainer notifies its `HubRidingData` ([`RIDING_DATA`]) about once
//!   a second on [`super::ASYNC_CHARACTERISTIC`].
//!
//! Drag and rolling resistance are not in FTMS's scales: Zwift always
//! sends [`CWA_X10000`] and [`CRR_X100000`], and other values make the
//! load wrong while gears and grades still seem to answer.
//!
//! The trainer stays in this mode for as long as the app is connected:
//! an app that is done disconnects it (the KICKR CORE's firmware 1.5.36
//! fixed a mode that outlived the app).

use crate::pb::{Value, Writer, fields};

/// The trainer's riding data, about once a second.
pub const RIDING_DATA: u8 = 0x03;
/// A `HubCommand`, from the app.
pub const COMMAND: u8 = 0x04;
/// A question to the trainer, from the app.
pub const INFO_REQUEST: u8 = 0x00;
/// What [`INFO_REQUEST`] asks for the gear ratio in use.
pub const INFO_GEAR_RATIO: u64 = 520;

/// Drag area as the trainer takes it (C·A × 10000): what Zwift sends.
pub const CWA_X10000: u64 = 5100;
/// Rolling resistance as the trainer takes it (Crr × 100000): what Zwift
/// sends.
pub const CRR_X100000: u64 = 400;

/// Zwift's 24 virtual gears, as chainring over cog, the easiest first.
pub const GEAR_RATIOS: [f32; 24] = [
    0.75, 0.87, 0.99, 1.11, 1.23, 1.38, 1.53, 1.68, 1.86, 2.04, 2.22, 2.40, 2.61, 2.82, 3.03, 3.24,
    3.49, 3.74, 3.99, 4.24, 4.54, 4.84, 5.14, 5.49,
];
/// The gear a ride starts in, counted from 1: about the 34×14 of a bike
/// on the Zwift Cog.
pub const FIRST_GEAR: usize = 12;

/// The ratio of a gear counted from 1, the nearest one outside the range.
pub fn gear_ratio(gear: usize) -> f32 {
    GEAR_RATIOS[gear.clamp(1, GEAR_RATIOS.len()) - 1]
}

/// Whether a message is the trainer's answer to `RideOn`.
pub fn is_ride_on_answer(bytes: &[u8]) -> bool {
    bytes.starts_with(super::RIDE_ON)
}

fn command(field: u32, inner: Writer) -> Vec<u8> {
    let mut out = vec![COMMAND];
    out.extend(Writer::new().message(field, inner).into_bytes());
    out
}

/// A road of `grade_pct` (positive uphill), with Zwift's drag and rolling
/// resistance and no wind.
pub fn simulation(grade_pct: f32) -> Vec<u8> {
    let incline = (grade_pct * 100.0)
        .round()
        .clamp(i32::MIN as f32, i32::MAX as f32) as i64;
    command(
        4,
        Writer::new()
            .sint(2, incline)
            .varint(3, CWA_X10000)
            .varint(4, CRR_X100000),
    )
}

fn scaled(value: f32, by: f32) -> u64 {
    (value * by).round().max(0.0) as u64
}

/// The virtual gear (chainring over cog) and the weights, kg.
pub fn physical(gear_ratio: f32, bike_kg: f32, rider_kg: f32) -> Vec<u8> {
    command(
        5,
        Writer::new()
            .varint(2, scaled(gear_ratio, 10_000.0))
            .varint(4, scaled(bike_kg, 100.0))
            .varint(5, scaled(rider_kg, 100.0)),
    )
}

/// A power to hold whatever the cadence (ERG), watts: `HubCommand`'s
/// field 3, `PowerTarget`.
pub fn power_target(watts: u32) -> Vec<u8> {
    let mut out = vec![COMMAND];
    out.extend(Writer::new().varint(3, u64::from(watts)).into_bytes());
    out
}

/// Asks the trainer the gear ratio it is using.
pub fn ask_gear_ratio() -> Vec<u8> {
    let mut out = vec![INFO_REQUEST];
    out.extend(Writer::new().varint(1, INFO_GEAR_RATIO).into_bytes());
    out
}

/// One `HubRidingData` message.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RidingData {
    pub power_w: u32,
    pub cadence_rpm: u32,
    /// Field 3, called a speed times 100 by others; the KICKR CORE says
    /// 342 standing still, so not a speed of the bike. The game does not
    /// use it: its speed comes from the power.
    pub speed_x100: u32,
    /// From a strap the trainer is paired with; 0 without one.
    pub heart_rate_bpm: u32,
}

impl RidingData {
    /// Decodes a whole message, its type byte included.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let payload = bytes.strip_prefix(&[RIDING_DATA])?;
        let mut d = Self::default();
        for field in fields(payload).ok()? {
            let Value::Varint(v) = field.value else {
                continue;
            };
            let v = u32::try_from(v).unwrap_or(u32::MAX);
            match field.number {
                1 => d.power_w = v,
                2 => d.cadence_rpm = v,
                3 => d.speed_x100 = v,
                4 => d.heart_rate_bpm = v,
                _ => {}
            }
        }
        Some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    fn frame(hex: &str) -> Vec<u8> {
        hex.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    #[test]
    fn riding_data_as_makinolo_decoded_it() {
        let d = RidingData::parse(&frame(
            "03 08 be 01 10 50 18 bd 06 20 00 28 e2 ba 01 30 8b eb 01",
        ))
        .unwrap();
        assert_eq!(
            d,
            RidingData {
                power_w: 190,
                cadence_rpm: 80,
                speed_x100: 829,
                heart_rate_bpm: 0
            }
        );
        // Another type, or a payload that is no protobuf.
        assert_eq!(RidingData::parse(&frame("04 08 01")), None);
        assert_eq!(RidingData::parse(&frame("03 08")), None);
    }

    #[test]
    fn the_weights_as_zwift_sends_them() {
        // Bike 6.41 kg and rider 76.2 kg, the ratio left at 0, as in
        // Makinolo's capture of Zwift.
        assert_eq!(
            hex(&physical(0.0, 6.41, 76.2)),
            "04 2a 08 10 00 20 81 05 28 c4 3b"
        );
        // Gear 12: 2.40 is 24000.
        assert_eq!(
            hex(&physical(gear_ratio(FIRST_GEAR), 8.0, 75.0)),
            "04 2a 0a 10 c0 bb 01 20 a0 06 28 cc 3a"
        );
    }

    #[test]
    fn a_road_up_flat_and_down() {
        // Flat, with Zwift's drag (5100) and rolling resistance (400).
        assert_eq!(hex(&simulation(0.0)), "04 22 08 10 00 18 ec 27 20 90 03");
        // 5.5 %: 550, zigzagged to 1100.
        assert_eq!(hex(&simulation(5.5)), "04 22 09 10 cc 08 18 ec 27 20 90 03");
        // Downhill: -2 % is -200, zigzagged to 399.
        assert_eq!(
            hex(&simulation(-2.0)),
            "04 22 09 10 8f 03 18 ec 27 20 90 03"
        );
    }

    #[test]
    fn gears_go_from_easy_to_hard() {
        assert!(GEAR_RATIOS.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(gear_ratio(1), 0.75);
        assert_eq!(gear_ratio(FIRST_GEAR), 2.40);
        assert_eq!(gear_ratio(24), 5.49);
        assert_eq!(gear_ratio(0), 0.75);
        assert_eq!(gear_ratio(99), 5.49);
    }

    #[test]
    fn what_a_kickr_core_says() {
        // Firmware 1.5.36, captured on 2026-11-12: its answer to RideOn…
        assert!(is_ride_on_answer(&frame("52 69 64 65 4f 6e 02 02")));
        // …and its riding data standing still, field 3 at 342.
        let still =
            RidingData::parse(&frame("03 08 00 10 00 18 d6 02 20 00 28 00 30 b5 ed 01")).unwrap();
        assert_eq!(
            still,
            RidingData {
                power_w: 0,
                cadence_rpm: 0,
                speed_x100: 342,
                heart_rate_bpm: 0
            }
        );
        // What it took for gear 13 and for gear 21 (the hardest that day), as
        // written then.
        assert_eq!(
            hex(&physical(gear_ratio(13), 8.0, 75.0)),
            "04 2a 0a 10 f4 cb 01 20 a0 06 28 cc 3a"
        );
        assert_eq!(
            hex(&physical(gear_ratio(21), 8.0, 75.0)),
            "04 2a 0a 10 d8 e2 02 20 a0 06 28 cc 3a"
        );
    }

    #[test]
    fn a_power_to_hold() {
        // Field 3, a varint: 150 is 96 01, 250 is fa 01.
        assert_eq!(hex(&power_target(150)), "04 18 96 01");
        assert_eq!(hex(&power_target(250)), "04 18 fa 01");
        assert_eq!(hex(&power_target(100)), "04 18 64");
    }

    #[test]
    fn questions_and_answers() {
        assert_eq!(hex(&ask_gear_ratio()), "00 08 88 04");
        assert!(is_ride_on_answer(b"RideOn"));
        assert!(is_ride_on_answer(b"RideOn\x01\x03"));
        assert!(!is_ride_on_answer(b"Ride"));
    }
}
