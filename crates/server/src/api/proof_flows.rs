//! Passwords the server never sees (`rustine_net::proof`), as players meet
//! them: an account made with its keys, an older account given its keys at
//! a sign-in, older games told to update, the keys changed or reset, and a
//! second factor that has to be given before keys are taken.
//!
//! The server cannot tell a proof from any other 43 characters: these tests
//! send made-up ones, as a game would send what it stretched.

use axum::http::StatusCode;
use rustine_net::api::{ErrorCode, Session};
use rustine_net::mfa::SignedIn;
use rustine_net::proof::{Costs, Kdf, NewPassword, PROOF_CHARS, SALT_CHARS};
use rustine_net::security::{Event, EventKind};
use serde_json::{Value, json};

use super::flows::{PASSWORD, SITE, code, open_server, token_of};
use crate::testutil::{TestServer, parse};

/// A made-up proof, as a game would send what it stretched from a
/// password.
pub(super) fn proof(of: char) -> String {
    of.to_string().repeat(PROOF_CHARS)
}

pub(super) fn keys(of: char) -> NewPassword {
    NewPassword {
        costs: Costs::V1,
        salt: of.to_string().repeat(SALT_CHARS),
        proof: proof(of),
    }
}

pub(super) async fn kdf(server: &TestServer, name: &str) -> Kdf {
    let (status, kdf) = server
        .call(
            "POST",
            "/sign-in/kdf",
            None,
            Some(json!({ "username": name })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    parse(kdf)
}

async fn sign_in(server: &TestServer, body: Value) -> (StatusCode, Value) {
    server.call("POST", "/sign-in", None, Some(body)).await
}

fn session_of(answer: Value) -> Session {
    match parse::<SignedIn>(answer) {
        SignedIn::Session(session) => *session,
        other => panic!("not signed in: {other:?}"),
    }
}

async fn journal(server: &TestServer, session: &Session) -> Vec<EventKind> {
    let (_, events) = server
        .call("GET", "/me/security", Some(&session.token), None)
        .await;
    parse::<Vec<Event>>(events).iter().map(|e| e.kind).collect()
}

/// The administrator, made with keys from the start.
pub(super) async fn admin_with_keys(server: &TestServer) -> Session {
    let body = json!({ "code": server.code, "username": "seb", "new_password": keys('s'), "email": "seb@example.org" });
    let (status, session) = server.call("POST", "/setup", None, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
    parse(session)
}

#[tokio::test]
async fn an_account_made_with_its_keys_takes_only_proofs() {
    let server = open_server();
    let admin = admin_with_keys(&server).await;

    // Asked for from the website or a recent game: keys, no password.
    let body = json!({ "username": "lea", "new_password": keys('l'), "email": "lea@example.org" });
    let (status, _) = server.call("POST", "/register", None, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
    let token = token_of(&server.new_mails()[0]);
    let body = json!({ "token": token });
    let (status, _) = server.call("POST", "/email/verify", None, Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    let id = server.id_of(&admin, "lea").await;
    let path = format!("/admin/users/{id}/approve");
    let (status, _) = server.call("POST", &path, Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::OK);

    // Its salt and costs, as it was made with them.
    let lea = kdf(&server, "lea").await;
    assert_eq!(lea.salt, "l".repeat(SALT_CHARS));
    assert_eq!(lea.costs, Costs::V1);
    assert!(!lea.legacy);

    // Its proof signs in; another, or a password, does not.
    let (status, answer) =
        sign_in(&server, json!({ "username": "lea", "proof": proof('l') })).await;
    assert_eq!(status, StatusCode::OK);
    let session = session_of(answer);
    let (status, _) = sign_in(&server, json!({ "username": "lea", "proof": proof('x') })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // A game before proofs is told to update, not that the password is
    // wrong.
    let (status, answer) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(answer), Some(ErrorCode::UpdateRequired));
    let (status, answer) =
        sign_in(&server, json!({ "username": "lea", "password": PASSWORD })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(answer), Some(ErrorCode::UpdateRequired));

    // The website logs in with the proof too.
    let login = json!({ "username": "lea", "proof": proof('l') });
    let answer = server
        .request(
            "POST",
            "/api/v1/web/login",
            &[("origin", SITE)],
            Some(login),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);

    // So does the administrator.
    let (status, _) = sign_in(&server, json!({ "username": "seb", "proof": proof('s') })).await;
    assert_eq!(status, StatusCode::OK);

    // What asks the password again takes the proof.
    let body = json!({ "email": "lea2@example.org", "proof": proof('x') });
    let (status, _) = server
        .call("POST", "/me/email", Some(&session.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let body = json!({ "email": "lea2@example.org", "proof": proof('l') });
    let (status, _) = server
        .call("POST", "/me/email", Some(&session.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn an_older_account_gets_its_keys_at_a_sign_in() {
    let server = open_server();
    let admin = server.admin().await;
    let older = server.player(&admin, "lea").await;

    // Its password still: the game is to send it, with keys.
    let lea = kdf(&server, "lea").await;
    assert!(lea.legacy);
    assert!(Costs::V1 == lea.costs && lea.salt.len() == SALT_CHARS);
    // A name that is no account has a salt of its own, the same each time.
    let nobody = kdf(&server, "nobody").await;
    assert!(!nobody.legacy);
    assert_eq!(nobody, kdf(&server, "nobody").await);
    assert_ne!(nobody.salt, kdf(&server, "nobody2").await.salt);

    // Keys that are none are refused, the account left as it was.
    let mut weak = keys('l');
    weak.costs.memory_kib = 1024;
    let body = json!({ "username": "lea", "password": PASSWORD, "migrate": weak });
    let (status, answer) = sign_in(&server, body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(answer), Some(ErrorCode::InvalidPassword));
    assert!(kdf(&server, "lea").await.legacy);
    // With the wrong password, nothing is taken either.
    let body = json!({ "username": "lea", "password": "not the password", "migrate": keys('l') });
    let (status, _) = sign_in(&server, body).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(kdf(&server, "lea").await.legacy);

    // The password one last time, with its keys.
    let body = json!({ "username": "lea", "password": PASSWORD, "migrate": keys('l') });
    let (status, answer) = sign_in(&server, body).await;
    assert_eq!(status, StatusCode::OK);
    let session = session_of(answer);
    let now = kdf(&server, "lea").await;
    assert!(!now.legacy);
    assert_eq!(now.salt, "l".repeat(SALT_CHARS));
    assert!(
        journal(&server, &session)
            .await
            .contains(&EventKind::PasswordShielded)
    );

    // The game before it is signed out, and told to update.
    let (status, _) = server.call("GET", "/me", Some(&older.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, answer) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(answer), Some(ErrorCode::UpdateRequired));
    // The session that took the keys goes on; the proof signs in.
    let (status, _) = server.call("GET", "/me", Some(&session.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = sign_in(&server, json!({ "username": "lea", "proof": proof('l') })).await;
    assert_eq!(status, StatusCode::OK);
    // Keys given again are let go: the account has them.
    let body = json!({ "username": "lea", "proof": proof('l'), "migrate": keys('z') });
    let (status, _) = sign_in(&server, body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(kdf(&server, "lea").await.salt, "l".repeat(SALT_CHARS));
}

#[tokio::test]
async fn keys_are_taken_only_once_the_second_factor_is_given() {
    use totp_rs::{Builder, Secret};

    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, setup) = server
        .call("POST", "/me/mfa/totp", Some(&lea.token), None)
        .await;
    let secret = setup["secret"].as_str().unwrap().to_string();
    let app = Builder::new()
        .with_secret(Secret::try_from_base32(&secret).unwrap())
        .build()
        .unwrap();
    let code_now = |steps: i64| {
        let at = u64::try_from(crate::db::now() + steps * 30).unwrap();
        app.generate(at).to_string()
    };
    let body = json!({ "code": code_now(0) });
    let (status, _) = server
        .call("POST", "/me/mfa/totp/confirm", Some(&lea.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::OK);

    // Whoever knows the password only cannot change it this way.
    let body = json!({ "username": "lea", "password": PASSWORD, "migrate": keys('x') });
    let (status, answer) = sign_in(&server, body).await;
    assert_eq!(status, StatusCode::OK);
    let SignedIn::SecondFactor(challenge) = parse::<SignedIn>(answer) else {
        panic!("a second factor is asked for");
    };
    assert!(kdf(&server, "lea").await.legacy);
    let (status, _) = server
        .call(
            "POST",
            "/sign-in/code",
            None,
            Some(json!({ "challenge": challenge.challenge, "code": "000000" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(kdf(&server, "lea").await.legacy);

    // The second factor given: the keys are the account's.
    let body = json!({ "challenge": challenge.challenge, "code": code_now(1) });
    let (status, answer) = server.call("POST", "/sign-in/code", None, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let session = session_of(answer);
    assert!(!kdf(&server, "lea").await.legacy);
    let (status, _) = server.call("GET", "/me", Some(&session.token), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn keys_changed_and_reset() {
    let server = open_server();
    let admin = admin_with_keys(&server).await;
    let (status, answer) =
        sign_in(&server, json!({ "username": "seb", "proof": proof('s') })).await;
    assert_eq!(status, StatusCode::OK);
    let other = session_of(answer);

    // A new password, as keys: the current proof first.
    let body = json!({ "current_proof": proof('x'), "new_password": keys('t') });
    let (status, _) = server
        .call("POST", "/me/password", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let body = json!({ "current_proof": proof('s'), "new_password": keys('t') });
    let (status, _) = server
        .call("POST", "/me/password", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(kdf(&server, "seb").await.salt, "t".repeat(SALT_CHARS));
    // This session goes on, the other ends.
    let (status, _) = server.call("GET", "/me", Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.call("GET", "/me", Some(&other.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = sign_in(&server, json!({ "username": "seb", "proof": proof('s') })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = sign_in(&server, json!({ "username": "seb", "proof": proof('t') })).await;
    assert_eq!(status, StatusCode::OK);
    // A game before proofs cannot change it.
    let body = json!({ "current": PASSWORD, "new": "another long password" });
    let (status, answer) = server
        .call("POST", "/me/password", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(answer), Some(ErrorCode::UpdateRequired));
    server.new_mails();

    // Forgotten: the link's page sets keys.
    let (status, _) = server
        .call(
            "POST",
            "/password/forgot",
            None,
            Some(json!({ "email": "seb@example.org" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let token = token_of(&server.new_mails()[0]);
    let body = json!({ "token": token, "new_password": keys('u') });
    let (status, _) = server
        .call("POST", "/password/reset", None, Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(kdf(&server, "seb").await.salt, "u".repeat(SALT_CHARS));
    let (status, _) = server.call("GET", "/me", Some(&admin.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = sign_in(&server, json!({ "username": "seb", "proof": proof('u') })).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn an_older_account_given_keys_from_the_website() {
    let server = open_server();
    let admin = server.admin().await;
    // Its password changed on the website, as keys: it takes proofs.
    let body = json!({ "current": PASSWORD, "new_password": keys('n') });
    let (status, _) = server
        .call("POST", "/me/password", Some(&admin.token), Some(body))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!kdf(&server, "seb").await.legacy);
    let (status, _) = sign_in(&server, json!({ "username": "seb", "proof": proof('n') })).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.login("seb", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
