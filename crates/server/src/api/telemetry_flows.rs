//! What players let their game tell, as a player and an administrator
//! meet it: consented at registration or later, kept only as far as it
//! is, erased when taken back.

use axum::http::StatusCode;
use rustine_net::api::{ErrorCode, ServerInfo, Session};
use rustine_net::telemetry::{Consent, Kept};
use serde_json::{Value, json};

use super::flows::{PASSWORD, code, open_server, token_of};
use crate::testutil::{TestServer, parse};

const COMPUTER: &str = "0123456789abcdef";

/// A report that says everything a game knows.
fn everything(menus_s: u32) -> Value {
    json!({
        "computer": COMPUTER,
        "version": "0.49.0",
        "system": {
            "os": "Windows", "os_version": "10.0.26100", "cpu": "AMD Ryzen 7 5700U", "threads": 16,
            "ram_mb": 32768, "gpu": "NVIDIA GeForce RTX 5080 Laptop GPU", "gpu_vendor": "NVIDIA",
            "graphics_api": "Vulkan 1.4", "screen": "2560×1600 @ 120 Hz", "fps": 118.5
        },
        "devices": [
            { "kind": "trainer", "name": "KICKR CORE 7519", "manufacturer": "Wahoo Fitness",
              "firmware": "1.5.36", "protocol": "zwift" },
            { "kind": "controller", "name": "Zwift Ride", "firmware": "1.2.0" }
        ],
        "usage": { "menus_s": menus_s, "riding_s": 3600, "rides": 1,
                   "settings": { "video.mode": "full", "trainer.difficulty": "50" } }
    })
}

impl TestServer {
    async fn kept(&self, admin: &Session) -> Vec<Kept> {
        let (status, kept) = self
            .call("GET", "/admin/telemetry", Some(&admin.token), None)
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(kept)
    }

    async fn tell(&self, who: &Session, report: Value) -> StatusCode {
        self.call("POST", "/telemetry", Some(&who.token), Some(report))
            .await
            .0
    }

    async fn consent(&self, who: &Session, consent: Value) -> Consent {
        let (status, consent) = self
            .call("PUT", "/me/telemetry", Some(&who.token), Some(consent))
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(consent)
    }
}

#[tokio::test]
async fn only_what_a_player_consents_to_is_kept_and_it_goes_when_taken_back() {
    let server = open_server();
    let admin = server.admin().await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).telemetry);

    // Léa consents to her devices and her computer when she asks for her
    // account.
    let body = json!({ "username": "lea", "password": PASSWORD, "email": "lea@example.org",
                       "telemetry": { "devices": true, "system": true } });
    let (status, _) = server.call("POST", "/register", None, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
    let token = token_of(&server.new_mails()[0]);
    server
        .call(
            "POST",
            "/email/verify",
            None,
            Some(json!({ "token": token })),
        )
        .await;
    let id = server.id_of(&admin, "lea").await;
    server
        .call(
            "POST",
            &format!("/admin/users/{id}/approve"),
            Some(&admin.token),
            None,
        )
        .await;
    let (_, lea) = server.login("lea", PASSWORD).await;
    let lea: Session = parse(lea);
    let (_, consent) = server
        .call("GET", "/me/telemetry", Some(&lea.token), None)
        .await;
    assert_eq!(
        parse::<Consent>(consent),
        Consent {
            devices: true,
            usage: false,
            system: true
        }
    );

    // A report that says everything: what she did not consent to is not
    // kept.
    assert_eq!(
        server.tell(&lea, everything(60)).await,
        StatusCode::NO_CONTENT
    );
    let kept = server.kept(&admin).await;
    assert_eq!(kept.len(), 1);
    let computer = &kept[0];
    assert_eq!(computer.rider.username, "lea");
    assert_eq!(computer.computer, COMPUTER);
    let system = computer.system.as_ref().unwrap();
    assert_eq!((system.ram_mb, system.fps), (32768, Some(118.5)));
    assert_eq!(computer.devices[0].firmware.as_deref(), Some("1.5.36"));
    assert_eq!(computer.usage, None);

    // Now her time too: it adds up, report after report.
    server
        .consent(
            &lea,
            json!({ "devices": true, "usage": true, "system": true }),
        )
        .await;
    server.tell(&lea, everything(60)).await;
    server.tell(&lea, everything(30)).await;
    let usage = server.kept(&admin).await[0].usage.clone().unwrap();
    assert_eq!((usage.menus_s, usage.riding_s, usage.rides), (90, 7200, 2));
    assert_eq!(usage.settings["trainer.difficulty"], "50");

    // A kind taken back is erased; all of them, and nothing is left.
    let consent = server
        .consent(&lea, json!({ "usage": true, "system": true }))
        .await;
    assert!(!consent.devices);
    assert!(server.kept(&admin).await[0].devices.is_empty());
    server.tell(&lea, everything(10)).await;
    assert!(server.kept(&admin).await[0].devices.is_empty());
    server.consent(&lea, json!({})).await;
    assert!(server.kept(&admin).await.is_empty());
    assert_eq!(
        server.tell(&lea, everything(10)).await,
        StatusCode::NO_CONTENT
    );
    assert!(server.kept(&admin).await.is_empty());

    // Only an administrator reads it; a computer is named as games name
    // it.
    let (status, _) = server
        .call("GET", "/admin/telemetry", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let mut wrong = everything(1);
    wrong["computer"] = json!("my laptop");
    let (status, err) = server
        .call("POST", "/telemetry", Some(&lea.token), Some(wrong))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidReport));
}

#[tokio::test]
async fn a_player_who_said_nothing_tells_nothing() {
    let server = open_server();
    let admin = server.admin().await;
    let tom = server.player(&admin, "tom").await;
    let (_, consent) = server
        .call("GET", "/me/telemetry", Some(&tom.token), None)
        .await;
    assert!(!parse::<Consent>(consent).any());
    assert_eq!(
        server.tell(&tom, everything(60)).await,
        StatusCode::NO_CONTENT
    );
    assert!(server.kept(&admin).await.is_empty());
    // An account that goes takes what was kept along.
    server
        .consent(
            &tom,
            json!({ "devices": true, "usage": true, "system": true }),
        )
        .await;
    server.tell(&tom, everything(60)).await;
    assert_eq!(server.kept(&admin).await.len(), 1);
    let id = server.id_of(&admin, "tom").await;
    server
        .call(
            "DELETE",
            &format!("/admin/users/{id}"),
            Some(&admin.token),
            None,
        )
        .await;
    assert!(server.kept(&admin).await.is_empty());
}
