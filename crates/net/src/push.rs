//! Notifications pushed to a rider's phone (the companion): what they are
//! told of on the first page of the game (who asks to follow them, who
//! said yes, a bravo, a first place taken), and who of those they follow
//! starts riding, while the app is closed.
//!
//! | Method | Path                    | Body                | Answer           |
//! |--------|-------------------------|---------------------|------------------|
//! | GET    | `/me/push`              | –                   | [`PushSettings`] |
//! | PUT    | `/me/push`              | [`PushChange`]      | [`PushSettings`] |
//! | PUT    | `/me/push/subscription` | [`NewSubscription`] | 204              |
//! | POST   | `/me/push/unsubscribe`  | [`Gone`]            | 204              |
//!
//! All of them need a session, on a server that says `push`
//! (`crate::api::ServerInfo`: its key, which the phone subscribes with).
//! A notification goes as Web Push (RFC 8030): to the push service of the
//! phone's system (Google's, for an Android phone), which carries it
//! without reading it, the server having encrypted it for the phone
//! alone (RFC 8291, `rustine_push`). Nothing goes before the rider said
//! yes on their phone, which is what subscribes it; and they say of what,
//! a kind at a time ([`PushSettings`]).
//!
//! What is pushed is what happened, never words ([`Pushed`]): the phone
//! words it in its rider's language, as the game does.

use serde::{Deserialize, Serialize};

use crate::meetups::{Brief, News};
use crate::social::{Notice, RidingNow};

/// The longest address of a subscription a server keeps.
pub const MAX_ENDPOINT_CHARS: usize = 1024;
/// As many phones as an account may have subscribed.
pub const PHONES: usize = 8;

/// A phone subscribes: where its push service takes messages for it, and
/// what to encrypt them with.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewSubscription {
    /// The address its push service gave it: only a known push service's
    /// ([`audience`]).
    pub endpoint: String,
    /// Its public key (P-256, uncompressed) and its secret, base64url.
    pub p256dh: String,
    pub auth: String,
    /// The phone, as its owner would know it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

impl std::fmt::Debug for NewSubscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewSubscription")
            .field("device", &self.device)
            .finish_non_exhaustive()
    }
}

/// A subscription that is no more.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gone {
    pub endpoint: String,
}

/// Of what a rider's phones are told, a kind at a time, and how many of
/// their phones are subscribed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PushSettings {
    /// Who asks to follow them, and who said yes to them.
    pub follows: bool,
    /// The bravos their rides are given.
    pub bravos: bool,
    /// A first place on a route's board taken from them.
    pub firsts: bool,
    /// Someone they follow starts riding.
    pub riding: bool,
    /// The rides with friends they are asked along to, those that start
    /// soon, those called off (`crate::meetups`); a server before them
    /// says nothing of it.
    #[serde(default = "yes")]
    pub meetups: bool,
    #[serde(default)]
    pub phones: u32,
}

fn yes() -> bool {
    true
}

/// A change to them; what is absent stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PushChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bravos: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firsts: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riding: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meetups: Option<bool>,
}

/// What a notification says, once the phone opened it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "push", rename_all = "snake_case")]
pub enum Pushed {
    /// Something the rider is told of (`crate::social::Notice`).
    Notice { notice: Notice },
    /// Someone they follow rides now.
    Riding { riding: RidingNow },
    /// A ride with friends: they are asked along, it starts soon, or it
    /// was called off.
    Meetup { news: News, meetup: Brief },
    /// Something a newer server tells: the phone says nothing of it.
    #[serde(other)]
    Unknown,
}

/// The push service an endpoint is of, as a server names it to sign for
/// it (its origin, `https://fcm.googleapis.com`): none for an address
/// that is not a known push service's. A server sends nowhere else: an
/// endpoint is an address given by whoever subscribes.
pub fn audience(endpoint: &str) -> Option<String> {
    if endpoint.len() > MAX_ENDPOINT_CHARS || !endpoint.is_ascii() {
        return None;
    }
    let rest = endpoint.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let plain = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
    let known = SERVICES
        .iter()
        .any(|service| match service.strip_prefix("*.") {
            Some(domain) => host
                .strip_suffix(domain)
                .is_some_and(|sub| sub.ends_with('.') && sub.len() > 1),
            None => host == *service,
        });
    let whole = !path.is_empty() && !path.bytes().any(|b| b.is_ascii_whitespace() || b < 0x20);
    (plain && known && whole).then(|| format!("https://{host}"))
}

/// The push services of the systems and browsers there are: Google's
/// (Android, Chrome), Mozilla's, Apple's, Microsoft's.
const SERVICES: [&str; 4] = [
    "fcm.googleapis.com",
    "updates.push.services.mozilla.com",
    "*.push.apple.com",
    "*.notify.windows.com",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::social::{NoticeKind, Rider};

    #[test]
    fn a_server_sends_only_to_the_push_services_there_are() {
        assert_eq!(
            audience("https://fcm.googleapis.com/fcm/send/abc:APA91b-x_y").as_deref(),
            Some("https://fcm.googleapis.com")
        );
        assert_eq!(
            audience("https://updates.push.services.mozilla.com/wpush/v2/gAAAA").as_deref(),
            Some("https://updates.push.services.mozilla.com")
        );
        assert_eq!(
            audience("https://web.push.apple.com/QGk3").as_deref(),
            Some("https://web.push.apple.com")
        );
        assert_eq!(
            audience("https://db5p.notify.windows.com/w/?token=x").as_deref(),
            Some("https://db5p.notify.windows.com")
        );
        for elsewhere in [
            "http://fcm.googleapis.com/fcm/send/abc",
            "https://fcm.googleapis.com",
            "https://fcm.googleapis.com/",
            "https://fcm.googleapis.com.evil.example/fcm/send/abc",
            "https://evil.example/fcm.googleapis.com/abc",
            "https://user@fcm.googleapis.com/fcm/send/abc",
            "https://fcm.googleapis.com:8443/fcm/send/abc",
            "https://push.apple.com/abc",
            "https://evilpush.apple.com/abc",
            "https://.push.apple.com/abc",
            "https://10.0.0.1/abc",
            "https://localhost/abc",
            "https://FCM.googleapis.com/fcm/send/abc",
            "https://fcm.googleapis.com/fcm/send/a b",
            "",
        ] {
            assert_eq!(audience(elsewhere), None, "{elsewhere}");
        }
        let long = format!(
            "https://fcm.googleapis.com/{}",
            "a".repeat(MAX_ENDPOINT_CHARS)
        );
        assert_eq!(audience(&long), None);
    }

    #[test]
    fn on_the_wire() {
        let pushed = Pushed::Notice {
            notice: Notice {
                id: 3,
                kind: NoticeKind::Bravo,
                rider: Rider {
                    username: "seb".into(),
                    display_name: "Séb".into(),
                    country: None,
                },
                ride: Some((7, "Sortie du soir".into())),
                route: None,
                at: 1_797_000_000,
                seen: false,
            },
        };
        let json = serde_json::to_value(&pushed).unwrap();
        assert_eq!(json["push"], "notice");
        assert_eq!(json["notice"]["kind"], "bravo");
        assert_eq!(serde_json::from_value::<Pushed>(json).unwrap(), pushed);
        // What a newer server tells reads, and says nothing.
        let newer: Pushed = serde_json::from_str(r#"{"push":"parade","at":1}"#).unwrap();
        assert_eq!(newer, Pushed::Unknown);
        assert_eq!(
            serde_json::to_string(&PushChange {
                riding: Some(false),
                ..PushChange::default()
            })
            .unwrap(),
            r#"{"riding":false}"#
        );
        // A subscription's secret is not for a log.
        let subscription = NewSubscription {
            endpoint: "https://fcm.googleapis.com/fcm/send/abc".into(),
            p256dh: "BKEY".into(),
            auth: "SECRET".into(),
            device: Some("Pixel 8".into()),
        };
        let shown = format!("{subscription:?}");
        assert!(shown.contains("Pixel 8") && !shown.contains("SECRET") && !shown.contains("abc"));
    }
}
