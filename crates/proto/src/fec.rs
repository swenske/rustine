//! FE-C over Bluetooth: the pages of ANT+'s Fitness Equipment profile,
//! each in an ANT message, through a service of Tacx's that its smart
//! trainers have and others took up (Van Rysel's first D500, whose
//! Bluetooth has no FTMS). Only what a trainer says of the ride (speed,
//! cadence, power), what it says it can do, and what drives it (a road,
//! a power to hold, the weights) — written from the profile's public
//! descriptions (openant, GoldenCheetah's, the community's notes).
//!
//! An ANT message: a sync byte, the length of what it carries (9: a
//! channel and a page of eight bytes), its kind (broadcast from the
//! trainer, acknowledged to it), the channel, the page, and the exclusive
//! or of all the bytes before it.

use uuid::Uuid;

/// The service, and its two characteristics: what the trainer says
/// (notified) and what it is told (written).
pub const SERVICE: Uuid = Uuid::from_u128(0x6e40fec1_b5a3_f393_e0a9_e50e24dcca9e);
pub const FROM_TRAINER: Uuid = Uuid::from_u128(0x6e40fec2_b5a3_f393_e0a9_e50e24dcca9e);
pub const TO_TRAINER: Uuid = Uuid::from_u128(0x6e40fec3_b5a3_f393_e0a9_e50e24dcca9e);

const SYNC: u8 = 0xa4;
/// What it carries: a channel and a page.
const LENGTH: u8 = 9;
const BROADCAST: u8 = 0x4e;
const ACKNOWLEDGED: u8 = 0x4f;
/// The channel Tacx's trainers say their pages on.
const CHANNEL: u8 = 0x05;

/// The pages Rustine reads and writes.
pub mod page {
    /// General FE data: elapsed time, distance, speed.
    pub const GENERAL: u8 = 0x10;
    /// A trainer's own data: cadence and power.
    pub const TRAINER: u8 = 0x19;
    /// A power to hold.
    pub const TARGET_POWER: u8 = 0x31;
    /// A road: its grade and how the tyre rolls on it.
    pub const TRACK_RESISTANCE: u8 = 0x33;
    /// What the trainer can do.
    pub const CAPABILITIES: u8 = 0x36;
    /// The rider's and the bike's weights.
    pub const USER_CONFIGURATION: u8 = 0x37;
    /// A page asked for.
    pub const REQUEST: u8 = 0x46;
}

/// The exclusive or of `bytes`.
fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |sum, b| sum ^ b)
}

/// A page to send to the trainer, in its acknowledged message.
fn acknowledged(page: [u8; 8]) -> Vec<u8> {
    let mut v = vec![SYNC, LENGTH, ACKNOWLEDGED, CHANNEL];
    v.extend_from_slice(&page);
    v.push(checksum(&v));
    v
}

/// The page an ANT message carries, if it is one whole (its checksum
/// right), broadcast or acknowledged, on whatever channel.
fn page_in(bytes: &[u8]) -> Option<[u8; 8]> {
    let [SYNC, LENGTH, kind, _channel, rest @ ..] = bytes else {
        return None;
    };
    if !matches!(*kind, BROADCAST | ACKNOWLEDGED) || rest.len() < 9 {
        return None;
    }
    let whole = &bytes[..4 + 8];
    if checksum(whole) != rest[8] {
        return None;
    }
    rest[..8].try_into().ok()
}

/// What the trainer can do (its capabilities, page 54).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    /// The most it brakes, newtons, where it says.
    pub max_resistance_n: Option<u16>,
    /// A resistance asked as a share of its most.
    pub basic: bool,
    /// A power held, whatever the cadence (ERG).
    pub power_target: bool,
    /// A road simulated.
    pub simulation: bool,
}

/// What a trainer says, in a page Rustine reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    /// Its speed, where it says.
    General {
        speed_kmh: Option<f32>,
    },
    /// Its cadence and power, where it says.
    Trainer {
        cadence_rpm: Option<u8>,
        power_w: Option<u16>,
    },
    Capabilities(Capabilities),
    /// A page Rustine does not read: its number.
    Other(u8),
}

impl Page {
    /// Decodes what the trainer notified: a whole ANT message.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let p = page_in(bytes)?;
        let u16_at = |at: usize| u16::from_le_bytes([p[at], p[at + 1]]);
        Some(match p[0] {
            page::GENERAL => {
                let speed = u16_at(4);
                Self::General {
                    // Thousandths of a metre a second.
                    speed_kmh: (speed != 0xffff).then(|| f32::from(speed) * 3.6 / 1000.0),
                }
            }
            page::TRAINER => {
                // Twelve bits: the fifth byte, and the low half of the
                // sixth (its high half is the trainer's state).
                let power = u16::from(p[5]) | (u16::from(p[6] & 0x0f) << 8);
                Self::Trainer {
                    cadence_rpm: (p[2] != 0xff).then_some(p[2]),
                    power_w: (power != 0xfff).then_some(power),
                }
            }
            page::CAPABILITIES => {
                let max = u16_at(5);
                Self::Capabilities(Capabilities {
                    max_resistance_n: (max != 0xffff).then_some(max),
                    basic: p[7] & 0x01 != 0,
                    power_target: p[7] & 0x02 != 0,
                    simulation: p[7] & 0x04 != 0,
                })
            }
            other => Self::Other(other),
        })
    }
}

/// A road: its grade, percent (hundredths, from -200 %), and how the tyre
/// rolls on it (Crr, in units of 0.00005).
pub fn track_resistance(grade_pct: f32, crr: f32) -> Vec<u8> {
    let grade = ((grade_pct.clamp(-200.0, 200.0) + 200.0) * 100.0).round() as u16;
    let crr = (crr / 0.000_05).round().clamp(0.0, 254.0) as u8;
    let [low, high] = grade.to_le_bytes();
    acknowledged([
        page::TRACK_RESISTANCE,
        0xff,
        0xff,
        0xff,
        0xff,
        low,
        high,
        crr,
    ])
}

/// A power to hold, watts (in quarters of a watt).
pub fn target_power(watts: u16) -> Vec<u8> {
    let quarters = u32::from(watts) * 4;
    let [low, high] = (quarters.min(u32::from(u16::MAX)) as u16).to_le_bytes();
    acknowledged([page::TARGET_POWER, 0xff, 0xff, 0xff, 0xff, 0xff, low, high])
}

/// The rider's weight (hundredths of a kilogram) and the bike's (twelve
/// bits of twentieths); the wheel and the gear ratio left unsaid.
pub fn user_configuration(rider_kg: f32, bike_kg: f32) -> Vec<u8> {
    let rider = (rider_kg.clamp(0.0, 655.0) * 100.0).round() as u16;
    let bike = (bike_kg.clamp(0.0, 50.0) * 20.0).round() as u16;
    let [r_low, r_high] = rider.to_le_bytes();
    acknowledged([
        page::USER_CONFIGURATION,
        r_low,
        r_high,
        0xff,
        // The wheel's offset unsaid (0xf), the bike's low four bits.
        0x0f | (((bike & 0x0f) as u8) << 4),
        (bike >> 4) as u8,
        // The wheel's diameter and the gear ratio: unsaid.
        0xff,
        0x00,
    ])
}

/// Asks the trainer to say what it can do (its capabilities, twice).
pub fn ask_capabilities() -> Vec<u8> {
    acknowledged([
        page::REQUEST,
        0xff,
        0xff,
        0xff,
        0xff,
        0x02,
        page::CAPABILITIES,
        0x01,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page as a trainer broadcasts it, its checksum right.
    fn broadcast(page: [u8; 8]) -> Vec<u8> {
        let mut v = vec![SYNC, LENGTH, BROADCAST, CHANNEL];
        v.extend_from_slice(&page);
        v.push(checksum(&v));
        v
    }

    #[test]
    fn what_a_trainer_says() {
        // 8.333 m/s: 30 km/h.
        let general = Page::parse(&broadcast([0x10, 0x19, 0x20, 0x40, 0x8d, 0x20, 0xff, 0x34]));
        let Some(Page::General { speed_kmh }) = general else {
            panic!("{general:?}")
        };
        assert!((speed_kmh.unwrap() - 30.0).abs() < 0.01);
        // 92 rpm and 0x123 = 291 W; the trainer's state in the high half.
        assert_eq!(
            Page::parse(&broadcast([0x19, 0x07, 92, 0x10, 0x20, 0x23, 0x31, 0x30])),
            Some(Page::Trainer {
                cadence_rpm: Some(92),
                power_w: Some(291)
            })
        );
        // Neither said.
        assert_eq!(
            Page::parse(&broadcast([0x19, 0x07, 0xff, 0, 0, 0xff, 0x0f, 0x30])),
            Some(Page::Trainer {
                cadence_rpm: None,
                power_w: None
            })
        );
        // Basic, ERG and a road, up to 2000 N.
        assert_eq!(
            Page::parse(&broadcast([0x36, 0xff, 0xff, 0xff, 0xff, 0xd0, 0x07, 0x07])),
            Some(Page::Capabilities(Capabilities {
                max_resistance_n: Some(2000),
                basic: true,
                power_target: true,
                simulation: true,
            }))
        );
        assert_eq!(
            Page::parse(&broadcast([0x50, 0xff, 0xff, 1, 2, 3, 4, 5])),
            Some(Page::Other(0x50))
        );
    }

    #[test]
    fn a_message_that_is_not_whole_is_let_go() {
        let mut good = broadcast([0x19, 0x07, 92, 0x10, 0x20, 0x23, 0x31, 0x30]);
        assert!(Page::parse(&good).is_some());
        // Its checksum wrong.
        let last = good.len() - 1;
        good[last] ^= 0x01;
        assert_eq!(Page::parse(&good), None);
        // Cut short, another kind of message, not a message at all.
        let good = broadcast([0x19, 0x07, 92, 0x10, 0x20, 0x23, 0x31, 0x30]);
        assert_eq!(Page::parse(&good[..10]), None);
        let mut event = good.clone();
        event[2] = 0x40;
        assert_eq!(Page::parse(&event), None);
        assert_eq!(Page::parse(&[]), None);
        assert_eq!(Page::parse(&[0x19, 0x07, 92]), None);
    }

    #[test]
    fn what_a_trainer_is_told() {
        // 5 % and Crr 0.004: (5 + 200) × 100 = 20500 = 0x5014, 80.
        let road = track_resistance(5.0, 0.004);
        assert_eq!(
            road,
            [
                0xa4, 0x09, 0x4f, 0x05, 0x33, 0xff, 0xff, 0xff, 0xff, 0x14, 0x50, 0x50, 0xc0
            ]
        );
        assert_eq!(checksum(&road[..12]), road[12]);
        // Downhill: -2.5 % is 19750.
        assert_eq!(track_resistance(-2.5, 0.004)[9..11], 19750u16.to_le_bytes());
        // 250 W: 1000 quarters.
        let power = target_power(250);
        assert_eq!(
            power[4..12],
            [0x31, 0xff, 0xff, 0xff, 0xff, 0xff, 0xe8, 0x03]
        );
        assert_eq!(checksum(&power[..12]), power[12]);
        // 75 kg and 8 kg: 7500 and 160 (0x0a0).
        let weights = user_configuration(75.0, 8.0);
        assert_eq!(
            weights[4..12],
            [0x37, 0x4c, 0x1d, 0xff, 0x0f, 0x0a, 0xff, 0x00]
        );
        // What it can do, asked for.
        assert_eq!(
            ask_capabilities()[4..12],
            [0x46, 0xff, 0xff, 0xff, 0xff, 0x02, 0x36, 0x01]
        );
        // What is told is read back as it was written.
        assert!(page_in(&road).is_some());
    }
}
