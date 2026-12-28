//! A rider's phone as a remote for their game, as both ends meet it: a
//! game and a phone of one account on the server's channel, and what
//! neither another account nor a stranger gets of it.

use std::net::SocketAddr;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use rustine_net::api::{ServerInfo, Session};
use rustine_net::remote::{Command, Done, Status, Word};
use serde_json::json;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, Message as Frame};

use super::flows::{PASSWORD, SITE, Socket, open_server};
use crate::testutil::parse;

/// Asks for the remote's channel as `role` says, with these headers.
async fn remote(
    addr: SocketAddr,
    role: &str,
    headers: &[(&'static str, &str)],
) -> Result<Socket, WsError> {
    let mut request = format!("ws://{addr}/api/v1/remote/ws{role}")
        .into_client_request()
        .unwrap();
    for (name, value) in headers {
        request.headers_mut().insert(*name, value.parse().unwrap());
    }
    tokio_tungstenite::connect_async(request)
        .await
        .map(|(socket, _)| socket)
}

fn refused(answer: Result<Socket, WsError>) -> u16 {
    match answer {
        Err(WsError::Http(response)) => response.status().as_u16(),
        Err(e) => panic!("not an HTTP refusal: {e}"),
        Ok(_) => panic!("let on the remote"),
    }
}

/// The next word of the server that `wanted` picks.
async fn heard(socket: &mut Socket, wanted: impl Fn(&Word) -> bool) -> Word {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .expect("a word in time")
            .expect("an open connection")
            .expect("a readable frame");
        if let Frame::Text(text) = frame {
            let word: Word = serde_json::from_str(text.as_str()).unwrap();
            if wanted(&word) {
                return word;
            }
        }
    }
}

/// Whether nothing more comes for a moment.
async fn silent(socket: &mut Socket) -> bool {
    loop {
        match tokio::time::timeout(Duration::from_millis(300), socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Frame::Text(_)))) => return false,
            Ok(Some(Ok(_))) => {}
            Ok(_) => return true,
        }
    }
}

async fn say(socket: &mut Socket, word: &Word) {
    let json = serde_json::to_string(word).unwrap();
    socket.send(Frame::text(json)).await.unwrap();
}

#[tokio::test]
async fn a_phone_is_the_remote_of_its_riders_game_and_of_no_other() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).remote);
    let addr = server.listen().await;
    let bearer = |session: &Session| format!("Bearer {}", session.token);

    // A session, and an end that says which it is.
    assert_eq!(refused(remote(addr, "?as=game", &[]).await), 401);
    for wrong in ["", "?as=tv"] {
        let answer = remote(addr, wrong, &[("authorization", &bearer(&lea))]).await;
        assert_eq!(refused(answer), 400, "{wrong}");
    }

    let there = |word: &Word| matches!(word, Word::There { .. });
    let mut game = remote(addr, "?as=game", &[("authorization", &bearer(&lea))])
        .await
        .unwrap();
    assert_eq!(
        heard(&mut game, there).await,
        Word::There {
            game: true,
            phones: 0
        }
    );
    let mut phone = remote(addr, "?as=phone", &[("authorization", &bearer(&lea))])
        .await
        .unwrap();
    assert_eq!(
        heard(&mut phone, there).await,
        Word::There {
            game: true,
            phones: 1
        }
    );
    assert_eq!(
        heard(&mut game, there).await,
        Word::There {
            game: true,
            phones: 1
        }
    );
    // The administrator's phone: an administrator is no nearer a rider's
    // ride than anyone.
    let mut other = remote(addr, "?as=phone", &[("authorization", &bearer(&admin))])
        .await
        .unwrap();
    assert_eq!(
        heard(&mut other, there).await,
        Word::There {
            game: false,
            phones: 1
        }
    );

    // The game says where its ride stands: its phone hears it.
    let status = Status {
        riding: true,
        route: Some("Tour du lac".into()),
        elapsed_s: 125,
        distance_m: 1_240.0,
        speed_mps: 9.5,
        power_w: Some(215),
        camera: "behind".into(),
        cameras: vec!["behind".into(), "drone".into()],
        ..Status::default()
    };
    say(&mut game, &Word::Status(Box::new(status.clone()))).await;
    assert_eq!(
        heard(&mut phone, |_| true).await,
        Word::Status(Box::new(status))
    );
    // The phone asks: the game hears it.
    let ask = Word::Command(Command::Camera {
        view: "drone".into(),
    });
    say(&mut phone, &ask).await;
    assert_eq!(heard(&mut game, |_| true).await, ask);
    say(
        &mut game,
        &Word::Done {
            done: Done::PhotoKept,
        },
    )
    .await;
    assert_eq!(
        heard(&mut phone, |_| true).await,
        Word::Done {
            done: Done::PhotoKept
        }
    );
    // What is no word, and what an end may not say, goes nowhere.
    phone.send(Frame::text("pédale !")).await.unwrap();
    say(&mut phone, &Word::Status(Box::default())).await;
    say(&mut other, &Word::Command(Command::End)).await;
    assert!(silent(&mut game).await);
    assert!(silent(&mut other).await);

    // The game gone, its phone is told.
    game.close(None).await.unwrap();
    assert_eq!(
        heard(&mut phone, there).await,
        Word::There {
            game: false,
            phones: 1
        }
    );
}

#[tokio::test]
async fn a_page_of_another_site_gets_no_remote_with_a_riders_cookie() {
    let server = open_server();
    server.admin().await;
    let login = json!({ "username": "seb", "password": PASSWORD });
    let answer = server
        .request(
            "POST",
            "/api/v1/web/login",
            &[("origin", SITE)],
            Some(login),
        )
        .await;
    let cookie = answer
        .header("set-cookie")
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let addr = server.listen().await;
    let elsewhere = [
        ("cookie", cookie.as_str()),
        ("origin", "https://evil.example.org"),
    ];
    assert_eq!(refused(remote(addr, "?as=phone", &elsewhere).await), 403);
    assert_eq!(
        refused(remote(addr, "?as=phone", &[("cookie", cookie.as_str())]).await),
        403
    );
    let ours = [("cookie", cookie.as_str()), ("origin", SITE)];
    let mut phone = remote(addr, "?as=phone", &ours).await.unwrap();
    assert!(matches!(
        heard(&mut phone, |_| true).await,
        Word::There { .. }
    ));
}

/// A game that says ten seconds of its ride at once (a network that
/// stalled, a game up to 0.102 on Windows) keeps its seat.
#[tokio::test]
async fn a_game_that_catches_up_keeps_its_seat() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let addr = server.listen().await;
    let bearer = format!("Bearer {}", lea.token);
    let headers = [("authorization", bearer.as_str())];
    let mut game = remote(addr, "?as=game", &headers).await.unwrap();
    let mut phone = remote(addr, "?as=phone", &headers).await.unwrap();
    let together = |word: &Word| {
        *word
            == Word::There {
                game: true,
                phones: 1,
            }
    };
    heard(&mut game, together).await;
    let at = |elapsed_s| {
        Word::Status(Box::new(Status {
            riding: true,
            elapsed_s,
            ..Status::default()
        }))
    };
    for k in 0..60 {
        say(&mut game, &at(k)).await;
    }
    // Some of it was let go, not the game: a second later it is heard.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    say(&mut game, &at(1000)).await;
    heard(&mut phone, |word| *word == at(1000)).await;
}
