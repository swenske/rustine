//! Standard Bluetooth sensor profiles: cycling power and heart rate.

use uuid::Uuid;

use crate::Reader;
use crate::gatt::sig;

pub const CYCLING_POWER_SERVICE: Uuid = sig(0x1818);
pub const CYCLING_POWER_MEASUREMENT: Uuid = sig(0x2a63);
pub const HEART_RATE_SERVICE: Uuid = sig(0x180d);
pub const HEART_RATE_MEASUREMENT: Uuid = sig(0x2a37);

/// Instantaneous power (W) from a Cycling Power Measurement (0x2A63). It
/// always follows the 16-bit flags; the optional fields after it are not
/// decoded.
pub fn cycling_power_w(bytes: &[u8]) -> Option<i16> {
    let mut r = Reader::new(bytes);
    r.u16()?;
    r.i16()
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
}
