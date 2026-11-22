//! What a player lets their game tell the administrators of their server
//! about how it is played: kind by kind, only once they said yes
//! ([`Consent`]: nothing at first), and what a kind they say no to again
//! is erased.
//!
//! Under [`crate::api::PREFIX`]:
//!
//! | Method | Path               | Body        | Answer                        |
//! |--------|--------------------|-------------|-------------------------------|
//! | GET    | `/me/telemetry`    | –           | [`Consent`]                   |
//! | PUT    | `/me/telemetry`    | [`Consent`] | [`Consent`]                   |
//! | POST   | `/telemetry`       | [`Report`]  | 204                           |
//! | GET    | `/admin/telemetry` | –           | `[`[`Kept`]`]`, the latest first |
//!
//! A report says what the game knows of each kind; the server keeps only
//! what the account consents to, per computer: the last word of each, and
//! the time played added up.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::social::Rider;

/// As many devices as a report names.
pub const MAX_DEVICES: usize = 16;
/// As many settings as a report names.
pub const MAX_SETTINGS: usize = 64;
/// Settings a server never keeps, whatever a game tells: the weight is the
/// player's vault's (`crate::vault`). Games before 0.58 told it.
pub const UNKEPT: [&str; 1] = ["weight_kg"];

/// What a player lets their game tell, kind by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Consent {
    /// The devices: trainer, heart rate, controllers, with their firmware.
    #[serde(default)]
    pub devices: bool,
    /// The time played and the settings in use.
    #[serde(default)]
    pub usage: bool,
    /// The computer: its system, memory, graphics, screen, and how fast
    /// the game runs on it.
    #[serde(default)]
    pub system: bool,
}

impl Consent {
    /// As a database keeps it: a bit each.
    pub fn bits(self) -> i64 {
        i64::from(self.devices) | i64::from(self.usage) << 1 | i64::from(self.system) << 2
    }

    pub fn from_bits(bits: i64) -> Self {
        Self {
            devices: bits & 1 != 0,
            usage: bits & 2 != 0,
            system: bits & 4 != 0,
        }
    }

    /// Whether any kind is told.
    pub fn any(self) -> bool {
        self.devices || self.usage || self.system
    }
}

/// The computer a game runs on.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct System {
    /// Its system and the version of it.
    pub os: String,
    #[serde(default)]
    pub os_version: String,
    /// Its processor, and how many threads it runs.
    #[serde(default)]
    pub cpu: String,
    #[serde(default)]
    pub threads: u32,
    /// Its memory, megabytes.
    #[serde(default)]
    pub ram_mb: u64,
    /// Its graphics card, its maker, and the version of what draws with it
    /// (Vulkan, Direct3D…).
    #[serde(default)]
    pub gpu: String,
    #[serde(default)]
    pub gpu_vendor: String,
    #[serde(default)]
    pub graphics_api: String,
    /// The screen the game is on: its size and refresh rate.
    #[serde(default)]
    pub screen: String,
    /// The frames a second while riding, on average, since the last report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f32>,
    /// The Bluetooth adapter the devices are reached through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bluetooth: Option<String>,
}

/// A device a game used.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// What it is to the game: `trainer`, `power`, `heart_rate`,
    /// `controller`.
    pub kind: String,
    /// The name it gives itself.
    pub name: String,
    /// What its Device Information says, when it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub software: Option<String>,
    /// How a trainer was driven, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
}

/// How a game was played since its last report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    /// Seconds in the menus, and riding.
    #[serde(default)]
    pub menus_s: u32,
    #[serde(default)]
    pub riding_s: u32,
    /// Rides started.
    #[serde(default)]
    pub rides: u32,
    /// The settings in use, by the names the game gives them.
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
}

/// What a game tells, as far as it was let.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Report {
    /// The computer, as the game names it: a number drawn once, nothing
    /// of the machine.
    pub computer: String,
    /// The game's version.
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<System>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub devices: Option<Vec<Device>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
}

/// What a server keeps of a computer of one of its players, for its
/// administrators.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub rider: Rider,
    pub computer: String,
    /// The game's version at the last report.
    pub version: String,
    /// Unix seconds: the first report, the last.
    pub first_at: i64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<System>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<Device>,
    /// The time played, added up, and the last settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<Usage>,
}

/// A computer's name in a report: 16 hexadecimal digits.
pub fn valid_computer(computer: &str) -> bool {
    computer.len() == 16 && computer.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_goes_in_bits_and_back() {
        for bits in 0..8 {
            assert_eq!(Consent::from_bits(bits).bits(), bits);
        }
        assert!(!Consent::default().any());
        let consent: Consent = serde_json::from_str(r#"{"system":true}"#).unwrap();
        assert_eq!(consent.bits(), 4);
    }

    #[test]
    fn a_report_says_only_what_it_was_let() {
        let report = Report {
            computer: "0123456789abcdef".to_string(),
            version: "0.49.0".to_string(),
            usage: Some(Usage {
                riding_s: 3600,
                ..Usage::default()
            }),
            ..Report::default()
        };
        let json = serde_json::to_string(&report).unwrap();
        assert!(!json.contains("system") && !json.contains("devices"));
        assert_eq!(serde_json::from_str::<Report>(&json).unwrap(), report);
        assert!(valid_computer("0123456789abcdef") && !valid_computer("xyz"));
    }
}
