//! A rider's profile as a player and an administrator meet it: names
//! said when asking for the account, the name others see made of them and
//! chosen again once a month, where they ride, their page at Strava,
//! their picture kept without what it says of itself, their card.

use axum::http::StatusCode;
use rustine_net::api::{AdminUser, ErrorCode, Session, UserInfo};
use rustine_net::social::RiderCard;
use serde_json::{Value, json};

use super::flows::{PASSWORD, code, open_server, token_of};
use crate::testutil::{TestServer, parse};

/// A PNG chunk of `kind` holding `data` (its CRC is not checked).
fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut chunk = (data.len() as u32).to_be_bytes().to_vec();
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    chunk.extend_from_slice(&[0; 4]);
    chunk
}

/// A PNG `width` by `height`, with a chunk of text that says where it
/// was taken.
fn png(width: u32, height: u32) -> (Vec<u8>, Vec<u8>) {
    let mut header = width.to_be_bytes().to_vec();
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut kept = b"\x89PNG\r\n\x1a\n".to_vec();
    kept.extend(chunk(b"IHDR", &header));
    let mut sent = kept.clone();
    sent.extend(chunk(b"tEXt", b"GPS\x0048.85,2.35"));
    for part in [chunk(b"IDAT", &[1, 2, 3]), chunk(b"IEND", &[])] {
        kept.extend_from_slice(&part);
        sent.extend(part);
    }
    (sent, kept)
}

impl TestServer {
    async fn me(&self, who: &Session) -> UserInfo {
        let (status, me) = self.call("GET", "/me", Some(&who.token), None).await;
        assert_eq!(status, StatusCode::OK);
        parse(me)
    }

    async fn profile(&self, who: &Session, change: Value) -> (StatusCode, Value) {
        self.call("PUT", "/me/profile", Some(&who.token), Some(change))
            .await
    }
}

#[tokio::test]
async fn a_rider_says_who_they_are_and_members_see_what_they_may() {
    let server = open_server();
    let admin = server.admin().await;
    // Léa says her names when she asks for her account: others see
    // "Léa M.".
    let body = json!({ "username": "lea", "password": PASSWORD, "email": "lea@example.org",
                       "first_name": " Léa ", "last_name": "martin" });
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
    let me = server.me(&lea).await;
    assert_eq!(me.display_name, "Léa M.");
    assert_eq!(
        (me.first_name.as_deref(), me.last_name.as_deref()),
        (Some("Léa"), Some("martin"))
    );
    assert_eq!(
        me.rename_from, None,
        "a name made for her is not one chosen"
    );
    // The administrators read her names.
    let (_, users) = server
        .call("GET", "/admin/users", Some(&admin.token), None)
        .await;
    let users: Vec<AdminUser> = parse(users);
    let listed = users.iter().find(|u| u.username == "lea").unwrap();
    assert_eq!(listed.last_name.as_deref(), Some("martin"));

    // Where she rides, her page at Strava as she pasted it, her language.
    let (status, me) = server
        .profile(
            &lea,
            json!({ "region": "Vexin", "strava_url": "strava.com/athletes/42/", "lang": "de" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let me: UserInfo = parse(me);
    assert_eq!(me.region.as_deref(), Some("Vexin"));
    assert_eq!(
        me.strava_url.as_deref(),
        Some("https://www.strava.com/athletes/42")
    );
    assert_eq!(me.lang.as_deref(), Some("de"));
    // Not a page of Strava's, nor names cut in half: nothing changes.
    for wrong in [
        json!({ "strava_url": "https://evil.example/athletes/42", "region": "Ailleurs" }),
        json!({ "first_name": "Léa" }),
    ] {
        let (status, err) = server.profile(&lea, wrong).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(err), Some(ErrorCode::InvalidProfile));
    }
    assert_eq!(server.me(&lea).await.region.as_deref(), Some("Vexin"));

    // Her display name: chosen once, then not again for a month.
    let (status, _) = server
        .profile(&lea, json!({ "display_name": "Léa du Vexin" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let me = server.me(&lea).await;
    assert_eq!(me.display_name, "Léa du Vexin");
    assert!(me.rename_from.is_some());
    let (status, err) = server.profile(&lea, json!({ "display_name": "Léa" })).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::TooSoon));
    // The same name again is no change.
    let (status, _) = server
        .profile(
            &lea,
            json!({ "display_name": "Léa du Vexin", "region": "" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(server.me(&lea).await.region, None);

    // An older account, named by its user name, takes one made of the
    // names it gives.
    server.new_mails();
    let tom = server.player(&admin, "tom").await;
    server
        .profile(&tom, json!({ "first_name": "Tom", "last_name": "Durand" }))
        .await;
    assert_eq!(server.me(&tom).await.display_name, "Tom D.");

    // Her picture: kept without what it said of where it was taken.
    let (sent, kept) = png(64, 64);
    let answer = server.send("PUT", "/me/avatar", &lea.token, sent).await;
    assert_eq!(answer.status, StatusCode::OK);
    let me: UserInfo = serde_json::from_slice(&answer.body).unwrap();
    assert!(me.avatar.is_some());
    let got = server
        .send("GET", "/riders/lea/avatar", &tom.token, Vec::new())
        .await;
    assert_eq!(got.status, StatusCode::OK);
    assert_eq!(got.body, kept);
    for wrong in [png(64, 48).0, png(1024, 1024).0, b"GIF89a".to_vec()] {
        let refused = server.send("PUT", "/me/avatar", &lea.token, wrong).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    }

    // Her card, for a member.
    let (status, card) = server
        .call("GET", "/riders/lea", Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let card: RiderCard = parse(card);
    assert_eq!(card.rider.display_name, "Léa du Vexin");
    assert_eq!(
        card.strava_url.as_deref(),
        Some("https://www.strava.com/athletes/42")
    );
    assert!(card.avatar.is_some());
    let (status, _) = server.call("GET", "/riders/lea", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .call("GET", "/riders/nobody", Some(&tom.token), None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // An administrator takes a picture away.
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/users/{id}/avatar"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let gone = server
        .send("GET", "/riders/lea/avatar", &tom.token, Vec::new())
        .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}
