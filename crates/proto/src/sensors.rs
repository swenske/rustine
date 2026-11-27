//! Standard Bluetooth sensor profiles: cycling power, cycling speed and
//! cadence, and heart rate.

use uuid::Uuid;

use crate::Reader;
use crate::gatt::sig;

pub const CYCLING_POWER_SERVICE: Uuid = sig(0x1818);
pub const CYCLING_POWER_MEASUREMENT: Uuid = sig(0x2a63);
pub const CYCLING_SPEED_CADENCE_SERVICE: Uuid = sig(0x1816);
pub const CSC_MEASUREMENT: Uuid = sig(0x2a5b);
pub const HEART_RATE_SERVICE: Uuid = sig(0x180d);
pub const HEART_RATE_MEASUREMENT: Uuid = sig(0x2a37);

/// Instantaneous power (W) from a Cycling Power Measurement (0x2A63). It
/// always follows the 16-bit flags.
pub fn cycling_power_w(bytes: &[u8]) -> Option<i16> {
    let mut r = Reader::new(bytes);
    r.u16()?;
    r.i16()
}

/// Crank data of a Cycling Power Measurement: cumulative crank revolutions
/// and the time of the last crank event in 1/1024 s, both wrapping at
/// 16 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrankRevolutions {
    pub revolutions: u16,
    pub event_time: u16,
}

/// The parts of a Cycling Power Measurement Rustine uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CyclingPower {
    pub power_w: i16,
    pub crank: Option<CrankRevolutions>,
}

impl CyclingPower {
    /// Decodes up to the crank data; the optional fields come in flag
    /// order: pedal power balance (bit 0), accumulated torque (bit 2), wheel
    /// revolutions (bit 4), crank revolutions (bit 5).
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader::new(bytes);
        let flags = r.u16()?;
        let power_w = r.i16()?;
        if flags & 0x01 != 0 {
            r.u8()?;
        }
        if flags & 0x04 != 0 {
            r.u16()?;
        }
        if flags & 0x10 != 0 {
            // u32 cumulative wheel revolutions, u16 last wheel event time.
            r.u16()?;
            r.u16()?;
            r.u16()?;
        }
        let crank = if flags & 0x20 != 0 {
            Some(CrankRevolutions {
                revolutions: r.u16()?,
                event_time: r.u16()?,
            })
        } else {
            None
        };
        Some(Self { power_w, crank })
    }
}

/// The crank data of a Cycling Speed and Cadence Measurement (0x2A5B),
/// where it has some: after the flags, the wheel's data when bit 0 says
/// (u32 revolutions, u16 event time), then the crank's when bit 1 says. A
/// trainer whose power service carries no crank data may say its cadence
/// there (Van Rysel's first D500).
pub fn csc_crank(bytes: &[u8]) -> Option<CrankRevolutions> {
    let mut r = Reader::new(bytes);
    let flags = r.u8()?;
    if flags & 0x01 != 0 {
        r.u32()?;
        r.u16()?;
    }
    (flags & 0x02 != 0).then_some(())?;
    Some(CrankRevolutions {
        revolutions: r.u16()?,
        event_time: r.u16()?,
    })
}

/// Cadence from successive crank readings. It reacts to the first pedal
/// strokes, where some trainers' own cadence field lags for seconds.
#[derive(Debug, Default)]
pub struct CrankCadence {
    last: Option<CrankRevolutions>,
    last_event_s: f64,
    rpm: f32,
}

impl CrankCadence {
    /// Without a new crank event for this long, the rider has stopped.
    const STOP_S: f64 = 2.5;

    /// Feeds one reading; `now_s` is the caller's clock, used to notice
    /// that the crank stopped. Returns the cadence in rpm.
    pub fn update(&mut self, crank: CrankRevolutions, now_s: f64) -> f32 {
        match self.last {
            Some(prev) if prev.event_time != crank.event_time => {
                let revs = crank.revolutions.wrapping_sub(prev.revolutions);
                let ticks = crank.event_time.wrapping_sub(prev.event_time);
                if (1..20).contains(&revs) && ticks > 0 {
                    let rpm = 60.0 * f32::from(revs) * 1024.0 / f32::from(ticks);
                    if rpm < 250.0 {
                        self.rpm = rpm;
                    }
                }
                self.last = Some(crank);
                self.last_event_s = now_s;
            }
            Some(_) => {
                if now_s - self.last_event_s > Self::STOP_S {
                    self.rpm = 0.0;
                }
            }
            None => {
                self.last = Some(crank);
                self.last_event_s = now_s;
            }
        }
        self.rpm
    }
}

/// Heart rate (bpm) from a Heart Rate Measurement (0x2A37): flag bit 0
/// selects an 8- or 16-bit value.
pub fn heart_rate_bpm(bytes: &[u8]) -> Option<u16> {
    let mut r = Reader::new(bytes);
    let flags = r.u8()?;
    if flags & 1 == 0 {
        r.u8().map(u16::from)
    } else {
        r.u16()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power() {
        assert_eq!(cycling_power_w(&[0x00, 0x00, 0x2c, 0x01, 0xff]), Some(300));
        assert_eq!(cycling_power_w(&[0x00, 0x00, 0x2c]), None);
    }

    #[test]
    fn heart_rate() {
        assert_eq!(heart_rate_bpm(&[0x00, 0x8c]), Some(140));
        assert_eq!(heart_rate_bpm(&[0x01, 0x2c, 0x01]), Some(300));
        assert_eq!(heart_rate_bpm(&[0x01, 0x2c]), None);
    }

    fn frame(hex: &str) -> Vec<u8> {
        hex.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    /// A KICKR CORE (firmware 1.5.36) during steady pedalling, about one
    /// frame a second: flags 0x34 = accumulated torque, wheel and crank data.
    const KICKR_FRAMES: [&str; 6] = [
        "34 00 70 03 ce d8 b6 03 00 00 10 52 38 a8 60 b6",
        "34 00 a7 02 4d e9 bb 03 00 00 2d 5a 3a a8 88 bb",
        "34 00 04 01 87 f0 c0 03 00 00 9b 62 3b a8 0e be",
        "34 00 0f 01 f9 f4 c4 03 00 00 6d 69 3d a8 0e c3",
        "34 00 d2 00 b9 f9 c9 03 00 00 23 72 3f a8 0e c8",
        "34 00 ea 00 32 ff ce 03 00 00 ef 7a 40 a8 9b ca",
    ];

    #[test]
    fn kickr_power_and_crank() {
        let m = CyclingPower::parse(&frame(KICKR_FRAMES[0])).unwrap();
        assert_eq!(m.power_w, 880);
        assert_eq!(
            m.crank,
            Some(CrankRevolutions {
                revolutions: 0xa838,
                event_time: 0xb660
            })
        );
        let no_crank = CyclingPower::parse(&[0x00, 0x00, 0x2c, 0x01]).unwrap();
        assert_eq!(no_crank.crank, None);
        assert_eq!(CyclingPower::parse(&frame("34 00 70 03 ce d8")), None);
    }

    #[test]
    fn cadence_from_cranks() {
        let mut cadence = CrankCadence::default();
        let rpms: Vec<f32> = KICKR_FRAMES
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let crank = CyclingPower::parse(&frame(f)).unwrap().crank.unwrap();
                cadence.update(crank, i as f64)
            })
            .collect();
        assert_eq!(rpms[0], 0.0);
        for rpm in &rpms[1..] {
            assert!((92.0..97.0).contains(rpm), "{rpms:?}");
        }
        // The same crank event again and again: the rider stopped.
        let last = CyclingPower::parse(&frame(KICKR_FRAMES[5]))
            .unwrap()
            .crank
            .unwrap();
        assert!(cadence.update(last, 6.0) > 90.0);
        assert_eq!(cadence.update(last, 9.0), 0.0);
    }

    #[test]
    fn crank_data_of_a_speed_and_cadence_sensor() {
        // Crank data only: 0x1234 revolutions, the last at 0x5678.
        assert_eq!(
            csc_crank(&[0x02, 0x34, 0x12, 0x78, 0x56]),
            Some(CrankRevolutions {
                revolutions: 0x1234,
                event_time: 0x5678
            })
        );
        // The wheel's first, then the crank's.
        assert_eq!(
            csc_crank(&frame("03 10 00 00 00 00 04 07 00 00 08")),
            Some(CrankRevolutions {
                revolutions: 7,
                event_time: 0x0800
            })
        );
        // The wheel's only, or cut short: no crank.
        assert_eq!(csc_crank(&frame("01 10 00 00 00 00 04")), None);
        assert_eq!(csc_crank(&[0x02, 0x34, 0x12, 0x78]), None);
        assert_eq!(csc_crank(&[]), None);
    }

    #[test]
    fn cadence_survives_wrapping() {
        let mut cadence = CrankCadence::default();
        cadence.update(
            CrankRevolutions {
                revolutions: 0xffff,
                event_time: 0xfe00,
            },
            0.0,
        );
        let rpm = cadence.update(
            CrankRevolutions {
                revolutions: 0x0000,
                event_time: 0x0000,
            },
            1.0,
        );
        // One revolution in 0x200 = 512 ticks of 1/1024 s, across the wrap.
        assert!((rpm - 120.0).abs() < 0.01);
    }
}
