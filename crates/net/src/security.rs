//! What happened to an account that its owner is to know of: its
//! security journal (`GET /me/security`), kept a year.
//!
//! | Method | Path           | Body | Answer                |
//! |--------|----------------|------|-----------------------|
//! | GET    | `/me/security` | –    | `[`[`Event`]`]`, the latest first |

use serde::{Deserialize, Serialize};

/// How many of its latest events an account is shown.
pub const EVENTS_SHOWN: usize = 50;

/// How long an event is kept, in seconds: a year.
pub const KEPT_SECONDS: i64 = 365 * 24 * 3600;

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// The password was changed by the account's owner, logged in.
    PasswordChanged,
    /// A new password was chosen from a reset link.
    PasswordReset,
    /// Whoever runs the server made a reset link for the account, from
    /// its command line.
    ResetLinkMade,
    /// The account's e-mail address was replaced by a new one.
    EmailChanged,
    /// Many wrong passwords were tried for the account.
    FailedLogins,
    /// An administrator switched the account off.
    Disabled,
    /// An administrator switched the account on again.
    Enabled,
    /// An administrator took the rider's picture away.
    AvatarRemoved,
    /// The account was linked to Strava.
    StravaLinked,
    /// The link to Strava was taken back.
    StravaUnlinked,
    /// Something a newer server knows of.
    #[serde(other)]
    Unknown,
}

impl EventKind {
    /// Every kind this version knows, `Unknown` aside.
    pub const ALL: [Self; 10] = [
        Self::PasswordChanged,
        Self::PasswordReset,
        Self::ResetLinkMade,
        Self::EmailChanged,
        Self::FailedLogins,
        Self::Disabled,
        Self::Enabled,
        Self::AvatarRemoved,
        Self::StravaLinked,
        Self::StravaUnlinked,
    ];

    /// Its name, as stored and sent.
    pub fn code(self) -> &'static str {
        match self {
            Self::PasswordChanged => "password_changed",
            Self::PasswordReset => "password_reset",
            Self::ResetLinkMade => "reset_link_made",
            Self::EmailChanged => "email_changed",
            Self::FailedLogins => "failed_logins",
            Self::Disabled => "disabled",
            Self::Enabled => "enabled",
            Self::AvatarRemoved => "avatar_removed",
            Self::StravaLinked => "strava_linked",
            Self::StravaUnlinked => "strava_unlinked",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_code(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|kind| kind.code() == code)
            .unwrap_or(Self::Unknown)
    }
}

/// Who did it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    /// The account's owner.
    Owner,
    /// An administrator of the server, from the website.
    Administrator,
    /// Whoever runs the server, from its command line.
    Operator,
    /// The server itself.
    Server,
    /// Someone a newer server knows of.
    #[serde(other)]
    Unknown,
}

impl Actor {
    const ALL: [Self; 4] = [
        Self::Owner,
        Self::Administrator,
        Self::Operator,
        Self::Server,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Administrator => "administrator",
            Self::Operator => "operator",
            Self::Server => "server",
            Self::Unknown => "unknown",
        }
    }

    pub fn from_code(code: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|actor| actor.code() == code)
            .unwrap_or(Self::Unknown)
    }
}

/// An event of an account's journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// When, in Unix seconds.
    pub at: i64,
    pub kind: EventKind,
    pub by: Actor,
    /// The administrator's user name, when one did it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_name: Option<String>,
    /// The address the request came from, when one did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ip: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_go_both_ways() {
        for kind in EventKind::ALL {
            assert_eq!(EventKind::from_code(kind.code()), kind);
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{}\"", kind.code()));
        }
        for actor in Actor::ALL {
            assert_eq!(Actor::from_code(actor.code()), actor);
        }
        assert_eq!(EventKind::from_code("later"), EventKind::Unknown);
        assert_eq!(Actor::from_code("later"), Actor::Unknown);
    }

    #[test]
    fn a_newer_servers_events_are_still_read() {
        let event: Event =
            serde_json::from_str(r#"{"at":1,"kind":"mfa_enabled","by":"robot","extra":true}"#)
                .unwrap();
        assert_eq!(event.kind, EventKind::Unknown);
        assert_eq!(event.by, Actor::Unknown);
        assert_eq!(event.by_name, None);
    }
}
