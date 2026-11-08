//! Bluetooth GATT identifiers shared by several profiles.

use uuid::Uuid;

/// Expands a 16-bit Bluetooth SIG UUID onto the Bluetooth base UUID
/// `0000xxxx-0000-1000-8000-00805f9b34fb`.
pub const fn sig(short: u16) -> Uuid {
    Uuid::from_u128(0x0000_0000_0000_1000_8000_0080_5f9b_34fb | ((short as u128) << 96))
}

/// Returns the 16-bit form of a SIG UUID, or `None` for a vendor UUID.
pub fn short(uuid: &Uuid) -> Option<u16> {
    let value = uuid.as_u128();
    let base = sig(0).as_u128();
    (value & !(0xffff_u128 << 96) == base).then_some((value >> 96) as u16)
}

/// Device Information service and the characteristics worth reading once.
pub const DEVICE_INFORMATION_SERVICE: Uuid = sig(0x180a);
pub const MODEL_NUMBER: Uuid = sig(0x2a24);
pub const SERIAL_NUMBER: Uuid = sig(0x2a25);
pub const FIRMWARE_REVISION: Uuid = sig(0x2a26);
pub const HARDWARE_REVISION: Uuid = sig(0x2a27);
pub const SOFTWARE_REVISION: Uuid = sig(0x2a28);
pub const MANUFACTURER_NAME: Uuid = sig(0x2a29);

/// Battery service.
pub const BATTERY_SERVICE: Uuid = sig(0x180f);
pub const BATTERY_LEVEL: Uuid = sig(0x2a19);

/// Service Changed, handled by the Bluetooth stack itself (Windows refuses
/// applications that subscribe to it).
pub const SERVICE_CHANGED: Uuid = sig(0x2a05);

/// Characteristics that are safe and useful to read when dumping a device.
pub const DESCRIBE_READS: [Uuid; 7] = [
    MANUFACTURER_NAME,
    MODEL_NUMBER,
    SERIAL_NUMBER,
    HARDWARE_REVISION,
    FIRMWARE_REVISION,
    SOFTWARE_REVISION,
    BATTERY_LEVEL,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sig_expands_on_base_uuid() {
        assert_eq!(
            sig(0x1826).to_string(),
            "00001826-0000-1000-8000-00805f9b34fb"
        );
    }

    #[test]
    fn short_round_trips() {
        assert_eq!(short(&sig(0x2ad2)), Some(0x2ad2));
        assert_eq!(short(&crate::zwift::ASYNC_CHARACTERISTIC), None);
    }
}
