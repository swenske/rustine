//! Wire formats spoken by the devices Rustine talks to, and the format
//! rides are exchanged in.
//!
//! This crate does no I/O: it names services and characteristics, recognises
//! devices from what they advertise, and decodes the bytes they send. The
//! Bluetooth plumbing lives in `rustine-hub`. [`fit`] writes a ride as a
//! FIT activity file.

pub mod fec;
pub mod fit;
pub mod ftms;
pub mod gatt;
pub mod pb;
pub mod sensors;
pub mod zwift;

use std::collections::HashMap;

use uuid::Uuid;

/// Space-separated lowercase hex, e.g. `52 69 64`.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Little-endian cursor over a characteristic value. Every read returns
/// `None` once the value is exhausted.
pub(crate) struct Reader<'a> {
    buf: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(crate) fn new(buf: &'a [u8]) -> Self {
        Self { buf }
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.buf.split_first_chunk::<N>()?;
        self.buf = rest;
        Some(*head)
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|[b]| b)
    }

    pub(crate) fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }

    pub(crate) fn i16(&mut self) -> Option<i16> {
        self.take().map(i16::from_le_bytes)
    }

    pub(crate) fn u24(&mut self) -> Option<u32> {
        self.take::<3>()
            .map(|[a, b, c]| u32::from_le_bytes([a, b, c, 0]))
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
}

/// What kind of device an advertisement belongs to, as far as Rustine cares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    /// A Zwift controller (Ride, Play, Click), recognised by Zwift's
    /// manufacturer data.
    ZwiftController(zwift::ControllerType),
    /// A smart trainer exposing the Fitness Machine Service.
    FtmsTrainer,
    /// A smart trainer speaking FE-C over Bluetooth (Tacx's service)
    /// without FTMS: Van Rysel's first D500, older Tacx.
    FecTrainer,
    /// A power meter (or a trainer seen only through its power service).
    CyclingPower,
    /// A heart rate monitor.
    HeartRate,
}

impl DeviceKind {
    /// Recognises a device from its advertisement. Zwift manufacturer data
    /// wins over services, then FTMS over FE-C, and both over plain
    /// cycling power, so a trainer that also advertises a power service is
    /// reported as a trainer.
    pub fn classify(manufacturer_data: &HashMap<u16, Vec<u8>>, services: &[Uuid]) -> Option<Self> {
        if let Some(data) = manufacturer_data.get(&zwift::MANUFACTURER_ID) {
            return zwift::ControllerType::from_manufacturer_data(data).map(Self::ZwiftController);
        }
        if services.contains(&ftms::SERVICE) {
            Some(Self::FtmsTrainer)
        } else if services.contains(&fec::SERVICE) {
            Some(Self::FecTrainer)
        } else if services.contains(&sensors::CYCLING_POWER_SERVICE) {
            Some(Self::CyclingPower)
        } else if services.contains(&sensors::HEART_RATE_SERVICE) {
            Some(Self::HeartRate)
        } else {
            None
        }
    }

    /// What a rider rides on: a trainer, or a power meter standing for
    /// one. Only one is connected at a time.
    pub fn is_trainer(&self) -> bool {
        matches!(
            self,
            Self::FtmsTrainer | Self::FecTrainer | Self::CyclingPower
        )
    }

    pub fn label(&self) -> String {
        match self {
            Self::ZwiftController(t) => t.label().to_string(),
            Self::FtmsTrainer => "FTMS trainer".to_string(),
            Self::FecTrainer => "FE-C trainer".to_string(),
            Self::CyclingPower => "cycling power".to_string(),
            Self::HeartRate => "heart rate".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zwift_manufacturer_data_wins() {
        let mfr = HashMap::from([(zwift::MANUFACTURER_ID, vec![0x07, 0x57, 0xee])]);
        let kind = DeviceKind::classify(&mfr, &[ftms::SERVICE]);
        assert_eq!(
            kind,
            Some(DeviceKind::ZwiftController(
                zwift::ControllerType::RideRight
            ))
        );
    }

    #[test]
    fn ftms_wins_over_power() {
        let services = [sensors::CYCLING_POWER_SERVICE, ftms::SERVICE];
        assert_eq!(
            DeviceKind::classify(&HashMap::new(), &services),
            Some(DeviceKind::FtmsTrainer)
        );
    }

    #[test]
    fn fe_c_wins_over_power_but_not_over_ftms() {
        // Van Rysel's first D500: its power service and Tacx's FE-C.
        let d500 = [sensors::CYCLING_POWER_SERVICE, fec::SERVICE];
        assert_eq!(
            DeviceKind::classify(&HashMap::new(), &d500),
            Some(DeviceKind::FecTrainer)
        );
        // A trainer with both is driven with FTMS, as before.
        let both = [fec::SERVICE, ftms::SERVICE];
        assert_eq!(
            DeviceKind::classify(&HashMap::new(), &both),
            Some(DeviceKind::FtmsTrainer)
        );
    }

    /// Whether it is what a rider rides on: the trainer (or a power
    /// meter standing for it).
    #[test]
    fn what_is_ridden_on() {
        for kind in [
            DeviceKind::FtmsTrainer,
            DeviceKind::FecTrainer,
            DeviceKind::CyclingPower,
        ] {
            assert!(kind.is_trainer(), "{kind:?}");
        }
        assert!(!DeviceKind::HeartRate.is_trainer());
    }

    #[test]
    fn unknown_device() {
        assert_eq!(DeviceKind::classify(&HashMap::new(), &[]), None);
    }
}
