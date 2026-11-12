//! Zwift controllers (Ride, Play, Click) over Bluetooth LE, and the
//! trainers that speak Zwift's protocol ([`trainer`]).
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

pub mod trainer;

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
    /// Status report, field 1 = 3 in every capture so far. Ride controllers
    /// put their connection parameters in it; the KICKR CORE sends its
    /// firmware log lines as text (see [`Message::report_text`]).
    Report,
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
            0x2a => Self::Report,
            0x37 => Self::ClickButtons,
            0x3c => Self::ClickV2Unknown,
            0xfe => Self::Disconnect,
            other => Self::Unknown(other),
        }
    }
}

/// One analog input of a Zwift Ride: the paddles behind the brake hoods,
/// which can be pushed in (towards the bike) or pulled out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnalogInput {
    /// Which input: 0 = left paddle, 1 = right paddle. The left controller
    /// reports slots 0 to 3, the right one 0 and 1.
    pub slot: u32,
    /// -100 to 100, 0 at rest; the sign is the direction the paddle moves,
    /// positive to the rider's right. So the left paddle reads +100 pushed
    /// in and -100 pulled out, the right paddle -100 pushed in and +100
    /// pulled out.
    pub value: i32,
}

impl AnalogInput {
    pub const LEFT_PADDLE: u32 = 0;
    pub const RIGHT_PADDLE: u32 = 1;

    /// Which way "out" is for this paddle, as a sign of `value`.
    fn outward(&self) -> i32 {
        if self.slot == Self::LEFT_PADDLE {
            -1
        } else {
            1
        }
    }

    /// How far the paddle is pulled out, 0 to 1.
    pub fn pull(&self) -> f32 {
        (self.value * self.outward()).clamp(0, 100) as f32 / 100.0
    }

    /// How far the paddle is pushed in, 0 to 1.
    pub fn push(&self) -> f32 {
        (-self.value * self.outward()).clamp(0, 100) as f32 / 100.0
    }
}

/// Button and paddle state carried by a [`MessageType::RideButtons`]
/// message.
///
/// On the wire, field 1 is a 32-bit map with every bit set at rest and a
/// bit cleared while its button is held; field 3 repeats one
/// `{1: slot, 2: sint32 value}` group per analog input. Bits 0–3 and 8–11
/// belong to the left controller, 4–7 and 12–15 to the right one. The left
/// controller relays the right one's buttons and paddle, so connecting to
/// it alone sees everything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RideState {
    /// Bit `n` set while button `n` is held.
    pub pressed: u32,
    pub analog: Vec<AnalogInput>,
}

impl RideState {
    /// Decodes the payload of a Ride buttons message (type byte removed).
    pub fn parse(payload: &[u8]) -> Option<Self> {
        use crate::pb::{Value, fields};
        let mut map = None;
        let mut analog = Vec::new();
        for field in fields(payload).ok()? {
            match (field.number, field.value) {
                (1, Value::Varint(v)) => map = Some(v as u32),
                (3, Value::Bytes(group)) => {
                    let (mut slot, mut value) = (0, 0);
                    for f in fields(group).ok()? {
                        match (f.number, f.value) {
                            (1, Value::Varint(v)) => slot = u32::try_from(v).ok()?,
                            (2, Value::Varint(v)) => {
                                value = i32::try_from(crate::pb::zigzag(v)).ok()?
                            }
                            _ => {}
                        }
                    }
                    analog.push(AnalogInput { slot, value });
                }
                _ => {}
            }
        }
        Some(Self {
            pressed: !map?,
            analog,
        })
    }

    pub fn is_pressed(&self, bit: u8) -> bool {
        bit < 32 && self.pressed & (1 << bit) != 0
    }

    /// The bits of the buttons being held, lowest first.
    pub fn pressed_bits(&self) -> Vec<u8> {
        (0..32).filter(|&b| self.is_pressed(b)).collect()
    }

    /// Analog inputs away from rest.
    pub fn active_analog(&self) -> impl Iterator<Item = &AnalogInput> {
        self.analog.iter().filter(|a| a.value != 0)
    }

    /// The named buttons being held, in bit order. Bits 16–31 have never
    /// been seen set; [`Self::pressed_bits`] still reports them.
    pub fn buttons(&self) -> Vec<RideButton> {
        self.pressed_bits()
            .into_iter()
            .filter_map(RideButton::from_bit)
            .collect()
    }
}

/// Virtual gear shifts from the Ride's shifters, as in Zwift: those of the
/// left hood make it easier, those of the right hood harder.
///
/// Fed with what is held on all the controllers together (the left one
/// relays the right one's buttons, so a press can be seen twice), it
/// counts each press once, when it starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Shifter {
    held: u32,
}

impl Shifter {
    const EASIER: u32 = 1 << RideButton::LeftShift1 as u32 | 1 << RideButton::LeftShift2 as u32;
    const HARDER: u32 = 1 << RideButton::RightShift1 as u32 | 1 << RideButton::RightShift2 as u32;

    /// The gears to move by since the last call, from what is held now
    /// ([`RideState::pressed`], or several of them or-ed): -1 easier, +1
    /// harder, 0 when nothing new was pressed or both sides were.
    pub fn shift(&mut self, pressed: u32) -> i32 {
        let new = pressed & !self.held;
        self.held = pressed;
        i32::from(new & Self::HARDER != 0) - i32::from(new & Self::EASIER != 0)
    }
}

/// A Zwift Ride button, valued by its bit in [`RideState::pressed`].
/// Mapped by pressing each button of a Ride V1 (firmware 1.2.0) in turn.
/// Each hood has two shifters on its inner side and a button on the drop;
/// the Zwift button also wakes the controller up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RideButton {
    /// D-pad, left controller.
    Left = 0,
    Up = 1,
    Right = 2,
    Down = 3,
    /// Face buttons, right controller.
    A = 4,
    B = 5,
    Y = 6,
    Z = 7,
    LeftShift1 = 8,
    LeftShift2 = 9,
    LeftDrop = 10,
    LeftZwift = 11,
    RightShift1 = 12,
    RightShift2 = 13,
    RightDrop = 14,
    RightZwift = 15,
}

impl RideButton {
    /// Every button, in bit order.
    pub const ALL: [Self; 16] = [
        Self::Left,
        Self::Up,
        Self::Right,
        Self::Down,
        Self::A,
        Self::B,
        Self::Y,
        Self::Z,
        Self::LeftShift1,
        Self::LeftShift2,
        Self::LeftDrop,
        Self::LeftZwift,
        Self::RightShift1,
        Self::RightShift2,
        Self::RightDrop,
        Self::RightZwift,
    ];

    pub fn bit(self) -> u8 {
        self as u8
    }

    pub fn from_bit(bit: u8) -> Option<Self> {
        Self::ALL.get(usize::from(bit)).copied()
    }

    /// Which controller the button is on.
    pub fn is_left(self) -> bool {
        matches!(self.bit(), 0..=3 | 8..=11)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Up => "up",
            Self::Right => "right",
            Self::Down => "down",
            Self::A => "A",
            Self::B => "B",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::LeftShift1 => "left shifter 1",
            Self::LeftShift2 => "left shifter 2",
            Self::LeftDrop => "left drop",
            Self::LeftZwift => "left Zwift button",
            Self::RightShift1 => "right shifter 1",
            Self::RightShift2 => "right shifter 2",
            Self::RightDrop => "right drop",
            Self::RightZwift => "right Zwift button",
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

    /// Button and paddle state, for a [`MessageType::RideButtons`] message.
    pub fn ride_state(&self) -> Option<RideState> {
        match self {
            Self::Typed {
                kind: MessageType::RideButtons,
                payload,
            } => RideState::parse(payload),
            _ => None,
        }
    }

    /// Text carried by a [`MessageType::Report`] message (field 2, then
    /// field 4, NUL-terminated), as the KICKR CORE sends its log lines.
    pub fn report_text(&self) -> Option<String> {
        use crate::pb::{Value, fields};
        let Self::Typed {
            kind: MessageType::Report,
            payload,
        } = self
        else {
            return None;
        };
        let inner = fields(payload).ok()?.into_iter().find_map(|f| match f {
            crate::pb::Field {
                number: 2,
                value: Value::Bytes(b),
            } => Some(b),
            _ => None,
        })?;
        let text = fields(inner).ok()?.into_iter().find_map(|f| match f {
            crate::pb::Field {
                number: 4,
                value: Value::Bytes(b),
            } => Some(b),
            _ => None,
        })?;
        let text = text.strip_suffix(&[0]).unwrap_or(text);
        String::from_utf8(text.to_vec())
            .ok()
            .filter(|s| !s.chars().any(char::is_control))
    }

    /// Battery percentage carried by a [`MessageType::BatteryLevel`] message
    /// (field 2 on the Zwift Ride; the first varint up to 100 is taken).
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
    fn shifters_shift_once_a_press() {
        let bit = |b: RideButton| 1u32 << b as u32;
        let mut shifter = Shifter::default();
        assert_eq!(shifter.shift(0), 0);
        // Right: harder, once however long it is held.
        assert_eq!(shifter.shift(bit(RideButton::RightShift1)), 1);
        assert_eq!(shifter.shift(bit(RideButton::RightShift1)), 0);
        assert_eq!(shifter.shift(0), 0);
        assert_eq!(shifter.shift(bit(RideButton::RightShift2)), 1);
        // Left: easier; the other buttons do not shift.
        assert_eq!(shifter.shift(bit(RideButton::LeftShift2)), -1);
        assert_eq!(shifter.shift(bit(RideButton::A) | bit(RideButton::Up)), 0);
        // Both hoods at once: nothing.
        let both = bit(RideButton::LeftShift1) | bit(RideButton::RightShift1);
        assert_eq!(shifter.shift(both), 0);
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

    /// Parses a capture frame written as hex, e.g. `"23 08 ff"`.
    fn frame(hex: &str) -> Vec<u8> {
        hex.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    fn ride(hex: &str) -> RideState {
        Message::parse(&frame(hex)).unwrap().ride_state().unwrap()
    }

    // Frames below come from captures of a Zwift Ride V1, firmware 1.2.0.
    const LEFT_AT_REST: &str = "23 08 ff ff ff ff 0f 1a 04 08 00 10 00 1a 04 08 01 10 00 \
                                1a 04 08 02 10 00 1a 04 08 03 10 00";

    #[test]
    fn ride_at_rest() {
        let state = ride(LEFT_AT_REST);
        assert_eq!(state.pressed, 0);
        assert_eq!(state.analog.len(), 4);
        assert_eq!(state.active_analog().count(), 0);
    }

    #[test]
    fn ride_buttons_are_active_low() {
        // Left controller, its own button (bit 1).
        assert_eq!(
            ride("23 08 fd ff ff ff 0f 1a 04 08 00 10 00 1a 04 08 01 10 00").pressed_bits(),
            vec![1]
        );
        // Right controller button as relayed by the left one (bit 12).
        let relayed = ride(
            "23 08 ff df ff ff 0f 1a 04 08 00 10 00 1a 04 08 01 10 00 \
             1a 04 08 02 10 00 1a 04 08 03 10 00",
        );
        assert_eq!(relayed.pressed_bits(), vec![12]);
        assert!(relayed.is_pressed(12) && !relayed.is_pressed(13));
        // Right controller power button, pressed to wake it (bit 15).
        assert_eq!(
            ride("23 08 ff ff fd ff 0f 1a 04 08 00 10 00 1a 04 08 01 10 00").pressed_bits(),
            vec![15]
        );
    }

    #[test]
    fn ride_button_names() {
        for button in RideButton::ALL {
            assert_eq!(RideButton::from_bit(button.bit()), Some(button));
        }
        assert_eq!(RideButton::from_bit(16), None);
        // The order the d-pad was pressed in while mapping: up, right, down, left.
        let up = ride("23 08 fd ff ff ff 0f");
        let right = ride("23 08 fb ff ff ff 0f");
        let down = ride("23 08 f7 ff ff ff 0f");
        let left = ride("23 08 fe ff ff ff 0f");
        assert_eq!(up.buttons(), vec![RideButton::Up]);
        assert_eq!(right.buttons(), vec![RideButton::Right]);
        assert_eq!(down.buttons(), vec![RideButton::Down]);
        assert_eq!(left.buttons(), vec![RideButton::Left]);
        // Right controller, relayed by the left one.
        assert_eq!(ride("23 08 bf ff ff ff 0f").buttons(), vec![RideButton::Y]);
        assert_eq!(
            ride("23 08 ff df ff ff 0f").buttons(),
            vec![RideButton::RightShift1]
        );
        assert!(RideButton::LeftDrop.is_left() && !RideButton::RightDrop.is_left());
    }

    #[test]
    fn ride_paddles_are_signed() {
        let left = ride(
            "23 08 ff ff ff ff 0f 1a 05 08 00 10 c7 01 1a 04 08 01 10 00 \
             1a 04 08 02 10 00 1a 04 08 03 10 00",
        );
        assert_eq!(
            left.active_analog().copied().collect::<Vec<_>>(),
            vec![AnalogInput {
                slot: 0,
                value: -100
            }]
        );
        let right = ride("23 08 ff ff ff ff 0f 1a 04 08 00 10 00 1a 05 08 01 10 c8 01");
        assert_eq!(
            right.active_analog().copied().collect::<Vec<_>>(),
            vec![AnalogInput {
                slot: 1,
                value: 100
            }]
        );
        assert_eq!(
            ride("23 08 ff ff ff ff 0f 1a 04 08 00 10 2f").analog[0].value,
            -24
        );
    }

    #[test]
    fn paddles_push_and_pull() {
        // Each paddle pushed in, then pulled out, as the left controller
        // (left paddle) and the right one (right paddle) report it.
        let paddle = |hex: &str| *ride(hex).active_analog().next().unwrap();
        let left_push = paddle(
            "23 08 ff ff ff ff 0f 1a 05 08 00 10 c8 01 1a 04 08 01 10 00 \
             1a 04 08 02 10 00 1a 04 08 03 10 00",
        );
        let left_pull = paddle(
            "23 08 ff ff ff ff 0f 1a 05 08 00 10 c7 01 1a 04 08 01 10 00 \
             1a 04 08 02 10 00 1a 04 08 03 10 00",
        );
        let right_push = paddle("23 08 ff ff ff ff 0f 1a 04 08 00 10 00 1a 05 08 01 10 c7 01");
        let right_pull = paddle("23 08 ff ff ff ff 0f 1a 04 08 00 10 00 1a 05 08 01 10 c8 01");
        assert_eq!((left_push.value, left_pull.value), (100, -100));
        assert_eq!((right_push.value, right_pull.value), (-100, 100));
        for push in [left_push, right_push] {
            assert_eq!((push.push(), push.pull()), (1.0, 0.0));
        }
        for pull in [left_pull, right_pull] {
            assert_eq!((pull.push(), pull.pull()), (0.0, 1.0));
        }
        let half = AnalogInput {
            slot: AnalogInput::RIGHT_PADDLE,
            value: -50,
        };
        assert_eq!((half.push(), half.pull()), (0.5, 0.0));
    }

    #[test]
    fn ride_battery() {
        assert_eq!(
            Message::parse(&frame("19 10 5f")).unwrap().battery_level(),
            Some(95)
        );
    }

    #[test]
    fn trainer_report_text() {
        let trainer = frame(
            "2a 08 03 12 27 22 25 67 61 70 5f 70 61 72 61 6d 73 5f 63 68 61 6e 67 65 28 32 29 \
             3a 20 34 38 2c 20 34 38 2c 20 30 2c 20 39 36 30 00",
        );
        assert_eq!(
            Message::parse(&trainer).unwrap().report_text().as_deref(),
            Some("gap_params_change(2): 48, 48, 0, 960")
        );
        // A Ride report carries numbers, not text.
        let ride_report = frame("2a 08 03 12 10 12 0e 08 18 10 00 18 90 03 22 05 ff ff ff ff 1f");
        assert_eq!(Message::parse(&ride_report).unwrap().report_text(), None);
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
