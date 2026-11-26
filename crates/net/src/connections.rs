//! Where a player's rides go on to: the training sites an account is
//! linked with, and what they are sent.
//!
//! Under [`crate::api::PREFIX`], all but the two calls of the linking page
//! as the logged-in player:
//!
//! | Method | Path                              | Body                 | Answer            |
//! |--------|-----------------------------------|----------------------|-------------------|
//! | GET    | `/connections`                    | –                    | 200 `Connections` |
//! | PUT    | `/connections`                    | `ConnectionSettings` | 200 `Connections` |
//! | POST   | `/connections/strava/link`        | –                    | 200 `LinkStart`   |
//! | POST   | `/connections/strava/pending`     | `LinkState`          | 200 `PendingLink` |
//! | POST   | `/connections/strava/callback`    | `LinkAnswer`         | 204               |
//! | DELETE | `/connections/strava`             | –                    | 204               |
//! | POST   | `/activities/{id}/exports/strava` | –                    | 202 `Export`      |
//! | GET    | `/activities/{id}/exports/strava` | –                    | 200 `Export`      |
//!
//! Linking goes through a browser: the game, or the account's page of
//! the server's website, asks for a link (`LinkStart`) and opens it; the
//! site asks its member, then sends them
//! back to a page of this server with a code. That page says whose
//! account is about to be linked (`pending`) and only links it when asked
//! to (`callback`): what comes back from the site says nothing of who
//! started. The server keeps what the site gives it to act for the
//! player, and never hands it out.

use serde::{Deserialize, Serialize};

fn yes() -> bool {
    true
}

/// What an account's rides are sent on to, and how.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connections {
    /// The Strava account rides go to, when one is linked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strava: Option<StravaLink>,
    /// Whether what is sent on says where on Earth the ride went.
    #[serde(default = "yes")]
    pub export_position: bool,
}

impl Default for Connections {
    fn default() -> Self {
        Self {
            strava: None,
            export_position: true,
        }
    }
}

/// An account's link with Strava.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StravaLink {
    /// The athlete's name, as Strava gave it when the link was made.
    pub athlete: String,
    /// Unix time, seconds.
    pub linked_at: i64,
    /// Rides on a trainer go there by themselves when they end.
    pub auto: bool,
    /// Strava no longer takes this link: it is to be made again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub broken: bool,
}

/// What a player changes of it; what is absent stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ConnectionSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export_position: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strava_auto: Option<bool>,
}

/// Where to send the player's browser to link an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkStart {
    pub url: String,
}

/// What the site sent the browser back with: which linking this is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkState {
    pub state: String,
}

/// Whose account a linking is for: shown before anything is linked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingLink {
    pub username: String,
    pub display_name: String,
}

/// The site's answer, passed on by the page once its reader agreed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkAnswer {
    pub state: String,
    pub code: String,
    /// What the member allowed, as the site says it.
    #[serde(default)]
    pub scope: String,
}

/// Where a ride sent on stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportState {
    /// On its way: waiting to be sent, or for the site to read it.
    Queued,
    /// There.
    Sent,
    /// Not there, and not about to be: see [`ExportError`].
    Failed,
    /// Something a newer server says.
    #[default]
    #[serde(other)]
    Unknown,
}

/// Why a ride did not get there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportError {
    /// The account is not linked, or no longer.
    NotLinked,
    /// The site no longer takes this account's link.
    Unauthorized,
    /// The site read the ride and would not have it.
    Refused,
    /// The site did not answer, time after time.
    Unreachable,
    #[default]
    #[serde(other)]
    Unknown,
}

/// A ride sent on to a site.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Export {
    pub state: ExportState,
    /// The ride's page on the site, once it is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ExportError>,
    /// The site's own words when it refused: not ours to translate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connections_on_the_wire() {
        // An account nothing was ever set for: no link, and rides say
        // where they went.
        let fresh: Connections = serde_json::from_str("{}").unwrap();
        assert_eq!(fresh, Connections::default());
        assert!(fresh.export_position);
        assert_eq!(
            serde_json::to_string(&fresh).unwrap(),
            r#"{"export_position":true}"#
        );
        let linked = Connections {
            strava: Some(StravaLink {
                athlete: "Léa D.".into(),
                linked_at: 1_794_400_000,
                auto: true,
                broken: false,
            }),
            export_position: false,
        };
        let json = serde_json::to_string(&linked).unwrap();
        assert_eq!(
            json,
            r#"{"strava":{"athlete":"Léa D.","linked_at":1794400000,"auto":true},"export_position":false}"#
        );
        assert_eq!(serde_json::from_str::<Connections>(&json).unwrap(), linked);
        // One setting changed leaves the other alone.
        let one: ConnectionSettings = serde_json::from_str(r#"{"strava_auto":false}"#).unwrap();
        assert_eq!(one.strava_auto, Some(false));
        assert_eq!(one.export_position, None);
    }

    #[test]
    fn exports_on_the_wire() {
        let sent = Export {
            state: ExportState::Sent,
            url: Some("https://www.strava.com/activities/123".into()),
            ..Export::default()
        };
        assert_eq!(
            serde_json::to_string(&sent).unwrap(),
            r#"{"state":"sent","url":"https://www.strava.com/activities/123"}"#
        );
        // What a newer server says still reads.
        let newer: Export =
            serde_json::from_str(r#"{"state":"paused","error":"out_of_luck"}"#).unwrap();
        assert_eq!(newer.state, ExportState::Unknown);
        assert_eq!(newer.error, Some(ExportError::Unknown));
        let answer: LinkAnswer = serde_json::from_str(r#"{"state":"s","code":"c"}"#).unwrap();
        assert_eq!(answer.scope, "");
    }
}
