//! Notifications pushed to a rider's phone, as the phone and its push
//! service meet them: a phone subscribes, something happens, and what the
//! push service is handed opens on that phone alone and says what
//! happened.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::{Arc, Mutex};

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use axum::http::StatusCode;
use rustine_net::api::{Registration, ServerInfo, Session};
use rustine_net::push::{PushSettings, Pushed};
use rustine_net::social::NoticeKind;
use rustine_push::{Keys, decoded, encoded};
use serde_json::{Value, json};

use super::flows::{SITE, heard, ride_on, say};
use crate::db;
use crate::state::Settings;
use crate::testutil::{TestServer, parse};

/// What a push service was handed.
pub(super) struct Handed {
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

/// A push service of the tests' own: it keeps what it is handed, and
/// knows no subscription whose address says `gone`.
pub(super) struct Service {
    addr: SocketAddr,
    handed: Arc<Mutex<Vec<Handed>>>,
}

impl Service {
    pub(super) fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handed = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&handed);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut request = Vec::new();
                let mut chunk = [0u8; 8192];
                let (head_len, length) = loop {
                    let Ok(n) = stream.read(&mut chunk) else {
                        break (0, 0);
                    };
                    if n == 0 {
                        break (0, 0);
                    }
                    request.extend_from_slice(&chunk[..n]);
                    if let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&request[..end]).to_lowercase();
                        let length = head
                            .lines()
                            .find_map(|line| line.strip_prefix("content-length:"))
                            .and_then(|n| n.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        break (end + 4, length);
                    }
                };
                while head_len > 0 && request.len() < head_len + length {
                    let Ok(n) = stream.read(&mut chunk) else {
                        break;
                    };
                    if n == 0 {
                        break;
                    }
                    request.extend_from_slice(&chunk[..n]);
                }
                if head_len == 0 {
                    continue;
                }
                let head = String::from_utf8_lossy(&request[..head_len]).to_string();
                let mut lines = head.lines();
                let path = lines
                    .next()
                    .and_then(|line| line.split(' ').nth(1))
                    .unwrap_or_default()
                    .to_string();
                let headers = lines
                    .filter_map(|line| line.split_once(':'))
                    .map(|(name, value)| (name.to_lowercase(), value.trim().to_string()))
                    .collect();
                let status = if path.contains("gone") {
                    "410 Gone"
                } else {
                    "201 Created"
                };
                kept.lock().unwrap().push(Handed {
                    path,
                    headers,
                    body: request[head_len..].to_vec(),
                });
                let _ = stream.write_all(
                    format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                        .as_bytes(),
                );
            }
        });
        Self { addr, handed }
    }

    /// What it was handed since the last look.
    pub(super) fn handed(&self) -> Vec<Handed> {
        std::mem::take(&mut *self.handed.lock().unwrap())
    }
}

/// A server that pushes, to this push service.
pub(super) fn pushing(service: &Service) -> TestServer {
    TestServer::with(Settings {
        name: "Test".into(),
        public_url: Some(SITE.into()),
        registration: Registration::Approval,
        push_contact: Some("mailto:rustine@example.org".into()),
        push_via: Some(format!("http://{}", service.addr)),
        ..Settings::default()
    })
}

/// A phone: its keys, and what it gives a server to subscribe.
pub(super) struct Phone {
    keys: Keys,
    endpoint: String,
}

impl Phone {
    pub(super) fn new(token: &str) -> Self {
        Self {
            keys: Keys::generate().unwrap(),
            endpoint: format!("https://fcm.googleapis.com/fcm/send/{token}"),
        }
    }

    pub(super) fn subscription(&self) -> Value {
        json!({
            "endpoint": self.endpoint,
            "p256dh": encoded(self.keys.public()),
            "auth": encoded(self.keys.auth()),
            "device": "Pixel 8",
        })
    }

    pub(super) fn opens(&self, handed: &Handed) -> Pushed {
        let text = self
            .keys
            .open(&handed.body)
            .expect("a message for this phone");
        serde_json::from_slice(&text).unwrap()
    }
}

/// Pushes what is to be, as the server does every few seconds; enough
/// looks for who started riding to be looked for.
pub(super) async fn push(server: &TestServer) -> usize {
    let mut taken = 0;
    for _ in 0..4 {
        let state = server.state.clone();
        let now = db::now();
        taken += tokio::task::spawn_blocking(move || crate::push::run(&state, now - 1000, now))
            .await
            .unwrap()
            .unwrap();
    }
    taken
}

pub(super) async fn follow(server: &TestServer, follower: &Session, followed: &Session) {
    let them = &followed.user.username;
    let us = &follower.user.username;
    let (status, _) = server
        .call(
            "PUT",
            &format!("/social/following/{them}"),
            Some(&follower.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .call(
            "PUT",
            &format!("/social/followers/{us}"),
            Some(&followed.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_phone_is_told_what_its_rider_is_told_of_and_nobody_else_reads_it() {
    let service = Service::start();
    let server = pushing(&service);
    let seb = server.admin().await;
    let lea = server.player(&seb, "lea").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    let key = parse::<ServerInfo>(info).push.expect("the server's key");

    // Nothing is pushed to who subscribed no phone.
    let (status, _) = server
        .call("PUT", "/social/following/lea", Some(&seb.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(push(&server).await, 0);
    assert!(service.handed().is_empty());

    // Léa's phone subscribes: told of nothing that happened before.
    let phone = Phone::new("PHONE-LEA");
    let (status, _) = server
        .call(
            "PUT",
            "/me/push/subscription",
            Some(&lea.token),
            Some(phone.subscription()),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, settings) = server.call("GET", "/me/push", Some(&lea.token), None).await;
    let settings: PushSettings = parse(settings);
    assert!(settings.follows && settings.bravos && settings.firsts && settings.riding);
    assert_eq!(settings.phones, 1);
    assert_eq!(push(&server).await, 0);

    // Tom asks to follow her: her phone is told, once.
    let tom = server.player(&seb, "tom").await;
    let (status, _) = server
        .call("PUT", "/social/following/lea", Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(push(&server).await, 1);
    let handed = service.handed();
    assert_eq!(handed.len(), 1);
    assert_eq!(handed[0].path, "/fcm/send/PHONE-LEA");
    assert_eq!(handed[0].headers["content-encoding"], "aes128gcm");
    assert_eq!(handed[0].headers["ttl"], "86400");
    assert_eq!(handed[0].headers["urgency"], "normal");
    let Pushed::Notice { notice } = phone.opens(&handed[0]) else {
        panic!("not a notice");
    };
    assert_eq!(notice.kind, NoticeKind::Asked);
    assert_eq!(notice.rider.username, "tom");
    // What the push service carries says nothing it can read: no name.
    assert!(!String::from_utf8_lossy(&handed[0].body).contains("tom"));
    // Another phone's keys open nothing of it.
    assert!(Phone::new("OTHER").keys.open(&handed[0].body).is_err());
    // Signed as the server the phone subscribed to, for that service.
    let (token, said_key) = handed[0].headers["authorization"]
        .strip_prefix("vapid t=")
        .and_then(|rest| rest.split_once(", k="))
        .expect("a VAPID header");
    assert_eq!(said_key, key);
    let parts: Vec<&str> = token.split('.').collect();
    let claims: Value = serde_json::from_slice(&decoded(parts[1]).unwrap()).unwrap();
    assert_eq!(claims["aud"], "https://fcm.googleapis.com");
    assert_eq!(claims["sub"], "mailto:rustine@example.org");
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, decoded(&key).unwrap())
        .verify(
            format!("{}.{}", parts[0], parts[1]).as_bytes(),
            &decoded(parts[2]).unwrap(),
        )
        .unwrap();
    assert_eq!(push(&server).await, 0);

    // A kind she turned off is not pushed, and stays unpushed for good.
    let (status, settings) = server
        .call(
            "PUT",
            "/me/push",
            Some(&lea.token),
            Some(json!({ "follows": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!parse::<PushSettings>(settings).follows);
    let zoe = server.player(&seb, "zoe").await;
    server
        .call("PUT", "/social/following/lea", Some(&zoe.token), None)
        .await;
    assert_eq!(push(&server).await, 0);
    server
        .call(
            "PUT",
            "/me/push",
            Some(&lea.token),
            Some(json!({ "follows": true })),
        )
        .await;
    assert_eq!(push(&server).await, 0);
    assert!(service.handed().is_empty());

    // What she saw in the game first is not pushed.
    let ines = server.player(&seb, "ines").await;
    server
        .call("PUT", "/social/following/lea", Some(&ines.token), None)
        .await;
    let (status, _) = server
        .call("POST", "/social/notices/seen", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(push(&server).await, 0);
}

#[tokio::test]
async fn a_follower_is_told_who_starts_riding() {
    let service = Service::start();
    let server = pushing(&service);
    let seb = server.admin().await;
    let lea = server.player(&seb, "lea").await;
    let tom = server.player(&seb, "tom").await;
    follow(&server, &seb, &lea).await;
    let phone = Phone::new("PHONE-SEB");
    server
        .call(
            "PUT",
            "/me/push/subscription",
            Some(&seb.token),
            Some(phone.subscription()),
        )
        .await;
    // What following came to is told first.
    push(&server).await;
    service.handed();

    // Léa gets on the track, and Tom, whom Seb does not follow.
    let addr = server.listen().await;
    let bearer = |session: &Session| format!("Bearer {}", session.token);
    let mut lea_socket = ride_on(addr, "", &[("authorization", &bearer(&lea))])
        .await
        .unwrap();
    heard(&mut lea_socket, |_| true).await;
    say(&mut lea_socket, 420.0).await;
    let mut tom_socket = ride_on(addr, "", &[("authorization", &bearer(&tom))])
        .await
        .unwrap();
    heard(&mut tom_socket, |_| true).await;
    say(&mut tom_socket, 10.0).await;
    // Once the server took their word.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    assert_eq!(push(&server).await, 1);
    let handed = service.handed();
    assert_eq!(handed.len(), 1);
    assert_eq!(handed[0].headers["urgency"], "high");
    assert_eq!(handed[0].headers["ttl"], "600");
    let Pushed::Riding { riding } = phone.opens(&handed[0]) else {
        panic!("not who rides");
    };
    assert_eq!(riding.rider.username, "lea");
    assert_eq!(riding.room, None);
    // Still riding: told once.
    assert_eq!(push(&server).await, 0);
    // He would rather not hear of it.
    server
        .call(
            "PUT",
            "/me/push",
            Some(&seb.token),
            Some(json!({ "riding": false })),
        )
        .await;
    drop(lea_socket);
}

#[tokio::test]
async fn a_subscription_is_checked_kept_for_its_rider_and_forgotten_once_gone() {
    let service = Service::start();
    let server = pushing(&service);
    let seb = server.admin().await;
    let lea = server.player(&seb, "lea").await;
    let phone = Phone::new("gone-PHONE");

    // An address that is no push service's, keys that are none: refused.
    let mut elsewhere = phone.subscription();
    elsewhere["endpoint"] = json!("https://evil.example.org/fcm/send/abc");
    let mut local = phone.subscription();
    local["endpoint"] = json!(format!("http://{}/fcm/send/abc", service.addr));
    let mut short = phone.subscription();
    short["p256dh"] = json!(encoded(&[4; 32]));
    let mut no_secret = phone.subscription();
    no_secret["auth"] = json!("");
    for wrong in [elsewhere, local, short, no_secret] {
        let (status, _) = server
            .call(
                "PUT",
                "/me/push/subscription",
                Some(&lea.token),
                Some(wrong),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = server
        .call(
            "PUT",
            "/me/push/subscription",
            None,
            Some(phone.subscription()),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Subscribed twice, it is one phone.
    for _ in 0..2 {
        let (status, _) = server
            .call(
                "PUT",
                "/me/push/subscription",
                Some(&lea.token),
                Some(phone.subscription()),
            )
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let phones = |settings: Value| parse::<PushSettings>(settings).phones;
    let (_, settings) = server.call("GET", "/me/push", Some(&lea.token), None).await;
    assert_eq!(phones(settings), 1);

    // Its push service knows it no more: forgotten at the first try.
    server
        .call("PUT", "/social/following/lea", Some(&seb.token), None)
        .await;
    assert_eq!(push(&server).await, 0);
    assert_eq!(service.handed().len(), 1);
    let (_, settings) = server.call("GET", "/me/push", Some(&lea.token), None).await;
    assert_eq!(phones(settings), 0);

    // A phone unsubscribes itself; an account gone takes its phones along.
    let other = Phone::new("PHONE-2");
    server
        .call(
            "PUT",
            "/me/push/subscription",
            Some(&lea.token),
            Some(other.subscription()),
        )
        .await;
    let (status, _) = server
        .call(
            "POST",
            "/me/push/unsubscribe",
            Some(&lea.token),
            Some(json!({ "endpoint": other.endpoint })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, settings) = server.call("GET", "/me/push", Some(&lea.token), None).await;
    assert_eq!(phones(settings), 0);
}

#[tokio::test]
async fn a_server_with_nobody_to_answer_for_them_pushes_nothing() {
    let server = TestServer::with(Settings {
        name: "Test".into(),
        registration: Registration::Approval,
        ..Settings::default()
    });
    let seb = server.admin().await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert_eq!(parse::<ServerInfo>(info).push, None);
    let (status, _) = server.call("GET", "/me/push", Some(&seb.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let phone = Phone::new("PHONE");
    let (status, _) = server
        .call(
            "PUT",
            "/me/push/subscription",
            Some(&seb.token),
            Some(phone.subscription()),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
