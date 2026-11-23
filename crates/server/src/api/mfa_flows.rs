//! Two-step verification as players meet it: adding an app, signing in
//! with its codes or a recovery code, from the game and from the website,
//! trusted devices, the limits on guessing, what a server requires, and
//! second factors taken away by whoever runs the server, never in
//! silence.

use axum::http::StatusCode;
use rustine_net::api::{ErrorCode, Session, UserInfo};
use rustine_net::mfa::{Policy, RecoveryCodes, SignedIn, Status, TotpSetup};
use rustine_net::security::{Event, EventKind};
use serde_json::{Value, json};
use totp_rs::{Builder, Secret};

use super::flows::{PASSWORD, SITE, code, open_server};
use crate::db;
use crate::mfa::Settings as Mfa;
use crate::state::Settings;
use crate::testutil::{TestServer, parse};

/// The code `setup`'s app shows `steps` steps of 30 s from now.
fn app_code(setup: &TotpSetup, steps: i64) -> String {
    let app = Builder::new()
        .with_secret(Secret::try_from_base32(&setup.secret).unwrap())
        .build()
        .unwrap();
    let at = u64::try_from(db::now() + steps * 30).unwrap();
    app.generate(at).to_string()
}

/// Turns two-step verification on for `session`'s account; its app and
/// recovery codes.
async fn turn_on(server: &TestServer, session: &Session) -> (TotpSetup, Vec<String>) {
    let (status, setup) = server
        .call("POST", "/me/mfa/totp", Some(&session.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let setup: TotpSetup = parse(setup);
    assert!(setup.uri.contains(&setup.secret));
    let body = json!({ "code": app_code(&setup, 0) });
    let (status, codes) = server
        .call(
            "POST",
            "/me/mfa/totp/confirm",
            Some(&session.token),
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let codes: RecoveryCodes = parse(codes);
    assert_eq!(codes.codes.len(), 10);
    (setup, codes.codes)
}

async fn sign_in(server: &TestServer, name: &str, trusted: Option<&str>) -> (StatusCode, Value) {
    let body = json!({ "username": name, "password": PASSWORD, "device": "PC-LEA (Windows)", "trusted": trusted, "client": "0.58.0" });
    server.call("POST", "/sign-in", None, Some(body)).await
}

async fn give_code(
    server: &TestServer,
    challenge: &str,
    code: &str,
    remember: bool,
) -> (StatusCode, Value) {
    let body = json!({ "challenge": challenge, "code": code, "remember": remember });
    server.call("POST", "/sign-in/code", None, Some(body)).await
}

/// The challenge of a sign-in that asks for a second factor.
fn challenge_of(answer: Value) -> String {
    match parse::<SignedIn>(answer) {
        SignedIn::SecondFactor(challenge) => challenge.challenge,
        other => panic!("no second factor asked for: {other:?}"),
    }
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

#[tokio::test]
async fn an_app_then_its_codes_then_a_recovery_code() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, other) = server.login("lea", PASSWORD).await;
    let other: Session = parse(other);
    let (status, info) = server.call("GET", "/server", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(info["sign_in"], 2);
    assert_eq!(info["mfa"]["policy"], "recommended");

    // Not added yet: a sign-in needs no second factor, and is asked to.
    let (status, answer) = sign_in(&server, "lea", None).await;
    assert_eq!(status, StatusCode::OK);
    let session = session_of(answer);
    assert_eq!(session.enrol.unwrap().policy, Policy::Recommended);
    server.new_mails();

    // Added: the first code turns it on, other sessions end, she is told.
    let (status, _) = server
        .call("POST", "/me/mfa/totp", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let answer = server
        .request(
            "GET",
            "/api/v1/me/mfa/totp/qr.svg",
            &[("authorization", &format!("Bearer {}", lea.token))],
            None,
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.header("content-type"), "image/svg+xml");
    assert_eq!(answer.header("cache-control"), "no-store");
    let (status, err) = server
        .call(
            "POST",
            "/me/mfa/totp/confirm",
            Some(&lea.token),
            Some(json!({ "code": "abcdef" })),
        )
        .await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::UNAUTHORIZED, Some(ErrorCode::WrongCode))
    );
    let (setup, codes) = turn_on(&server, &lea).await;
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    for secret in std::iter::once(&setup.secret).chain(&codes) {
        assert!(!mails[0].body.contains(secret.as_str()));
    }
    let (status, _) = server.call("GET", "/me", Some(&other.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, mfa) = server.call("GET", "/me/mfa", Some(&lea.token), None).await;
    let mfa: Status = parse(mfa);
    assert!(mfa.totp && mfa.recovery_left == 10 && mfa.enrol.is_none());
    // A second app is not added over the first.
    let (status, _) = server
        .call("POST", "/me/mfa/totp", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    // An older game cannot sign in any more: it is told to update.
    let (status, err) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::UpdateRequired));

    // The password, then a code: a wrong one, the one already used, then
    // the next one.
    let (status, answer) = sign_in(&server, "lea", None).await;
    assert_eq!(status, StatusCode::OK);
    let challenge = challenge_of(answer);
    let (status, err) = give_code(&server, &challenge, "123456", false).await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::UNAUTHORIZED, Some(ErrorCode::WrongCode))
    );
    let used = app_code(&setup, 0);
    let (status, _) = give_code(&server, &challenge, &used, false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, answer) = give_code(&server, &challenge, &app_code(&setup, 1), false).await;
    assert_eq!(status, StatusCode::OK);
    let session = session_of(answer);
    assert!(session.trusted.is_none() && session.enrol.is_none());
    // A challenge serves once.
    let (status, err) = give_code(&server, &challenge, &codes[0], false).await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::BAD_REQUEST, Some(ErrorCode::InvalidToken))
    );

    // A recovery code, as typed, once; she is told.
    server.new_mails();
    let (_, answer) = sign_in(&server, "lea", None).await;
    let challenge = challenge_of(answer);
    let typed = codes[2].to_lowercase();
    let (status, answer) = give_code(&server, &challenge, &typed, false).await;
    assert_eq!(status, StatusCode::OK);
    let session = session_of(answer);
    assert_eq!(server.new_mails().len(), 1);
    let (_, answer) = sign_in(&server, "lea", None).await;
    let (status, _) = give_code(&server, &challenge_of(answer), &codes[2], false).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (_, mfa) = server
        .call("GET", "/me/mfa", Some(&session.token), None)
        .await;
    assert_eq!(parse::<Status>(mfa).recovery_left, 9);
    assert_eq!(
        journal(&server, &session).await,
        [EventKind::RecoveryCodeUsed, EventKind::MfaEnabled]
    );
}

#[tokio::test]
async fn a_trusted_computer_skips_the_second_factor_until_taken_back() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, codes) = turn_on(&server, &lea).await;
    server.new_mails();

    let (_, answer) = sign_in(&server, "lea", None).await;
    let (status, answer) = give_code(&server, &challenge_of(answer), &codes[0], true).await;
    assert_eq!(status, StatusCode::OK);
    let trusted_session = session_of(answer);
    let grant = trusted_session
        .trusted
        .clone()
        .expect("a trusted device's token");
    // She is told of the new device, by its name.
    let mails = server.new_mails();
    assert_eq!(mails.len(), 2);
    assert!(mails.iter().any(|m| m.body.contains("PC-LEA (Windows)")));
    assert!(mails.iter().all(|m| !m.body.contains(&grant.token)));

    // With its token, the password is enough; without, or someone else's
    // account, it is not.
    let (_, answer) = sign_in(&server, "lea", Some(&grant.token)).await;
    let session = session_of(answer);
    assert!(session.trusted.is_none());
    let (_, answer) = sign_in(&server, "lea", Some("not a token")).await;
    challenge_of(answer);
    let tom = server.player(&admin, "tom").await;
    turn_on(&server, &tom).await;
    let (_, answer) = sign_in(&server, "tom", Some(&grant.token)).await;
    challenge_of(answer);

    // Listed, then taken back: it asks again, and its sessions end.
    let (_, devices) = server
        .call("GET", "/me/devices", Some(&lea.token), None)
        .await;
    let devices: Vec<rustine_net::mfa::Device> = parse(devices);
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "PC-LEA (Windows)");
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/me/devices/{}", devices[0].id),
            Some(&tom.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/me/devices/{}", devices[0].id),
            Some(&lea.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for opened in [&trusted_session, &session] {
        let (status, _) = server.call("GET", "/me", Some(&opened.token), None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (_, answer) = sign_in(&server, "lea", Some(&grant.token)).await;
    challenge_of(answer);
}

#[tokio::test]
async fn guessing_codes_goes_nowhere() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, codes) = turn_on(&server, &lea).await;
    server.new_mails();

    // Five tries on one sign-in, then the password again.
    let (_, answer) = sign_in(&server, "lea", None).await;
    let challenge = challenge_of(answer);
    for _ in 0..5 {
        let (status, _) = give_code(&server, &challenge, "111111", false).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, err) = give_code(&server, &challenge, &codes[0], false).await;
    assert_eq!(code(err), Some(ErrorCode::InvalidToken), "{status}");
    // Ten wrong ones in an hour: she is told someone knows her password,
    // and the account takes no more codes for the hour.
    let (_, answer) = sign_in(&server, "lea", None).await;
    let challenge = challenge_of(answer);
    for _ in 0..5 {
        give_code(&server, &challenge, "222222", false).await;
    }
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert!(
        mails[0].subject.contains("mot de passe"),
        "{}",
        mails[0].subject
    );
    let (_, answer) = sign_in(&server, "lea", None).await;
    let (status, err) = give_code(&server, &challenge_of(answer), &codes[1], false).await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::TOO_MANY_REQUESTS, Some(ErrorCode::RateLimited))
    );
    // A code of the game is no code of the website, nor the reverse.
    let (status, err) = server
        .request(
            "POST",
            "/api/v1/web/login/code",
            &[("origin", SITE)],
            Some(json!({ "challenge": "anything", "code": "123456" })),
        )
        .await
        .into_parts();
    assert_eq!(
        (status, code(err)),
        (StatusCode::BAD_REQUEST, Some(ErrorCode::InvalidToken))
    );
}

#[tokio::test]
async fn the_website_asks_for_the_code_then_may_trust_the_browser() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, codes) = turn_on(&server, &lea).await;
    let login = json!({ "username": "lea", "password": PASSWORD });
    let origin = ("origin", SITE);
    let firefox = (
        "user-agent",
        "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0",
    );

    let answer = server
        .request(
            "POST",
            "/api/v1/web/login",
            &[origin, firefox],
            Some(login.clone()),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.header("set-cookie"), "");
    let (_, body) = answer.into_parts();
    assert_eq!(body["step"], "second_factor");
    let challenge = body["challenge"].as_str().unwrap().to_string();
    // From elsewhere: refused.
    let elsewhere = ("origin", "https://elsewhere.example.net");
    let step = json!({ "challenge": challenge, "code": codes[0], "remember": true });
    let answer = server
        .request(
            "POST",
            "/api/v1/web/login/code",
            &[elsewhere],
            Some(step.clone()),
        )
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let answer = server
        .request("POST", "/api/v1/web/login/code", &[origin], Some(step))
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let cookies: Vec<String> = answer
        .headers
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect();
    assert_eq!(cookies.len(), 2);
    let trusted = cookies
        .iter()
        .find(|c| c.starts_with("__Host-rustine_trusted="))
        .expect("the trusted browser's cookie");
    for attribute in [
        "; Path=/",
        "; HttpOnly",
        "; SameSite=Strict",
        "; Secure",
        "; Max-Age=2592000",
    ] {
        assert!(trusted.contains(attribute), "{trusted} lacks {attribute}");
    }
    let (_, body) = answer.into_parts();
    assert_eq!(body["step"], "session");
    assert!(body.get("token").is_none());
    assert_eq!(parse::<UserInfo>(body["user"].clone()).username, "lea");

    // The trusted browser logs in with the password alone.
    let trusted = trusted.split(';').next().unwrap().to_string();
    let answer = server
        .request(
            "POST",
            "/api/v1/web/login",
            &[origin, ("cookie", &trusted)],
            Some(login),
        )
        .await;
    let (status, body) = answer.into_parts();
    assert_eq!((status, &body["step"]), (StatusCode::OK, &json!("session")));
    let (_, devices) = server
        .call("GET", "/me/devices", Some(&lea.token), None)
        .await;
    assert_eq!(devices[0]["kind"], "browser");
    assert_eq!(devices[0]["name"], "Firefox, Linux");
}

#[tokio::test]
async fn a_required_second_factor_leaves_nobody_locked_out() {
    let mut settings = open_settings();
    settings.mfa = Mfa {
        policy: Policy::Required,
        deadline: Some(db::now() - 60),
    };
    let server = TestServer::with(settings);
    // The administrator adds one first, as the deadline passed for them
    // too.
    let admin = server.admin().await;
    assert!(admin.enrol.as_ref().unwrap().restricted);
    turn_on(&server, &admin).await;
    server.new_mails();
    let lea = server.player_signing_in(&admin, "lea").await;
    let enrol = lea.enrol.clone().unwrap();
    assert!(enrol.restricted && enrol.policy == Policy::Required);

    // Older games are told to update rather than given a session they
    // could do nothing with.
    let (status, err) = server.login("lea", PASSWORD).await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::FORBIDDEN, Some(ErrorCode::UpdateRequired))
    );
    // The session can only add a second factor.
    let (status, me) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(parse::<UserInfo>(me).enrol.unwrap().restricted);
    let (status, err) = server
        .call("GET", "/activities", Some(&lea.token), None)
        .await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::FORBIDDEN, Some(ErrorCode::MfaRequired))
    );
    turn_on(&server, &lea).await;
    let (status, _) = server
        .call("GET", "/activities", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, me) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert!(parse::<UserInfo>(me).enrol.is_none());
}

#[tokio::test]
async fn a_recommendation_put_off_waits_a_month() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player_signing_in(&admin, "lea").await;
    assert!(lea.enrol.is_some());
    let (status, _) = server
        .call("POST", "/me/mfa/later", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, answer) = sign_in(&server, "lea", None).await;
    assert!(session_of(answer).enrol.is_none());
    // Her page still says it.
    let (_, me) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert!(parse::<UserInfo>(me).enrol.is_some());
}

#[tokio::test]
async fn turning_it_off_takes_the_password_and_a_code() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (setup, codes) = turn_on(&server, &lea).await;
    // Signed in again from a computer she trusts: it is that session
    // that turns it off, and it goes on.
    let (_, answer) = sign_in(&server, "lea", None).await;
    let (_, answer) = give_code(&server, &challenge_of(answer), &codes[9], true).await;
    let lea = session_of(answer);
    let wrong = json!({ "password": "not her password", "code": codes[0] });
    let (status, _) = server
        .call("POST", "/me/mfa/totp/remove", Some(&lea.token), Some(wrong))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let no_code = json!({ "password": PASSWORD, "code": "999999" });
    let (status, err) = server
        .call(
            "POST",
            "/me/mfa/totp/remove",
            Some(&lea.token),
            Some(no_code),
        )
        .await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::UNAUTHORIZED, Some(ErrorCode::WrongCode))
    );
    // New codes first: the old ones are good no more.
    let renew = json!({ "password": PASSWORD, "code": app_code(&setup, 1) });
    let (status, fresh) = server
        .call("POST", "/me/mfa/recovery", Some(&lea.token), Some(renew))
        .await;
    assert_eq!(status, StatusCode::OK);
    let fresh: RecoveryCodes = parse(fresh);
    let off = json!({ "password": PASSWORD, "code": codes[1] });
    let (status, err) = server
        .call("POST", "/me/mfa/totp/remove", Some(&lea.token), Some(off))
        .await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::UNAUTHORIZED, Some(ErrorCode::WrongCode))
    );
    let off = json!({ "password": PASSWORD, "code": fresh.codes[0] });
    let (status, _) = server
        .call("POST", "/me/mfa/totp/remove", Some(&lea.token), Some(off))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, devices) = server
        .call("GET", "/me/devices", Some(&lea.token), None)
        .await;
    assert_eq!(devices, json!([]));
    let (status, _) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    let (_, mfa) = server.call("GET", "/me/mfa", Some(&lea.token), None).await;
    let mfa: Status = parse(mfa);
    assert!(!mfa.totp && mfa.recovery_left == 0);
}

#[tokio::test]
async fn second_factors_taken_away_by_the_operator_never_silently() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (setup, _) = turn_on(&server, &lea).await;
    let id = server.id_of(&admin, "lea").await;
    server.new_mails();

    // Asked for (what `rustine-server mfa-reset` does, its mail aside),
    // then kept from the mail's link.
    let ask = |token: &str| {
        let conn = server.state.db();
        db::ask_mfa_reset(&conn, id, db::now() + 3600, &crate::auth::token_hash(token)).unwrap();
    };
    ask("keep-it");
    let (_, mfa) = server.call("GET", "/me/mfa", Some(&lea.token), None).await;
    assert!(parse::<Status>(mfa).reset_at.is_some());
    let (status, _) = server
        .call(
            "POST",
            "/mfa/reset/cancel",
            None,
            Some(json!({ "token": "keep-it" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, mfa) = server.call("GET", "/me/mfa", Some(&lea.token), None).await;
    assert!(parse::<Status>(mfa).reset_at.is_none());
    assert_eq!(server.new_mails().len(), 1);
    let (status, _) = server
        .call(
            "POST",
            "/mfa/reset/cancel",
            None,
            Some(json!({ "token": "keep-it" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Asked again: signing in with her second factor keeps them too.
    ask("again");
    let (_, answer) = sign_in(&server, "lea", None).await;
    let (status, _) = give_code(&server, &challenge_of(answer), &app_code(&setup, 1), false).await;
    assert_eq!(status, StatusCode::OK);
    let (_, mfa) = server.call("GET", "/me/mfa", Some(&lea.token), None).await;
    assert!(parse::<Status>(mfa).reset_at.is_none());

    // Asked once more, and not kept: when its time comes, they go, every
    // session with them, and she is told.
    ask("third");
    {
        let conn = server.state.db();
        conn.execute("UPDATE users SET mfa_reset_at = 1 WHERE id = ?1", [id])
            .unwrap();
    }
    server.new_mails();
    crate::maintenance::run_mfa(&server.state, db::now()).unwrap();
    let (status, _) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(server.new_mails().len(), 1);
    let (status, session) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    let session: Session = parse(session);
    let kinds = journal(&server, &session).await;
    assert_eq!(kinds[0], EventKind::MfaResetDone);
    assert!(kinds.contains(&EventKind::MfaResetKept));
}

fn open_settings() -> Settings {
    Settings {
        name: "Test".into(),
        public_url: Some(SITE.into()),
        registration: rustine_net::api::Registration::Approval,
        ..Settings::default()
    }
}

impl TestServer {
    /// Like `player`, through the sign-in of newer games: the session says
    /// what is asked of the account.
    async fn player_signing_in(&self, admin: &Session, name: &str) -> Session {
        self.approved(admin, name).await;
        let (status, answer) = sign_in(self, name, None).await;
        assert_eq!(status, StatusCode::OK);
        session_of(answer)
    }
}

/// A passkey in software, as a browser's would answer for this site.
struct SoftKey(webauthn_authenticator_rs::softpasskey::SoftPasskey);

impl SoftKey {
    fn new() -> Self {
        Self(webauthn_authenticator_rs::softpasskey::SoftPasskey::new(
            true,
        ))
    }

    fn origin() -> webauthn_rs::prelude::Url {
        webauthn_rs::prelude::Url::parse(SITE).unwrap()
    }

    fn create(&mut self, options: Value) -> Value {
        use webauthn_authenticator_rs::WebauthnAuthenticator;
        let credential = self
            .0
            .do_registration(Self::origin(), serde_json::from_value(options).unwrap())
            .unwrap();
        serde_json::to_value(credential).unwrap()
    }

    fn sign(&mut self, options: Value) -> Value {
        use webauthn_authenticator_rs::WebauthnAuthenticator;
        let credential = self
            .0
            .do_authentication(Self::origin(), serde_json::from_value(options).unwrap())
            .unwrap();
        serde_json::to_value(credential).unwrap()
    }
}

/// Adds a passkey to `session`'s account; its recovery codes, if it is
/// the first second factor.
async fn add_key(
    server: &TestServer,
    session: &Session,
    key: &mut SoftKey,
    name: &str,
) -> Vec<String> {
    let (status, options) = server
        .call("POST", "/me/mfa/passkeys/start", Some(&session.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let body = json!({ "name": name, "credential": key.create(options) });
    let (status, codes) = server
        .call(
            "POST",
            "/me/mfa/passkeys/finish",
            Some(&session.token),
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    parse::<RecoveryCodes>(codes).codes
}

#[tokio::test]
async fn a_passkey_signs_in_on_the_website() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let mut key = SoftKey::new();
    let codes = add_key(&server, &lea, &mut key, "Ma clé").await;
    assert_eq!(codes.len(), 10);
    let (_, mfa) = server.call("GET", "/me/mfa", Some(&lea.token), None).await;
    let mfa: Status = parse(mfa);
    assert!(!mfa.totp);
    assert_eq!(mfa.passkeys.len(), 1);
    assert_eq!(mfa.passkeys[0].name, "Ma clé");
    // The same key is not added twice.
    let (_, options) = server
        .call("POST", "/me/mfa/passkeys/start", Some(&lea.token), None)
        .await;
    assert!(options.to_string().contains("excludeCredentials"));

    let origin = ("origin", SITE);
    let login = json!({ "username": "lea", "password": PASSWORD });
    let (status, step) = server
        .request("POST", "/api/v1/web/login", &[origin], Some(login))
        .await
        .into_parts();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(step["methods"], json!(["recovery", "passkey"]));
    let challenge = step["challenge"].as_str().unwrap().to_string();
    // Another key: refused.
    let ask = json!({ "challenge": challenge });
    let (_, options) = server
        .request(
            "POST",
            "/api/v1/web/login/passkey/start",
            &[origin],
            Some(ask.clone()),
        )
        .await
        .into_parts();
    let mut other = SoftKey::new();
    // A software key that never registered here cannot answer at all; its
    // try counts nothing: the right one then.
    let other_tried =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| other.sign(options.clone())));
    assert!(other_tried.is_err());
    let signed =
        json!({ "challenge": challenge, "credential": key.sign(options), "remember": true });
    let answer = server
        .request(
            "POST",
            "/api/v1/web/login/passkey",
            &[origin],
            Some(signed.clone()),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.headers.get_all("set-cookie").iter().count(), 2);
    // An answer serves once.
    let (status, _) = server
        .request("POST", "/api/v1/web/login/passkey", &[origin], Some(signed))
        .await
        .into_parts();
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Older games: told to update.
    let (status, err) = server.login("lea", PASSWORD).await;
    assert_eq!(
        (status, code(err)),
        (StatusCode::FORBIDDEN, Some(ErrorCode::UpdateRequired))
    );
}

#[tokio::test]
async fn a_key_given_no_name_gets_one() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    server.new_mails();
    add_key(&server, &lea, &mut SoftKey::new(), "  ").await;
    let mails = server.new_mails();
    assert!(
        mails
            .iter()
            .any(|m| m.body.contains("« Clé de sécurité 1 »")),
        "{:?}",
        mails.iter().map(|m| &m.body).collect::<Vec<_>>()
    );
    add_key(&server, &lea, &mut SoftKey::new(), "Clé de sécurité 2").await;
    add_key(&server, &lea, &mut SoftKey::new(), "").await;
    let (_, mfa) = server.call("GET", "/me/mfa", Some(&lea.token), None).await;
    let names: Vec<String> = parse::<Status>(mfa)
        .passkeys
        .into_iter()
        .map(|key| key.name)
        .collect();
    assert_eq!(
        names,
        [
            "Clé de sécurité 1",
            "Clé de sécurité 2",
            "Clé de sécurité 3"
        ]
    );
}

#[tokio::test]
async fn a_game_is_approved_with_a_key_in_a_browser() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let mut key = SoftKey::new();
    let codes = add_key(&server, &lea, &mut key, "Clé USB").await;
    server.new_mails();

    let (_, answer) = sign_in(&server, "lea", None).await;
    let challenge = match parse::<SignedIn>(answer) {
        SignedIn::SecondFactor(challenge) => {
            assert!(
                challenge
                    .methods
                    .contains(&rustine_net::mfa::Method::Passkey)
            );
            challenge.challenge
        }
        other => panic!("{other:?}"),
    };
    let body = json!({ "challenge": challenge, "remember": true });
    let (status, approval) = server
        .call("POST", "/sign-in/browser", None, Some(body))
        .await;
    assert_eq!(status, StatusCode::OK);
    let url = approval["url"].as_str().unwrap();
    let game_code = approval["code"].as_str().unwrap().to_string();
    assert!(
        url.starts_with(&format!("{SITE}/fr/valider#token=")),
        "{url}"
    );
    assert_eq!(game_code.len(), 4);
    let token = url.split("#token=").nth(1).unwrap().to_string();
    let wait = json!({ "challenge": challenge });
    let (_, step) = server
        .call("POST", "/sign-in/wait", None, Some(wait.clone()))
        .await;
    assert_eq!(step["step"], "waiting");

    // The page: not without the code the game shows.
    let origin = ("origin", SITE);
    let wrong = if game_code == "0000" { "1111" } else { "0000" };
    let ask = |code: &str| json!({ "token": token, "code": code });
    let (status, err) = server
        .request(
            "POST",
            "/api/v1/sign-in/approval",
            &[origin],
            Some(ask(wrong)),
        )
        .await
        .into_parts();
    assert_eq!(
        (status, code(err)),
        (StatusCode::UNAUTHORIZED, Some(ErrorCode::WrongCode))
    );
    let (status, page) = server
        .request(
            "POST",
            "/api/v1/sign-in/approval",
            &[origin],
            Some(ask(&game_code)),
        )
        .await
        .into_parts();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        (page["username"].as_str(), page["device"].as_str()),
        (Some("lea"), Some("PC-LEA (Windows)"))
    );
    let answer = json!({ "token": token, "credential": key.sign(page["options"].clone()) });
    let (status, _) = server
        .request(
            "POST",
            "/api/v1/sign-in/approval/finish",
            &[origin],
            Some(answer),
        )
        .await
        .into_parts();
    assert_eq!(status, StatusCode::NO_CONTENT);

    // The game gets its session, its computer trusted, once.
    let (status, step) = server
        .call("POST", "/sign-in/wait", None, Some(wait.clone()))
        .await;
    assert_eq!(status, StatusCode::OK);
    let session = session_of(step);
    assert!(session.trusted.is_some());
    let (status, _) = server.call("POST", "/sign-in/wait", None, Some(wait)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Its key taken away, with the password and a recovery code: two-step
    // verification is off.
    let (_, mfa) = server
        .call("GET", "/me/mfa", Some(&session.token), None)
        .await;
    let id = parse::<Status>(mfa).passkeys[0].id;
    let proof = json!({ "password": PASSWORD, "code": codes[0] });
    let (status, _) = server
        .call(
            "POST",
            &format!("/me/mfa/passkeys/{id}/remove"),
            Some(&session.token),
            Some(proof),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    let kinds = journal(&server, &session).await;
    assert_eq!(
        &kinds[..4],
        [
            EventKind::MfaDisabled,
            EventKind::PasskeyRemoved,
            EventKind::RecoveryCodeUsed,
            EventKind::DeviceTrusted
        ]
    );
}
