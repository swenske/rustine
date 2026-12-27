//! Notifications on the phone (`rustine_net::push`): the phone's keys,
//! its subscription at the rider's server, and what a notification says
//! once opened.
//!
//! The keys are the phone's own (`rustine_push::Keys`), drawn here when
//! the rider says yes to notifications and kept with the app's secrets,
//! one pair an account; only the public key and the secret that goes
//! with it are given to the server. Android's push service hands the app
//! what the server sent, which it could not read: opened here, it says
//! what happened, and is worded as the game words it (`views.rs`), in
//! the account's language. Signing out, or saying no, unsubscribes the
//! phone and forgets its keys.

use rustine_game::api::{ApiError, Client};
use rustine_game::menus::mfa;
use rustine_game::secrets;
use rustine_net::push::{Gone, NewSubscription, Pushed};
use rustine_push::{Keys, decoded, encoded};
use serde_json::{Value, json};
use tracing::{info, warn};

use crate::session;
use crate::views;

/// Where the phone's keys for `username` on `server` are kept.
fn keys_key(server: &str, username: &str) -> String {
    format!("push {} {}", server.trim_end_matches('/'), username)
}

/// Who is signed in, where: what the keys are kept under.
fn account() -> Option<(String, String)> {
    session::with(|session| {
        session
            .kept
            .server
            .clone()
            .zip(session.kept.username.clone())
    })
}

fn kept_keys() -> Option<Keys> {
    let (server, username) = account()?;
    let kept = secrets::get(&keys_key(&server, &username))?;
    Keys::from_kept(&kept).ok()
}

/// Whether this phone subscribed to the account's notifications, and
/// what its server takes to subscribe: its key, none where it pushes
/// none.
pub fn state() -> Value {
    session::with(|session| {
        json!({
            "key": session.info.as_ref().and_then(|info| info.push.clone()),
            "on": session.kept.push.is_some(),
        })
    })
}

/// The rider said yes: the phone's keys, drawn if it has none, and what
/// Android's push service is to be asked with: the server's key, and a
/// name for this subscription, the same every time.
pub fn begin() -> Result<Value, ApiError> {
    let unsupported = || ApiError::Refused {
        status: 404,
        code: None,
        message: String::new(),
    };
    let (server, username) = account().ok_or_else(unsupported)?;
    let key = session::with(|session| session.info.as_ref().and_then(|info| info.push.clone()))
        .ok_or_else(unsupported)?;
    let keys = match kept_keys() {
        Some(keys) => keys,
        None => {
            let drawn = Keys::generate().map_err(|e| ApiError::Network(e.to_string()))?;
            let kept = drawn.kept().map_err(|e| ApiError::Network(e.to_string()))?;
            secrets::set(&keys_key(&server, &username), &kept);
            drawn
        }
    };
    // A name of this subscription's alone, from its own keys: the same as
    // long as they are kept, another once the rider turned notifications
    // off and on again. Google's push service gives an address back for a
    // name it knows, a dead one among them (seen on 2026-12-27).
    let own = encoded(keys.public());
    let own = own.get(1..17).unwrap_or_default();
    Ok(json!({ "key": key, "name": format!("{server}#{username}#{own}") }))
}

/// Android's push service gave the phone an address: the server is told,
/// with what to encrypt for it.
pub fn subscribe(client: &Client, token: &str, endpoint: &str) -> Result<Value, ApiError> {
    let keys = kept_keys().ok_or(ApiError::NotRustine)?;
    client.push_subscribe(
        token,
        &NewSubscription {
            endpoint: endpoint.to_string(),
            p256dh: encoded(keys.public()),
            auth: encoded(keys.auth()),
            device: mfa::computer_name(),
        },
    )?;
    // Another address than the one before: that one is no more.
    let before = session::change(|session| session.kept.push.replace(endpoint.to_string()));
    if let Some(before) = before.filter(|before| before != endpoint) {
        let _ = client.push_unsubscribe(token, &Gone { endpoint: before });
    }
    info!("this phone subscribed to notifications");
    Ok(state())
}

/// The rider says no, or signs out: the server forgets the phone, and
/// the phone its keys.
pub fn unsubscribe(client: Option<(&Client, &str)>) -> Value {
    let endpoint = session::change(|session| session.kept.push.take());
    if let (Some((client, token)), Some(endpoint)) = (client, endpoint)
        && let Err(e) = client.push_unsubscribe(token, &Gone { endpoint })
    {
        // Its push service will say it is gone, the next time.
        warn!("notifications: not unsubscribed ({})", e.message());
    }
    if let Some((server, username)) = account() {
        secrets::delete(&keys_key(&server, &username));
    }
    state()
}

/// What a notification says, opened: its words, or nothing for one that
/// does not open (not for this account's keys) or that this app cannot
/// word. `body`: what the push service handed over, in base64.
pub fn open(body: &str) -> Value {
    let Some(keys) = kept_keys() else {
        return Value::Null;
    };
    let opened = base64_bytes(body)
        .and_then(|body| keys.open(&body).ok())
        .and_then(|text| serde_json::from_slice::<Pushed>(&text).ok());
    match opened {
        Some(pushed) => views::pushed(&pushed, &crate::places::kept()),
        None => {
            warn!("a notification that does not open");
            Value::Null
        }
    }
}

/// What Kotlin hands over: base64 as Android writes it, with or without
/// padding, of either alphabet.
fn base64_bytes(text: &str) -> Option<Vec<u8>> {
    let url: String = text
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '+' => '-',
            '/' => '_',
            c => c,
        })
        .collect();
    decoded(&url)
}

#[cfg(test)]
mod tests {
    use rustine_net::social::{Notice, NoticeKind, Rider};

    use super::*;
    use crate::session::tests::fresh;

    fn signed_in() {
        session::change(|session| {
            session.kept.server = Some("https://rustine.example.org".into());
            session.kept.username = Some("lea".into());
            session.info = Some(
                serde_json::from_value(json!({
                    "name": "Essai", "version": "0.99.0", "initialized": true, "push": "BSERVERKEY"
                }))
                .unwrap(),
            );
        });
    }

    #[test]
    fn the_phones_keys_are_drawn_once_and_open_what_is_sealed_for_them() {
        let _alone = fresh();
        // Nobody signed in, or a server that pushes nothing: nothing.
        assert!(begin().is_err());
        signed_in();
        let begun = begin().unwrap();
        assert_eq!(begun["key"], "BSERVERKEY");
        let name = begun["name"].as_str().unwrap().to_string();
        let own = name.strip_prefix("https://rustine.example.org#lea#");
        assert_eq!(own.map(str::len), Some(16), "{name}");
        let keys = kept_keys().expect("keys kept");
        // The same keys the next time, and the same name.
        assert_eq!(begin().unwrap()["name"], name);
        assert_eq!(kept_keys().unwrap().public(), keys.public());

        // What the server seals for them opens, and is worded.
        let pushed = Pushed::Notice {
            notice: Notice {
                id: 3,
                kind: NoticeKind::Asked,
                rider: Rider {
                    username: "tom".into(),
                    display_name: "Tom".into(),
                    country: None,
                },
                ride: None,
                route: None,
                at: 1_797_000_000,
                seen: false,
            },
        };
        let body = rustine_push::seal(
            &serde_json::to_vec(&pushed).unwrap(),
            keys.public(),
            keys.auth(),
        )
        .unwrap();
        use base64::Engine;
        let handed = base64::engine::general_purpose::STANDARD.encode(&body);
        let said = open(&handed);
        assert_eq!(said["channel"], "follows");
        assert!(said["text"].as_str().unwrap().contains("Tom"));
        // Something else, or for other keys: nothing is said.
        assert_eq!(open("bm9uc2Vuc2U="), Value::Null);
        let other = Keys::generate().unwrap();
        let body = rustine_push::seal(b"{}", other.public(), other.auth()).unwrap();
        assert_eq!(
            open(&base64::engine::general_purpose::STANDARD.encode(&body)),
            Value::Null
        );

        // Saying no forgets the keys.
        unsubscribe(None);
        assert!(kept_keys().is_none());
        assert_eq!(state()["on"], false);
        // Said again, it is another subscription, under another name.
        assert_ne!(begin().unwrap()["name"], name);
        unsubscribe(None);
    }
}
