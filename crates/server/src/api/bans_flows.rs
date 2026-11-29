//! Banning an account's address, as administrators and the people banned
//! meet it.

use axum::http::StatusCode;
use rustine_net::api::{AccountState, AccountStatus, AdminUser, Ban, ErrorCode};
use rustine_net::security::EventKind;
use serde_json::{Value, json};

use super::flows::{PASSWORD, code, open_server, token_of};
use crate::testutil::{TestServer, parse};

impl TestServer {
    async fn ban(&self, admin: &str, id: i64, username: &str, reason: &str) -> (StatusCode, Value) {
        let body = json!({ "username": username, "reason": reason });
        self.call(
            "POST",
            &format!("/admin/users/{id}/ban"),
            Some(admin),
            Some(body),
        )
        .await
    }

    async fn bans(&self, admin: &str) -> Vec<Ban> {
        let (status, bans) = self.call("GET", "/admin/bans", Some(admin), None).await;
        assert_eq!(status, StatusCode::OK);
        parse(bans)
    }

    async fn account(&self, admin: &str, id: i64) -> Option<AdminUser> {
        let (status, users) = self.call("GET", "/admin/users", Some(admin), None).await;
        assert_eq!(status, StatusCode::OK);
        parse::<Vec<AdminUser>>(users)
            .into_iter()
            .find(|user| user.id == id)
    }
}

#[tokio::test]
async fn a_banned_address_serves_no_account_until_the_ban_is_lifted() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let tom = server.player(&admin, "tom").await;
    let lea_id = server.id_of(&admin, "lea").await;

    // Her user name typed again, as it is or in capitals, and a reason:
    // the account is off, her session ends, and she is told why.
    let (status, answer) = server
        .ban(
            &admin.token,
            lea_id,
            " LEA ",
            "Des insultes dans ses retours.",
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let banned: AdminUser = parse(answer);
    assert_eq!(banned.state, AccountState::Disabled);
    let ban = banned.ban.expect("its ban");
    assert_eq!(ban.email, "lea@example.org");
    assert_eq!(ban.username, "lea");
    assert_eq!(ban.reason, "Des insultes dans ses retours.");
    assert_eq!(ban.by, "seb");
    assert_eq!(ban.user_id, Some(lea_id));
    let (status, _) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, err) = server.login("lea", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::Disabled));
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(mails[0].subject.contains("ton compte est fermé"));
    assert!(mails[0].body.contains("Des insultes dans ses retours."));
    // Her journal says it, and who did it.
    let events = crate::db::security_events(&server.state.db(), lea_id).unwrap();
    assert_eq!(events[0].kind, EventKind::Banned);
    assert_eq!(events[0].by_name.as_deref(), Some("seb"));
    // The administrators see it on her account and in the list.
    let seen = server.account(&admin.token, lea_id).await.unwrap();
    assert_eq!(seen.ban.as_ref().map(|ban| ban.id), Some(ban.id));
    assert_eq!(server.bans(&admin.token).await, vec![ban.clone()]);
    // Banned already: not twice.
    let (status, err) = server.ban(&admin.token, lea_id, "lea", "Encore").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::WrongState));
    // Switched on again only once the ban is lifted.
    let (status, err) = server
        .call(
            "POST",
            &format!("/admin/users/{lea_id}/enable"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::AddressBanned));

    // Asking for an account with it, whatever its case: the ordinary
    // answer, no account, and a word to the address.
    let (status, answer) = server.register("lea2", "Lea@Example.org").await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        parse::<AccountStatus>(answer).state,
        AccountState::Unverified
    );
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "Lea@Example.org");
    assert!(
        mails[0]
            .subject
            .contains("cette adresse ne peut pas servir")
    );
    assert!(!mails[0].body.contains("#token="));
    let (status, _) = server.login("lea2", PASSWORD).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Nor does another account take it: the same word to it, and Tom
    // keeps his own.
    let (status, _) = server
        .call(
            "POST",
            "/me/email",
            Some(&tom.token),
            Some(json!({ "password": PASSWORD, "email": "lea@example.org" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].to, "lea@example.org");
    assert!(
        mails[0]
            .subject
            .contains("cette adresse ne peut pas servir")
    );
    let tom_id = server.id_of(&admin, "tom").await;
    let tom_now = server.account(&admin.token, tom_id).await.unwrap();
    assert_eq!(tom_now.email.as_deref(), Some("tom@example.org"));

    // Nor an account waiting for its address, correcting it.
    server.register("mia", "mia@example.org").await;
    server.new_mails();
    let again = json!({ "username": "mia", "password": PASSWORD, "email": "lea@example.org" });
    let (status, _) = server
        .call("POST", "/email/resend", None, Some(again))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let mails = server.new_mails();
    assert_eq!(mails.len(), 1);
    assert!(
        mails[0]
            .subject
            .contains("cette adresse ne peut pas servir")
    );
    let mia_id = server.id_of(&admin, "mia").await;
    let mia = server.account(&admin.token, mia_id).await.unwrap();
    assert_eq!(mia.email.as_deref(), Some("mia@example.org"));

    // Her account deleted, the ban stays.
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/users/{lea_id}"),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let bans = server.bans(&admin.token).await;
    assert_eq!(bans.len(), 1);
    assert_eq!(bans[0].user_id, None);

    // Lifted: the address serves an account again.
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/bans/{}", bans[0].id),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(server.bans(&admin.token).await.is_empty());
    let (status, _) = server
        .call(
            "DELETE",
            &format!("/admin/bans/{}", bans[0].id),
            Some(&admin.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server.register("lea3", "lea@example.org").await;
    let mails = server.new_mails();
    assert!(mails[0].body.contains("#token="), "{}", mails[0].body);
}

#[tokio::test]
async fn a_ban_is_checked_before_it_is_made() {
    let server = open_server();
    let admin = server.admin().await;
    let lea = server.player(&admin, "lea").await;
    let lea_id = server.id_of(&admin, "lea").await;
    let admin_id = server.id_of(&admin, "seb").await;

    // Not by a player, nor without a session.
    let (status, err) = server.ban(&lea.token, admin_id, "seb", "Non").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(code(err), Some(ErrorCode::Forbidden));
    let (status, _) = server
        .call("GET", "/admin/bans", Some(&lea.token), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.call("GET", "/admin/bans", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Not oneself.
    let (status, _) = server.ban(&admin.token, admin_id, "seb", "Moi").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Another name typed, or no reason: nothing happens.
    for (typed, reason) in [
        ("tom", "Des insultes"),
        ("le", "Des insultes"),
        ("lea", "  \n "),
    ] {
        let (status, err) = server.ban(&admin.token, lea_id, typed, reason).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{typed} {reason:?}");
        assert_eq!(code(err), Some(ErrorCode::InvalidBan));
    }
    // No account there.
    let (status, _) = server.ban(&admin.token, 999, "lea", "Des insultes").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // An account without an address has none to ban.
    server
        .state
        .db()
        .execute(
            "UPDATE users SET email = NULL, email_key = NULL WHERE id = ?1",
            [lea_id],
        )
        .unwrap();
    let (status, err) = server
        .ban(&admin.token, lea_id, "lea", "Des insultes")
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(code(err), Some(ErrorCode::WrongState));
    // Nothing was banned, nobody was written to, and she still rides.
    assert!(server.bans(&admin.token).await.is_empty());
    assert!(server.new_mails().is_empty());
    let (status, _) = server.call("GET", "/me", Some(&lea.token), None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn an_account_asked_for_can_be_banned_and_its_link_works_no_more() {
    let server = open_server();
    let admin = server.admin().await;
    server.register("lea", "lea@example.org").await;
    let link = token_of(&server.new_mails()[0]);
    let lea_id = server.id_of(&admin, "lea").await;

    let (status, answer) = server.ban(&admin.token, lea_id, "lea", "Un robot.").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(parse::<AdminUser>(answer).state, AccountState::Disabled);
    server.new_mails();
    // The link of its verification mail opens nothing.
    let (status, _) = server
        .call(
            "POST",
            "/email/verify",
            None,
            Some(json!({ "token": link })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Nor does a password forgotten mail anything.
    let (status, _) = server
        .call(
            "POST",
            "/password/forgot",
            None,
            Some(json!({ "email": "lea@example.org" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(server.new_mails().is_empty());
}
