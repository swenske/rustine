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
    /// The gloves, the socks and the shoes.
    pub gloves: Rgb,
    pub socks: Rgb,
    pub shoes: Rgb,
    /// The jersey's second colour, which its pattern is drawn in.
    pub jersey2: Rgb,
    pub pattern: Pattern,
    /// What the bike brakes with.
    pub brakes: Brakes,
}

/// The jersey's pattern, in its second colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    /// One colour.
    #[default]
    Plain,
    /// A band across the chest.
    Band,
    /// Hoops round it, one colour then the other.
    Hoops,
    /// Stripes down it.
    Stripes,
    /// Its shoulders in the second colour.
    TwoTone,
    /// Dots of the second colour, the best climber's: worn once a climb
    /// was led (`crate::achievements::Key::Climber`).
    PolkaDots,
    /// What a newer build knows: drawn plain.
    #[serde(other)]
    Unknown,
}

impl Pattern {
    pub const ALL: [Self; 6] = [
        Self::Plain,
        Self::Band,
        Self::Hoops,
        Self::Stripes,
        Self::TwoTone,
        Self::PolkaDots,
    ];
}

/// What the bike brakes with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Brakes {
    /// Discs at the hubs, their calipers on the fork and the stays.
    #[default]
    Disc,
    /// Calipers that grip the rims.
    Rim,
    /// What a newer build knows: drawn as discs.
    #[serde(other)]
    Unknown,
}

impl Brakes {
    pub const ALL: [Self; 2] = [Self::Disc, Self::Rim];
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
            gloves: Rgb(0x2b2d42),
            socks: Rgb(0xf4f1de),
            shoes: Rgb(0xf4f1de),
            jersey2: Rgb(0xf4f1de),
            pattern: Pattern::Plain,
            brakes: Brakes::Disc,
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
            serde_json::from_str(r##"{"jersey":"#000000","cape":"#ffffff"}"##).unwrap();
        assert_eq!(some.jersey, Rgb(0));
        assert_eq!(some.frame, all.frame);
        // A pattern and brakes this build knows, and those it does not.
        let kit: Appearance =
            serde_json::from_str(r#"{"pattern":"polka_dots","brakes":"rim"}"#).unwrap();
        assert_eq!((kit.pattern, kit.brakes), (Pattern::PolkaDots, Brakes::Rim));
        let newer: Appearance =
            serde_json::from_str(r#"{"pattern":"argyle","brakes":"drum"}"#).unwrap();
        assert_eq!(
            (newer.pattern, newer.brakes),
            (Pattern::Unknown, Brakes::Unknown)
        );
        // Not a colour: not an appearance.
        assert!(serde_json::from_str::<Appearance>(r#"{"jersey":"javascript:alert(1)"}"#).is_err());
    }
}
