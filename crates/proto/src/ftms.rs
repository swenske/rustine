//! Fitness Machine Service (FTMS), the Bluetooth SIG standard most smart
//! trainers speak. Only the indoor bike parts are covered.

use uuid::Uuid;

use crate::Reader;
use crate::gatt::sig;

pub const SERVICE: Uuid = sig(0x1826);
pub const FEATURE: Uuid = sig(0x2acc);
pub const INDOOR_BIKE_DATA: Uuid = sig(0x2ad2);
pub const TRAINING_STATUS: Uuid = sig(0x2ad3);
pub const SUPPORTED_RESISTANCE_LEVEL_RANGE: Uuid = sig(0x2ad6);
pub const SUPPORTED_POWER_RANGE: Uuid = sig(0x2ad8);
pub const CONTROL_POINT: Uuid = sig(0x2ad9);
pub const MACHINE_STATUS: Uuid = sig(0x2ada);

/// One Indoor Bike Data notification. Absent fields are `None`; trainers
/// often spread their fields over several notifications.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IndoorBikeData {
    pub speed_kmh: Option<f32>,
    pub average_speed_kmh: Option<f32>,
    pub cadence_rpm: Option<f32>,
    pub average_cadence_rpm: Option<f32>,
    pub total_distance_m: Option<u32>,
    pub resistance_level: Option<i16>,
    pub power_w: Option<i16>,
    pub average_power_w: Option<i16>,
    pub total_energy_kcal: Option<u16>,
    pub energy_per_hour_kcal: Option<u16>,
    pub energy_per_minute_kcal: Option<u8>,
    pub heart_rate_bpm: Option<u8>,
    pub metabolic_equivalent: Option<f32>,
    pub elapsed_time_s: Option<u16>,
    pub remaining_time_s: Option<u16>,
}

impl IndoorBikeData {
    /// Decodes an Indoor Bike Data (0x2AD2) value. Fields follow the flags
    /// in bit order; bit 0 ("more data") is inverted: when it is clear, the
    /// instantaneous speed is present.
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        let flags = r.u16()?;
        let has = |bit: u16| flags & (1 << bit) != 0;
        let mut d = Self::default();
        if !has(0) {
            d.speed_kmh = Some(f32::from(r.u16()?) / 100.0);
        }
        if has(1) {
            d.average_speed_kmh = Some(f32::from(r.u16()?) / 100.0);
        }
        if has(2) {
            d.cadence_rpm = Some(f32::from(r.u16()?) / 2.0);
        }
        if has(3) {
            d.average_cadence_rpm = Some(f32::from(r.u16()?) / 2.0);
        }
        if has(4) {
            d.total_distance_m = Some(r.u24()?);
        }
        if has(5) {
            d.resistance_level = Some(r.i16()?);
        }
        if has(6) {
            d.power_w = Some(r.i16()?);
        }
        if has(7) {
            d.average_power_w = Some(r.i16()?);
        }
        if has(8) {
            d.total_energy_kcal = Some(r.u16()?);
            d.energy_per_hour_kcal = Some(r.u16()?);
            d.energy_per_minute_kcal = Some(r.u8()?);
        }
        if has(9) {
            d.heart_rate_bpm = Some(r.u8()?);
        }
        if has(10) {
            d.metabolic_equivalent = Some(f32::from(r.u8()?) / 10.0);
        }
        if has(11) {
            d.elapsed_time_s = Some(r.u16()?);
        }
        if has(12) {
            d.remaining_time_s = Some(r.u16()?);
        }
        Some(d)
    }
}

/// What a trainer says it can do (Fitness Machine Feature, 0x2ACC, read):
/// what it measures, then the targets it takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Features {
    pub machine: u32,
    pub targets: u32,
}

impl Features {
    /// It measures the power (of the machine's features).
    pub const POWER_MEASUREMENT: u32 = 1 << 14;
    /// It takes a resistance level: Set Target Resistance Level.
    pub const RESISTANCE_TARGET: u32 = 1 << 2;
    /// It holds a power asked for (ERG): Set Target Power.
    pub const POWER_TARGET: u32 = 1 << 3;
    /// It simulates a road: Set Indoor Bike Simulation Parameters.
    pub const SIMULATION: u32 = 1 << 13;

    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        Some(Self {
            machine: r.u32()?,
            targets: r.u32()?,
        })
    }

    pub fn power_target(&self) -> bool {
        self.targets & Self::POWER_TARGET != 0
    }

    pub fn simulation(&self) -> bool {
        self.targets & Self::SIMULATION != 0
    }

    pub fn resistance_target(&self) -> bool {
        self.targets & Self::RESISTANCE_TARGET != 0
    }

    pub fn measures_power(&self) -> bool {
        self.machine & Self::POWER_MEASUREMENT != 0
    }
}

/// The resistance levels a machine takes (Supported Resistance Level
/// Range, 0x2AD6, read), in tenths of a level as the standard counts
/// them, and by how much one moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResistanceRange {
    pub min: i16,
    pub max: i16,
    pub step: u16,
}

impl ResistanceRange {
    /// What a machine that does not say is taken to take: levels 1 to 15,
    /// as Decathlon's exercise bikes have (the Domyos EB140 B).
    pub const UNSAID: Self = Self {
        min: 10,
        max: 150,
        step: 10,
    };

    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        let range = Self {
            min: r.i16()?,
            max: r.i16()?,
            step: r.u16()?,
        };
        (range.min < range.max).then_some(range)
    }

    /// The level `share` of the way from the easiest to the hardest (0 to
    /// 1), on a step of the range.
    pub fn level(&self, share: f32) -> i16 {
        let (min, max) = (i32::from(self.min), i32::from(self.max));
        let step = i32::from(self.step.max(1));
        let wanted = min as f32 + share.clamp(0.0, 1.0) * (max - min) as f32;
        let steps = ((wanted - min as f32) / step as f32).round() as i32;
        (min + steps * step).clamp(min, max) as i16
    }

    /// How far a level is from the easiest to the hardest, 0 to 1.
    pub fn share(&self, level: i16) -> f32 {
        let span = f32::from(self.max) - f32::from(self.min);
        ((f32::from(level) - f32::from(self.min)) / span).clamp(0.0, 1.0)
    }
}

/// The powers a trainer can be asked to hold (Supported Power Range,
/// 0x2AD8, read), watts, and by how much a target moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerRange {
    pub min_w: i16,
    pub max_w: i16,
    pub step_w: u16,
}

impl PowerRange {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        let range = Self {
            min_w: r.i16()?,
            max_w: r.i16()?,
            step_w: r.u16()?,
        };
        (range.min_w <= range.max_w).then_some(range)
    }

    /// `watts` within the range.
    pub fn clamp(&self, watts: i32) -> i32 {
        watts.clamp(i32::from(self.min_w), i32::from(self.max_w))
    }
}

/// Fitness Machine Control Point requests, and the trainer's answers to
/// them (indicated on the same characteristic). Only written to a
/// trainer whose player asked for its resistance to follow the road.
pub mod control {
    pub const REQUEST_CONTROL: u8 = 0x00;
    pub const RESET: u8 = 0x01;
    pub const SET_TARGET_RESISTANCE_LEVEL: u8 = 0x04;
    pub const SET_TARGET_POWER: u8 = 0x05;
    pub const START_OR_RESUME: u8 = 0x07;
    pub const STOP_OR_PAUSE: u8 = 0x08;
    pub const SET_INDOOR_BIKE_SIMULATION: u8 = 0x11;
    pub const RESPONSE_CODE: u8 = 0x80;

    pub fn request_control() -> Vec<u8> {
        vec![REQUEST_CONTROL]
    }

    pub fn start() -> Vec<u8> {
        vec![START_OR_RESUME]
    }

    /// Hands the trainer back: it drops what it was told and the control.
    pub fn reset() -> Vec<u8> {
        vec![RESET]
    }

    /// The result of a request that went well.
    pub const SUCCESS: u8 = 0x01;
    /// The machine does not know the request.
    pub const NOT_SUPPORTED: u8 = 0x02;
    /// It knows it, but not what it was given.
    pub const INVALID_PARAMETER: u8 = 0x03;
    /// It is not ours to drive (any more): control is to be asked again.
    pub const CONTROL_NOT_PERMITTED: u8 = 0x05;

    /// The trainer's answer to a request.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Response {
        /// The request answered: its op code.
        pub request: u8,
        /// [`SUCCESS`], or why not: 0x02 not supported, 0x03 invalid
        /// parameter, 0x04 failed, 0x05 control not permitted.
        pub result: u8,
    }

    impl Response {
        pub fn parse(bytes: &[u8]) -> Option<Self> {
            match bytes {
                [RESPONSE_CODE, request, result, ..] => Some(Self {
                    request: *request,
                    result: *result,
                }),
                _ => None,
            }
        }

        pub fn succeeded(&self) -> bool {
            self.result == SUCCESS
        }
    }

    /// A resistance level, in tenths of a level (a [`super::ResistanceRange`]'s):
    /// on two bytes as the standard says now (`short`: one, as its first
    /// version said, which some machines still want).
    pub fn target_resistance(tenths: i16, short: bool) -> Vec<u8> {
        let mut v = vec![SET_TARGET_RESISTANCE_LEVEL];
        if short {
            v.push(tenths.clamp(0, 255) as u8);
        } else {
            v.extend_from_slice(&tenths.to_le_bytes());
        }
        v
    }

    /// ERG mode: hold `watts` whatever the cadence.
    pub fn target_power(watts: i16) -> Vec<u8> {
        let mut v = vec![SET_TARGET_POWER];
        v.extend_from_slice(&watts.to_le_bytes());
        v
    }

    /// Simulation mode: the trainer derives resistance from these. Wind in
    /// m/s (resolution 0.001), grade in % (0.01), rolling resistance
    /// coefficient (0.0001), wind resistance coefficient in kg/m (0.01).
    /// Out-of-range values saturate.
    pub fn simulation(wind_mps: f32, grade_pct: f32, crr: f32, cw_kg_per_m: f32) -> Vec<u8> {
        let wind = (wind_mps * 1000.0).round() as i16;
        let grade = (grade_pct * 100.0).round() as i16;
        let crr = (crr * 10_000.0).round() as u8;
        let cw = (cw_kg_per_m * 100.0).round() as u8;
        let mut v = vec![SET_INDOOR_BIKE_SIMULATION];
        v.extend_from_slice(&wind.to_le_bytes());
        v.extend_from_slice(&grade.to_le_bytes());
        v.push(crr);
        v.push(cw);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_cadence_power() {
        // flags 0x0044: cadence + power, bit 0 clear so speed is present.
        let bytes = [0x44, 0x00, 0x28, 0x0a, 0xb4, 0x00, 0xc8, 0x00];
        let d = IndoorBikeData::parse(&bytes).unwrap();
        assert_eq!(d.speed_kmh, Some(26.0));
        assert_eq!(d.cadence_rpm, Some(90.0));
        assert_eq!(d.power_w, Some(200));
        assert_eq!(d.heart_rate_bpm, None);
    }

    #[test]
    fn more_data_hides_speed() {
        // flags 0x0201: more data (no speed) + heart rate.
        let d = IndoorBikeData::parse(&[0x01, 0x02, 0x8c]).unwrap();
        assert_eq!(d.speed_kmh, None);
        assert_eq!(d.heart_rate_bpm, Some(140));
    }

    #[test]
    fn distance_and_energy() {
        // flags 0x0111: more data, distance (u24), energy (u16 u16 u8).
        let bytes = [0x11, 0x01, 0x10, 0x27, 0x00, 0x0c, 0x00, 0x58, 0x02, 0x0a];
        let d = IndoorBikeData::parse(&bytes).unwrap();
        assert_eq!(d.total_distance_m, Some(10_000));
        assert_eq!(d.total_energy_kcal, Some(12));
        assert_eq!(d.energy_per_hour_kcal, Some(600));
        assert_eq!(d.energy_per_minute_kcal, Some(10));
    }

    #[test]
    fn truncated_is_rejected() {
        assert_eq!(IndoorBikeData::parse(&[0x40, 0x00, 0x28]), None);
        assert_eq!(IndoorBikeData::parse(&[0x40]), None);
    }

    #[test]
    fn control_point_answers() {
        let ok = control::Response::parse(&[0x80, 0x00, 0x01]).unwrap();
        assert_eq!(ok.request, control::REQUEST_CONTROL);
        assert!(ok.succeeded());
        let refused = control::Response::parse(&[0x80, 0x11, 0x05]).unwrap();
        assert_eq!(refused.request, control::SET_INDOOR_BIKE_SIMULATION);
        assert!(!refused.succeeded());
        assert_eq!(control::Response::parse(&[0x80, 0x00]), None);
        assert_eq!(control::Response::parse(&[0x00, 0x00, 0x01]), None);
        assert_eq!(control::reset(), vec![0x01]);
    }

    #[test]
    fn what_a_trainer_can_do() {
        // Cadence, distance, resistance, heart rate and power measured
        // (0x4486); the resistance, the power and the road taken as
        // targets (0x200c).
        let f = Features::parse(&[0x86, 0x44, 0x00, 0x00, 0x0c, 0x20, 0x00, 0x00]).unwrap();
        assert!(f.power_target() && f.simulation());
        let road_only = Features::parse(&[0, 0, 0, 0, 0x00, 0x20, 0, 0]).unwrap();
        assert!(!road_only.power_target() && road_only.simulation());
        assert_eq!(Features::parse(&[0x86, 0x44, 0x00, 0x00]), None);
        // From 0 to 2000 W, a watt at a time.
        let range = PowerRange::parse(&[0x00, 0x00, 0xd0, 0x07, 0x01, 0x00]).unwrap();
        assert_eq!(
            range,
            PowerRange {
                min_w: 0,
                max_w: 2000,
                step_w: 1
            }
        );
        assert_eq!(range.clamp(2500), 2000);
        assert_eq!(range.clamp(-5), 0);
        assert_eq!(
            PowerRange::parse(&[0xd0, 0x07, 0x00, 0x00, 0x01, 0x00]),
            None
        );
        assert_eq!(PowerRange::parse(&[0x00, 0x00]), None);
    }

    #[test]
    fn resistance_levels() {
        // Measures the power, takes levels and no road (0x4000, 0x0004).
        let f = Features::parse(&[0x00, 0x40, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00]).unwrap();
        assert!(f.measures_power() && f.resistance_target() && !f.simulation());
        // Levels 0 to 100, one at a time.
        let range = ResistanceRange::parse(&[0x00, 0x00, 0xe8, 0x03, 0x0a, 0x00]).unwrap();
        assert_eq!(
            range,
            ResistanceRange {
                min: 0,
                max: 1000,
                step: 10
            }
        );
        assert_eq!(range.level(0.0), 0);
        assert_eq!(range.level(0.5), 500);
        assert_eq!(range.level(0.333), 330);
        assert_eq!(range.level(2.0), 1000);
        assert_eq!(range.share(250), 0.25);
        // A range the wrong way round, or cut short.
        assert_eq!(
            ResistanceRange::parse(&[0x0a, 0x00, 0x0a, 0x00, 0x01, 0x00]),
            None
        );
        assert_eq!(ResistanceRange::parse(&[0x00, 0x00, 0xe8]), None);
        // Fifteen levels where none is said: from 1 to 15.
        let unsaid = ResistanceRange::UNSAID;
        assert_eq!((unsaid.level(0.0), unsaid.level(1.0)), (10, 150));
        assert_eq!(unsaid.level(0.5), 80);
        // A step of nothing is a step of a tenth.
        let fine = ResistanceRange {
            min: 0,
            max: 20,
            step: 0,
        };
        assert_eq!(fine.level(0.26), 5);
        // Level 8, on two bytes, then on one.
        assert_eq!(
            control::target_resistance(80, false),
            vec![0x04, 0x50, 0x00]
        );
        assert_eq!(control::target_resistance(80, true), vec![0x04, 0x50]);
        assert_eq!(control::target_resistance(1000, true), vec![0x04, 0xff]);
    }

    #[test]
    fn control_point_layouts() {
        assert_eq!(control::target_power(250), vec![0x05, 0xfa, 0x00]);
        // 0 wind, 5.5 % grade, Crr 0.004, Cw 0.51 kg/m
        assert_eq!(
            control::simulation(0.0, 5.5, 0.004, 0.51),
            vec![0x11, 0x00, 0x00, 0x26, 0x02, 0x28, 0x33]
        );
        assert_eq!(
            control::simulation(0.0, -2.0, 0.0, 0.0)[3..5],
            (-200i16).to_le_bytes()
        );
    }
}
