//! Zwift controllers (Ride, Play, Click) over Bluetooth LE.
//!
//! What is known so far, from public community work and our own captures:
//!
//! - Controllers advertise manufacturer data under Zwift's company ID
//!   ([`MANUFACTURER_ID`]); its first byte is the controller type.
//! - They expose a custom service ([`SERVICE`], or [`RIDE_SERVICE`] on the
//!   Ride) with three characteristics: [`ASYNC_CHARACTERISTIC`] (notifications:
//!   button events, battery, idle), [`SYNC_TX_CHARACTERISTIC`] (indications:
//!   replies) and [`SYNC_RX_CHARACTERISTIC`] (written by the app).
//! - The session starts when the app writes [`RIDE_ON`] to the sync RX
//!   characteristic. The controller answers with `RideOn`, two bytes, then a
//!   public key that current firmware does not require us to use.
//! - Every other message is one type byte ([`MessageType`]) followed by a
//!   protobuf payload (see [`crate::pb`] to inspect it).
//!
//! Zwift Ride firmware newer than 1.2.0 (and Click V2) only talks to an app
//! after a handshake that Zwift's servers renew about every 24 hours. Rustine
//! targets the controllers that do not need it.

use uuid::Uuid;

use crate::gatt::sig;

/// Zwift, Inc. Bluetooth company identifier.
pub const MANUFACTURER_ID: u16 = 0x094a;

/// Custom Zwift service (Play, Click).
pub const SERVICE: Uuid = Uuid::from_u128(0x0000_0001_19ca_4651_86e5_fa29_dcdd_09d1);
/// Custom Zwift service as exposed by the Zwift Ride.
pub const RIDE_SERVICE: Uuid = sig(0xfc82);
/// Notifications from the controller: button events, battery, idle.
pub const ASYNC_CHARACTERISTIC: Uuid = Uuid::from_u128(0x0000_0002_19ca_4651_86e5_fa29_dcdd_09d1);
/// Written by the app (write without response).
pub const SYNC_RX_CHARACTERISTIC: Uuid = Uuid::from_u128(0x0000_0003_19ca_4651_86e5_fa29_dcdd_09d1);
/// Indications from the controller: replies to what the app wrote.
pub const SYNC_TX_CHARACTERISTIC: Uuid = Uuid::from_u128(0x0000_0004_19ca_4651_86e5_fa29_dcdd_09d1);

/// Written to [`SYNC_RX_CHARACTERISTIC`] to open a session.
pub const RIDE_ON: &[u8] = b"RideOn";

/// Controller type: first byte of the Zwift manufacturer data. The Zwift app
/// shows it as the prefix of the device's "MAC address" (`07-…` for the
/// right-hand Ride controller).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerType {
    PlayRight,
    PlayLeft,
    RideRight,
    RideLeft,
    Click,
    ClickV2Right,
    ClickV2Left,
    /// A Zwift Play on firmware 2.x, which reports a single type for both
    /// sides.
    PlayFw2,
    Other(u8),
}

impl ControllerType {
    pub fn from_byte(byte: u8) -> Self {
        match byte {
            0x02 => Self::PlayRight,
            0x03 => Self::PlayLeft,
            0x07 => Self::RideRight,
            0x08 => Self::RideLeft,
            0x09 => Self::Click,
            0x0a => Self::ClickV2Right,
            0x0b => Self::ClickV2Left,
            0x0e => Self::PlayFw2,
            other => Self::Other(other),
        }
    }

    /// Reads the type from the manufacturer data (company ID already
    /// stripped, as Bluetooth stacks report it).
    pub fn from_manufacturer_data(data: &[u8]) -> Option<Self> {
        data.first().copied().map(Self::from_byte)
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::PlayRight => "Zwift Play (right)",
            Self::PlayLeft => "Zwift Play (left)",
            Self::RideRight => "Zwift Ride (right)",
            Self::RideLeft => "Zwift Ride (left)",
            Self::Click => "Zwift Click",
            Self::ClickV2Right => "Zwift Click V2 (right)",
            Self::ClickV2Left => "Zwift Click V2 (left)",
            Self::PlayFw2 => "Zwift Play (fw 2)",
            Self::Other(_) => "Zwift device (unknown type)",
        }
    }
}

/// First byte of a controller message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageType {
    /// Button state of a Zwift Play (also used as a generic controller
    /// notification).
    PlayButtons,
    /// Sent regularly when nothing happens.
    Idle,
    BatteryLevel,
    /// Button and paddle state of a Zwift Ride.
    RideButtons,
    /// Button state of a Zwift Click.
    ClickButtons,
    /// Sent by the Click V2; meaning unknown.
    ClickV2Unknown,
    Disconnect,
    Unknown(u8),
}

impl MessageType {
    pub fn from_byte(byte: u8) -> Self {
        match byte {
            0x07 => Self::PlayButtons,
            0x15 => Self::Idle,
            0x19 => Self::BatteryLevel,
            0x23 => Self::RideButtons,
            0x37 => Self::ClickButtons,
            0x3c => Self::ClickV2Unknown,
            0xfe => Self::Disconnect,
            other => Self::Unknown(other),
        }
    }
}

/// A message received from a controller, split but not interpreted further.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message<'a> {
    /// Reply to [`RIDE_ON`]: `RideOn`, two bytes, then the controller's
    /// public key.
    RideOnReply {
        header: [u8; 2],
        public_key: &'a [u8],
    },
    /// A typed message and its protobuf payload.
    Typed {
        kind: MessageType,
        payload: &'a [u8],
    },
}

impl<'a> Message<'a> {
    pub fn parse(bytes: &'a [u8]) -> Option<Self> {
        if let Some(rest) = bytes.strip_prefix(RIDE_ON) {
            let (header, public_key) = rest.split_first_chunk::<2>()?;
            return Some(Self::RideOnReply {
                header: *header,
                public_key,
            });
        }
        let (&first, payload) = bytes.split_first()?;
        Some(Self::Typed {
            kind: MessageType::from_byte(first),
            payload,
        })
    }

    /// Battery percentage carried by a [`MessageType::BatteryLevel`] message
    /// (protobuf field 1 or 2, whichever is present; to be confirmed against
    /// captures).
    pub fn battery_level(&self) -> Option<u8> {
        let Self::Typed {
            kind: MessageType::BatteryLevel,
            payload,
        } = self
        else {
            return None;
        };
        let fields = crate::pb::fields(payload).ok()?;
        fields.iter().find_map(|f| match f.value {
            crate::pb::Value::Varint(v) if v <= 100 => u8::try_from(v).ok(),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ride_controller_types() {
        assert_eq!(
            ControllerType::from_manufacturer_data(&[0x07, 0x01]),
            Some(ControllerType::RideRight)
        );
        assert_eq!(
            ControllerType::from_manufacturer_data(&[0x08]),
            Some(ControllerType::RideLeft)
        );
        assert_eq!(ControllerType::from_manufacturer_data(&[]), None);
    }

    #[test]
    fn ride_on_reply() {
        let bytes = b"RideOn\x01\x03\xaa\xbb";
        assert_eq!(
            Message::parse(bytes),
            Some(Message::RideOnReply {
                header: [0x01, 0x03],
                public_key: &[0xaa, 0xbb]
            })
        );
    }

    #[test]
    fn typed_message() {
        assert_eq!(
            Message::parse(&[0x23, 0x08, 0x01]),
            Some(Message::Typed {
                kind: MessageType::RideButtons,
                payload: &[0x08, 0x01]
            })
        );
        assert_eq!(Message::parse(&[]), None);
    }

    #[test]
    fn battery_level() {
        let msg = Message::parse(&[0x19, 0x08, 0x50]).unwrap();
        assert_eq!(msg.battery_level(), Some(80));
        assert_eq!(Message::parse(&[0x15]).unwrap().battery_level(), None);
    }

    #[test]
    fn uuids_are_the_documented_ones() {
        assert_eq!(SERVICE.to_string(), "00000001-19ca-4651-86e5-fa29dcdd09d1");
        assert_eq!(
            RIDE_SERVICE.to_string(),
            "0000fc82-0000-1000-8000-00805f9b34fb"
        );
        assert_eq!(
            SYNC_RX_CHARACTERISTIC.to_string(),
            "00000003-19ca-4651-86e5-fa29dcdd09d1"
        );
    }
}
