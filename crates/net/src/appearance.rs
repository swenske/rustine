//! What a rider looks like: the colours of the bike and of the kit. Kept
//! by the server with the account, so that others see the same rider.

use std::fmt;

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize, Serializer};

/// A colour, `0xRRGGBB`; `#rrggbb` on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u32);

impl Rgb {
    /// Reads `#rrggbb`.
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().map(Self)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:06x}", self.0 & 0xff_ffff)
    }
}

impl Serialize for Rgb {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| de::Error::custom("expected a colour such as #e76f51"))
    }
}

/// The colours of a rider. A part this build does not know is ignored, a
/// part an older build did not send keeps its default: the list can grow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    /// The bike's frame.
    pub frame: Rgb,
    /// Tyres, saddle, bar tape and pedals.
    pub wheels: Rgb,
    pub jersey: Rgb,
    pub sleeves: Rgb,
    pub shorts: Rgb,
    pub helmet: Rgb,
    pub skin: Rgb,
    /// The bottle in its cage on the down tube.
    pub bottle: Rgb,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            frame: Rgb(0x2a9d8f),
            wheels: Rgb(0x264653),
            jersey: Rgb(0xe76f51),
            sleeves: Rgb(0xe76f51),
            shorts: Rgb(0x2b2d42),
            helmet: Rgb(0xf4f1de),
            skin: Rgb(0xe9c4a6),
            bottle: Rgb(0x3a86ff),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_on_the_wire() {
        assert_eq!(Rgb(0xe76f51).to_string(), "#e76f51");
        assert_eq!(Rgb(0x00000a).to_string(), "#00000a");
        assert_eq!(Rgb::parse("#E76F51"), Some(Rgb(0xe76f51)));
        for bad in [
            "e76f51", "#e76f5", "#e76f511", "#e76f5g", "", "#+12345", "red",
        ] {
            assert_eq!(Rgb::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_appearance_reads_whatever_parts_it_is_given() {
        let all = Appearance::default();
        let json = serde_json::to_string(&all).unwrap();
        assert!(json.starts_with(r##"{"frame":"#2a9d8f","wheels":"#264653","##));
        assert_eq!(serde_json::from_str::<Appearance>(&json).unwrap(), all);
        // Fewer parts (an older build), more parts (a newer one).
        let some: Appearance =
            serde_json::from_str(r##"{"jersey":"#000000","socks":"#ffffff"}"##).unwrap();
        assert_eq!(some.jersey, Rgb(0));
        assert_eq!(some.frame, all.frame);
        // Not a colour: not an appearance.
        assert!(serde_json::from_str::<Appearance>(r#"{"jersey":"javascript:alert(1)"}"#).is_err());
    }
}
