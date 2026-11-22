//! What happens to an account that its owner is to know of: noted in its
//! journal, some of it mailed to them at once, nothing secret in either.

use axum::http::StatusCode;
use rustine_net::api::Session;
use rustine_net::security::{Actor, Event, EventKind};
use serde_json::json;

use super::flows::{PASSWORD, open_server, token_of};
use crate::testutil::{TestServer, parse};

const PEER: &str = "203.0.113.9";

async fn journal(server: &TestServer, session: &Session) -> Vec<Event> {
    let (status, events) = server
        .call("GET", "/me/security", Some(&session.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    parse(events)
}

fn kinds(events: &[Event]) -> Vec<EventKind> {
    events.iter().map(|event| event.kind).collect()
}

#[tokio::test]
async fn a_password_changed_or_reset_is_noted_and_mailed() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    assert!(journal(&server, &lea).await.is_empty());
    let (status, _) = server.call("GET", "/me/security", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let new = "another long password";
    let (status, _) = server
        .call(
            "POST",
            "/me/password",
            Some(&lea.token),
            Some(json!({ "current": PASSWORD, "new": new })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let events = journal(&server, &lea).await;
    assert_eq!(kinds(&events), [EventKind::PasswordChanged]);
    assert_eq!(
        (events[0].by, events[0].ip.as_deref()),
        (Actor::Owner, Some(PEER))
    );
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(
        mails[0]
            .body
            .contains("https://rustine.example.org/fr/reset\n")
    );
    assert!(
        mails[0]
            .body
            .contains("https://rustine.example.org/fr/compte")
    );
    for text in [&mails[0].subject, &mails[0].body, &mails[0].html] {
        assert!(!text.contains(new) && !text.contains(PASSWORD));
    }

    // Forgotten, then chosen again from the link.
    let body = json!({ "email": "lea@example.org" });
    server
        .call("POST", "/password/forgot", None, Some(body))
        .await;
    let token = token_of(&server.new_mails()[0]);
    let body = json!({ "token": token, "password": PASSWORD });
    let (status, _) = server
        .call("POST", "/password/reset", None, Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert!(!mails[0].body.contains(&token));
    let (status, session) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    let lea: Session = parse(session);
    assert_eq!(
        kinds(&journal(&server, &lea).await),
        [EventKind::PasswordReset, EventKind::PasswordChanged]
    );
}

#[tokio::test]
async fn a_new_address_is_told_to_the_one_it_replaces() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let body = json!({ "password": PASSWORD, "email": "lea@new.example.org" });
    let (status, _) = server
        .call("POST", "/me/email", Some(&lea.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let token = token_of(&server.new_mails()[0]);
    let (status, _) = server
        .call(
            "POST",
            "/email/verify",
            None,
            Some(json!({ "token": token })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(mails[0].body.contains("lea@new.example.org"));
    assert_eq!(
        kinds(&journal(&server, &lea).await),
        [EventKind::EmailChanged]
    );
}

#[tokio::test]
async fn many_wrong_passwords_are_told_once_and_lock_nobody_out() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    for _ in 0..19 {
        let (status, _) = server.login("lea", "not her password").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    assert!(server.new_mails().is_empty());
    let (status, _) = server.login("lea", "not her password").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    let events = journal(&server, &lea).await;
    assert_eq!(kinds(&events), [EventKind::FailedLogins]);
    assert_eq!(
        (events[0].by, events[0].ip.as_deref()),
        (Actor::Server, Some(PEER))
    );

    // She still logs in; more wrong ones are not told again.
    let (status, _) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    for _ in 0..3 {
        server.login("lea", "not her password").await;
    }
    assert!(server.new_mails().is_empty());
    assert_eq!(journal(&server, &lea).await.len(), 1);
    // A name that is nobody's tells nobody.
    for _ in 0..3 {
        let (status, _) = server.login("nobody", "whatever it is").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    assert!(server.new_mails().is_empty());
}

#[tokio::test]
async fn what_an_administrator_does_is_noted_with_their_name() {
    let server = open_server();
    let admin = server.admin().await;
    server.player(&admin, "lea").await;
    let id = server.id_of(&admin, "lea").await;
    for action in ["disable", "enable"] {
        let (status, _) = server
            .call(
                "POST",
                &format!("/admin/users/{id}/{action}"),
                Some(&admin.token),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }
    let (_, session) = server.login("lea", PASSWORD).await;
    let events = journal(&server, &parse(session)).await;
    assert_eq!(kinds(&events), [EventKind::Enabled, EventKind::Disabled]);
    for event in &events {
        assert_eq!(
            (event.by, event.by_name.as_deref(), event.ip.as_deref()),
            (Actor::Administrator, Some("seb"), None)
        );
    }
    // The journal is told, not the mailbox.
    assert!(server.new_mails().is_empty());
}
