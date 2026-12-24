//! The API as its users meet it: whole journeys, through the real router,
//! with the mails the server sends.

use std::net::SocketAddr;
use std::time::Duration;

use axum::http::StatusCode;
use futures::{SinkExt, StreamExt};
use rustine_net::activity::{ActivityDetail, ActivitySummary, NewActivity, Samples, Source};
use rustine_net::api::{
    AccountState, AccountStatus, AdminUser, ErrorBody, ErrorCode, Registration, ServerInfo,
    Session, UserInfo,
};
use rustine_net::ride::ServerMessage;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{Error as WsError, Message as Frame};

use crate::mail::Mail;
use crate::state::Settings;
use crate::testutil::{TestServer, parse};

pub(super) const SITE: &str = "https://rustine.example.org";
pub(super) const PASSWORD: &str = "a long password";

/// A server that takes new accounts.
pub(super) fn open_server() -> TestServer {
    TestServer::with(Settings {
        name: "Test".into(),
        public_url: Some(SITE.into()),
        registration: Registration::Approval,
        ..Settings::default()
    })
}

impl TestServer {
    /// Creates the administrator, with an address, and logs them in.
    pub(super) async fn admin(&self) -> Session {
        let body = json!({ "code": self.code, "username": "seb", "password": PASSWORD, "email": "seb@example.org" });
        let (status, session) = self.call("POST", "/setup", None, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED);
        parse(session)
    }

    pub(super) async fn register(&self, username: &str, email: &str) -> (StatusCode, Value) {
        let body = json!({ "username": username, "password": PASSWORD, "email": email, "message": "Salut, c'est moi." });
        self.call("POST", "/register", None, Some(body)).await
    }

    pub(super) async fn login(&self, username: &str, password: &str) -> (StatusCode, Value) {
        let body = json!({ "username": username, "password": password });
        self.call("POST", "/login", None, Some(body)).await
    }

    /// Asks for an account, verifies its address and has it approved,
    /// then logs in as games before two-step verification do.
    pub(super) async fn player(&self, admin: &Session, username: &str) -> Session {
        self.approved(admin, username).await;
        let (status, session) = self.login(username, PASSWORD).await;
        assert_eq!(status, StatusCode::OK);
        parse(session)
    }

    /// Asks for an account, verifies its address and has it approved.
    pub(super) async fn approved(&self, admin: &Session, username: &str) {
        let (status, _) = self
            .register(username, &format!("{username}@example.org"))
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let token = token_of(&self.new_mails()[0]);
        let (status, _) = self
            .call(
                "POST",
                "/email/verify",
                None,
                Some(json!({ "token": token })),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let id = self.id_of(admin, username).await;
        let (status, _) = self
            .call(
                "POST",
                &format!("/admin/users/{id}/approve"),
                Some(&admin.token),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        self.new_mails();
    }

    async fn users(&self, admin: &Session, filter: &str) -> Vec<AdminUser> {
        let (status, users) = self
            .call(
                "GET",
                &format!("/admin/users{filter}"),
                Some(&admin.token),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        parse(users)
    }

    pub(super) async fn id_of(&self, admin: &Session, username: &str) -> i64 {
        self.users(admin, "")
            .await
            .into_iter()
            .find(|u| u.username == username)
            .unwrap()
            .id
    }
}

pub(super) fn code(answer: Value) -> Option<ErrorCode> {
    parse::<ErrorBody>(answer).code
}

/// The token of the link a mail carries.
pub(super) fn token_of(mail: &Mail) -> String {
    let start = mail.body.find("#token=").expect("a link in the mail") + "#token=".len();
    mail.body[start..].lines().next().unwrap().to_string()
}

#[tokio::test]
async fn setup_then_login_then_logout() {
    let server = TestServer::new();
    let (status, info) = server.call("GET", "/server", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!parse::<ServerInfo>(info).initialized);

    let setup = |code: &str, username: &str| json!({ "code": code, "username": username, "password": PASSWORD });
    let (status, err) = server
        .call("POST", "/setup", None, Some(setup("AAAA-AAAA-AAAA", "seb")))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::WrongSetupCode));
    let (status, err) = server
        .call(
            "POST",
            "/setup",
            None,
            Some(setup(&server.code, "Bad Name")),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidUsername));

    let (status, session) = server
        .call(
            "POST",
            "/setup",
            None,
            Some(setup(&server.code.to_lowercase(), "seb")),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let session: Session = parse(session);
    assert!(session.user.is_admin);
    assert_eq!(session.user.display_name, "seb");
    assert_eq!(session.user.email, None);

    let (status, err) = server
        .call("POST", "/setup", None, Some(setup(&server.code, "other")))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::AlreadySetUp));
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).initialized);

    let (status, me) = server.call("GET", "/me", Some(&session.token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<UserInfo>(me).username, "seb");
    let (status, err) = server.call("GET", "/me", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(code(err), Some(ErrorCode::NotLoggedIn));

    let (status, _) = server.login("Seb", "wrong password").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, other) = server.login("Seb", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    let other: Session = parse(other);
    assert_ne!(other.token, session.token);

    let (status, _) = server
        .call("POST", "/logout", Some(&other.token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.call("GET", "/me", Some(&other.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server.call("GET", "/me", Some(&session.token), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn unknown_user_is_refused_like_a_wrong_password() {
    let server = TestServer::new();
    for username in ["nobody", "not a user name\nat all"] {
        let (status, err) = server.login(username, "whatever123").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let err: ErrorBody = parse(err);
        assert_eq!(err.error, "wrong user name or password");
        assert_eq!(err.code, Some(ErrorCode::WrongCredentials));
    }
}

#[tokio::test]
async fn an_account_is_asked_for_verified_and_approved() {
    let server = open_server();
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert_eq!(
        parse::<ServerInfo>(info).registration,
        Registration::Approval
    );
    // Nobody to approve anything yet.
    let (status, err) = server.register("lea", "lea@example.org").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::NotSetUp));
    let admin = server.admin().await;
    assert_eq!(admin.user.email.as_deref(), Some("seb@example.org"));

    // The request: a mail to the address, nothing more yet.
    let (status, answer) = server.register("lea", "Lea@Example.org").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        parse::<AccountStatus>(answer).state,
        AccountState::Unverified
    );
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "Lea@Example.org");
    assert!(mails[0].body.contains(&format!("{SITE}/fr/verify#token=")));
    let token = token_of(&mails[0]);

    // The password is right, the account is not ready: say which.
    let (status, err) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::EmailUnverified));
    // A wrong password learns nothing of the account's state.
    let (status, err) = server.login("lea", "not the password").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(code(err), Some(ErrorCode::WrongCredentials));

    // The link: wrong, then right, then already used.
    let verify = |token: &str| json!({ "token": token });
    let (status, err) = server
        .call("POST", "/email/verify", None, Some(verify("not-a-token")))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidToken));
    let (status, answer) = server
        .call("POST", "/email/verify", None, Some(verify(&token)))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<AccountStatus>(answer).state, AccountState::Pending);
    let (status, err) = server
        .call("POST", "/email/verify", None, Some(verify(&token)))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidToken));

    // The administrator is told, with what the person wrote.
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "seb@example.org");
    assert!(mails[0].subject.contains("lea demande un compte"));
    assert!(mails[0].body.contains("Son message : Salut, c'est moi."));
    assert!(mails[0].body.contains(&format!("{SITE}/fr/admin")));
    let (status, err) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::PendingApproval));

    // The administrator's list, then the approval.
    let pending = server.users(&admin, "?state=pending").await;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].username, "lea");
    assert_eq!(pending[0].email.as_deref(), Some("Lea@Example.org"));
    assert_eq!(pending[0].message.as_deref(), Some("Salut, c'est moi."));
    let approve = format!("/admin/users/{}/approve", pending[0].id);
    let (status, approved) = server
        .call("POST", &approve, Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<AdminUser>(approved).state, AccountState::Active);
    // Approving twice is not a thing.
    let (status, err) = server
        .call("POST", &approve, Some(&admin.token), None)
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::WrongState));
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "Lea@Example.org");
    assert!(mails[0].subject.contains("ton compte est validé"));

    // And in she goes.
    let (status, session) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    let session: Session = parse(session);
    assert!(!session.user.is_admin);
    assert_eq!(session.user.email.as_deref(), Some("Lea@Example.org"));
    assert!(server.users(&admin, "?state=pending").await.is_empty());
}

#[tokio::test]
async fn a_server_takes_no_accounts_unless_told_to() {
    let server = TestServer::new();
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert_eq!(parse::<ServerInfo>(info).registration, Registration::Closed);
    let (status, err) = server.register("lea", "lea@example.org").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::RegistrationClosed));
    assert!(server.new_mails().is_empty());
}

#[tokio::test]
async fn what_is_asked_for_is_checked() {
    let server = open_server();
    server.admin().await;
    let ask = |username: &str, email: &str, password: &str| json!({ "username": username, "password": password, "email": email });
    for (body, expected) in [
        (
            ask("Léa", "lea@example.org", PASSWORD),
            ErrorCode::InvalidUsername,
        ),
        (ask("lea", "lea@example", PASSWORD), ErrorCode::InvalidEmail),
        (
            ask("lea", "lea@example.org\r\nBcc: x@example.org", PASSWORD),
            ErrorCode::InvalidEmail,
        ),
        (
            ask("lea", "lea@example.org", "short"),
            ErrorCode::InvalidPassword,
        ),
    ] {
        let (status, err) = server.call("POST", "/register", None, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(err), Some(expected));
    }
    assert!(server.new_mails().is_empty());

    // Names that exist, or that read as the server speaking. (Another
    // server: the refusals above count against the hourly limit.)
    let server = open_server();
    let admin = server.admin().await;
    for taken in ["seb", "admin", "rustine"] {
        let (status, err) = server.register(taken, "x@example.org").await;
        assert_eq!(status, StatusCode::CONFLICT, "{taken}");
        assert_eq!(code(err), Some(ErrorCode::UsernameTaken));
    }
    assert!(server.new_mails().is_empty());
    assert_eq!(server.users(&admin, "").await.len(), 1);
}

#[tokio::test]
async fn a_known_address_is_answered_like_an_unknown_one() {
    let server = open_server();
    let admin = server.admin().await;
    server.player(&admin, "lea").await;

    // Asking for a second account with Léa's address: the same answer as
    // for a new one, no account, and a word to Léa.
    let (status, answer) = server.register("lea2", "LEA@example.org").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        parse::<AccountStatus>(answer).state,
        AccountState::Unverified
    );
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert!(mails[0].subject.contains("tu as déjà un compte"));
    assert!(!mails[0].body.contains("#token="));
    assert_eq!(server.users(&admin, "").await.len(), 2);

    // "I forgot my password": 204 whatever the address.
    let forgot = |email: &str| json!({ "email": email });
    for address in ["nobody@example.org", "not an address", "lea@example.org"] {
        let (status, _) = server
            .call("POST", "/password/forgot", None, Some(forgot(address)))
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{address}");
    }
    // Only Léa's own address got a mail.
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(mails[0].body.contains(&format!("{SITE}/fr/reset#token=")));
}

#[tokio::test]
async fn a_forgotten_password_is_replaced_once() {
    let server = open_server();
    let admin = server.admin().await;
    let before = server.player(&admin, "lea").await;
    let (status, _) = server
        .call(
            "POST",
            "/password/forgot",
            None,
            Some(json!({ "email": "lea@example.org" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let token = token_of(&server.new_mails()[0]);

    let reset = |password: &str| json!({ "token": token, "password": password });
    let (status, err) = server
        .call("POST", "/password/reset", None, Some(reset("short")))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidPassword));
    let (status, _) = server
        .call(
            "POST",
            "/password/reset",
            None,
            Some(reset("another long password")),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    // The link is spent.
    let (status, err) = server
        .call(
            "POST",
            "/password/reset",
            None,
            Some(reset("yet another password")),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code(err), Some(ErrorCode::InvalidToken));

    // Sessions from before are over; only the new password works.
    let (status, _) = server.call("GET", "/me", Some(&before.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server.login("lea", "another long password").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn the_verification_mail_can_be_sent_again_to_a_corrected_address() {
    let server = open_server();
    server.admin().await;
    server.register("lea", "lae@example.org").await;
    let first = token_of(&server.new_mails()[0]);

    let again = |password: &str, email: Option<&str>| json!({ "username": "lea", "password": password, "email": email });
    let (status, err) = server
        .call(
            "POST",
            "/email/resend",
            None,
            Some(again("not the password", None)),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(code(err), Some(ErrorCode::WrongCredentials));
    let (status, _) = server
        .call(
            "POST",
            "/email/resend",
            None,
            Some(again(PASSWORD, Some("lea@example.org"))),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");

    // The first mail's link no longer works, the new one does.
    let verify = |token: &str| json!({ "token": token });
    let (status, _) = server
        .call("POST", "/email/verify", None, Some(verify(&first)))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .call(
            "POST",
            "/email/verify",
            None,
            Some(verify(&token_of(&mails[0]))),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    // Verified: nothing to send again.
    let (status, err) = server
        .call("POST", "/email/resend", None, Some(again(PASSWORD, None)))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::WrongState));
}

#[tokio::test]
async fn asking_too_often_is_refused() {
    let server = open_server();
    server.admin().await;
    for n in 0..5 {
        let (status, _) = server
            .register(&format!("rider{n}"), &format!("r{n}@example.org"))
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, err) = server.register("rider5", "r5@example.org").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(code(err), Some(ErrorCode::RateLimited));
    assert_eq!(server.new_mails().len(), 5);
}

#[tokio::test]
async fn administrators_only_and_never_without_one() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let lea_id = server.id_of(&admin, "lea").await;
    let admin_id = server.id_of(&admin, "seb").await;

    // A player is not an administrator.
    for (method, path) in [
        ("GET", "/admin/users".to_string()),
        ("POST", format!("/admin/users/{admin_id}/disable")),
        ("DELETE", format!("/admin/users/{admin_id}")),
    ] {
        let (status, err) = server.call(method, &path, Some(&lea.token), None).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(code(err), Some(ErrorCode::Forbidden));
        let (status, _) = server.call(method, &path, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }

    // Switched off: her session ends at once, and logging in says why.
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{lea_id}/disable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, err) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::Disabled));
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{lea_id}/enable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);

    // The administrator cannot remove themselves from here, nor leave the
    // server without one.
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{admin_id}/disable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/users/{admin_id}"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, err) = server
        .call(
            "POST",
            "/me/delete",
            Some(&admin.token),
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::LastAdmin));

    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/users/{lea_id}"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{lea_id}/enable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_refused_request_stays_refused_until_an_administrator_changes_their_mind() {
    let server = open_server();
    let admin = server.admin().await;
    server.register("tom", "tom@example.org").await;
    let token = token_of(&server.new_mails()[0]);
    server
        .call(
            "POST",
            "/email/verify",
            None,
            Some(json!({ "token": token })),
        )
        .await;
    let id = server.id_of(&admin, "tom").await;
    server.new_mails();
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{id}/reject"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        server.new_mails()[0]
            .subject
            .contains("ta demande de compte")
    );
    let (status, err) = server.login("tom", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::Rejected));
    // No reset link for an account that cannot log in.
    server
        .call(
            "POST",
            "/password/forgot",
            None,
            Some(json!({ "email": "tom@example.org" })),
        )
        .await;
    assert!(server.new_mails().is_empty());
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{id}/enable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.login("tom", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_player_manages_their_own_account() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, other) = server.login("lea", PASSWORD).await;
    let other: Session = parse(other);

    // A new password needs the current one, and ends the other sessions.
    let change = |current: &str| json!({ "current": current, "new": "another long password" });
    let (status, err) = server
        .call(
            "POST",
            "/me/password",
            Some(&lea.token),
            Some(change("not the password")),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(code(err), Some(ErrorCode::WrongCredentials));
    let (status, _) = server
        .call(
            "POST",
            "/me/password",
            Some(&lea.token),
            Some(change(PASSWORD)),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.call("GET", "/me", Some(&other.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // She hears of it by mail.
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");

    // A new address takes effect once its link is opened.
    let (status, _) = server
        .call(
            "POST",
            "/me/email",
            Some(&lea.token),
            Some(json!({ "password": "another long password", "email": "lea@example.net" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, me) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(
        parse::<UserInfo>(me).email.as_deref(),
        Some("lea@example.org")
    );
    let mails = server.new_mails();
    assert_eq!(mails[0].to, "lea@example.net");
    let (status, answer) = server
        .call(
            "POST",
            "/email/verify",
            None,
            Some(json!({ "token": token_of(&mails[0]) })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<AccountStatus>(answer).state, AccountState::Active);
    let (_, me) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(
        parse::<UserInfo>(me).email.as_deref(),
        Some("lea@example.net")
    );
    // Nobody is told about it but her, at the address it replaces: no
    // mail to the administrators.
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");

    // Gone for good, on her word and her password.
    let (status, _) = server
        .call(
            "POST",
            "/me/delete",
            Some(&lea.token),
            Some(json!({ "password": "another long password" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(server.users(&admin, "").await.len(), 1);
}

#[tokio::test]
async fn a_rider_is_dressed_and_stays_so() {
    let server = open_server();
    let admin = server.admin().await;
    assert_eq!(admin.user.appearance, None);
    let kit = json!({ "appearance": { "jersey": "#264653", "helmet": "#e9c46a" } });
    let (status, me) = server
        .call("PUT", "/me/profile", Some(&admin.token), Some(kit))
        .await;
    assert_eq!(status, StatusCode::OK);
    let me: UserInfo = parse(me);
    let look = me.appearance.unwrap();
    assert_eq!(look.jersey.to_string(), "#264653");
    assert_eq!(look.helmet.to_string(), "#e9c46a");
    // What was not chosen keeps its default; the name is untouched.
    assert_eq!(
        look.frame,
        rustine_net::appearance::Appearance::default().frame
    );
    assert_eq!(me.display_name, "seb");

    // It comes back at every login, and a name can change without it.
    let (_, session) = server.login("seb", PASSWORD).await;
    assert_eq!(parse::<Session>(session).user.appearance, Some(look));
    let rename = json!({ "display_name": " Séb\u{0007} " });
    let (_, me) = server
        .call("PUT", "/me/profile", Some(&admin.token), Some(rename))
        .await;
    let me: UserInfo = parse(me);
    assert_eq!(me.display_name, "Séb");
    assert_eq!(me.appearance, Some(look));

    // Colours only: anything else is refused whole.
    let bad = json!({ "appearance": { "jersey": "url(https://example.net/x)" } });
    let (status, _) = server
        .call("PUT", "/me/profile", Some(&admin.token), Some(bad))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = server
        .call("PUT", "/me/profile", None, Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_rider_says_their_country_or_no_longer_does() {
    let server = open_server();
    let admin = server.admin().await;
    assert_eq!(admin.user.country, None);
    let profile = |body: serde_json::Value| {
        let (server, token) = (&server, admin.token.clone());
        async move {
            server
                .call("PUT", "/me/profile", Some(&token), Some(body))
                .await
        }
    };
    let (status, me) = profile(json!({ "country": "FR" })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<UserInfo>(me).country.as_deref(), Some("FR"));
    // Kept, at the next login too, whatever else changes.
    let (_, me) = profile(json!({ "display_name": "Séb" })).await;
    assert_eq!(parse::<UserInfo>(me).country.as_deref(), Some("FR"));
    let (_, session) = server.login("seb", PASSWORD).await;
    assert_eq!(
        parse::<Session>(session).user.country.as_deref(),
        Some("FR")
    );
    // A code no list has, or in the wrong case, is refused and changes
    // nothing.
    for wrong in ["XX", "fr", "France", "<b>"] {
        let (status, body) = profile(json!({ "country": wrong })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
        assert_eq!(code(body), Some(ErrorCode::InvalidCountry));
    }
    let (_, me) = server.call("GET", "/me", Some(&admin.token), None).await;
    assert_eq!(parse::<UserInfo>(me).country.as_deref(), Some("FR"));
    // Empty: no country.
    let (_, me) = profile(json!({ "country": "" })).await;
    assert_eq!(parse::<UserInfo>(me).country, None);
}

#[tokio::test]
async fn the_website_logs_in_with_a_cookie_its_own_pages_only_can_use() {
    let server = open_server();
    server.admin().await;
    let login = json!({ "username": "seb", "password": PASSWORD });
    let origin = ("origin", SITE);

    // Not from this site's pages: refused before the password is looked at.
    for headers in [vec![], vec![("origin", "https://elsewhere.example.net")]] {
        let answer = server
            .request("POST", "/api/v1/web/login", &headers, Some(login.clone()))
            .await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
        assert_eq!(answer.header("set-cookie"), "");
    }
    let answer = server
        .request("POST", "/api/v1/web/login", &[origin], Some(login.clone()))
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let set = answer.header("set-cookie").to_string();
    assert!(set.starts_with("__Host-rustine_session="), "{set}");
    for attribute in [
        "; Path=/",
        "; HttpOnly",
        "; SameSite=Strict",
        "; Secure",
        "; Max-Age=2592000",
    ] {
        assert!(set.contains(attribute), "{set} lacks {attribute}");
    }
    // The page learns who is logged in, never the token.
    let (_, signed_in) = answer.into_parts();
    assert!(signed_in.get("token").is_none());
    assert_eq!(signed_in["step"], "session");
    assert_eq!(parse::<UserInfo>(signed_in["user"].clone()).username, "seb");
    let cookie = set.split(';').next().unwrap().to_string();
    let with_cookie = ("cookie", cookie.as_str());

    // Reading needs the cookie only; changing something needs the origin.
    let answer = server
        .request("GET", "/api/v1/me", &[with_cookie], None)
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let answer = server
        .request("GET", "/api/v1/admin/users", &[with_cookie], None)
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let change = json!({ "current": PASSWORD, "new": "another long password" });
    for headers in [
        vec![with_cookie],
        vec![with_cookie, ("origin", "https://elsewhere.example.net")],
    ] {
        let answer = server
            .request(
                "POST",
                "/api/v1/me/password",
                &headers,
                Some(change.clone()),
            )
            .await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
    }
    let answer = server
        .request(
            "POST",
            "/api/v1/me/password",
            &[with_cookie, origin],
            Some(change),
        )
        .await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);

    // Logging out ends the session and takes the cookie back.
    let answer = server
        .request("POST", "/api/v1/web/logout", &[with_cookie, origin], None)
        .await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    assert!(answer.header("set-cookie").contains("Max-Age=0"));
    let answer = server
        .request("GET", "/api/v1/me", &[with_cookie], None)
        .await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn an_administrator_finds_their_page_in_the_way_around_the_site() {
    let server = open_server();
    let admin = server.admin().await;
    server.player(&admin, "lea").await;
    let cookie_of = |name: &'static str| {
        let server = &server;
        async move {
            let login = json!({ "username": name, "password": PASSWORD });
            let answer = server
                .request(
                    "POST",
                    "/api/v1/web/login",
                    &[("origin", SITE)],
                    Some(login),
                )
                .await;
            assert_eq!(answer.status, StatusCode::OK);
            answer
                .header("set-cookie")
                .split(';')
                .next()
                .unwrap()
                .to_string()
        }
    };
    let page = |cookie: Option<String>| {
        let server = &server;
        async move {
            let headers: Vec<(&str, &str)> =
                cookie.iter().map(|c| ("cookie", c.as_str())).collect();
            let answer = server.request("GET", "/compte", &headers, None).await;
            assert_eq!(answer.status, StatusCode::OK);
            let link = String::from_utf8(answer.body.clone())
                .unwrap()
                .lines()
                .find(|line| line.contains("id=\"nav-admin\""))
                .unwrap()
                .trim()
                .to_string();
            (link, answer.header("cache-control").to_string())
        }
    };
    let (link, cache) = page(None).await;
    assert_eq!(link, r#"<a href="/admin" id="nav-admin" hidden>Admin</a>"#);
    assert_eq!(cache, "no-cache");
    let (link, cache) = page(Some(cookie_of("lea").await)).await;
    assert!(link.contains(" hidden>"), "{link}");
    assert_eq!(cache, "private, no-cache");
    let (link, _) = page(Some(cookie_of("seb").await)).await;
    assert_eq!(link, r#"<a href="/admin" id="nav-admin">Admin</a>"#);
}

#[tokio::test]
async fn without_a_public_url_the_cookie_follows_the_host() {
    // A development server over plain HTTP: no Secure cookie, and the
    // pages' origin is whatever host they were asked from.
    let server = TestServer::new();
    let body = json!({ "code": server.code, "username": "seb", "password": PASSWORD });
    server.call("POST", "/setup", None, Some(body)).await;
    let login = json!({ "username": "seb", "password": PASSWORD });
    let headers = [
        ("host", "box.example.net:7425"),
        ("origin", "http://box.example.net:7425"),
    ];
    let answer = server
        .request("POST", "/api/v1/web/login", &headers, Some(login.clone()))
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let set = answer.header("set-cookie");
    assert!(
        set.starts_with("rustine_session=") && !set.contains("Secure"),
        "{set}"
    );
    let headers = [
        ("host", "box.example.net:7425"),
        ("origin", "http://elsewhere.example.net"),
    ];
    let answer = server
        .request("POST", "/api/v1/web/login", &headers, Some(login))
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_player_is_written_to_in_their_language() {
    let server = open_server();
    // The administrator named no language: the server's own.
    let admin = server.admin().await;
    // Léa asks from a page in German.
    let german = [("accept-language", "de-DE,de;q=0.9,en;q=0.5")];
    let ask = json!({ "username": "lea", "password": PASSWORD, "email": "lea@example.org" });
    let answer = server
        .request("POST", "/api/v1/register", &german, Some(ask))
        .await;
    assert_eq!(answer.status, StatusCode::CREATED);
    let mails = server.new_mails();
    assert_eq!(mails[0].subject, "Test: Bestätige deine E-Mail-Adresse");
    assert!(mails[0].body.contains(&format!("{SITE}/de/verify#token=")));

    // Each reads their own language: the administrator's notice is not
    // in German.
    let token = token_of(&mails[0]);
    let verify = json!({ "token": token });
    let (status, _) = server
        .call("POST", "/email/verify", None, Some(verify))
        .await;
    assert_eq!(status, StatusCode::OK);
    let notices = server.new_mails();
    assert_eq!(notices[0].to, "seb@example.org");
    assert_eq!(notices[0].subject, "Test : lea demande un compte");
    let id = server.id_of(&admin, "lea").await;
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{id}/approve"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mails = server.new_mails();
    assert_eq!(mails[0].subject, "Test: Dein Konto ist freigegeben");
    assert!(mails[0].body.contains(&format!("{SITE}/de/telecharger")));

    // She then logs in from a tablet set to English: a sign-in never
    // changes the language an account has, German still.
    let login = json!({ "username": "lea", "password": PASSWORD });
    let answer = server
        .request(
            "POST",
            "/api/v1/login",
            &[("accept-language", "en")],
            Some(login.clone()),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    let session: Session = serde_json::from_slice(&answer.body).unwrap();
    assert_eq!(session.user.lang.as_deref(), Some("de"));
    let forgot = json!({ "email": "lea@example.org" });
    let (status, _) = server
        .call("POST", "/password/forgot", None, Some(forgot.clone()))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mails = server.new_mails();
    assert_eq!(mails[0].subject, "Test: Neues Passwort wählen");
    assert!(mails[0].body.contains(&format!("{SITE}/de/reset#token=")));
    // She chooses English (in her game, or on her account's page):
    // English from now on, whatever a sign-in asks for.
    let (status, _) = server
        .call(
            "PUT",
            "/me/profile",
            Some(&session.token),
            Some(json!({ "lang": "en" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let answer = server
        .request(
            "POST",
            "/api/v1/login",
            &[("accept-language", "de")],
            Some(login),
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    server
        .call("POST", "/password/forgot", None, Some(forgot.clone()))
        .await;
    let mails = server.new_mails();
    assert_eq!(mails[0].subject, "Test: choose a new password");
    assert!(mails[0].body.contains(&format!("{SITE}/en/reset#token=")));
    // A login that names no language changes nothing.
    let (status, _) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::OK);
    server
        .call("POST", "/password/forgot", None, Some(forgot))
        .await;
    assert_eq!(server.new_mails()[0].subject, "Test: choose a new password");

    // The administrator had none: their first sign-in from a page in
    // English gives them one, English, which the next sign-in keeps.
    for asked in ["en", "de"] {
        let login = json!({ "username": "seb", "password": PASSWORD });
        let answer = server
            .request(
                "POST",
                "/api/v1/login",
                &[("accept-language", asked)],
                Some(login),
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK);
        let session: Session = serde_json::from_slice(&answer.body).unwrap();
        assert_eq!(session.user.lang.as_deref(), Some("en"), "{asked}");
    }
}

pub(super) type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Asks for the track, as a game does (a token) or as a page would (a
/// cookie, an origin).
async fn track(addr: SocketAddr, headers: &[(&'static str, &str)]) -> Result<Socket, WsError> {
    ride_on(addr, "", headers).await
}

/// Asks for the track (`query` empty) or a route's room (`?route=…`).
pub(super) async fn ride_on(
    addr: SocketAddr,
    query: &str,
    headers: &[(&'static str, &str)],
) -> Result<Socket, WsError> {
    let mut request = format!("ws://{addr}/api/v1/ride/ws{query}")
        .into_client_request()
        .unwrap();
    for (name, value) in headers {
        request.headers_mut().insert(*name, value.parse().unwrap());
    }
    tokio_tungstenite::connect_async(request)
        .await
        .map(|(socket, _)| socket)
}

/// The status the track was refused with.
fn refused(answer: Result<Socket, WsError>) -> u16 {
    match answer {
        Err(WsError::Http(response)) => response.status().as_u16(),
        Err(e) => panic!("not an HTTP refusal: {e}"),
        Ok(_) => panic!("let on the track"),
    }
}

/// The next message of the server that `wanted` picks; pings and the rest
/// are skipped.
pub(super) async fn heard(
    socket: &mut Socket,
    wanted: impl Fn(&ServerMessage) -> bool,
) -> ServerMessage {
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), socket.next())
            .await
            .expect("a message in time")
            .expect("an open connection")
            .expect("a readable frame");
        if let Frame::Text(text) = frame {
            let message: ServerMessage = serde_json::from_str(text.as_str()).unwrap();
            if wanted(&message) {
                return message;
            }
        }
    }
}

pub(super) async fn say(socket: &mut Socket, distance_m: f64) {
    let state = json!({
        "type": "state", "distance_m": distance_m, "lateral_m": 1.5, "heading": 0.0,
        "speed_mps": 11.0, "power_w": 240.0, "cadence_rpm": 90.0,
    });
    socket.send(Frame::text(state.to_string())).await.unwrap();
}

#[tokio::test]
async fn riders_meet_on_the_track() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let kit = json!({ "appearance": { "jersey": "#3a86ff" } });
    server
        .call("PUT", "/me/profile", Some(&lea.token), Some(kit))
        .await;
    let addr = server.listen().await;
    let bearer = |session: &Session| format!("Bearer {}", session.token);

    // No session, no track.
    assert_eq!(refused(track(addr, &[]).await), 401);
    assert_eq!(
        refused(track(addr, &[("authorization", "Bearer nothing")]).await),
        401
    );

    let mut seb = track(addr, &[("authorization", &bearer(&admin))])
        .await
        .unwrap();
    let ServerMessage::Welcome {
        you: seb_id,
        riders,
    } = heard(&mut seb, |_| true).await
    else {
        panic!("no welcome");
    };
    assert!(riders.is_empty());

    let mut lea_socket = track(addr, &[("authorization", &bearer(&lea))])
        .await
        .unwrap();
    let ServerMessage::Welcome {
        you: lea_id,
        riders,
    } = heard(&mut lea_socket, |_| true).await
    else {
        panic!("no welcome");
    };
    assert_ne!(lea_id, seb_id);
    assert_eq!(riders.len(), 1);
    assert_eq!((riders[0].id, riders[0].username.as_str()), (seb_id, "seb"));
    // Seb learns who came, in her colours.
    let ServerMessage::Joined { rider } = heard(&mut seb, |_| true).await else {
        panic!("seb was not told");
    };
    assert_eq!((rider.id, rider.username.as_str()), (lea_id, "lea"));
    assert_eq!(rider.appearance.jersey.to_string(), "#3a86ff");

    // Each says where it is; the other hears it. What does not read as a
    // message is skipped, and the connection lives.
    say(&mut seb, 120.0).await;
    let is_states = |m: &ServerMessage| matches!(m, ServerMessage::States { .. });
    let ServerMessage::States { riders } = heard(&mut lea_socket, is_states).await else {
        unreachable!();
    };
    assert_eq!(riders.len(), 1);
    assert_eq!((riders[0].id, riders[0].state.distance_m), (seb_id, 120.0));
    lea_socket.send(Frame::text("pédale !")).await.unwrap();
    say(&mut lea_socket, 80.0).await;
    let ServerMessage::States { riders } = heard(&mut seb, is_states).await else {
        unreachable!();
    };
    assert_eq!((riders[0].id, riders[0].state.distance_m), (lea_id, 80.0));
    assert_eq!(riders[0].state.power_w, 240.0);

    // Disabled by the administrator, Léa is off the track at once.
    let id = server.id_of(&admin, "lea").await;
    let (status, _) = server
        .call(
            "POST",
            &format!("/admin/users/{id}/disable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let left = heard(&mut seb, |m| matches!(m, ServerMessage::Left { .. })).await;
    assert_eq!(left, ServerMessage::Left { id: lea_id });
    let end = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match lea_socket.next().await {
                None | Some(Err(_)) | Some(Ok(Frame::Close(_))) => break,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(end.is_ok(), "the connection of a disabled rider stays open");
    assert_eq!(
        refused(track(addr, &[("authorization", &bearer(&lea))]).await),
        401
    );
}

#[tokio::test]
async fn riders_of_a_route_meet_there_and_not_on_the_track() {
    let server = open_server();
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).riding_routes);
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let addr = server.listen().await;
    let bearer = |session: &Session| format!("Bearer {}", session.token);
    let lac = format!(
        "?route={}",
        rustine_net::ride::route_room("Tour du lac", 24_640.0)
    );

    // Not a room a game names: refused.
    for wrong in ["?route=Tour%20du%20lac", "?route="] {
        assert_eq!(
            refused(ride_on(addr, wrong, &[("authorization", &bearer(&lea))]).await),
            400,
            "{wrong}"
        );
    }
    // Tom on the track, Léa and Seb on the lake's road.
    let mut tom_socket = track(addr, &[("authorization", &bearer(&tom))])
        .await
        .unwrap();
    heard(&mut tom_socket, |_| true).await;
    let mut lea_socket = ride_on(addr, &lac, &[("authorization", &bearer(&lea))])
        .await
        .unwrap();
    let ServerMessage::Welcome {
        you: lea_id,
        riders,
    } = heard(&mut lea_socket, |_| true).await
    else {
        panic!("no welcome");
    };
    assert!(riders.is_empty(), "Tom is on the track");
    let mut seb = ride_on(addr, &lac, &[("authorization", &bearer(&admin))])
        .await
        .unwrap();
    let ServerMessage::Welcome { riders, .. } = heard(&mut seb, |_| true).await else {
        panic!("no welcome");
    };
    assert_eq!((riders.len(), riders[0].id), (1, lea_id));
    say(&mut lea_socket, 3_200.0).await;
    say(&mut tom_socket, 50.0).await;
    let is_states = |m: &ServerMessage| matches!(m, ServerMessage::States { .. });
    let ServerMessage::States { riders } = heard(&mut seb, is_states).await else {
        unreachable!();
    };
    assert_eq!(riders.len(), 1);
    assert_eq!(
        (riders[0].id, riders[0].state.distance_m),
        (lea_id, 3_200.0)
    );
    // Tom heard of nobody: no one came on the track, and the lake's road
    // is not his.
    let quiet = tokio::time::timeout(
        Duration::from_millis(600),
        heard(&mut tom_socket, |m| !matches!(m, ServerMessage::Unknown)),
    )
    .await;
    assert!(quiet.is_err(), "Tom heard {quiet:?}");
}

#[tokio::test]
async fn a_cookie_only_opens_the_track_to_this_sites_pages() {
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

    // Another site's page, in a browser that holds the cookie.
    let elsewhere = [
        ("cookie", cookie.as_str()),
        ("origin", "https://elsewhere.example.net"),
    ];
    assert_eq!(refused(track(addr, &elsewhere).await), 403);
    assert_eq!(
        refused(track(addr, &[("cookie", cookie.as_str())]).await),
        403
    );
    let ours = [("cookie", cookie.as_str()), ("origin", SITE)];
    let mut socket = track(addr, &ours).await.unwrap();
    assert!(matches!(
        heard(&mut socket, |_| true).await,
        ServerMessage::Welcome { .. }
    ));
}

/// A ride of so many seconds at 9 m/s and 200 W, under its own name.
pub(super) fn ride(name: u32, started_at: i64, seconds: u32) -> NewActivity {
    let count = seconds as usize;
    NewActivity {
        together: false,
        workout: None,
        souvenirs: Vec::new(),
        climbs: Vec::new(),
        sealed: None,
        id: format!("{name:032x}"),
        started_at,
        utc_offset_s: Some(3600),
        title: " Sortie\u{0007} du soir ".to_string(),
        route: Some("Le tour".to_string()),
        country: Some("FR".to_string()),
        source: Source::Trainer,
        route_length_m: None,
        route_from_m: None,
        samples: Samples {
            distance_dm: (1..=seconds).map(|k| k * 90).collect(),
            speed_cms: vec![900; count],
            power_w: vec![200; count],
            cadence_rpm: vec![90; count],
            heart_bpm: vec![140; count],
            altitude_dm: vec![1000; count],
            lat_e7: vec![485_000_000; count],
            lon_e7: vec![22_500_000; count],
            grade_pct: vec![50; count],
        },
    }
}

pub(super) fn sent(ride: &NewActivity) -> Option<Value> {
    Some(serde_json::to_value(ride).unwrap())
}

#[tokio::test]
async fn a_ride_is_kept_listed_given_back_and_forgotten() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let (_, info) = server.call("GET", "/server", None, None).await;
    assert!(parse::<ServerInfo>(info).activities);
    let now = crate::db::now();

    // A ride needs a rider.
    let first = ride(1, now - 7200, 120);
    let (status, _) = server.call("POST", "/activities", None, sent(&first)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Kept: what it adds up to is the server's own sum, its title is text.
    let (status, kept) = server
        .call("POST", "/activities", Some(&lea.token), sent(&first))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let kept: ActivitySummary = parse(kept);
    assert_eq!(kept.title, "Sortie du soir");
    assert_eq!((kept.elapsed_s, kept.moving_s), (120, 120));
    assert_eq!((kept.distance_m, kept.avg_power_w), (1080.0, Some(200)));
    assert_eq!(kept.route.as_deref(), Some("Le tour"));
    assert_eq!(kept.source, Source::Trainer);
    assert!(kept.has_position);

    // Sent again (the answer was lost): the same ride, kept once.
    let (status, again) = server
        .call("POST", "/activities", Some(&lea.token), sent(&first))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<ActivitySummary>(again).id, kept.id);

    // A later ride comes first in the list; a page ends where asked.
    let second = ride(2, now - 3600, 300);
    let (status, later) = server
        .call("POST", "/activities", Some(&lea.token), sent(&second))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let later: ActivitySummary = parse(later);
    let (_, list) = server
        .call("GET", "/activities", Some(&lea.token), None)
        .await;
    let list: Vec<ActivitySummary> = parse(list);
    assert_eq!(
        list.iter().map(|a| a.id).collect::<Vec<_>>(),
        [later.id, kept.id]
    );
    let (_, page) = server
        .call("GET", "/activities?limit=1", Some(&lea.token), None)
        .await;
    assert_eq!(
        parse::<Vec<ActivitySummary>>(page),
        std::slice::from_ref(&later)
    );
    let before = format!("/activities?before={}", later.started_at);
    let (_, page) = server.call("GET", &before, Some(&lea.token), None).await;
    assert_eq!(
        parse::<Vec<ActivitySummary>>(page),
        std::slice::from_ref(&kept)
    );

    // Given back whole, as it was sent.
    let path = format!("/activities/{}", kept.id);
    let (status, detail) = server.call("GET", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::OK);
    let detail: ActivityDetail = parse(detail);
    assert_eq!(detail.summary, kept);
    assert_eq!(detail.samples, first.samples);

    // And as a file to save.
    let bearer = format!("Bearer {}", lea.token);
    let file = server
        .request(
            "GET",
            &format!("/api/v1/activities/{}/fit", kept.id),
            &[("authorization", &bearer)],
            None,
        )
        .await;
    assert_eq!(file.status, StatusCode::OK);
    assert_eq!(file.header("content-type"), "application/vnd.ant.fit");
    assert!(
        file.header("content-disposition")
            .starts_with("attachment;")
    );
    assert_eq!(&file.body[8..12], b".FIT");
    assert_eq!(rustine_net::activity::fit(&detail, true), file.body);

    // Somebody else's ride is not there, administrators included.
    for (method, what) in [("GET", ""), ("DELETE", ""), ("GET", "/fit")] {
        let (status, _) = server
            .call(method, &format!("{path}{what}"), Some(&admin.token), None)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {what}");
    }
    let (_, theirs) = server
        .call("GET", "/activities", Some(&admin.token), None)
        .await;
    assert!(parse::<Vec<ActivitySummary>>(theirs).is_empty());

    // What is not a ride is refused, and says so.
    let mut unnamed = ride(3, now, 120);
    unnamed.id = "mine".to_string();
    let mut uneven = ride(3, now, 120);
    uneven.samples.power_w.pop();
    let mut ancient = ride(3, 1_000_000_000, 120);
    ancient.title = "x".to_string();
    let mut untitled = ride(3, now, 120);
    untitled.title = " \u{0007} ".to_string();
    for bad in [unnamed, uneven, ancient, untitled, ride(3, now, 30)] {
        let (status, answer) = server
            .call("POST", "/activities", Some(&lea.token), sent(&bad))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(code(answer), Some(ErrorCode::InvalidActivity));
    }

    // Forgotten when asked; a second time, there is nothing to forget.
    let (status, _) = server.call("DELETE", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = server.call("DELETE", &path, Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let count = |table: &str| -> i64 {
        server
            .state
            .db()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!((count("activities"), count("activity_samples")), (1, 1));

    // An account that goes takes its rides with it.
    let (status, _) = server
        .call(
            "POST",
            "/me/delete",
            Some(&lea.token),
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!((count("activities"), count("activity_samples")), (0, 0));
}

#[tokio::test]
async fn a_long_ride_fits_where_nothing_else_that_large_does() {
    let server = open_server();
    let admin = server.admin().await;
    let now = crate::db::now();
    // Twelve hours: megabytes of JSON, far more than any other request.
    let long = ride(1, now - 50_000, 12 * 3600);
    let body = serde_json::to_vec(&long).unwrap();
    assert!(body.len() > 1 << 20, "{}", body.len());
    let (status, kept) = server
        .call("POST", "/activities", Some(&admin.token), sent(&long))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let kept: ActivitySummary = parse(kept);
    assert_eq!(kept.elapsed_s, 12 * 3600);
    // It is kept much smaller than it came.
    let stored: i64 = server
        .state
        .db()
        .query_row("SELECT LENGTH(data) FROM activity_samples", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(stored < body.len() as i64 / 10, "{stored}");
    let (_, detail) = server
        .call(
            "GET",
            &format!("/activities/{}", kept.id),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(parse::<ActivityDetail>(detail).samples, long.samples);

    // One second more is no ride, and a body past the route's own limit
    // never reaches it.
    let (status, _) = server
        .call(
            "POST",
            "/activities",
            Some(&admin.token),
            sent(&ride(2, now - 50_000, 12 * 3600 + 1)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let mut heavy = ride(3, now, 120);
    heavy.title = "x".repeat(7 << 20);
    let bearer = format!("Bearer {}", admin.token);
    let answer = server
        .request(
            "POST",
            "/api/v1/activities",
            &[("authorization", &bearer)],
            sent(&heavy),
        )
        .await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn administrators_see_when_an_account_was_last_used_and_with_which_game() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    server.approved(&admin, "tom").await;
    let before = crate::db::now();
    let of = |users: &[AdminUser], name: &str| {
        let user = users.iter().find(|u| u.username == name).unwrap();
        (user.seen_at, user.game.clone())
    };

    // Tom never signed in; Léa did, with a game that says no version.
    let users = server.users(&admin, "").await;
    assert_eq!(of(&users, "tom"), (None, None));
    let (seen, game) = of(&users, "lea");
    assert!(seen.is_some_and(|at| at >= before - 5) && game.is_none());

    // A game says its version with all it asks: the last one is kept.
    let bearer = format!("Bearer {}", lea.token);
    let asks = async |agent: &str| {
        let headers = [("authorization", bearer.as_str()), ("user-agent", agent)];
        let answer = server.request("GET", "/api/v1/me", &headers, None).await;
        assert_eq!(answer.status, StatusCode::OK, "{agent}");
    };
    asks("Rustine/0.81.0").await;
    let users = server.users(&admin, "").await;
    assert_eq!(of(&users, "lea").1.as_deref(), Some("0.81.0"));
    // What is no version of the game is not kept: the last one stays.
    for agent in [
        "Mozilla/5.0 (X11; Linux x86_64)",
        "ureq/3.5.2",
        "Rustine/<script>alert(1)</script>",
        "Rustine/1.2",
        "rustine/9.9.9",
        "Rustine/",
    ] {
        asks(agent).await;
    }
    let users = server.users(&admin, "").await;
    assert_eq!(of(&users, "lea").1.as_deref(), Some("0.81.0"));
    asks("Rustine/0.82.1-dev (linux)").await;
    let users = server.users(&admin, "").await;
    assert_eq!(of(&users, "lea").1.as_deref(), Some("0.82.1"));

    // An older game says its version when it signs in, nowhere else.
    let body = json!({ "username": "tom", "password": PASSWORD, "client": "0.80.0" });
    let (status, _) = server.call("POST", "/sign-in", None, Some(body)).await;
    assert_eq!(status, StatusCode::OK);
    let users = server.users(&admin, "").await;
    let (seen, game) = of(&users, "tom");
    assert!(seen.is_some_and(|at| at >= before));
    assert_eq!(game.as_deref(), Some("0.80.0"));

    // The website is no game: its session is a use, whatever it says it is.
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
    let headers = [("cookie", cookie.as_str()), ("user-agent", "Rustine/9.9.9")];
    let answer = server.request("GET", "/api/v1/me", &headers, None).await;
    assert_eq!(answer.status, StatusCode::OK);
    let users = server.users(&admin, "").await;
    let (seen, game) = of(&users, "seb");
    assert!(seen.is_some() && game.is_none(), "{game:?}");

    // Noted every few minutes, not at every request.
    let conn = server.state.db();
    let id = users.iter().find(|u| u.username == "lea").unwrap().id;
    let at = |conn: &rusqlite::Connection| -> i64 {
        conn.query_row("SELECT seen_at FROM users WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap()
    };
    let start = at(&conn);
    crate::db::seen(&conn, id, Some("0.82.1"), start + 60).unwrap();
    assert_eq!(at(&conn), start);
    crate::db::seen(&conn, id, None, start + 599).unwrap();
    assert_eq!(at(&conn), start);
    crate::db::seen(&conn, id, None, start + 600).unwrap();
    assert_eq!(at(&conn), start + 600);
    // But at once with another version of the game.
    crate::db::seen(&conn, id, Some("0.83.0"), start + 601).unwrap();
    assert_eq!(at(&conn), start + 601);
}

#[tokio::test]
async fn what_the_members_burned_and_pedalled_is_added_up_from_trainers_only() {
    use rustine_net::api::ServerStats;
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let now = crate::db::now();

    // Ten minutes on a trainer, at 200 W and 90 turns a minute; and ten
    // with the keys, which count for the road and not for the legs.
    let trainer = ride(1, now - 7200, 600);
    let mut keys = ride(2, now - 3600, 600);
    keys.source = Source::Keyboard;
    for ride in [&trainer, &keys] {
        let (status, _) = server
            .call("POST", "/activities", Some(&lea.token), sent(ride))
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let stats = async || -> ServerStats {
        let (status, stats) = server.call("GET", "/stats", Some(&lea.token), None).await;
        assert_eq!(status, StatusCode::OK);
        parse(stats)
    };
    let all = stats().await;
    assert_eq!((all.rides, all.moving_s), (2, 1200));
    assert_eq!((all.energy_kj, all.pedal_turns), (120, 900));
    // On the home page, in a second row.
    let home = String::from_utf8(server.get("/").await.body).unwrap();
    for said in [
        "<strong>120</strong> <span>kilocalories brûlées</span>",
        "<strong>900</strong> <span>coups de pédale</span>",
    ] {
        assert!(home.contains(said), "{said} in {home}");
    }
    assert_eq!(home.matches("<ul class=\"figures\">").count(), 2);

    // A ride kept before its turns were counted: told by its mean cadence
    // over the time it moved, until the housekeeping counts them from
    // its seconds.
    {
        let conn = server.state.db();
        conn.execute("UPDATE activities SET pedal_turns = NULL", [])
            .unwrap();
        conn.execute(
            "UPDATE activities SET avg_cadence_rpm = 80 WHERE source = 'trainer'",
            [],
        )
        .unwrap();
    }
    assert_eq!(stats().await.pedal_turns, 800);
    assert_eq!(crate::api::count_old_turns(&server.state).unwrap(), 2);
    assert_eq!(stats().await.pedal_turns, 900);
    assert_eq!(crate::api::count_old_turns(&server.state).unwrap(), 0);

    // One sealed since, whose seconds the server reads no more: its mean
    // cadence stands, and nothing is counted.
    {
        let conn = server.state.db();
        conn.execute("UPDATE activities SET pedal_turns = NULL", [])
            .unwrap();
        conn.execute(
            "UPDATE activity_samples SET format = ?1",
            [crate::db::SAMPLES_SEALED],
        )
        .unwrap();
    }
    assert_eq!(crate::api::count_old_turns(&server.state).unwrap(), 0);
    assert_eq!(stats().await.pedal_turns, 800);
    // But with a copy still waiting for Strava: counted from it.
    {
        let conn = server.state.db();
        conn.execute(
            "INSERT INTO clear_samples (activity_id, data, kept_at)
             SELECT activity_id, data, 1 FROM activity_samples",
            [],
        )
        .unwrap();
    }
    assert_eq!(crate::api::count_old_turns(&server.state).unwrap(), 2);
    assert_eq!(stats().await.pedal_turns, 900);
}
